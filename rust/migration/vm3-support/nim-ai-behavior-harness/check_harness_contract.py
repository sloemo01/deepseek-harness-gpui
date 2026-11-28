#!/usr/bin/env python3
"""Offline contract check for the NIM validation harness artifacts.

This script performs no network access and reads only files beside itself. It
validates the machine-readable plan, CSV row alignment, fixed target values,
basic secret hygiene and Python syntax of the live validator.
"""

import csv
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
EXPECTED_BASE_URL = "https://integrate.api.nvidia.com/v1"
EXPECTED_MODEL = "mistralai/mistral-large-4-1t-a52b"
REQUIRED_SCENARIO_FIELDS = {
    "id",
    "kind",
    "severity",
    "requires_api_key",
    "purpose",
    "payload",
    "api_assertions",
    "implementation_assertions",
    "ui_checkpoint_ids",
}
VALID_KINDS = {"stream", "error", "cancellation"}
VALID_SEVERITIES = {"required", "probe"}


def fail(errors, message):
    errors.append(message)


def main():
    errors = []
    plan_path = ROOT / "nim-validation-plan.json"
    csv_path = ROOT / "scenarios.csv"
    validator_path = ROOT / "validate_nim_stream.py"

    try:
        plan = json.loads(plan_path.read_text(encoding="utf-8"))
    except Exception as error:
        print(json.dumps({"status": "fail", "errors": ["plan JSON unreadable: %s" % error]}, sort_keys=True))
        return 1

    target = plan.get("target", {})
    if target.get("base_url") != EXPECTED_BASE_URL:
        fail(errors, "target.base_url mismatch")
    if target.get("model") != EXPECTED_MODEL:
        fail(errors, "target.model mismatch")
    if target.get("api_key_env") != "NVIDIA_NIM_API_KEY":
        fail(errors, "target.api_key_env mismatch")

    scenarios = plan.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        fail(errors, "plan.scenarios must be a nonempty list")
        scenarios = []
    ids = [scenario.get("id") for scenario in scenarios if isinstance(scenario, dict)]
    if len(ids) != len(set(ids)):
        fail(errors, "scenario ids are not unique")
    checkpoint_ids = {checkpoint.get("id") for checkpoint in plan.get("ui_observation_checkpoints", []) if isinstance(checkpoint, dict)}
    for scenario in scenarios:
        if not isinstance(scenario, dict):
            fail(errors, "scenario entry is not an object")
            continue
        missing = REQUIRED_SCENARIO_FIELDS - set(scenario)
        if missing:
            fail(errors, "%s missing fields %s" % (scenario.get("id", "<unknown>"), sorted(missing)))
        if scenario.get("kind") not in VALID_KINDS:
            fail(errors, "%s has invalid kind" % scenario.get("id"))
        if scenario.get("severity") not in VALID_SEVERITIES:
            fail(errors, "%s has invalid severity" % scenario.get("id"))
        payload = scenario.get("payload", {})
        if scenario.get("id") != "invalid-model-probe" and payload.get("model") != EXPECTED_MODEL:
            fail(errors, "%s payload model mismatch" % scenario.get("id"))
        for checkpoint in scenario.get("ui_checkpoint_ids", []):
            if checkpoint not in checkpoint_ids:
                fail(errors, "%s references unknown UI checkpoint %s" % (scenario.get("id"), checkpoint))

    try:
        with open(csv_path, newline="", encoding="utf-8") as handle:
            rows = list(csv.DictReader(handle))
    except Exception as error:
        rows = []
        fail(errors, "scenarios.csv unreadable: %s" % error)
    csv_ids = [row.get("scenario_id") for row in rows]
    if csv_ids != ids:
        fail(errors, "CSV scenario order does not exactly match plan scenario order")

    try:
        compile(validator_path.read_text(encoding="utf-8"), str(validator_path), "exec")
    except Exception as error:
        fail(errors, "validate_nim_stream.py syntax check failed: %s" % error)

    observations_path = ROOT / "live-validation-observations.json"
    try:
        observations = json.loads(observations_path.read_text(encoding="utf-8"))
        if not isinstance(observations.get("results"), list):
            fail(errors, "live-validation-observations.json results must be a list")
    except Exception as error:
        fail(errors, "live-validation-observations.json unreadable: %s" % error)

    secret_patterns = [
        re.compile(r"nvapi-[A-Za-z0-9_-]{12,}"),
        re.compile(r"Bearer\s+[A-Za-z0-9_-]{20,}"),
    ]
    for path in (plan_path, csv_path, validator_path, ROOT / "README.md", ROOT / "live-validation-observations.json"):
        if not path.exists():
            continue
        text = path.read_text(encoding="utf-8")
        for pattern in secret_patterns:
            if pattern.search(text):
                fail(errors, "%s contains a token-shaped secret" % path.name)

    validator_text = validator_path.read_text(encoding="utf-8") if validator_path.exists() else ""
    explicitly_validated = {
        "text-stream-basic",
        "reasoning-stream-high",
        "tool-call-stream",
        "length-small-budget",
        "usage-default-probe",
        "stream-options-usage-probe",
        "auth-missing",
        "auth-invalid",
        "malformed-missing-messages",
        "invalid-model-probe",
    }
    for scenario_id in sorted(explicitly_validated):
        if scenario_id in ids and scenario_id not in validator_text:
            fail(errors, "validator does not explicitly implement %s" % scenario_id)
    if "cancellation" not in validator_text:
        fail(errors, "validator does not implement cancellation scenarios")

    result = {
        "status": "pass" if not errors else "fail",
        "scenario_count": len(ids),
        "required_count": sum(1 for scenario in scenarios if scenario.get("severity") == "required"),
        "probe_count": sum(1 for scenario in scenarios if scenario.get("severity") == "probe"),
        "ui_checkpoint_count": len(checkpoint_ids),
        "errors": errors,
    }
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if not errors else 1


if __name__ == "__main__":
    sys.exit(main())
