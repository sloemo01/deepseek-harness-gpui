"""Command-line interface for the Session wire-parity scaffold.

There is deliberately no `start`, `launch`, or host-bootstrap command here.
Adapters that already know how to reach a running oracle/native host can emit
capture JSONL; this CLI validates, normalizes, compares, and extracts proof.
"""

import argparse
import json
import sys
from pathlib import Path

from .capture import CaptureError, load_capture, write_capture
from .compare import compare_scenario
from .jsonutil import write_json, write_jsonl
from .normalize import normalize_capture, policy_from_capture
from .proof import ProofError, extract_plan, write_proof_manifest
from .redaction import redact_capture
from .scenario import ScenarioError, load_scenarios


SUCCESS_VERDICTS = frozenset(("match", "not-comparable"))
FAILURE_VERDICTS = frozenset(("mismatch", "missing-capture", "harness-error"))


def scenario_normalization_policy(capture, scenario):
    overrides = {"normalization": scenario.get("normalization", {})} if scenario else {}
    return policy_from_capture(capture["header"], overrides)


def load_normalized_capture(path, scenario=None):
    capture = load_capture(path)
    return normalize_capture(capture, scenario_normalization_policy(capture, scenario))


def verdict_exit(report):
    verdict = report.get("verdict")
    if verdict in SUCCESS_VERDICTS:
        return 0
    if verdict == "harness-error":
        return 3
    return 2


def print_report(report):
    print("%s: %s" % (report.get("scenarioId"), report.get("verdict")))
    if report.get("writtenCause"):
        print("  written-cause: %s" % report["writtenCause"].get("id"))
    for row in report.get("operations", []):
        print("  %s: %s" % (row.get("operation"), row.get("verdict")))
        for diff in row.get("diffs", [])[:4]:
            print("    %s: %s" % (diff.get("path"), diff.get("message")))
    for diff in report.get("captureDiagnostics", [])[:4]:
        print("  %s: %s" % (diff.get("path"), diff.get("message")))
    for error in report.get("errors", [])[:4]:
        print("  error: %s" % error)


def command_validate_scenarios(args):
    scenarios = load_scenarios(args.scenarios)
    rows = sorted(set(scenario["row"] for scenario in scenarios.values()))
    print("valid scenarios: %d (%s)" % (len(scenarios), ", ".join(rows)))
    return 0


def command_validate_capture(args):
    capture = load_capture(args.capture)
    kinds = {}
    for operation in capture["operations"]:
        kinds[operation["type"]] = kinds.get(operation["type"], 0) + 1
    print(
        "valid capture: side=%s scenario=%s operations=%d unary=%d stream=%d" % (
            capture["header"]["side"],
            capture["header"]["scenarioId"],
            len(capture["operations"]),
            kinds.get("unary", 0),
            kinds.get("stream", 0),
        )
    )
    return 0


def command_validate_all(args):
    scenarios = load_scenarios(args.scenarios)
    total = 0
    missing = []
    invalid = []
    required_by_comparability = {
        "comparable": ("oracle", "native"),
        "native-only": ("native",),
        "oracle-only": ("oracle",),
        "not-comparable": (),
    }
    for scenario in scenarios.values():
        required = required_by_comparability.get(scenario.get("comparability", "comparable"), ("oracle", "native"))
        for side in ("oracle", "native"):
            path = capture_path(args.capture_root, scenario["id"], side)
            if not path.is_file():
                if side in required:
                    missing.append(str(path))
                continue
            try:
                capture = load_capture(path)
            except CaptureError as error:
                invalid.append("%s: %s" % (path, error))
                continue
            if capture["header"]["scenarioId"] != scenario["id"]:
                invalid.append("%s: scenario id mismatch" % path)
                continue
            total += 1
    if missing or invalid:
        for path in missing:
            print("missing capture: %s" % path, file=sys.stderr)
        for error in invalid:
            print("invalid capture: %s" % error, file=sys.stderr)
        return 2
    print("valid captures: %d" % total)
    return 0


def command_normalize_capture(args):
    capture = load_capture(args.input)
    normalized = normalize_capture(capture)
    if args.redact:
        redacted = redact_capture(normalized)
        write_jsonl(args.output, [redacted["header"]] + redacted["operations"])
    else:
        write_capture(args.output, normalized)
    print("normalized capture written: %s" % args.output)
    return 0


def selected_scenario(args):
    scenarios = load_scenarios(args.scenarios)
    scenario_id = getattr(args, "scenario_id", None)
    if scenario_id:
        try:
            return scenarios[scenario_id]
        except KeyError:
            raise ScenarioError("scenario %r is not in %s" % (scenario_id, args.scenarios))
    if len(scenarios) != 1:
        raise ScenarioError("--scenario-id is required when %s has %d scenarios" % (args.scenarios, len(scenarios)))
    return next(iter(scenarios.values()))


def command_compare(args):
    scenario = selected_scenario(args)
    oracle = load_normalized_capture(args.oracle, scenario) if args.oracle else None
    native = load_normalized_capture(args.native, scenario) if args.native else None
    report = compare_scenario(scenario, oracle, native)
    if args.output:
        write_json(args.output, report)
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        print_report(report)
    return verdict_exit(report)


def capture_path(root, scenario_id, side):
    return Path(root) / scenario_id / ("%s.capture.jsonl" % side)


def compare_run(scenarios_path, capture_root):
    scenarios = load_scenarios(scenarios_path)
    reports = []
    for scenario in scenarios.values():
        oracle_path = capture_path(capture_root, scenario["id"], "oracle")
        native_path = capture_path(capture_root, scenario["id"], "native")
        oracle = load_normalized_capture(oracle_path, scenario) if oracle_path.is_file() else None
        native = load_normalized_capture(native_path, scenario) if native_path.is_file() else None
        reports.append(compare_scenario(scenario, oracle, native))
    counts = {}
    for report in reports:
        verdict = report.get("verdict", "harness-error")
        counts[verdict] = counts.get(verdict, 0) + 1
    return {
        "reportFormat": "dsh.session-parity.run-report/v1",
        "scenariosPath": str(scenarios_path),
        "captureRoot": str(capture_root),
        "summary": {
            "total": len(reports),
            "match": counts.get("match", 0),
            "mismatch": counts.get("mismatch", 0),
            "notComparable": counts.get("not-comparable", 0),
            "missingCapture": counts.get("missing-capture", 0),
            "harnessError": counts.get("harness-error", 0),
        },
        "scenarios": reports,
    }


def run_report_exit(run_report):
    summary = run_report["summary"]
    if summary["harnessError"]:
        return 3
    if summary["mismatch"] or summary["missingCapture"]:
        return 2
    return 0


def command_compare_run(args):
    report = compare_run(args.scenarios, args.capture_root)
    if args.output:
        write_json(args.output, report)
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        summary = report["summary"]
        print(
            "scenarios: %(total)d match=%(match)d mismatch=%(mismatch)d "
            "not-comparable=%(notComparable)d missing=%(missingCapture)d harness-error=%(harnessError)d" % summary
        )
        for row in report["scenarios"]:
            print_report(row)
    return run_report_exit(report)


def command_proof_extract(args):
    manifest = extract_plan(args.plan)
    write_proof_manifest(args.output, manifest)
    print("proof manifest written: %s (%s)" % (args.output, manifest["status"]))
    return 0 if manifest["status"] == "ok" else 2


def scaffold_root():
    return Path(__file__).resolve().parent.parent


def command_selftest(args):
    root = scaffold_root()
    scenarios = root / "fixtures" / "scenarios.selftest.jsonl"
    captures = root / "fixtures" / "captures"
    report = compare_run(scenarios, captures)
    expected = {}
    for row in report["scenarios"]:
        expected[row["scenarioId"]] = row["verdict"]
        print_report(row)
    problems = []
    for scenario_id, verdict in sorted(expected.items()):
        wanted = "not-comparable" if scenario_id == "sessions.delete.native-only" else "match"
        if verdict != wanted:
            problems.append("%s wanted %s got %s" % (scenario_id, wanted, verdict))
    if problems:
        print("selftest failed:")
        for problem in problems:
            print("  " + problem)
        return 2
    print("selftest passed: %d fixture rows" % len(expected))
    return 0


def build_parser():
    parser = argparse.ArgumentParser(
        prog="session-parity",
        description="Validate, normalize, compare, and extract proof for goal-10.6 Session wire captures.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    validate_scenarios = sub.add_parser("validate-scenarios", help="validate a scenario JSONL file")
    validate_scenarios.add_argument("scenarios", type=Path)
    validate_scenarios.set_defaults(func=command_validate_scenarios)

    validate_capture = sub.add_parser("validate-capture", help="validate one capture JSONL file")
    validate_capture.add_argument("capture", type=Path)
    validate_capture.set_defaults(func=command_validate_capture)

    validate_all = sub.add_parser("validate-all", help="validate every oracle/native capture under a capture root")
    validate_all.add_argument("--scenarios", required=True, type=Path)
    validate_all.add_argument("--capture-root", required=True, type=Path)
    validate_all.set_defaults(func=command_validate_all)

    normalize = sub.add_parser("normalize-capture", help="normalize one capture JSONL file")
    normalize.add_argument("input", type=Path)
    normalize.add_argument("output", type=Path)
    normalize.add_argument("--redact", action="store_true", help="redact the normalized output for durable storage")
    normalize.set_defaults(func=command_normalize_capture)

    compare = sub.add_parser("compare", help="compare one scenario from two capture files")
    compare.add_argument("--scenarios", required=True, type=Path)
    compare.add_argument("--scenario-id")
    compare.add_argument("--oracle", type=Path)
    compare.add_argument("--native", type=Path)
    compare.add_argument("--output", type=Path)
    compare.add_argument("--json", action="store_true")
    compare.set_defaults(func=command_compare)

    run = sub.add_parser("compare-run", help="compare a scenario suite using <capture-root>/<scenario>/<side>.capture.jsonl")
    run.add_argument("--scenarios", required=True, type=Path)
    run.add_argument("--capture-root", required=True, type=Path)
    run.add_argument("--output", type=Path)
    run.add_argument("--json", action="store_true")
    run.set_defaults(func=command_compare_run)

    proof = sub.add_parser("proof-extract", help="extract a durable proof manifest from existing files")
    proof.add_argument("plan", type=Path)
    proof.add_argument("--output", required=True, type=Path)
    proof.set_defaults(func=command_proof_extract)

    selftest = sub.add_parser("selftest", help="run the checked-in capture fixture suite")
    selftest.set_defaults(func=command_selftest)
    return parser


def main(argv=None):
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except (CaptureError, ScenarioError, ProofError, OSError, ValueError) as error:
        print("session-parity: %s" % error, file=sys.stderr)
        return 3


if __name__ == "__main__":
    raise SystemExit(main())
