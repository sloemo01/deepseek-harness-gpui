#!/usr/bin/env python3
"""Validate the model-error/retry support artifacts.

This is intentionally structural validation only. It does not compile Rust,
mutate either checkout, or claim behavioral parity. Run from this directory or
pass the directory containing the artifacts as argv[1].
"""

from __future__ import annotations

import csv
import json
import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parent
MATRIX_PATH = ROOT / "model-error-retry-matrix.json"
CSV_PATH = ROOT / "model-error-retry-matrix.csv"
FIXTURES_PATH = ROOT / "validation-fixtures.json"
REPORT_PATH = ROOT / "validation-report.txt"

REQUIRED_ROW_FIELDS = {
    "id",
    "category",
    "title",
    "oracle_behavior",
    "oracle_evidence",
    "rust_status",
    "rust_evidence",
    "parity_gap",
    "severity",
    "verification",
    "fixture_ids",
}
VALID_STATUSES = {"missing", "partial", "partial-divergent", "present", "unknown"}
VALID_SEVERITIES = {"critical", "high", "medium", "low"}
LINE_RE = re.compile(r"^\d+(?:-\d+)?(?:,\d+(?:-\d+)?)*$|^(?:n/a)$")
ID_RE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def check_line_refs(errors: list[str], owner: str, evidence: object) -> None:
    if not isinstance(evidence, list) or not evidence:
        fail(errors, f"{owner}: evidence must be a non-empty list")
        return
    for index, item in enumerate(evidence):
        label = f"{owner}.evidence[{index}]"
        if not isinstance(item, dict):
            fail(errors, f"{label}: must be an object")
            continue
        file_name = item.get("file")
        lines = item.get("lines")
        if not isinstance(file_name, str) or not file_name:
            fail(errors, f"{label}: file must be a non-empty string")
        if not isinstance(lines, str) or not LINE_RE.match(lines):
            fail(errors, f"{label}: lines must be n/a or comma-separated line ranges, got {lines!r}")


def main() -> int:
    errors: list[str] = []
    warnings: list[str] = []

    try:
        matrix_doc = json.loads(MATRIX_PATH.read_text())
    except Exception as error:
        print(f"ERROR: cannot read matrix JSON: {error}")
        return 2
    try:
        fixture_doc = json.loads(FIXTURES_PATH.read_text())
    except Exception as error:
        print(f"ERROR: cannot read fixtures JSON: {error}")
        return 2

    if matrix_doc.get("lane") != "model-error-retry-matrix":
        fail(errors, "matrix lane mismatch")
    rows = matrix_doc.get("rows")
    if not isinstance(rows, list) or not rows:
        fail(errors, "matrix rows must be a non-empty list")
        rows = []

    fixtures = fixture_doc.get("fixtures")
    if not isinstance(fixtures, list) or not fixtures:
        fail(errors, "fixtures must be a non-empty list")
        fixtures = []

    row_ids: set[str] = set()
    for index, row in enumerate(rows):
        label = f"row[{index}]"
        if not isinstance(row, dict):
            fail(errors, f"{label}: must be an object")
            continue
        missing = REQUIRED_ROW_FIELDS - row.keys()
        if missing:
            fail(errors, f"{label}: missing fields {sorted(missing)}")
        row_id = row.get("id")
        if not isinstance(row_id, str) or not ID_RE.match(row_id):
            fail(errors, f"{label}: invalid id {row_id!r}")
        elif row_id in row_ids:
            fail(errors, f"{label}: duplicate id {row_id}")
        else:
            row_ids.add(row_id)
        if row.get("rust_status") not in VALID_STATUSES:
            fail(errors, f"{label}: invalid rust_status {row.get('rust_status')!r}")
        if row.get("severity") not in VALID_SEVERITIES:
            fail(errors, f"{label}: invalid severity {row.get('severity')!r}")
        check_line_refs(errors, f"{label}.oracle", row.get("oracle_evidence"))
        check_line_refs(errors, f"{label}.rust", row.get("rust_evidence"))
        if not isinstance(row.get("fixture_ids"), list) or not row.get("fixture_ids"):
            fail(errors, f"{label}: fixture_ids must be a non-empty list")

    fixture_ids: set[str] = set()
    for index, fixture in enumerate(fixtures):
        label = f"fixture[{index}]"
        if not isinstance(fixture, dict):
            fail(errors, f"{label}: must be an object")
            continue
        fixture_id = fixture.get("id")
        if not isinstance(fixture_id, str) or not ID_RE.match(fixture_id):
            fail(errors, f"{label}: invalid id {fixture_id!r}")
        elif fixture_id in fixture_ids:
            fail(errors, f"{label}: duplicate id {fixture_id}")
        else:
            fixture_ids.add(fixture_id)
        for key in ("kind", "input", "expected", "oracle"):
            if key not in fixture:
                fail(errors, f"{label}: missing {key}")

    for row in rows:
        if not isinstance(row, dict):
            continue
        for fixture_id in row.get("fixture_ids", []):
            if fixture_id not in fixture_ids:
                fail(errors, f"row {row.get('id')}: unknown fixture id {fixture_id!r}")

    # Every fixture should be referenced, although one fixture may serve several rows.
    unreferenced = sorted(fixture_ids - {f for r in rows if isinstance(r, dict) for f in r.get("fixture_ids", [])})
    if unreferenced:
        warnings.append("unreferenced fixtures: " + ", ".join(unreferenced))

    try:
        with CSV_PATH.open(newline="") as handle:
            csv_rows = list(csv.DictReader(handle))
    except Exception as error:
        fail(errors, f"cannot read matrix CSV: {error}")
        csv_rows = []
    if [row.get("id") for row in csv_rows] != [row.get("id") for row in rows if isinstance(row, dict)]:
        fail(errors, "CSV row ids/order do not match JSON matrix")

    oracle_root = Path(str(matrix_doc.get("oracle_checkout", "")))
    target_root = Path(str(matrix_doc.get("target_checkout", "")))
    if not oracle_root.is_dir():
        warnings.append(f"oracle checkout not present here: {oracle_root}")
    if not target_root.is_dir():
        warnings.append(f"target checkout not present here: {target_root}")
    if oracle_root.is_dir() and target_root.is_dir():
        for row in rows:
            if not isinstance(row, dict):
                continue
            for evidence_key, root in (("oracle_evidence", oracle_root), ("rust_evidence", target_root)):
                for item in row.get(evidence_key, []):
                    file_name = item.get("file") if isinstance(item, dict) else None
                    if isinstance(file_name, str) and file_name != "rust/crates/client" and not (root / file_name).is_file():
                        fail(errors, f"row {row.get('id')}: missing cited file {root / file_name}")

    critical = sum(1 for row in rows if isinstance(row, dict) and row.get("severity") == "critical")
    missing = sum(1 for row in rows if isinstance(row, dict) and row.get("rust_status") == "missing")
    partial = sum(1 for row in rows if isinstance(row, dict) and str(row.get("rust_status", "")).startswith("partial"))

    lines = [
        "model-error-retry-matrix artifact validation",
        f"rows={len(rows)} fixtures={len(fixtures)} critical={critical} missing={missing} partial_or_divergent={partial}",
        f"errors={len(errors)} warnings={len(warnings)}",
    ]
    lines.extend(f"ERROR: {error}" for error in errors)
    lines.extend(f"WARNING: {warning}" for warning in warnings)
    REPORT_PATH.write_text("\n".join(lines) + "\n")
    print("\n".join(lines))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
