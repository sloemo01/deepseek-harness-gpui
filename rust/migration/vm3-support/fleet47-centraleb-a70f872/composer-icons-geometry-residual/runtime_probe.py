#!/usr/bin/env python3
"""Non-stealing serialized runtime probe for fleet47 lane composer-icons-geometry-residual.
Spins on mkdir /tmp/dsh47-runtime-lock for up to 900s; if acquired, launches the exact
manifest binary dsh-gpui, captures screenshots, writes runtime-results.json, cleans up."""
import os, sys, json, time, subprocess, shutil, signal, hashlib
from datetime import datetime, timezone

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/composer-icons-geometry-residual"
LOCK = "/tmp/dsh47-runtime-lock"
BIN = "/Users/devin/dsh-fleet47-runtime/dsh-gpui"
WORK = "/tmp/dsh47-cig-runtime"
DEADLINE = time.time() + 900

def now():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%fZ")

result = {"lane": "composer-icons-geometry-residual", "probe_started": now(), "status": "pending"}
acquired = False
while time.time() < DEADLINE:
    try:
        os.mkdir(LOCK)
        with open(os.path.join(LOCK, "owner"), "w") as f:
            f.write(f"lane=composer-icons-geometry-residual\npid={os.getpid()}\nacquired={now()}\n")
        acquired = True
        break
    except FileExistsError:
        time.sleep(5)

if not acquired:
    result["status"] = "blocked-lock-never-free"
    result["probe_finished"] = now()
    with open(os.path.join(ART, "runtime-results.json"), "w") as f:
        json.dump(result, f, indent=2)
    sys.exit(0)

result["lock_acquired_at"] = now()
proc = None
try:
    if os.path.exists(WORK):
        shutil.rmtree(WORK)
    os.makedirs(WORK)
    result["binary_sha256_at_launch"] = hashlib.sha256(open(BIN, "rb").read()).hexdigest()
    result["launch_time"] = now()
    env = dict(os.environ)
    env["HOME"] = os.path.join(WORK, "home")
    os.makedirs(env["HOME"], exist_ok=True)
    proc = subprocess.Popen([BIN], stdout=open(os.path.join(WORK, "gpui.stdout"), "wb"),
                            stderr=open(os.path.join(WORK, "gpui.stderr"), "wb"), env=env)
    result["pid"] = proc.pid
    time.sleep(18)
    # screenshot the full screen via macOS screencapture
    shot = os.path.join(ART, "runtime-composer-screen.png")
    subprocess.run(["screencapture", "-x", shot], timeout=20)
    result["screenshot_time"] = now()
    if os.path.exists(shot):
        result["screenshot_sha256"] = hashlib.sha256(open(shot, "rb").read()).hexdigest()
    result["status"] = "captured"
except Exception as e:
    result["status"] = "error"
    result["error"] = str(e)
finally:
    if proc and proc.poll() is None:
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGTERM)
        except Exception:
            proc.kill()
        time.sleep(2)
        if proc.poll() is None:
            proc.kill()
    try:
        shutil.rmtree(LOCK)
    except Exception:
        pass
    result["probe_finished"] = now()
    result["lock_released"] = True
    with open(os.path.join(ART, "runtime-results.json"), "w") as f:
        json.dump(result, f, indent=2)
    shutil.rmtree(WORK, ignore_errors=True)
