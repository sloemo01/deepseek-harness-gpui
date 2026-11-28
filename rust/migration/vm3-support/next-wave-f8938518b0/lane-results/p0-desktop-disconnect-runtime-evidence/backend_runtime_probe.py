#!/usr/bin/env python3
"""Launch one real Rust desktop-host child on the production fd-3 control channel.

This harness only replaces the supervising shell process for evidence capture:
it passes the same newline-delimited desktop-auth frame the GPUI shell passes,
records Host lifecycle events, and probes the authenticated unary HTTP surface.
It does not mock or synthesize product behavior.
"""
import base64, fcntl, json, os, select, shutil, signal, socket, subprocess, sys, time, urllib.request, urllib.error, uuid
from pathlib import Path

if len(sys.argv) != 5:
    raise SystemExit('usage: backend_runtime_probe.py <dsh-binary> <runtime-dir> <project-dir> <out-dir>')
binary, runtime_dir, project_dir, out_dir = map(Path, sys.argv[1:])
out_dir.mkdir(parents=True, exist_ok=True)
project_dir.mkdir(parents=True, exist_ok=True)
manifest = project_dir/'package.json'
if not manifest.exists():
    manifest.write_text(json.dumps({
      'name':'dsh-profile-desktop','private':True,'dependencies':{},
      'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}
    },indent=2)+'\n')
workspace = project_dir/'pnpm-workspace.yaml'
if not workspace.exists(): workspace.write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
patch = project_dir/'cordis.patch.yml'
if not patch.exists(): patch.write_text('[]\n')
secret = base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('=')
parent, child = socket.socketpair()
def move_socket_high(sock, minimum):
    if sock.fileno() >= minimum:
        return sock
    newfd = fcntl.fcntl(sock.fileno(), fcntl.F_DUPFD, minimum)
    sock.close()
    return socket.socket(fileno=newfd)
parent = move_socket_high(parent, 10)
child = move_socket_high(child, 11)
child_fd = child.fileno()
# subprocess closes non-passed descriptors before exec, so install the child
# socket at fd 3 in the parent and pass that exact descriptor instead of
# relying on a pre-exec dup whose product fd would be closed afterwards.
if child_fd != 3:
    os.dup2(child_fd, 3)
stdout = open(out_dir/'desktop-host.stdout.log','wb')
stderr = open(out_dir/'desktop-host.stderr.log','wb')
env = os.environ.copy()
env['DSH_HOME'] = str(out_dir/'home')
env['HOME'] = str(out_dir/'home')
env['DSH_DESKTOP_RUNTIME_DIR'] = str(runtime_dir)
Path(env['DSH_HOME']).mkdir(parents=True, exist_ok=True)
proc = subprocess.Popen(
  [str(binary),'desktop-host',str(runtime_dir),str(project_dir)],
  stdout=stdout, stderr=stderr, stdin=subprocess.DEVNULL,
  pass_fds=(3,),
  env=env, cwd=str(project_dir)
)
child.close()
try:
    os.close(3)
except OSError:
    pass
parent.setblocking(False)
auth = json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':')).encode()+b'\n'
parent.sendall(auth)
events=[]
buf=b''
ready=None
start=time.time()
while time.time()-start < 45:
    if proc.poll() is not None and not ready:
        break
    r,_,_=select.select([parent],[],[],0.25)
    if r:
        try: chunk=parent.recv(65536)
        except BlockingIOError: chunk=b''
        if not chunk: break
        buf += chunk
        while b'\n' in buf:
            line,buf=buf.split(b'\n',1)
            if not line: continue
            try: event=json.loads(line)
            except Exception: event={'malformed':line.decode(errors='replace')}
            events.append(event)
            if event.get('type')=='ready': ready=event
    if ready: break
(out_dir/'control-events.json').write_text(json.dumps(events,indent=2)+'\n')
probes=[]
def unary(endpoint,payload):
    rpc={'type':'client-request','rpcId':'probe-'+str(len(probes)+1),'method':endpoint,'payload':payload}
    url=ready['url'].rstrip('/')+'/api/'+endpoint
    req=urllib.request.Request(url,data=json.dumps(rpc).encode(),headers={'content-type':'application/json','cookie':'dsh-desktop-session='+secret},method='POST')
    try:
        with urllib.request.urlopen(req,timeout=10) as res:
            body=res.read().decode(errors='replace'); status=res.status
    except urllib.error.HTTPError as e:
        body=e.read().decode(errors='replace'); status=e.code
    except Exception as e:
        body=repr(e); status=None
    item={'endpoint':endpoint,'request':rpc,'http_status':status,'raw_body':body}
    try: item['json']=json.loads(body)
    except Exception: pass
    probes.append(item)
    return item
if ready:
    unary('settings/describe',{'args':{}})
    unary('workspace/initializeDefault',{'args':{}})
    created=unary('session/create',{'args':{'request':{'cwd':str(project_dir)}}})
    session_id=None
    try:
        value=created.get('json',{}).get('value')
        session_id=value.get('sessionId') or value.get('session_id')
    except Exception: pass
    if session_id:
        unary('session/prompt',{'args':{'request':{
          'requestId':str(uuid.uuid4()),'sessionId':session_id,'mode':'queue',
          'content':[{'type':'text','text':'Reply with a short markdown sample'}]
        }}})
    unary('session/events',{'args':{'request':{'address':{'sessionId':session_id or 'missing'},'maxMessages':1}}})
(out_dir/'unary-probes.json').write_text(json.dumps({'ready':ready,'probes':probes},indent=2)+'\n')
# Ask for an orderly shutdown, then give the child a short grace period.
try:
    parent.sendall(json.dumps({'type':'shutdown'},separators=(',',':')).encode()+b'\n')
except Exception: pass
try: proc.wait(timeout=8)
except subprocess.TimeoutExpired:
    proc.terminate()
    try: proc.wait(timeout=3)
    except subprocess.TimeoutExpired: proc.kill(); proc.wait()
stdout.close(); stderr.close()
summary={'pid':proc.pid,'exitcode':proc.returncode,'ready':ready,'events':events,'probe_count':len(probes),'binary':str(binary),'runtime_dir':str(runtime_dir),'project_dir':str(project_dir)}
(out_dir/'probe-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'exitcode':proc.returncode,'ready':ready is not None,'events':[e.get('type') for e in events],'probes':[(p['endpoint'],p['http_status']) for p in probes]},indent=2))
sys.exit(0 if ready else 70)
