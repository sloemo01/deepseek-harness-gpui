#!/usr/bin/env python3
"""Measure macOS dsh-native launches against the same running Host.

Set DSH_NATIVE_ATTACH_URL and DSH_NATIVE_ATTACH_COOKIE_FILE as for the native
walk, then run with a built dsh-native binary, preferably release without
agentation. The benchmark owns the client processes, not the Host. It keeps
the Host and an isolated client profile constant after an untimed launch, so
results exclude Host boot, plugin installation, Launch Services, and a
first-run profile.

Cold runs use sudo -n purge before each launch: macOS purges its file cache
system-wide, so run only on an idle, dedicated machine. This is not a reboot
or a reset of persistent caches. Warm runs reuse the executable just launched
by the preceding run. First-after-update runs replace that executable at the
same pathname with an APFS clone of the same build (or a regular copy on
other filesystems), giving it a new inode and mtime. This models replacing the
file, not shipping new code. It does not delete dyld's shared cache, Metal's
shader caches, or other system caches; entries keyed by content or app identity
may remain valid. The update copy is not timed and can leave file pages warm.

The JSONL file holds per-run trace timestamps and elapsed milliseconds from
just before process spawn, followed by per-mode summaries. The first
content.live is optional within the observation window; missing values are
null and omitted from the median and nearest-rank p90.
"""

from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time


MARKS = ("process.start", "frame.first.presented", "input.ready", "content.live")
MODES = ("cold", "warm", "first-after-update")


def replace_binary(source: Path, binary: Path) -> os.stat_result:
    candidate = binary.with_suffix(".new")
    if subprocess.run(
        ["/bin/cp", "-c", str(source), str(candidate)], stderr=subprocess.DEVNULL
    ).returncode:
        shutil.copy2(source, candidate)
    os.utime(candidate)
    candidate.replace(binary)
    return binary.stat()


def read_marks(trace: Path) -> dict[str, int | None]:
    marks = dict.fromkeys(MARKS)
    if trace.exists():
        with trace.open() as rows:
            for row in rows:
                if not row.endswith("\n"):
                    break
                entry = json.loads(row)
                event = entry["event"]
                if event in marks and marks[event] is None:
                    timestamp = entry["time"]
                    if type(timestamp) is not int:
                        raise ValueError(f"{event}: expected an integer timestamp")
                    marks[event] = timestamp
                    if all(value is not None for value in marks.values()):
                        break
    return marks


def measure(binary: Path, trace: Path, env: dict[str, str], observe_seconds: float) -> dict:
    launch_ms = time.time_ns() // 1_000_000
    with subprocess.Popen(
        [str(binary), "--launch-trace", str(trace)],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ) as child:
        try:
            status = child.wait(timeout=observe_seconds)
            raise RuntimeError(f"dsh-native exited during observation (status {status})")
        except subprocess.TimeoutExpired:
            pass
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
    marks = read_marks(trace)
    missing = [name for name in MARKS[:-1] if marks[name] is None]
    if missing:
        raise RuntimeError(f"missing required launch marks: {', '.join(missing)}")
    elapsed = {key: value - launch_ms if value is not None else None for key, value in marks.items()}
    if any(value is not None and value < 0 for value in elapsed.values()):
        raise RuntimeError("launch trace clock moved backwards")
    return {"launch_epoch_ms": launch_ms, "mark_epoch_ms": marks, "elapsed_ms": elapsed}


def summarize(rows: list[dict]) -> dict:
    summary = {}
    for mark in MARKS:
        values = sorted(row["elapsed_ms"][mark] for row in rows if row["elapsed_ms"][mark] is not None)
        summary[mark] = {
            "n": len(values),
            "median_ms": statistics.median(values) if values else None,
            "p90_ms": values[math.ceil(len(values) * 0.9) - 1] if values else None,
        }
    return summary


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Compare cold, warm, and first-after-update native launches on macOS."
    )
    parser.add_argument("--binary", type=Path, required=True, help="path to the built dsh-native")
    parser.add_argument("--jsonl", type=Path, required=True, help="new file for samples and summaries")
    parser.add_argument("--runs", type=int, default=10, help="launches per mode (default: 10)")
    parser.add_argument("--observe-seconds", type=float, default=5, help="time per launch (default: 5)")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("macOS is required")
    if args.runs < 1 or not math.isfinite(args.observe_seconds) or args.observe_seconds <= 0:
        parser.error("--runs and --observe-seconds must be positive")
    source = args.binary.resolve()
    if not source.is_file() or not os.access(source, os.X_OK):
        parser.error("--binary must be an executable file")
    env = os.environ.copy()
    for name in ("DSH_NATIVE_ATTACH_URL", "DSH_NATIVE_ATTACH_COOKIE_FILE"):
        if not env.get(name):
            parser.error(f"set {name} to attach to the benchmark Host")
    if not Path(env["DSH_NATIVE_ATTACH_COOKIE_FILE"]).is_file():
        parser.error("DSH_NATIVE_ATTACH_COOKIE_FILE must point to the Host cookie file")

    try:
        with args.jsonl.open("x") as output, tempfile.TemporaryDirectory(
            prefix=".launch-bench-", dir=args.jsonl.parent
        ) as scratch:
            work = Path(scratch).resolve()
            env["DSH_DESKTOP_USER_DATA_DIR"] = str(work / "profile")
            binary = work / source.name
            identity = replace_binary(source, binary)
            try:
                measure(binary, work / "preflight.jsonl", env, args.observe_seconds)
            except (OSError, RuntimeError, ValueError) as error:
                raise RuntimeError(f"preflight launch: {error}") from error
            for mode in MODES:
                rows = []
                for index in range(1, args.runs + 1):
                    trace = work / f"{mode}-{index}.jsonl"
                    if mode == "first-after-update":
                        updated = replace_binary(source, binary)
                        if updated.st_ino == identity.st_ino or updated.st_mtime_ns == identity.st_mtime_ns:
                            raise RuntimeError("replacement did not change the executable inode and mtime")
                        identity = updated
                    if mode == "cold":
                        subprocess.run(["sudo", "-n", "/usr/sbin/purge"], check=True, timeout=60)
                    try:
                        row = measure(binary, trace, env, args.observe_seconds)
                    except (OSError, RuntimeError, ValueError) as error:
                        raise RuntimeError(f"{mode} run {index}: {error}") from error
                    row.update(
                        kind="sample", mode=mode, run=index, binary_inode=identity.st_ino,
                        binary_mtime_ns=identity.st_mtime_ns, observe_seconds=args.observe_seconds,
                    )
                    rows.append(row)
                    print(json.dumps(row), file=output, flush=True)
                summary = summarize(rows)
                print(json.dumps({"kind": "summary", "mode": mode, "marks": summary}), file=output, flush=True)
                print(f"{mode} (milliseconds):")
                for mark, stats in summary.items():
                    print(f"  {mark:24} median={stats['median_ms']} p90={stats['p90_ms']} n={stats['n']}")
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"launch-bench: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
