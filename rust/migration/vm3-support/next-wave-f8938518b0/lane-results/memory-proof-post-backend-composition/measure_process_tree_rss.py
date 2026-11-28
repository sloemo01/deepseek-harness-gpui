#!/usr/bin/env python3
"""Small external process-tree RSS sampler for macOS/Linux.

The harness launches one real command in an isolated session, externally samples
`ps` without instrumenting product code, tracks descendants even when they enter
a new process group, and writes JSONL plus a compact machine-readable summary.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any


def ps_rows() -> dict[int, dict[str, Any]]:
    output = subprocess.check_output(
        ["ps", "-A", "-o", "pid=,ppid=,pgid=,rss=,comm="],
        text=True,
        stderr=subprocess.DEVNULL,
    )
    rows: dict[int, dict[str, Any]] = {}
    for line in output.splitlines():
        parts = line.strip().split(None, 4)
        if len(parts) != 5:
            continue
        try:
            pid, ppid, pgid, rss_kib = (int(part) for part in parts[:4])
        except ValueError:
            continue
        rows[pid] = {
            "pid": pid,
            "ppid": ppid,
            "pgid": pgid,
            "rss_mib": round(rss_kib / 1024, 3),
            "comm": parts[4],
        }
    return rows


def sample(root_pid: int, root_pgid: int, tracked: set[int], started: float) -> dict[str, Any]:
    rows = ps_rows()
    changed = True
    while changed:
        changed = False
        for pid, row in rows.items():
            if pid in tracked:
                continue
            if pid == root_pid or row["pgid"] == root_pgid or row["ppid"] in tracked:
                tracked.add(pid)
                changed = True
    processes = [rows[pid] for pid in sorted(tracked) if pid in rows]
    return {
        "type": "sample",
        "elapsed_ms": round((time.monotonic() - started) * 1000, 3),
        "total_rss_mib": round(sum(row["rss_mib"] for row in processes), 3),
        "process_count": len(processes),
        "process_names": [Path(row["comm"]).name for row in processes],
        "processes": processes,
    }


def nearest(samples: list[dict[str, Any]], elapsed_ms: int) -> dict[str, Any] | None:
    rows = [row for row in samples if row["elapsed_ms"] <= elapsed_ms]
    return rows[-1] if rows else None


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--command", required=True, help="JSON array command to launch")
    parser.add_argument("--cwd", type=Path)
    parser.add_argument("--env", default="{}", help="JSON object of environment overrides")
    parser.add_argument("--isolated-state", action="store_true", help="create isolated HOME/DSH_HOME/desktop dirs and export them")
    parser.add_argument("--duration-ms", type=int, default=20000)
    parser.add_argument("--interval-ms", type=int, default=100)
    parser.add_argument("--output-prefix", type=Path, required=True)
    parser.add_argument("--keep-state", action="store_true")
    args = parser.parse_args(argv)

    command = json.loads(args.command)
    if not isinstance(command, list) or not command or not all(isinstance(part, str) for part in command):
        raise SystemExit("--command must be a non-empty JSON string array")
    env_overrides = json.loads(args.env)
    if not isinstance(env_overrides, dict):
        raise SystemExit("--env must be a JSON object")

    args.output_prefix.parent.mkdir(parents=True, exist_ok=True)
    state_root = Path(tempfile.mkdtemp(prefix="dsh-memory-proof-state-"))
    env = os.environ.copy()
    env.update({str(key): str(value) for key, value in env_overrides.items()})
    if args.isolated_state:
        home = state_root / "home"
        dsh_home = state_root / "dsh-home"
        instance = state_root / "instance"
        project = state_root / "project"
        for path in (home, dsh_home, instance, project):
            path.mkdir(parents=True, exist_ok=True)
        env.update({
            "HOME": str(home),
            "DSH_HOME": str(dsh_home),
            "DSH_DESKTOP_INSTANCE_DIR": str(instance),
            "DSH_DESKTOP_PROJECT_DIR": str(project),
        })

    stdout_path = args.output_prefix.with_suffix(".stdout.log")
    stderr_path = args.output_prefix.with_suffix(".stderr.log")
    jsonl_path = args.output_prefix.with_suffix(".jsonl")
    summary_path = args.output_prefix.with_suffix(".summary.json")
    started = time.monotonic()
    samples: list[dict[str, Any]] = []
    first_backend = None
    first_node = None
    with stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
        process = subprocess.Popen(
            command,
            cwd=str(args.cwd) if args.cwd else None,
            env=env,
            stdout=stdout,
            stderr=stderr,
            start_new_session=True,
        )
        root_pgid = os.getpgid(process.pid)
        tracked = {process.pid}
        with jsonl_path.open("w", encoding="utf-8") as jsonl:
            def write(row: dict[str, Any]) -> None:
                jsonl.write(json.dumps(row, sort_keys=True) + "\n")
                jsonl.flush()

            write({"type": "start", "pid": process.pid, "pgid": root_pgid, "command": command, "state_root": str(state_root)})
            while (time.monotonic() - started) * 1000 < args.duration_ms and process.poll() is None:
                row = sample(process.pid, root_pgid, tracked, started)
                samples.append(row)
                write(row)
                names = set(row["process_names"])
                if first_backend is None and "dsh" in names:
                    first_backend = row
                if first_node is None and any(name.startswith("node") for name in names):
                    first_node = row
                time.sleep(args.interval_ms / 1000)
            if process.poll() is None:
                try:
                    os.killpg(root_pgid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    try:
                        os.killpg(root_pgid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    process.wait(timeout=3)
            exit_code = process.returncode
            write({"type": "exit", "exit_code": exit_code, "elapsed_ms": round((time.monotonic() - started) * 1000, 3)})

    peak_sample = max(samples, key=lambda row: row["total_rss_mib"], default=None)
    summary = {
        "schema": "dsh-process-tree-rss-summary/v1",
        "command": command,
        "platform": f"{sys.platform}-{os.uname().machine}",
        "os": " ".join(os.uname()[:4]),
        "duration_ms": args.duration_ms,
        "interval_ms": args.interval_ms,
        "exit_code": exit_code,
        "state_root_removed": not args.keep_state,
        "rss_mib": {
            "first_sample": samples[0] if samples else None,
            "launch_2s": nearest(samples, 2000),
            "idle_10s": nearest(samples, 10000),
            "final_before_sigterm": samples[-1] if samples else None,
            "backend_first_seen": first_backend,
            "node_bridge_first_seen": first_node,
            "peak_sample": peak_sample,
            "peak_total": peak_sample["total_rss_mib"] if peak_sample else None,
        },
        "artifacts": {"jsonl": str(jsonl_path), "stdout": str(stdout_path), "stderr": str(stderr_path)},
    }
    summary_path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps(summary["rss_mib"], indent=2, sort_keys=True))
    if not args.keep_state:
        shutil.rmtree(state_root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
