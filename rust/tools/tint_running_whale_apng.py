#!/usr/bin/env python3
"""Tint the oracle running-whale APNG while preserving its exact alpha animation.

The TypeScript oracle uses the gray+alpha APNG as an alpha mask over
`currentColor`. GPUI paints raster images directly, so the native assets are
pre-tinted mechanical derivatives of that same mask. The transform rewrites only
color channels; frame geometry, timing, disposal/blend operations, and alpha
bytes are preserved.
"""

from __future__ import annotations

import argparse
import binascii
import struct
import zlib
from pathlib import Path

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def chunk(kind: bytes, payload: bytes) -> bytes:
    return (
        struct.pack(">I", len(payload))
        + kind
        + payload
        + struct.pack(">I", binascii.crc32(kind + payload) & 0xFFFFFFFF)
    )


def chunks(png: bytes) -> list[tuple[bytes, bytes]]:
    if not png.startswith(PNG_SIGNATURE):
        raise ValueError("not a PNG")
    out: list[tuple[bytes, bytes]] = []
    pos = len(PNG_SIGNATURE)
    while pos + 12 <= len(png):
        size = struct.unpack(">I", png[pos : pos + 4])[0]
        kind = png[pos + 4 : pos + 8]
        payload = png[pos + 8 : pos + 8 + size]
        crc = struct.unpack(">I", png[pos + 8 + size : pos + 12 + size])[0]
        if crc != binascii.crc32(kind + payload) & 0xFFFFFFFF:
            raise ValueError(f"bad CRC in {kind!r}")
        out.append((kind, payload))
        pos += 12 + size
        if kind == b"IEND":
            break
    return out


def paeth(left: int, up: int, upper_left: int) -> int:
    estimate = left + up - upper_left
    left_distance = abs(estimate - left)
    up_distance = abs(estimate - up)
    upper_left_distance = abs(estimate - upper_left)
    if left_distance <= up_distance and left_distance <= upper_left_distance:
        return left
    if up_distance <= upper_left_distance:
        return up
    return upper_left


def unfilter(raw: bytes, width: int, height: int, bytes_per_pixel: int) -> bytes:
    stride = width * bytes_per_pixel
    expected = height * (stride + 1)
    if len(raw) != expected:
        raise ValueError(f"scanline payload is {len(raw)} bytes, expected {expected}")
    decoded = bytearray()
    previous = bytearray(stride)
    pos = 0
    for _y in range(height):
        filter_kind = raw[pos]
        pos += 1
        row = bytearray(raw[pos : pos + stride])
        pos += stride
        for x in range(stride):
            left = row[x - bytes_per_pixel] if x >= bytes_per_pixel else 0
            up = previous[x]
            upper_left = previous[x - bytes_per_pixel] if x >= bytes_per_pixel else 0
            if filter_kind == 0:
                value = row[x]
            elif filter_kind == 1:
                value = row[x] + left
            elif filter_kind == 2:
                value = row[x] + up
            elif filter_kind == 3:
                value = row[x] + ((left + up) // 2)
            elif filter_kind == 4:
                value = row[x] + paeth(left, up, upper_left)
            else:
                raise ValueError(f"unknown PNG filter {filter_kind}")
            row[x] = value & 0xFF
        decoded.extend(row)
        previous = row
    return bytes(decoded)


def tint_frame(payload: bytes, width: int, height: int, rgb: tuple[int, int, int]) -> bytes:
    gray_alpha = unfilter(zlib.decompress(payload), width, height, 2)
    rows = bytearray()
    stride = width * 2
    red, green, blue = rgb
    for y in range(height):
        rows.append(0)  # filter None; filtering is representation, not animation data
        row = gray_alpha[y * stride : (y + 1) * stride]
        for x in range(width):
            alpha = row[x * 2 + 1]
            rows.extend((red, green, blue, alpha))
    return zlib.compress(bytes(rows), 9)


def tint_apng(source: bytes, rgb: tuple[int, int, int]) -> bytes:
    entries = chunks(source)
    ihdr = entries[0][1]
    width, height, depth, color_type, compression, filtering, interlace = struct.unpack(
        ">IIBBBBB", ihdr
    )
    if (depth, color_type, compression, filtering, interlace) != (8, 4, 0, 0, 0):
        raise ValueError("expected a non-interlaced 8-bit gray+alpha PNG")

    frames: list[dict[str, object]] = []
    current: dict[str, object] | None = None
    for kind, payload in entries:
        if kind == b"fcTL":
            sequence, fw, fh, x, y, delay_n, delay_d, dispose, blend = struct.unpack(
                ">IIIIIHHBB", payload
            )
            current = {
                "control": (fw, fh, x, y, delay_n, delay_d, dispose, blend),
                "data": bytearray(),
            }
            frames.append(current)
        elif kind == b"IDAT":
            if not frames:
                raise ValueError("IDAT before the first fcTL")
            frames[0]["data"] += payload  # type: ignore[index]
        elif kind == b"fdAT":
            if current is None:
                raise ValueError("fdAT before fcTL")
            current["data"] += payload[4:]  # type: ignore[index]
    if len(frames) < 2:
        raise ValueError("expected an animated PNG")

    output = bytearray(PNG_SIGNATURE)
    output.extend(
        chunk(
            b"IHDR",
            struct.pack(">IIBBBBB", width, height, depth, 6, compression, filtering, interlace),
        )
    )
    for kind, payload in entries:
        if kind not in {b"IHDR", b"acTL", b"fcTL", b"IDAT", b"fdAT", b"IEND"}:
            output.extend(chunk(kind, payload))
        elif kind == b"acTL":
            output.extend(chunk(kind, payload))

    sequence = 0
    for index, frame in enumerate(frames):
        fw, fh, x, y, delay_n, delay_d, dispose, blend = frame["control"]  # type: ignore[misc]
        output.extend(
            chunk(
                b"fcTL",
                struct.pack(
                    ">IIIIIHHBB", sequence, fw, fh, x, y, delay_n, delay_d, dispose, blend
                ),
            )
        )
        sequence += 1
        tinted = tint_frame(bytes(frame["data"]), fw, fh, rgb)  # type: ignore[arg-type]
        if index == 0:
            output.extend(chunk(b"IDAT", tinted))
        else:
            output.extend(chunk(b"fdAT", struct.pack(">I", sequence) + tinted))
            sequence += 1
    output.extend(chunk(b"IEND", b""))
    return bytes(output)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("rgb", help="hex RGB color such as 345eba")
    args = parser.parse_args()
    value = args.rgb.removeprefix("#")
    if len(value) != 6:
        raise SystemExit("rgb must be six hex digits")
    rgb = (int(value[0:2], 16), int(value[2:4], 16), int(value[4:6], 16))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_bytes(tint_apng(args.source.read_bytes(), rgb))


if __name__ == "__main__":
    main()
