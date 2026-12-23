#!/usr/bin/env python3
"""Reproducible native memory/frame benchmark for the GPUI macOS app.

Build first, without the agentation feature:
  cargo build --release --manifest-path rust/Cargo.toml \
    -p dsh-native -p dsh-gpui-web -p dsh-app-web --features dsh-gpui-web/composer-e2e

Then run from the repository root:
  python3 rust/apps/dsh-gpui-web/tools/native-memory-benchmark.py \
    --store /path/to/reference/store --web-dist /path/to/web-dist

The script copies the frozen store and injects a deterministic synthetic long
session: 80 turns with 32 read calls and results per turn, more than five
thousand projected transcript rows. `--soak` raises this to several hundred
turns across multiple long sessions, repeated streaming rounds, and a 30
minute idle tail. It starts the release Host against the
shared mock model, attaches the release native app to that Host, opens the
session, streams one fixed markdown answer through the mock, scrolls the
transcript down and up, opens representative menus, switches sessions, idles,
and prints cold-start time plus phys_footprint/RSS at every step. Frame medians/p95 are parsed from GPUI_FRAME_STATS=1 output.
--repeat 2 runs the whole scenario twice and reports the metric deltas used
for the 5% reproducibility check. Logs and the attach cookie stay in the
private run directory and are never printed. If a sibling
payload-cache/legacy-plugin-payload exists, it is copied with APFS copy-on-write
to avoid materializing the same public npm payload in every repeat run.

`--jsonl PATH` writes machine-readable rows alongside the printed table: one
memory-sample row per step carrying the native UI sample, the Host tree's
per-process rows with roles (host / worker / other), explicit topology and
per-role totals, plus run-summary and repeat-comparison rows. Repeat runs are
the blocks; each step's position is its order within the scenario.
"""

from __future__ import annotations

import argparse
import ctypes
import http.cookiejar
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_common  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]


def sh(args: list[str], **kw) -> subprocess.CompletedProcess:
    return subprocess.run(args, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **kw)


def wait_line(path: Path, pattern: str, timeout: float = 30) -> str:
    end = time.time() + timeout
    rx = re.compile(pattern)
    while time.time() < end:
        if path.exists():
            for line in path.read_text(errors="replace").splitlines():
                if rx.search(line):
                    return line
        time.sleep(0.1)
    raise RuntimeError(f"timed out waiting for {pattern!r} in {path}")


def memory(pid: int) -> tuple[int, int]:
    fp = sh(["footprint", "-f", "bytes", "-p", str(pid)]).stdout
    m = re.search(r"phys_footprint:\s+([0-9]+)\s*B", fp)
    rss = sh(["ps", "-o", "rss=", "-p", str(pid)]).stdout.strip()
    return (int(m.group(1)) if m else 0, int(rss or 0) * 1024)


def memory_tree_detail(pid: int, table: dict | None = None) -> dict:
    """Per-process memory tree of the Host: rows with roles, topology, totals.

    Roles distinguish the Host itself from runtime/bin/node workers and any
    other descendants. phys_footprint is collected per process; processes that
    exit mid-sample contribute null instead of failing the benchmark.
    """
    if table is None:
        table = bench_common.capture_ps_table()
    try:
        return bench_common.sample_tree(pid, table, root_role="host", footprint=True)
    except ValueError as error:
        raise RuntimeError(f"Host pid {pid} exited before memory sampling") from error


def tree_totals_bytes(detail: dict) -> tuple[int, int]:
    totals = detail["totals"]
    return (totals["footprint_bytes"], totals["rss_kib"] * 1024)


def memory_tree(pid: int) -> tuple[int, int]:
    return tree_totals_bytes(memory_tree_detail(pid))


def mib(value: int) -> str:
    return f"{value / 1048576:.1f}"


class CG:
    cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")

    class Point(ctypes.Structure):
        _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]

    @classmethod
    def scaled(cls, point: tuple[float, float] | None) -> tuple[float, float]:
        x, y = point or (0, 0)
        display = cls.cg.CGMainDisplayID()
        return (
            x * cls.cg.CGDisplayPixelsWide(display) / 1024,
            y * cls.cg.CGDisplayPixelsHigh(display) / 768,
        )

    @classmethod
    def post(cls, kind: int, point: tuple[float, float] | None = None, button: int = 0):
        cls.cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
        x, y = cls.scaled(point)
        event = cls.cg.CGEventCreateMouseEvent(None, kind, cls.Point(x, y), button)
        cls.cg.CGEventPost(ctypes.c_uint32(0), ctypes.c_void_p(event))

    @classmethod
    def click(cls, x: float, y: float):
        cls.post(5, (x, y))
        time.sleep(0.03)
        cls.post(1, (x, y))
        cls.post(2, (x, y))
        time.sleep(0.15)

    @classmethod
    def scroll(cls, delta: int):
        cls.cg.CGEventCreateScrollWheelEvent.restype = ctypes.c_void_p
        event = cls.cg.CGEventCreateScrollWheelEvent(None, 0, 1, delta)
        cls.cg.CGEventPost(ctypes.c_uint32(0), ctypes.c_void_p(event))

    @classmethod
    def key(cls, keycode: int, flags: int = 0):
        cls.cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
        for down in (True, False):
            event = cls.cg.CGEventCreateKeyboardEvent(None, keycode, down)
            if flags:
                cls.cg.CGEventSetFlags(ctypes.c_void_p(event), ctypes.c_uint64(flags))
            cls.cg.CGEventPost(ctypes.c_uint32(0), ctypes.c_void_p(event))
        time.sleep(0.08)

    @classmethod
    def paste(cls, text: str):
        subprocess.run(["pbcopy"], input=text.encode(), check=True)
        cls.key(9, 0x100000)


class Client:
    def __init__(self, entry: str):
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(self.jar))
        self.opener.open(entry, timeout=10).read()
        self.origin = entry.split("?")[0].rstrip("/")

    def rpc(self, method: str, args: dict):
        body = {
            "type": "client-request",
            "rpcId": str(uuid.uuid4()),
            "method": method,
            "payload": {"args": args},
        }
        request = urllib.request.Request(
            f"{self.origin}/api/{method}",
            data=json.dumps(body).encode(),
            headers={"content-type": "application/json"},
        )
        data = json.loads(self.opener.open(request, timeout=60).read())
        result = data.get("result", {})
        if not result.get("ok", True):
            raise RuntimeError(f"{method}: {result.get('error')}")
        return result.get("value")

    def cookie(self) -> str:
        cookie = next(iter(self.jar), None)
        if cookie is None:
            raise RuntimeError("Host did not set an auth cookie")
        return f"{cookie.name}={cookie.value}"


def frame_stats(log: Path, start: int, end: int | None = None) -> tuple[float, float]:
    with log.open(errors="replace") as file:
        file.seek(start)
        text = file.read(None if end is None else max(0, end - start))
    p50 = [float(x) for x in re.findall(r"frame_ms p50 ([0-9.]+)", text)]
    p95 = [float(x) for x in re.findall(r"frame_ms p50 [0-9.]+ p95 ([0-9.]+)", text)]
    if not p50:
        return (0.0, 0.0)
    p50.sort()
    return (p50[len(p50) // 2], max(p95 or [0.0]))


def png(width: int, height: int) -> bytes:
    import binascii
    import struct
    import zlib

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", binascii.crc32(kind + data))

    raw = b"".join(b"\0" + b"\xff\xff\xff\xff" * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def write_minimal_web_dist(root: Path):
    """Native-only benchmark shell: enough install assets for Host validation."""
    (root / "index.html").write_text("""<!doctype html>
<meta name="viewport" content="width=device-width, initial-scale=1" />
<meta name="mobile-web-app-capable" content="yes" />
<meta name="apple-mobile-web-app-title" content="DSH" />
<link rel="manifest" href="./manifest.webmanifest" />
<link rel="apple-touch-icon" href="./apple-touch-icon.png" />
<link rel="icon" type="image/svg+xml" href="./favicon-dark.svg" media="(prefers-color-scheme: dark)" />
<link rel="icon" type="image/svg+xml" href="./favicon.svg" media="(prefers-color-scheme: light)" />
<div id="root"></div>
""")
    icons = [
        {"src": "icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
        {"src": "icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any"},
        {"src": "icon-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable"},
    ]
    (root / "manifest.webmanifest").write_text(json.dumps({
        "name": "DeepSeek Harness", "short_name": "DSH", "start_url": "./", "scope": "./",
        "display": "standalone", "background_color": "#ffffff", "theme_color": "#ffffff",
        "icons": icons,
    }))
    for name, size in [("icon-192.png", 192), ("icon-512.png", 512), ("icon-maskable-512.png", 512), ("apple-touch-icon.png", 180)]:
        (root / name).write_bytes(png(size, size))
    light = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path fill="#000" d="M0 0h1v1H0z"/></svg>\n'
    (root / "favicon.svg").write_text(light)
    (root / "favicon-dark.svg").write_text(light.replace('fill="#000"', 'fill="#fff"'))
    (root / "Montserrat-OFL.txt").write_text("Benchmark placeholder license file.\n")
    for stem in ("montserrat-regular", "montserrat-light", "montserrat-medium"):
        (root / f"{stem}.woff2").write_bytes(b"wOF2benchmark")


def free_port() -> int:
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    return port


def launch(args: list[str], env: dict[str, str], stdout: Path) -> subprocess.Popen:
    file = stdout.open("w")
    return subprocess.Popen(args, env=env, stdout=file, stderr=subprocess.STDOUT, start_new_session=True)


def terminate(processes: list[subprocess.Popen]):
    for process in reversed(processes):
        if process.poll() is None:
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    time.sleep(0.5)
    for process in reversed(processes):
        if process.poll() is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass



def project_key(cwd: str) -> str:
    readable = []
    separator = False
    for ch in cwd:
        if ch in "/\\:":
            if not separator:
                readable.append("-")
            separator = True
        elif ch.isascii() and (ch.isalnum() or ch in "._-"):
            readable.append(ch)
            separator = False
        else:
            readable.append(f"~{ord(ch):04X}")
            separator = False
    slug = "".join(readable).lstrip("-") or "root"
    return f"--{slug[:251]}--"

def inject_long_session(run_dir: Path, turns: int, tool_steps: int, answer: str, title: str = "Benchmark long session", provider: str = "deepseek-official", model: str = "deepseek-flash", effort: str = "low") -> tuple[str, str]:
    records = sorted((run_dir / "web-backend/workspace/records").glob("*.json"))
    if not records:
        raise RuntimeError("frozen store has no workspace records")
    record_path = next((p for p in records if json.loads(p.read_text()).get("title") == "chat-test"), records[0])
    record = json.loads(record_path.read_text())
    workspace_path = run_dir / "ws/chat-test"
    workspace_path.mkdir(parents=True, exist_ok=True)
    record["path"] = str(workspace_path)
    workspace_id = record_path.stem
    session_id = f"session-{uuid.uuid4()}"
    sessions_root = run_dir / "web-backend/sessions"
    project_dir = sessions_root / project_key(str(workspace_path))
    session_dir = project_dir / session_id
    session_dir.mkdir(parents=True)
    now = int(time.time() * 1000)
    seq = 0

    def event(kind: str, data: dict, **extra) -> str:
        nonlocal seq
        value = {"type": kind, "seq": seq, "time": now + seq, "data": data} | extra
        seq += 1
        return json.dumps(value, separators=(",", ":"))

    lines = [json.dumps({
        "type": "session", "version": 4, "id": session_id, "createdAt": now,
        "isSeeded": False, "delegationDepth": 0, "cwd": record["path"], "agentPreset": "standard",
    }, separators=(",", ":"))]
    lines.append(event("permission/preset", {"preset": "danger-full-access"}))
    lines.append(event("sandbox/mode", {"mode": "danger-full-access"}))
    lines.append(event("approval/policy", {"policy": "never"}))
    lines.append(event("model/selection", {"provider": provider, "model": model, "reasoningEffort": effort}))
    first_user_seq = None
    for turn in range(1, turns + 1):
        lines.append(event("turn/start", {"turn": turn}))
        lines.append(event("step/start", {"turn": turn, "step": 1}))
        if first_user_seq is None:
            first_user_seq = seq
        lines.append(event("user/message", {
            "id": str(uuid.uuid4()), "role": "user",
            "content": [{"type": "text", "text": f"Benchmark seed turn {turn:04d}"}],
            "source": {"kind": "user", "rpcId": f"bench-seed-{turn}"},
        }, surfaceOp="append"))
        for step in range(1, tool_steps + 1):
            call = f"bench-call-{turn}-{step}"
            arguments = json.dumps({"file_path": f"/benchmark/missing-{turn}-{step}"}, separators=(",", ":"))
            if step > 1:
                lines.append(event("step/start", {"turn": turn, "step": step}))
            tool_replay = {"response": {"kind": "deepseek-messages", "version": 1, "model": "deepseek-flash"}, "blocks": [{"type": "tool-call"}]}
            usage = {"inputTokens": 3, "outputTokens": 4, "totalTokens": 7}
            lines.append(event("assistant/message", {
                "turn": turn, "step": step,
                "message": {"id": str(uuid.uuid4()), "role": "assistant", "content": [{"type": "tool-call", "id": call, "name": "read", "arguments": arguments}], "source": (lambda base: (base | {"replayState": tool_replay}) if provider == "deepseek-official" else base)({"kind": "model", "provider": provider, "model": model})},
                "stream": [
                    {"type": "chunk", "time": now + seq, "chunk": {"type": "block-start", "index": 0, "blockType": "tool-call"}},
                    {"type": "tool-call-chunks", "time0": now + seq, "index": 0, "dt": [], "id": call, "name": "read", "args": [arguments]},
                    {"type": "chunk", "time": now + seq, "chunk": {"type": "block-end", "index": 0, "block": {"type": "tool-call", "id": call, "name": "read", "arguments": arguments}}},
                    {"type": "chunk", "time": now + seq, "chunk": {"type": "usage", "usage": usage}},
                    {"type": "chunk", "time": now + seq, "chunk": {"type": "finish", "reason": {"kind": "tool-calls"}, "replayState": tool_replay}},
                ],
                "usage": usage,
            }, surfaceOp="append"))
            call_seq = seq
            lines.append(event("tool/call", {
                "turn": turn, "step": step, "callId": call, "name": "read",
                "arguments": arguments,
            }))
            lines.append(event("tool/result", {
                "turn": turn, "step": step,
                "message": {"role": "tool", "id": str(uuid.uuid4()), "content": [{"type": "text", "text": "benchmark read result"}], "source": {"kind": "tool", "callId": call}, "toolCallId": call, "isError": False},
                "meta": {"cwd": record["path"]},
            }, surfaceOp="append", sourceEventSeqs=[call_seq]))
            lines.append(event("step/end", {"turn": turn, "step": step}))
        lines.append(event("step/start", {"turn": turn, "step": tool_steps + 1}))
        replay = {"response": {"kind": "deepseek-messages", "version": 1, "model": "deepseek-flash"}, "blocks": [{"type": "text"}]}
        usage = {"inputTokens": 3, "outputTokens": 4, "totalTokens": 7}
        lines.append(event("assistant/message", {
            "turn": turn, "step": tool_steps + 1,
            "message": {"id": str(uuid.uuid4()), "role": "assistant", "content": [{"type": "text", "text": answer}], "source": (lambda base: (base | {"replayState": replay}) if provider == "deepseek-official" else base)({"kind": "model", "provider": provider, "model": model})},
            "stream": [
                {"type": "chunk", "time": now + seq, "chunk": {"type": "block-start", "index": 0, "blockType": "text"}},
                {"type": "text-chunks", "time0": now + seq, "index": 0, "dt": [], "texts": [answer]},
                {"type": "chunk", "time": now + seq, "chunk": {"type": "block-end", "index": 0, "block": {"type": "text", "text": answer}}},
                {"type": "chunk", "time": now + seq, "chunk": {"type": "usage", "usage": usage}},
                {"type": "chunk", "time": now + seq, "chunk": {"type": "finish", "reason": {"kind": "stop"}, "replayState": replay}},
            ],
            "usage": usage,
        }, surfaceOp="append"))
        lines.append(event("turn/end", {"turn": turn, "reason": {"kind": "completed"}}))
    lines.append(event("session/title", {"title": title, "messageSeqs": [first_user_seq or 0], "source": {"kind": "fallback"}}))
    def compress(text: str) -> bytes:
        return subprocess.run(["zstd", "-q", "-c"], input=text.encode(), stdout=subprocess.PIPE, check=True).stdout

    compressed = compress(lines[0] + "\n") + compress("\n".join(lines[1:]) + "\n")
    (session_dir / "session.v4.jsonl.zstd").write_bytes(compressed)
    record["sessionIds"] = [session_id] + [x for x in record.get("sessionIds", []) if x != session_id]
    record["updatedAt"] = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())
    record_path.write_text(json.dumps(record, indent=2))
    return session_id, workspace_id



def patch_real_model_profile(run_dir: Path):
    patch_path = run_dir / "home/profiles/web/cordis.patch.yml"
    text = patch_path.read_text()
    if "      commandcode:\n" not in text:
        block = """      commandcode:
        displayName: Command Code
        apiKeyEnv: CMD_API_KEY
        api: openai-completions
        baseURL: https://api.commandcode.ai/provider/v1
        reasoning: medium
        models:
          - id: deepseek/deepseek-v4.1-flash
            name: DeepSeek V4.1 Flash
            contextWindow: 500000
            maxTokens: 65536
            input:
              - text
            reasoningEfforts:
              off: off
              minimal: minimal
              low: low
              medium: medium
              high: high
              xhigh: xhigh
              max: max
      nvidia:
        apiKeyEnv: NVIDIA_API_KEY
        models:
          - id: nvidia/nemotron-3-ultra-550b-a55b
            name: Nemotron 3 Ultra 550B A55B
            contextWindow: 1000000
            maxTokens: 65536
            input:
              - text
"""
        marker = "    providers:\n"
        if marker not in text:
            raise RuntimeError("desktop profile has no llm-pi-ai providers block")
        text = text.replace(marker, marker + block, 1)
    default_model = """- id: agent-default-model
  name: '@deepseek-ai/dsh-agent-default-model'
  config:
    provider: commandcode
    model: deepseek/deepseek-v4.1-flash
"""
    if "    provider: commandcode\n" not in text:
        if not text.endswith("\n"):
            text += "\n"
        text += default_model
    patch_path.write_text(text)
    backend_patch = run_dir / "home/profiles/desktop/desktop-backend/profile/cordis.patch.yml"
    if backend_patch.exists():
        text = backend_patch.read_text()
        if "      commandcode:\n" not in text:
            backend_patch.write_text("""- id: llm-pi-ai
  name: '@deepseek-ai/dsh-llm-pi-ai'
  config:
    providers:
      commandcode:
        displayName: Command Code
        apiKeyEnv: CMD_API_KEY
        api: openai-completions
        baseURL: https://api.commandcode.ai/provider/v1
        reasoning: medium
        models:
          - id: deepseek/deepseek-v4.1-flash
            name: DeepSeek V4.1 Flash
            contextWindow: 500000
            maxTokens: 65536
            input:
              - text
            reasoningEfforts:
              off: off
              minimal: minimal
              low: low
              medium: medium
              high: high
              xhigh: xhigh
              max: max
      nvidia:
        apiKeyEnv: NVIDIA_API_KEY
        models:
          - id: nvidia/nemotron-3-ultra-550b-a55b
            name: Nemotron 3 Ultra 550B A55B
            contextWindow: 1000000
            maxTokens: 65536
            input:
              - text
- id: agent-default-model
  name: '@deepseek-ai/dsh-agent-default-model'
  config:
    provider: commandcode
    model: deepseek/deepseek-v4.1-flash
""")
    web_backend_patch = run_dir / "web-backend/profile/cordis.patch.yml"
    if web_backend_patch.exists() and backend_patch.exists():
        web_backend_patch.write_text(backend_patch.read_text())
    settings_files = list((run_dir / "home/profiles").glob("*/**/settings.json"))
    web_settings = run_dir / "web-backend/settings.json"
    if web_settings.exists():
        settings_files.append(web_settings)
    for settings in settings_files:
        document = json.loads(settings.read_text())
        if settings == web_settings:
            document["llm-pi-ai"] = {"value": {"providers": {
                "commandcode": {
                    "displayName": "Command Code",
                    "apiKeyEnv": "CMD_API_KEY",
                    "api": "openai-completions",
                    "baseURL": "https://api.commandcode.ai/provider/v1",
                    "reasoning": "medium",
                    "headers": {"User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/131 Safari/537.36"},
                    "compat": {"supportsReasoningEffort": True},
                    "models": [{"id": "deepseek/deepseek-v4.1-flash", "name": "DeepSeek V4.1 Flash", "contextWindow": 500000, "maxTokens": 65536, "input": ["text"], "reasoningEfforts": {"off": "off", "minimal": "minimal", "low": "low", "medium": "medium", "high": "high", "xhigh": "xhigh", "max": "max"}}],
                },
                "nvidia": {"apiKeyEnv": "NVIDIA_API_KEY", "models": [{"id": "nvidia/nemotron-3-ultra-550b-a55b", "name": "Nemotron 3 Ultra 550B A55B", "contextWindow": 1000000, "maxTokens": 65536, "input": ["text"]}]},
            }}, "revision": 1}
        document.setdefault("llm", {}).setdefault("value", {})["defaultModel"] = {
            "provider": "commandcode",
            "model": "deepseek/deepseek-v4.1-flash",
            "reasoningEffort": "medium",
        }
        settings.write_text(json.dumps(document, indent=2))

def run_once(options, run_dir: Path, emit=None, repeat: int | None = None) -> dict:
    target = Path(options.target)
    mock_bin = target / "release/dsh-gpui-web-llm-mock"
    web_bin = target / "release/dsh-web"
    native_bin = target / "release/dsh-native"
    for path in (mock_bin, web_bin, native_bin):
        if not path.exists():
            raise RuntimeError(f"missing {path}")
    web_dist = Path(options.web_dist)
    if not web_dist.exists():
        web_dist = run_dir / "empty-web-dist"
        web_dist.mkdir(parents=True)
        write_minimal_web_dist(web_dist)

    shutil.copytree(Path(options.store) / "home", run_dir / "home")
    shutil.copytree(Path(options.store) / "web-backend", run_dir / "web-backend")
    payload_cache = Path(options.store).parent / "payload-cache/legacy-plugin-payload"
    if payload_cache.exists():
        payload = run_dir / "home/legacy-plugin-payload"
        shutil.rmtree(payload, ignore_errors=True)
        copied = subprocess.run(["cp", "-Rc", str(payload_cache), str(payload)]).returncode == 0
        if not copied:
            shutil.copytree(payload_cache, payload, symlinks=True)
        for complete in payload.glob("*/.dsh-payload-complete.json"):
            text = complete.read_text()
            text = re.sub(
                r"/var/folders/[^\"]+?/legacy-plugin-payload/" + complete.parent.name,
                str(complete.parent),
                text,
            )
            complete.write_text(text)
    # The frozen store's real credentials must never be used by a benchmark.
    # Removing them makes the Host fall back to DEEPSEEK_API_KEY=benchmark.
    for root in [run_dir / "home", run_dir / "web-backend"]:
        for credentials in root.rglob(".credentials.yaml"):
            credentials.unlink()
    if getattr(options, "real_model", False):
        patch_real_model_profile(run_dir)
    else:
        for settings in (run_dir / "home/profiles").glob("*/**/settings.json"):
            document = json.loads(settings.read_text())
            document.setdefault("llm", {}).setdefault("value", {})["defaultModel"] = {
                "provider": "deepseek-official",
                "model": "deepseek-flash",
                "reasoningEffort": "low",
            }
            settings.write_text(json.dumps(document, indent=2))
    long_sessions = []
    for index in range(options.long_sessions):
        title = "Benchmark long session" if index == 0 else f"Benchmark long session {index + 1}"
        long_sessions.append((inject_long_session(run_dir, options.turns, options.tool_steps, options.seed_answer, title, "commandcode", "deepseek/deepseek-v4.1-flash", "medium")[0] if getattr(options, "real_model", False) else inject_long_session(run_dir, options.turns, options.tool_steps, options.seed_answer, title)[0], title))
    session_id, _ = long_sessions[0]
    workspace_id = ""
    inject_long_session(run_dir, 1, 0, "Benchmark extra answer.", "Benchmark extra session")
    processes: list[subprocess.Popen] = []
    try:
        mock_port = free_port()

        def start_mock(log: Path, chunk_size: int, chunk_delay_ms: int, answer: str):
            return launch([
                str(mock_bin), "--port", str(mock_port), "--sequence", "slow_success", "--repeat-last",
                "--chunk-size", str(chunk_size), "--chunk-delay-ms", str(chunk_delay_ms),
                "--success-text", answer,
            ], os.environ.copy(), log)

        mock_log = run_dir / "mock.log"
        mock = start_mock(mock_log, 8, 25, options.answer)
        processes.append(mock)
        ready = json.loads(wait_line(mock_log, r'"type"\s*:\s*"ready"'))
        base = ready["baseURL"]
        web_log = run_dir / "dsh-web.log"
        env = os.environ.copy() | {
            "DSH_HOME": str(run_dir / "home"),
            "DSH_WEB_STATE_DIR": str(run_dir / "web-backend"),
            "DSH_TELEMETRY_DISABLED": "1",
            "DEEPSEEK_BASE_URL": base,
            "DEEPSEEK_API_KEY": "benchmark",
            "GMI_API_KEY": "benchmark",
        }
        web = launch([str(web_bin), "--port", "0", "--dist", str(web_dist)], env, web_log)
        processes.append(web)
        entry = re.search(r"dsh web: (https?://\S+)", wait_line(web_log, r"dsh web: ")).group(1)
        client = Client(entry)

        def prompt(session: str, request_id: str, text: str):
            client.rpc("session/prompt", {"request": {
                "requestId": request_id, "sessionId": session, "mode": "queue",
                "content": [{"type": "text", "text": text}],
            }})

        prompt_text = "Write the benchmark fixture."
        exported = client.rpc("session/exportLog", {"sessionId": session_id})
        exported_text = json.dumps(exported.get("events", []), separators=(",", ":"))
        if options.seed_answer not in exported_text:
            raise RuntimeError("seeded session did not contain the deterministic benchmark answer")
        finished = sum(1 for event in exported.get("events", []) if event.get("type") == "turn/end")
        if finished != options.turns:
            raise RuntimeError(f"seeded session has {finished} turns, expected {options.turns}")


        cookie_file = run_dir / "native-cookie"
        cookie_file.write_text(client.cookie())
        cookie_file.chmod(0o600)
        native_log = run_dir / "dsh-native.log"
        native_env = os.environ.copy() | {
            "DSH_NATIVE_ATTACH_URL": urllib.parse.urlsplit(entry)._replace(query="").geturl().rstrip("/"),
            "DSH_NATIVE_ATTACH_COOKIE_FILE": str(cookie_file),
            "DSH_RENDERER_STATS": "1",
            "GPUI_FRAME_STATS": "1",
        }
        warm_log = run_dir / "dsh-native-warmup.log"
        warm = launch([str(native_bin)], native_env, warm_log)
        wait_line(warm_log, r"gpui renderer:", 30)
        terminate([warm])

        begin = time.monotonic()
        native = launch([str(native_bin)], native_env, native_log)
        processes.append(native)
        wait_line(native_log, r"gpui renderer:", 30)
        cold_ms = (time.monotonic() - begin) * 1000
        time.sleep(2)

        samples: dict[str, tuple[int, int]] = {}
        host_samples: dict[str, tuple[int, int]] = {}
        host_details: dict[str, dict] = {}
        frames: dict[str, tuple[float, float]] = {}

        def sample(name: str):
            samples[name] = memory(native.pid)
            detail = memory_tree_detail(web.pid)
            host_samples[name] = tree_totals_bytes(detail)
            host_details[name] = detail
            position = len(samples)
            if emit is not None:
                frame = frames.get(name)
                emit({
                    "kind": "memory-sample",
                    "repeat": repeat,
                    "block": repeat,
                    "position": position,
                    "step": name,
                    "native": {
                        "pid": native.pid,
                        "footprint_bytes": samples[name][0],
                        "rss_bytes": samples[name][1],
                    },
                    "host_tree": detail,
                    "frames": {"p50_ms": frame[0], "p95_ms": frame[1]} if frame else None,
                })
            if getattr(options, "vmmap_dir", None):
                directory = Path(options.vmmap_dir)
                directory.mkdir(parents=True, exist_ok=True)
                (directory / f"vmmap-{name}.txt").write_text(
                    sh(["vmmap", "--summary", str(native.pid)]).stdout
                )

        def phase(name: str, action):
            start = native_log.stat().st_size if native_log.exists() else 0
            action()
            frames[name] = frame_stats(native_log, start)
            sample(name)

        # UI coordinates are written in the benchmark screenshot's stable 1024x768
        # logical space and scaled to the display before posting CGEvents.
        sample("home")
        def open_title(title: str, wait: float = 1.2):
            CG.click(180, 309)
            time.sleep(0.5)
            CG.paste(title)
            time.sleep(1.5)
            CG.click(150, 338)
            time.sleep(wait)

        phase("open", lambda: open_title("Benchmark long session", 4))
        phase("extra", lambda: open_title("Benchmark extra session"))
        for index, (_, title) in enumerate(long_sessions[1:], 2):
            phase(f"long{index}", lambda title=title: open_title(title, 2.5))
        phase("switch", lambda: open_title("Benchmark long session"))
        for round_index in range(1, options.stream_rounds + 1):
            prompt(session_id, f"bench-live-{round_index}", prompt_text)
            name = "stream" if round_index == 1 else f"stream{round_index}"
            phase(name, lambda: time.sleep(options.stream_seconds))

        def scrolls():
            CG.post(5, (420, 420))
            for _ in range(2):
                for _ in range(options.scroll_events):
                    CG.scroll(12)
                    time.sleep(0.012)
                time.sleep(1)
                for _ in range(options.scroll_events):
                    CG.scroll(-12)
                    time.sleep(0.012)
                time.sleep(1)

        phase("scroll", scrolls)
        phase("menus", lambda: (
            CG.click(361, 134), time.sleep(0.5), CG.key(53),
            CG.click(660, 638), time.sleep(0.5), CG.key(53),
            CG.click(338, 638), time.sleep(0.5), CG.key(53),
            time.sleep(0.5),
        ))
        phase("idle", lambda: time.sleep(options.idle_seconds))

        return {
            "cold_start_ms": cold_ms,
            "memory": samples,
            "host_memory": host_samples,
            "host_processes": host_details,
            "frames": frames,
            "session_id": session_id,
            "run_dir": str(run_dir),
        }
    finally:
        terminate(processes)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--store", required=True, help="frozen store containing home/ and web-backend/")
    parser.add_argument("--web-dist", required=True, help="built web assets passed to dsh-web --dist")
    parser.add_argument("--target", default=str(ROOT.parent / "target-release"), help="Cargo target directory")
    parser.add_argument("--turns", type=int, default=80)
    parser.add_argument("--tool-steps", type=int, default=32)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--idle-seconds", type=float, default=60)
    parser.add_argument("--stream-seconds", type=float, default=16)
    parser.add_argument("--scroll-events", type=int, default=350)
    parser.add_argument("--stream-rounds", type=int, default=1)
    parser.add_argument("--long-sessions", type=int, default=1)
    parser.add_argument("--soak", action="store_true", help="use several hundred turns, three long sessions, five streaming rounds, and a 30 minute idle tail")
    parser.add_argument("--vmmap-dir", help="write vmmap summaries for each sampled state to this directory")
    parser.add_argument("--real-model", action="store_true", help="use Command Code deepseek-v4.1-flash at medium reasoning instead of the deterministic mock")
    parser.add_argument("--jsonl", help="new file for machine-readable memory-sample, run-summary and repeat-comparison rows")
    parser.add_argument("--seed-answer", default="Benchmark seed answer.")
    parser.add_argument("--answer", default="".join(
        f"1. Benchmark answer row {index:04d}: fixed deterministic streaming text.\n"
        for index in range(80)
    ))
    parser.add_argument("--keep", action="store_true", help="keep the private run directory")
    options = parser.parse_args()
    if options.soak:
        options.turns = max(options.turns, 300)
        options.long_sessions = max(options.long_sessions, 3)
        options.stream_rounds = max(options.stream_rounds, 5)
        options.idle_seconds = max(options.idle_seconds, 1800)

    results = []
    parent = Path(tempfile.mkdtemp(prefix="dsh-native-benchmark-"))
    writer = None
    try:
        if options.jsonl:
            writer = Path(options.jsonl).open("x")

        def emit(row):
            writer.write(json.dumps(row) + "\n")
            writer.flush()

        for index in range(options.repeat):
            result = run_once(options, parent / f"run-{index + 1}",
                              emit=emit if writer is not None else None, repeat=index + 1)
            results.append(result)
            if writer is not None:
                emit({
                    "kind": "run-summary",
                    "repeat": index + 1,
                    "block": index + 1,
                    "cold_start_ms": result["cold_start_ms"],
                    "steps": list(result["memory"]),
                })
            print(f"run {index + 1}: cold_start_ms={result['cold_start_ms']:.0f}")
            print("  step                 native_foot_MiB  native_rss_MiB  host_foot_MiB  host_rss_MiB  frame_p50_ms  frame_p95_ms")
            for name, (foot, rss) in result["memory"].items():
                host_foot, host_rss = result["host_memory"][name]
                p50, p95 = result["frames"].get(name, (0.0, 0.0))
                print(f"  {name:<20} {mib(foot):>15} {mib(rss):>14} {mib(host_foot):>13} {mib(host_rss):>13} {p50:>12.2f} {p95:>12.2f}")
        if len(results) == 2:
            print("repeat comparison:")
            worst = 0.0

            def delta(a: float, b: float) -> float:
                if a == 0 and b == 0:
                    return 0.0
                return abs(a - b) / max(a, b, 1e-9) * 100

            def compared(label: str, a: float, b: float):
                nonlocal worst
                value = delta(a, b)
                worst = max(worst, value)
                print(f"  {label:<28} delta {value:.1f}%")

            for name in results[0]["memory"]:
                compared(f"{name} native footprint", results[0]["memory"][name][0], results[1]["memory"][name][0])
                if name in {"stream", "scroll"}:
                    for index, label in ((0, "p50"), (1, "p95")):
                        compared(
                            f"{name} frame {label}",
                            results[0]["frames"].get(name, (0.0, 0.0))[index],
                            results[1]["frames"].get(name, (0.0, 0.0))[index],
                        )
            compared("cold start", results[0]["cold_start_ms"], results[1]["cold_start_ms"])
            if writer is not None:
                emit({
                    "kind": "repeat-comparison",
                    "worst_delta_percent": worst,
                    "pass": worst <= 5.0,
                })
            if worst > 5.0:
                raise RuntimeError(f"repeat runs differ by {worst:.1f}%, above the 5% reproducibility gate")
    finally:
        if writer is not None:
            writer.close()
        if options.keep:
            print(f"private run directory: {parent}")
        else:
            shutil.rmtree(parent, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
