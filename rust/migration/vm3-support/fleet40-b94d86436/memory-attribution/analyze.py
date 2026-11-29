#!/usr/bin/env python3
"""Analyze rss-samples.tsv: per-phase tree RSS attribution and leak detection.

Reads TSV lines: iso_ts  epoch  pid|TREE  rss_kb  comm
PHASE marker lines: "PHASE <name> <iso_ts>" (2nd field name, rest timestamp).
Writes analysis.json and prints a summary table.
"""
import json
import sys
from collections import defaultdict

path = sys.argv[1] if len(sys.argv) > 1 else "rss-samples.tsv"
out = sys.argv[2] if len(sys.argv) > 2 else "analysis.json"

samples = []  # (epoch, tree_kb)
phases = []   # (name, epoch)
per_proc = defaultdict(list)  # comm -> [(epoch, kb)]

with open(path) as f:
    for line in f:
        line = line.strip()
        if line.startswith("PHASE"):
            parts = line.split()
            # PHASE name iso-ts
            from datetime import datetime
            try:
                ts = datetime.fromisoformat(parts[2].replace("Z", "+00:00")).timestamp()
            except Exception:
                continue
            phases.append((parts[1], ts))
            continue
        parts = line.split("\t")
        if len(parts) < 5:
            continue
        try:
            ep = float(parts[1])
            kb = int(parts[3])
        except ValueError:
            continue
        if parts[2] == "TREE":
            samples.append((ep, kb))
        else:
            per_proc[parts[4].rsplit("/", 1)[-1]].append((ep, kb))

if not samples:
    print("no samples")
    sys.exit(1)

phases.sort(key=lambda p: p[1])
result = {"phases": [], "per_process": {}, "total": {}}

def phase_stats(name, start, end):
    vals = [kb for ep, kb in samples if start <= ep < end]
    if not vals:
        return None
    return {
        "phase": name,
        "n_samples": len(vals),
        "first_kb": vals[0],
        "last_kb": vals[-1],
        "min_kb": min(vals),
        "max_kb": max(vals),
        "delta_kb": vals[-1] - vals[0],
    }

bounds = [p[1] for p in phases] + [float("inf")]
names = [p[0] for p in phases]
# include pre-first-phase as "pre"
pre_end = bounds[0] if bounds else float("inf")
pre = phase_stats("pre-launch-marker", 0, pre_end)
if pre:
    result["phases"].append(pre)
for i, name in enumerate(names):
    st = phase_stats(name, bounds[i], bounds[i + 1])
    if st:
        result["phases"].append(st)

for comm, series in sorted(per_proc.items()):
    kbs = [kb for _, kb in series]
    result["per_process"][comm] = {
        "first_kb": kbs[0], "last_kb": kbs[-1],
        "min_kb": min(kbs), "max_kb": max(kbs),
        "delta_kb": kbs[-1] - kbs[0],
    }

allkb = [kb for _, kb in samples]
result["total"] = {
    "first_kb": allkb[0], "last_kb": allkb[-1],
    "min_kb": min(allkb), "max_kb": max(allkb),
    "delta_kb": allkb[-1] - allkb[0],
    "n_samples": len(allkb),
}

# Leak heuristic: cooldown phase (idle at end) should be flat: slope over the
# cooldown phase must be < 5% of its mean per minute-equivalent sample count.
for ph in result["phases"]:
    if ph["phase"] in ("cooldown", "idle-baseline"):
        span = ph["n_samples"]
        growth = ph["delta_kb"]
        ph["idle_growth_kb_per_sample"] = round(growth / max(span - 1, 1), 1)
        ph["leak_signal"] = bool(growth > 4096 and growth > 0.05 * ph["first_kb"])

with open(out, "w") as f:
    json.dump(result, f, indent=2)

print(f"total: first={result['total']['first_kb']}KB last={result['total']['last_kb']}KB "
      f"max={result['total']['max_kb']}KB delta={result['total']['delta_kb']}KB")
for ph in result["phases"]:
    print(f"phase {ph['phase']}: {ph['first_kb']}->{ph['last_kb']}KB "
          f"(delta {ph['delta_kb']}KB, n={ph['n_samples']}"
          + (f" LEAK_SIGNAL" if ph.get("leak_signal") else "") + ")")
for comm, st in result["per_process"].items():
    print(f"proc {comm}: first={st['first_kb']} last={st['last_kb']} max={st['max_kb']} delta={st['delta_kb']}KB")
