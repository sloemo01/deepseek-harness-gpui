#!/usr/bin/env python3
"""Serialized fresh-runtime plugin install/activation persistence validation for fleet56.

Launches the exact candidate desktop Host twice in one private temporary profile:
first to install a zero-row local bundle with enabled=false and persist bundle/row
controls, then after relaunch to verify durable state. The final management-bundle
write is deliberately last because the defect it probes mutates the private profile.
"""
import base64
import hashlib
import json
import os
import select
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlparse

COMMIT = "71192adb8480ad4c6102f808a241edc620829e61"
ART = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/plugin-install-activate-residual")
BIN = Path("/Users/devin/dsh-fleet56-runtime/dsh")
MANIFEST = Path("/Users/devin/dsh-fleet56-runtime/build-manifest.json")
RUNTIME_REPO = "/Users/devin/dsh-central-baea"
BUNDLE_NAME = "@fleet56-validation/empty-bundle"


def utc():
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def logline(fp, obj):
    fp.write(json.dumps(obj, ensure_ascii=False) + "\n")
    fp.flush()


def request(url, endpoint, args, cookie, rpc_id, timeout=90):
    parsed = urlparse(url)
    conn = HTTPConnection(parsed.hostname, parsed.port, timeout=timeout)
    body = json.dumps({
        "type": "client-request",
        "rpcId": rpc_id,
        "method": endpoint,
        "payload": {"args": args},
    }, separators=(",", ":"))
    started = utc()
    conn.request("POST", f"/api/{endpoint}", body=body, headers={
        "content-type": "application/json",
        "cookie": cookie,
        "host": parsed.netloc,
    })
    response = conn.getresponse()
    data = response.read()
    finished = utc()
    out = {
        "endpoint": endpoint,
        "request_body": json.loads(body),
        "started_at": started,
        "finished_at": finished,
        "http_status": response.status,
        "http_reason": response.reason,
        "headers": dict(response.getheaders()),
        "body_text": data.decode("utf-8", "replace"),
    }
    try:
        out["body_json"] = json.loads(out["body_text"])
    except Exception as error:
        out["body_json_error"] = str(error)
    conn.close()
    return out


def response_value(exchange):
    body = exchange.get("body_json") or {}
    result = body.get("result") or {}
    if result.get("ok") is not True:
        return None
    return result.get("value")


class SpawnedChild:
    def __init__(self, pid):
        self.pid = pid
        self.returncode = None

    def poll(self):
        if self.returncode is not None:
            return self.returncode
        try:
            waited, status = os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError:
            return self.returncode
        if waited == 0:
            return None
        if os.WIFEXITED(status):
            self.returncode = os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status):
            self.returncode = 128 + os.WTERMSIG(status)
        else:
            self.returncode = status
        return self.returncode

    def wait(self, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            rc = self.poll()
            if rc is not None:
                return rc
            time.sleep(0.1)
        raise subprocess.TimeoutExpired(self.pid, timeout)


def kill_tree(pid):
    try:
        os.killpg(pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        return
    deadline = time.time() + 8
    while time.time() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.1)
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


class Host:
    def __init__(self, tag, project, workspace, home, evidence):
        self.tag = tag
        self.project = project
        self.workspace = workspace
        self.home = home
        self.evidence = evidence
        self.proc = None
        self.parent = None
        self.stdout = None
        self.stderr = None
        self.ready = None
        self.base_url = None
        self.cookie = None
        self.launch_at = None
        self.ready_at = None

    def start(self):
        self.stdout = open(self.project.parent / f"host-{self.tag}.stdout.log", "wb")
        self.stderr = open(self.project.parent / f"host-{self.tag}.stderr.log", "wb")
        parent, child = socket.socketpair()
        child_fd = child.fileno()
        self.launch_at = utc()
        argv = [str(BIN), "desktop-host", RUNTIME_REPO, str(self.project)]
        env = os.environ.copy()
        env["DSH_HOME"] = str(self.home)
        env["HOME"] = str(self.workspace.parent / "os-home")
        env["NPM_CONFIG_CACHE"] = str(self.workspace.parent / "npm-cache")
        env["PNPM_HOME"] = str(self.workspace.parent / "pnpm-home")
        env["RUST_LOG"] = env.get("RUST_LOG", "info")
        env["SSH_CONNECTION"] = "validation-no-browser-handoff"
        devnull = os.open(os.devnull, os.O_RDONLY)
        actions = [
            (os.POSIX_SPAWN_DUP2, devnull, 0),
            (os.POSIX_SPAWN_DUP2, self.stdout.fileno(), 1),
            (os.POSIX_SPAWN_DUP2, self.stderr.fileno(), 2),
            (os.POSIX_SPAWN_DUP2, child_fd, 3),
        ]
        previous = os.getcwd()
        try:
            os.chdir(self.workspace)
            pid = os.posix_spawn(str(BIN), argv, env, file_actions=actions, setsid=True)
        finally:
            os.chdir(previous)
            os.close(devnull)
        self.proc = SpawnedChild(pid)
        child.close()
        self.parent = parent
        logline(self.evidence, {"type": "launch", "tag": self.tag, "at": self.launch_at, "argv": argv, "pid": pid, "cwd": str(self.workspace), "home": str(self.home)})
        secret = base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip("=")
        self.cookie = f"dsh-desktop-session={secret}"
        buffer = b""

        def read_line(deadline):
            nonlocal buffer
            while b"\n" not in buffer:
                remaining = deadline - time.time()
                if remaining <= 0:
                    return None
                readable, _, _ = select.select([self.parent], [], [], min(5.0, remaining))
                if not readable:
                    continue
                chunk = self.parent.recv(65536)
                if not chunk:
                    return b"" if not buffer else None
                buffer += chunk
            line, buffer = buffer.split(b"\n", 1)
            return line + b"\n"

        deadline = time.time() + 90
        sent_auth = False
        events = []
        while time.time() < deadline and self.ready is None:
            line = read_line(deadline)
            if line is None:
                raise RuntimeError(f"host {self.tag} control channel timed out before ready; rc={self.proc.poll()}")
            if not line:
                raise RuntimeError(f"host {self.tag} control channel closed before ready; rc={self.proc.poll()}")
            try:
                event = json.loads(line)
            except Exception:
                event = {"malformed": line.decode("utf-8", "replace")}
            events.append(event)
            logline(self.evidence, {"type": "control_event", "tag": self.tag, "at": utc(), "event": event})
            if event.get("type") == "starting" and not sent_auth:
                self.parent.sendall(json.dumps({"type": "desktop-auth", "secret": secret}, separators=(",", ":")).encode() + b"\n")
                sent_auth = True
                logline(self.evidence, {"type": "sent_desktop_auth", "tag": self.tag, "at": utc(), "secret_redacted": True})
            elif event.get("type") == "ready":
                self.ready = event
            elif event.get("type") == "fatal":
                raise RuntimeError(f"host {self.tag} fatal: {event}")
        if self.ready is None:
            raise RuntimeError(f"host {self.tag} did not become ready")
        self.ready_at = utc()
        self.base_url = self.ready["url"].rstrip("/")
        logline(self.evidence, {"type": "ready", "tag": self.tag, "at": self.ready_at, "url": self.base_url})

    def rpc(self, endpoint, args, rpc_id, timeout=90):
        exchange = request(self.base_url, endpoint, args, self.cookie, f"{self.tag}-{rpc_id}", timeout)
        logline(self.evidence, {"type": "http_exchange", "tag": self.tag, "at": utc(), "exchange": exchange})
        return exchange

    def shutdown(self):
        rc = None
        try:
            if self.parent:
                self.parent.sendall(b'{"type":"shutdown"}\n')
                logline(self.evidence, {"type": "sent_shutdown", "tag": self.tag, "at": utc()})
            try:
                rc = self.proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                rc = None
        finally:
            if self.proc and self.proc.poll() is None:
                kill_tree(self.proc.pid)
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    pass
            if self.parent:
                try:
                    self.parent.close()
                except Exception:
                    pass
            if self.stdout:
                self.stdout.close()
            if self.stderr:
                self.stderr.close()
        logline(self.evidence, {"type": "process_exit", "tag": self.tag, "at": utc(), "returncode": rc})
        return rc


def read_json(path):
    try:
        return json.loads(path.read_text())
    except Exception as error:
        return {"read_error": str(error)}


def write_small(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, str):
        path.write_text(data[:256 * 1024], encoding="utf-8")
    else:
        path.write_text(json.dumps(data, indent=2, ensure_ascii=False)[:256 * 1024] + "\n", encoding="utf-8")


def bundle_row(bundles, name):
    if not isinstance(bundles, list):
        return None
    return next((row for row in bundles if isinstance(row, dict) and row.get("name") == name), None)


def plugin_row(plugins, suffix):
    if not isinstance(plugins, list):
        return None
    return next((row for row in plugins if isinstance(row, dict) and (row.get("entryId") == suffix or str(row.get("entryId", "")).endswith(":" + suffix))), None)


def manifest_bundles(project):
    package = read_json(project / "package.json")
    return (((package.get("dsh") or {}).get("profile") or {}).get("bundles"), package)


def main():
    ART.mkdir(parents=True, exist_ok=True)
    evidence = open(ART / "runtime-evidence.jsonl", "w", encoding="utf-8")
    started = utc()
    logline(evidence, {"type": "runtime_script_start", "at": started})

    manifest = json.loads(MANIFEST.read_text())
    actual_sha = sha256(BIN)
    st = BIN.stat()
    manifest_file = manifest.get("files", {}).get("dsh", {})
    repo_head = subprocess.check_output(["git", "-C", RUNTIME_REPO, "rev-parse", "HEAD"], text=True).strip()
    repo_dirty = bool(subprocess.check_output(["git", "-C", RUNTIME_REPO, "status", "--porcelain=v1"], text=True).strip())
    binary_facts = {
        "manifest_candidate_commit": manifest.get("candidate_commit"),
        "manifest_built_at": manifest.get("built_at"),
        "manifest_dsh_sha256": manifest_file.get("sha256"),
        "actual_sha256": actual_sha,
        "actual_size": st.st_size,
        "actual_mtime_epoch": st.st_mtime,
        "runtime_source_root": RUNTIME_REPO,
        "runtime_source_root_head": repo_head,
        "runtime_source_root_clean": not repo_dirty,
        "exact_manifest_match": manifest.get("candidate_commit") == COMMIT and manifest_file.get("sha256") == actual_sha and manifest_file.get("size") == st.st_size,
    }
    logline(evidence, {"type": "binary_facts", "at": utc(), **binary_facts})
    write_small(ART / "runtime-binary-verification.json", binary_facts)
    if not binary_facts["exact_manifest_match"] or repo_head != COMMIT or repo_dirty:
        raise SystemExit("refusing ambiguous/stale runtime")

    temp_root = Path(tempfile.mkdtemp(prefix="dsh55-plugin-runtime-", dir="/tmp"))
    project = temp_root / "project"
    workspace = temp_root / "workspace"
    home = temp_root / "home"
    fixture = temp_root / "fixture-bundle"
    for path in (project, workspace, home, fixture, temp_root / "os-home", temp_root / "npm-cache", temp_root / "pnpm-home"):
        path.mkdir(parents=True, exist_ok=True)
    (project / "package.json").write_text(json.dumps({
        "name": "dsh-profile-desktop",
        "private": True,
        "dependencies": {},
        "dsh": {"profile": {"bundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"]}},
    }, indent=2) + "\n")
    (project / "pnpm-workspace.yaml").write_text("packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n")
    (project / "cordis.patch.yml").write_text("# validation patch layer\n[]\n")
    (fixture / "package.json").write_text(json.dumps({
        "name": BUNDLE_NAME,
        "version": "0.0.1",
        "description": "fleet56 zero-row plugin activation persistence fixture",
        "main": "index.js",
        "dsh": {"bundle": {"patch": "./cordis.patch.yml"}},
    }, indent=2) + "\n")
    (fixture / "cordis.patch.yml").write_text("[]\n")
    (fixture / "index.js").write_text("// zero-row fixture; never loaded because the patch is empty\n")

    exchanges = {}
    hosts = []
    analysis = {"cases": {}, "files": {}}
    try:
        initial_package = (project / "package.json").read_text()
        initial_patch = (project / "cordis.patch.yml").read_text()
        analysis["files"]["initial_package_json"] = json.loads(initial_package)
        analysis["files"]["initial_cordis_patch"] = initial_patch

        host_a = Host("a", project, workspace, home, evidence)
        hosts.append(host_a)
        host_a.start()

        for key, endpoint, args in [
            ("initial_bundles", "pluginManager/listBundles", {}),
            ("initial_plugins", "pluginManager/listPlugins", {}),
            ("initial_registries", "pluginManager/registries", {}),
        ]:
            exchanges[key] = host_a.rpc(endpoint, args, key)
            write_small(ART / f"runtime-{key}.json", exchanges[key])

        inspect_args = {"spec": str(fixture), "options": {}}
        exchanges["inspect_fixture"] = host_a.rpc("pluginManager/inspect", inspect_args, "inspect-fixture")
        write_small(ART / "runtime-inspect-fixture.json", exchanges["inspect_fixture"])

        install_args = {"spec": str(fixture), "options": {"enabled": False, "saveExact": True, "requestId": "fleet56-install-disabled"}}
        exchanges["install_disabled"] = host_a.rpc("pluginManager/installBundle", install_args, "install-disabled", timeout=180)
        write_small(ART / "runtime-install-disabled.json", exchanges["install_disabled"])

        after_install_package_text = (project / "package.json").read_text()
        after_install_package = json.loads(after_install_package_text)
        selected_after_install, _ = manifest_bundles(project)
        analysis["files"]["after_install_package_json"] = after_install_package
        analysis["cases"]["install_enabled_false"] = {
            "result": response_value(exchanges["install_disabled"]),
            "oracle_expectation": "options.enabled=false must leave the new bundle unselected because service-run pnpm uses activateNewBundles:false",
            "bundle_selected_in_package_json": bool(selected_after_install and BUNDLE_NAME in selected_after_install),
            "selected_bundles": selected_after_install,
        }

        exchanges["bundles_after_install"] = host_a.rpc("pluginManager/listBundles", {}, "bundles-after-install")
        write_small(ART / "runtime-bundles-after-install.json", exchanges["bundles_after_install"])
        bundles_after_install = response_value(exchanges["bundles_after_install"])
        analysis["cases"]["bundle_after_install"] = bundle_row(bundles_after_install, BUNDLE_NAME)

        disable_args = {"name": BUNDLE_NAME, "enabled": False}
        exchanges["disable_fixture_bundle"] = host_a.rpc("pluginManager/setBundleEnabled", disable_args, "disable-fixture")
        write_small(ART / "runtime-disable-fixture-bundle.json", exchanges["disable_fixture_bundle"])
        after_disable_package = read_json(project / "package.json")
        selected_after_disable, _ = manifest_bundles(project)
        analysis["files"]["after_disable_package_json"] = after_disable_package
        analysis["cases"]["disable_fixture_bundle"] = {
            "result": response_value(exchanges["disable_fixture_bundle"]),
            "bundle_selected_in_package_json": bool(selected_after_disable and BUNDLE_NAME in selected_after_disable),
            "selected_bundles": selected_after_disable,
        }

        initial_plugins = response_value(exchanges["initial_plugins"])
        tool_row = plugin_row(initial_plugins, "tool-plugin-manager")
        analysis["cases"]["initial_tool_plugin_manager_row"] = tool_row
        if tool_row and tool_row.get("entryId"):
            exchanges["enable_tool_row"] = host_a.rpc("pluginManager/setPluginEnabled", {"id": tool_row["entryId"], "enabled": True}, "enable-tool-row")
        else:
            exchanges["enable_tool_row"] = {"skipped": "tool-plugin-manager row not found", "initial_plugins_type": type(initial_plugins).__name__}
        write_small(ART / "runtime-enable-tool-row.json", exchanges["enable_tool_row"])
        patch_after_enable = (project / "cordis.patch.yml").read_text()
        analysis["files"]["after_enable_tool_cordis_patch"] = patch_after_enable
        analysis["cases"]["enable_tool_row"] = {
            "target_row": tool_row,
            "result": response_value(exchanges["enable_tool_row"]) if isinstance(exchanges["enable_tool_row"], dict) else None,
            "patch_mentions_enabled_override": "tool-plugin-manager" in patch_after_enable and "disabled: false" in patch_after_enable,
        }

        rc_a = host_a.shutdown()
        analysis["cases"]["host_a_shutdown_returncode"] = rc_a

        host_b = Host("b", project, workspace, home, evidence)
        hosts.append(host_b)
        host_b.start()
        for key, endpoint, args in [
            ("relaunch_bundles", "pluginManager/listBundles", {}),
            ("relaunch_plugins", "pluginManager/listPlugins", {}),
        ]:
            exchanges[key] = host_b.rpc(endpoint, args, key)
            write_small(ART / f"runtime-{key}.json", exchanges[key])

        relaunch_bundles = response_value(exchanges["relaunch_bundles"])
        relaunch_plugins = response_value(exchanges["relaunch_plugins"])
        relaunch_bundle = bundle_row(relaunch_bundles, BUNDLE_NAME)
        relaunch_tool = plugin_row(relaunch_plugins, "tool-plugin-manager")
        selected_relaunch, relaunch_package = manifest_bundles(project)
        analysis["files"]["relaunch_package_json"] = relaunch_package
        analysis["files"]["relaunch_cordis_patch"] = (project / "cordis.patch.yml").read_text()
        analysis["cases"]["relaunch_persistence"] = {
            "fixture_bundle_row": relaunch_bundle,
            "fixture_selected_in_package_json": bool(selected_relaunch and BUNDLE_NAME in selected_relaunch),
            "fixture_enabled_after_relaunch": None if relaunch_bundle is None else relaunch_bundle.get("enabled"),
            "tool_plugin_manager_row": relaunch_tool,
            "tool_plugin_manager_enabled_after_relaunch": None if relaunch_tool is None else relaunch_tool.get("enabled"),
            "selected_bundles": selected_relaunch,
        }

        # Deliberately last: oracle must refuse this as management-required before persistence.
        before_management_package = (project / "package.json").read_text()
        exchanges["disable_management_bundle"] = host_b.rpc("pluginManager/setBundleEnabled", {"name": "@deepseek-ai/dsh-base", "enabled": False}, "disable-management")
        write_small(ART / "runtime-disable-management-bundle.json", exchanges["disable_management_bundle"])
        after_management_package = (project / "package.json").read_text()
        management_selected_after, management_package = manifest_bundles(project)
        analysis["files"]["after_management_package_json"] = management_package
        analysis["cases"]["management_bundle_protection"] = {
            "oracle_expectation": "setBundleEnabled(@deepseek-ai/dsh-base,false) must fail management-required before persistence because the bundle contains plugin-manager/hmr",
            "result": response_value(exchanges["disable_management_bundle"]),
            "package_json_changed": before_management_package != after_management_package,
            "base_still_selected": bool(management_selected_after and "@deepseek-ai/dsh-base" in management_selected_after),
            "selected_bundles": management_selected_after,
        }
        rc_b = host_b.shutdown()
        analysis["cases"]["host_b_shutdown_returncode"] = rc_b

        # Runtime verdicts are narrow and independent of the larger static defect matrix.
        install_case = analysis["cases"]["install_enabled_false"]
        persist_case = analysis["cases"]["relaunch_persistence"]
        management_case = analysis["cases"]["management_bundle_protection"]
        verdicts = {
            "install_enabled_false_left_unselected": install_case["bundle_selected_in_package_json"] is False,
            "disable_bundle_write_persisted_after_relaunch": persist_case["fixture_selected_in_package_json"] is False and persist_case["fixture_enabled_after_relaunch"] is False,
            "row_enable_write_persisted_after_relaunch": persist_case["tool_plugin_manager_enabled_after_relaunch"] is True,
            "management_bundle_write_refused": (management_case["result"] or {}).get("application") == "failed" and not management_case["package_json_changed"] and management_case["base_still_selected"] is True,
        }
        analysis["verdicts"] = verdicts
        analysis["runtime_overall"] = "pass" if all(verdicts.values()) else "fail"
        analysis["launch_times"] = {"host_a": host_a.launch_at, "host_b": host_b.launch_at}
        analysis["ready_times"] = {"host_a": host_a.ready_at, "host_b": host_b.ready_at}
        analysis["finished_at"] = utc()
        write_small(ART / "runtime-analysis.json", analysis)
        summary = {
            "status": analysis["runtime_overall"],
            "binary_facts": binary_facts,
            "launch_times": analysis["launch_times"],
            "ready_times": analysis["ready_times"],
            "screenshot_time": "",
            "verdicts": verdicts,
            "finished_at": analysis["finished_at"],
        }
        write_small(ART / "runtime-summary.json", summary)
        return 0 if analysis["runtime_overall"] == "pass" else 2
    finally:
        for host in hosts:
            if host.proc and host.proc.poll() is None:
                kill_tree(host.proc.pid)
        for name in ("host-a.stdout.log", "host-a.stderr.log", "host-b.stdout.log", "host-b.stderr.log"):
            src = temp_root / name
            if src.exists():
                data = src.read_bytes()[:512 * 1024]
                (ART / name).write_bytes(data)
        # Small persistent config documents are evidence; node_modules and payload caches are never copied.
        for rel, dest in [
            (project / "package.json", ART / "runtime-final-package.json"),
            (project / "cordis.patch.yml", ART / "runtime-final-cordis.patch.yml.txt"),
        ]:
            if rel.exists():
                dest.write_bytes(rel.read_bytes()[:128 * 1024])
        shutil.rmtree(temp_root, ignore_errors=True)
        evidence.close()


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:
        failure = {"status": "error", "error": repr(error), "at": utc()}
        write_small(ART / "runtime-summary.json", failure)
        raise
