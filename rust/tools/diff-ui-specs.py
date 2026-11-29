#!/usr/bin/env python3
"""Diff two UI spec dumps (oracle vs clone) mechanically.

Matches elements by normalized text content and reports numeric differences in
geometry and computed style — no human eyeballing. Exit code 1 if any mismatch
exceeds tolerance, so it can gate CI/fleet validation.

Usage: diff-ui-specs.py oracle.json clone.json [--tol-px 2] [--report out.md]
"""
import json
import sys


def norm(text):
    return " ".join((text or "").split())[:80].lower()


def load(path):
    with open(path) as f:
        return json.load(f)


def style_number(value):
    if not isinstance(value, str) or not value.endswith("px"):
        return None
    try:
        return float(value[:-2])
    except ValueError:
        return None


def compare_rows(oracle_row, clone_row, tol):
    deltas = []
    for key in ("x", "y", "w", "h"):
        ov, cv = oracle_row["rect"].get(key), clone_row["rect"].get(key)
        if ov is not None and cv is not None and abs(ov - cv) > tol:
            deltas.append((f"rect.{key}", ov, cv, abs(ov - cv)))
    for prop in sorted(set(oracle_row["style"]) | set(clone_row["style"])):
        ov = oracle_row["style"].get(prop)
        cv = clone_row["style"].get(prop)
        if ov == cv:
            continue
        on, cn = style_number(ov or ""), style_number(cv or "")
        if on is not None and cn is not None:
            if abs(on - cn) > tol:
                deltas.append((prop, ov, cv, abs(on - cn)))
        elif prop in ("fontFamily",):
            continue  # font stacks serialize differently; compare family presence manually
        else:
            deltas.append((prop, ov, cv, None))
    return deltas


def main():
    oracle_path, clone_path = sys.argv[1], sys.argv[2]
    tol = 2.0
    report_path = None
    args = sys.argv[3:]
    for i, a in enumerate(args):
        if a == "--tol-px" and i + 1 < len(args):
            tol = float(args[i + 1])
        if a == "--report" and i + 1 < len(args):
            report_path = args[i + 1]
    oracle = load(oracle_path)
    clone = load(clone_path)
    oracle_texts = {}
    for row in oracle["elements"]:
        t = norm(row.get("text"))
        if t:
            oracle_texts.setdefault(t, row)
    matched, missing, diffs = 0, 0, []
    for row in clone["elements"]:
        t = norm(row.get("text"))
        if not t:
            continue
        oracle_row = oracle_texts.get(t)
        if not oracle_row:
            missing += 1
            diffs.append({"text": t, "issue": "missing-in-oracle-or-unmatched", "clone_rect": row["rect"]})
            continue
        matched += 1
        for prop, ov, cv, mag in compare_rows(oracle_row, row, tol):
            diffs.append({"text": t, "prop": prop, "oracle": ov, "clone": cv, "delta": mag})
    oracle_only = len(oracle_texts) - matched
    lines = [
        f"# UI spec diff",
        f"",
        f"- matched elements: {matched}",
        f"- clone-only/unmatched: {missing}",
        f"- oracle-only text rows: {max(oracle_only, 0)}",
        f"- numeric/style deltas: {len(diffs)}",
        f"",
    ]
    for d in diffs[:200]:
        if "issue" in d:
            lines.append(f"- `{d['text'][:50]}`: {d['issue']}")
        else:
            mag = f" (delta {d['delta']:.1f}px)" if isinstance(d.get("delta"), (int, float)) else ""
            lines.append(f"- `{d['text'][:50]}` {d['prop']}: oracle={d['oracle']} clone={d['clone']}{mag}")
    report = "\n".join(lines)
    if report_path:
        with open(report_path, "w") as f:
            f.write(report)
    print(report[:1500])
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
