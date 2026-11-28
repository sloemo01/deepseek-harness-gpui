#!/usr/bin/env python3
"""Extract enum-keyed positional locale tables from the Rust rewrite.

Some units (e.g. ui-plugin-manager u159a) generate:
- keys.rs: enum whose per-variant doc comments carry the original string key
- dictionaries.rs: per-language `pub static ZH: [&str; KEY_COUNT]` arrays in
  zh key order.

Keys and messages are paired positionally (verified order: keys.rs documents
"in `zh` source-of-truth order"). Appends results to rust_inventory.json under
"enum_tables".
"""
import json
import pathlib
import re
import sys

RUST_ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/devin/repos/deepseek-harness-gpui/rust")
INV = pathlib.Path(__file__).resolve().parent / "rust_inventory.json"

STRING = r'"((?:[^"\\]|\\.)*)"'


def unescape_rust(s):
    out = ""
    i = 0
    while i < len(s):
        if s[i] == "\\" and i + 1 < len(s):
            c = s[i + 1]
            mapping = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", '"': '"', "'": "'"}
            if c in mapping:
                out += mapping[c]
                i += 2
                continue
            if c == "u" and i + 2 < len(s) and s[i + 2] == "{":
                end = s.find("}", i)
                out += chr(int(s[i + 3:end], 16))
                i = end + 1
                continue
            out += c
            i += 2
            continue
        out += s[i]
        i += 1
    return out


inventory = json.loads(INV.read_text())
inventory["enum_tables"] = {}

for keys_file in sorted((RUST_ROOT / "crates").rglob("keys.rs")):
    if "target" in keys_file.parts:
        continue
    text = keys_file.read_text(encoding="utf-8")
    # keys appear as doc comments `/// `keyname`` immediately above variants
    keys = re.findall(r"///\s+`([^`]+)`\s*\n\s*\w+,", text)
    if not keys:
        # variants may not end with comma before closing brace; try looser match
        keys = re.findall(r"///\s+`([^`]+)`", text)
    unit_dir = keys_file.parent
    dict_file = unit_dir / "dictionaries.rs"
    entry = {"keys": keys, "langs": {}, "files": {}}
    if dict_file.exists():
        dtext = dict_file.read_text(encoding="utf-8")
        for sm in re.finditer(r"pub\s+static\s+(\w+)\s*:\s*\[&str;\s*KEY_COUNT\]\s*=\s*\[", dtext):
            lang = sm.group(1)
            start = sm.end()
            end = dtext.find("\n];", start)
            if end == -1:
                end = dtext.find("];", start)
            body = dtext[start:end if end != -1 else len(dtext)]
            msgs = [unescape_rust(m.group(1)) for m in re.finditer(STRING, body)]
            entry["langs"][lang.lower()] = msgs
        entry["files"]["dictionaries"] = str(dict_file.relative_to(RUST_ROOT))
    entry["files"]["keys"] = str(keys_file.relative_to(RUST_ROOT))
    rel_unit = str(unit_dir.relative_to(RUST_ROOT))
    inventory["enum_tables"][rel_unit] = entry

INV.write_text(json.dumps(inventory, indent=1, ensure_ascii=False))
for unit, e in inventory["enum_tables"].items():
    print(unit, "keys:", len(e["keys"]), "langs:", {l: len(m) for l, m in e["langs"].items()})
