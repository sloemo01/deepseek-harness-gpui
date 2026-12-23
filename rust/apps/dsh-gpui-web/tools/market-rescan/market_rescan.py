#!/usr/bin/env python3
"""Market rescan for lazy-load classification (user-approved, read-only).

For every repo in full-market-coverage.json (most-starred first): shallow
clone (depth 1, no tags, symlinks disabled, LFS smudge off), classify every
plugin package in it with the production classifier, keep only a small
per-repo signals JSON, delete the clone. Nothing from a repo is installed or
executed. Resumable: repos with a result file are skipped.

usage: market_rescan.py <coverage.json> <classifier-binary> <out-dir> [--limit N] [--workers N]
"""
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

coverage, classifier, out = sys.argv[1], sys.argv[2], sys.argv[3]
args = sys.argv[4:]
limit = int(args[args.index("--limit") + 1]) if "--limit" in args else None
workers = int(args[args.index("--workers") + 1]) if "--workers" in args else 4

results_dir = os.path.join(out, "results")
scratch = os.path.join(out, "scratch")
os.makedirs(results_dir, exist_ok=True)
os.makedirs(scratch, exist_ok=True)
log_lock = threading.Lock()
totals = {"done": 0, "ok": 0, "failed": 0, "bytes": 0, "skipped": 0}
start = time.time()

repos = json.load(open(coverage))["repos"]
repos.sort(key=lambda r: -(r.get("s") or 0))
if "--sample" in args:
    import random
    random.Random(7).shuffle(repos)
if limit:
    repos = repos[:limit]

env = dict(os.environ, GIT_TERMINAL_PROMPT="0", GIT_LFS_SKIP_SMUDGE="1",
           GIT_ASKPASS="/usr/bin/false", SSH_ASKPASS="/usr/bin/false")


def log(line):
    with log_lock:
        with open(os.path.join(out, "progress.log"), "a") as f:
            f.write(line + "\n")


def tree_bytes(path):
    total = 0
    for root, _dirs, files in os.walk(path):
        for name in files:
            try:
                total += os.lstat(os.path.join(root, name)).st_size
            except OSError:
                pass
    return total


CODE_EXT = (".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".tsx", ".jsx", ".json")


def materialize(clone):
    """Write only code/manifest files whose blobs arrived (<1 MiB). Lazy
    fetch is disabled, so missing large blobs are never downloaded. One
    `cat-file --batch` stream per repo."""
    genv = dict(env, GIT_NO_LAZY_FETCH="1")
    tree = subprocess.run(["git", "-C", clone, "ls-tree", "-r", "-z", "HEAD"],
                          env=genv, capture_output=True, timeout=60)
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
    batch = subprocess.run(["git", "-C", clone, "cat-file", "--batch"],
                           input="".join(sha + "\n" for sha, _ in wanted).encode(),
                           env=genv, capture_output=True, timeout=120)
    out, pos, written = batch.stdout, 0, 0
    for sha, path in wanted:
        nl = out.find(b"\n", pos)
        if nl < 0:
            break
        header = out[pos:nl].split()
        pos = nl + 1
        if len(header) < 3 or header[1] != b"blob":
            continue  # "<sha> missing": filtered out (>1 MiB)
        size = int(header[2])
        data = out[pos:pos + size]
        pos += size + 1
        dest = os.path.join(clone, path)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        with open(dest, "wb") as f:
            f.write(data)
        written += 1
    return written


def package_dirs(root):
    found = []
    for base, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in ("node_modules", ".git")]
        if os.path.relpath(base, root).count(os.sep) >= 3:
            dirs[:] = []
        if "package.json" in files:
            found.append(base)
    return found


def scan(entry):
    name = entry["r"]
    slug = name.replace("/", "__")
    result_path = os.path.join(results_dir, slug + ".json")
    if os.path.exists(result_path):
        totals["skipped"] += 1
        return
    clone = os.path.join(scratch, slug)
    shutil.rmtree(clone, ignore_errors=True)
    record = {"r": name, "s": entry.get("s"), "b": entry.get("b"), "scanned_at": int(time.time())}
    t0 = time.time()
    try:
        proc = subprocess.run(
            ["git", "-c", "core.symlinks=false", "-c", "protocol.file.allow=never",
             "clone", "--depth", "1", "--single-branch", "--no-tags", "--quiet",
             "--filter=blob:limit=1m", "--no-checkout",
             f"https://github.com/{name}.git", clone],
            env=env, capture_output=True, text=True, timeout=180)
        if proc.returncode != 0:
            record["ok"] = False
            record["error"] = "clone: " + proc.stderr.strip().splitlines()[-1][:200] if proc.stderr.strip() else "clone failed"
        else:
            record["bytes"] = tree_bytes(os.path.join(clone, ".git"))
            record["materialized"] = materialize(clone)
            dirs = package_dirs(clone)
            packages = []
            for i in range(0, len(dirs), 32):
                batch = dirs[i:i + 32]
                cls = subprocess.run([classifier, *batch], capture_output=True, text=True, timeout=120)
                for line in cls.stdout.splitlines():
                    item = json.loads(line)
                    item["dir"] = os.path.relpath(item["dir"], clone)
                    packages.append(item)
            record["ok"] = True
            record["packages"] = packages
            if not dirs:
                record["note"] = "no package.json within depth 3"
    except subprocess.TimeoutExpired as error:
        record["ok"] = False
        record["error"] = f"timeout: {error.cmd[0] if error.cmd else ''}"
    except Exception as error:  # keep going; record the failure
        record["ok"] = False
        record["error"] = f"{type(error).__name__}: {error}"[:200]
    finally:
        shutil.rmtree(clone, ignore_errors=True)
    record["seconds"] = round(time.time() - t0, 2)
    with open(result_path + ".tmp", "w") as f:
        json.dump(record, f)
    os.replace(result_path + ".tmp", result_path)
    with log_lock:
        totals["done"] += 1
        totals["ok" if record.get("ok") else "failed"] += 1
        totals["bytes"] += record.get("bytes", 0)
        done = totals["done"]
    if done % 50 == 0:
        elapsed = time.time() - start
        log(json.dumps({"t": int(elapsed), **totals}))
    time.sleep(0.25)


log(json.dumps({"start": int(start), "repos": len(repos), "workers": workers}))
with ThreadPoolExecutor(max_workers=workers) as pool:
    list(pool.map(scan, repos))
log(json.dumps({"finished": int(time.time() - start), **totals}))
