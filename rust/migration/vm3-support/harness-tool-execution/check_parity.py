#!/usr/bin/env python3
"""Static parity-fixture validator/evidence scanner for the GPUI Rust rewrite.

This is support tooling, not a substitute for the runtime fixtures in
parity-fixtures.json.  It validates the fixture plan and reports whether exact
symbol/text probes are statically present in a Rust checkout.  A probe match is
only evidence that an implementation hook exists; it is never a runtime pass.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

REQUIRED_FIXTURE_KEYS = {
    "id", "area", "layer", "title", "dimensions", "oracle_behavior",
    "oracle_evidence", "fixture", "rust_probe", "runtime_required",
}
REQUIRED_EVIDENCE_KEYS = {"path", "lines", "symbols"}
REQUIRED_FIXTURE_STEP_KEYS = {"setup", "action", "expect"}
AREAS = {"fs", "shell", "subprocess", "terminal"}
LAYERS = {"tool", "service", "provider", "registry", "integration"}


def load_plan(path: Path) -> dict:
    try:
        return json.loads(path.read_text())
    except Exception as error:  # noqa: BLE001 - command-line validator reports any parse failure uniformly
        raise SystemExit(f"invalid fixture plan JSON: {error}") from error


def validate_plan(plan: dict, oracle_root: Path | None) -> list[str]:
    errors: list[str] = []
    if plan.get("schema_version") != 1:
        errors.append("schema_version must be 1")
    dimensions = set(plan.get("dimensions", []))
    if not dimensions:
        errors.append("top-level dimensions must be a non-empty list")
    fixtures = plan.get("fixtures")
    if not isinstance(fixtures, list) or not fixtures:
        return errors + ["fixtures must be a non-empty list"]

    ids: set[str] = set()
    coverage: dict[str, set[str]] = defaultdict(set)
    for index, fixture in enumerate(fixtures):
        where = fixture.get("id", f"fixture[{index}]") if isinstance(fixture, dict) else f"fixture[{index}]"
        if not isinstance(fixture, dict):
            errors.append(f"{where}: fixture must be an object")
            continue
        missing = REQUIRED_FIXTURE_KEYS - fixture.keys()
        if missing:
            errors.append(f"{where}: missing keys {sorted(missing)}")
            continue
        fid = fixture["id"]
        if fid in ids:
            errors.append(f"{fid}: duplicate id")
        ids.add(fid)
        if fixture["area"] not in AREAS:
            errors.append(f"{fid}: unknown area {fixture['area']!r}")
        if fixture["layer"] not in LAYERS:
            errors.append(f"{fid}: unknown layer {fixture['layer']!r}")
        if not isinstance(fixture["dimensions"], list) or not fixture["dimensions"]:
            errors.append(f"{fid}: dimensions must be a non-empty list")
        else:
            unknown = set(fixture["dimensions"]) - dimensions
            if unknown:
                errors.append(f"{fid}: dimensions not declared top-level: {sorted(unknown)}")
            coverage[fixture["area"]].update(fixture["dimensions"])
        if not isinstance(fixture["oracle_behavior"], str) or len(fixture["oracle_behavior"]) < 20:
            errors.append(f"{fid}: oracle_behavior must be a precise sentence")
        evidence = fixture["oracle_evidence"]
        if not isinstance(evidence, list) or not evidence:
            errors.append(f"{fid}: oracle_evidence must be a non-empty list")
        else:
            for item in evidence:
                if not isinstance(item, dict) or not REQUIRED_EVIDENCE_KEYS <= item.keys():
                    errors.append(f"{fid}: evidence item needs {sorted(REQUIRED_EVIDENCE_KEYS)}")
                    continue
                lines = item["lines"]
                if (not isinstance(lines, list) or len(lines) != 2
                        or not all(isinstance(x, int) and x > 0 for x in lines)
                        or lines[0] > lines[1]):
                    errors.append(f"{fid}: evidence lines must be [start,end] positive integers")
                if oracle_root is not None:
                    source = oracle_root / item["path"]
                    if not source.is_file():
                        errors.append(f"{fid}: oracle evidence path missing: {item['path']}")
        steps = fixture["fixture"]
        if not isinstance(steps, dict) or not REQUIRED_FIXTURE_STEP_KEYS <= steps.keys():
            errors.append(f"{fid}: fixture needs {sorted(REQUIRED_FIXTURE_STEP_KEYS)}")
        probe = fixture["rust_probe"]
        if not isinstance(probe, dict) or not isinstance(probe.get("any_of"), list) or not probe["any_of"]:
            errors.append(f"{fid}: rust_probe.any_of must be a non-empty list")
        else:
            for group in probe["any_of"]:
                if not isinstance(group, dict) or not isinstance(group.get("path"), str) or not isinstance(group.get("all_patterns"), list):
                    errors.append(f"{fid}: every probe group needs path and all_patterns")
        if not isinstance(fixture["runtime_required"], bool):
            errors.append(f"{fid}: runtime_required must be boolean")

    required_coverage = plan.get("required_coverage", {})
    if not isinstance(required_coverage, dict):
        errors.append("required_coverage must be an object when present")
    else:
        for area, required in required_coverage.items():
            if area not in AREAS or not isinstance(required, list):
                errors.append(f"required_coverage entry for {area!r} must be an area key with a list value")
                continue
            unknown = set(required) - dimensions
            if unknown:
                errors.append(f"required_coverage.{area}: undeclared dimensions {sorted(unknown)}")
            missing_dimensions = set(required) - coverage.get(area, set())
            if missing_dimensions:
                errors.append(f"area {area}: no fixture covers dimensions {sorted(missing_dimensions)}")
    return errors


def scan_probe(rust_root: Path, probe: dict) -> tuple[str, list[str]]:
    notes: list[str] = []
    for group in probe["any_of"]:
        path = rust_root / group["path"]
        if not path.is_file():
            notes.append(f"missing file {group['path']}")
            continue
        try:
            text = path.read_text(errors="replace")
        except Exception as error:  # noqa: BLE001
            notes.append(f"unreadable {group['path']}: {error}")
            continue
        absent = [pattern for pattern in group["all_patterns"] if re.search(pattern, text, re.MULTILINE) is None]
        if not absent:
            notes.append(f"static probe matched {group['path']}")
            return "static-evidence", notes
        notes.append(f"{group['path']}: absent patterns {absent}")
    return "no-static-evidence", notes


def scan(plan: dict, rust_root: Path) -> dict:
    results = []
    counts = Counter()
    by_area: dict[str, Counter] = defaultdict(Counter)
    for fixture in plan["fixtures"]:
        status, notes = scan_probe(rust_root, fixture["rust_probe"])
        counts[status] += 1
        by_area[fixture["area"]][status] += 1
        results.append({
            "id": fixture["id"],
            "area": fixture["area"],
            "layer": fixture["layer"],
            "status": status,
            "runtime_required": fixture["runtime_required"],
            "notes": notes,
        })
    return {
        "scan_kind": "static-symbol-probe",
        "warning": "static-evidence is not a runtime parity pass; execute the fixture actions before claiming parity",
        "rust_root": str(rust_root),
        "summary": {
            "total": len(results),
            "counts": dict(counts),
            "by_area": {area: dict(counter) for area, counter in sorted(by_area.items())},
        },
        "results": results,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", type=Path, default=Path(__file__).with_name("parity-fixtures.json"))
    parser.add_argument("--rust-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui/rust"))
    parser.add_argument("--oracle-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness"))
    parser.add_argument("--no-oracle-path-check", action="store_true")
    parser.add_argument("--json", type=Path, help="write scan report JSON here")
    parser.add_argument("--fail-on-missing", action="store_true", help="exit 2 when any fixture lacks static evidence")
    args = parser.parse_args(argv)

    plan = load_plan(args.plan)
    errors = validate_plan(plan, None if args.no_oracle_path_check else args.oracle_root)
    if errors:
        for error in errors:
            print(f"PLAN ERROR: {error}", file=sys.stderr)
        return 1
    report = scan(plan, args.rust_root)
    encoded = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.json:
        args.json.write_text(encoded)
    else:
        print(encoded, end="")
    missing = report["summary"]["counts"].get("no-static-evidence", 0)
    print(f"fixture plan valid; static evidence: {report['summary']['counts'].get('static-evidence', 0)}/{report['summary']['total']}; missing: {missing}", file=sys.stderr)
    return 2 if args.fail_on_missing and missing else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
