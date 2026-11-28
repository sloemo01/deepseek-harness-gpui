#!/usr/bin/env python3
"""Validate harness-plugin-lifecycle support artifacts and scan the Rust tree.

This is a read-only static validation helper. It does not compile or mutate the
oracle or target checkouts. It intentionally scans only the paths declared in
plugin-lifecycle-semantics.json.
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
from pathlib import Path
from typing import Any


def load_json(path: Path) -> dict[str, Any]:
    with path.open(encoding="utf-8") as handle:
        value = json.load(handle)
    if not isinstance(value, dict):
        raise ValueError(f"{path} must contain a JSON object")
    return value


def line_count(path: Path) -> int:
    with path.open(encoding="utf-8", errors="replace") as handle:
        return sum(1 for _ in handle)


def check_evidence(
    root: Path,
    evidence: list[dict[str, Any]],
    owner: str,
    errors: list[str],
) -> None:
    for item in evidence:
        rel = item.get("path")
        lines = item.get("lines")
        if not isinstance(rel, str) or not rel:
            errors.append(f"{owner}: evidence entry lacks a path")
            continue
        path = root / rel
        if not path.is_file():
            errors.append(f"{owner}: missing evidence file {rel}")
            continue
        if (
            not isinstance(lines, list)
            or len(lines) != 2
            or not all(isinstance(x, int) for x in lines)
        ):
            errors.append(f"{owner}:{rel}: evidence lines must be [start,end]")
            continue
        start, end = lines
        count = line_count(path)
        if start < 1 or end < start or end > count:
            errors.append(
                f"{owner}:{rel}: invalid line range {start}-{end}; file has {count} lines"
            )


def read_scan_text(root: Path, rel: str) -> str:
    path = root / rel
    if path.is_file():
        return path.read_text(encoding="utf-8", errors="replace")
    if not path.is_dir():
        return ""
    chunks: list[str] = []
    for child in sorted(path.rglob("*.rs")):
        chunks.append(child.read_text(encoding="utf-8", errors="replace"))
    return "\n".join(chunks)


def main(argv: list[str]) -> int:
    script_dir = Path(__file__).resolve().parent
    parser = argparse.ArgumentParser()
    parser.add_argument("--artifact-dir", type=Path, default=script_dir)
    parser.add_argument("--oracle-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness"))
    parser.add_argument("--target-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument(
        "--require-parity-markers",
        action="store_true",
        help="exit nonzero when absence scans still find no parity mechanism or presence scans fail",
    )
    args = parser.parse_args(argv)

    errors: list[str] = []
    artifact_dir = args.artifact_dir
    semantics_path = artifact_dir / "plugin-lifecycle-semantics.json"
    fixtures_path = artifact_dir / "validation-fixtures.json"
    checklist_path = artifact_dir / "validation-checklist.csv"

    try:
        semantics = load_json(semantics_path)
        fixtures_doc = load_json(fixtures_path)
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(json.dumps({"ok": False, "errors": [str(exc)]}, indent=2))
        return 2

    invariants = semantics.get("invariants", [])
    fixtures = fixtures_doc.get("fixtures", [])
    scans = semantics.get("static_scan_checks", [])
    observations = semantics.get("target_observations", [])

    invariant_ids = [item.get("id") for item in invariants]
    fixture_ids = [item.get("id") for item in fixtures]
    if len(invariant_ids) != len(set(invariant_ids)):
        errors.append("duplicate invariant id")
    if len(fixture_ids) != len(set(fixture_ids)):
        errors.append("duplicate fixture id")
    invariant_set = set(invariant_ids)
    fixture_set = set(fixture_ids)

    for inv in invariants:
        inv_id = inv.get("id", "<missing>")
        for fixture_id in inv.get("fixtures", []):
            if fixture_id not in fixture_set:
                errors.append(f"{inv_id}: unknown fixture reference {fixture_id}")
        check_evidence(args.oracle_root, inv.get("oracle_evidence", []), inv_id, errors)

    for fixture in fixtures:
        fixture_id = fixture.get("id", "<missing>")
        for inv_id in fixture.get("invariants", []):
            if inv_id not in invariant_set:
                errors.append(f"{fixture_id}: unknown invariant reference {inv_id}")

    for obs in observations:
        check_evidence(args.target_root, obs.get("target_evidence", []), obs.get("id", "<missing>"), errors)

    try:
        with checklist_path.open(encoding="utf-8", newline="") as handle:
            rows = list(csv.DictReader(handle))
    except OSError as exc:
        rows = []
        errors.append(f"cannot read checklist: {exc}")
    csv_ids = [row.get("invariant_id") for row in rows]
    if csv_ids != invariant_ids:
        errors.append("validation-checklist.csv invariant rows do not match semantics JSON order")

    scan_report: list[dict[str, Any]] = []
    parity_blockers = 0
    for scan in scans:
        rel = scan.get("path", "")
        text = read_scan_text(args.target_root, rel)
        needles = scan.get("needles", [])
        matches = {needle: (needle in text) for needle in needles}
        kind = scan.get("kind")
        if kind == "presence":
            satisfied = all(matches.values())
            parity_ready = satisfied
        elif kind == "absence":
            satisfied = not any(matches.values())
            # An absence scan is a gap detector: parity becomes ready only when
            # at least one declared mechanism marker has appeared.
            parity_ready = not satisfied
        else:
            satisfied = False
            parity_ready = False
            errors.append(f"{scan.get('id')}: unknown scan kind {kind!r}")
        if not parity_ready:
            parity_blockers += 1
        scan_report.append(
            {
                "id": scan.get("id"),
                "kind": kind,
                "path": rel,
                "satisfied": satisfied,
                "parity_ready": parity_ready,
                "matches": matches,
                "meaning": scan.get("meaning"),
            }
        )

    report = {
        "ok": not errors and (not args.require_parity_markers or parity_blockers == 0),
        "artifact_errors": errors,
        "counts": {
            "invariants": len(invariants),
            "fixtures": len(fixtures),
            "target_observations": len(observations),
            "scan_checks": len(scans),
            "scan_unsatisfied": parity_blockers,
        },
        "scan_report": scan_report,
    }
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
