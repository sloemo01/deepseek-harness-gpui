#!/usr/bin/env python3
"""Validate exact u159a locale-table parity against the TypeScript oracle.

Uses Node's type stripping only to evaluate the oracle data module. It performs
no TypeScript or Rust compilation and writes nothing outside the requested
output path.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
from pathlib import Path

LANGUAGES = ["zh", "en", "ja", "es", "fr", "de", "ru", "pt"]


def oracle_data(path: Path) -> dict[str, object]:
    script = (
        "import * as L from " + json.dumps(str(path)) + ";"
        "const out={};"
        "for (const k of ['zh','en','ja','es','fr','de','ru','pt']) out[k]=L[k];"
        "out.INSTALL_GIT_EXAMPLE=L.INSTALL_GIT_EXAMPLE;"
        "out.INSTALL_PATH_EXAMPLE=L.INSTALL_PATH_EXAMPLE;"
        "console.log(JSON.stringify(out));"
    )
    proc = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        check=True,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return json.loads(proc.stdout)


def rust_string(line: str) -> str | None:
    text = line.strip()
    if not text.startswith('"'):
        return None
    if text.endswith(","):
        text = text[:-1]
    try:
        value = json.loads(text)
    except json.JSONDecodeError:
        return None
    return value if isinstance(value, str) else None


def rust_dictionaries(path: Path) -> dict[str, list[str]]:
    lines = path.read_text(encoding="utf-8").splitlines()
    result: dict[str, list[str]] = {}
    current: str | None = None
    for line in lines:
        match = re.match(r"pub static (ZH|EN|JA|ES|FR|DE|RU|PT): \[&str; KEY_COUNT\] = \[", line.strip())
        if match:
            current = match.group(1).lower()
            result[current] = []
            continue
        if current is not None and line.strip() == "];":
            current = None
            continue
        if current is not None:
            value = rust_string(line)
            if value is not None:
                result[current].append(value)
    return result


def rust_keys(path: Path) -> list[str]:
    keys = []
    in_enum = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("pub enum PluginManagerLocaleKey"):
            in_enum = True
            continue
        if in_enum and line.startswith("}"):
            break
        if in_enum:
            match = re.match(r"\s*/// `([^`]+)`", line)
            if match:
                keys.append(match.group(1))
    return keys


def rust_constant(path: Path, name: str) -> str | None:
    match = re.search(
        r"pub const " + re.escape(name) + r": &str = (\"(?:[^\"\\]|\\.)*\");",
        path.read_text(encoding="utf-8"),
    )
    return json.loads(match.group(1)) if match else None


def validate(oracle_root: Path, rust_root: Path) -> dict[str, object]:
    oracle_path = oracle_root / "packages/client/ui-plugin-manager/src/client/locales.ts"
    dictionaries_path = rust_root / "rust/crates/client/ui-plugin-manager/src/units/u159a/dictionaries.rs"
    keys_path = rust_root / "rust/crates/client/ui-plugin-manager/src/units/u159a/keys.rs"
    oracle = oracle_data(oracle_path)
    rust = rust_dictionaries(dictionaries_path)
    oracle_keys = list(oracle["zh"].keys())
    key_order_equal = rust_keys(keys_path) == oracle_keys
    language_results = {}
    all_equal = key_order_equal
    for language in LANGUAGES:
        expected = [oracle[language][key] for key in oracle_keys]
        actual = rust.get(language, [])
        mismatch_indexes = [index for index, pair in enumerate(zip(expected, actual)) if pair[0] != pair[1]]
        equal = actual == expected
        all_equal = all_equal and equal
        language_results[language] = {
            "exact_key_ordered_messages_equal": equal,
            "oracle_count": len(expected),
            "rust_count": len(actual),
            "mismatch_indexes": mismatch_indexes[:20],
        }
    constants = {
        name: {
            "oracle": oracle[name],
            "rust": rust_constant(dictionaries_path, name),
            "equal": rust_constant(dictionaries_path, name) == oracle[name],
        }
        for name in ["INSTALL_GIT_EXAMPLE", "INSTALL_PATH_EXAMPLE"]
    }
    all_equal = all_equal and all(item["equal"] for item in constants.values())
    return {
        "schema": "u159a-locale-parity-v1",
        "oracle_path": str(oracle_path),
        "rust_dictionaries_path": str(dictionaries_path),
        "rust_keys_path": str(keys_path),
        "key_count": len(oracle_keys),
        "rust_key_order_matches_oracle_zh_order": key_order_equal,
        "languages": language_results,
        "constants": constants,
        "exact_locale_data_parity": all_equal,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle-root", default="/Users/devin/repos/deepseek-harness")
    parser.add_argument("--rust-root", default="/Users/devin/repos/deepseek-harness-gpui")
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    result = validate(Path(args.oracle_root), Path(args.rust_root))
    Path(args.output).write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({"exact_locale_data_parity": result["exact_locale_data_parity"], "key_count": result["key_count"]}))


if __name__ == "__main__":
    main()
