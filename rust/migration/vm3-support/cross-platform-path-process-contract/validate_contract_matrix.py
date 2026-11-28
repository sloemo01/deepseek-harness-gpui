#!/usr/bin/env python3
"""Validate the cross-platform contract matrix artifacts.

This checker validates artifact consistency and citation evidence only. It does
not compile or execute Rust or TypeScript implementation code.
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
from pathlib import Path
from typing import Any

DEFAULT_ORACLE_ROOT = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_TARGET_ROOT = Path("/Users/devin/repos/deepseek-harness-gpui")
REQUIRED_ROW_FIELDS = {
    "id",
    "domain",
    "platform_scope",
    "contract",
    "target_probe",
    "expected_result",
    "fact_status",
    "oracle_evidence",
}


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def load_json(path: Path, errors: list[str]) -> dict[str, Any]:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except Exception as error:  # noqa: BLE001 - report exact artifact failure at the boundary
        fail(errors, f"{path}: invalid JSON: {error}")
        return {}
    if not isinstance(value, dict):
        fail(errors, f"{path}: top-level JSON value must be an object")
        return {}
    return value


def citation_lines(root: Path, citation: dict[str, Any], label: str, errors: list[str]) -> None:
    rel = citation.get("path")
    start = citation.get("line_start")
    end = citation.get("line_end")
    needle = citation.get("must_contain")
    if not isinstance(rel, str) or not rel:
        fail(errors, f"{label}: citation path must be a non-empty string")
        return
    if Path(rel).is_absolute() or ".." in Path(rel).parts:
        fail(errors, f"{label}: citation path must be relative and stay inside the checkout: {rel}")
        return
    if not isinstance(start, int) or not isinstance(end, int) or start < 1 or end < start:
        fail(errors, f"{label}: invalid citation line range {start!r}-{end!r}")
        return
    source = root / rel
    if not source.is_file():
        fail(errors, f"{label}: cited file does not exist: {rel}")
        return
    lines = source.read_text(encoding="utf-8", errors="replace").splitlines()
    if end > len(lines):
        fail(errors, f"{label}: citation line {end} beyond end of {rel} ({len(lines)} lines)")
        return
    if isinstance(needle, str) and needle:
        excerpt = "\n".join(lines[start - 1 : end])
        if needle not in excerpt:
            fail(errors, f"{label}: needle {needle!r} not found in {rel}:{start}-{end}")


def validate_matrix(path: Path, oracle_root: Path, errors: list[str]) -> list[dict[str, Any]]:
    matrix = load_json(path, errors)
    rows = matrix.get("rows")
    if not isinstance(rows, list) or not rows:
        fail(errors, "contract matrix rows must be a non-empty list")
        return []
    seen: set[str] = set()
    for index, row in enumerate(rows):
        label = f"row[{index}]"
        if not isinstance(row, dict):
            fail(errors, f"{label}: row must be an object")
            continue
        missing = REQUIRED_ROW_FIELDS - row.keys()
        if missing:
            fail(errors, f"{label}: missing required fields: {sorted(missing)}")
            continue
        row_id = row["id"]
        if not isinstance(row_id, str) or not row_id:
            fail(errors, f"{label}: id must be non-empty")
        elif row_id in seen:
            fail(errors, f"{row_id}: duplicate row id")
        else:
            seen.add(row_id)
            label = row_id
        if row.get("fact_status") != "verified-oracle":
            fail(errors, f"{label}: fact_status must be verified-oracle")
        evidence = row.get("oracle_evidence")
        if not isinstance(evidence, list) or not evidence:
            fail(errors, f"{label}: oracle_evidence must be a non-empty list")
            continue
        for citation_index, citation in enumerate(evidence):
            if not isinstance(citation, dict):
                fail(errors, f"{label}: citation {citation_index} must be an object")
                continue
            citation_lines(oracle_root, citation, f"{label} citation {citation_index}", errors)
    return [row for row in rows if isinstance(row, dict)]


def validate_csv(path: Path, rows: list[dict[str, Any]], errors: list[str]) -> None:
    try:
        with path.open(newline="", encoding="utf-8") as handle:
            records = list(csv.reader(handle))
    except Exception as error:  # noqa: BLE001 - report exact artifact failure at the boundary
        fail(errors, f"{path}: unreadable CSV: {error}")
        return
    if not records:
        fail(errors, f"{path}: CSV is empty")
        return
    header = records[0]
    if header[:2] != ["id", "domain"]:
        fail(errors, f"{path}: CSV header must begin with id,domain")
    csv_ids = [record[0] for record in records[1:] if record]
    json_ids = [str(row.get("id")) for row in rows]
    if csv_ids != json_ids:
        fail(errors, f"{path}: CSV row ids do not match JSON row order/count")


def validate_target_snapshot(path: Path, target_root: Path, errors: list[str]) -> None:
    snapshot = load_json(path, errors)
    observations = snapshot.get("verified_observations")
    if not isinstance(observations, list) or not observations:
        fail(errors, "target snapshot verified_observations must be a non-empty list")
        return
    ids: set[str] = set()
    for index, observation in enumerate(observations):
        label = f"observation[{index}]"
        if not isinstance(observation, dict):
            fail(errors, f"{label}: observation must be an object")
            continue
        observation_id = observation.get("id")
        if isinstance(observation_id, str) and observation_id:
            ids.add(observation_id)
            label = observation_id
        else:
            fail(errors, f"{label}: id must be non-empty")
        evidence = observation.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            fail(errors, f"{label}: evidence must be a non-empty list")
            continue
        for citation_index, citation in enumerate(evidence):
            if isinstance(citation, dict):
                citation_lines(target_root, citation, f"{label} citation {citation_index}", errors)
            else:
                fail(errors, f"{label}: citation {citation_index} must be an object")
    risks = snapshot.get("inference_or_risk", [])
    if not isinstance(risks, list):
        fail(errors, "target snapshot inference_or_risk must be a list")
        return
    for index, risk in enumerate(risks):
        label = f"risk[{index}]"
        if not isinstance(risk, dict):
            fail(errors, f"{label}: risk must be an object")
            continue
        if risk.get("status") != "inference":
            fail(errors, f"{label}: status must be inference")
        for basis in risk.get("basis", []):
            if basis not in ids:
                fail(errors, f"{label}: unknown basis observation {basis!r}")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--matrix", type=Path, default=Path(__file__).with_name("contract-matrix.json"))
    parser.add_argument("--csv", type=Path, default=Path(__file__).with_name("contract-matrix.csv"))
    parser.add_argument("--target-snapshot", type=Path, default=Path(__file__).with_name("target-snapshot.json"))
    parser.add_argument("--oracle-root", type=Path, default=DEFAULT_ORACLE_ROOT)
    parser.add_argument("--target-root", type=Path, default=DEFAULT_TARGET_ROOT)
    args = parser.parse_args(argv)

    errors: list[str] = []
    rows = validate_matrix(args.matrix, args.oracle_root, errors)
    validate_csv(args.csv, rows, errors)
    validate_target_snapshot(args.target_snapshot, args.target_root, errors)

    if errors:
        for error in errors:
            print(f"ERROR: {error}", file=sys.stderr)
        return 1
    domains = sorted({str(row.get("domain", "")).split("/", 1)[0] for row in rows})
    print(f"validated {len(rows)} matrix rows across domains: {', '.join(domains)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
