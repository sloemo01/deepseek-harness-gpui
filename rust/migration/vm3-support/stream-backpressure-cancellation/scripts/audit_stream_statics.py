#!/usr/bin/env python3
"""Static validation audit for the stream backpressure/cancellation lane.

This is deliberately source-only: it does not compile Rust or TypeScript and
never writes outside this lane. It validates the lane's machine-readable files,
checks that evidence anchor files exist, scans for implementation hooks needed
by the dynamic harness, and reports known high-risk implementation patterns as
warnings for behavioral confirmation.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

LANE_ROOT = Path(__file__).resolve().parents[1]

HOOKS: dict[str, dict[str, Any]] = {
    "server_connection_backpressure": {
        "path": "rust/crates/api/gateway/src/units/u001/stream_server.rs",
        "markers": ["queued_bytes", "backlog_drained", "stream_outbox_bytes"],
    },
    "server_cancel_escape": {
        "path": "rust/crates/api/gateway/src/units/u001/stream_server.rs",
        "markers": ["cancel.is_cancelled()", "Remote stream cancelled"],
    },
    "server_shutdown_cleanup": {
        "path": "rust/crates/api/gateway/src/units/u001/stream_server.rs",
        "markers": ["Remote stream socket closed", "writer_task.abort()", "timeout"],
    },
    "bounded_server_uplink": {
        "path": "rust/crates/api/gateway/src/units/u001/uplink.rs",
        "markers": ["gateway/uplink-overflow", "item after end", "frame_bytes"],
    },
    "client_reconnect_owner": {
        "path": "rust/crates/api/gateway/src/units/u001/client_stream.rs",
        "markers": ["reconnect requested", "wait_for_reconnect", "Remote stream client disposed"],
    },
    "client_terminal_uplink_stop": {
        "path": "rust/crates/api/gateway/src/units/u001/client_stream.rs",
        "markers": ["Remote stream terminal frame received", "pump_uplink", "uplink.close()"],
    },
    "remote_stream_retry_policy": {
        "path": "rust/crates/api/gateway/src/units/u001/remote_stream.rs",
        "markers": ["wait_for_retry", "attempt == 1", "carrier_failed"],
    },
    "journal_gap_repair": {
        "path": "rust/crates/api/gateway/src/units/u001/client_journal.rs",
        "markers": ["read_page", "partially overlapping entry", "discontinuous"],
    },
    "subprocess_bounded_output": {
        "path": "rust/crates/subprocess/subprocess-local/src/local.rs",
        "markers": ["EVENT_CAPACITY", "OutputTail", "stop_child", "drain_grace"],
    },
    "process_shutdown_bound": {
        "path": "rust/crates/host/src/shutdown.rs",
        "markers": ["PROCESS_SHUTDOWN_TIMEOUT", "interrupted_again", "Exit::Force"],
    },
}

RISK_PROBES: dict[str, dict[str, Any]] = {
    "server_send_ack_blocks_before_backpressure_check": {
        "path": "rust/crates/api/gateway/src/units/u001/stream_server.rs",
        "needle": "let send = outbox",
        "message": "server pump enters Outbox::send before its cancellation-aware backlog wait; behavioral test SV-BP-003 must prove cancellation is not pinned behind a blocked write",
    },
    "client_cancellation_wakes_pending_read": {
        "path": "rust/crates/api/gateway/src/units/u001/client_stream.rs",
        "needle": "if self.signal.is_cancelled()",
        "message": "client cancellation is polled in LogicalRemoteStream; behavioral test CL-CX-001 must prove a pending read wakes immediately after cancel",
    },
    "terminal_controller_runtime_placeholder": {
        "path": "rust/crates/api/terminal-controller/src/units/u004b/mod.rs",
        "needle": "Replace this placeholder",
        "message": "terminal-controller runtime is still a placeholder, so terminal follower validation is blocked until the owning lane lands it",
    },
}


def load_json(path: Path) -> Any:
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def ref_path(reference: Any) -> str | None:
    if isinstance(reference, dict) and isinstance(reference.get("path"), str):
        return reference["path"]
    return None


def audit_lane_files() -> list[str]:
    problems: list[str] = []
    matrix_path = LANE_ROOT / "validation-matrix.json"
    risks_path = LANE_ROOT / "risk-register.json"
    for path in (matrix_path, risks_path):
        if not path.exists():
            problems.append(f"missing {path.relative_to(LANE_ROOT)}")
    if problems:
        return problems
    try:
        matrix = load_json(matrix_path)
        risks = load_json(risks_path)
    except (OSError, json.JSONDecodeError) as error:
        return [f"invalid lane JSON: {error}"]

    scenarios = matrix.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        problems.append("validation-matrix.json: scenarios must be a nonempty list")
    else:
        ids: set[str] = set()
        for index, scenario in enumerate(scenarios):
            if not isinstance(scenario, dict):
                problems.append(f"scenario {index}: must be an object")
                continue
            scenario_id = scenario.get("id")
            if not isinstance(scenario_id, str) or not scenario_id:
                problems.append(f"scenario {index}: missing id")
            elif scenario_id in ids:
                problems.append(f"scenario {scenario_id}: duplicate id")
            else:
                ids.add(scenario_id)
            for field in ("priority", "layer", "oracle_evidence", "expected_invariant"):
                if field not in scenario:
                    problems.append(f"scenario {scenario_id or index}: missing {field}")

    risk_items = risks.get("risks")
    if not isinstance(risk_items, list) or not risk_items:
        problems.append("risk-register.json: risks must be a nonempty list")
    else:
        ids = set()
        for index, risk in enumerate(risk_items):
            if not isinstance(risk, dict):
                problems.append(f"risk {index}: must be an object")
                continue
            risk_id = risk.get("id")
            if not isinstance(risk_id, str) or not risk_id:
                problems.append(f"risk {index}: missing id")
            elif risk_id in ids:
                problems.append(f"risk {risk_id}: duplicate id")
            else:
                ids.add(risk_id)
            for field in ("priority", "status", "evidence", "validation"):
                if field not in risk:
                    problems.append(f"risk {risk_id or index}: missing {field}")
    return problems


def audit_references(root: Path, checkout: Path, label: str) -> list[str]:
    problems: list[str] = []
    for name in ("validation-matrix.json", "risk-register.json"):
        path = root / name
        if not path.exists():
            continue
        try:
            document = load_json(path)
        except (OSError, json.JSONDecodeError):
            continue
        stack = [document]
        while stack:
            value = stack.pop()
            if isinstance(value, dict):
                if "path" in value and isinstance(value["path"], str):
                    candidate = value["path"]
                    repository = value.get("repository")
                    repository_matches = repository in (None, label.lower())
                    if repository_matches and candidate.startswith(("rust/", "crates/", "packages/", "apps/", "benchmarks/")):
                        if not (checkout / candidate).exists():
                            problems.append(f"{name}: missing {label} evidence path {candidate}")
                stack.extend(value.values())
            elif isinstance(value, list):
                stack.extend(value)
    return problems


def audit_hooks(rust_checkout: Path) -> tuple[list[dict[str, Any]], list[str]]:
    results: list[dict[str, Any]] = []
    problems: list[str] = []
    for hook_id, spec in HOOKS.items():
        relative = spec["path"]
        path = rust_checkout / relative
        if not path.exists():
            results.append({"id": hook_id, "status": "missing-file", "path": relative})
            problems.append(f"hook {hook_id}: missing {relative}")
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        missing = [marker for marker in spec["markers"] if marker not in text]
        status = "present" if not missing else "missing-markers"
        results.append({"id": hook_id, "status": status, "path": relative, "missing": missing})
        if missing:
            problems.append(f"hook {hook_id}: missing markers {missing}")
    return results, problems


def audit_risk_probes(rust_checkout: Path) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    for probe_id, spec in RISK_PROBES.items():
        relative = spec["path"]
        path = rust_checkout / relative
        if not path.exists():
            results.append({"id": probe_id, "status": "missing-file", "path": relative})
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        present = spec["needle"] in text
        results.append({
            "id": probe_id,
            "status": "behavioral-confirmation-required" if present else "pattern-not-found",
            "path": relative,
            "message": spec["message"],
        })
    return results


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-checkout", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument("--oracle-checkout", type=Path, default=Path("/Users/devin/repos/deepseek-harness"))
    parser.add_argument("--json", action="store_true", help="emit machine-readable report")
    args = parser.parse_args(argv)

    lane_problems = audit_lane_files()
    reference_problems = []
    reference_problems.extend(audit_references(LANE_ROOT, args.rust_checkout, "Rust"))
    reference_problems.extend(audit_references(LANE_ROOT, args.oracle_checkout, "oracle"))
    hooks, hook_problems = audit_hooks(args.rust_checkout)
    probes = audit_risk_probes(args.rust_checkout)

    structural_problems = lane_problems + reference_problems + hook_problems
    report = {
        "lane_root": str(LANE_ROOT),
        "rust_checkout": str(args.rust_checkout),
        "oracle_checkout": str(args.oracle_checkout),
        "valid": not structural_problems,
        "structural_problems": structural_problems,
        "hooks": hooks,
        "risk_probes": probes,
    }
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(("VALID" if not structural_problems else "INVALID") + ": stream validation static audit")
        for problem in structural_problems:
            print(f"problem: {problem}")
        for probe in probes:
            print(f"risk-probe {probe['id']}: {probe['status']} — {probe.get('message', '')}")
    return 1 if structural_problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
