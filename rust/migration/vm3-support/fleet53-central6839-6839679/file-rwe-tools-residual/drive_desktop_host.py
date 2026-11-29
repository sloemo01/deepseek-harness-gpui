#!/usr/bin/env python3
"""Drive the exact fleet53 dsh desktop-host backend over its unary RPC wire."""
import socket, subprocess, os, sys, json, time, base64, secrets, uuid, select, signal, shutil

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/file-rwe-tools-residual"
LOG = os.path.join(ART, "runtime-events.jsonl")
DSH = "/Users/devin/dsh-fleet53-runtime/dsh"
STAMP = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
ROOT = f"/tmp/dsh53-rwe-{STAMP}"
RUNTIME_DIR = "/Users/devin/dsh-central-baea"
PROJECT_DIR = ROOT + "/project"
WS_DIR = ROOT + "/workspace"
HOME_DIR = ROOT + "/home"
for d in (PROJECT_DIR, WS_DIR, HOME_DIR): os.makedirs(d, exist_ok=True)
# runtime dir is the existing immutable integrated installation tree used by other fleet52 lanes.

events = []
def log(kind, data):
    events.append({"t": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "kind": kind, "data": data})
    with open(LOG, "w") as f:
        for e in events: f.write(json.dumps(e, separators=(",", ":")) + "\n")

def cleanup():
    shutil.rmtree(ROOT, ignore_errors=True)

# Bounded probe fixtures. big.txt is 10 MiB + 1 byte; capped.txt exceeds the 50 KiB output byte cap.
with open(WS_DIR + "/big.txt", "w") as f: f.write(("bigline\n" * ((10 * 1024 * 1024 + 8)//8 + 1))[:10*1024*1024+1])
with open(WS_DIR + "/capped.txt", "w") as f:
    for i in range(1, 2600): f.write(f"cap-line-{i:04d}-abcdefghijklmnopqrstuvwxyz\n")

with open(PROJECT_DIR + "/package.json", "w") as f:
    json.dump({"name":"dsh-profile-project","private":True,"dependencies":{},"dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}, f, indent=2)
    f.write("\n")
open(PROJECT_DIR + "/pnpm-workspace.yaml", "w").write("packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n")
open(PROJECT_DIR + "/cordis.patch.yml", "w").write("[]\n")

secret = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip("=")
parent, child = socket.socketpair(); cfd = child.fileno()
env = dict(os.environ)
# Use the shared default Harness home for its already-materialized legacy payload cache.
# Session/workspace fixtures remain isolated below ROOT; this avoids duplicating the multi-GB cache.
env["DSH_HOME"] = "/tmp/dsh53-rwe-cleanhome"
out_fd = os.open(ROOT + "/host-stdout.log", os.O_WRONLY|os.O_CREAT|os.O_TRUNC, 0o644)
err_fd = os.open(ROOT + "/host-stderr.log", os.O_WRONLY|os.O_CREAT|os.O_TRUNC, 0o644)
launch_ts = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
pid = os.posix_spawn(DSH, [DSH, "desktop-host", RUNTIME_DIR, PROJECT_DIR], env,
    file_actions=[(os.POSIX_SPAWN_DUP2,cfd,3),(os.POSIX_SPAWN_DUP2,out_fd,1),(os.POSIX_SPAWN_DUP2,err_fd,2)])
os.close(out_fd); os.close(err_fd); child.close()
log("launch", {"pid":pid,"launch_timestamp":launch_ts,"binary":DSH})

def waitpid_nohang():
    try:
        w,status=os.waitpid(pid,os.WNOHANG)
        return None if w==0 else os.waitstatus_to_exitcode(status)
    except ChildProcessError: return 0

buf=b""
def read_frame(timeout=90):
    global buf
    deadline=time.time()+timeout
    while time.time()<deadline:
        if b"\n" in buf:
            line,buf=buf.split(b"\n",1)
            if line.strip(): return json.loads(line)
        ready,_,_=select.select([parent],[],[],1)
        if ready:
            chunk=parent.recv(65536)
            if not chunk: raise RuntimeError("control channel closed")
            buf += chunk
        rc=waitpid_nohang()
        if rc is not None: raise RuntimeError(f"host exited {rc}")
    raise TimeoutError("control frame timeout")

base=None; authed=False; sid=None
try:
    deadline=time.time()+100
    while time.time()<deadline and base is None:
        frame=read_frame(max(1,deadline-time.time()))
        log("control-frame",frame)
        if frame.get("type")=="starting" and not authed:
            parent.sendall((json.dumps({"type":"desktop-auth","secret":secret})+"\n").encode()); authed=True
        elif frame.get("type")=="ready": base=frame["url"].rstrip("/")
        elif frame.get("type")=="fatal": raise RuntimeError("host fatal "+json.dumps(frame))
    if base is None: raise TimeoutError("ready timeout")
    log("ready",{"url":base})
    cookie=f"dsh-desktop-session={secret}"

    def unary(endpoint,args,timeout=30):
        rpc_id=str(uuid.uuid4())
        body=json.dumps({"type":"client-request","rpcId":rpc_id,"method":endpoint,"payload":{"args":args}}).encode()
        import urllib.request
        req=urllib.request.Request(f"{base}/api/{endpoint}",data=body,headers={"Cookie":cookie,"Content-Type":"application/json"},method="POST")
        with urllib.request.urlopen(req,timeout=timeout) as resp: envelope=json.loads(resp.read())
        result=envelope.get("result",{})
        if result.get("ok") is True: return result.get("value")
        raise RuntimeError(f"{endpoint} failed: {json.dumps(result)}")

    created=unary("session/create",{"request":{"cwd":WS_DIR}})
    log("session-create",created)
    sid=created["sessionId"]
    prompt=(
      "Use the file tools, not bash, in this exact order. "
      "1) write probe.py with exactly content alpha\\nbeta\\ngamma\\n. "
      "2) read probe.py. "
      "3) edit probe.py replacing alpha with omega. "
      "4) overwrite probe.py with exactly omega\\nbeta\\ndelta\\n. "
      "5) read probe.py with offset 2 and limit 2. "
      "6) read capped.txt with offset 1 and limit 2000. "
      "7) read big.txt with offset 1 and limit 1. "
      "If one step errors, report it briefly and stop. Finish with the exact text RWE_PROBE_DONE."
    )
    accepted=unary("session/prompt",{"request":{"requestId":"rwe-prompt-1","sessionId":sid,"mode":"queue","content":[{"type":"text","text":prompt}],"clientTimeZone":"UTC"}})
    log("session-prompt",accepted)

    def page():
        return unary("session/events",{"request":{"address":{"kind":"session","sessionId":sid},"maxMessages":800}},timeout=30)
    settled=False; last=None
    deadline=time.time()+150
    while time.time()<deadline and not settled:
        try: last=page()
        except Exception as e: log("page-error",{"error":str(e)}); time.sleep(2); continue
        records=last.get("records",[]) if isinstance(last,dict) else []
        for rec in records:
            ev=rec.get("event",rec)
            if ev.get("type")=="turn/end": settled=True
        if not settled: time.sleep(2)
    log("settled",{"settled":settled,"elapsed_waited":round(180-(deadline-time.time()),2)})
    final=page(); log("session-events-page",final)
    # Compact durable event extraction for machine evaluation.
    compact=[]
    for rec in (final.get("records",[]) if isinstance(final,dict) else []):
        ev=rec.get("event",rec)
        row={"seq":ev.get("seq"),"type":ev.get("type"),"time":ev.get("time")}
        data=ev.get("data") or {}
        if ev.get("type")=="tool/call":
            row.update({"name":data.get("name"),"callId":data.get("callId"),"arguments":data.get("arguments")})
        elif ev.get("type")=="tool/result":
            msg=data.get("message") or {}
            row.update({"callId":msg.get("toolCallId"),"isError":msg.get("isError"),"meta":data.get("meta"),"error":data.get("error"),"content":msg.get("content")})
        elif ev.get("type") in ("turn/end","assistant/message"):
            row["data"]=data
        compact.append(row)
    with open(os.path.join(ART,"runtime-rwe-durable-events.json"),"w") as f: json.dump(compact,f,indent=2)
    log("probe-complete",{"workspace_file_exists":os.path.exists(WS_DIR+"/probe.py"),"probe_content":open(WS_DIR+"/probe.py").read() if os.path.exists(WS_DIR+"/probe.py") else None})
finally:
    try: parent.close()
    except Exception: pass
    try: os.kill(pid,signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    try:
        if waitpid_nohang() is None: os.kill(pid,signal.SIGKILL)
    except Exception: pass
    # Extract only the small durable tool/turn events before deleting runtime state.
    try:
        import glob, subprocess
        durable_hits = glob.glob(PROJECT_DIR + "/desktop-backend/sessions/*/*/session.v4.jsonl.zstd")
        durable_rows = []
        for hit in durable_hits:
            raw = subprocess.check_output(["zstd", "-dc", hit], timeout=10).decode("utf-8", "replace")
            for line in raw.splitlines():
                if '"tool/call"' in line or '"tool/result"' in line or '"turn/end"' in line:
                    durable_rows.append(line)
        with open(os.path.join(ART, "durable-session-tool-events.jsonl"), "w") as f:
            f.write("\n".join(durable_rows) + ("\n" if durable_rows else ""))
        log("durable-extract", {"files": len(durable_hits), "tool_turn_lines": len(durable_rows)})
    except Exception as error:
        log("durable-extract-error", {"error": str(error)})
    # Copy only small host logs before deleting runtime state.
    for name in ("host-stdout.log","host-stderr.log"):
        src=ROOT+"/"+name
        if os.path.exists(src): shutil.copyfile(src, os.path.join(ART,name))
    cleanup()
print("done", flush=True)
