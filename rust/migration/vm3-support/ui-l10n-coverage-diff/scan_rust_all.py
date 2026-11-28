#!/usr/bin/env python3
"""Generic scan of Rust client crates for locale tables of every known shape.

Shapes covered:
1. pair tables:   (pub) (const|static) NAME: &[(&str, &str)] = &[ ("key","msg"), ... ];
2. triple tables: rows like ("lang", "key", "msg") inside any MESSAGES table;
3. key arrays:    (pub) const KEYS: [&str; N] = [ "key", ... ];

Appends "scanned_tables" to rust_inventory.json. Keys in shape 2/3 carry the
file path so downstream attribution can map them to namespaces.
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
scanned = {}

pair_pat = re.compile(r"\(\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,?\s*\)", re.S)
triple_pat = re.compile(r"\(\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,?\s*\)", re.S)
LANGIDS = {"zh", "en", "ja", "es", "fr", "de", "ru", "pt"}

for path in sorted((RUST_ROOT / "crates" / "client").rglob("*.rs")):
    if "target" in path.parts:
        continue
    rel = str(path.relative_to(RUST_ROOT))
    text = path.read_text(encoding="utf-8")
    file_data = {"pair_tables": {}, "triple_rows": [], "key_arrays": {}}

    # shape 1: pair tables
    for cm in re.finditer(r"(?:pub\s+)?(?:const|static)\s+(\w+)\s*:\s*&\[\(&str,\s*&str\)\]\s*=\s*&\[", text):
        name = cm.group(1)
        end = text.find("];", cm.end())
        body = text[cm.end():end if end != -1 else len(text)]
        entries = {}
        for pm in pair_pat.finditer(body):
            entries[unescape_rust(pm.group(1))] = unescape_rust(pm.group(2))
        if entries:
            file_data["pair_tables"][name] = entries

    # shape 2: triple tables (lang, key, msg) — scan MESSAGES-style arrays
    for cm in re.finditer(r"(?:pub\s+)?(?:const|static)\s+(\w*MESSAGES\w*)\s*:\s*&\[", text):
        end = text.find("];", cm.end())
        body = text[cm.end():end if end != -1 else len(text)]
        rows = []
        for tm in triple_pat.finditer(body):
            lang, key, msg = (unescape_rust(g) for g in tm.groups())
            if lang.lower() in LANGIDS:
                rows.append({"lang": lang.lower(), "key": key, "msg": msg})
        if rows:
            file_data["triple_rows"].append({"const": cm.group(1), "rows": rows})

    # shape 3: key arrays
    for cm in re.finditer(r"(?:pub\s+)?const\s+(\w*KEYS\w*)\s*:\s*\[&str;", text):
        end = text.find("];", cm.end())
        body = text[cm.end():end if end != -1 else len(text)]
        keys = [unescape_rust(m.group(1)) for m in re.finditer(STRING, body)]
        if keys:
            file_data["key_arrays"][cm.group(1)] = keys

    if file_data["pair_tables"] or file_data["triple_rows"] or file_data["key_arrays"]:
        scanned[rel] = file_data

inventory["scanned_tables"] = scanned
INV.write_text(json.dumps(inventory, indent=1, ensure_ascii=False))
for rel, d in scanned.items():
    print(rel, "pairs:", {k: len(v) for k, v in d["pair_tables"].items()},
          "triples:", sum(len(t["rows"]) for t in d["triple_rows"]),
          "key_arrays:", {k: len(v) for k, v in d["key_arrays"].items()})
