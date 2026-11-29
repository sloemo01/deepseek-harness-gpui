#!/usr/bin/env python3
"""Abrupt socket-close probe for TerminalAttachment Drop control-release broadcast."""
import socket, os, json, time, uuid, base64, struct, urllib.request
ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/terminal-basic-lifecycle-residual"
RUN = "/tmp/dsh48-terminal-basic-lifecycle-host"
LOG = os.path.join(ART, "runtime-attach-abort.jsonl")
def utc(): return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
def log(kind, data):
    with open(LOG, "a") as f: f.write(json.dumps({"t":utc(),"kind":kind,"data":data},sort_keys=True)+"\n")
ready=json.load(open(RUN+"/ready.json")); base=ready["url"].rstrip("/"); cookie=ready["cookie"]
def unary(endpoint,args):
    body=json.dumps({"type":"client-request","rpcId":str(uuid.uuid4()),"method":endpoint,"payload":{"args":args}}).encode()
    req=urllib.request.Request(f"{base}/api/{endpoint}",data=body,headers={"Cookie":cookie,"Content-Type":"application/json"},method="POST")
    with urllib.request.urlopen(req,timeout=20) as resp: envelope=json.loads(resp.read())
    result=envelope.get("result",{})
    if result.get("ok") is True: return result.get("value")
    raise RuntimeError(endpoint+" failed: "+json.dumps(result))
def ws_connect():
    hostport=base.split("://",1)[1]; host,port=hostport.split(":")
    sock=socket.create_connection((host,int(port)),timeout=10)
    key=base64.b64encode(os.urandom(16)).decode()
    sock.sendall((f"GET /api/remote.mux HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nCookie: {cookie}\r\nOrigin: {base}\r\n\r\n").encode())
    resp=b""
    while b"\r\n\r\n" not in resp: resp+=sock.recv(4096)
    if b"101" not in resp.split(b"\r\n",1)[0]: raise RuntimeError("websocket handshake failed")
    return sock
def ws_send(sock,obj):
    data=json.dumps(obj).encode(); ln=len(data); head=bytearray([0x81])
    if ln<126: head.append(0x80|ln)
    elif ln<65536: head.append(0x80|126); head+=struct.pack(">H",ln)
    else: head.append(0x80|127); head+=struct.pack(">Q",ln)
    mask=os.urandom(4); head+=mask
    sock.sendall(bytes(head)+bytes(b^mask[i%4] for i,b in enumerate(data)))
def ws_recv(sock,timeout=3):
    sock.settimeout(timeout)
    def readn(n):
        out=b""
        while len(out)<n:
            part=sock.recv(n-len(out))
            if not part: raise RuntimeError("websocket closed")
            out+=part
        return out
    b1,b2=readn(2); ln=b2&0x7f
    if ln==126: ln=struct.unpack(">H",readn(2))[0]
    elif ln==127: ln=struct.unpack(">Q",readn(8))[0]
    mask=readn(4) if b2&0x80 else None; data=readn(ln) if ln else b""
    if mask: data=bytes(b^mask[i%4] for i,b in enumerate(data))
    if b1&0xf in (9,10): return ws_recv(sock,timeout)
    if b1&0xf==8: raise RuntimeError("websocket close")
    return json.loads(data.decode())
def open_attach(sock,stream):
    ws_send(sock,{"type":"open","streamId":stream,"endpoint":"terminal/attach","payload":{"args":{"agentId":session,"id":term}}})
def wait_frame(sock,stream,timeout=5):
    end=time.time()+timeout
    while time.time()<end:
        msg=ws_recv(sock,max(.2,end-time.time()))
        if msg.get("streamId")==stream: return msg
    raise TimeoutError("frame timeout")
created=unary("session/create",{"request":{"cwd":RUN+"/workspace"}}); session=created["sessionId"]
term="attach-abort-probe"
unary("terminal/create",{"agentId":session,"request":{"id":term,"cols":80,"rows":24}})
a=ws_connect(); aid=str(uuid.uuid4()); open_attach(a,aid)
snapa=wait_frame(a,aid); log("a-snapshot",snapa)
b=ws_connect(); bid=str(uuid.uuid4()); open_attach(b,bid)
snapb=wait_frame(b,bid); log("b-snapshot",snapb)
# Drain the state frame A receives when B takes control.
a_states=[]
end=time.time()+1.0
while time.time()<end:
    try:
        msg=ws_recv(a,.25)
        if msg.get("streamId")==aid: a_states.append(msg)
    except Exception: pass
log("a-drained-before-abort",a_states)
# Abrupt TCP close: no protocol cancel and no websocket close frame. The mux socket-close
# path cancels then aborts the pump task, so Drop is the only terminal attachment cleanup path.
b.close()
log("b-tcp-closed",{})
observed=[]; deadline=time.time()+3.0
while time.time()<deadline:
    try:
        msg=ws_recv(a,.5)
        if msg.get("streamId")==aid:
            observed.append(msg)
            if (msg.get("value") or {}).get("type")=="state": break
    except socket.timeout: pass
    except Exception as error: log("a-read-error",{"error":str(error)}); break
log("a-after-abort",{"frames":observed,"state_broadcast":any((m.get("value") or {}).get("type")=="state" for m in observed)})
try:
    ws_send(a,{"type":"cancel","streamId":aid})
except Exception: pass
try: a.close()
except Exception: pass
try: unary("terminal/close",{"agentId":session,"id":term})
except Exception as error: log("cleanup-close-error",{"error":str(error)})
print(json.dumps({"state_broadcast":any((m.get("value") or {}).get("type")=="state" for m in observed),"frame_count":len(observed),"pre_abort_state_count":sum(1 for m in a_states if (m.get("value") or {}).get("type")=="state"),"pre_abort_frame_count":len(a_states)}))
