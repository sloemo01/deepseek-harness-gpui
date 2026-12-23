#!/usr/bin/env python3
"""Compare two shaped-line dumps (SHAPED lines from gpui's DSH_DUMP_LINES /
localStorage dsh-dump-lines) and report lines whose metrics or glyphs differ.

usage: compare-lines.py <reference lines.txt> <candidate lines.txt> [max]

Lines are matched by (text, font size); each target may shape a line more
than once, so the first occurrence of each key is compared.
"""
import sys


def load(path):
    lines = {}
    for raw in open(path, encoding="utf-8"):
        if "SHAPED\t" not in raw:
            continue
        fields = raw[raw.index("SHAPED\t"):].rstrip("\n").split("\t")
        if len(fields) < 7:
            continue
        _, text, size, width, ascent, descent, glyphs = fields[:7]
        lines.setdefault((text, size), (float(width), ascent, descent, glyphs.split()))
    return lines


def main():
    reference, candidate = load(sys.argv[1]), load(sys.argv[2])
    limit = int(sys.argv[3]) if len(sys.argv) > 3 else 30
    shared = sorted(set(reference) & set(candidate))
    differ = []
    for key in shared:
        a, b = reference[key], candidate[key]
        ids_a = [g.split("@")[0] for g in a[3]]
        ids_b = [g.split("@")[0] for g in b[3]]
        if abs(a[0] - b[0]) > 0.01 or ids_a != ids_b or a[1:3] != b[1:3]:
            differ.append((abs(a[0] - b[0]), key, a, b, ids_a == ids_b))
    differ.sort(key=lambda item: -item[0])
    print(f"reference {len(reference)} lines, candidate {len(candidate)}, "
          f"shared {len(shared)}, differing {len(differ)}")
    for delta, (text, size), a, b, same_ids in differ[:limit]:
        print(f"  {text} @{size}: width {a[0]:.2f} vs {b[0]:.2f} (Δ{delta:.2f})"
              f"{'' if same_ids else ', glyphs differ'}"
              f"{'' if a[1:3] == b[1:3] else f', ascent/descent {a[1]}/{a[2]} vs {b[1]}/{b[2]}'}")
    return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main())
