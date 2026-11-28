#!/usr/bin/env python3
"""Run or observe a benchmark adapter while sampling process-tree RSS on macOS/Linux.

This is a reference harness, not production code. It uses the system `ps` command so it
has no Python package dependency. Windows adapters must emit the same JSONL shape using
a platform-native sampler until a reviewed Windows implementation is added here.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path
from typing import Any


def parse_ps() -> dict[int, dict[str, Any]]:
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
            pid, ppid, pgid, rss_kib = (int(parts[index]) for index in range(4))
        except ValueError:
            continue
        rows[pid] = {"pid": pid, "ppid": ppid, "pgid": pgid, "rss_mib": rss_kib / 1024, "comm": parts[4]}
    return rows


def tree_rows(root_pid: int, root_pgid: int, tracked: set[int]) -> list[dict[str, Any]]:
    rows = parse_ps()
    changed = True
    while changed:
        changed = False
        for pid, row in rows.items():
            if pid in tracked:
                continue
            if row["pgid"] == root_pgid or row["ppid"] in tracked or pid == root_pid:
                tracked.add(pid)
                changed = True
    selected = [rows[pid] for pid in sorted(tracked) if pid in rows]
    return selected


def sample(root_pid: int, root_pgid: int, tracked: set[int], started: float) -> dict[str, Any]:
    processes = tree_rows(root_pid, root_pgid, tracked)
    return {
        "type": "sample",
        "elapsed_ms": round((time.monotonic() - started) * 1000, 3),
        "total_rss_mib": round(sum(row["rss_mib"] for row in processes), 3),
        "process_count": len(processes),
        "processes": processes,
    }


def write_line(handle: Any, value: dict[str, Any]) -> None:
    handle.write(json.dumps(value, sort_keys=True) + "\n")
    handle.flush()


def run_command(command: list[str], output: Path, interval_ms: int, timeout_ms: int | None, post_ms: int) -> int:
    started = time.monotonic()
    process = subprocess.Popen(command, start_new_session=True)
    root_pgid = os.getpgid(process.pid)
    tracked = {process.pid}
    peak = 0.0
    timed_out = False

    with output.open("w", encoding="utf-8") as handle:
        write_line(handle, {"type": "start", "pid": process.pid, "pgid": root_pgid, "command": command})
        while True:
            current = sample(process.pid, root_pgid, tracked, started)
            peak = max(peak, float(current["total_rss_mib"]))
            write_line(handle, current)
            exit_code = process.poll()
            if exit_code is not None:
                break
            if timeout_ms is not None and (time.monotonic() - started) * 1000 > timeout_ms:
                timed_out = True
                try:
                    os.killpg(root_pgid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    try:
                        os.killpg(root_pgid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    process.wait(timeout=2)
                exit_code = process.returncode
                break
            time.sleep(interval_ms / 1000)

        # A short post-exit sample catches children that outlive their leader and were
        # already observed in the process group/tree. It cannot prove anything about
        # children created after the leader died or children that deliberately escaped
        # into a new process group; adapters must audit those separately.
        if post_ms:
            time.sleep(post_ms / 1000)
            current = sample(process.pid, root_pgid, tracked, started)
            peak = max(peak, float(current["total_rss_mib"]))
            write_line(handle, current)

        write_line(handle, {
            "type": "exit",
            "elapsed_ms": round((time.monotonic() - started) * 1000, 3),
            "exit_code": exit_code,
            "timed_out": timed_out,
            "peak_rss_mib": round(peak, 3),
            "tracked_process_count": len(tracked),
        })
    return 124 if timed_out else int(exit_code or 0)


def observe_pid(pid: int, output: Path, interval_ms: int, duration_ms: int) -> int:
    started = time.monotonic()
    try:
        root_pgid = os.getpgid(pid)
    except ProcessLookupError:
        print(f"pid {pid} does not exist", file=sys.stderr)
        return 2
    tracked = {pid}
    peak = 0.0
    with output.open("w", encoding="utf-8") as handle:
        write_line(handle, {"type": "start", "pid": pid, "pgid": root_pgid, "observed": True})
        while (time.monotonic() - started) * 1000 <= duration_ms:
            current = sample(pid, root_pgid, tracked, started)
            peak = max(peak, float(current["total_rss_mib"]))
            write_line(handle, current)
            time.sleep(interval_ms / 1000)
        write_line(handle, {"type": "exit", "elapsed_ms": duration_ms, "observed": True, "peak_rss_mib": round(peak, 3)})
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="JSONL sample output")
    parser.add_argument("--interval-ms", type=int, default=100)
    parser.add_argument("--timeout-ms", type=int, default=None)
    parser.add_argument("--post-ms", type=int, default=1000, help="post-exit dwell before final sample")
    parser.add_argument("--pid", type=int, help="observe an existing root pid instead of launching a command")
    parser.add_argument("--duration-ms", type=int, default=10000, help="observation duration with --pid")
    parser.add_argument("command", nargs=argparse.REMAINDER, help="adapter command after --")
    args = parser.parse_args(argv)

    if os.name == "nt":
        print("memory_sampler.py currently supports macOS/Linux ps; use a platform adapter on Windows", file=sys.stderr)
        return 2
    if args.interval_ms <= 0:
        print("--interval-ms must be positive", file=sys.stderr)
        return 2
    args.output.parent.mkdir(parents=True, exist_ok=True)
    if args.pid is not None:
        return observe_pid(args.pid, args.output, args.interval_ms, args.duration_ms)
    command = args.command
    if command and command[0] == "--":
        command = command[1:]
    if not command:
        print("provide an adapter command after --, or pass --pid", file=sys.stderr)
        return 2
    try:
        return run_command(command, args.output, args.interval_ms, args.timeout_ms, args.post_ms)
    except FileNotFoundError as exc:
        print(f"adapter executable not found: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
