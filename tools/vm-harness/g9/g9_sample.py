#!/usr/bin/env python3
"""g9_sample.py <rescan-results-dir> <out.jsonl>: seeded (9) stratified goal-9 sample, as DEFINITIONS.md fixes it.

Strata: client deferred_candidate (drawn first), then host load_mode eager / lazy_candidate / host_inert /
client_only among the rest. Each stratum is shuffled once with random.Random(9); `rank` is the order
rows are tried in. Also writes <out>.populations.json with the frame counts per stratum."""
import json, os, random, sys
from collections import defaultdict
res, out = sys.argv[1], sys.argv[2]
frame = []
for f in sorted(os.listdir(res)):
    try:
        d = json.load(open(os.path.join(res, f)))
    except Exception:
        continue
    if not d.get("ok"):
        continue
    for p in d.get("packages", []):
        t = p.get("tier") or {}
        if t.get("load_mode") is None:
            continue
        frame.append({"repo": d["r"], "dir": p["dir"], "load_mode": t["load_mode"], "client_load_mode": t.get("client_load_mode")})
strata = defaultdict(list)
for r in frame:
    s = "deferred_candidate" if r["client_load_mode"] == "deferred_candidate" else r["load_mode"]
    strata[s].append(r)
pops = {k: len(v) for k, v in strata.items()}
rows = []
for s in ("eager", "lazy_candidate", "host_inert", "deferred_candidate", "client_only"):
    lst = sorted(strata.get(s, []), key=lambda r: (r["repo"], r["dir"]))
    random.Random(9).shuffle(lst)
    for i, r in enumerate(lst[:400]):
        rows.append(dict(r, stratum=s, rank=i))
with open(out, "w") as fh:
    for r in rows:
        fh.write(json.dumps(r) + "\n")
json.dump({"frame": len(frame), "populations": pops}, open(out + ".populations.json", "w"), indent=1)
print(json.dumps(pops))
