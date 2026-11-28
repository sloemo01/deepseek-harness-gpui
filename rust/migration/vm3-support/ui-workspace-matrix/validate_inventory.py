#!/usr/bin/env python3
"""Validate internal consistency and source citations in ui-workspace-matrix.json.

This script performs no build and does not mutate anything. It assumes the oracle
and GPUI checkout paths recorded in the inventory are present on the validation VM.
"""
from __future__ import annotations

import csv
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DATA_PATH = HERE / "ui-workspace-matrix.json"
CSV_PATH = HERE / "ui-workspace-matrix.csv"
LINE_RE = re.compile(r"^(\d+)-(\d+)$")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def check_evidence(errors: list[str], root: Path, row_id: str, evidence: dict) -> None:
    rel = evidence.get("path")
    lines = evidence.get("lines")
    if not isinstance(rel, str) or not rel:
        fail(errors, f"{row_id}: evidence missing path")
        return
    path = root / rel
    if not path.is_file():
        fail(errors, f"{row_id}: missing cited file {rel}")
        return
    match = LINE_RE.match(str(lines))
    if not match:
        fail(errors, f"{row_id}: malformed line range {lines!r} for {rel}")
        return
    start, end = int(match.group(1)), int(match.group(2))
    if start < 1 or end < start:
        fail(errors, f"{row_id}: invalid line range {lines} for {rel}")
        return
    # Avoid loading very large generated assets; all cited sources are small text files.
    count = sum(1 for _ in path.open("r", encoding="utf-8", errors="replace"))
    if end > count:
        fail(errors, f"{row_id}: line range {lines} beyond EOF ({count}) for {rel}")
    symbols = evidence.get("symbols")
    if not isinstance(symbols, list) or not symbols:
        fail(errors, f"{row_id}: evidence lacks line-level symbol/filename context for {rel}")


def main() -> int:
    errors: list[str] = []
    data = json.loads(DATA_PATH.read_text(encoding="utf-8"))
    matrix = data.get("matrix", [])
    if data.get("schema") != "dsh.ui-workspace-matrix/v1":
        fail(errors, "schema mismatch")
    if not matrix:
        fail(errors, "empty matrix")
    ids = [row.get("id") for row in matrix]
    if len(ids) != len(set(ids)):
        fail(errors, "duplicate matrix ids")

    oracle = Path(data["oracle_root"])
    gpui = Path(data["gpui_root"])
    if not oracle.is_dir():
        fail(errors, f"oracle root absent: {oracle}")
    if not gpui.is_dir():
        fail(errors, f"GPUI root absent: {gpui}")

    for row in matrix:
        row_id = str(row.get("id"))
        for key in ("surface", "screen", "control_or_region", "control_type", "states", "layout", "interactions", "selectors_or_test_hooks", "oracle_evidence", "gpui_target_scope", "parity_checks_when_gpui_lands"):
            if key not in row or row[key] in ("", [], None):
                fail(errors, f"{row_id}: missing/empty {key}")
        if oracle.is_dir():
            for evidence in row.get("oracle_evidence", []):
                check_evidence(errors, oracle, row_id, evidence)
        scope = row.get("gpui_target_scope")
        if gpui.is_dir() and isinstance(scope, str):
            mod = gpui / scope / "mod.rs"
            if not mod.is_file():
                fail(errors, f"{row_id}: GPUI target placeholder missing {scope}/mod.rs")
            elif "Replace this placeholder" not in mod.read_text(encoding="utf-8"):
                fail(errors, f"{row_id}: GPUI target no longer matches placeholder-only snapshot; refresh matrix")
        obs = row.get("gpui_observation", {})
        if obs.get("status") != "placeholder-only-at-inspected-snapshot":
            fail(errors, f"{row_id}: unexpected gpui status {obs.get('status')!r}")

    for renderer in data.get("document_renderers", []):
        row_id = "renderer:" + str(renderer.get("id"))
        if oracle.is_dir():
            for evidence in renderer.get("evidence", []):
                check_evidence(errors, oracle, row_id, evidence)

    with CSV_PATH.open("r", encoding="utf-8", newline="") as fh:
        csv_rows = list(csv.DictReader(fh))
    if len(csv_rows) != len(matrix):
        fail(errors, f"CSV row count {len(csv_rows)} != matrix row count {len(matrix)}")
    csv_ids = [row.get("id") for row in csv_rows]
    if csv_ids != ids:
        fail(errors, "CSV ids/order differ from matrix")

    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        print(f"validation failed: {len(errors)} error(s)", file=sys.stderr)
        return 1
    print(f"validation passed: {len(matrix)} matrix rows, {len(data.get('document_renderers', []))} renderer rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
