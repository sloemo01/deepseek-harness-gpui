#!/usr/bin/env python3
"""Validate the composer/markdown contract artifacts and scan static GPUI evidence.

This is intentionally source-only validation: it does not compile Rust or TypeScript and
does not mutate either checkout. Static marker hits are evidence for review triage, not
proof of behavioral parity.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import sys
from pathlib import Path
from typing import Any

STATUSES = {
    "implemented-primitive",
    "partial-primitive",
    "missing-integration",
    "missing",
    "divergent",
    "unverified",
}

REQUIRED_MATRIX_COLUMNS = {
    "id",
    "area",
    "contract_item",
    "oracle_expectation",
    "oracle_evidence",
    "gpui_current",
    "gpui_evidence",
    "parity_status",
    "validation_method",
    "fixture_ids",
}

STATIC_MARKERS = {
    "rust/crates/ui-prelude/src/composer.rs": [
        "pub struct Draft",
        "pub fn insert(&mut self, text: &str) -> bool",
        "text.replace(\"\\r\\n\", \"\\n\").replace('\\r', \"\\n\")",
        "pub fn range_from_utf16",
        "pub fn commit_text",
        "pub fn mark_text",
        "pub fn finish_composition",
        "const HISTORY_LIMIT: usize = 100",
        "pub struct EnterGesture",
        "pub enum EnterAction",
    ],
    "rust/crates/ui-prelude/src/composer_view.rs": [
        "pub enum ComposerInputEvent",
        "pub struct ComposerInput",
        "set_can_submit",
        "set_enter_arbitration",
        "cx.read_from_clipboard()",
        "impl EntityInputHandler for ComposerInput",
        "replace_and_mark_text_in_range",
        "input.placeholder.clone()",
        "paint_selection",
    ],
    "rust/crates/ui-prelude/src/markdown.rs": [
        "Options::ENABLE_TABLES",
        "Options::ENABLE_STRIKETHROUGH",
        "Options::ENABLE_TASKLISTS",
        "Options::ENABLE_FOOTNOTES",
        "Options::ENABLE_GFM",
        "Event::InlineMath(_) | Event::DisplayMath(_) => continue",
        "pub struct StreamingMarkdown",
        "document_links",
        "self.tail.len() <= 2",
        "pub fn settle(&mut self)",
    ],
}

ABSENT_MARKERS = {
    "rust/crates/ui-prelude/src/markdown.rs": [
        "cjkFriendlyStrong",
        "windowsPathDestinations",
        "recoverLocalImages",
        "parseGfmWithMath",
        "sanitizeUrl",
        "openExternalLink",
        "openFile",
        "StreamingHighlightSession",
        "parseDiffFence",
        "KaTeX",
    ],
    "rust/crates/ui-prelude/src/composer_view.rs": [
        "dragenter",
        "dragover",
        "webkitGetAsEntry",
        "data-composer-card",
        "recallHistory",
        "steerQueue",
        "busyEnter",
        "U+FFFC",
    ],
}


def load_json(path: Path) -> Any:
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def load_matrix(path: Path) -> list[dict[str, str]]:
    with path.open("r", encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle))


def collect_fixture_ids(value: Any) -> set[str]:
    found: set[str] = set()
    if isinstance(value, dict):
        fixture_id = value.get("id")
        if isinstance(fixture_id, str) and fixture_id.startswith("FX-"):
            found.add(fixture_id)
        for child in value.values():
            found.update(collect_fixture_ids(child))
    elif isinstance(value, list):
        for child in value:
            found.update(collect_fixture_ids(child))
    return found


def scan_marker(path: Path, marker: str) -> dict[str, Any]:
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return {"present": False, "lines": [], "file_missing": True}
    hits = [index for index, line in enumerate(lines, start=1) if marker in line]
    return {"present": bool(hits), "lines": hits, "file_missing": False}


def scan_static(gpui_root: Path) -> dict[str, Any]:
    report: dict[str, Any] = {"markers": {}, "absent_markers": {}, "integration_references": {}}
    for rel, markers in STATIC_MARKERS.items():
        path = gpui_root / rel
        report["markers"][rel] = {marker: scan_marker(path, marker) for marker in markers}
    for rel, markers in ABSENT_MARKERS.items():
        path = gpui_root / rel
        report["absent_markers"][rel] = {marker: scan_marker(path, marker) for marker in markers}

    references: dict[str, list[str]] = {"ComposerInput": [], "StreamingMarkdown": []}
    crates = gpui_root / "rust" / "crates"
    if crates.is_dir():
        for root, dirs, files in os.walk(crates):
            dirs[:] = [d for d in dirs if d not in {".git", "target"}]
            for filename in files:
                if not filename.endswith(".rs"):
                    continue
                path = Path(root) / filename
                rel = path.relative_to(gpui_root).as_posix()
                if rel.startswith("rust/crates/ui-prelude/src/"):
                    continue
                try:
                    text = path.read_text(encoding="utf-8")
                except UnicodeDecodeError:
                    continue
                for needle in references:
                    if needle in text:
                        references[needle].append(rel)
    report["integration_references"] = references
    return report


def validate_artifacts(lane_dir: Path) -> tuple[dict[str, Any], list[str]]:
    errors: list[str] = []
    matrix_path = lane_dir / "validation-matrix.csv"
    fixtures_path = lane_dir / "fixtures.json"
    matrix = load_matrix(matrix_path)
    fixtures = load_json(fixtures_path)

    if not matrix:
        errors.append("validation-matrix.csv has no rows")
    columns = set(matrix[0]) if matrix else set()
    missing_columns = sorted(REQUIRED_MATRIX_COLUMNS - columns)
    if missing_columns:
        errors.append(f"validation-matrix.csv missing columns: {missing_columns}")

    ids = [row.get("id", "") for row in matrix]
    duplicate_ids = sorted({item for item in ids if ids.count(item) > 1})
    if duplicate_ids:
        errors.append(f"duplicate matrix ids: {duplicate_ids}")
    bad_statuses = sorted({row.get("parity_status", "") for row in matrix} - STATUSES)
    if bad_statuses:
        errors.append(f"unknown parity statuses: {bad_statuses}")

    fixture_ids = collect_fixture_ids(fixtures)
    referenced = {
        fixture_id
        for row in matrix
        for fixture_id in (part.strip() for part in row.get("fixture_ids", "").split(";"))
        if fixture_id
    }
    missing_fixtures = sorted(referenced - fixture_ids)
    unused_fixtures = sorted(fixture_ids - referenced)

    oracle_paths = fixtures.get("paths", {}).get("oracle_checkout")
    gpui_paths = fixtures.get("paths", {}).get("gpui_checkout")
    structure = {
        "matrix_rows": len(matrix),
        "matrix_areas": sorted({row.get("area", "") for row in matrix}),
        "status_counts": {
            status: sum(1 for row in matrix if row.get("parity_status") == status)
            for status in sorted(STATUSES)
        },
        "fixture_count": len(fixture_ids),
        "referenced_fixture_count": len(referenced),
        "missing_fixture_ids": missing_fixtures,
        "unused_fixture_ids": unused_fixtures,
        "oracle_checkout_declared": oracle_paths,
        "gpui_checkout_declared": gpui_paths,
    }
    return structure, errors


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--lane-dir", type=Path, default=Path(__file__).resolve().parent)
    parser.add_argument("--gpui-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument("--output", type=Path)
    parser.add_argument("--strict-static", action="store_true", help="fail when expected current primitive markers are absent")
    args = parser.parse_args(argv)

    structure, errors = validate_artifacts(args.lane_dir)
    static = scan_static(args.gpui_root)
    missing_expected = []
    for rel, markers in static["markers"].items():
        for marker, hit in markers.items():
            if not hit["present"]:
                missing_expected.append({"file": rel, "marker": marker})
    unexpected_present = []
    for rel, markers in static["absent_markers"].items():
        for marker, hit in markers.items():
            if hit["present"]:
                unexpected_present.append({"file": rel, "marker": marker, "lines": hit["lines"]})

    report = {
        "schema": "dsh-vm3-ui-composer-markdown-validation/v1",
        "artifact_structure": structure,
        "artifact_errors": errors,
        "static_scan": static,
        "missing_expected_primitive_markers": missing_expected,
        "unexpected_absent_marker_hits": unexpected_present,
        "interpretation": {
            "artifact_errors": "must be empty for the artifacts themselves to be trustworthy",
            "missing_expected_primitive_markers": "nonzero means current GPUI primitive evidence regressed or moved",
            "unexpected_absent_marker_hits": "nonzero may mean new parity work landed; review before updating status",
        },
    }
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output is not None:
        args.output.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)

    if errors or (args.strict_static and missing_expected):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
