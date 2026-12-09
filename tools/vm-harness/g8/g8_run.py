#!/usr/bin/env python3
"""g8_run.py: clone the goal-8 sample (user-approved 2026-12-09, read-only),
re-classify each sampled package with the current classifier, run the
independent auditor, and append one ledger line per package.

Clone settings are the market rescan's: depth 1, single branch, no tags,
symlinks off, file protocol off, LFS smudge off, blobs <1 MiB, no checkout;
only code/manifest blobs are materialized. Nothing is installed or executed.
Resumable: packages already in ledger.jsonl are skipped.
"""
import json, os, subprocess, sys, shutil
from concurrent.futures import ThreadPoolExecutor
import threading

G8 = os.path.expanduser("~/dsh-test/g8")
CLONES = os.path.join(G8, "clones")
CLASSIFY = os.path.expanduser("~/repos/dsh-wk/.env/target-release/release/examples/classify_package")
TSROOT = os.path.expanduser("~/repos/dsh-wk/.env/wt")
LEDGER = os.path.join(G8, "ledger.jsonl")
env = dict(os.environ, GIT_TERMINAL_PROMPT="0", GIT_LFS_SKIP_SMUDGE="1",
           GIT_ASKPASS="/usr/bin/false", SSH_ASKPASS="/usr/bin/false")
CODE_EXT = (".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".tsx", ".jsx", ".json")
lock = threading.Lock()

def materialize(clone):
    genv = dict(env, GIT_NO_LAZY_FETCH="1")
    tree = subprocess.run(["git", "-C", clone, "ls-tree", "-r", "-z", "HEAD"], env=genv, capture_output=True, timeout=60)
    wanted = []
    for item in tree.stdout.split(b"\0"):
        if not item:
            continue
        meta, path = item.split(b"\t", 1)
        mode, kind, sha = meta.split()
        path = path.decode("utf-8", "replace")
        if kind != b"blob" or mode not in (b"100644", b"100755") or not path.endswith(CODE_EXT):
            continue
        parts = path.split("/")
        if "node_modules" in parts or ".." in parts or path.startswith("/"):
            continue
        wanted.append((sha.decode(), path))
    if not wanted:
        return 0
    batch = subprocess.run(["git", "-C", clone, "cat-file", "--batch"], input="".join(s + "\n" for s, _ in wanted).encode(),
                           env=genv, capture_output=True, timeout=120)
    out, pos, written = batch.stdout, 0, 0
    for sha, path in wanted:
        nl = out.find(b"\n", pos)
        if nl < 0:
            break
        header = out[pos:nl].split()
        pos = nl + 1
        if len(header) < 3 or header[1] != b"blob":
            continue
        size = int(header[2])
        data = out[pos:pos + size]
        pos += size + 1
        dest = os.path.join(clone, path)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        with open(dest, "wb") as f:
            f.write(data)
        written += 1
    return written

def clone_repo(repo):
    dest = os.path.join(CLONES, repo.replace("/", "__"))
    if os.path.isdir(dest):
        return dest, None
    proc = subprocess.run(["git", "-c", "core.symlinks=false", "-c", "protocol.file.allow=never", "clone", "--depth", "1",
                           "--single-branch", "--no-tags", "--quiet", "--filter=blob:limit=1m", "--no-checkout",
                           f"https://github.com/{repo}.git", dest], env=env, capture_output=True, text=True, timeout=180)
    if proc.returncode != 0:
        shutil.rmtree(dest, ignore_errors=True)
        return None, (proc.stderr.strip().splitlines() or ["clone failed"])[-1][:200]
    materialize(dest)
    return dest, None

def audit(row):
    dest, error = clone_repo(row["repo"])
    rec = dict(row)
    if error:
        rec["clone_error"] = error
        return rec
    pkg = os.path.normpath(os.path.join(dest, row["dir"]))
    cls = subprocess.run([CLASSIFY, pkg], capture_output=True, text=True, timeout=120)
    try:
        tier = json.loads(cls.stdout.strip().splitlines()[-1])["tier"]
        rec["now_load_mode"], rec["now_client_load_mode"], rec["now_digest"] = tier.get("load_mode"), tier.get("client_load_mode"), tier.get("digest")
        rec["now_client_evidence"], rec["now_boot_evidence"] = tier.get("client_evidence"), tier.get("boot_evidence")
        rec["slots"] = [r.get("slot") for r in tier.get("slot_routes", [])]
    except Exception as e:
        rec["classify_error"] = str(e)[:200]
    verdict = {"host_inert": "load_mode", "lazy_candidate": "load_mode"}.get(row["stratum"], "client_load_mode")
    want = {"client_inert": "inert"}.get(row["stratum"], row["stratum"])
    rec["verdict_held"] = rec.get("now_" + verdict) == want
    rec["digest_same"] = rec.get("now_digest") == row.get("digest")
    if rec["verdict_held"]:
        a = subprocess.run(["node", os.path.join(G8, "g8_audit.cjs"), TSROOT, pkg, row["stratum"]], capture_output=True, text=True, timeout=120)
        try:
            rec["audit"] = json.loads(a.stdout.strip().splitlines()[-1])
        except Exception:
            rec["audit"] = {"unverifiable": "auditor failed: " + (a.stderr.strip()[-160:]), "flags": [], "cleared": False}
    return rec

def main():
    rows = [json.loads(l) for l in open(os.path.join(G8, "sample.jsonl"))]
    done = set()
    if os.path.exists(LEDGER):
        for l in open(LEDGER):
            r = json.loads(l)
            done.add((r["stratum"], r["repo"], r["dir"]))
    os.makedirs(CLONES, exist_ok=True)
    want_main = {s: sum(1 for r in rows if r["stratum"] == s and not r["reserve"]) for s in {r["stratum"] for r in rows}}
    # Main rows first, then reserve in order; reserve only as needed per stratum.
    for stratum in sorted(want_main):
        srows = sorted([r for r in rows if r["stratum"] == stratum], key=lambda r: r["order"])
        good = 0
        ledger_rows = [json.loads(l) for l in open(LEDGER)] if os.path.exists(LEDGER) else []
        good = sum(1 for r in ledger_rows if r["stratum"] == stratum and r.get("verdict_held") and r.get("digest_same"))
        pending = [r for r in srows if (r["stratum"], r["repo"], r["dir"]) not in done]
        while good < want_main[stratum] and pending:
            need = want_main[stratum] - good
            chunk, pending = pending[:need], pending[need:]
            with ThreadPoolExecutor(6) as pool:
                for rec in pool.map(audit, chunk):
                    with lock, open(LEDGER, "a") as f:
                        f.write(json.dumps(rec) + "\n")
                    if rec.get("verdict_held") and rec.get("digest_same"):
                        good += 1
        print(stratum, "usable", good, "of", want_main[stratum], flush=True)

main()
