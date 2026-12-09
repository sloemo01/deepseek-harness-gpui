#!/usr/bin/env python3
"""Measure macOS dsh-native launches from just before process spawn.

For the canonical workload, build dsh-native with agentation in release and
use --release --fixture-store STORE --fixture-session ID.
Supervised (the default) starts the in-process Rust Host plane through the
native launcher on each run. An untimed launch primes the isolated profile;
these runs don't measure Launch Services or first-run profile setup. Use
--binary to override the release binary path, or DSH_DESKTOP_HOST to specify a
non-sibling Host for --host-child debugging.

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
just before process spawn, followed by per-mode summaries. The first occurrence
of each mark is recorded. shell.live, content.live (the first transcript row)
and content.followed (the session's follow snapshot, from the activated agent)
are required when a fixture session is requested.
Otherwise missing values are null and omitted from the median and nearest-rank
p90. Use --cold with --release and --plugin-cohort to run the cold gate.

With --rss each sample also carries a process_tree: per-process rows with
roles (client / host / worker / other), explicit parent/child topology, and
per-role totals, next to the legacy rss_kib client and host_tree keys.
--footprint adds per-process phys_footprint bytes where footprint(1) can
collect them. --strict-restore re-copies the fixture home/ and web-backend
before every measured run, refusing symlinked or escaping targets.
--block LABEL records a block label and per-mode position in every sample row
for blocked A/B analyses. Plugin-cohort runs state the honest cohort
composition (synthetic vs real market vs fixture) in the run metadata.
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_common  # noqa: E402


MARKS = ("process.start", "frame.first.presented", "input.ready", "focus.ready", "shell.live", "content.live",
         "content.followed")
MODES = ("cold", "warm", "first-after-update")
COLD_TARGETS_MS = {"shell.live": 557, "input.ready": 557, "content.live": 605}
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
        if host_binary.is_file() and os.access(host_binary, os.X_OK):
            env["DSH_DESKTOP_HOST"] = str(host_binary)
        else:
            env.pop("DSH_DESKTOP_HOST", None)
        env.pop("DSH_DESKTOP_PROJECT_DIR", None)
        for directory, key in (("home", "DSH_HOME"), ("web-backend", "DSH_WEB_STATE_DIR")):
            target = work / directory
            if store is not None:
                copy_fixture_directory(store, work, directory)
            env[key] = str(target)
    else:
        for key in ATTACH_KEYS:
            if not env.get(key):
                raise ValueError(f"set {key} to attach to the benchmark Host")
        if not Path(env[ATTACH_KEYS[1]]).is_file():
            raise ValueError("DSH_NATIVE_ATTACH_COOKIE_FILE must point to the Host cookie file")
    return env


def copy_fixture_directory(store: Path, work: Path, directory: str) -> None:
    shutil.copytree(store / directory, work / directory, symlinks=True,
                    ignore=shutil.ignore_patterns(".credentials.yaml"))


def restore_fixture(store: Path, work: Path) -> None:
    """Restore the fixture home/ and web-backend/ over the work copies.

    Used by --strict-restore before every measured run so no state leaks
    between launches. safe_restore_tree refuses symlinked or escaping
    targets instead of following them.
    """
    for directory in ("home", "web-backend"):
        bench_common.safe_restore_tree(
            store / directory, work / directory, work,
            ignore=shutil.ignore_patterns(".credentials.yaml"),
        )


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


def rss_snapshot(pid: int, ps_rows: str) -> dict[str, int]:
    processes = {}
    children = {}
    for row in ps_rows.splitlines():
        child, parent, rss = map(int, row.split())
        processes[child] = rss
        children.setdefault(parent, []).append(child)
    if pid not in processes:
        raise RuntimeError("client exited before RSS sampling")
    descendants = children.get(pid, [])[:]
    host_tree = 0
    while descendants:
        child = descendants.pop()
        host_tree += processes[child]
        descendants.extend(children.get(child, []))
    return {"client": processes[pid], "host_tree": host_tree}


def memory_snapshot(pid: int, ps_rows: str, footprint: bool = False) -> tuple[dict, dict]:
    """Legacy rss_kib keys plus the full per-process tree for one sample.

    The legacy keys keep their exact meanings: client is the root process RSS
    and host_tree the sum over every descendant (which can double-count shared
    pages). The tree adds per-process rows with roles, explicit topology, and
    optional phys_footprint collection.
    """
    table = bench_common.parse_ps_table(ps_rows)
    try:
        tree = bench_common.sample_tree(pid, table, root_role="client", footprint=footprint)
    except ValueError as error:
        raise RuntimeError("client exited before RSS sampling") from error
    descendants_rss = sum(
        process["rss_kib"] for process in tree["processes"] if process["pid"] != pid
    )
    root_rss = tree["processes"][0]["rss_kib"]
    return {"client": root_rss, "host_tree": descendants_rss}, tree


def descendant_pids(pid: int) -> list[int]:
    rows = subprocess.run(
        ["/bin/ps", "-axo", "pid=,ppid="], check=True, capture_output=True, text=True,
    ).stdout
    children = {}
    for row in rows.splitlines():
        parts = row.split()
        if len(parts) == 2:
            children.setdefault(int(parts[1]), []).append(int(parts[0]))
    descendants = children.get(pid, [])[:]
    result = []
    while descendants:
        child = descendants.pop()
        result.append(child)
        descendants.extend(children.get(child, []))
    return result


def stop_process(pid: int) -> None:
    try:
        os.kill(pid, 15)
    except ProcessLookupError:
        return
    deadline = time.monotonic() + 2
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.05)
    try:
        os.kill(pid, 9)
    except ProcessLookupError:
        pass

def measure(binary: Path, trace: Path, env: dict[str, str], observe_seconds: float,
            *, preflight: bool = False, rss: bool = False, footprint: bool = False) -> dict:
    required = MARKS if env.get("DSH_NATIVE_OPEN_SESSION") else MARKS[:-2]
    launch_ms = time.time_ns() // 1_000_000
    memory = {}
    tree = {}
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
            if rss:
                rows = subprocess.run(
                    ["/bin/ps", "-axo", "pid=,ppid=,rss=,command="], check=True, capture_output=True, text=True,
                ).stdout
                memory, tree = memory_snapshot(child.pid, rows, footprint=footprint)
        finally:
            if child.poll() is None:
                hosts = [] if env.get(ATTACH_KEYS[0]) else descendant_pids(child.pid)
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
                deadline = time.monotonic() + 2
                for pid in hosts[:1]:
                    while True:
                        try:
                            os.kill(pid, 0)
                        except ProcessLookupError:
                            break
                        if time.monotonic() >= deadline:
                            break
                        time.sleep(0.05)
                for pid in reversed(hosts):
                    stop_process(pid)
    marks = read_marks(trace)
    missing = [name for name in required if marks[name] is None]
    if missing:
        raise RuntimeError(f"missing required launch marks: {', '.join(missing)}")
    elapsed = {key: value - launch_ms if value is not None else None for key, value in marks.items()}
    if any(value is not None and value < 0 for value in elapsed.values()):
        raise RuntimeError("launch trace clock moved backwards")
    row = {"launch_epoch_ms": launch_ms, "mark_epoch_ms": marks, "elapsed_ms": elapsed}
    if memory:
        row["rss_kib"] = memory
    if tree:
        row["process_tree"] = tree
    return row


def percentiles(values, unit):
    values = sorted(values)
    return {
        "n": len(values),
        f"median_{unit}": statistics.median(values) if values else None,
        f"p90_{unit}": values[math.ceil(len(values) * 0.9) - 1] if values else None,
    }


def summarize(rows: list[dict]) -> dict:
    return {
        mark: percentiles((row["elapsed_ms"][mark] for row in rows
                           if row["elapsed_ms"][mark] is not None), "ms")
        for mark in MARKS
    }


def summarize_rss(rows: list[dict]) -> dict:
    return {
        key: percentiles((row["rss_kib"][key] for row in rows), "kib")
        for key in ("client", "host_tree")
    }


def cold_gate(summary: dict, runs: int) -> dict:
    return {
        mark: dict(summary[mark], target_ms=target,
                   **{"pass": summary[mark]["n"] == runs
                      and summary[mark]["p90_ms"] is not None
                      and summary[mark]["p90_ms"] < target})
        for mark, target in COLD_TARGETS_MS.items()
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Compare cold, warm, and first-after-update native launches on macOS."
    )
    parser.add_argument("--binary", type=Path, help="path to the built dsh-native")
    parser.add_argument("--release", action="store_true",
                        help="use a release build (default binary: rust/target/release/dsh-native)")
    parser.add_argument("--host", choices=("supervised", "attach"), default="supervised",
                        help="spawn a fresh Host (default) or attach to a running Host (B-ceiling)")
    stores = parser.add_mutually_exclusive_group()
    stores.add_argument("--fixture-store", type=Path, help="frozen store containing home/ and web-backend/")
    stores.add_argument("--plugin-cohort", type=Path, help="store from setup-plugin-cohort.py or setup-plugin-count.py")
    parser.add_argument("--plugin-count", type=int, help="require this many entries in the cohort manifest")
    parser.add_argument("--fixture-session", help="session ID to open through DSH_NATIVE_OPEN_SESSION")
    parser.add_argument("--rss", action="store_true", help="sample supervised client and Host-tree RSS after observation")
    parser.add_argument("--footprint", action="store_true",
                        help="also collect per-process macOS phys_footprint where available (needs --rss)")
    parser.add_argument("--strict-restore", action="store_true",
                        help="restore fixture home/ and web-backend before every measured run (needs a fixture store)")
    parser.add_argument("--block", help="block label recorded in every sample row, for blocked A/B designs")
    parser.add_argument("--cold", action="store_true",
                        help="run only the cold acceptance gate (requires --release and --plugin-cohort)")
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
    store = args.fixture_store or args.plugin_cohort
    if store is not None:
        if args.host != "supervised":
            parser.error("a fixture store needs supervised mode")
        if not all((store / name).is_dir() for name in ("home", "web-backend")):
            parser.error("the fixture store must contain home/ and web-backend/")
    if args.host == "supervised" and args.fixture_session is not None and store is None:
        parser.error("--fixture-session in supervised mode needs a fixture store")
    if args.rss and args.host != "supervised":
        parser.error("--rss needs supervised mode")
    if args.footprint and not args.rss:
        parser.error("--footprint needs --rss")
    if args.strict_restore and store is None:
        parser.error("--strict-restore needs --fixture-store or --plugin-cohort")
    if args.block is not None and not args.block.strip():
        parser.error("--block must not be empty")
    if args.cold and (not args.release or not args.plugin_cohort):
        parser.error("--cold needs --release and --plugin-cohort")
    if args.plugin_count is not None and (args.plugin_count < 0 or not args.plugin_cohort):
        parser.error("--plugin-count must be nonnegative and requires --plugin-cohort")
    metadata = run_metadata(args.host, args.release, args.fixture_session)
    if args.plugin_cohort:
        try:
            metadata["plugin_cohort"] = json.loads((store / "plugin-cohort.json").read_text())
        except (OSError, ValueError) as error:
            parser.error(f"cannot read plugin cohort manifest: {error}")
        if args.plugin_count is not None:
            cohort = metadata["plugin_cohort"]
            if not isinstance(cohort, dict) or len(cohort) != args.plugin_count:
                parser.error(f"plugin cohort manifest must contain {args.plugin_count} entries")
            metadata["plugin_count"] = args.plugin_count
        if isinstance(metadata["plugin_cohort"], dict):
            metadata["plugin_composition"] = bench_common.cohort_composition(metadata["plugin_cohort"])
    workload = metadata["workload"]

    try:
        with tempfile.TemporaryDirectory(
            prefix=".launch-bench-", dir=args.jsonl.parent, ignore_cleanup_errors=True
        ) as scratch:
            work = Path(scratch).resolve()
            env = launch_environment(os.environ, work, source, args.host, store, args.fixture_session)
            with args.jsonl.open("x") as output:
                return run_benchmark(source, work, env, args, metadata, output)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"launch-bench ({workload}): {error}", file=sys.stderr)
        return 1


def run_benchmark(source, work, env, args, metadata, output):
    binary = work / source.name
    identity = replace_binary(source, binary)
    try:
        measure(binary, work / "preflight.jsonl", env, args.preflight_seconds, preflight=True)
    except (OSError, RuntimeError, ValueError) as error:
        raise RuntimeError(f"preflight launch: {error}") from error
    store = args.fixture_store or args.plugin_cohort
    for mode in ("cold",) if args.cold else MODES:
        rows = []
        for index in range(1, args.runs + 1):
            trace = work / f"{mode}-{index}.jsonl"
            if args.strict_restore:
                try:
                    restore_fixture(store, work)
                except (OSError, ValueError) as error:
                    raise RuntimeError(f"{mode} run {index} strict restore: {error}") from error
            if mode == "first-after-update":
                updated = replace_binary(source, binary)
                if updated.st_ino == identity.st_ino or updated.st_mtime_ns == identity.st_mtime_ns:
                    raise RuntimeError("replacement did not change the executable inode and mtime")
                identity = updated
            if mode == "cold":
                subprocess.run(["sudo", "-n", "/usr/sbin/purge"], check=True, timeout=60)
            try:
                row = measure(binary, trace, env, args.observe_seconds,
                              rss=args.rss, footprint=args.footprint)
            except (OSError, RuntimeError, ValueError) as error:
                raise RuntimeError(f"{mode} run {index}: {error}") from error
            row.update(
                metadata, kind="sample", mode=mode, run=index, binary_inode=identity.st_ino,
                binary_mtime_ns=identity.st_mtime_ns, observe_seconds=args.observe_seconds,
                block=args.block, position=index,
            )
            rows.append(row)
            print(json.dumps(row), file=output, flush=True)
        summary = summarize(rows)
        report = dict(metadata, kind="summary", mode=mode, marks=summary)
        if args.rss:
            report["rss_kib"] = summarize_rss(rows)
            report["role_memory"] = bench_common.summarize_role_memory(rows)
        if args.cold:
            report["gate"] = cold_gate(summary, args.runs)
        print(json.dumps(report), file=output, flush=True)
        print(f"{metadata['workload']} / {metadata['build']} / {mode} (milliseconds):", flush=True)
        for mark, stats in summary.items():
            print(f"  {mark:24} median={stats['median_ms']} p90={stats['p90_ms']} n={stats['n']}", flush=True)
        for process, stats in report.get("rss_kib", {}).items():
            print(f"  {process + ' RSS (KiB)':24} median={stats['median_kib']} "
                  f"p90={stats['p90_kib']} n={stats['n']}", flush=True)
        if args.cold:
            for mark, stats in report["gate"].items():
                print(f"  {mark:24} p90 < {stats['target_ms']} ms: "
                      f"{'PASS' if stats['pass'] else 'FAIL'}", flush=True)
            return 0 if all(stats["pass"] for stats in report["gate"].values()) else 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
