"""Exact comparators for normalized unary and stream captures."""

from . import REPORT_FORMAT
from .capture import capture_is_complete, operation_map as capture_operation_map
from .causes import validate_written_cause
from .jsonutil import preview_json
from .normalize import event_entry_seq, is_event_entry_array
from .redaction import redact_value
from .scenario import operation_map as scenario_operation_map
from .scenario import required_side


class CompareError(ValueError):
    pass


MISSING = object()


def json_type(value):
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "number"
    if isinstance(value, str):
        return "string"
    if isinstance(value, list):
        return "array"
    if isinstance(value, dict):
        return "object"
    return type(value).__name__


def same_json_type(left, right):
    return json_type(left) == json_type(right)


def preview(value):
    if value is MISSING:
        return "<missing>"
    return preview_json(redact_value(value))


def add_diff(diffs, path, message, oracle=MISSING, native=MISSING, limit=40):
    if len(diffs) >= limit:
        return
    diffs.append({
        "path": path,
        "message": message,
        "oracle": preview(oracle),
        "native": preview(native),
    })


def event_order_diffs(value, path, side, diffs):
    if not is_event_entry_array(value):
        return
    seqs = [event_entry_seq(item) for item in value]
    seen = set()
    duplicates = sorted(set(seq for seq in seqs if seq in seen or seen.add(seq)))
    increasing = all(left < right for left, right in zip(seqs, seqs[1:]))
    if duplicates or not increasing:
        message = "%s durable event array is not strictly increasing by seq" % side
        if duplicates:
            message += " (duplicate seqs %s)" % duplicates
        add_diff(
            diffs,
            path,
            message,
            seqs if side == "oracle" else MISSING,
            seqs if side == "native" else MISSING,
        )


def compare_values_exact(oracle, native, path="$", diffs=None):
    """Compare two JSON values exactly, object-key order aside.

    Array order is significant. Boolean and numeric types are distinct even
    though Python considers bool a subclass of int. Nested arrays of durable
    `{type:event,event:{seq}}` entries additionally must be strictly increasing
    by seq on each side; two identically misordered arrays are still a wire
    mismatch because the contract itself is ordered.
    """
    if diffs is None:
        diffs = []
    event_order_diffs(oracle, path, "oracle", diffs)
    event_order_diffs(native, path, "native", diffs)
    if not same_json_type(oracle, native):
        add_diff(
            diffs,
            path,
            "JSON type differs: oracle %s, native %s" % (json_type(oracle), json_type(native)),
            oracle,
            native,
        )
        return diffs
    if isinstance(oracle, dict):
        oracle_keys = set(oracle)
        native_keys = set(native)
        if oracle_keys != native_keys:
            only_oracle = sorted(oracle_keys - native_keys)
            only_native = sorted(native_keys - oracle_keys)
            add_diff(
                diffs,
                path,
                "object keys differ; oracle-only %s, native-only %s" % (only_oracle, only_native),
                dict((key, oracle[key]) for key in only_oracle),
                dict((key, native[key]) for key in only_native),
            )
        for key in sorted(oracle_keys & native_keys):
            compare_values_exact(oracle[key], native[key], path + "." + str(key), diffs)
        return diffs
    if isinstance(oracle, list):
        if len(oracle) != len(native):
            add_diff(
                diffs,
                path,
                "array length differs: oracle %d, native %d" % (len(oracle), len(native)),
                oracle,
                native,
            )
        for index, pair in enumerate(zip(oracle, native)):
            compare_values_exact(pair[0], pair[1], path + "[%d]" % index, diffs)
        return diffs
    if oracle != native:
        add_diff(diffs, path, "scalar value differs", oracle, native)
    return diffs


def compare_event_arrays_exact(oracle_events, native_events, path="$.events"):
    """Exact event-array comparison with strict sequence-order validation."""
    return compare_values_exact(oracle_events, native_events, path, [])


def expectation_diffs(scenario_operation, operation, side, path, diffs):
    expect = scenario_operation.get("expect", {}) if scenario_operation else {}
    expected_status = expect.get("status")
    if not expected_status or not operation:
        return
    if operation.get("type") == "unary":
        actual = operation.get("outcome", {}).get("status")
    else:
        terminal = operation.get("terminal", {})
        actual = "error" if terminal.get("type") == "error" else "ok"
    if actual != expected_status:
        add_diff(
            diffs,
            path,
            "%s capture status %r does not satisfy scenario expectation %r" % (side, actual, expected_status),
            actual if side == "oracle" else MISSING,
            actual if side == "native" else MISSING,
        )


def compare_unary(scenario_operation, oracle_operation, native_operation, path):
    diffs = []
    compare_values_exact(oracle_operation.get("endpoint"), native_operation.get("endpoint"), path + ".endpoint", diffs)
    compare_values_exact(oracle_operation.get("request"), native_operation.get("request"), path + ".request", diffs)
    compare_values_exact(oracle_operation.get("outcome"), native_operation.get("outcome"), path + ".outcome", diffs)
    expectation_diffs(scenario_operation, oracle_operation, "oracle", path, diffs)
    expectation_diffs(scenario_operation, native_operation, "native", path, diffs)
    return diffs


def downlink_item_projection(frames, stop_after_items=None):
    """Project frames to the logical downlink items compared by the harness.

    Uplink cancellation/control timing is transport scheduling, not Session
    wire data. Positions are reassigned after uplink removal; capture validation
    already proved the original frame indexes were dense.
    """
    projected = []
    for frame in frames:
        if frame.get("direction") != "down" or frame.get("type") != "item":
            continue
        if stop_after_items is not None and len(projected) >= stop_after_items:
            break
        projected.append({"position": len(projected), "value": frame.get("value")})
    return projected


def terminal_projection(terminal, stop_after_items=None):
    copied = dict(terminal or {})
    if stop_after_items is not None and copied.get("type") in ("cancelled", "capture-ended"):
        return {"type": "capture-stopped"}
    if copied.get("type") == "capture-ended":
        return {
            "type": "capture-ended",
            "reason": copied.get("reason"),
            "afterItems": copied.get("afterItems"),
        }
    return copied


def compare_stream(scenario_operation, oracle_operation, native_operation, path):
    diffs = []
    compare_values_exact(oracle_operation.get("endpoint"), native_operation.get("endpoint"), path + ".endpoint", diffs)
    compare_values_exact(oracle_operation.get("request"), native_operation.get("request"), path + ".request", diffs)
    stop = None
    if scenario_operation:
        stop = scenario_operation.get("capture", {}).get("stopAfterItems")
    oracle_frames = downlink_item_projection(oracle_operation.get("frames", []), stop)
    native_frames = downlink_item_projection(native_operation.get("frames", []), stop)
    compare_values_exact(oracle_frames, native_frames, path + ".frames", diffs)
    oracle_terminal = terminal_projection(oracle_operation.get("terminal"), stop)
    native_terminal = terminal_projection(native_operation.get("terminal"), stop)
    compare_values_exact(oracle_terminal, native_terminal, path + ".terminal", diffs)
    expectation_diffs(scenario_operation, oracle_operation, "oracle", path, diffs)
    expectation_diffs(scenario_operation, native_operation, "native", path, diffs)
    return diffs


def compare_operation(scenario_operation, oracle_operation, native_operation, operation_name):
    path = "$.operations.%s" % operation_name
    if oracle_operation is None or native_operation is None:
        diffs = []
        add_diff(
            diffs,
            path,
            "operation capture is missing on one side",
            oracle_operation if oracle_operation is not None else MISSING,
            native_operation if native_operation is not None else MISSING,
        )
        return diffs
    if oracle_operation.get("type") != native_operation.get("type"):
        diffs = []
        add_diff(diffs, path, "operation kind differs", oracle_operation.get("type"), native_operation.get("type"))
        return diffs
    if oracle_operation.get("type") == "stream":
        return compare_stream(scenario_operation, oracle_operation, native_operation, path)
    return compare_unary(scenario_operation, oracle_operation, native_operation, path)


def compare_captures(oracle_capture, native_capture, scenario=None):
    """Compare two normalized captures operation-by-operation."""
    if oracle_capture["header"].get("side") != "oracle":
        raise CompareError("oracle capture header side is not oracle")
    if native_capture["header"].get("side") != "native":
        raise CompareError("native capture header side is not native")
    oracle_ops = capture_operation_map(oracle_capture)
    native_ops = capture_operation_map(native_capture)
    scenario_ops = scenario_operation_map(scenario) if scenario else {}
    operation_names = list(scenario_ops) if scenario else sorted(set(oracle_ops) | set(native_ops))
    rows = []
    operation_diffs = []
    for name in operation_names:
        diffs = compare_operation(scenario_ops.get(name), oracle_ops.get(name), native_ops.get(name), name)
        rows.append({"operation": name, "verdict": "mismatch" if diffs else "match", "diffs": diffs})
        operation_diffs.extend(diffs)
    capture_diffs = []
    extra_oracle = sorted(set(oracle_ops) - set(operation_names))
    extra_native = sorted(set(native_ops) - set(operation_names))
    if extra_oracle or extra_native:
        add_diff(capture_diffs, "$.operations", "capture contains operations outside the scenario", extra_oracle, extra_native)
    for side, capture in (("oracle", oracle_capture), ("native", native_capture)):
        if not capture_is_complete(capture):
            add_diff(
                capture_diffs,
                "$.captureComplete",
                "%s capture is marked incomplete" % side,
                False if side == "oracle" else MISSING,
                False if side == "native" else MISSING,
            )
    if scenario:
        for side, capture in (("oracle", oracle_capture), ("native", native_capture)):
            if capture["header"].get("scenarioId") != scenario["id"]:
                add_diff(
                    capture_diffs,
                    "$.scenarioId",
                    "%s capture belongs to scenario %r, not %r" % (side, capture["header"].get("scenarioId"), scenario["id"]),
                    capture["header"].get("scenarioId") if side == "oracle" else MISSING,
                    capture["header"].get("scenarioId") if side == "native" else MISSING,
                )
    verdict = "mismatch" if operation_diffs or capture_diffs else "match"
    return {
        "reportFormat": REPORT_FORMAT,
        "scenarioId": scenario["id"] if scenario else oracle_capture["header"].get("scenarioId"),
        "verdict": verdict,
        "operations": rows,
        "captureDiagnostics": capture_diffs,
    }


def coverage_diffs(scenario, capture, side):
    ops = capture_operation_map(capture)
    diffs = []
    for operation in scenario["operations"]:
        if operation["id"] not in ops:
            add_diff(diffs, "$.operations.%s" % operation["id"], "%s capture lacks required operation" % side)
        elif ops[operation["id"]]["type"] != operation["kind"]:
            add_diff(
                diffs,
                "$.operations.%s" % operation["id"],
                "%s operation kind differs from scenario" % side,
                operation["kind"] if side == "oracle" else MISSING,
                operation["kind"] if side == "native" else MISSING,
            )
    if not capture_is_complete(capture):
        add_diff(diffs, "$.captureComplete", "%s capture is incomplete" % side)
    if capture["header"].get("scenarioId") != scenario["id"]:
        add_diff(diffs, "$.scenarioId", "%s capture scenarioId differs" % side)
    return diffs


def compare_scenario(scenario, oracle_capture=None, native_capture=None):
    """Compare one scenario or classify a written non-comparable surface."""
    comparability = scenario.get("comparability", "comparable")
    if comparability != "comparable":
        cause_errors = validate_written_cause(scenario.get("writtenCause"))
        if cause_errors:
            return {
                "reportFormat": REPORT_FORMAT,
                "scenarioId": scenario["id"],
                "verdict": "harness-error",
                "errors": cause_errors,
                "operations": [],
                "captureDiagnostics": [],
            }
        side = required_side(comparability)
        capture = native_capture if side == "native" else oracle_capture if side == "oracle" else None
        if comparability in ("native-only", "oracle-only"):
            if capture is None:
                return {
                    "reportFormat": REPORT_FORMAT,
                    "scenarioId": scenario["id"],
                    "verdict": "missing-capture",
                    "writtenCause": scenario["writtenCause"],
                    "operations": [],
                    "captureDiagnostics": [],
                }
            diffs = coverage_diffs(scenario, capture, side)
            return {
                "reportFormat": REPORT_FORMAT,
                "scenarioId": scenario["id"],
                "verdict": "mismatch" if diffs else "not-comparable",
                "writtenCause": scenario["writtenCause"],
                "operations": [],
                "captureDiagnostics": diffs,
            }
        return {
            "reportFormat": REPORT_FORMAT,
            "scenarioId": scenario["id"],
            "verdict": "not-comparable",
            "writtenCause": scenario["writtenCause"],
            "operations": [],
            "captureDiagnostics": [],
        }
    if oracle_capture is None or native_capture is None:
        return {
            "reportFormat": REPORT_FORMAT,
            "scenarioId": scenario["id"],
            "verdict": "missing-capture",
            "operations": [],
            "captureDiagnostics": [],
        }
    return compare_captures(oracle_capture, native_capture, scenario)
