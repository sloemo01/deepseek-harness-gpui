#!/usr/bin/env python3
"""Measure macOS dsh-native launches from just before process spawn.

For the canonical workload, build dsh-native with agentation and its sibling
dsh in release and use --release --fixture-store STORE --fixture-session ID.
Supervised (the default) starts a new Host through the native launcher on each
run. An untimed launch primes the isolated profile; these runs don't measure
Launch Services or first-run profile setup. Use --binary to override the
release binary path, or DSH_DESKTOP_HOST to specify a non-sibling Host.

Attach results are B-ceiling only (not user-launch timings). Set
DSH_NATIVE_ATTACH_URL and DSH_NATIVE_ATTACH_COOKIE_FILE as for the native walk.
To measure an attached fixture session, populate the external Host yourself
and pass --fixture-session ID without --fixture-store.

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
content.live is required when a fixture session is requested; otherwise missing
values are null and omitted from the median and nearest-rank p90.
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
ATTACH_KEYS = ("DSH_NATIVE_ATTACH_URL", "DSH_NATIVE_ATTACH_COOKIE_FILE")
RELEASE_BINARY = Path(__file__).resolve().parents[3] / "target/release/dsh-native"


def run_metadata(host: str, release: bool, session: str | None) -> dict:
    return {
        "host": host,
        "workload": "B-ceiling" if host == "attach" else "supervised",
        "build": "release" if release else "unspecified",
        "fixture_session": session,
    }


def launch_environment(
    inherited: dict[str, str], work: Path, source: Path, host: str,
    store: Path | None, session: str | None,
) -> dict[str, str]:
    env = inherited.copy()
    env["DSH_DESKTOP_USER_DATA_DIR"] = str(work / "profile")
    env.pop("DSH_NATIVE_OPEN_SESSION", None)
    if session is not None:
        env["DSH_NATIVE_OPEN_SESSION"] = session
    if host == "supervised":
        for key in ATTACH_KEYS:
            env.pop(key, None)
        env["DSH_DESKTOP_INSTANCE_DIR"] = str(work / "instance")
        host_binary = Path(env.get("DSH_DESKTOP_HOST") or source.with_name("dsh")).resolve()
        if not host_binary.is_file() or not os.access(host_binary, os.X_OK):
            raise ValueError("supervised Host must be an executable sibling dsh or DSH_DESKTOP_HOST")
        env["DSH_DESKTOP_HOST"] = str(host_binary)
        env.pop("DSH_DESKTOP_PROJECT_DIR", None)
        for directory, key in (("home", "DSH_HOME"), ("web-backend", "DSH_WEB_STATE_DIR")):
            target = work / directory
            if store is not None:
                shutil.copytree(store / directory, target, symlinks=True,
                                ignore=shutil.ignore_patterns(".credentials.yaml"))
            env[key] = str(target)
    else:
        for key in ATTACH_KEYS:
            if not env.get(key):
                raise ValueError(f"set {key} to attach to the benchmark Host")
        if not Path(env[ATTACH_KEYS[1]]).is_file():
            raise ValueError("DSH_NATIVE_ATTACH_COOKIE_FILE must point to the Host cookie file")
    return env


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


def measure(binary: Path, trace: Path, env: dict[str, str], observe_seconds: float,
            *, preflight: bool = False) -> dict:
    required = MARKS if env.get("DSH_NATIVE_OPEN_SESSION") else MARKS[:-1]
    launch_ms = time.time_ns() // 1_000_000
    with subprocess.Popen(
        [str(binary), "--launch-trace", str(trace)],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ) as child:
        try:
            if preflight:
                deadline = time.monotonic() + observe_seconds
                while time.monotonic() < deadline:
                    if all(read_marks(trace)[mark] is not None for mark in required):
                        break
                    status = child.poll()
                    if status is not None:
                        raise RuntimeError(f"dsh-native exited during preflight (status {status})")
                    time.sleep(0.1)
            else:
                status = child.wait(timeout=observe_seconds)
                raise RuntimeError(f"dsh-native exited during observation (status {status})")
        except subprocess.TimeoutExpired:
            pass
        finally:
            if child.poll() is None:
                hosts = [] if env.get(ATTACH_KEYS[0]) else subprocess.run(
                    ["/usr/bin/pgrep", "-P", str(child.pid)], capture_output=True, text=True,
                ).stdout.split()
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
                deadline = time.monotonic() + 10
                for pid in map(int, hosts):
                    while True:
                        try:
                            os.kill(pid, 0)
                        except ProcessLookupError:
                            break
                        if time.monotonic() >= deadline:
                            raise RuntimeError(f"supervised Host (pid {pid}) did not exit after its client")
                        time.sleep(0.05)
    marks = read_marks(trace)
    missing = [name for name in required if marks[name] is None]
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
    parser.add_argument("--binary", type=Path, help="path to the built dsh-native")
    parser.add_argument("--release", action="store_true",
                        help="use a release build (default binary: rust/target/release/dsh-native)")
    parser.add_argument("--host", choices=("supervised", "attach"), default="supervised",
                        help="spawn a fresh Host (default) or attach to a running Host (B-ceiling)")
    parser.add_argument("--fixture-store", type=Path, help="frozen store containing home/ and web-backend/")
    parser.add_argument("--fixture-session", help="session ID to open through DSH_NATIVE_OPEN_SESSION")
    parser.add_argument("--jsonl", type=Path, required=True, help="new file for samples and summaries")
    parser.add_argument("--runs", type=int, default=10, help="launches per mode (default: 10)")
    parser.add_argument("--observe-seconds", type=float, default=5, help="time per launch (default: 5)")
    parser.add_argument("--preflight-seconds", type=int, default=180,
                        help="maximum wait for untimed profile preparation (default: 180)")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("macOS is required")
    if (args.runs < 1 or args.preflight_seconds < 1
            or not math.isfinite(args.observe_seconds) or args.observe_seconds <= 0):
        parser.error("--runs, --observe-seconds and --preflight-seconds must be positive")
    if args.binary is None and not args.release:
        parser.error("specify --binary or --release")
    source = (args.binary or RELEASE_BINARY).resolve()
    if not source.is_file() or not os.access(source, os.X_OK):
        parser.error("--binary must be an executable file")
    if args.fixture_session is not None and not args.fixture_session.strip():
        parser.error("--fixture-session must not be empty")
    if args.fixture_store is not None:
        if args.host != "supervised" or args.fixture_session is None:
            parser.error("--fixture-store needs supervised mode and --fixture-session")
        if not all((args.fixture_store / name).is_dir() for name in ("home", "web-backend")):
            parser.error("--fixture-store must contain home/ and web-backend/")
    if args.host == "supervised" and args.fixture_session is not None and args.fixture_store is None:
        parser.error("--fixture-session in supervised mode needs --fixture-store")
    metadata = run_metadata(args.host, args.release, args.fixture_session)
    workload = metadata["workload"]

    try:
        with tempfile.TemporaryDirectory(
            prefix=".launch-bench-", dir=args.jsonl.parent, ignore_cleanup_errors=True
        ) as scratch:
            work = Path(scratch).resolve()
            env = launch_environment(os.environ, work, source, args.host, args.fixture_store, args.fixture_session)
            with args.jsonl.open("x") as output:
                run_benchmark(source, work, env, args, metadata, output)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"launch-bench ({workload}): {error}", file=sys.stderr)
        return 1
    return 0


def run_benchmark(source, work, env, args, metadata, output):
    binary = work / source.name
    identity = replace_binary(source, binary)
    try:
        measure(binary, work / "preflight.jsonl", env, args.preflight_seconds, preflight=True)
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
                metadata, kind="sample", mode=mode, run=index, binary_inode=identity.st_ino,
                binary_mtime_ns=identity.st_mtime_ns, observe_seconds=args.observe_seconds,
            )
            rows.append(row)
            print(json.dumps(row), file=output, flush=True)
        summary = summarize(rows)
        print(json.dumps(dict(metadata, kind="summary", mode=mode, marks=summary)), file=output, flush=True)
        print(f"{metadata['workload']} / {metadata['build']} / {mode} (milliseconds):", flush=True)
        for mark, stats in summary.items():
            print(f"  {mark:24} median={stats['median_ms']} p90={stats['p90_ms']} n={stats['n']}", flush=True)


if __name__ == "__main__":
    sys.exit(main())
