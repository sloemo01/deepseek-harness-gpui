#!/usr/bin/env python3
"""Drive the fresh fleet dsh-gpui binary for right-sidebar panel evidence.

Mutable Harness/profile/workspace state stays in /tmp/dsh46-right-sidebar-panels-runtime and is
removed in finally. Only screenshots, small logs, and JSON action evidence remain in the
artifact directory.
"""
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import time
from datetime import datetime, timezone

OUT = pathlib.Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/right-sidebar-panels-residual")
TMP = pathlib.Path("/tmp/dsh46-right-sidebar-panels-runtime")
MANIFEST = pathlib.Path("/Users/devin/dsh-fleet46-runtime/build-manifest.json")
GUI = OUT / "driver/macgui.py"
ACTIONS = OUT / "logs/runtime-actions.jsonl"
SUMMARY = OUT / "runtime-summary.json"


def utc():
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open("a") as f:
        f.write(json.dumps({"utc": utc(), "action": action, **kw}, sort_keys=True) + "\n")


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def gui(*args):
    result = run(["python3", str(GUI), *map(str, args)])
    if result.returncode:
        raise RuntimeError(f"gui {args}: {result.stderr.strip()}")
    return result.stdout.strip()


def shot(name, pid=None):
    path = OUT / "screenshots" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    window_id = ""
    if pid is not None:
        found = run(["swift", str(OUT / "driver/find-window.swift"), str(pid)], timeout=10)
        window_id = (found.stdout.split("|") or [""])[0].strip()
    if window_id:
        subprocess.run(["/usr/sbin/screencapture", "-x", "-o", "-l" + window_id, str(path)], check=True)
    else:
        gui("shot", path)
    data = path.read_bytes()
    entry = {
        "file": f"screenshots/{name}",
        "sha256": hashlib.sha256(data).hexdigest(),
        "bytes": len(data),
        "window_id": window_id,
    }
    log("screenshot", **entry)
    return entry


def prepare_profile():
    project = TMP / "project"
    home = TMP / "home"
    workspace = TMP / "workspace"
    runtime = TMP / "runtime"
    for p in (project, workspace, TMP / "instance", runtime, home):
        p.mkdir(parents=True, exist_ok=True)
    # Prefer the fleet's already-materialized immutable payload cache by symlink.
    # This avoids another hundreds-of-MB lane-local copy while preserving the
    # real central-source legacy payload. If another lane has already cleaned it,
    # fall back to the minimal runtime probe shape that lets the native host boot.
    shared_payload = pathlib.Path("/Users/devin/.dsh/legacy-plugin-payload")
    cache_marker = shared_payload / "0f5eaf38d272ebca333f2f07/.dsh-payload-complete.json"
    use_shared_payload = cache_marker.exists()
    if use_shared_payload:
        payload_home = home / "legacy-plugin-payload"
        payload_home.mkdir(parents=True, exist_ok=True)
        # Symlink only immutable cache members. The materializer rewrites its small
        # script/config in outputParent on every boot, so symlinking the parent itself
        # would mutate another lane's directory; this layout keeps those writes local.
        os.symlink(
            shared_payload / "0f5eaf38d272ebca333f2f07",
            payload_home / "0f5eaf38d272ebca333f2f07",
        )
        if (shared_payload / ".build-tools").exists():
            os.symlink(shared_payload / ".build-tools", payload_home / ".build-tools")
    else:
        (runtime / "package.json").write_text(
            '{"name":"dsh-fleet46-right-sidebar-runtime-probe","private":true,"dependencies":{}}\n'
        )
    settings = project / "desktop-backend/settings.json"
    settings.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(OUT / "driver/seed-settings.json", settings)
    wid = "22222222-3333-4333-8444-666666666666"
    records = project / "desktop-backend/workspace/records"
    records.mkdir(parents=True, exist_ok=True)
    now = utc()
    (records / f"{wid}.json").write_text(json.dumps({
        "path": str(workspace.resolve()),
        "title": "right-sidebar-panels-isolated-workspace",
        "sessionIds": [],
        "createdAt": now,
        "updatedAt": now,
    }, indent=2))
    (project / "desktop-backend/workspace/global.json").write_text(json.dumps({
        "initialized": True,
        "defaultWorkspaceId": wid,
        "workspaceIds": [wid],
        "archivedSessionIds": [],
        "pinnedSessionIds": [],
    }, indent=2))
    return use_shared_payload


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    binary = pathlib.Path(manifest["binaries"]["dsh-gpui"].get("path", "/Users/devin/dsh-fleet46-runtime/dsh-gpui"))
    data = binary.read_bytes()
    sha = hashlib.sha256(data).hexdigest()
    expected = manifest["binaries"]["dsh-gpui"]
    ok = (
        manifest["candidate_commit"] == "31fa71b4669701467269b310d760e99e69779a77"
        and sha == expected["sha256"]
        and len(data) == expected["size"]
    )
    return manifest, binary, {"sha256": sha, "size_bytes": len(data), "verified": ok}


def cleanup_processes(root_pid):
    try:
        os.killpg(root_pid, signal.SIGTERM)
    except Exception:
        pass
    time.sleep(1.0)
    ps = run(["ps", "-axo", "pid=,args="]).stdout.splitlines()
    needle = str(TMP)
    for line in ps:
        parts = line.strip().split(None, 1)
        if len(parts) == 2 and needle in parts[1]:
            try:
                os.kill(int(parts[0]), signal.SIGKILL)
            except Exception:
                pass


def trim_log(path, keep=180_000):
    if path.exists() and path.stat().st_size > keep:
        data = path.read_bytes()[-keep:]
        path.write_bytes(b"[truncated to final bytes by validation lane]\n" + data)


def main():
    if ACTIONS.exists():
        ACTIONS.unlink()
    manifest, binary, verification = verify_binary()
    if not verification["verified"]:
        raise SystemExit("binary verification failed")
    use_shared_payload = prepare_profile()
    stdout_path = OUT / "logs/dsh-gpui.stdout.log"
    stderr_path = OUT / "logs/dsh-gpui.stderr.log"
    stdout = stdout_path.open("wb")
    stderr = stderr_path.open("wb")
    env = os.environ.copy()
    env.pop("DSH_DESKTOP_RUNTIME_DIR", None)
    if use_shared_payload:
        env.pop("DSH_RUNTIME_DIR", None)
    else:
        env["DSH_RUNTIME_DIR"] = str(TMP / "runtime")
    env.update({
        "DSH_HOME": str(TMP / "home"),
        "HOME": str(TMP / "home"),
        "DSH_DESKTOP_HOST": "/Users/devin/dsh-fleet46-runtime/dsh",
        "DSH_DESKTOP_INSTANCE_DIR": str(TMP / "instance"),
        "DSH_DESKTOP_PROJECT_DIR": str(TMP / "project"),
        "DSH_DESKTOP_USER_DATA_DIR": str(TMP / "user-data"),
    })
    launched_at = utc()
    proc = subprocess.Popen(
        [str(binary)],
        cwd=str((TMP / "workspace").resolve()),
        env=env,
        stdout=stdout,
        stderr=stderr,
        start_new_session=True,
    )
    screenshots = []
    ready = False
    summary = {
        "central_commit": manifest["central_commit"],
        "candidate_commit": manifest["candidate_commit"],
        "binary": str(binary),
        "binary_built_at": manifest["built_at"],
        "binary_verification": verification,
        "launched_at": launched_at,
        "pid": proc.pid,
        "shared_legacy_payload_cache": use_shared_payload,
        "runtime_probe": "central-source-with-shared-immutable-payload" if use_shared_payload else "minimal-native-runtime",
    }
    log("launch", pid=proc.pid, binary=str(binary), binary_built_at=manifest["built_at"])
    try:
        time.sleep(1.0)
        try:
            gui("activate", proc.pid)
            log("activate", pid=proc.pid)
        except Exception as exc:
            log("activate_error", error=str(exc))
        deadline = time.time() + 45
        while time.time() < deadline:
            text = stderr_path.read_text(errors="replace") if stderr_path.exists() else ""
            if "backend Ready" in text:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(0.4)
        summary["backend_ready"] = ready
        summary["backend_wait_ended_at"] = utc()
        log("backend_ready", ready=ready, exit=proc.poll())
        screenshots.append(shot("00-backend-ready-or-timeout.png", proc.pid))
        time.sleep(0.5)

        def key(code, *mods):
            log("key", code=code, mods=list(mods))
            gui("key", code, *mods)

        def click(x, y, name):
            log("click", name=name, x=round(x, 1), y=round(y, 1))
            gui("click", x, y)

        def metrics():
            raw = gui("metrics", proc.pid).strip().strip("()")
            vals = tuple(int(float(v.strip().strip("()"))) for v in raw.split(","))
            log("window_metrics", x=vals[0], y=vals[1], w=vals[2], h=vals[3])
            return vals

        # New blank session, then open the terminal/tools guide with Cmd-J.
        try:
            gui("activate", proc.pid)
            key(45, "command down")
            time.sleep(2.5)
            key(38, "command down")
            time.sleep(1.2)
            screenshots.append(shot("01-start-guide.png", proc.pid))
            x, y, w, h = metrics()
            # The shell chevron sits at the right end of the New-terminal card title row.
            click(x + w - 166, y + h * 0.522, "terminal-shell-chevron")
            time.sleep(1.5)
            screenshots.append(shot("02-shell-menu.png", proc.pid))
            # Choose the first shell row when discovery succeeded; if the menu is an error/empty
            # state this click is harmless and the screenshot remains the evidence.
            click(x + w - 166, y + h * 0.522 + 42, "first-shell-row")
            time.sleep(2.5)
            screenshots.append(shot("03-terminal-open.png", proc.pid))
            # Ctrl-Backquote is the oracle/Rust terminal.new shortcut; use it as a
            # fallback even if the shell-menu row click missed, then type into the
            # focused terminal surface.
            key(50, "control down")
            time.sleep(1.2)
            screenshots.append(shot("03b-terminal-shortcut.png", proc.pid))
            # Give a freshly created owner attachment time to become naturally writable;
            # fleet44 captured the read-only state almost immediately after creation.
            time.sleep(5.0)
            screenshots.append(shot("03c-terminal-after-owner-wait.png", proc.pid))
            x, y, w, h = metrics()
            click(x + 903, y + 62, "terminal-take-control")
            time.sleep(1.0)
            click(x + w - 300, y + 95, "terminal-screen-focus")
            time.sleep(0.2)
            log("type", text="echo RSP46_SHELL_OK")
            gui("type", "echo RSP46_SHELL_OK")
            key(36)
            time.sleep(1.2)
            screenshots.append(shot("04-shell-prompt-echo.png", proc.pid))
        except Exception as exc:
            summary["drive_error"] = str(exc)
            log("drive_error", error=str(exc))
        summary["screenshots"] = screenshots
    finally:
        log("finish_begin", pid=proc.pid)
        try:
            gui("activate", proc.pid)
            gui("key", 12, "command down")
        except Exception:
            pass
        time.sleep(2.0)
        if proc.poll() is None:
            cleanup_processes(proc.pid)
        try:
            stdout.close(); stderr.close()
        except Exception:
            pass
        trim_log(stderr_path)
        trim_log(stdout_path)
        shutil.rmtree(TMP, ignore_errors=True)
        summary["finished_at"] = utc()
        summary["process_exit"] = proc.poll()
        summary["runtime_state_removed"] = not TMP.exists()
        SUMMARY.write_text(json.dumps(summary, indent=2, sort_keys=True))
        log("finish", exit=proc.poll(), runtime_state_removed=not TMP.exists())
    print(json.dumps(summary, sort_keys=True))


if __name__ == "__main__":
    main()
