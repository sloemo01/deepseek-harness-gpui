#!/usr/bin/env python3
"""g9_sweep.py <sample.jsonl> [--workers N]: goal-9 compatibility sweep (see DEFINITIONS.md).

Per row: clonefile copy of the base home, sandboxed `pnpm add --ignore-scripts`, bundle reconcile,
an oracle host run and a packaged-app run with the observer, compare, one ledger line, delete the home.
Resumable: rows already in ledger.jsonl are skipped. Native runs are serialized (one GUI app at a time).
"""
import json, os, re, shutil, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
from collections import defaultdict

G9 = os.path.expanduser("~/dsh-test/g9")
SB = os.path.join(G9, "g9.sb")
BASE = os.path.join(G9, "base")
RUNS = os.path.join(G9, "runs")
STORE = os.path.join(G9, "store")
LEDGER = os.path.join(G9, "ledger.jsonl")
ORACLE_RT = os.path.expanduser("~/dsh-test/oracle-runtime")
ORACLE_HARNESS = os.path.expanduser("~/dsh-test/oracle_desktop_host.mjs")
native_lock = threading.Lock()
ledger_lock = threading.Lock()

def profile(home):
    return os.path.join(home, "profile", "home", "profiles", "desktop")

def sandboxed(cmd, home, env_extra=None, timeout=300, cwd=None):
    env = {"PATH": "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin", "HOME": os.path.join(home, "profile"),
           "DSH_HOME": os.path.join(home, "profile", "home"), "LANG": "en_US.UTF-8"}
    env.update(env_extra or {})
    return subprocess.run(["sandbox-exec", "-f", SB] + cmd, env=env, cwd=cwd, capture_output=True, text=True, timeout=timeout)

def spec_of(row):
    s = "github:" + row["repo"]
    return s + ("#path:/" + row["dir"] if row["dir"] not in (".", "") else "")

def install(row, home):
    p = profile(home)
    before = set(json.load(open(os.path.join(p, "package.json"))).get("dependencies", {}))
    try:
        r = sandboxed(["pnpm", "add", "--ignore-scripts", "--store-dir", STORE, "--config.fetch-retries=1", spec_of(row)], home, timeout=420, cwd=p)
    except subprocess.TimeoutExpired:
        return {"ok": False, "reason": "pnpm timeout"}
    if r.returncode != 0:
        tail = (r.stderr or r.stdout).strip().splitlines()[-3:]
        return {"ok": False, "reason": "pnpm exit %d" % r.returncode, "detail": " | ".join(tail)[:400]}
    d = json.load(open(os.path.join(p, "package.json")))
    added = [n for n in d.get("dependencies", {}) if n not in before]
    bundles = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
    layered = []
    for n in added:
        mp = os.path.join(p, "node_modules", n, "package.json")
        try:
            m = json.load(open(mp))
        except Exception:
            continue
        if isinstance(m.get("dsh"), dict) and m["dsh"].get("bundle") is not None:
            layered.append(n)
            if n not in bundles:
                bundles.append(n)
    json.dump(d, open(os.path.join(p, "package.json"), "w"), indent=2)
    if not layered:
        return {"ok": False, "reason": "no dsh.bundle", "added": added}
    sha = None
    try:
        lock = open(os.path.join(p, "pnpm-lock.yaml")).read()
        m = re.search(r"codeload\.github\.com/%s/tar\.gz/([0-9a-f]{40})" % re.escape(row["repo"]), lock, re.I) or \
            re.search(r"%s[^\n]*?#?([0-9a-f]{40})" % re.escape(row["repo"].split("/")[1]), lock, re.I)
        sha = m.group(1) if m else None
    except Exception:
        pass
    return {"ok": True, "packages": layered, "sha": sha}

def oracle_run(home, out):
    if os.path.exists(out):
        os.remove(out)
    try:
        r = sandboxed(["node", ORACLE_HARNESS, ORACLE_RT, profile(home), "35"], home, {"G9_OUT": out}, timeout=120)
        log = (r.stdout + r.stderr)
    except subprocess.TimeoutExpired:
        log = "timeout"
    return (json.load(open(out)) if os.path.exists(out) else None), log

def native_run(home, out, extra_env=""):
    with native_lock:
        for attempt in (1, 2):
            r = subprocess.run(["bash", os.path.join(G9, "native_run.sh"), home, out, "60"],
                               env=dict(os.environ, G9_EXTRA_ENV=extra_env), capture_output=True, text=True, timeout=240)
            if r.returncode == 0 and os.path.exists(out):
                break
        log = open(os.path.join(home, "profile", "dsh-native.log"), errors="replace").read()
    return (json.load(open(out)) if r.returncode == 0 and os.path.exists(out) else None), log

def norm(i):
    return re.sub(r"^include:", "", str(i))

def state_class(e):
    if e.get("disabled") is True:
        return "disabled"
    s = e.get("state")
    if s == "pending":
        return "pending:" + ",".join(sorted(e.get("missing") or []))
    if s in ("no-fiber", None):
        return "absent"
    return s

TIER_CACHE = {}
def native_tier(row, entry_id):
    """Host load mode the packaged app's tier index gives the row (read from the run's home)."""
    idx = TIER_CACHE.get(row["_home"])
    if idx is None:
        try:
            idx = json.load(open(os.path.join(profile(row["_home"]), "plugin-tier-index.json")))["plugins"]
        except Exception:
            idx = {}
        TIER_CACHE[row["_home"]] = idx
    r = idx.get(entry_id) or {}
    return r.get("load_mode")

def entries(dump):
    return {norm(e.get("id")): e for e in dump.get("entries", []) if "id" in e}

def compare(row, inst, odump, ndump, obase, nbase, olog, nlog):
    oe, ne = entries(odump), entries(ndump)
    ob, nb = entries(obase), entries(nbase)
    pk = inst["packages"]
    def owned(e):
        n = str(e.get("name") or "")
        return any(n == p or n.startswith(p + "/") or ("/node_modules/" + p + "/") in n for p in pk)
    ids = sorted({i for i, e in oe.items() if owned(e)} | {i for i, e in ne.items() if owned(e)})
    per = {}
    for i in ids:
        nat = state_class(ne[i]) if i in ne else "absent"
        if nat == "absent" and i in ne and native_tier(row, str(ne[i].get("name") or i)) == "host_inert":
            nat = "active"; per.setdefault("_mounted_inert", []).append(i)
        per[i] = {"oracle": state_class(oe[i]) if i in oe else "absent", "native": nat,
                  "name": (oe.get(i) or ne.get(i) or {}).get("name")}
    mounted_inert = per.pop("_mounted_inert", [])
    pk = inst["packages"]
    home = row["_home"]
    def clean(l):
        l = re.sub(r"\x1b\[[0-9;]*m", "", l).replace(home, "<home>")
        return re.sub(r"^\S*Z\s+", "", l)
    def names_pkg(l):
        return any(re.search(r"(?<![\w@/.-])" + re.escape(p) + r"(?![\w.-])", l) for p in pk)
    def lines(log, pats):
        out = []
        for l in log.splitlines():
            l2 = clean(l)
            if names_pkg(l2) and re.search(pats, l2):
                out.append(l2[-300:])
        return out[:6]
    nfail = lines(nlog, r"mount plugin|failed during apply|did not activate|client half failed|cannot resolve|requires injected|skipping profile bundle")
    ofail = lines(olog, r"Error|failed|pending|did not activate|skipping profile bundle|compatible")
    mismatched = [i for i, v in per.items() if v["oracle"] != v["native"]]
    rec_extra = {"mounted_inert": mounted_inert}
    neither_loaded = not ids
    compatible = (not mismatched and not (nfail and not ofail)) if ids else True
    otools = sorted(set(odump.get("tools", [])) - set(obase.get("tools", [])))
    return {"entries": per, "mismatched": mismatched, "compatible": compatible,
            "oracle_all_active": bool(ids) and all(v["oracle"] == "active" for v in per.values()),
            "no_plugin_entries": not ids, "neither_loaded": neither_loaded, **rec_extra, "oracle_tools_added": otools, "native_fail_lines": nfail, "oracle_fail_lines": ofail}

def done_keys():
    if not os.path.exists(LEDGER):
        return set()
    return {(j["repo"], j["dir"]) for j in map(json.loads, open(LEDGER))}

def run_row(row, obase, nbase):
    home = os.path.join(RUNS, "%s__%s" % (row["repo"].replace("/", "__"), row["dir"].replace("/", "_")))
    shutil.rmtree(home, ignore_errors=True)
    subprocess.run(["cp", "-cR", BASE, home], capture_output=True)
    rec = dict(row, started=time.time())
    row = dict(row, _home=home)
    try:
        inst = install(row, home)
        rec["install"] = inst
        if not inst["ok"]:
            rec["valid"] = False; rec["invalid_reason"] = inst["reason"]; return rec
        odump, olog = oracle_run(home, os.path.join(home, "oracle.json"))
        open(os.path.join(home, "oracle.log"), "w").write(olog)
        ndump, nlog = native_run(home, os.path.join(home, "native.json"))
        if odump is None or ndump is None:
            rec["valid"] = False; rec["invalid_reason"] = "observer output missing (%s)" % ("oracle" if odump is None else "native")
            rec["oracle_log_tail"] = olog[-600:]; return rec
        rec["valid"] = True
        rec.update(compare(row, inst, odump, ndump, obase, nbase, olog, nlog))
        if rec["mismatched"] or (rec["native_fail_lines"] and not rec["oracle_fail_lines"]):
            ndump2, nlog2 = native_run(home, os.path.join(home, "native-off.json"), "DSH_NATIVE_LAZY_LOAD=off")
            if ndump2 is not None:
                c2 = compare(row, inst, odump, ndump2, obase, nbase, olog, nlog2)
                rec["diagnostic_lazy_off"] = {"compatible": c2["compatible"], "mismatched": c2["mismatched"]}
        return rec
    except Exception as error:
        rec["valid"] = False; rec["invalid_reason"] = "harness error: %r" % error; return rec
    finally:
        rec["secs"] = round(time.time() - rec["started"], 1)
        with ledger_lock:
            open(LEDGER, "a").write(json.dumps(rec) + "\n")
        dumps = os.path.join(G9, "dumps", os.path.basename(home))
        os.makedirs(dumps, exist_ok=True)
        for f in ("oracle.json", "native.json", "native-off.json", "oracle.log"):
            if os.path.exists(os.path.join(home, f)):
                shutil.copy(os.path.join(home, f), dumps)
        nl = os.path.join(home, "profile", "dsh-native.log")
        if os.path.exists(nl):
            shutil.copy(nl, os.path.join(dumps, "dsh-native.log"))
        shutil.rmtree(home, ignore_errors=True)

TARGETS = {"eager": 55, "lazy_candidate": 25, "host_inert": 15, "deferred_candidate": 15, "client_only": 5}

def targeted(rows, workers, obase, nbase):
    """Try rows per stratum in rank order until each stratum has TARGETS valid rows (reserve replaces invalid)."""
    led = [json.loads(l) for l in open(LEDGER)] if os.path.exists(LEDGER) else []
    done = {(j["repo"], j["dir"]) for j in led}
    valid = defaultdict(int)
    for j in led:
        if j.get("valid"):
            valid[j["stratum"]] += 1
    queues = {s: [r for r in sorted(rows, key=lambda r: r["rank"]) if r["stratum"] == s and (r["repo"], r["dir"]) not in done] for s in TARGETS}
    inflight = defaultdict(int)
    lock = threading.Lock()
    def next_row():
        with lock:
            for s in sorted(TARGETS, key=lambda s: valid[s] - TARGETS[s]):
                if valid[s] + inflight[s] < TARGETS[s] and queues[s]:
                    inflight[s] += 1
                    return queues[s].pop(0)
        return None
    def worker():
        while True:
            r = next_row()
            if r is None:
                return
            rec = run_row(r, obase, nbase)
            with lock:
                inflight[r["stratum"]] -= 1
                if rec.get("valid"):
                    valid[r["stratum"]] += 1
            print(json.dumps({k: rec.get(k) for k in ("repo", "stratum", "rank", "valid", "invalid_reason", "compatible", "mismatched", "secs")}), flush=True)
    ts = [threading.Thread(target=worker) for _ in range(workers)]
    for t in ts: t.start()
    for t in ts: t.join()
    print("valid per stratum", dict(valid), flush=True)

def main():
    rows = [json.loads(l) for l in open(sys.argv[1])]
    workers = int(sys.argv[sys.argv.index("--workers") + 1]) if "--workers" in sys.argv else 3
    os.makedirs(RUNS, exist_ok=True)
    obase = json.load(open(os.path.join(G9, "oracle-base.json")))
    nbase = json.load(open(os.path.join(G9, "native-base.json")))
    if "--targeted" in sys.argv:
        return targeted(rows, workers, obase, nbase)
    done = done_keys()
    todo = [r for r in rows if (r["repo"], r["dir"]) not in done]
    print("rows", len(rows), "todo", len(todo), flush=True)
    with ThreadPoolExecutor(workers) as pool:
        for rec in pool.map(lambda r: run_row(r, obase, nbase), todo):
            print(json.dumps({k: rec.get(k) for k in ("repo", "stratum", "valid", "invalid_reason", "compatible", "mismatched", "secs")}), flush=True)

if __name__ == "__main__":
    main()
