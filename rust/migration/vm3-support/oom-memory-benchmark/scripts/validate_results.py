#!/usr/bin/env python3
"""Validate a native OOM/memory benchmark report against acceptance-thresholds.json.

The implementation adapter owns production interactions. This script only checks the
adapter's machine-readable verdict evidence; it does not infer success from a zero exit.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

REPORT_SCHEMA = "dsh-oom-memory-report/v1"
THRESHOLD_SCHEMA = "dsh-oom-acceptance/v1"


def load_json(path: Path) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ValueError(f"{path}: cannot load JSON: {exc}") from exc


def median(values: list[float]) -> float:
    ordered = sorted(values)
    middle = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[middle]
    return (ordered[middle - 1] + ordered[middle]) / 2


def finite_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def validate_report_shape(report: Any) -> list[str]:
    errors: list[str] = []
    if not isinstance(report, dict):
        return ["report root must be an object"]
    if report.get("schema") != REPORT_SCHEMA:
        errors.append(f"schema must be {REPORT_SCHEMA!r}")
    if not isinstance(report.get("scenario"), str):
        errors.append("scenario must be a string")
    if report.get("release_build") is not True:
        errors.append("release_build must be true")
    if not isinstance(report.get("platform"), str) or not report.get("platform"):
        errors.append("platform must be a non-empty string")
    manifest_sha256 = report.get("fixture_manifest_sha256")
    if not isinstance(manifest_sha256, str) or len(manifest_sha256) != 64 or any(char not in "0123456789abcdef" for char in manifest_sha256):
        errors.append("fixture_manifest_sha256 must be a 64-character lowercase hex digest")
    samples = report.get("samples")
    if not isinstance(samples, list) or not samples:
        errors.append("samples must be a non-empty array")
    else:
        for index, sample in enumerate(samples):
            prefix = f"samples[{index}]"
            if not isinstance(sample, dict):
                errors.append(f"{prefix} must be an object")
                continue
            if not isinstance(sample.get("metrics"), dict) or not sample["metrics"]:
                errors.append(f"{prefix}.metrics must be a non-empty object")
    return errors


def evaluate(report: dict[str, Any], thresholds: dict[str, Any], allow_quick: bool) -> dict[str, Any]:
    errors = validate_report_shape(report)
    if thresholds.get("schema") != THRESHOLD_SCHEMA:
        errors.append(f"threshold schema must be {THRESHOLD_SCHEMA!r}")
    scenario_name = report.get("scenario")
    scenario = thresholds.get("scenarios", {}).get(scenario_name) if isinstance(scenario_name, str) else None
    if scenario is None:
        errors.append(f"unknown scenario {scenario_name!r}")
    if errors:
        return {"passed": False, "errors": errors, "metrics": {}}

    assert isinstance(scenario, dict)
    samples = report["samples"]
    required_samples = int(thresholds.get("method", {}).get("samples_required", 3))
    sample_errors: list[str] = []
    if not allow_quick and len(samples) < required_samples:
        sample_errors.append(f"requires at least {required_samples} fresh samples; got {len(samples)}")

    metric_results: dict[str, Any] = {}
    failures: list[str] = []
    required = scenario.get("required_metrics", {})
    if not isinstance(required, dict) or not required:
        sample_errors.append("threshold scenario has no required_metrics")

    for metric, rule in sorted(required.items()):
        if not isinstance(rule, dict):
            failures.append(f"{metric}: malformed threshold rule")
            continue
        values: list[Any] = []
        missing = 0
        wrong_type = 0
        for sample in samples:
            value = sample["metrics"].get(metric)
            if value is None:
                missing += 1
            elif rule.get("kind") == "number" and finite_number(value):
                values.append(float(value))
            elif rule.get("kind") == "boolean" and isinstance(value, bool):
                values.append(value)
            else:
                wrong_type += 1
        if missing:
            failures.append(f"{metric}: missing in {missing} sample(s)")
            continue
        if wrong_type:
            failures.append(f"{metric}: wrong type in {wrong_type} sample(s)")
            continue
        if rule.get("kind") == "number":
            numeric = [float(value) for value in values]
            med = median(numeric)
            worst = max(numeric)
            result: dict[str, Any] = {"median": med, "worst": worst, "samples": numeric}
            passed = True
            if "max" in rule and med > float(rule["max"]):
                passed = False
                failures.append(f"{metric}: median {med:g} exceeds max {float(rule['max']):g}")
            if "min" in rule and med < float(rule["min"]):
                passed = False
                failures.append(f"{metric}: median {med:g} is below min {float(rule['min']):g}")
            result["passed"] = passed
            metric_results[metric] = result
        elif rule.get("kind") == "boolean":
            passed = all(values)
            metric_results[metric] = {"all_true": passed, "samples": values, "passed": passed}
            if not passed:
                failures.append(f"{metric}: false in at least one sample")
        else:
            failures.append(f"{metric}: unsupported kind {rule.get('kind')!r}")

    diagnostics: dict[str, Any] = {}
    for metric in scenario.get("diagnostic_metrics", []):
        values = [sample["metrics"].get(metric) for sample in samples if metric in sample["metrics"]]
        if values and all(finite_number(value) for value in values):
            numeric = [float(value) for value in values]
            diagnostics[metric] = {"median": median(numeric), "worst": max(numeric), "samples": numeric}
        elif values:
            diagnostics[metric] = {"samples": values}

    errors.extend(sample_errors)
    passed = not errors and not failures
    return {
        "passed": passed,
        "scenario": scenario_name,
        "sample_count": len(samples),
        "errors": errors,
        "failures": failures,
        "metrics": metric_results,
        "diagnostics": diagnostics,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path, help="adapter-produced report JSON")
    default_thresholds = Path(__file__).resolve().parents[1] / "acceptance-thresholds.json"
    parser.add_argument("--thresholds", type=Path, default=default_thresholds)
    parser.add_argument("--allow-quick", action="store_true", help="accept fewer than three samples for harness smoke tests")
    parser.add_argument("--json", action="store_true", help="print the full verdict as JSON")
    args = parser.parse_args(argv)

    try:
        report = load_json(args.report)
        thresholds = load_json(args.thresholds)
        verdict = evaluate(report, thresholds, args.allow_quick)
    except ValueError as exc:
        print(f"invalid input: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(verdict, indent=2, sort_keys=True))
    else:
        state = "PASS" if verdict["passed"] else "FAIL"
        print(f"{state} {verdict.get('scenario', 'unknown')} samples={verdict.get('sample_count', 0)}")
        for failure in verdict.get("errors", []) + verdict.get("failures", []):
            print(f"- {failure}")
    return 0 if verdict["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
