#!/usr/bin/env python3
"""Drive the fleet46 dsh desktop-host backend for one foreground bash probe."""
import socket, subprocess, os, json, time, base64, secrets, uuid, select, signal, shutil

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-foreground-env-cwd"
LOG = os.path.join(ART, "runtime-events.jsonl")
DSH = "/Users/devin/dsh-fleet46-runtime/dsh"
STAMP = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
ROOT = f"/tmp/dsh46-bash-desktop-{STAMP}"
RUNTIME_DIR = "/Users/devin/dsh41-integrated-build"
PROJECT_DIR = ROOT + "/project"
WS_DIR = ROOT + "/workspace"
DSH_HOME_DIR = ROOT + "/harness-home"
USER_HOME_DIR = ROOT + "/user-home"
for d in (PROJECT_DIR, WS_DIR, DSH_HOME_DIR, USER_HOME_DIR): os.makedirs(d, exist_ok=True)

events = []
def log(kind, data):
    events.append({"t": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "kind": kind, "data": data})
    with open(LOG, "w") as f:
        for e in events: f.write(json.dumps(e, separators=(",", ":")) + "\n")

def cleanup():
    shutil.rmtree(ROOT, ignore_errors=True)

with open(PROJECT_DIR + "/package.json", "w") as f:
    json.dump({"name":"dsh-profile-project","private":True,"dependencies":{},"dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}, f, indent=2)
    f.write("\n")
open(PROJECT_DIR + "/pnpm-workspace.yaml", "w").write("packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n")
open(PROJECT_DIR + "/cordis.patch.yml", "w").write("[]\n")

secret = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip("=")
parent, child = socket.socketpair(); cfd = child.fileno()
env = dict(os.environ)
env["DSH_HOME"] = DSH_HOME_DIR
env["HOME"] = USER_HOME_DIR
out_fd = os.open(ROOT + "/host-stdout.log", os.O_WRONLY|os.O_CREAT|os.O_TRUNC, 0o644)
err_fd = os.open(ROOT + "/host-stderr.log", os.O_WRONLY|os.O_CREAT|os.O_TRUNC, 0o644)
launch_ts = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
pid = os.posix_spawn(DSH, [DSH, "desktop-host", RUNTIME_DIR, PROJECT_DIR], env,
    file_actions=[(os.POSIX_SPAWN_DUP2,cfd,3),(os.POSIX_SPAWN_DUP2,out_fd,1),(os.POSIX_SPAWN_DUP2,err_fd,2)])
os.close(out_fd); os.close(err_fd); child.close()
log("launch", {"pid":pid,"launch_timestamp":launch_ts,"binary":DSH,"workspace":WS_DIR,"dsh_home":DSH_HOME_DIR,"user_home":USER_HOME_DIR})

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
    log("ready",{"url":base,"time":time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())})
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
    command = "python3 -c 'print(\"X\"*64100)'; printf '\\nMARKERS\\nPWD='; pwd; printf '\\nDSH_ENV_BEGIN\\n'; env | grep '^DSH_' | sort; printf 'DSH_ENV_END\\n'; sleep 5"
    prompt=(
      "Use the bash tool exactly once, then answer DONE. Run this command verbatim, without changing any character:\n"
      + command + "\n"
      + "Use description \"Probe shell environment and truncation\" and timeoutMs 1000. Do not use any other tool."
    )
    log("probe-request",{"command":command,"prompt":prompt})
    accepted=unary("session/prompt",{"request":{"requestId":"bash-probe-1","sessionId":sid,"mode":"queue","content":[{"type":"text","text":prompt}],"clientTimeZone":"UTC"}})
    log("session-prompt",accepted)

    def page():
        return unary("session/events",{"request":{"address":{"kind":"session","sessionId":sid},"maxMessages":1000}},timeout=30)
    settled=False; final=None
    deadline=time.time()+180
    while time.time()<deadline and not settled:
        try: final=page()
        except Exception as e: log("page-error",{"error":str(e)}); time.sleep(2); continue
        for rec in (final.get("records",[]) if isinstance(final,dict) else []):
            ev=rec.get("event",rec)
            if ev.get("type")=="turn/end": settled=True
        if not settled: time.sleep(2)
    log("settled",{"settled":settled,"time":time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())})
    final=page(); log("session-events-page",final)
    compact=[]
    for rec in (final.get("records",[]) if isinstance(final,dict) else []):
        ev=rec.get("event",rec)
        row={"seq":ev.get("seq"),"type":ev.get("type"),"time":ev.get("time")}
        data=ev.get("data") or {}
        if ev.get("type")=="request/header":
            row["data"]=data
        elif ev.get("type")=="tool/call":
            row.update({"name":data.get("name"),"callId":data.get("callId"),"arguments":data.get("arguments")})
        elif ev.get("type")=="tool/result":
            msg=data.get("message") or {}
            row.update({"callId":msg.get("toolCallId"),"isError":msg.get("isError"),"meta":data.get("meta"),"error":data.get("error"),"content":msg.get("content"),"value":data.get("value")})
        elif ev.get("type") in ("turn/end","assistant/message"):
            row["data"]=data
        compact.append(row)
    with open(os.path.join(ART,"runtime-bash-durable-events.json"),"w") as f: json.dump(compact,f,indent=2)
    log("probe-complete",{"settled":settled})
finally:
    try: parent.close()
    except Exception: pass
    try: os.kill(pid,signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    try:
        if waitpid_nohang() is None: os.kill(pid,signal.SIGKILL)
    except Exception: pass
    for name in ("host-stdout.log","host-stderr.log"):
        src=ROOT+"/"+name
        if os.path.exists(src): shutil.copyfile(src, os.path.join(ART,name))
    cleanup()
print("done", flush=True)
