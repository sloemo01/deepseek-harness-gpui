#!/usr/bin/env python3
"""Sample process-tree RSS for a root pid on macOS using ps. Prints JSON to stdout."""
import json, subprocess, sys

def parse_ps():
    output = subprocess.check_output(
        ["ps", "-A", "-o", "pid=,ppid=,pgid=,rss=,comm="], text=True, stderr=subprocess.DEVNULL)
    rows = {}
    for line in output.splitlines():
        parts = line.strip().split(None, 4)
        if len(parts) != 5:
            continue
        try:
            pid, ppid, pgid, rss_kib = (int(parts[i]) for i in range(4))
        except ValueError:
            continue
        rows[pid] = {"pid": pid, "ppid": ppid, "pgid": pgid,
                     "rss_mib": round(rss_kib / 1024, 2), "comm": parts[4]}
    return rows

def tree(root_pid):
    rows = parse_ps()
    if root_pid not in rows:
        return []
    root_pgid = rows[root_pid]["pgid"]
    tracked = {root_pid}
    changed = True
    while changed:
        changed = False
        for pid, row in rows.items():
            if pid in tracked:
                continue
            if row["pgid"] == root_pgid or row["ppid"] in tracked:
                tracked.add(pid)
                changed = True
    return [rows[pid] for pid in sorted(tracked) if pid in rows]

if __name__ == "__main__":
    root = int(sys.argv[1])
    procs = tree(root)
    print(json.dumps({
        "total_rss_mib": round(sum(p["rss_mib"] for p in procs), 2),
        "process_count": len(procs),
        "processes": procs,
    }, indent=1))
