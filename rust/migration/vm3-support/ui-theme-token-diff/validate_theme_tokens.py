#!/usr/bin/env python3
"""Extract and compare the TypeScript CSS theme-token oracle with generated Rust GPUI palettes.

Read-only validator. Defaults point at the two checkouts used for this support lane;
pass --css and --rust to reuse it elsewhere. Writes JSON and CSV reports next to itself
unless --out-dir is supplied.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

Color = tuple[float, float, float, float]
TRANSPARENT: Color = (0.0, 0.0, 0.0, 0.0)
WHITE: Color = (1.0, 1.0, 1.0, 1.0)
BLACK: Color = (0.0, 0.0, 0.0, 1.0)


@dataclass(frozen=True)
class Declaration:
    selector: str
    name: str
    value: str
    line: int
    order: int
    specificity: tuple[int, int, int]


def strip_comments_preserve(text: str) -> str:
    return re.sub(r"/\*.*?\*/", lambda m: "".join("\n" if c == "\n" else " " for c in m.group(0)), text, flags=re.S)


def specificity(selector: str) -> tuple[int, int, int]:
    # Sufficient for this sheet's type/attribute selectors: body,
    # body[data-ds-dark-theme], html[data-platform='darwin'] body, and the darkDarwin pair.
    ids = len(re.findall(r"#[A-Za-z_-]", selector))
    attrs_classes = len(re.findall(r"\[|\.", selector))
    without_selectors = re.sub(r"\[[^]]*\]|#[A-Za-z_-][\w-]*|::?[A-Za-z_-][\w-]*(?:\([^)]*\))?", " ", selector)
    types = len([part for part in re.split(r"\s+", without_selectors.strip()) if part and part not in {":", ">"}])
    return (ids, attrs_classes, types)


def parse_css_declarations(text: str) -> list[Declaration]:
    clean = strip_comments_preserve(text)
    declarations: list[Declaration] = []
    order = 0
    for block in re.finditer(r"([^{}]+)\{([^{}]*)\}", clean, flags=re.S):
        selector = " ".join(block.group(1).split())
        body = block.group(2)
        body_start = block.start(2)
        for decl in re.finditer(r"(--[A-Za-z0-9_-]+)\s*:\s*([^;]+)\s*;", body, flags=re.S):
            order += 1
            declarations.append(
                Declaration(
                    selector=selector,
                    name=decl.group(1),
                    value=" ".join(decl.group(2).split()),
                    line=text.count("\n", 0, body_start + decl.start()) + 1,
                    order=order,
                    specificity=specificity(selector),
                )
            )
    return declarations


def selector_matches(selector: str, dark: bool, darwin: bool) -> bool:
    s = " ".join(selector.split())
    if s == "body":
        return True
    if s == "body[data-ds-dark-theme]":
        return dark
    if s == "html[data-platform='darwin'] body":
        return darwin
    if s == "html[data-platform='darwin'] body[data-ds-dark-theme]":
        return darwin and dark
    return False


def cascade_env(declarations: Iterable[Declaration], dark: bool, darwin: bool) -> tuple[dict[str, str], dict[str, Declaration]]:
    matching = [d for d in declarations if selector_matches(d.selector, dark, darwin)]
    matching.sort(key=lambda d: (d.specificity, d.order))
    values: dict[str, str] = {}
    winners: dict[str, Declaration] = {}
    for decl in matching:
        values[decl.name] = decl.value
        winners[decl.name] = decl
    return values, winners


def split_top_level(text: str, delimiter: str = ",") -> list[str]:
    parts: list[str] = []
    depth = 0
    start = 0
    for i, ch in enumerate(text):
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        elif ch == delimiter and depth == 0:
            parts.append(text[start:i].strip())
            start = i + 1
    parts.append(text[start:].strip())
    return parts


def percentage(token: str) -> float:
    return float(token[:-1]) / 100.0 if token.endswith("%") else float(token)


def parse_rgb_function(value: str, resolve) -> Color | None:
    m = re.fullmatch(r"rgba?\((.*)\)", value.strip(), flags=re.S)
    if not m:
        return None
    inner = m.group(1).strip()
    alpha = 1.0
    if "/" in inner:
        color_part, alpha_part = inner.rsplit("/", 1)
        inner = color_part.strip()
        alpha = percentage(alpha_part.strip())
    elif "," in inner:
        parts = [p.strip() for p in inner.split(",")]
        if len(parts) not in {3, 4}:
            raise ValueError(f"unsupported rgb arity: {value}")
        if len(parts) == 4:
            alpha = percentage(parts[3])
        channels = [float(p[:-1]) * 255.0 / 100.0 if p.endswith("%") else float(p) for p in parts[:3]]
        return tuple(c / 255.0 for c in channels) + (alpha,)  # type: ignore[return-value]
    parts = inner.split()
    if len(parts) != 3:
        raise ValueError(f"unsupported rgb channels: {value}")
    channels = [float(p[:-1]) * 255.0 / 100.0 if p.endswith("%") else float(p) for p in parts]
    return tuple(c / 255.0 for c in channels) + (alpha,)  # type: ignore[return-value]


def parse_hex(value: str) -> Color | None:
    raw = value.strip()
    if not re.fullmatch(r"#[0-9a-fA-F]{3}(?:[0-9a-fA-F]{3})?", raw):
        return None
    digits = raw[1:]
    if len(digits) == 3:
        digits = "".join(ch * 2 for ch in digits)
    return tuple(int(digits[i : i + 2], 16) / 255.0 for i in (0, 2, 4)) + (1.0,)  # type: ignore[return-value]


def parse_color_mix(value: str, resolve) -> Color | None:
    if not value.strip().startswith("color-mix("):
        return None
    m = re.fullmatch(r"color-mix\(\s*in\s+srgb\s*,\s*(.*)\)", value.strip(), flags=re.S)
    if not m:
        raise ValueError(f"unsupported color-mix space: {value}")
    items = split_top_level(m.group(1))
    if len(items) != 2:
        raise ValueError(f"validator handles exactly two color-mix items: {value}")
    parsed: list[tuple[Color, float | None]] = []
    for item in items:
        pct: float | None = None
        pm = re.search(r"\s+([0-9]+(?:\.[0-9]+)?)%\s*$", item)
        color_text = item
        if pm:
            pct = float(pm.group(1))
            color_text = item[: pm.start()].strip()
        parsed.append((resolve(color_text), pct))
    if parsed[0][1] is None and parsed[1][1] is None:
        parsed = [(parsed[0][0], 50.0), (parsed[1][0], 50.0)]
    elif parsed[0][1] is None:
        parsed[0] = (parsed[0][0], 100.0 - float(parsed[1][1]))
    elif parsed[1][1] is None:
        parsed[1] = (parsed[1][0], 100.0 - float(parsed[0][1]))
    p1 = float(parsed[0][1])
    p2 = float(parsed[1][1])
    total_pct = p1 + p2
    if total_pct <= 0:
        raise ValueError(f"color-mix percentages sum to zero: {value}")
    w1 = p1 / total_pct
    w2 = p2 / total_pct
    c1, c2 = parsed[0][0], parsed[1][0]
    alpha = c1[3] * w1 + c2[3] * w2
    # CSS Color 5: percentages below 100% scale the result alpha. Omitted
    # percentages in this sheet complete to 100%, so this rarely fires, but it
    # is the transparent-composition rule that preserves channels while reducing alpha.
    if total_pct < 100.0:
        alpha *= total_pct / 100.0
    if alpha == 0.0:
        return TRANSPARENT
    channels = []
    for i in range(3):
        premixed = c1[i] * c1[3] * w1 + c2[i] * c2[3] * w2
        channels.append(premixed / alpha)
    return (channels[0], channels[1], channels[2], alpha)


def resolver_for(env: dict[str, str]):
    def resolve(value: str, stack: tuple[str, ...] = ()) -> Color:
        text = " ".join(value.strip().split())
        var = re.fullmatch(r"var\((--[A-Za-z0-9_-]+)(?:\s*,\s*(.*))?\)", text, flags=re.S)
        if var:
            name = var.group(1)
            if name in stack:
                raise ValueError(f"cyclic variable reference: {' -> '.join(stack + (name,))}")
            if name in env:
                return resolve(env[name], stack + (name,))
            fallback = var.group(2)
            if fallback is not None:
                return resolve(fallback, stack)
            raise ValueError(f"unresolved variable {name}")
        if text == "transparent":
            return TRANSPARENT
        if text == "white":
            return WHITE
        if text == "black":
            return BLACK
        hexed = parse_hex(text)
        if hexed is not None:
            return hexed
        rgb = parse_rgb_function(text, resolve)
        if rgb is not None:
            return rgb
        mixed = parse_color_mix(text, resolve)
        if mixed is not None:
            return mixed
        raise ValueError(f"unsupported CSS color value: {text}")

    return resolve


def rust_field_to_token(field: str) -> str:
    return "--dsw-" + field.replace("_", "-")


def parse_rust_palettes(text: str) -> dict[str, dict[str, dict[str, object]]]:
    palettes: dict[str, dict[str, dict[str, object]]] = {}
    for pm in re.finditer(r"pub const (LIGHT|DARK|DARWIN_LIGHT|DARWIN_DARK): Palette = Palette \{(.*?)\n\};", text, flags=re.S):
        palette = pm.group(1)
        body = pm.group(2)
        body_start = pm.start(2)
        rows: dict[str, dict[str, object]] = {}
        for fm in re.finditer(r"([a-z0-9_]+):\s*rgba\(([0-9.]+),\s*([0-9.]+),\s*([0-9.]+),\s*([0-9.]+)\)", body):
            field = fm.group(1)
            rows[rust_field_to_token(field)] = {
                "field": field,
                "rgba": [float(fm.group(i)) for i in range(2, 6)],
                "line": text.count("\n", 0, body_start + fm.start()) + 1,
            }
        palettes[palette] = rows
    return palettes


def fmt(color: Iterable[float]) -> str:
    return "rgba(" + ",".join(f"{x:.6f}" for x in color) + ")"


def compare(css_path: Path, rust_path: Path) -> dict[str, object]:
    css_text = css_path.read_text()
    rust_text = rust_path.read_text()
    declarations = parse_css_declarations(css_text)
    rust = parse_rust_palettes(rust_text)
    contexts = {
        "LIGHT": (False, False, "body"),
        "DARK": (True, False, "body[data-ds-dark-theme]"),
        "DARWIN_LIGHT": (False, True, "html[data-platform='darwin'] body"),
        "DARWIN_DARK": (True, True, "html[data-platform='darwin'] body[data-ds-dark-theme]"),
    }
    all_rows: list[dict[str, object]] = []
    output_palettes: dict[str, object] = {}
    for palette, (dark, darwin, selector_description) in contexts.items():
        env, winners = cascade_env(declarations, dark, darwin)
        resolve = resolver_for(env)
        rust_rows = rust.get(palette, {})
        token_names = sorted(set(env) | set(rust_rows))
        entries: dict[str, object] = {}
        counts = {"match": 0, "mismatch": 0, "missing_in_rust": 0, "absent_in_css_but_present_in_rust": 0, "css_unresolved": 0}
        for token in token_names:
            css_error = None
            css_color = None
            if token in env:
                try:
                    css_color = resolve(env[token])
                except ValueError as exc:
                    css_error = str(exc)
            rust_row = rust_rows.get(token)
            rust_color = tuple(rust_row["rgba"]) if rust_row else None  # type: ignore[arg-type]
            if css_error:
                status = "css_unresolved"
            elif css_color is not None and rust_color is not None:
                delta = max(abs(a - b) for a, b in zip(css_color, rust_color))
                status = "match" if delta <= 0.00001 else "mismatch"
            elif css_color is not None:
                delta = None
                status = "missing_in_rust"
            else:
                delta = None
                status = "absent_in_css_but_present_in_rust"
            counts[status] += 1
            winner = winners.get(token)
            entry = {
                "status": status,
                "css": None if css_color is None else {"rgba": [round(x, 8) for x in css_color], "text": env.get(token), "source_line": winner.line if winner else None, "source_selector": winner.selector if winner else None},
                "rust": None if rust_row is None else {"rgba": rust_row["rgba"], "field": rust_row["field"], "line": rust_row["line"]},
                "max_abs_delta": None if status not in {"match", "mismatch"} else max(abs(a - b) for a, b in zip(css_color, rust_color)),  # type: ignore[arg-type]
                "error": css_error,
            }
            entries[token] = entry
            all_rows.append({"palette": palette, "token": token, **entry})
        output_palettes[palette] = {
            "selector_context": selector_description,
            "counts": counts,
            "tokens": entries,
        }
    return {
        "inputs": {"css": str(css_path), "rust": str(rust_path)},
        "method": {
            "css": "cascade custom properties by selector specificity and source order; resolve var(), rgb/rgba legacy and modern slash-alpha syntax, hex, white/black/transparent, and two-item srgb color-mix() using premultiplied channels",
            "rust": "parse generated Palette consts in rust/crates/ui-prelude/src/generated/tokens.rs",
            "match_tolerance_max_abs_channel_delta": 0.00001,
        },
        "palettes": output_palettes,
        "rows": all_rows,
    }


def write_outputs(report: dict[str, object], out_dir: Path) -> tuple[Path, Path]:
    json_path = out_dir / "theme-token-diff.json"
    csv_path = out_dir / "theme-token-diff.csv"
    slim = {k: v for k, v in report.items() if k != "rows"}
    json_path.write_text(json.dumps(slim, indent=2, sort_keys=True) + "\n")
    with csv_path.open("w", newline="") as fh:
        writer = csv.writer(fh)
        writer.writerow(["palette", "token", "status", "css_rgba", "rust_rgba", "max_abs_delta", "css_line", "rust_line", "css_text"])
        for row in report["rows"]:  # type: ignore[index]
            css = row["css"] or {}
            rust = row["rust"] or {}
            writer.writerow([
                row["palette"],
                row["token"],
                row["status"],
                "" if not css else fmt(css["rgba"]),
                "" if not rust else fmt(rust["rgba"]),
                "" if row["max_abs_delta"] is None else f'{row["max_abs_delta"]:.8f}',
                "" if not css else css["source_line"],
                "" if not rust else rust["line"],
                "" if not css else css["text"],
            ])
    return json_path, csv_path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--css", type=Path, default=Path("/Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/styles/design-platform.css"))
    parser.add_argument("--rust", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui/rust/crates/ui-prelude/src/generated/tokens.rs"))
    parser.add_argument("--out-dir", type=Path, default=Path(__file__).resolve().parent)
    args = parser.parse_args()
    report = compare(args.css, args.rust)
    json_path, csv_path = write_outputs(report, args.out_dir)
    counts = {name: data["counts"] for name, data in report["palettes"].items()}  # type: ignore[index]
    print(json.dumps({"json": str(json_path), "csv": str(csv_path), "counts": counts}, indent=2, sort_keys=True))
    bad = sum(c["mismatch"] + c["missing_in_rust"] + c["css_unresolved"] for c in counts.values())
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
