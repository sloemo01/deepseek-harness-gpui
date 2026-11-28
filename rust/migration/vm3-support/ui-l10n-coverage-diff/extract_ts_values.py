#!/usr/bin/env python3
"""Extract key -> value pairs from specific TypeScript locale dictionary files.

Unlike extract_ts.py (inventory of keys), this captures message values for the
exact files that feed the Rust generated table (common/sidebar/conversation)
so drift in message text can be detected. Values that reference constants are
resolved one level deep when the constant is a string literal in the same file;
otherwise recorded as {"ref": expr}.

Usage: extract_ts_values.py <ts_repo_root> <out.json> <relpath1> [relpath2 ...]
Each relpath is a dict file; languages are auto-detected per exported const.
"""
import json
import pathlib
import re
import sys

TS_ROOT = pathlib.Path(sys.argv[1])
OUT = pathlib.Path(sys.argv[2])
FILES = sys.argv[3:]


def strip_and_scan(text):
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        ch = text[i]
        if ch in "'\"`":
            quote = ch
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == quote:
                    break
                j += 1
            for k in range(i + 1, min(j, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
        elif ch == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            if j == -1:
                j = n
            for k in range(i, j):
                out[k] = " "
            i = j
        elif ch == "/" and i + 1 < n and text[i + 1] == "*":
            j = text.find("*/", i + 2)
            j = n if j == -1 else j + 2
            for k in range(i, j):
                if out[k] != "\n":
                    out[k] = " "
            i = j
        else:
            i += 1
    return "".join(out)


def unquote(s):
    """Decode a TS string literal body (single/double-quoted, no template)."""
    out = ""
    i = 0
    while i < len(s):
        if s[i] == "\\" and i + 1 < len(s):
            c = s[i + 1]
            mapping = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", "'": "'", '"': '"', "`": "`"}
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


def parse_file(path):
    text = path.read_text(encoding="utf-8")
    cleaned = strip_and_scan(text)
    result = {"consts": {}, "dicts": {}}
    # plain string constants: const X = 'value'
    for m in re.finditer(r"const\s+(\w+)\s*=\s*'((?:[^'\\]|\\.)*)'", text):
        result["consts"][m.group(1)] = unquote(m.group(2))
    for m in re.finditer(r"export\s+const\s+(\w+)\s*(?::[^=]+)?=\s*\{", cleaned):
        name = m.group(1)
        depth = 1
        i = m.end()
        while i < len(cleaned) and depth > 0:
            if cleaned[i] == "{":
                depth += 1
            elif cleaned[i] == "}":
                depth -= 1
            i += 1
        body_orig = text[m.end() - 1:i]
        body_clean = cleaned[m.end() - 1:i]
        entries = {}
        d = 0
        k = 0
        while k < len(body_clean):
            ch = body_clean[k]
            if ch == "{":
                d += 1
            elif ch == "}":
                d -= 1
            elif d == 1 and ch in "'\"":
                e = k + 1
                while e < len(body_orig):
                    if body_orig[e] == "\\":
                        e += 2
                        continue
                    if body_orig[e] == ch:
                        break
                    e += 1
                after = body_clean[e + 1:e + 8]
                if re.match(r"\s*:", after):
                    key = unquote(body_orig[k + 1:e])
                    # value: from after ':' to next depth-1 ',' or end
                    vstart = e + 1 + after.index(":")
                    vstart = e + 1 + re.match(r"\s*:", after).end() - 1
                    # scan value in original, respecting strings
                    vd = 0
                    j = vstart + 1
                    while j < len(body_orig):
                        c2 = body_orig[j]
                        if c2 in "'\"`":
                            q = c2
                            jj = j + 1
                            while jj < len(body_orig):
                                if body_orig[jj] == "\\":
                                    jj += 2
                                    continue
                                if body_orig[jj] == q:
                                    break
                                jj += 1
                            j = jj + 1
                            continue
                        if c2 in "{[":
                            vd += 1
                        elif c2 in "}]":
                            if vd == 0 and c2 == "}":
                                break
                            vd -= 1
                        elif c2 == "," and vd == 0:
                            break
                        j += 1
                    vexpr = body_orig[vstart + 1:j].strip()
                    if re.fullmatch(r"'((?:[^'\\]|\\.)*)'", vexpr, re.S):
                        entries[key] = {"value": unquote(re.fullmatch(r"'((?:[^'\\]|\\.)*)'", vexpr, re.S).group(1))}
                    elif re.fullmatch(r'"((?:[^"\\]|\\.)*)"', vexpr, re.S):
                        entries[key] = {"value": unquote(re.fullmatch(r'"((?:[^"\\]|\\.)*)"', vexpr, re.S).group(1))}
                    else:
                        entries[key] = {"ref": vexpr}
                    k = j
                    continue
                k = e + 1
                continue
            k += 1
        if entries:
            result["dicts"][name] = entries
    return result


out = {}
for rel in FILES:
    path = TS_ROOT / rel
    data = parse_file(path)
    # resolve one-level refs
    for name, entries in data["dicts"].items():
        for key, ent in entries.items():
            if "ref" in ent and ent["ref"] in data["consts"]:
                ent["value"] = data["consts"][ent["ref"]]
                ent["resolved"] = True
                del ent["ref"]
    out[rel] = data["dicts"]

OUT.write_text(json.dumps(out, indent=1, ensure_ascii=False))
print(f"wrote {OUT}: {sum(len(v) for f in out.values() for v in f.values())} entries across {len(out)} files")
