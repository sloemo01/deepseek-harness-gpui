#!/usr/bin/env python3
"""Lane-specific terminal lifecycle probes over the exact desktop Host wire protocol."""
import socket, os, json, time, uuid, base64, hashlib, struct, urllib.request, threading, sys, signal, subprocess

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual"
RUN = "/tmp/dsh58-terminal-basic-lifecycle-host"
LOG = os.path.join(ART, "runtime-lifecycle-probes.jsonl")
MODE = sys.argv[1] if len(sys.argv) > 1 else "main"
events = []
def utc(): return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
def log(kind, data):
    events.append({"t": utc(), "kind": kind, "data": data})
    with open(LOG, "a") as f:
        f.write(json.dumps(events[-1], sort_keys=True) + "\n")

ready = json.load(open(RUN + "/ready.json"))
base = ready["url"].rstrip("/")
cookie = ready["cookie"]

def unary_raw(endpoint, args, timeout=30):
    rpc_id = str(uuid.uuid4())
    body = json.dumps({"type":"client-request","rpcId":rpc_id,"method":endpoint,"payload":{"args":args}}).encode()
    req = urllib.request.Request(f"{base}/api/{endpoint}", data=body,
        headers={"Cookie":cookie,"Content-Type":"application/json"}, method="POST")
    start = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            envelope = json.loads(resp.read())
        result = envelope.get("result", {})
        end = time.monotonic()
        if result.get("ok") is True:
            return {"ok": True, "value": result.get("value"), "start": start, "end": end, "duration_ms": round((end-start)*1000,3)}
        return {"ok": False, "error": result, "start": start, "end": end, "duration_ms": round((end-start)*1000,3)}
    except Exception as error:
        end = time.monotonic()
        return {"ok": False, "exception": str(error), "start": start, "end": end, "duration_ms": round((end-start)*1000,3)}

def unary(endpoint, args):
    result = unary_raw(endpoint, args)
    if not result["ok"]:
        raise RuntimeError(endpoint + " failed: " + json.dumps(result))
    return result["value"]

def ws_connect():
    hostport = base.split("://",1)[1]; host, port = hostport.split(":")
    sock = socket.create_connection((host,int(port)),timeout=20)
    key = base64.b64encode(os.urandom(16)).decode()
    sock.sendall((f"GET /api/remote.mux HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nCookie: {cookie}\r\nOrigin: {base}\r\n\r\n").encode())
    resp=b""
    while b"\r\n\r\n" not in resp: resp += sock.recv(4096)
    if b"101" not in resp.split(b"\r\n",1)[0]: raise RuntimeError("websocket handshake failed")
    return sock

def ws_send(sock,obj):
    data=json.dumps(obj).encode(); ln=len(data); head=bytearray([0x81])
    if ln<126: head.append(0x80|ln)
    elif ln<65536: head.append(0x80|126); head += struct.pack(">H",ln)
    else: head.append(0x80|127); head += struct.pack(">Q",ln)
    mask=os.urandom(4); head += mask
    sock.sendall(bytes(head)+bytes(b^mask[i%4] for i,b in enumerate(data)))

def ws_recv(sock,timeout=20):
    sock.settimeout(timeout)
    def readn(n):
        out=b""
        while len(out)<n:
            part=sock.recv(n-len(out))
            if not part: raise RuntimeError("websocket closed")
            out += part
        return out
    b1,b2=readn(2); ln=b2&0x7f
    if ln==126: ln=struct.unpack(">H",readn(2))[0]
    elif ln==127: ln=struct.unpack(">Q",readn(8))[0]
    mask=readn(4) if b2&0x80 else None; data=readn(ln) if ln else b""
    if mask: data=bytes(b^mask[i%4] for i,b in enumerate(data))
    if b1&0xf == 8: raise RuntimeError("websocket close")
    if b1&0xf in (9,10): return ws_recv(sock,timeout)
    return json.loads(data.decode())

if MODE == "postrestart":
    session = open(RUN + "/session-id.txt").read().strip()
    listed = unary("terminal/list", {"sessionId": session})
    log("postrestart-list", {"session": session, "terminals": listed})
    print(json.dumps({"postrestart_count": len(listed), "ids": [x.get("id") for x in listed]}))
    raise SystemExit

created = unary("session/create", {"request": {"cwd": RUN + "/workspace"}})
session = created["sessionId"]
open(RUN + "/session-id.txt","w").write(session)
log("session-create", created)

# Roster/watch cleanup and ordering probe.
sock = ws_connect(); watch_id=str(uuid.uuid4()); frames=[]
ws_send(sock,{"type":"open","streamId":watch_id,"endpoint":"terminal/watch","payload":{"args":{"sessionId":session}}})
def read_one(timeout=8):
    deadline=time.time()+timeout
    while time.time()<deadline:
        try: msg=ws_recv(sock,timeout=max(1,deadline-time.time()))
        except Exception as error: log("watch-read-error",{"error":str(error)}); return None
        if msg.get("streamId")==watch_id:
            frames.append(msg); log("watch-frame",msg); return msg
    return None
initial=read_one()
ids_created=[]
for tid in ["order-a","order-b","order-c"]:
    info=unary("terminal/create",{"agentId":session,"request":{"id":tid,"cols":80,"rows":24}})
    ids_created.append(info["id"]); read_one(timeout=3)
listed=unary("terminal/list",{"sessionId":session})
list_ids=[x["id"] for x in listed]
log("ordering-probe",{"created_order":ids_created,"list_order":list_ids,"matches":list_ids==ids_created})
closed_b=unary("terminal/close",{"agentId":session,"id":"order-b"})
read_one(timeout=3)
after_b=unary("terminal/list",{"sessionId":session})
log("explicit-close-list-probe",{"close":closed_b,"ids_after":[x["id"] for x in after_b]})
try: ws_send(sock,{"type":"cancel","streamId":watch_id}); sock.close()
except Exception: pass

# Exited-terminal close retention probe: write exit through attach, then close after exited.
term="exited-close-probe"
info=unary("terminal/create",{"agentId":session,"request":{"id":term,"cols":80,"rows":24}})
asock=ws_connect(); aid=str(uuid.uuid4()); aframes=[]
ws_send(asock,{"type":"open","streamId":aid,"endpoint":"terminal/attach","payload":{"args":{"agentId":session,"id":term}}})
# Consume snapshot.
while True:
    msg=ws_recv(asock,10)
    if msg.get("streamId")==aid:
        aframes.append(msg)
        if (msg.get("value") or {}).get("type")=="snapshot": break
ws_send(asock,{"type":"item","streamId":aid,"value":{"type":"write","sequence":1,"data":"exit 7\n","typed":True}})
deadline=time.time()+10; exited=None
while time.time()<deadline:
    try: msg=ws_recv(asock,timeout=max(1,deadline-time.time()))
    except Exception: break
    if msg.get("streamId")!=aid: continue
    aframes.append(msg)
    value=msg.get("value") or {}
    info_value=value.get("info") or {}
    if info_value.get("state")=="exited" or value.get("state")=="exited": exited=msg; break
# If no explicit state frame shape matched, use list as the authoritative process state.
for _ in range(20):
    rows=unary("terminal/list",{"sessionId":session})
    row=next((x for x in rows if x["id"]==term),None)
    if row and row.get("state")=="exited": exited=exited or {"listed":row}; break
    time.sleep(.2)
log("exited-state-probe",{"observed":exited is not None,"frame":exited,"listed":row})
try: ws_send(asock,{"type":"cancel","streamId":aid}); asock.close()
except Exception: pass
close_exited=unary("terminal/close",{"agentId":session,"id":term})
after_exit_close=unary("terminal/list",{"sessionId":session})
log("exited-close-cleanup",{"close":close_exited,"remaining_ids":[x["id"] for x in after_exit_close]})

# Close/create overlap probe. Multiple short offsets distinguish close-before-create rejection
# from the intended overlapping-create case; any surviving id after both calls is a leak.
races=[]
for index in range(16):
    tid=f"race-{index}"
    holder={}
    def do_create():
        holder["create"]=unary_raw("terminal/create",{"agentId":session,"request":{"id":tid,"cols":80,"rows":24}},timeout=20)
    thread=threading.Thread(target=do_create)
    thread.start()
    time.sleep([0,.001,.003,.007][index%4])
    close=unary_raw("terminal/close",{"agentId":session,"id":tid},timeout=20)
    thread.join(timeout=20)
    create=holder.get("create",{"ok":False,"exception":"create thread timeout"})
    rows=unary("terminal/list",{"sessionId":session})
    surviving=[x for x in rows if x["id"]==tid]
    cleanup=None; after_cleanup=None
    if surviving:
        cleanup=unary_raw("terminal/close",{"agentId":session,"id":tid},timeout=20)
        after_cleanup=[x["id"] for x in unary("terminal/list",{"sessionId":session})]
    races.append({"id":tid,"offset_ms":[0,1,3,7][index%4],"create":create,"close":close,"surviving":surviving,"cleanup":cleanup,"after_cleanup":after_cleanup,"close_finished_before_create":close.get("end",0)<create.get("end",0)})
    log("race-iteration",races[-1])
leaks=[r for r in races if r["surviving"]]
earlycloses=sum(1 for r in races if r["close_finished_before_create"])
log("race-summary",{"iterations":len(races),"leak_count":len(leaks),"close_finished_before_create_count":earlycloses,"leak_ids":[r["id"] for r in leaks]})

# Restart setup: leave one running terminal retained, then terminate the Host process.
restart_term="restart-retained-probe"
unary("terminal/create",{"agentId":session,"request":{"id":restart_term,"cols":80,"rows":24}})
before_restart=unary("terminal/list",{"sessionId":session})
host_pid=int(ready.get("pid"))
children=subprocess.run(["ps","-axo","pid,ppid,command"],capture_output=True,text=True).stdout
child_rows=[]
for line in children.splitlines()[1:]:
    parts=line.strip().split(None,2)
    if len(parts)>=3 and parts[1] == str(host_pid):
        child_rows.append({"pid": int(parts[0]), "command": parts[2]})
log("pre-restart",{"terminal_ids":[x["id"] for x in before_restart],"host_pid":host_pid,"direct_child_processes":child_rows,"process_table_excerpt":"\n".join(line for line in children.splitlines() if str(host_pid) in line or 'zsh' in line or 'bash' in line)[-2000:]})
os.kill(host_pid,signal.SIGTERM)
deadline=time.time()+12; alive=True
while time.time()<deadline:
    if subprocess.run(["kill","-0",str(host_pid)],capture_output=True).returncode!=0:
        alive=False; break
    time.sleep(.25)
child_survivors=[]
for row in child_rows:
    alive_deadline=time.time()+3
    while time.time()<alive_deadline:
        if subprocess.run(["kill","-0",str(row["pid"])],capture_output=True).returncode!=0:
            break
        time.sleep(.1)
    if subprocess.run(["kill","-0",str(row["pid"])],capture_output=True).returncode==0:
        child_survivors.append(row)
log("host-sigterm-wait",{"host_pid":host_pid,"alive_after_wait":alive,"direct_child_survivors":child_survivors,"direct_child_survivor_count":len(child_survivors),"child_grace_ms":3000})
print(json.dumps({"leaks":len(leaks),"early_close_responses":earlycloses,"session":session,"direct_child_survivor_count":len(child_survivors)}))
