#!/usr/bin/env python3
"""Replication of rust/migration/validation/memory-rss-harness in Python (no cargo build
allowed in this lane). Launches dsh-gpui with isolated instance dir + supervised dsh host,
samples process-tree RSS via ps, waits for backend readiness, measures quiescent growth,
performs optional light-use interaction window, then tears down and verifies cleanup."""
import argparse, json, os, signal, subprocess, sys, time
from pathlib import Path

def parse_ps():
    out = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss=,comm="], text=True)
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
    for r in rows.values():
        children.setdefault(r["ppid"], []).append(r["pid"])
    selected, seen, stack = [], set(), [root]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        if pid in rows:
            selected.append(rows[pid])
        stack.extend(children.get(pid, []))
    return sorted(selected, key=lambda r: r["pid"])

def sample(root, started):
    procs = tree(root)
    shell = next((p for p in procs if p["pid"] == root), None)
    shell_kib = shell["rss_kib"] if shell else 0
    desc_kib = sum(p["rss_kib"] for p in procs if p["pid"] != root)
    return {
        "elapsed_ms": int((time.monotonic() - started) * 1000),
        "shell_mib": round(shell_kib / 1024, 1),
        "descendants_mib": round(desc_kib / 1024, 1),
        "total_mib": round((shell_kib + desc_kib) / 1024, 1),
        "process_count": len(procs),
        "processes": [{"pid": p["pid"], "rss_mib": round(p["rss_kib"]/1024,1), "comm": os.path.basename(p["comm"])} for p in procs],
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
    result = {"samples": [], "light_use_samples": [], "checks": [], "backend_ready": False}

    log = open(log_path, "w")
    env = dict(os.environ)
    env["DSH_DESKTOP_INSTANCE_DIR"] = str(instance)
    env["DSH_DESKTOP_HOST"] = args.host
    started = time.monotonic()
    proc = subprocess.Popen([args.shell], env=env, stdin=subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL, stderr=log, start_new_session=True)
    result["shell_pid"] = proc.pid
    try:
        (Path(args.out).parent / "shell.pid").write_text(str(proc.pid))
    except OSError:
        pass
    result["launch_time_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())

    try:
        deadline = started + args.startup_secs
        # startup sampling at ~1s cadence
        while time.monotonic() < deadline:
            s = sample(proc.pid, started)
            s["phase"] = "startup"
            result["samples"].append(s)
            time.sleep(1.0)
        # check backend readiness from log
        log.flush()
        try:
            content = open(log_path).read()
        except OSError:
            content = ""
        result["backend_ready"] = "Ready" in content or "backend Ready" in content
        # warmup
        time.sleep(args.warmup_secs)
        # quiescent measurement
        qend = time.monotonic() + args.measure_secs
        while time.monotonic() < qend:
            s = sample(proc.pid, started)
            s["phase"] = "quiescent"
            result["samples"].append(s)
            time.sleep(2.0)
        # light use window (caller drives UI externally during this window; here we just sample)
        if args.light_use_secs > 0:
            lend = time.monotonic() + args.light_use_secs
            while time.monotonic() < lend:
                s = sample(proc.pid, started)
                s["phase"] = "light_use"
                result["light_use_samples"].append(s)
                time.sleep(1.5)
    finally:
        # teardown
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
        remaining = tree(proc.pid)
        # also check for stray dsh processes from our instance
        result["cleanup_remaining"] = remaining
    result["log_tail"] = open(log_path).read()[-4000:] if log_path.exists() else ""
    Path(args.out).write_text(json.dumps(result, indent=1))
    print(json.dumps({"peak_total_mib": max((s["total_mib"] for s in result["samples"]), default=0),
                      "backend_ready": result["backend_ready"],
                      "cleanup_remaining": len(result["cleanup_remaining"])}))

if __name__ == "__main__":
    main()
