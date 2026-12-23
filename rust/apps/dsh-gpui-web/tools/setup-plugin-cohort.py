#!/usr/bin/env python3
"""Prepare an isolated frozen store using the desktop Host's plugin manager."""

import argparse
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import shutil
import signal
import socket
from threading import Thread
from urllib.parse import urlsplit
from uuid import uuid4


REPO = Path(__file__).resolve().parents[4]
MARKET = (
    ("dsh-our-free-model", "3.0.0", "https://github.com/ebony-vinyl/dsh-our-free-model",
     "04976f4ca43f419f740f2da75305075c494c531f"),
    ("huashu-design", "3.5.0", "https://github.com/alchaincyf/huashu-design",
     "40db3790f842e0cba5898127e7f5b18c558b31aa"),
)
CONTROL = ("@fixture/live-client", "0.0.1")
ACTIVATIONS = {
    "dsh-our-free-model": ("our-free-model", "dsh-our-free-model"),
    "huashu-design": ("huashu-design-skill", "@deepseek-ai/dsh-skill-filesystem"),
    CONTROL[0]: ("fixture-live-client", CONTROL[0]),
}
HUASHU_OVERLAY = """
- id: huashu-design-skill
  config:
    bundledSkillDir: !!js process.getBuiltinModule('node:path').join(process.env.DSH_HOME, 'profiles/desktop/node_modules')
"""


@contextmanager
def market_index():
    body = json.dumps({"format": 1, "title": "Launch benchmark cohort", "plugins": [
        {"name": name, "versions": [{"version": version, "publishTimestamp": 1790000000,
          "source": {"type": "git", "url": url, "commit": commit}}]}
        for name, version, url, commit in MARKET
    ]}).encode()

    class IndexHandler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/index.json":
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), IndexHandler) as server:
        worker = Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/index.json"
        finally:
            server.shutdown()
            worker.join()


@contextmanager
def desktop_host(binary, store, state, log):
    home = store / "home"
    profile = home / "profiles/desktop"
    env = {
        key: os.environ[key] for key in ("PATH", "TMPDIR", "LANG", "LC_ALL")
        if key in os.environ
    } | {
        "HOME": str(home),
        "DSH_HOME": str(home),
        "DSH_WEB_STATE_DIR": str(state),
        "DSH_TELEMETRY_DISABLED": "1",
        "RUST_LOG": "warn",
        "GIT_TERMINAL_PROMPT": "0",
    }
    secret = secrets.token_urlsafe(32)
    parent, child = socket.socketpair()
    try:
        args = [str(binary), "desktop-host", str(REPO), str(profile)]
        actions = [
            (os.POSIX_SPAWN_DUP2, child.fileno(), 3),
            (os.POSIX_SPAWN_OPEN, 1, os.devnull, os.O_WRONLY, 0),
            (os.POSIX_SPAWN_OPEN, 2, str(log), os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600),
        ]
        pid = os.posix_spawn(str(binary), args, env, file_actions=actions, setpgroup=0)
        child.close()
        parent.settimeout(180)
        try:
            parent.sendall(json.dumps({"type": "desktop-auth", "secret": secret}).encode() + b"\n")
            with parent.makefile("rb") as events:
                for line in events:
                    event = json.loads(line)
                    if event["type"] == "fatal":
                        raise RuntimeError(f"desktop Host reported a boot failure; see {log}")
                    if event["type"] == "ready":
                        break
                else:
                    raise RuntimeError(f"desktop Host stopped before ready; see {log}")
            endpoint = urlsplit(event["url"])
            if endpoint.scheme != "http" or endpoint.hostname != "127.0.0.1":
                raise RuntimeError("desktop Host did not report an HTTP loopback address")

            def rpc(method, args):
                conn = HTTPConnection(endpoint.hostname, endpoint.port, timeout=300)
                try:
                    conn.request("POST", f"/api/{method}", json.dumps({
                        "type": "client-request", "rpcId": str(uuid4()),
                        "method": method, "payload": {"args": args},
                    }), {"Content-Type": "application/json", "Cookie": f"dsh-desktop-session={secret}"})
                    response = conn.getresponse()
                    if response.status != 200:
                        raise RuntimeError(f"{method}: HTTP {response.status}")
                    result = json.load(response)["result"]
                    if not result["ok"]:
                        error = result.get("error", {})
                        raise RuntimeError(f"{method}: {error.get('code')} {error.get('message')}")
                    return result.get("value")
                finally:
                    conn.close()

            yield rpc
        finally:
            try:
                os.killpg(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            os.waitpid(pid, 0)
    finally:
        parent.close()
        child.close()


def install(rpc, name, version, spec, registry=None):
    result = rpc("pluginManager/installBundle", {
        "spec": spec,
        "options": {"enabled": True, "requestId": str(uuid4()), "registry": registry},
    })
    application = result["application"]
    print(f"{name}: {application} (expected package version {version})", flush=True)
    if application not in ("applied", "restart-required"):
        package = result.get("packageResult") or {}
        raise RuntimeError(f"{name}: {application}; package result {package.get('kind')}, "
                           f"failedAt {result.get('failedAt')}")


def stage_desktop_profile(store, staging, targets):
    profile = store / "home/profiles/desktop"
    desktop_manifest = profile / "package.json"
    manifest = json.loads(desktop_manifest.read_text())
    installed = json.loads((staging / "package.json").read_text())
    modules = profile / "node_modules"
    bundles = manifest["dsh"]["profile"]["bundles"]
    dependencies = manifest.setdefault("dependencies", {})
    for name, (version, _) in targets.items():
        package = json.loads((staging / "node_modules" / name / "package.json").read_text())
        if (name in bundles or name in dependencies or package["version"] != version
                or name not in installed["dsh"]["profile"]["bundles"]):
            raise RuntimeError(f"{name}: cannot stage the expected new, enabled package")
        bundles.append(name)
        dependencies[name] = installed["dependencies"][name]
    for entry in sorted((staging / "node_modules").iterdir()):
        if entry.name.startswith("."):
            continue
        destination = modules / entry.name
        if destination.exists() or destination.is_symlink():
            raise RuntimeError(f"cannot stage {entry.name}: would overwrite a frozen dependency")
        shutil.copytree(entry, destination, symlinks=True)
    desktop_manifest.write_text(json.dumps(manifest, indent=2) + "\n")
    with (profile / "cordis.patch.yml").open("a") as patch:
        patch.write(HUASHU_OVERLAY)


def verify_desktop_profile(binary, store, targets, log):
    state = store / "verify-state"
    shutil.copytree(store / "web-backend", state, symlinks=True)
    with desktop_host(binary, store, state, log):
        boot = log.read_text()
        for name, (entry, module) in ACTIVATIONS.items():
            legacy_activation = f"plugin {entry} ({module}) has no native implementation; running legacy module"
            if (f'skipping profile bundle "{name}"' in boot
                    or any(line.strip().startswith(f"{entry} (") or f" {entry}: " in line
                           for line in boot.splitlines())
                    or legacy_activation not in boot):
                raise RuntimeError(f"{name}: could not verify activation after restart; see {log}")
            version, _ = targets[name]
            print(f"{name}@{version}: installed and enabled after restart", flush=True)
    shutil.rmtree(state)


def setup(args):
    store = args.output.resolve()
    root = args.fixture_store.resolve()
    store.mkdir(mode=0o700)
    for directory in ("home", "web-backend"):
        shutil.copytree(root / directory, store / directory, symlinks=True,
                        ignore=shutil.ignore_patterns(".credentials.yaml"))
    shutil.copy2(root / "NOW", store / "NOW")
    binary = args.host.resolve(strict=True)
    targets = {}
    state = store / "setup-state"
    (state / "profile").mkdir(parents=True)
    (state / "profile/package.json").write_text(json.dumps({"dsh": {"profile": {"bundles": [
        "@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app", "@deepseek-ai/dsh-experimental-plugin-market-bundle",
    ]}}}))
    fixture = REPO / "apps/web/tests/fixtures/plugins/fixture-live-client"
    with market_index() as index, desktop_host(binary, store, state, store / "install.log") as rpc:
        rpc("pluginMarket/setIndexes", {"urls": [index]})
        page = rpc("pluginMarket/search", {
            "url": index, "query": {"sort": {"kind": "index"}, "offset": 0, "limit": 10},
        })
        entries = {entry["name"]: entry for entry in page["entries"]}
        for name, version, url, commit in MARKET:
            target = entries[name]["versions"][0]["install"]
            expected = f"git+{url}.git#{commit}"
            if target["spec"] != expected:
                raise RuntimeError(f"{name}: marketplace returned an unexpected install spec")
            install(rpc, name, version, expected, target.get("registry"))
            targets[name] = (version, expected)
        spec = f"file:{fixture}"
        install(rpc, *CONTROL, spec)
        targets[CONTROL[0]] = (CONTROL[1], spec)
    stage_desktop_profile(store, state / "profile", targets)
    verify_desktop_profile(binary, store, targets, store / "verify.log")
    shutil.rmtree(state)
    payload = store / "home/legacy-plugin-payload"
    if payload.is_dir() and not (root / "home/legacy-plugin-payload").exists():
        shutil.rmtree(payload)
    (store / "plugin-cohort.json").write_text(json.dumps({
        name: {"version": version, "spec": spec} for name, (version, spec) in targets.items()
    }, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-store", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path, help="new directory for the private cohort")
    parser.add_argument("--host", required=True, type=Path, help="path to the built dsh Host")
    setup(parser.parse_args())
