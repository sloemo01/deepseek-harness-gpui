import os, socket, json, base64, secrets, time, select, sys, urllib.request, urllib.error, signal

ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/commands-goal-plan-permission-residual'
home='/tmp/dsh47-gpp-home'
profile=home+'/profiles/desktop'
workspace='/tmp/dsh47-gpp-runtime-workspace'
os.makedirs(workspace, exist_ok=True)
os.makedirs(profile, exist_ok=True)
# Mirror dsh_host::desktop_runtime::ensure_project_profile without product-source writes.
def write_missing(path, text):
    if not os.path.exists(path):
        with open(path, 'w') as f: f.write(text)
write_missing(profile+'/package.json', '{\n  "name": "dsh-profile-desktop",\n  "private": true,\n  "dependencies": {},\n  "dsh": {\n    "profile": {\n      "bundles": [\n        "@deepseek-ai/dsh-base",\n        "@deepseek-ai/dsh-web-app"\n      ]\n    }\n  }\n}\n')
write_missing(profile+'/pnpm-workspace.yaml', 'packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
write_missing(profile+'/cordis.patch.yml', '# validation profile patch\n[]\n')

class SpawnedChild:
    def __init__(self, pid):
        self.pid=pid; self.returncode=None
    def poll(self):
        if self.returncode is not None: return self.returncode
        try: waited,status=os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError: return self.returncode
        if waited==0: return None
        if os.WIFEXITED(status): self.returncode=os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status): self.returncode=128+os.WTERMSIG(status)
        else: self.returncode=status
        return self.returncode
    def terminate(self):
        try: os.killpg(self.pid, signal.SIGTERM)
        except (ProcessLookupError, PermissionError): pass

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())

secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
parent, child = socket.socketpair()
child_fd=child.fileno()
log=open('/tmp/dsh47-desktop-host.stderr','wb')
devnull=os.open(os.devnull, os.O_RDONLY)
argv=['/Users/devin/dsh-fleet47-runtime/dsh','desktop-host','/Users/devin/dsh41-integrated-build',profile]
env={**os.environ,'DSH_HOME':home,'RUST_LOG':os.environ.get('RUST_LOG','info')}
actions=[
    (os.POSIX_SPAWN_DUP2, devnull, 0),
    (os.POSIX_SPAWN_DUP2, log.fileno(), 1),
    (os.POSIX_SPAWN_DUP2, log.fileno(), 2),
    (os.POSIX_SPAWN_DUP2, child_fd, 3),
]
previous=os.getcwd()
try:
    os.chdir(workspace)
    pid=os.posix_spawn(argv[0], argv, env, file_actions=actions, setsid=True)
finally:
    os.chdir(previous); os.close(devnull); child.close()
p=SpawnedChild(pid)
print(json.dumps({'pid':p.pid,'launch_at':utc()}))

# Read newline-delimited host events. Send the private credential in response
# to the production `starting` frame, exactly as the supervising desktop shell.
buf=b''; url=None; events=[]; sent_auth=False; deadline=time.time()+75
while time.time()<deadline and url is None:
    r,_,_=select.select([parent],[],[],1)
    if not r:
        if p.poll() is not None: break
        continue
    chunk=parent.recv(65536)
    if not chunk: break
    buf += chunk
    while b'\n' in buf:
        line,buf=buf.split(b'\n',1)
        try: ev=json.loads(line)
        except Exception: continue
        events.append(ev)
        if ev.get('type')=='starting' and not sent_auth:
            parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
            sent_auth=True
        if ev.get('type')=='ready': url=ev.get('url')
        if ev.get('type')=='fatal':
            print(json.dumps({'fatal':ev,'events':events})); sys.exit(2)
print(json.dumps({'events':events,'url':url,'poll':p.poll(),'sent_auth':sent_auth}))
if not url: sys.exit(3)
cookie='dsh-desktop-session='+secret

def rpc(endpoint,args,rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':endpoint,'payload':{'args':args}}).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+endpoint,data=body,headers={'content-type':'application/json','cookie':cookie},method='POST')
    try:
        with urllib.request.urlopen(req,timeout=15) as res:
            return {'status':res.status,'body':json.loads(res.read())}
    except urllib.error.HTTPError as e:
        return {'status':e.code,'body':e.read().decode('utf-8','replace')}
    except Exception as e:
        return {'exception':repr(e)}

out={'url':url,'pid':p.pid,'secret_shape_len':len(secret),'launched_at':utc()}
created=rpc('session/create',{'request':{'cwd':workspace}},'probe-create')
out['session_create']=created
sid=None
try:
    if created['body']['result']['ok']:
        sid=created['body']['result']['value'].get('sessionId') or created['body']['result']['value'].get('id')
except Exception: pass
out['session_id']=sid
if sid:
    out['commands_list']=rpc('commands/list',{'agentId':sid},'probe-list')
    tests=[
      ('goal_create','/goal runtime probe'),
      ('goal_status','/goal'),
      ('goal_pause','/goal pause'),
      ('goal_resume','/goal resume'),
      ('goal_unknown_edit','/goal edit\ufeffobjective'),
      ('goal_clear','/goal clear'),
      ('plan_on','/plan'),
      ('plan_off','/plan off'),
      ('permission_status','/permission'),
      ('permission_read_only','/permission read-only'),
      ('permission_feff','/permission \ufeff'),
      ('permission_unknown','/permission not-a-preset'),
      ('unknown_command','/definitely-not-a-command'),
      ('plain_text','not a slash command'),
    ]
    out['command_results']={}
    for key,line in tests:
        out['command_results'][key]=rpc('commands/execute',{'agentId':sid,'line':line,'submittedAttachments':[]},'probe-'+key)
        time.sleep(.03)
    out['permission_presets_set']=rpc('permissionPresets/set',{'request':{'sessionId':sid,'preset':'read-only'}},'probe-permission-set')
    out['session_events']=rpc('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':300}},'probe-events')
open(ART+'/runtime-probe.json','w').write(json.dumps(out,indent=2,ensure_ascii=False))
try: parent.sendall((json.dumps({'type':'shutdown'})+'\n').encode())
except Exception: pass
time.sleep(1)
if p.poll() is None: p.terminate()
time.sleep(.3)
print(json.dumps({'done':True,'pid':p.pid,'poll':p.poll()}))
