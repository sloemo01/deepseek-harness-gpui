#!/usr/bin/env python3
"""Extract locale rows and per-unit dictionary keys from the Rust/GPUI rewrite.

Sources:
- rust/crates/ui-prelude/src/generated/locales.rs — generated (ns, lang, key, msg) rows.
- any rust/crates/**/locales.rs or locale.rs — hand-written static copy tables
  (pub const EN/ZH/...: &[(&str, &str)]).

Outputs rust_inventory.json.
"""
import json
import pathlib
import re
import sys

RUST_ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/devin/repos/deepseek-harness-gpui/rust")
OUT = pathlib.Path(__file__).resolve().parent / "rust_inventory.json"


def unescape_rust(s):
    out = ""
    i = 0
    while i < len(s):
        if s[i] == "\\" and i + 1 < len(s):
            c = s[i + 1]
            mapping = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", '"': '"', "'": "'", "0": "\x00"}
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


STRING = r'"((?:[^"\\]|\\.)*)"'

inventory = {"generated_rows": [], "unit_files": {}, "hardcoded_note": None}

# 1. generated table
gen = RUST_ROOT / "crates/ui-prelude/src/generated/locales.rs"
if gen.exists():
    text = gen.read_text(encoding="utf-8")
    pat = re.compile(
        r"\(\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,?\s*\)",
        re.S,
    )
    for m in pat.finditer(text):
        ns, lang, key, msg = (unescape_rust(g) for g in m.groups())
        inventory["generated_rows"].append({"ns": ns, "lang": lang, "key": key, "msg": msg})

# 2. per-unit locale files
crates = RUST_ROOT / "crates"
pair_pat = re.compile(r"\(\s*" + STRING + r"\s*,\s*" + STRING + r"\s*,?\s*\)", re.S)
for path in sorted(crates.rglob("*.rs")):
    if "target" in path.parts:
        continue
    if path.name not in ("locales.rs", "locale.rs") or "generated" in path.parts:
        continue
    if path.samefile(gen) if gen.exists() else False:
        continue
    rel = str(path.relative_to(RUST_ROOT))
    text = path.read_text(encoding="utf-8")
    consts = {}
    for cm in re.finditer(r"(?:pub\s+)?(?:const|static)\s+(\w+)\s*:\s*&\[\(&str,\s*&str\)\]\s*=\s*&\[", text):
        name = cm.group(1)
        # find matching closing '];'
        start = cm.end()
        end = text.find("];", start)
        body = text[start:end if end != -1 else len(text)]
        entries = {}
        for pm in pair_pat.finditer(body):
            entries[unescape_rust(pm.group(1))] = unescape_rust(pm.group(2))
        consts[name] = entries
    if consts:
        inventory["unit_files"][rel] = consts

OUT.write_text(json.dumps(inventory, indent=1, ensure_ascii=False))
langs = sorted({r["lang"] for r in inventory["generated_rows"]})
nss = sorted({r["ns"] for r in inventory["generated_rows"]})
print(f"generated rows: {len(inventory['generated_rows'])}; ns={nss}; langs={langs}; unit files: {len(inventory['unit_files'])}")
