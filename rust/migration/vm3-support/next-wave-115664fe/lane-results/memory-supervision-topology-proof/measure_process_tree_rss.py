#!/usr/bin/env python3
"""Process-tree RSS evidence for the HostProcess abandonment fix.

Runs the compiled dsh-host regression test binary (which spawns a real
/bin/sh -> sleep 30 child tree in its own process group, then drops the
HostProcess owner without stop()) in repeated iterations while sampling:
  1. RSS of the test-binary process tree (the supervisor side), and
  2. the number of residual `sleep 30` grandchildren left behind.

Post-fix expectation: zero residual children after every iteration, and no
growth in either count or supervisor RSS across iterations.
"""
import json, subprocess, sys, time, os

BIN = sys.argv[1]
ITERATIONS = int(sys.argv[2]) if len(sys.argv) > 2 else 10

def residual_sleeps():
    out = subprocess.run(["pgrep", "-f", "sleep 30"], capture_output=True, text=True).stdout
    return [p for p in out.split() if p.strip()]

def tree_rss_kb(pid):
    # RSS of pid plus descendants on macOS via ps.
    out = subprocess.run(["ps", "-axo", "pid,ppid,rss"], capture_output=True, text=True).stdout
    rows = {}
    for line in out.splitlines()[1:]:
        parts = line.split()
        if len(parts) == 3:
            rows[int(parts[0])] = (int(parts[1]), int(parts[2]))
    total, changed = 0, True
    members = {pid}
    while changed:
        changed = False
        for p, (pp, _) in rows.items():
            if pp in members and p not in members:
                members.add(p); changed = True
    for m in members:
        if m in rows: total += rows[m][1]
    return total, len(members)

before = residual_sleeps()
samples = []
for i in range(ITERATIONS):
    proc = subprocess.Popen([BIN, "supervisor::tests::dropping_host_process_kills_unstopped_child", "--exact", "--nocapture"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    peak = 0
    while proc.poll() is None:
        rss, n = tree_rss_kb(proc.pid)
        peak = max(peak, rss)
        time.sleep(0.01)
    rc = proc.wait()
    samples.append({"iteration": i, "exit_code": rc, "supervisor_tree_peak_rss_kb": peak})
    time.sleep(0.3)  # let the kill settle

after = residual_sleeps()
result = {
    "binary": BIN,
    "iterations": ITERATIONS,
    "all_iterations_passed": all(s["exit_code"] == 0 for s in samples),
    "residual_sleep30_before": before,
    "residual_sleep30_after": after,
    "residual_count_after": len(after),
    "samples": samples,
    "supervisor_tree_peak_rss_kb_max": max(s["supervisor_tree_peak_rss_kb"] for s in samples),
    "note": "supervisor tree peak includes the transiently supervised child while alive; residual_count_after=0 proves no abandoned process-tree memory remains",
}
print(json.dumps(result, indent=2))
