"""c1_recheck.py <ledger> (--repos a/b,c/d | --reserve N | --valid-rows | --keys keys.tsv) [--workers N] [--skip-existing] [--native-base dump.json]
Re-run goal-9 rows with the current base app into a separate ledger (the goal-9 ledger is not touched).
--repos re-runs named rows from sample.jsonl; --reserve takes up to N untried rows per stratum (out of sample);
--valid-rows re-runs exactly the rows marked valid in the goal-9 ledger; --keys selects exact repo<TAB>dir pairs."""
import os, sys, json
sys.path.insert(0, os.path.expanduser("~/dsh-test/g9"))
import g9_sweep as g
from concurrent.futures import ThreadPoolExecutor
ledger = sys.argv[1]
g.LEDGER = ledger
rows = [json.loads(l) for l in open(os.path.join(g.G9, "sample.jsonl"))]

def row_key(row):
    return (row["repo"], row["dir"])

if "--repos" in sys.argv:
    want = set(sys.argv[sys.argv.index("--repos") + 1].split(","))
    todo = [r for r in rows if r["repo"] in want]
elif "--valid-rows" in sys.argv:
    valid = {(j["repo"], j["dir"]) for j in map(json.loads, open(os.path.join(g.G9, "ledger.jsonl"))) if j.get("valid")}
    todo = [r for r in rows if row_key(r) in valid]
elif "--keys" in sys.argv:
    keys_path = sys.argv[sys.argv.index("--keys") + 1]
    want = set()
    for line in open(keys_path):
        line = line.rstrip("\n")
        if line:
            want.add(tuple(line.split("\t", 1)))
    sample_keys = {row_key(r) for r in rows}
    missing = sorted(want - sample_keys)
    if missing:
        raise SystemExit(f"keys missing from sample.jsonl: {missing!r}")
    todo = [r for r in rows if row_key(r) in want]
    if len(todo) != len(want):
        raise SystemExit(f"key selection produced {len(todo)} rows for {len(want)} keys")
else:
    n = int(sys.argv[sys.argv.index("--reserve") + 1])
    tried = {(j["repo"], j["dir"]) for j in map(json.loads, open(os.path.join(g.G9, "ledger.jsonl")))}
    if os.path.exists(ledger):
        tried |= {(j["repo"], j["dir"]) for j in map(json.loads, open(ledger))}
    todo = []
    for s in g.TARGETS:
        todo += [r for r in sorted(rows, key=lambda r: r["rank"]) if r["stratum"] == s and row_key(r) not in tried][:n]
if "--skip-existing" in sys.argv and os.path.exists(ledger):
    done = {row_key(j) for j in map(json.loads, open(ledger))}
    todo = [r for r in todo if row_key(r) not in done]
workers = int(sys.argv[sys.argv.index("--workers") + 1]) if "--workers" in sys.argv else 2
obase = json.load(open(os.path.join(g.G9, "oracle-base.json")))
nbase_path = sys.argv[sys.argv.index("--native-base") + 1] if "--native-base" in sys.argv else os.path.join(g.G9, "native-base-c2.json")
nbase = json.load(open(nbase_path))
print("rows", len(todo), flush=True)
with ThreadPoolExecutor(workers) as pool:
    for rec in pool.map(lambda r: g.run_row(r, obase, nbase), todo):
        print(json.dumps({k: rec.get(k) for k in ("repo", "dir", "stratum", "valid", "invalid_reason", "compatible", "mismatched", "secs")}), flush=True)
