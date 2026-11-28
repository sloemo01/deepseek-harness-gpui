#!/usr/bin/env python3
"""Read-only source parity probe for stream/event ordering migration evidence.

The probe scans exact oracle and Rust files without compiling or mutating either
checkout. It reports line-referenced pass/fail evidence for a small set of
high-risk ordering, retry, and reconnect seams. It is a tripwire, not a proof of
behavioral parity; use stream_event_checker.py for normalized execution traces.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any


def read_lines(path: Path) -> list[str]:
    try:
        return path.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []


def find(lines: list[str], needle: str) -> list[int]:
    return [index + 1 for index, line in enumerate(lines) if needle in line]


def window(lines: list[str], line: int, radius: int = 5) -> str:
    start = max(0, line - radius - 1)
    end = min(len(lines), line + radius)
    return "\n".join(lines[start:end])


def evidence(path: Path, line: int | None) -> dict[str, Any]:
    return {"path": str(path), **({"line": line} if line is not None else {})}


def check_revision_error(ts_root: Path, rust_root: Path) -> list[dict[str, Any]]:
    ts_path = ts_root / "packages/api/session-controller/src/client/transport.ts"
    rust_path = rust_root / "rust/crates/api/session-controller/src/units/u002/transport.rs"
    ts = read_lines(ts_path)
    rust = read_lines(rust_path)
    results = []
    for label, path, lines, required in [
        ("typescript_revision_gap_is_carrier_failure", ts_path, ts, "RemoteStreamCarrierError"),
        ("rust_revision_gap_is_carrier_failure", rust_path, rust, "carrier"),
    ]:
        marks = find(lines, "session assistant stream skipped revision")
        first = marks[0] if marks else None
        nearby = window(lines, first, 5) if first is not None else ""
        ok = first is not None and required in nearby
        result = {
            "id": label,
            "status": "pass" if ok else "fail",
            "evidence": [evidence(path, first)],
            "required": required,
        }
        if first is not None and not ok:
            result["observed"] = "RemoteError::internal" if "RemoteError::internal" in nearby else nearby
        results.append(result)
    return results


def check_retry(ts_root: Path, rust_root: Path) -> list[dict[str, Any]]:
    ts_retry = ts_root / "packages/llm/llm-retry/src/index.ts"
    rust_retry_unit = rust_root / "rust/crates/llm/llm-retry/src/units/u089a/mod.rs"
    ts_agent = ts_root / "packages/core/agent-loop/src/agent.ts"
    rust_driver = rust_root / "rust/crates/core/agent-loop/src/driver.rs"
    ts_retry_lines = read_lines(ts_retry)
    rust_retry_lines = read_lines(rust_retry_unit)
    ts_agent_lines = read_lines(ts_agent)
    rust_driver_lines = read_lines(rust_driver)
    required_retry = ["agent/request-error", "llm/retry", "llm/retry-started"]
    missing_ts = [needle for needle in required_retry if not find(ts_retry_lines, needle)]
    rust_joined = "\n".join(rust_retry_lines)
    rust_placeholder = "Replace this placeholder" in rust_joined
    missing_rust = [needle for needle in ["agent/request-error", "request_error", "llm/retry", "llm/retry-started"] if needle not in rust_joined]
    ts_agent_mark = (find(ts_agent_lines, "agent/request-error") or [None])[0]
    rust_agent_marks = find(rust_driver_lines, "request-error") + find(rust_driver_lines, "request_error")
    return [
        {
            "id": "typescript_retry_executor_writes_durable_retry_events",
            "status": "pass" if not missing_ts else "fail",
            "missing": missing_ts,
            "evidence": [evidence(ts_retry, (find(ts_retry_lines, "llm/retry-started") or find(ts_retry_lines, "llm/retry") or [None])[0])],
        },
        {
            "id": "rust_retry_executor_writes_durable_retry_events",
            "status": "fail" if rust_placeholder or missing_rust else "pass",
            "missing": missing_rust,
            "placeholder": rust_placeholder,
            "evidence": [evidence(rust_retry_unit, 3 if rust_placeholder else None)],
        },
        {
            "id": "typescript_agent_loop_exposes_request_error_recovery",
            "status": "pass" if ts_agent_mark is not None else "fail",
            "evidence": [evidence(ts_agent, ts_agent_mark)],
        },
        {
            "id": "rust_agent_loop_exposes_request_error_recovery",
            "status": "pass" if rust_agent_marks else "fail",
            "evidence": [evidence(rust_driver, rust_agent_marks[0] if rust_agent_marks else None)],
        },
    ]


def check_commit_ordering(ts_root: Path, rust_root: Path) -> list[dict[str, Any]]:
    ts_path = ts_root / "packages/core/agent-loop/src/assistant-stream.ts"
    rust_path = rust_root / "rust/crates/core/agent-loop/src/assistant_stream.rs"
    ts = read_lines(ts_path)
    rust = read_lines(rust_path)
    results = []
    ts_append = (find(ts, "seq = append()") or [None])[0]
    ts_emit = (find(ts, "type: 'end'") or [None])[0]
    rust_commit = (find(rust, "let committed = commit(session, event).await") or [None])[0]
    rust_publish = (find(rust, "AssistantFrame::End") or [None])[0]
    for label, path, first, second in [
        ("typescript_durable_commit_precedes_end_frame", ts_path, ts_append, ts_emit),
        ("rust_durable_commit_precedes_end_frame", rust_path, rust_commit, rust_publish),
    ]:
        ok = first is not None and second is not None and first < second
        results.append({
            "id": label,
            "status": "pass" if ok else "fail",
            "evidence": [evidence(path, first), evidence(path, second)],
        })
    return results


def probe(ts_root: Path, rust_root: Path) -> dict[str, Any]:
    checks = check_revision_error(ts_root, rust_root) + check_retry(ts_root, rust_root) + check_commit_ordering(ts_root, rust_root)
    return {
        "schema": "dsh-stream-source-parity-report/v1",
        "tsRoot": str(ts_root),
        "rustRoot": str(rust_root),
        "ok": all(check["status"] == "pass" for check in checks),
        "checks": checks,
        "limitations": [
            "Static source probe only; it does not compile or execute either implementation.",
            "Absence results mean the exact oracle seam was not detected in the inspected files, not that no implementation can exist elsewhere.",
        ],
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Scan read-only TypeScript/Rust source parity evidence.")
    parser.add_argument("--ts-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness"))
    parser.add_argument("--rust-root", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args(argv)
    report = probe(args.ts_root, args.rust_root)
    text = json.dumps(report, indent=2) + "\n"
    if args.output is not None:
        args.output.write_text(text, encoding="utf-8")
    print(text, end="")
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
