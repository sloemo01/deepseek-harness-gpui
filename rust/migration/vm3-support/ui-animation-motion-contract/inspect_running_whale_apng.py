#!/usr/bin/env python3
"""Read APNG timing metadata for the chat running-whale oracle asset."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import struct


def inspect(path: pathlib.Path) -> dict[str, object]:
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos = 8
    frames: list[dict[str, object]] = []
    animation_control: dict[str, int] | None = None
    image_header: dict[str, int] | None = None
    sequence = 0
    while pos + 8 <= len(data):
        length, raw_type = struct.unpack(">I4s", data[pos:pos + 8])
        chunk_type = raw_type.decode("latin1")
        chunk = data[pos + 8:pos + 8 + length]
        if chunk_type == "IHDR":
            width, height, bit_depth, color_type, compression, filtering, interlace = struct.unpack(">IIBBBBB", chunk)
            image_header = {
                "width_px": width,
                "height_px": height,
                "bit_depth": bit_depth,
                "color_type": color_type,
                "compression": compression,
                "filter": filtering,
                "interlace": interlace,
            }
        elif chunk_type == "acTL":
            frame_count, play_count = struct.unpack(">II", chunk)
            animation_control = {"frame_count": frame_count, "play_count": play_count}
        elif chunk_type == "fcTL":
            seq, width, height, x, y, delay_num, delay_den, dispose, blend = struct.unpack(">IIIIIHHBB", chunk)
            frames.append({
                "index": sequence,
                "png_sequence": seq,
                "width_px": width,
                "height_px": height,
                "x_offset_px": x,
                "y_offset_px": y,
                "delay_num": delay_num,
                "delay_den": delay_den,
                "delay_seconds": delay_num / (delay_den or 100),
                "dispose_op": dispose,
                "blend_op": blend,
            })
            sequence += 1
        pos += length + 12
    delays = sorted({frame["delay_seconds"] for frame in frames})
    return {
        "path": path.as_posix(),
        "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "image_header": image_header,
        "animation_control": animation_control,
        "parsed_frame_control_count": len(frames),
        "distinct_frame_delays_seconds": delays,
        "uniform_frame_delay_seconds": delays[0] if len(delays) == 1 else None,
        "nominal_cycle_seconds": sum(float(frame["delay_seconds"]) for frame in frames),
        "play_count_meaning": "0 means infinite repetition in APNG",
        "first_frame": frames[0] if frames else None,
        "last_frame": frames[-1] if frames else None,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--asset", default="/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/assets/running-whale@2x.png")
    parser.add_argument("--out", default=pathlib.Path(__file__).with_name("running-whale-apng.json").as_posix())
    args = parser.parse_args()
    result = inspect(pathlib.Path(args.asset))
    pathlib.Path(args.out).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
