#!/usr/bin/env python3
"""Python replication of rust/migration/validation/memory-rss-harness for fleet50.

Launches dsh-gpui with an isolated HOME/instance dir and supervised dsh host,
samples externally visible process-tree RSS with ps, records exact UTC sample
timestamps, measures startup/quiescent/light-use phases, then terminates the
owned tree and verifies cleanup. This lane is validation-only and may not run
cargo builds.
"""
import argparse, datetime, json, os, signal, subprocess, time
from pathlib import Path


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def parse_ps():
    out = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss=,command="], text=True)
    rows = {}
    for line in out.splitlines():
        parts = line.strip().split(None, 3)
        if len(parts) != 4:
            continue
        try:
            pid, ppid, rss = int(parts[0]), int(parts[1]), int(parts[2])
        except ValueError:
            continue
        rows[pid] = {"pid": pid, "ppid": ppid, "rss_kib": rss, "comm": parts[3]}
    return rows


def tree(root):
    rows = parse_ps()
    if root not in rows:
        return []
    children = {}
    for row in rows.values():
        children.setdefault(row["ppid"], []).append(row["pid"])
    selected, seen, stack = [], set(), [root]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        if pid in rows:
            selected.append(rows[pid])
        stack.extend(children.get(pid, []))
    return sorted(selected, key=lambda row: row["pid"])


def sample(root, started, owned_pids=None):
    procs = tree(root)
    if owned_pids is not None:
        owned_pids.update(p["pid"] for p in procs)
    shell = next((p for p in procs if p["pid"] == root), None)
    shell_kib = shell["rss_kib"] if shell else 0
    desc_kib = sum(p["rss_kib"] for p in procs if p["pid"] != root)
    return {
        "utc": utc_now(),
        "elapsed_ms": int((time.monotonic() - started) * 1000),
        "shell_mib": round(shell_kib / 1024, 1),
        "descendants_mib": round(desc_kib / 1024, 1),
        "total_mib": round((shell_kib + desc_kib) / 1024, 1),
        "process_count": len(procs),
        "processes": [
            {
                "pid": p["pid"],
                "ppid": p["ppid"],
                "rss_mib": round(p["rss_kib"] / 1024, 1),
                "comm": os.path.basename(p["comm"].split()[0]) if p["comm"].split() else p["comm"],
                "command": p["comm"][:220],
            }
            for p in procs
        ],
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shell", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--instance", required=True)
    ap.add_argument("--startup-secs", type=float, default=30)
    ap.add_argument("--warmup-secs", type=float, default=5)
    ap.add_argument("--measure-secs", type=float, default=60)
    ap.add_argument("--light-use-secs", type=float, default=0)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    instance = Path(args.instance)
    instance.mkdir(parents=True, exist_ok=True)
    log_path = instance / "memory-rss-shell.log"
    result = {
        "schema": "fleet50-memory-base-light-v1",
        "samples": [],
        "light_use_samples": [],
        "checks": [],
        "backend_ready": False,
        "budget_mib": 150.0,
    }

    log = open(log_path, "w")
    env = dict(os.environ)
    env["DSH_DESKTOP_INSTANCE_DIR"] = str(instance)
    env["DSH_DESKTOP_HOST"] = args.host
    # Pin the compatibility payload source to the clean exact-candidate worktree,
    # not the mutable parent checkout reached through compile-time fallback.
    env["DSH_DESKTOP_RUNTIME_DIR"] = "/Users/devin/dsh-central-baea"
    env["DSH_REPORT_JS_RESIDENCY"] = "1"
    env["DSH_TRACE_JS_ACTIVATIONS"] = "1"
    started = time.monotonic()
    launch_wall_utc = utc_now()
    proc = subprocess.Popen(
        [args.shell],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=log,
        start_new_session=True,
    )
    result["shell_pid"] = proc.pid
    owned_pids = {proc.pid}
    result["launch_time_utc"] = launch_wall_utc
    try:
        (Path(args.out).parent / "shell.pid").write_text(str(proc.pid))
    except OSError:
        pass

    try:
        deadline = started + args.startup_secs
        while time.monotonic() < deadline:
            row = sample(proc.pid, started, owned_pids)
            row["phase"] = "startup"
            result["samples"].append(row)
            if not result["backend_ready"]:
                log.flush()
                try:
                    content_now = open(log_path).read()
                except OSError:
                    content_now = ""
                if "Ready" in content_now or "backend Ready" in content_now:
                    result["backend_ready"] = True
                    result["backend_ready_at_utc"] = row["utc"]
                    result["backend_ready_elapsed_ms"] = row["elapsed_ms"]
            time.sleep(1.0)
        result["backend_ready_checked_at_utc"] = utc_now()

        time.sleep(args.warmup_secs)
        qend = time.monotonic() + args.measure_secs
        while time.monotonic() < qend:
            row = sample(proc.pid, started, owned_pids)
            row["phase"] = "quiescent"
            result["samples"].append(row)
            time.sleep(2.0)

        if args.light_use_secs > 0:
            lend = time.monotonic() + args.light_use_secs
            while time.monotonic() < lend:
                row = sample(proc.pid, started, owned_pids)
                row["phase"] = "light_use"
                result["light_use_samples"].append(row)
                time.sleep(1.5)
    finally:
        result["teardown_started_at_utc"] = utc_now()
        # Refresh ownership immediately before teardown so a child spawned just
        # after the final measurement sample is still included in cleanup audit.
        sample(proc.pid, started, owned_pids)
        try:
            os.kill(proc.pid, signal.SIGTERM)
        except OSError:
            pass
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                break
            time.sleep(0.2)
        if proc.poll() is None:
            try:
                os.kill(proc.pid, signal.SIGKILL)
            except OSError:
                pass
            proc.wait()
        time.sleep(1.0)
        result["teardown_finished_at_utc"] = utc_now()
        rows_after = parse_ps()
        result["cleanup_remaining"] = [rows_after[pid] for pid in sorted(owned_pids) if pid in rows_after]

    log.close()
    result["log_tail"] = open(log_path).read()[-8000:] if log_path.exists() else ""
    all_samples = result["samples"] + result["light_use_samples"]
    result["summary"] = {
        "startup_peak_total_mib": max((s["total_mib"] for s in result["samples"] if s.get("phase") == "startup"), default=0),
        "quiescent_first_total_mib": next((s["total_mib"] for s in result["samples"] if s.get("phase") == "quiescent"), 0),
        "quiescent_last_total_mib": next((s["total_mib"] for s in reversed(result["samples"]) if s.get("phase") == "quiescent"), 0),
        "light_use_peak_total_mib": max((s["total_mib"] for s in result["light_use_samples"]), default=0),
        "light_use_final_total_mib": result["light_use_samples"][-1]["total_mib"] if result["light_use_samples"] else 0,
        "peak_total_mib": max((s["total_mib"] for s in all_samples), default=0),
        "cleanup_remaining_count": len(result["cleanup_remaining"]),
    }
    Path(args.out).write_text(json.dumps(result, indent=1))
    print(json.dumps(result["summary"]))


if __name__ == "__main__":
    main()
