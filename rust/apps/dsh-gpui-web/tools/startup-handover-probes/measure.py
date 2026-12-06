#!/usr/bin/env python3
"""Measure current, unscripted supervised native startup without user input."""
import importlib.util
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import signal
import shutil
import statistics
import subprocess
import sys
import time

root = Path(__file__).resolve().parent
target = Path("/Users/devin/repos/deepseek-harness-gpui/rust/target/release")
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 7
label = sys.argv[2] if len(sys.argv) > 2 else "baseline"
out = root / label
out.mkdir(mode=0o700)
profile = out / "profile"
profile.mkdir(mode=0o700)
frozen_session = os.environ.get("DSH_BENCH_FROZEN_SESSION")
if frozen_session:
    frozen = root / "walk/reference/sanitized"
    for part in ("home", "web-backend"):
        shutil.copytree(frozen / part, profile / part, symlinks=True)
if "--seeded" in sys.argv[3:]:
    # Use the default workspace records created by a preceding diagnostic
    # launch, and the repository's deterministic session fixture generator.
    shutil.copytree(
        root / "diagnostic/web-backend/workspace",
        profile / "web-backend/workspace",
    )
    script = target.parents[1] / "apps/dsh-gpui-web/tools/native-memory-benchmark.py"
    spec = importlib.util.spec_from_file_location("dsh_native_memory_benchmark", script)
    fixture = importlib.util.module_from_spec(spec)
    sys.dont_write_bytecode = True
    spec.loader.exec_module(fixture)
    fixture.inject_long_session(profile, 2, 1, "Startup benchmark fixture answer.", "Startup baseline")
phase_run = "--host-phases" in sys.argv[3:]
trace_timeout_ms = int(os.environ.get("DSH_PHASE_TIMEOUT_MS", "15000" if phase_run else "8000"))
profile_cold = "--profile-cold" in sys.argv[3:]
v8_cache = "--compile-cache" in sys.argv[3:]
cache_ab = "--cache-ab" in sys.argv[3:]
measure_footprint = "--footprint" in sys.argv[3:]
binary = Path(os.environ.get("DSH_BENCH_CLIENT", str(target / "dsh-native")))
env = dict(os.environ)
for key in ("DSH_NATIVE_ATTACH_URL", "DSH_NATIVE_ATTACH_COOKIE_FILE", "DSH_LAUNCH_TRACE"):
    env.pop(key, None)
env.pop("DSH_NATIVE_OPEN_SESSION", None)
if frozen_session:
    env["DSH_NATIVE_OPEN_SESSION"] = frozen_session
env.update(
    DSH_DESKTOP_HOST=str(target / "dsh"),
    DSH_RUNTIME_DIR=str(root / "runtime"),
    DSH_NODE_EXECUTABLE="/opt/homebrew/bin/node",
    DSH_HOME=str(profile / "home"),
    DSH_DESKTOP_INSTANCE_DIR=str(profile / "instance"),
    DSH_DESKTOP_USER_DATA_DIR=str(profile / "user-data"),
    DSH_WEB_STATE_DIR=str(profile / "web-backend"),
)
marks = (
    "process.start", "frame.first.presented", "input.ready",
    "focus.ready", "shell.live", "content.live",
)
if phase_run:
    marks += ("listener.ready",)
    env.update(
        DSH_DESKTOP_HOST=str(root / "phase-host"),
        RUST_LOG="info",
    )
    if not cache_ab:
        env["DSH_NODE_EXECUTABLE"] = str(root / "phase-node")
measurements = []
if cache_ab and not profile_cold:
    for mode in ("off", "on"):
        shutil.copytree(profile, out / mode)
schedule = [
    (index, mode)
    for index in range(runs)
    for mode in (
        (("off", "on") if index % 2 == 0 else ("on", "off"))
        if cache_ab else (None,)
    )
]
for index, mode in schedule:
    name = f"cold-{index + 1:02d}" if profile_cold else ("first-use" if index == 0 else f"warm-{index:02d}")
    if mode:
        name = f"{mode}-{name}"
    run_profile = profile
    if profile_cold:
        run_profile = out / name
        shutil.copytree(profile, run_profile, symlinks=True)
    elif mode:
        run_profile = out / mode
    if run_profile != profile:
        env.update(
            DSH_HOME=str(run_profile / "home"),
            DSH_DESKTOP_INSTANCE_DIR=str(run_profile / "instance"),
            DSH_DESKTOP_USER_DATA_DIR=str(run_profile / "user-data"),
            DSH_WEB_STATE_DIR=str(run_profile / "web-backend"),
        )
    if v8_cache or mode == "on":
        env.pop("NODE_DISABLE_COMPILE_CACHE", None)
        env["NODE_COMPILE_CACHE"] = str(run_profile / "node-compile-cache")
    elif mode == "off" or "--no-compile-cache" in sys.argv[3:]:
        env.pop("NODE_COMPILE_CACHE", None)
        env["NODE_DISABLE_COMPILE_CACHE"] = "1"
    trace_path = out / (name + ".jsonl")
    log_path = out / (name + ".log")
    if phase_run:
        env["DSH_PHASE_LOG"] = str(out / (name + ".phase.log"))
    if "--purge" in sys.argv[3:]:
        subprocess.run(["sudo", "-n", "/usr/sbin/purge"], check=True, timeout=60)
    with log_path.open("wb") as log:
        spawned = time.time_ns() / 1_000_000
        proc = subprocess.Popen(
            [binary, "--launch-trace", trace_path, "--launch-trace-quit", str(trace_timeout_ms)],
            env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
        )
        footprint = None
        try:
            if measure_footprint:
                time.sleep(trace_timeout_ms / 1000 - 1.5)
                memory = subprocess.run(
                    ["footprint", "-f", "bytes", "-p", str(proc.pid)],
                    capture_output=True, text=True, timeout=1.5, check=True,
                )
                footprint = int(re.search(r"phys_footprint:\s+([0-9]+)\s*B", memory.stdout).group(1))
            status = proc.wait(timeout=trace_timeout_ms / 1000 + 7)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
            raise
    # The trace timeout exits the GUI process without running its quit handler.
    # Verify that the supervised child observes EOF and exits before the next sample.
    host_command = "^" + re.escape(str(target / "dsh")) + " desktop-host .*" + re.escape(str(run_profile / "home/profiles/desktop"))
    deadline = time.monotonic() + 4
    while True:
        try:
            os.killpg(proc.pid, 0)
            group_alive = True
        except ProcessLookupError:
            group_alive = False
        hosts = subprocess.run(["pgrep", "-f", host_command], capture_output=True, text=True)
        if hosts.returncode not in (0, 1):
            raise RuntimeError(f"unable to verify Host exit after {name}")
        if not group_alive and hosts.returncode == 1:
            break
        if time.monotonic() > deadline:
            if group_alive:
                os.killpg(proc.pid, signal.SIGTERM)
            for pid in hosts.stdout.splitlines():
                os.kill(int(pid), signal.SIGTERM)
            raise RuntimeError(f"supervised process group lingered after {name}")
        time.sleep(.025)
    timestamps = {}
    if trace_path.exists():
        for line in trace_path.read_text().splitlines():
            item = json.loads(line)
            timestamps.setdefault(item["event"], item["time"])
    if phase_run:
        phase_text = re.sub(r"\x1b\[[0-9;]*m", "", Path(env["DSH_PHASE_LOG"]).read_text())
        match = re.search(r"^(\S+) .*dsh host ready", phase_text, flags=re.M)
        if match:
            timestamps["listener.ready"] = datetime.strptime(
                match.group(1), "%Y-%m-%dT%H:%M:%S.%fZ",
            ).replace(tzinfo=timezone.utc).timestamp() * 1000
    start = spawned if "--from-spawn" in sys.argv[3:] else timestamps.get("process.start")
    row = {mark: round(timestamps[mark] - start, 2) if mark in timestamps and start is not None else None for mark in marks}
    if measure_footprint:
        row["phys_footprint"] = footprint
    print(f"{name} exit={status} {json.dumps(row)}", flush=True)
    if status != 0 or row["input.ready"] is None or row["frame.first.presented"] is None:
        raise RuntimeError(f"native startup incomplete; see {log_path}")
    if frozen_session and row["content.live"] is None:
        raise RuntimeError(f"frozen session never rendered; see {log_path}")
    if cache_ab and mode == "on":
        cache = run_profile / "node-compile-cache"
        if not any(entry.is_file() for entry in cache.rglob("*")):
            raise RuntimeError(f"Node compile cache did not write entries after {name}")
    measurements.append((index, mode, row))
    time.sleep(.25)
for mode in (("off", "on") if cache_ab else (None,)):
    cohort = [row for index, sample_mode, row in measurements if sample_mode == mode and (profile_cold or index > 0)]
    for mark in (*marks, *(("phys_footprint",) if measure_footprint else ())):
        values = sorted(row[mark] for row in cohort if row[mark] is not None)
        result = (min(values), statistics.median(values), values[(9 * len(values) + 9) // 10 - 1], max(values)) if values else "not emitted"
        unit = "bytes" if mark == "phys_footprint" else "ms"
        print(f"{mark}: {len(values)}/{len(cohort)} {'profile-cold' if profile_cold else 'warm'} samples{f' (cache {mode})' if mode else ''}; min/median/p90/max {unit} = {result}")
