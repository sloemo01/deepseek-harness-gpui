#!/usr/bin/env python3
"""Validate schema-matrix.json and schema-matrix.csv internal consistency."""

from __future__ import annotations

import csv
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
PARITY = {"implemented", "partial", "missing", "divergent", "not-applicable"}
LINE_RE = re.compile(r"^\d+(?:-\d+)?$")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def main() -> int:
    errors: list[str] = []
    json_path = ROOT / "schema-matrix.json"
    csv_path = ROOT / "schema-matrix.csv"
    try:
        matrix = json.loads(json_path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 - validation reports any parse/read failure
        print(f"schema-matrix.json: unreadable or invalid JSON: {exc}", file=sys.stderr)
        return 1

    if matrix.get("schema_version") != 1:
        fail(errors, "schema_version must be 1")
    for key in ("verification_legend", "source_roots", "canonical_schema", "provider_schemas", "rows", "critical_findings"):
        if key not in matrix:
            fail(errors, f"missing top-level key {key}")

    rows = matrix.get("rows", [])
    if not isinstance(rows, list) or not rows:
        fail(errors, "rows must be a non-empty list")
        rows = []
    ids: set[str] = set()
    for index, row in enumerate(rows):
        row_id = row.get("id", f"<row {index}>")
        if row_id in ids:
            fail(errors, f"duplicate row id {row_id}")
        ids.add(row_id)
        for key in ("category", "feature", "oracle_behavior", "rust_target_observed", "rust_parity", "migration_implication", "verification", "evidence"):
            if key not in row:
                fail(errors, f"{row_id}: missing {key}")
        if row.get("rust_parity") not in PARITY:
            fail(errors, f"{row_id}: invalid rust_parity {row.get('rust_parity')!r}")
        evidence = row.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            fail(errors, f"{row_id}: evidence must be a non-empty list")
            continue
        for item in evidence:
            path = item.get("path", "")
            lines = item.get("lines", "")
            if not path.startswith("/Users/devin/repos/"):
                fail(errors, f"{row_id}: evidence path is not an absolute read-only checkout path: {path}")
            elif not Path(path).exists():
                fail(errors, f"{row_id}: evidence path does not exist on this VM: {path}")
            if not LINE_RE.fullmatch(lines):
                fail(errors, f"{row_id}: invalid evidence line range {lines!r}")
            if not item.get("fact"):
                fail(errors, f"{row_id}: evidence item missing fact")

    try:
        with csv_path.open(newline="", encoding="utf-8") as fh:
            csv_rows = list(csv.DictReader(fh))
    except Exception as exc:  # noqa: BLE001
        fail(errors, f"schema-matrix.csv unreadable: {exc}")
        csv_rows = []
    if len(csv_rows) != len(rows):
        fail(errors, f"CSV row count {len(csv_rows)} does not match JSON row count {len(rows)}")
    elif [r.get("id") for r in csv_rows] != [r.get("id") for r in rows]:
        fail(errors, "CSV row ids do not match JSON row ids in order")

    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(f"ok: {len(rows)} matrix rows, {len(matrix.get('critical_findings', []))} critical findings")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
