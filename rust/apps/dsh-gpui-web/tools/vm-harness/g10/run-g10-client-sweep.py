#!/usr/bin/env python3
"""Parallel driver for the g10 client-half ledger sweep."""
import json, os, sys, threading, time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

os.environ.setdefault("G10_CLIENT_OUT", "/Users/devin/dsh-test/g10-client-sweep")
sys.path.insert(0, str(Path(__file__).parent))
import g10_client_parity as sweep

WORKERS = int(os.environ.get("G10_CLIENT_WORKERS", "4"))
RESULTS = sweep.OUT_ROOT / "sweep-results.jsonl"
lock = threading.Lock()


def guarded(row):
    started = time.time()
    try:
        record = sweep.run_row(row)
    except Exception as error:
        record = {"repo": row["repo"], "dir": row.get("dir", "."), "harnessError": f"{type(error).__name__}: {error}"}
    record["elapsedSeconds"] = round(time.time() - started, 3)
    with lock:
        with RESULTS.open("a") as out:
            out.write(json.dumps(record, separators=(",", ":")) + "\n")
    return record


def main():
    rows = [json.loads(line) for line in sweep.LEDGER.read_text().splitlines() if line.strip()]
    rows = [row for row in rows if row.get("client_load_mode") != "none"]
    if len(sys.argv) > 1:
        rows = [row for row in rows if any(arg in row["repo"] for arg in sys.argv[1:])]
    sweep.OUT_ROOT.mkdir(parents=True, exist_ok=True)
    RESULTS.write_text("")
    records = []
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        futures = {pool.submit(guarded, row): row for row in rows}
        for future in as_completed(futures):
            record = future.result()
            records.append(record)
            compare = record.get("compare") or {}
            print(f"{len(records)}/{len(rows)} {record['repo']}: {compare.get('structural') or record.get('harnessError') or record.get('install', {}).get('reason')}", flush=True)
    counts = {}
    for record in records:
        verdict = (record.get("compare") or {}).get("structural") or ("harness-error" if record.get("harnessError") else "install-error")
        counts[verdict] = counts.get(verdict, 0) + 1
    summary = {"schema": "dsh.client-half.sweep/v1", "rows": len(rows), "workers": WORKERS, "counts": counts, "results": str(RESULTS)}
    (sweep.OUT_ROOT / "sweep-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, separators=(",", ":")))


if __name__ == "__main__":
    main()
