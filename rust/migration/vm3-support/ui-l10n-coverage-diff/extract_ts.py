#!/usr/bin/env python3
"""Extract locale dictionary keys from the TypeScript oracle checkout.

String-aware scanner: tracks single/double-quoted strings, template literals,
line and block comments, and brace depth so that `{count}` placeholders inside
messages do not corrupt object-literal depth tracking.

Outputs ts_inventory.json: per-file exported dictionary consts with their keys,
plus locale.register call sites with their namespace literals.
"""
import json
import pathlib
import re
import sys

TS_ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/devin/repos/deepseek-harness")
CLIENT = TS_ROOT / "packages" / "client"
OUT = pathlib.Path(__file__).resolve().parent / "ts_inventory.json"

LANGS = {"zh", "en", "ja", "es", "fr", "de", "ru", "pt"}


def strip_and_scan(text):
    """Yield (index, char) for structural chars outside strings/comments,
    and record positions of quote characters too (we need keys, which are
    string literals). Simpler: we produce a cleaned copy of the text where
    string *contents* are blanked but quotes are kept, and comments blanked.
    """
    out = list(text)
    i = 0
    n = len(text)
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
                if quote == "`" and text[j] == "$" and j + 1 < n and text[j + 1] == "{":
                    # template interpolation: treat contents as code — skip blanking inside
                    pass
                j += 1
            # blank contents but keep the quotes; for template literals keep ${...} code visible is
            # overkill — dictionaries here use plain strings, so blank everything inside.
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


def extract_dicts(path, text):
    """Find `export const <name> = { ... }` object literals and their depth-1 keys."""
    cleaned = strip_and_scan(text)
    dicts = {}
    for m in re.finditer(r"export\s+const\s+(\w+)\s*(?::[^=]+)?=\s*\{", cleaned):
        name = m.group(1)
        start = m.end()  # position after '{'
        depth = 1
        i = start
        keys = []
        key_start = None
        while i < len(cleaned) and depth > 0:
            ch = cleaned[i]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            elif depth == 1 and ch == "'" or depth == 1 and ch == '"':
                # a string literal at depth 1 — is it a key? Look back in original text.
                pass
            i += 1
        body_original = text[m.end() - 1:i]  # includes braces
        body_cleaned = cleaned[m.end() - 1:i]
        # keys: quoted or bare-identifier keys at depth 1 within the object body.
        depth_at = [0] * (len(body_cleaned) + 1)
        d = 0
        for pos, ch in enumerate(body_cleaned):
            depth_at[pos] = d
            if ch == "{":
                d += 1
            elif ch == "}":
                d -= 1
        depth_at[len(body_cleaned)] = d
        for km in re.finditer(r"[,\{]\s*(?:'((?:[^'\\]|\\.)*)'|\"((?:[^\"\\]|\\.)*)\"|([A-Za-z_$][\w$]*))\s*:", body_original):
            pos = km.start()
            # reject separators blanked in the cleaned copy (commas/braces inside string values)
            if body_cleaned[pos] not in ",{":
                continue
            if depth_at[pos] == 1 or (depth_at[pos] == 0 and body_cleaned[pos] == "{"):
                key = km.group(1) or km.group(2) or km.group(3)
                keys.append(key)
        if keys:
            dicts[name] = keys
    return dicts


def lang_of(name):
    low = name.lower()
    for lang in LANGS:
        if low == lang or low.endswith(lang):
            return lang
    return None


inventory = {"files": {}, "registers": [], "errors": []}

count_files = 0
for pkg in sorted(CLIENT.iterdir()):
    if not pkg.is_dir():
        continue
    for path in sorted(pkg.rglob("*.ts")):
        if "node_modules" in path.parts or "/tests/" in str(path) or path.name.endswith(".d.ts"):
            continue
        rel = str(path.relative_to(TS_ROOT))
        is_locale_file = (
            path.name == "locales.ts" or
            path.parent.name == "locales" or
            "locales" in path.name or
            (path.name == "settings.ts" and "locales" in str(path.parent))
        )
        try:
            text = path.read_text(encoding="utf-8")
        except Exception as exc:  # noqa: BLE001
            inventory["errors"].append({"file": rel, "error": str(exc)})
            continue
        dicts = extract_dicts(path, text) if is_locale_file else {}
        if dicts:
            count_files += 1
            inventory["files"][rel] = {
                "package": pkg.name,
                "dicts": {name: {"lang": lang_of(name), "keys": keys} for name, keys in dicts.items()},
            }
        # register call sites (scan all files, not only locale files)
        for rm in re.finditer(r"locale\.register\(\s*([^,]+)", text):
            arg = rm.group(1).strip()
            inventory["registers"].append({
                "file": rel,
                "package": pkg.name,
                "arg": arg,
                "ns_literal": arg.strip("'\"") if re.fullmatch(r"'[^']+'|\"[^\"]+\"", arg) else None,
                "line": text.count("\n", 0, rm.start()) + 1,
            })
        for nm in re.finditer(r"export\s+const\s+(NS|MENU_NS|MANAGER_NS|SETTINGS_NS|LOCALE_NS|COMMON_NS|namespace)\s*=\s*'([^']+)'", text):
            inventory.setdefault("ns_consts", []).append({
                "file": rel, "package": pkg.name, "ident": nm.group(1), "ns": nm.group(2),
                "line": text.count("\n", 0, nm.start()) + 1,
            })

OUT.write_text(json.dumps(inventory, indent=1, ensure_ascii=False))
print(f"files with dicts: {count_files}; registers: {len(inventory['registers'])}; wrote {OUT}")
