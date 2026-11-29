#!/usr/bin/env python3
"""Phase 2: terminal end-to-end over the Host unary RPC + remote.mux websocket."""
import socket, os, sys, json, time, uuid, base64, hashlib, struct, urllib.request, threading

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual"
LOG = os.path.join(ART, "runtime-terminal-e2e.jsonl")
events = []
def log(kind, data):
    events.append({"t": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "kind": kind, "data": data})
    with open(LOG, "w") as f:
        for e in events:
            f.write(json.dumps(e) + "\n")

ready = json.load(open("/tmp/dsh58-terminal-basic-lifecycle-host/ready.json"))
base = ready["url"].rstrip("/")
cookie = ready["cookie"]
log("launch-meta", {"binary_built_at": "2026-11-29T14:26:27.184922Z", "host_ready_url": base})

def unary(endpoint, args):
    rpc_id = str(uuid.uuid4())
    body = json.dumps({"type": "client-request", "rpcId": rpc_id, "method": endpoint, "payload": {"args": args}}).encode()
    req = urllib.request.Request(f"{base}/api/{endpoint}", data=body,
        headers={"Cookie": cookie, "Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=30) as resp:
        envelope = json.loads(resp.read())
    result = envelope.get("result", {})
    if result.get("ok") is True:
        return result.get("value")
    raise RuntimeError(f"{endpoint} failed: {json.dumps(result)}")

# --- session/create ---
created = unary("session/create", {"request": {"cwd": "/tmp/dsh58-terminal-basic-lifecycle-host/workspace"}})
log("session-create", created)
session = created["sessionId"]

# --- terminal/environment ---
envinfo = unary("terminal/environment", {"agentId": session})
log("terminal-environment", envinfo)

# --- terminal/shells discovery ---
shells = unary("terminal/shells", {"agentId": session})
log("terminal-shells", shells)
print("SHELLS:", json.dumps(shells), flush=True)

# --- terminal/create ---
term_id = "lane-e2e-terminal"
info = unary("terminal/create", {"agentId": session, "request": {"id": term_id, "cols": 80, "rows": 24}})
log("terminal-create", info)
print("CREATED:", json.dumps(info), flush=True)

# idempotent create
info2 = unary("terminal/create", {"agentId": session, "request": {"id": term_id, "cols": 80, "rows": 24}})
log("terminal-create-idempotent", info2)

# --- terminal/list ---
listed = unary("terminal/list", {"sessionId": session})
log("terminal-list", listed)

# --- websocket attach ---
def ws_connect():
    hostport = base.split("://", 1)[1]
    host, port = hostport.split(":")
    sock = socket.create_connection((host, int(port)), timeout=30)
    key = base64.b64encode(os.urandom(16)).decode()
    handshake = (f"GET /api/remote.mux HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                 f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nCookie: {cookie}\r\nOrigin: {base}\r\n\r\n")
    sock.sendall(handshake.encode())
    resp = b""
    while b"\r\n\r\n" not in resp:
        resp += sock.recv(4096)
    status = resp.split(b"\r\n", 1)[0]
    if b"101" not in status:
        raise RuntimeError("websocket handshake failed: " + resp.decode(errors="replace")[:500])
    accept_expect = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
    if accept_expect.encode() not in resp:
        raise RuntimeError("websocket accept mismatch")
    return sock

def ws_send(sock, obj):
    data = json.dumps(obj).encode()
    header = bytearray([0x81])  # FIN + text
    ln = len(data)
    maskbit = 0x80
    if ln < 126:
        header.append(maskbit | ln)
    elif ln < 65536:
        header.append(maskbit | 126); header += struct.pack(">H", ln)
    else:
        header.append(maskbit | 127); header += struct.pack(">Q", ln)
    mask = os.urandom(4)
    header += mask
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    sock.sendall(bytes(header) + masked)

def ws_recv_frame(sock, timeout=30):
    sock.settimeout(timeout)
    def readn(n):
        out = b""
        while len(out) < n:
            chunk = sock.recv(n - len(out))
            if not chunk:
                raise RuntimeError("ws closed")
            out += chunk
        return out
    b1, b2 = readn(2)
    opcode = b1 & 0x0f
    ln = b2 & 0x7f
    if ln == 126:
        ln = struct.unpack(">H", readn(2))[0]
    elif ln == 127:
        ln = struct.unpack(">Q", readn(8))[0]
    if b2 & 0x80:
        mask = readn(4)
    payload = readn(ln) if ln else b""
    if b2 & 0x80:
        payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    if opcode == 0x8:
        raise RuntimeError("ws close frame")
    if opcode in (0x9, 0xA):
        return ws_recv_frame(sock, timeout)
    return payload.decode()

sock = ws_connect()
stream_id = str(uuid.uuid4())
ws_send(sock, {"type": "open", "streamId": stream_id, "endpoint": "terminal/attach",
               "payload": {"args": {"agentId": session, "id": term_id}}})
log("attach-open", {"streamId": stream_id})

frames = []
def reader():
    try:
        while True:
            raw = ws_recv_frame(sock, timeout=60)
            msg = json.loads(raw)
            if msg.get("streamId") != stream_id:
                continue
            frames.append(msg)
            log("attach-frame", msg)
    except Exception as error:
        log("attach-reader-end", {"reason": str(error)})

thread = threading.Thread(target=reader, daemon=True)
thread.start()

def wait_frame(pred, timeout=15):
    deadline = time.time() + timeout
    while time.time() < deadline:
        for f in frames:
            if pred(f):
                return f
        time.sleep(0.1)
    raise TimeoutError("frame wait timeout")

# baseline snapshot frame
snap = wait_frame(lambda f: f.get("type") == "item" and isinstance(f.get("value"), dict) and f["value"].get("type") == "snapshot")
log("attach-snapshot-seen", {"writable": snap["value"].get("writable"), "shell": snap["value"].get("info", {}).get("shell")})
print("SNAPSHOT writable:", snap["value"].get("writable"), flush=True)

# input: write a command with unique marker
marker = "e2emarker" + uuid.uuid4().hex[:8]
ws_send(sock, {"type": "item", "streamId": stream_id, "value": {"type": "write", "sequence": 1, "data": f"echo {marker}\n", "typed": True}})
log("input-write-sent", {"sequence": 1, "marker": marker})

# expect ack for sequence 1
ack = wait_frame(lambda f: f.get("type") == "item" and f.get("value", {}).get("type") == "ack" and f["value"].get("sequence") == 1)
log("input-ack", ack["value"])
print("ACK:", json.dumps(ack["value"]), flush=True)

# expect output containing the marker
deadline = time.time() + 20
found = None
while time.time() < deadline and found is None:
    for f in frames:
        v = f.get("value") or {}
        if v.get("type") == "output" and marker in v.get("data", ""):
            found = v
            break
    if found is None:
        time.sleep(0.2)
if found:
    log("output-marker-seen", {"sequence": found["sequence"], "data": found["data"][-200:]})
    print("OUTPUT MARKER SEEN seq", found["sequence"], flush=True)
else:
    log("output-marker-missing", {"frames": len(frames)})
    print("OUTPUT MARKER MISSING", flush=True)

# resize input
ws_send(sock, {"type": "item", "streamId": stream_id, "value": {"type": "resize", "sequence": 2, "cols": 100, "rows": 30}})
ack2 = wait_frame(lambda f: f.get("type") == "item" and f.get("value", {}).get("type") == "ack" and f["value"].get("sequence") == 2)
log("resize-ack", ack2["value"])

# sequence-gap negative probe: send sequence 4 (gap) and observe failure frame
ws_send(sock, {"type": "item", "streamId": stream_id, "value": {"type": "write", "sequence": 4, "data": "echo gap\n"}})
time.sleep(1.5)
gap_err = [f for f in frames if f.get("type") == "error" or (f.get("value") or {}).get("type") == "error"]
log("gap-probe", {"error_frames": gap_err[-2:], "total_frames": len(frames)})

# close the attachment stream
ws_send(sock, {"type": "cancel", "streamId": stream_id})
time.sleep(0.5)
try:
    sock.close()
except Exception:
    pass

# --- terminal/rename ---
renamed = unary("terminal/rename", {"agentId": session, "id": term_id, "title": "lane e2e renamed"})
log("terminal-rename", renamed)

# --- terminal/close ---
closed = unary("terminal/close", {"agentId": session, "id": term_id})
log("terminal-close", closed)
print("CLOSED", flush=True)

# repeated close succeeds
closed2 = unary("terminal/close", {"agentId": session, "id": term_id})
log("terminal-close-repeat", closed2)

# list after close
listed_after = unary("terminal/list", {"sessionId": session})
log("terminal-list-after-close", listed_after)

# verify shell process is gone
import subprocess as sp
ps = sp.run(["pgrep", "-fl", "dsh58-terminal-basic-lifecycle-host"], capture_output=True, text=True)
log("process-scan", {"pgrep": ps.stdout[-500:]})
print("DONE", flush=True)
