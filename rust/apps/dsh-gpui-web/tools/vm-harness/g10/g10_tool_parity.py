#!/usr/bin/env python3
"""Goal 10.4 real-application tool-parity driver.

The driver runs one scripted llm-replay turn in the TypeScript desktop Host and
in the packaged native app, captures final tools/result rows through the shared
g10 observer fixture, extracts the durable session logs, and invokes the
offline tool-parity comparator. It is harness code, not product code.
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[6]
TOOLS = Path(__file__).resolve().parent
COMPARATOR = REPO / "rust/apps/dsh-gpui-web/tools/tool-parity/tool-parity.mjs"
NODE = Path(os.environ.get("G10_NODE", "/Users/devin/.local/node24/bin/node"))
BASE = Path(os.environ.get("G10_BASE", "/Users/devin/dsh-test/g10-base"))
ORACLE_RT = Path(os.environ.get("G10_ORACLE_RUNTIME", "/Users/devin/dsh-test/oracle-runtime"))
OUT_ROOT = Path(os.environ.get("G10_OUT_ROOT", "/Users/devin/dsh-test/g10-tool-runs"))
WORKSPACE = Path(os.environ.get("G10_WORKSPACE", "/Users/devin/Documents/deepseek-harness/default-workspace"))
ZSTD = shutil.which("zstd") or "/opt/homebrew/bin/zstd"
PROMPT = "Run the scripted tool call."
CALL_ID = "call_00_G10"


def tool_entry(name, args):
    return {"kind": "chunks", "chunks": [
        {"type": "block-start", "index": 0, "blockType": "tool-call"},
        {"type": "block-end", "index": 0, "block": {
            "type": "tool-call", "id": CALL_ID, "name": name,
            "arguments": json.dumps(args, separators=(",", ":")),
        }},
        {"type": "usage", "usage": {"inputTokens": 1, "outputTokens": 1}},
        {"type": "finish", "reason": {"kind": "tool-calls"}},
    ]}


def text_entry(text):
    return {"kind": "chunks", "chunks": [
        {"type": "block-start", "index": 0, "blockType": "text"},
        {"type": "block-end", "index": 0, "block": {"type": "text", "text": text}},
        {"type": "usage", "usage": {"inputTokens": 1, "outputTokens": 1}},
        {"type": "finish", "reason": {"kind": "stop"}},
    ]}


SCENARIOS = {
    "bash.success": {
        "tool": "bash",
        "args": {"command": "printf 'G10_BASH_OK\\n'", "description": "Emit the parity marker"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
    },
    "read.success": {
        "tool": "read",
        "args": {"file_path": str(WORKSPACE / "g10-parity-input.txt"), "offset": 1, "limit": 3},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "workspaceFile": "alpha\nbeta\ngamma\n",
    },
    "read.error": {
        "tool": "read",
        "args": {"file_path": str(WORKSPACE / "g10-missing-file.txt")},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
    },
    "todo_write.success": {
        "tool": "todo_write",
        "args": {"todos": [
            {"content": "First parity task", "status": "completed"},
            {"content": "Second parity task", "status": "in_progress"},
            {"content": "Third parity task", "status": "pending"},
        ]},
        "events": ["tool/call", "tool/result", "todo/write"],
    },
    "g9_good_echo.success": {
        "tool": "g9_good_echo",
        "args": {"text": "parity probe"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
    },
    "g10_meta_echo.presentationMeta": {
        "tool": "g10_meta_echo",
        "args": {"text": "meta probe"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
    },
    "g10_deferred_echo.success": {
        "tool": "g10_deferred_echo",
        "args": {"text": "deferred probe"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
    },
    "market_hello.success": {
        "tool": "hello",
        "args": {"name": "Parity"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "marketSpec": "github:potterhe/dsh-helloworld",
    },
    "market_approval_hello.allow": {
        "tool": "approval_hello",
        "args": {"name": "Parity"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "marketSpec": "github:potterhe/dsh-helloworld",
        "permissionMode": "workspace-write",
        "approval": "allow",
        "waitMs": 10000,
    },
    "market_approval_hello.deny": {
        "tool": "approval_hello",
        "args": {"name": "Parity"},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "marketSpec": "github:potterhe/dsh-helloworld",
        "permissionMode": "workspace-write",
        "approval": "deny",
        "waitMs": 10000,
    },
    "bash.approval.allow": {
        "tool": "bash",
        "args": {"command": "printf 'G10_APPROVAL_OK\\n' > /Users/devin/g10-approval-probe", "description": "Write outside the workspace", "sandbox_permissions": "danger-full-access", "justification": "The parity probe must write outside the workspace once."},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "permissionMode": "workspace-write",
        "approval": "allow",
        "waitMs": 10000,
    },
    "bash.approval.deny": {
        "tool": "bash",
        "args": {"command": "printf 'G10_APPROVAL_OK\\n' > /Users/devin/g10-approval-probe", "description": "Write outside the workspace", "sandbox_permissions": "danger-full-access", "justification": "The parity probe must write outside the workspace once."},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "permissionMode": "workspace-write",
        "approval": "deny",
        "waitMs": 10000,
    },
    "bash.timeout": {
        "tool": "bash",
        "args": {"command": "sleep 2; printf 'G10_TIMEOUT_SHOULD_NOT_PRINT\\n'", "description": "Exceed the test timeout", "timeoutMs": 500},
        "events": ["tool/call", "approval/asked", "approval/decided", "tool/result"],
        "waitMs": 13000,
    },
}


def sh(cmd, **kw):
    return subprocess.run(cmd, check=True, text=True, **kw)


def install_market(home, spec):
    profile = home / "profile/home/profiles/desktop"
    package_path = profile / "package.json"
    before = set(json.loads(package_path.read_text()).get("dependencies", {}))
    env = dict(os.environ)
    env.update({"HOME": str(home / "profile"), "DSH_HOME": str(home / "profile/home")})
    result = subprocess.run([
        "pnpm", "add", "--ignore-scripts", "--store-dir", "/Users/devin/dsh-test/g10-store",
        "--config.fetch-retries=1", spec,
    ], cwd=profile, env=env, capture_output=True, text=True, timeout=420)
    if result.returncode != 0:
        raise RuntimeError(f"market install failed for {spec}: {(result.stderr or result.stdout)[-500:]}")
    package = json.loads(package_path.read_text())
    added = [name for name in package.get("dependencies", {}) if name not in before]
    bundles = package.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
    for name in added:
        try:
            meta = json.loads((profile / "node_modules" / name / "package.json").read_text())
        except Exception:
            continue
        if isinstance(meta.get("dsh"), dict) and meta["dsh"].get("bundle") is not None and name not in bundles:
            bundles.append(name)
    package_path.write_text(json.dumps(package, indent=2) + "\n")


def copy_base(dest):
    if dest.exists():
        shutil.rmtree(dest, ignore_errors=True)
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.mkdir(parents=True, exist_ok=True)
    # DSH.app is read-only packaged input. A logical symlink keeps the launch
    # script's per-scenario profile root while avoiding another 1.8 GiB copy.
    (dest / "DSH.app").symlink_to(BASE / "DSH.app")
    result = subprocess.run(["cp", "-cR", str(BASE / "profile"), str(dest / "profile")], capture_output=True, text=True)
    if result.returncode != 0:
        shutil.rmtree(dest / "profile", ignore_errors=True)
        shutil.copytree(BASE / "profile", dest / "profile", symlinks=True)


def write_replay(home, scenario):
    replay_dir = home / "replay"
    replay_dir.mkdir(parents=True, exist_ok=True)
    override = replay_dir / "override.json"
    entries = [tool_entry(scenario["tool"], scenario["args"]), text_entry("DONE"), text_entry("TITLE")]
    override.write_text(json.dumps(entries, separators=(",", ":")))
    patch = home / "profile/home/profiles/desktop/cordis.patch.yml"
    text = patch.read_text()
    text = re.sub(r"overrideFile:.*", f"overrideFile: {override}", text)
    if scenario.get("patch") and scenario["patch"] not in text:
        text += scenario["patch"]
    patch.write_text(text)


def native_replay_file(home, scenario):
    wait_ms = scenario.get("waitMs", 9000)
    steps = [
        {"size": [1440, 900]},
        {"wait": 9000},
        {"click": [700, 444]},
        {"wait": 300},
        {"type": PROMPT},
        {"wait": 400},
        {"key": "enter"},
        {"wait": 1500},
        # Enter is occasionally swallowed when boot work settles mid-submission;
        # clicking the send button afterwards is a no-op on an empty composer.
        {"click": [1221, 511]},
    ]
    steps.append({"wait": wait_ms})
    # The native composer can finish the backend turn without leaving the home
    # surface during scripted startup submission; select the created row before
    # comparing the visible transcript.
    steps.extend([
        {"click": [149, 435]},
        {"wait": 1200},
    ])
    if scenario.get("approval") in ("allow", "deny"):
        steps.extend([
            {"shot": "approval"},
            {"click": [1015, 855] if scenario["approval"] == "allow" else [918, 855]},
            {"wait": 3500},
        ])
    steps.extend([
        {"click": [350, 195]},
        {"wait": 700},
        {"shot": "after"},
        {"wait": 500},
    ])
    path = home / "native-replay.json"
    path.write_text(json.dumps(steps, separators=(",", ":")))
    return path


def answer_native_approval(home, approval):
    deadline = time.time() + 35
    url = None
    log_path = home / "profile/dsh-native.log"
    while time.time() < deadline and url is None:
        try:
            match = re.search(r"dsh web: (http://\S+)", log_path.read_text(errors="replace"))
            if match:
                url = match.group(1)
        except FileNotFoundError:
            pass
        if url is None:
            time.sleep(0.25)
    status_path = home / "native-approval.status.json"
    if url is None:
        status_path.write_text(json.dumps({"error": "native web URL not found"}))
        return
    result = subprocess.run([
        str(NODE), str(TOOLS / "answer-native-approval.mjs"), url, approval, str(status_path),
    ], capture_output=True, text=True, timeout=45)
    (home / "native-approval.stdout").write_text(result.stdout)
    (home / "native-approval.stderr").write_text(re.sub(r"token=\S+", "token=<redacted>", result.stderr))


def start_native(home, scenario):
    frames = home / "frames"
    frames.mkdir(exist_ok=True)
    replay = native_replay_file(home, scenario)
    env = os.environ.copy()
    env.update({
        "DSH_PERMISSION_MODE": scenario.get("permissionMode", "danger-full-access"),
        "G10_OUT": str(home / "observe.json"),
        "G10_RESULTS": str(home / "results.raw.jsonl"),
        "DSH_NATIVE_REPLAY": str(replay),
        "DSH_NATIVE_FRAME_DIR": str(frames),
        "DSH_NATIVE_TREE": str(home / "tree.json"),
    })
    out = open(home / "launch.out", "w")
    err = open(home / "launch.err", "w")
    proc = subprocess.Popen([str(home / "DSH.app/Contents/MacOS/launch")], stdout=out, stderr=err, env=env, start_new_session=True)
    answerer = None
    if scenario.get("approval"):
        answerer = threading.Thread(
            target=answer_native_approval,
            args=(home, scenario["approval"]),
            name="native-approval",
            daemon=True,
        )
        answerer.start()
    deadline = time.time() + 55
    frame = frames / "after.png"
    def final_frame():
        matches = sorted(frames.glob("*-after.png"))
        return matches[-1] if matches else None
    while time.time() < deadline and final_frame() is None:
        if proc.poll() is not None:
            break
        time.sleep(0.25)
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
    if answerer is not None:
        answerer.join(timeout=5)
    out.close(); err.close()
    approval_status = home / "native-approval.status.json"
    captured = final_frame()
    return {"frameExists": captured is not None, "frame": str(captured) if captured else None, "returncode": proc.poll(), "approvalStatus": json.loads(approval_status.read_text()) if approval_status.exists() else None}


def wait_ready(log_path, proc, timeout=45):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            if "[harness] ready" in log_path.read_text(errors="replace"):
                return True
        except FileNotFoundError:
            pass
        if proc.poll() is not None:
            return False
        time.sleep(0.25)
    return False


def start_oracle(home):
    profile = home / "profile/home/profiles/desktop"
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home / "profile"),
        "DSH_HOME": str(home / "profile/home"),
        "LANG": "en_US.UTF-8",
        "DSH_PERMISSION_MODE": scenario.get("permissionMode", "danger-full-access"),
        "G10_OUT": str(home / "observe.json"),
        "G10_RESULTS": str(home / "results.raw.jsonl"),
    }
    out = open(home / "oracle.log", "w")
    err = open(home / "oracle.err", "w")
    proc = subprocess.Popen([
        str(NODE), str(TOOLS / "oracle_desktop_host_secret.mjs"), str(ORACLE_RT), str(profile), "50",
    ], stdout=out, stderr=err, env=env, start_new_session=True)
    ready = wait_ready(home / "oracle.log", proc)
    drive = {"ok": False}
    if ready:
        result = subprocess.run([
            str(NODE), str(TOOLS / "drive-desktop-host.mjs"), str(home / "oracle.log"), str(profile), str(WORKSPACE), str(home / "drive.json"),
        ], capture_output=True, text=True, timeout=45)
        (home / "drive.stdout").write_text(result.stdout)
        (home / "drive.stderr").write_text(re.sub(r"token=\S+", "token=<redacted>", result.stderr))
        drive = {"ok": result.returncode == 0, "returncode": result.returncode, "stdout": result.stdout.strip()}
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
    out.close(); err.close()
    time.sleep(0.5)
    return {"ready": ready, "drive": drive, "returncode": proc.poll()}


def start_oracle_browser(home, scenario):
    profile = home / "profile/home/profiles/desktop"
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home / "profile"),
        "DSH_HOME": str(home / "profile/home"),
        "LANG": "en_US.UTF-8",
        "DSH_PERMISSION_MODE": scenario.get("permissionMode", "danger-full-access"),
        "G10_OUT": str(home / "observe.json"),
        "G10_RESULTS": str(home / "results.raw.jsonl"),
    }
    out = open(home / "oracle.log", "w")
    err = open(home / "oracle.err", "w")
    proc = subprocess.Popen([
        str(NODE), str(TOOLS / "oracle_desktop_host_secret.mjs"), str(ORACLE_RT), str(profile), "50",
    ], stdout=out, stderr=err, env=env, start_new_session=True)
    ready = wait_ready(home / "oracle.log", proc)
    drive = {"ok": False}
    if ready:
        text = (home / "oracle.log").read_text(errors="replace")
        match = re.search(r"dsh web: (http://\S+)", text)
        if match:
            result = subprocess.run([
                str(NODE), str(TOOLS / "drive-oracle-client.mjs"), match.group(1), PROMPT,
                str(scenario.get("waitMs", 9000)), str(home / "oracle-client.png"), str(home / "oracle-probe.json"),
                scenario.get("approval", "none"),
            ], capture_output=True, text=True, timeout=scenario.get("waitMs", 9000) / 1000 + 45)
            (home / "drive.stdout").write_text(result.stdout)
            (home / "drive.stderr").write_text(re.sub(r"token=\S+", "token=<redacted>", result.stderr))
            status_path = home / "oracle-client.png.status.json"
            status = json.loads(status_path.read_text()) if status_path.exists() else {}
            drive = {"ok": result.returncode == 0 and status.get("promptSent") is True, "returncode": result.returncode, "status": status}
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
    out.close(); err.close()
    time.sleep(0.5)
    return {"ready": ready, "drive": drive, "returncode": proc.poll()}


def find_session(home, side):
    root = home / ("profile-web/web-backend/sessions" if side == "native" else "profile/home/sessions")
    if not root.exists():
        return None
    files = sorted(root.glob("**/session.v*.jsonl*"), key=lambda p: p.stat().st_mtime)
    return files[-1] if files else None


def write_capture(out_home, run_home, side, session):
    raw = run_home / "results.raw.jsonl"
    capture = out_home / f"{side}.capture.jsonl"
    rows = [{
        "schema": "dsh.tool-parity.capture/v1", "runtime": side,
        "capturedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "home": str(run_home / "profile/home"), "workspace": str(WORKSPACE),
        "session": str(session or ""),
    }]
    if raw.exists():
        for line in raw.read_text(errors="replace").splitlines():
            if not line.strip():
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                continue
            if row.get("schema") == "dsh.tool-parity.result/v1" and row.get("callId") == CALL_ID:
                rows.append({"schema": "dsh.tool-parity.result/v1", "callId": row["callId"], "result": row.get("result")})
    capture.write_text("".join(json.dumps(row, separators=(",", ":")) + "\n" for row in rows))
    return capture


def scenario_jsonl(home, scenario_id, scenario):
    args = json.dumps(scenario["args"], separators=(",", ":"))
    doc = {
        "schema": "dsh.tool-parity.scenario/v1",
        "id": scenario_id,
        "setup": {"target": "real-agent-loop llm-replay", "tool": scenario["tool"]},
        "batch": {"log": {"turn": 1, "step": 1}, "calls": [{"callId": CALL_ID, "name": scenario["tool"], "arguments": args}]},
        "compare": {
            "results": True,
            "batch": False,
            "durableEvents": {"enabled": True, "types": scenario["events"], "strictOrder": True, "onlyScenarioCallIds": True},
            "normalization": {
                "ids": ["$.durableEvents[*].data.message.id", "$.durableEvents[*].data.id"],
                "rules": [
                    {"kind": "timestamps", "paths": ["$.durableEvents[*].time"], "replacement": "<time>"},
                    {"kind": "regex", "paths": ["$.results[*].result.value.jobId", "$.results[*].result.content[*].text", "$.durableEvents[*].data.message.content[*].text"], "pattern": "bash-[0-9a-f]{16}", "replacement": "<job-id>"},
                ],
                "seqs": ["$.durableEvents[*].seq", "$.durableEvents[*].sourceEventSeqs[*]"],
            },
        },
    }
    path = home / "scenario.jsonl"
    path.write_text(json.dumps(doc, separators=(",", ":")) + "\n")
    return path


def compare(home, scenario_id, scenario, oracle_capture, native_capture, oracle_session, native_session):
    scenario_path = scenario_jsonl(home, scenario_id, scenario)
    report = home / "report.json"
    cmd = [
        str(NODE), str(COMPARATOR), "compare", "--scenario", str(scenario_path), "--scenario-id", scenario_id,
        "--oracle", str(oracle_capture), "--native", str(native_capture),
        "--format", "json", "--output", str(report),
    ]
    if oracle_session:
        cmd += ["--oracle-session", str(oracle_session)]
    if native_session:
        cmd += ["--native-session", str(native_session)]
    result = subprocess.run(cmd, capture_output=True, text=True)
    (home / "compare.stdout").write_text(result.stdout)
    (home / "compare.stderr").write_text(result.stderr)
    if report.exists():
        try:
            return json.loads(report.read_text())
        except json.JSONDecodeError:
            pass
    return {"scenarioId": scenario_id, "status": "harness-error", "inputErrors": ["comparator did not write a report"], "compareExit": result.returncode, "compareStderr": result.stderr[-1000:]}


def durable_summary(session):
    if session is None:
        return {"exists": False}
    try:
        raw = subprocess.check_output([ZSTD, "-dc", str(session)], stderr=subprocess.DEVNULL) if str(session).endswith(".zstd") else session.read_bytes()
        events = [json.loads(line) for line in raw.decode().splitlines() if line.strip()]
        types = {}
        for event in events:
            types[event.get("type", "?")] = types.get(event.get("type", "?"), 0) + 1
        turn_end = next((event for event in reversed(events) if event.get("type") == "turn/end"), None)
        retries = sum(count for name, count in types.items() if name.startswith("llm/retry"))
        return {"exists": True, "path": str(session), "types": types, "turnEnd": turn_end, "retries": retries}
    except Exception as error:
        return {"exists": True, "path": str(session), "error": str(error)}


def run_scenario(scenario_id, keep=False):
    scenario = SCENARIOS[scenario_id]
    home = OUT_ROOT / scenario_id
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir(parents=True, exist_ok=True)
    oracle_home = home / "oracle"
    native_home = home / "native"
    copy_base(oracle_home)
    copy_base(native_home)
    if scenario.get("marketSpec"):
        install_market(oracle_home, scenario["marketSpec"])
        install_market(native_home, scenario["marketSpec"])
    if scenario.get("workspaceFile"):
        WORKSPACE.mkdir(parents=True, exist_ok=True)
        (WORKSPACE / "g10-parity-input.txt").write_text(scenario["workspaceFile"])
    write_replay(oracle_home, scenario)
    write_replay(native_home, scenario)
    results = {}
    threads = [
        threading.Thread(target=lambda: results.__setitem__("oracle", start_oracle_browser(oracle_home, scenario)), name="oracle"),
        threading.Thread(target=lambda: results.__setitem__("native", start_native(native_home, scenario)), name="native"),
    ]
    for thread in threads: thread.start()
    for thread in threads: thread.join(timeout=90)
    oracle_session = find_session(oracle_home, "oracle")
    native_session = find_session(native_home, "native")
    oracle_capture = write_capture(home, oracle_home, "oracle", oracle_session)
    native_capture = write_capture(home, native_home, "native", native_session)
    report = compare(home, scenario_id, scenario, oracle_capture, native_capture, oracle_session, native_session)
    summary = {
        "scenario": scenario_id,
        "status": report.get("status"),
        "diffCount": report.get("diffCount"),
        "inputErrors": report.get("inputErrors"),
        "oracleRun": results.get("oracle"),
        "nativeRun": results.get("native"),
        "oracleDurable": durable_summary(oracle_session),
        "nativeDurable": durable_summary(native_session),
        "artifacts": str(home),
    }
    (home / "summary.json").write_text(json.dumps(summary, indent=2))
    if not keep:
        # Keep evidence by default during goal-10 development; this branch is
        # intentionally small because packaged proof requires artifacts.
        pass
    return summary


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("scenarios", nargs="*")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if args.list:
        print("\n".join(SCENARIOS))
        return 0
    summaries = []
    for scenario_id in args.scenarios or list(SCENARIOS):
        print(f"[g10] {scenario_id}", flush=True)
        try:
            summary = run_scenario(scenario_id)
        except Exception as error:
            summary = {"scenario": scenario_id, "status": "harness-error", "inputErrors": [str(error)]}
        summaries.append(summary)
        print(json.dumps({"scenario": summary["scenario"], "status": summary.get("status"), "diffCount": summary.get("diffCount"), "inputErrors": summary.get("inputErrors")}, separators=(",", ":")), flush=True)
    OUT_ROOT.mkdir(parents=True, exist_ok=True)
    (OUT_ROOT / "summary.json").write_text(json.dumps(summaries, indent=2))
    return 0 if all(item.get("status") == "pass" for item in summaries) else 1


if __name__ == "__main__":
    raise SystemExit(main())
