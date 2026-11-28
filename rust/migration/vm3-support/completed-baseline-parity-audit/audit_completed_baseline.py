#!/usr/bin/env python3
"""Static inventory audit for the completed-baseline GPUI migration units.

This script is intentionally read-only. It does not compile either tree and it
reports facts plus explicit heuristics; it does not prove runtime parity.
"""
from __future__ import annotations

import argparse
import json
import os
import re
from pathlib import Path
from typing import Iterable

UNIT_IDS = [
    "u001", "u002", "u003", "u004a",
    "u152b", "u152c", "u153a", "u153b", "u153c",
    "u154a", "u154b", "u154c", "u155a", "u155b", "u155c",
    "u159a", "u160a", "u168a",
]

TS_EXPORT_RE = re.compile(
    r"^\s*export\s+(?:async\s+)?(?:default\s+)?(?:abstract\s+)?"
    r"(?:class|function|const|let|var|interface|type|enum)\s+([A-Za-z_$][\w$]*)",
    re.MULTILINE,
)
TS_EXPORT_LIST_RE = re.compile(r"^\s*export\s*\{([^}]+)\}", re.MULTILINE | re.DOTALL)
RUST_PUB_RE = re.compile(
    r"^\s*pub(?:\([^)]*\))?\s+(?:async\s+)?(?:fn|struct|enum|trait|type|const|static)\s+([A-Za-z_][\w]*)",
    re.MULTILINE,
)
RUST_TRAIT_RE = re.compile(r"^\s*pub\s+trait\s+([A-Za-z_][\w]*)", re.MULTILINE)
# Case-sensitive English markers. A case-insensitive TODO search false-positives
# on Spanish/Portuguese localized words such as "todos".
MARKER_RE = re.compile(r"\bTODO\b|\bFIXME\b|todo!|unimplemented!")


def snake_words(name: str) -> set[str]:
    name = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name).lower()
    return {part for part in re.split(r"[_\W]+", name) if part and part not in {"type", "of"}}


def norm_symbol(name: str) -> str:
    name = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name).lower()
    return re.sub(r"[^a-z0-9]+", "", name)


def lines_of(path: Path) -> int:
    with path.open("rb") as handle:
        return sum(1 for _ in handle)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def ts_exports(text: str) -> list[str]:
    found = set(TS_EXPORT_RE.findall(text))
    for group in TS_EXPORT_LIST_RE.findall(text):
        for part in group.split(","):
            part = part.strip()
            if not part:
                continue
            # export { x as y }: use the externally visible y.
            pieces = re.split(r"\s+as\s+", part)
            name = pieces[-1].strip()
            if re.match(r"^[A-Za-z_$][\w$]*$", name):
                found.add(name)
    return sorted(found)


def rust_pub(text: str) -> list[str]:
    return sorted(set(RUST_PUB_RE.findall(text)))


def scan_markers(path: Path, suffixes: Iterable[str]) -> list[dict[str, object]]:
    hits: list[dict[str, object]] = []
    if path.suffix not in set(suffixes):
        return hits
    for number, line in enumerate(read(path).splitlines(), 1):
        if MARKER_RE.search(line):
            hits.append({"path": str(path), "line": number, "text": line.strip()[:200]})
    return hits


def audit(manifest_path: Path, oracle_root: Path, rust_root: Path) -> dict[str, object]:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    selected = [unit for unit in manifest["units"] if unit["id"] in set(UNIT_IDS)]
    scopes: list[dict[str, object]] = []
    for unit in selected:
        for package in unit["packages"]:
            target_scope = package["target_scope"]
            rust_scope = rust_root / target_scope
            oracle_files = []
            oracle_symbols: set[str] = set()
            missing_oracle_files = []
            loc_actual = 0
            for entry in package["files"]:
                rel = entry["path"]
                path = oracle_root / rel
                record = {
                    "path": rel,
                    "manifest_loc": entry["loc"],
                    "exists": path.exists(),
                }
                if path.exists():
                    actual = lines_of(path)
                    loc_actual += actual
                    record["actual_loc"] = actual
                    record["loc_delta"] = actual - int(entry["loc"])
                    if path.suffix in {".ts", ".tsx"}:
                        oracle_symbols.update(ts_exports(read(path)))
                else:
                    missing_oracle_files.append(rel)
                oracle_files.append(record)

            rust_files = []
            rust_symbols: set[str] = set()
            traits: set[str] = set()
            markers: list[dict[str, object]] = []
            rust_loc = 0
            rust_test_count = 0
            if rust_scope.exists():
                for path in sorted(rust_scope.rglob("*.rs")):
                    text = read(path)
                    count = len(text.splitlines())
                    rust_loc += count
                    rel = str(path.relative_to(rust_scope))
                    test_count = len(re.findall(r"^\s*#\[(?:tokio::)?test(?:\([^]]*\))?\]", text, re.MULTILINE))
                    rust_test_count += test_count
                    rust_files.append({"path": rel, "loc": count, "test_count": test_count})
                    rust_symbols.update(rust_pub(text))
                    traits.update(RUST_TRAIT_RE.findall(text))
                    for hit in scan_markers(path, {".rs"}):
                        hit["path"] = str(Path(target_scope) / rel)
                        markers.append(hit)
            normalized_oracle = {norm_symbol(x): x for x in oracle_symbols}
            normalized_rust = {norm_symbol(x): x for x in rust_symbols}
            overlap = sorted(set(normalized_oracle) & set(normalized_rust))
            oracle_only = sorted(normalized_oracle[x] for x in set(normalized_oracle) - set(normalized_rust))
            rust_only = sorted(normalized_rust[x] for x in set(normalized_rust) - set(normalized_oracle))
            scopes.append({
                "unit_id": unit["id"],
                "unit_part": package.get("part"),
                "target_scope": target_scope,
                "oracle_package": package["source"],
                "manifest_scope_loc": package["loc"],
                "oracle_files": oracle_files,
                "oracle_actual_loc": loc_actual,
                "missing_oracle_files": missing_oracle_files,
                "rust_exists": rust_scope.exists(),
                "rust_files": rust_files,
                "rust_loc": rust_loc,
                "rust_test_count": rust_test_count,
                "readme_exists": (rust_scope / "README.md").exists(),
                "oracle_exported_symbols": sorted(oracle_symbols),
                "rust_public_symbols": sorted(rust_symbols),
                "symbol_overlap_exact_after_case_normalization": [
                    {"normalized": key, "oracle": normalized_oracle[key], "rust": normalized_rust[key]}
                    for key in overlap
                ],
                "oracle_exports_without_same_named_rust_public_symbol": oracle_only,
                "rust_public_symbols_without_same_named_oracle_export": rust_only,
                "integration_facade_traits": sorted(traits),
                "strict_placeholder_markers": markers,
                "heuristic_notes": [
                    "Symbol comparison is only a surface heuristic: unexported oracle internals, intentionally renamed Rust ports, facades, and view-local behavior are not failures by themselves.",
                    "No compilation or runtime test was executed by this script.",
                ],
            })
    return {
        "schema": "completed-baseline-parity-inventory-v1",
        "inputs": {
            "manifest": str(manifest_path),
            "oracle_root": str(oracle_root),
            "rust_root": str(rust_root),
        },
        "unit_ids": UNIT_IDS,
        "scope_count": len(scopes),
        "scopes": scopes,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", default="/Users/devin/repos/deepseek-harness-gpui/rust/migration/manifest.json")
    parser.add_argument("--oracle-root", default="/Users/devin/repos/deepseek-harness")
    parser.add_argument("--rust-root", default="/Users/devin/repos/deepseek-harness-gpui")
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    result = audit(Path(args.manifest), Path(args.oracle_root), Path(args.rust_root))
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
