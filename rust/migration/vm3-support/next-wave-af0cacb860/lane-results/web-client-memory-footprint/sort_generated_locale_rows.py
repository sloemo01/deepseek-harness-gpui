#!/usr/bin/env python3
"""Mechanically sort the committed generated locale rows without changing text.

The full TypeScript oracle checkout available on this VM has no built
`lib/types` locale modules, so gen_assets.py cannot be rerun end-to-end here.
This script preserves every generated tuple chunk byte-for-byte and only
reorders the chunks by their `(namespace, language, key)` strings, matching the
ordering now emitted by gen_assets.py.
"""
import json
import pathlib
import re
import sys

path = pathlib.Path(sys.argv[1])
lines = path.read_text().splitlines(keepends=True)
start = next(i for i, line in enumerate(lines) if "pub const MESSAGES" in line)
end = next(i for i in range(start + 1, len(lines)) if lines[i].startswith("];"))
prefix = lines[: start + 1]
rows_lines = lines[start + 1 : end]
suffix = lines[end:]

chunks = []
current = None
for line in rows_lines:
    if line.startswith("    ("):
        if current is not None:
            raise SystemExit("nested tuple start in generated rows")
        current = [line]
        if line.rstrip().endswith("),") and line.count("(") == line.count(")"):
            chunks.append("".join(current))
            current = None
    elif current is not None:
        current.append(line)
        if line.startswith("    ),"):
            chunks.append("".join(current))
            current = None
    elif line.strip():
        raise SystemExit(f"unexpected generated row line: {line!r}")
if current is not None:
    raise SystemExit("unterminated generated tuple")

rows = []
for chunk in chunks:
    strings = re.findall(r'"(?:\\.|[^"\\])*"', chunk, re.S)
    if len(strings) != 4:
        raise SystemExit(f"expected four strings in tuple: {chunk[:120]!r}")
    values = [json.loads(value) for value in strings]
    rows.append((tuple(values[:3]), chunk))

keys = [key for key, _ in rows]
if len(keys) != len(set(keys)):
    raise SystemExit("duplicate generated locale lookup keys")
if keys == sorted(keys):
    print(f"already sorted: {len(rows)} rows")
    raise SystemExit(0)

ordered = sorted(rows, key=lambda row: row[0])
path.write_text("".join(prefix) + "".join(chunk for _, chunk in ordered) + "".join(suffix))
print(f"sorted {len(rows)} rows")
