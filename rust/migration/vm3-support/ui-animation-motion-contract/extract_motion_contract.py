#!/usr/bin/env python3
"""Extract CSS motion rules and keyframes from the DeepSeek Harness web client.

This is a read-only source survey tool. It intentionally uses a small CSS block
parser rather than a browser or build pipeline so it can run on a contended VM.
It is exact for the flat CSS-module/at-rule nesting shapes present in the
oracle checkout, not a complete CSS parser.
"""

from __future__ import annotations

import argparse
import csv
import json
import pathlib
import re
from dataclasses import dataclass
from typing import Iterable

MOTION_PROPERTIES = re.compile(r"^(?:animation(?:-[a-z-]+)?|transition(?:-[a-z-]+)?)$")


@dataclass(frozen=True)
class AtContext:
    header: str
    line: int


def blank_comments_and_strings(text: str) -> str:
    """Replace comments and string contents with spaces, preserving offsets."""
    out = list(text)
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("/*", i):
            end = text.find("*/", i + 2)
            end = n if end < 0 else end + 2
            for j in range(i, end):
                if out[j] != "\n":
                    out[j] = " "
            i = end
            continue
        if text[i] in "'\"":
            quote = text[i]
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == quote:
                    j += 1
                    break
                j += 1
            # Keep the quotes so declaration splitting can still recognize a
            # string boundary, but blank their contents for structural scans.
            for k in range(i + 1, min(j, n) - 1):
                if out[k] != "\n":
                    out[k] = " "
            i = j
            continue
        i += 1
    return "".join(out)


def matching_brace(masked: str, opening: int) -> int:
    depth = 0
    for i in range(opening, len(masked)):
        if masked[i] == "{":
            depth += 1
        elif masked[i] == "}":
            depth -= 1
            if depth == 0:
                return i
    raise ValueError(f"unclosed brace at byte {opening}")


def split_declarations(body: str) -> Iterable[tuple[str, str, int]]:
    """Yield property, value, byte offset for top-level declarations."""
    start = 0
    parens = 0
    quote: str | None = None
    escaped = False
    parts: list[tuple[int, int]] = []
    for i, ch in enumerate(body):
        if quote is not None:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == quote:
                quote = None
            continue
        if ch in "'\"":
            quote = ch
        elif ch == "(":
            parens += 1
        elif ch == ")":
            parens = max(0, parens - 1)
        elif ch == ";" and parens == 0:
            parts.append((start, i))
            start = i + 1
    parts.append((start, len(body)))
    for lo, hi in parts:
        item = body[lo:hi]
        if ":" not in item:
            continue
        prop, value = item.split(":", 1)
        prop = prop.strip()
        value = " ".join(value.strip().split())
        if prop:
            prop_offset = lo + item.find(prop)
            yield prop, value, prop_offset


def line_number(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def compact(text: str) -> str:
    return " ".join(text.strip().split())


def interaction_states(selector: str) -> list[str]:
    return re.findall(r":focus-visible|:focus-within|:focus|:hover|:active", selector)


def parse_css(path: pathlib.Path, root: pathlib.Path) -> tuple[list[dict[str, object]], list[dict[str, object]], list[dict[str, object]], list[str]]:
    text = path.read_text(encoding="utf-8")
    masked = blank_comments_and_strings(text)
    rel = path.relative_to(root).as_posix()
    package = rel.split("/", 1)[0]
    rows: list[dict[str, object]] = []
    keyframes: list[dict[str, object]] = []
    interactions: list[dict[str, object]] = []
    warnings: list[str] = []

    def parse_region(lo: int, hi: int, contexts: tuple[AtContext, ...] = ()) -> None:
        pos = lo
        while pos < hi:
            while pos < hi and masked[pos].isspace() or pos < hi and masked[pos] == ";":
                pos += 1
            if pos >= hi:
                break
            start = pos
            parens = 0
            bracket = 0
            while pos < hi:
                ch = masked[pos]
                if ch == "(":
                    parens += 1
                elif ch == ")":
                    parens = max(0, parens - 1)
                elif ch == "[":
                    bracket += 1
                elif ch == "]":
                    bracket = max(0, bracket - 1)
                elif ch in "{};" and parens == 0 and bracket == 0:
                    break
                pos += 1
            if pos >= hi or masked[pos] in ";}":
                pos += 1
                continue
            prelude = compact(masked[start:pos])
            opening = pos
            closing = matching_brace(masked, opening)
            header_line = line_number(text, start)
            inner_lo = opening + 1
            inner_hi = closing
            lower = prelude.lower()
            if lower.startswith("@keyframes"):
                name = compact(prelude[len("@keyframes"):])
                steps: list[dict[str, object]] = []
                # Keyframe selectors are flat percentage/from/to blocks.
                sub_pos = inner_lo
                while sub_pos < inner_hi:
                    while sub_pos < inner_hi and masked[sub_pos].isspace():
                        sub_pos += 1
                    if sub_pos >= inner_hi:
                        break
                    sel_start = sub_pos
                    while sub_pos < inner_hi and masked[sub_pos] != "{":
                        sub_pos += 1
                    if sub_pos >= inner_hi:
                        break
                    selector = compact(text[sel_start:sub_pos])
                    step_close = matching_brace(masked, sub_pos)
                    body = text[sub_pos + 1:step_close]
                    declarations = [
                        {"property": prop, "value": value, "line": line_number(text, sub_pos + 1 + off)}
                        for prop, value, off in split_declarations(body)
                    ]
                    steps.append({"selector": selector, "line": line_number(text, sel_start), "declarations": declarations})
                    sub_pos = step_close + 1
                keyframes.append({
                    "package": package,
                    "file": rel,
                    "line": header_line,
                    "name": name,
                    "contexts": [c.header for c in contexts],
                    "steps": steps,
                })
            elif lower.startswith(("@media", "@supports", "@starting-style", "@property", "@layer")):
                parse_region(inner_lo, inner_hi, contexts + (AtContext(prelude, header_line),))
            elif lower.startswith("@"):
                # Unknown at-rule: retain descendants when it is a container.
                parse_region(inner_lo, inner_hi, contexts + (AtContext(prelude, header_line),))
            else:
                body = text[inner_lo:inner_hi]
                selector = compact(text[start:opening])
                context_headers = [c.header for c in contexts]
                declarations = list(split_declarations(body))
                states = interaction_states(selector)
                if states:
                    interactions.append({
                        "package": package,
                        "file": rel,
                        "line": header_line,
                        "selector": selector,
                        "contexts": " > ".join(context_headers),
                        "states": "|".join(dict.fromkeys(states)),
                        "declarations": json.dumps([
                            {"property": prop, "value": value, "line": line_number(text, inner_lo + off)}
                            for prop, value, off in declarations
                        ], ensure_ascii=False, separators=(",", ":")),
                        "hover_capable_context": any("(hover: hover)" in c or "hover: hover" in c for c in context_headers),
                    })
                for prop, value, off in declarations:
                    prop_l = prop.lower()
                    if MOTION_PROPERTIES.match(prop_l):
                        rows.append({
                            "package": package,
                            "file": rel,
                            "line": line_number(text, inner_lo + off),
                            "selector": selector,
                            "contexts": " > ".join(context_headers),
                            "property": prop,
                            "value": value,
                            "reduced_motion_context": any("prefers-reduced-motion: reduce" in c for c in context_headers),
                            "no_preference_context": any("no-preference" in c for c in context_headers),
                        })
                if "{" in blank_comments_and_strings(body):
                    warnings.append(f"{rel}:{header_line}: possible nested rule not fully classified")
            pos = closing + 1

    parse_region(0, len(masked))
    return rows, keyframes, interactions, warnings


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle", default="/Users/devin/repos/deepseek-harness/packages/client")
    parser.add_argument("--out", default=pathlib.Path(__file__).parent.as_posix())
    args = parser.parse_args()
    root = pathlib.Path(args.oracle).resolve()
    out = pathlib.Path(args.out).resolve()
    all_rows: list[dict[str, object]] = []
    all_keyframes: list[dict[str, object]] = []
    all_interactions: list[dict[str, object]] = []
    warnings: list[str] = []
    files = sorted(p for p in root.rglob("*.css") if "node_modules" not in p.parts)
    for path in files:
        rows, keys, interactions, warn = parse_css(path, root)
        all_rows.extend(rows)
        all_keyframes.extend(keys)
        all_interactions.extend(interactions)
        warnings.extend(warn)

    csv_path = out / "css-motion-rules.csv"
    with csv_path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=[
            "package", "file", "line", "selector", "contexts", "property", "value",
            "reduced_motion_context", "no_preference_context",
        ])
        writer.writeheader()
        writer.writerows(all_rows)

    interaction_csv_path = out / "css-interaction-state-rules.csv"
    with interaction_csv_path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=[
            "package", "file", "line", "selector", "contexts", "states", "declarations", "hover_capable_context",
        ])
        writer.writeheader()
        writer.writerows(all_interactions)

    (out / "css-keyframes.json").write_text(json.dumps({
        "oracle_root": root.as_posix(),
        "file_count": len(files),
        "motion_rule_count": len(all_rows),
        "keyframe_count": len(all_keyframes),
        "interaction_rule_count": len(all_interactions),
        "keyframes": all_keyframes,
        "parser_warnings": warnings,
    }, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    print(json.dumps({
        "css_files": len(files),
        "motion_rules": len(all_rows),
        "keyframes": len(all_keyframes),
        "interaction_rules": len(all_interactions),
        "warnings": len(warnings),
        "csv": csv_path.as_posix(),
        "interaction_csv": interaction_csv_path.as_posix(),
    }, indent=2))


if __name__ == "__main__":
    main()
