#!/usr/bin/env python3
"""Language-neutral fixture validator for the cordis.yml / !!js compatibility lane.

The script has two modes:

* `--selftest` validates fixture structure and runs the deterministic Python
  oracle for entry validation and overlay patch composition.
* `--adapter-cmd` dispatches selected cases to an implementation adapter using
  the batch JSON protocol documented in fixtures/cordis-js-fixtures.json.

Only fixture harness code lives here; production Loader/Include behavior belongs
in the owned implementation crates.
"""

from __future__ import annotations

import argparse
import copy
import json
import os
import random
import re
import shlex
import subprocess
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "fixtures"
FIXTURE_FILE = FIXTURES / "cordis-js-fixtures.json"
GENERATED_ID = re.compile(r"^[0-9a-f]{8}$")
RNG = random.SystemRandom()


def js_truthy(value: Any) -> bool:
    if value is None or value is False:
        return False
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return value != 0 and value == value
    if isinstance(value, str):
        return value != ""
    return True


def is_js_expr(value: Any) -> bool:
    return isinstance(value, dict) and isinstance(value.get("__jsExpr"), str)


def is_plain_object(value: Any) -> bool:
    return isinstance(value, dict) and not is_js_expr(value)


def validate_entry_options(options: Any, deep: bool = False) -> list[dict[str, Any]]:
    """Python oracle for vendor/loader/src/config/utils.ts validateOptions()."""
    if not is_plain_object(options):
        return [{"message": "entry must be an object", "path": []}]
    issues: list[dict[str, Any]] = []

    def check(key: str, expected: str, valid: Any, required: bool = False) -> None:
        value = options.get(key)
        if value is None:
            if required:
                issues.append({"message": f"{key} is required", "path": [key]})
        elif not valid(value):
            issues.append({"message": f"{key} must be {expected}", "path": [key]})

    check("id", "a string", lambda value: isinstance(value, str))
    check("name", "a string", lambda value: isinstance(value, str), True)
    check("group", "a boolean", lambda value: isinstance(value, bool))
    check("disabled", "a boolean", lambda value: isinstance(value, bool) or is_js_expr(value))
    if options.get("group") is True:
        check("config", "an array", lambda value: isinstance(value, list), True)
    check("inject", "an array or an object", lambda value: isinstance(value, list) or is_plain_object(value))
    if isinstance(options.get("inject"), list):
        for index, name in enumerate(options["inject"]):
            if not isinstance(name, str):
                issues.append({"message": f"inject.{index} must be a string", "path": ["inject", index]})
    check("intercept", "an object", is_plain_object)
    check("isolate", "an object", is_plain_object)
    if is_plain_object(options.get("isolate")):
        for name, label in options["isolate"].items():
            if label is not True and not isinstance(label, str):
                issues.append({"message": f"isolate.{name} must be true or a string", "path": ["isolate", name]})
    if deep and options.get("group") is True and isinstance(options.get("config"), list):
        for index, child in enumerate(options["config"]):
            for issue in validate_entry_options(child, True):
                issues.append({"message": issue["message"], "path": ["config", index, *issue["path"]]})
    return issues


def generated_id(used: Any) -> str:
    while True:
        value = f"{RNG.randrange(0x100000000):08x}"
        if not used(value):
            return value


def ensure_ids(entries: list[Any], used: Any) -> None:
    for entry in entries:
        if isinstance(entry, dict):
            if not js_truthy(entry.get("id")):
                entry["id"] = generated_id(used)
            if entry.get("group") is True and isinstance(entry.get("config"), list):
                ensure_ids(entry["config"], used)


def apply_entry_patches(data: list[Any], patches: list[Any] | None) -> dict[str, Any]:
    """Python oracle for vendor/include/src/patch.ts applyPatches().

    `data` is cloned before use. `patches` is intentionally not cloned because
    the JavaScript algorithm writes generated ids into replacement group config
    arrays owned by the patch objects.
    """
    data = copy.deepcopy(data)
    entries: dict[str, Any] = {}
    warnings: list[dict[str, Any]] = []

    def warn(fmt: str, *args: Any) -> None:
        warnings.append({"format": fmt, "args": list(args)})

    def mount(rows: list[Any]) -> None:
        for options in rows:
            if not isinstance(options, dict):
                continue
            if js_truthy(options.get("id")):
                entries[options["id"]] = options
            if options.get("group") is True and isinstance(options.get("config"), list):
                mount(options["config"])

    def unmount(rows: list[Any]) -> None:
        for options in rows:
            if not isinstance(options, dict):
                continue
            if js_truthy(options.get("id")):
                entries.pop(options["id"], None)
            if options.get("group") is True and isinstance(options.get("config"), list):
                unmount(options["config"])

    mount(data)
    for patch in patches or []:
        if not isinstance(patch, dict):
            # Loader admission reports this separately; applyPatches itself has
            # no object-shape validation. Treat it as an untargeted patch.
            patch = {}
        patch_id = patch.get("id")
        insert = patch.get("insert")
        name = patch.get("name")
        target = entries.get(patch_id) if js_truthy(patch_id) else None

        if js_truthy(insert):
            if js_truthy(patch_id) and target is None:
                warn("patch insert: entry %C not found", patch_id)
                continue
            if target is not None and not target.get("group"):
                warn("patch insert: entry %C is not a group", patch_id)
                continue
            clone = copy.deepcopy(insert)
            if target is not None:
                if not isinstance(target.get("config"), list):
                    target["config"] = []
                target["config"].extend(clone)
            else:
                data.extend(clone)
            mount(clone)
            continue

        if not js_truthy(patch_id):
            warn("patch: id is required for non-insert patches")
            continue
        if target is None:
            warn("patch: entry %C not found", patch_id)
            continue
        if js_truthy(name) and name != target.get("name"):
            warn("patch: name mismatch for %C (expected %C, got %C), skipping", patch_id, target.get("name"), name)
            continue

        overrides = {key: value for key, value in patch.items() if key not in {"id", "insert", "name"}}
        if "config" in overrides and target.get("group") is True and isinstance(target.get("config"), list):
            unmount(target["config"])
        for key, value in overrides.items():
            target[key] = value
        if "config" in overrides and target.get("group") is True and isinstance(target.get("config"), list):
            ensure_ids(target["config"], lambda candidate: candidate in entries)
            target["config"] = copy.deepcopy(target["config"])
            mount(target["config"])
    return {"data": data, "warnings": warnings}


def replace_fixture_root(value: Any, fixture_root: str) -> Any:
    if isinstance(value, str):
        return value.replace("<FIXTURE_ROOT>", fixture_root)
    if isinstance(value, list):
        return [replace_fixture_root(item, fixture_root) for item in value]
    if isinstance(value, dict):
        return {key: replace_fixture_root(item, fixture_root) for key, item in value.items()}
    return value


def match_value(expected: Any, actual: Any, path: str, bindings: dict[str, str], subset: bool, errors: list[str]) -> None:
    if isinstance(expected, dict) and set(expected) == {"$generatedId"}:
        binding = expected["$generatedId"]
        if not isinstance(actual, str) or not GENERATED_ID.match(actual):
            errors.append(f"{path}: expected generated eight-digit lowercase hex id, got {actual!r}")
            return
        previous = bindings.setdefault(binding, actual)
        if previous != actual:
            errors.append(f"{path}: generated id binding {binding!r} was {previous!r}, now {actual!r}")
        return
    if isinstance(expected, dict) and set(expected) == {"$type"}:
        if expected != actual:
            errors.append(f"{path}: expected encoded scalar {expected!r}, got {actual!r}")
        return
    if isinstance(expected, dict) and set(expected) == {"$type", "value"}:
        if expected != actual:
            errors.append(f"{path}: expected encoded number {expected!r}, got {actual!r}")
        return
    if isinstance(expected, dict):
        if not isinstance(actual, dict):
            errors.append(f"{path}: expected object, got {type(actual).__name__}")
            return
        if not subset:
            missing = sorted(set(expected) - set(actual))
            extra = sorted(set(actual) - set(expected))
            if missing or extra:
                errors.append(f"{path}: object keys differ; missing={missing!r} extra={extra!r}")
        for key, value in expected.items():
            if key == "messageContains" and isinstance(value, list):
                actual_message = str(actual.get("message", ""))
                for fragment in value:
                    if str(fragment) not in actual_message:
                        errors.append(f"{path}.message does not contain {fragment!r}: {actual_message!r}")
                continue
            if key not in actual:
                if subset:
                    errors.append(f"{path}.{key}: missing key")
                continue
            match_value(value, actual[key], f"{path}.{key}", bindings, subset, errors)
        return
    if isinstance(expected, list):
        if not isinstance(actual, list):
            errors.append(f"{path}: expected array, got {type(actual).__name__}")
            return
        if len(expected) != len(actual):
            errors.append(f"{path}: array length expected {len(expected)}, got {len(actual)}")
            return
        for index, (left, right) in enumerate(zip(expected, actual)):
            match_value(left, right, f"{path}[{index}]", bindings, subset, errors)
        return
    if expected != actual:
        errors.append(f"{path}: expected {expected!r}, got {actual!r}")


def compare_case(case: dict[str, Any], actual: dict[str, Any]) -> list[str]:
    expected = case["expect"]
    errors: list[str] = []
    if actual.get("status") == "unsupported":
        return [f"unsupported: {actual.get('reason', 'no reason given')}"]
    if actual.get("status") != expected.get("status"):
        return [f"status expected {expected.get('status')!r}, got {actual.get('status')!r}"]
    if expected["status"] == "ok":
        subset = case["operation"] in {"inspect-plugin", "audit-startup"}
        actual_result = actual.get("result")
        # Patch adapters are asked to expose input mutation witnesses even when
        # a case only asserts the composed data and warnings.
        if case["operation"] == "apply-entry-patches" and isinstance(actual_result, dict) and isinstance(expected.get("result"), dict):
            actual_result = dict(actual_result)
            for witness in ("patchesAfter", "dataAfter"):
                if witness not in expected["result"]:
                    actual_result.pop(witness, None)
        match_value(expected.get("result"), actual_result, "result", {}, subset, errors)
        return errors

    want = expected.get("error", {})
    got = actual.get("error")
    if not isinstance(got, dict):
        return ["error result is missing an error object"]
    for key in ("kind", "name", "code", "specifier"):
        if key in want and want[key] != got.get(key):
            errors.append(f"error.{key}: expected {want[key]!r}, got {got.get(key)!r}")
    if "location" in want and want["location"] != got.get("location"):
        errors.append(f"error.location: expected {want['location']!r}, got {got.get('location')!r}")
    haystack = str(got.get("message", "")) + "\n" + json.dumps(got, sort_keys=True)
    for fragment in want.get("messageContains", []):
        if fragment not in haystack:
            errors.append(f"error message does not contain {fragment!r}: {got!r}")
    if "failure" in want:
        expected_failure = dict(want["failure"])
        fragments = expected_failure.pop("messageContains", [])
        match_value(expected_failure, got.get("failure"), "error.failure", {}, True, errors)
        failure_message = ""
        if isinstance(got.get("failure"), dict):
            failure_message = str(got["failure"].get("message", ""))
        for fragment in fragments:
            if fragment not in failure_message:
                errors.append(f"error.failure message does not contain {fragment!r}: {failure_message!r}")
    return errors


def load_fixture_document(path: Path = FIXTURE_FILE) -> dict[str, Any]:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def structural_errors(document: dict[str, Any]) -> list[str]:
    errors: list[str] = []
    if document.get("formatVersion") != 1:
        errors.append("formatVersion must be 1")
    operations = set(document.get("operations", {}))
    seen: set[str] = set()
    for index, case in enumerate(document.get("cases", [])):
        prefix = case.get("id", f"case[{index}]")
        for key in ("id", "area", "operation", "summary", "input", "expect", "citations"):
            if key not in case:
                errors.append(f"{prefix}: missing {key}")
        if case.get("id") in seen:
            errors.append(f"{prefix}: duplicate case id")
        seen.add(case.get("id"))
        if case.get("operation") not in operations:
            errors.append(f"{prefix}: unknown operation {case.get('operation')!r}")
        if case.get("expect", {}).get("status") not in {"ok", "error"}:
            errors.append(f"{prefix}: expect.status must be ok or error")
        if not case.get("citations"):
            errors.append(f"{prefix}: citations must not be empty")
    return errors


def run_builtin_case(case: dict[str, Any]) -> dict[str, Any]:
    operation = case["operation"]
    source = copy.deepcopy(case["input"])
    if operation == "validate-entry-options":
        issues = validate_entry_options(source["options"], bool(source.get("deep")))
        return {"status": "ok", "result": {"issues": issues}}
    if operation == "apply-entry-patches":
        data = copy.deepcopy(source["data"])
        patches = copy.deepcopy(source["patches"])
        original_data = copy.deepcopy(data)
        original_patches = copy.deepcopy(patches)
        outcome = apply_entry_patches(data, patches)
        result = {
            "data": outcome["data"],
            "warnings": outcome["warnings"],
            "dataInputUnchanged": data == original_data,
            "patchesInputUnchanged": patches == original_patches,
        }
        expected_result = case["expect"].get("result", {})
        if "patchesAfter" in expected_result:
            result["patchesAfter"] = patches
        return {"status": "ok", "result": result}
    return {"status": "unsupported", "reason": "the Python built-in oracle covers only validation and patch composition"}


def select_cases(cases: list[dict[str, Any]], selectors: list[str]) -> list[dict[str, Any]]:
    if not selectors:
        return cases
    wanted = set(selectors)
    return [case for case in cases if case["id"] in wanted or any(selector in case["id"] for selector in wanted)]


def selftest(document: dict[str, Any], cases: list[dict[str, Any]]) -> int:
    errors = structural_errors(document)
    if errors:
        for error in errors:
            print(f"fixture-structure: {error}", file=sys.stderr)
        return 1
    passed = failed = skipped = 0
    for case in cases:
        actual = run_builtin_case(case)
        if actual["status"] == "unsupported":
            skipped += 1
            continue
        problems = compare_case(case, actual)
        if problems:
            failed += 1
            print(f"FAIL {case['id']}")
            for problem in problems:
                print(f"  {problem}")
        else:
            passed += 1
    print(f"selftest: {passed} passed, {failed} failed, {skipped} delegated-to-adapter")
    return 1 if failed else 0


def run_adapter(document: dict[str, Any], cases: list[dict[str, Any]], command: str, allow_unsupported: bool, fixture_root: str) -> int:
    payload_cases = []
    for case in cases:
        payload_cases.append({"id": case["id"], "operation": case["operation"], "input": replace_fixture_root(case["input"], fixture_root)})
    payload = {"formatVersion": document["formatVersion"], "fixtureRoot": fixture_root, "cases": payload_cases}
    try:
        completed = subprocess.run(
            shlex.split(command),
            input=json.dumps(payload),
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
    except OSError as error:
        print(f"adapter failed to start: {error}", file=sys.stderr)
        return 1
    if completed.returncode != 0:
        print(f"adapter exited {completed.returncode}\n{completed.stderr}", file=sys.stderr)
        return 1
    try:
        response = json.loads(completed.stdout)
    except json.JSONDecodeError as error:
        print(f"adapter stdout is not JSON: {error}\n{completed.stdout[:1000]}", file=sys.stderr)
        return 1
    results = {result.get("id"): result for result in response.get("results", []) if isinstance(result, dict)}
    passed = failed = skipped = missing = 0
    for original_case in cases:
        case = dict(original_case)
        case["expect"] = replace_fixture_root(original_case["expect"], fixture_root)
        actual = results.get(case["id"])
        if actual is None:
            missing += 1
            print(f"MISSING {case['id']}")
            continue
        if actual.get("status") == "unsupported" and allow_unsupported:
            skipped += 1
            continue
        problems = compare_case(case, actual)
        if actual.get("status") == "unsupported" and not allow_unsupported:
            problems = [f"unsupported: {actual.get('reason', 'no reason given')}"]
        if problems:
            failed += 1
            print(f"FAIL {case['id']}")
            for problem in problems:
                print(f"  {problem}")
        else:
            passed += 1
    print(f"adapter: {passed} passed, {failed} failed, {missing} missing, {skipped} unsupported-skipped")
    return 1 if failed or missing else 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", default=str(FIXTURE_FILE), help=argparse.SUPPRESS)  # stable external invocations may pass this
    parser.add_argument("--only", action="append", default=[], help="case id or substring; repeatable")
    parser.add_argument("--list", action="store_true", help="list selected case ids and exit")
    parser.add_argument("--selftest", action="store_true", help="run fixture structure checks plus the deterministic Python oracle")
    parser.add_argument("--adapter-cmd", help="implementation adapter command using the batch JSON protocol")
    parser.add_argument("--allow-unsupported", action="store_true", help="do not fail cases the adapter marks unsupported")
    args = parser.parse_args(argv)

    fixture_path = Path(args.fixture).resolve()
    document = load_fixture_document(fixture_path)
    cases = select_cases(document.get("cases", []), args.only)
    if args.list:
        for case in cases:
            print(f"{case['id']}\t{case['operation']}\t{case['area']}")
        return 0
    if args.selftest or not args.adapter_cmd:
        return selftest(document, cases)
    errors = structural_errors(document)
    if errors:
        for error in errors:
            print(f"fixture-structure: {error}", file=sys.stderr)
        return 1
    return run_adapter(document, cases, args.adapter_cmd, args.allow_unsupported, str(fixture_path.parent))


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
