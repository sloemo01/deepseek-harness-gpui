from pathlib import Path
import signal
import os, socket, subprocess, json, base64, secrets, time, select, sys, urllib.request, urllib.error
home='/tmp/dsh46-gpp-home'
profile=home+'/profiles/desktop'
os.makedirs('/tmp/dsh46-gpp-runtime-workspace', exist_ok=True)
# Initialize only the lane-owned temp profile, mirroring ensure_project_profile.
os.makedirs(profile, exist_ok=True)
for name, data in {
 'package.json': '{\n  "name": "dsh-profile-desktop",\n  "private": true,\n  "dependencies": {},\n  "dsh": {\n    "profile": {\n      "bundles": [\n        "@deepseek-ai/dsh-base",\n        "@deepseek-ai/dsh-web-app"\n      ]\n    }\n  }\n}\n',
 'pnpm-workspace.yaml': 'packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n',
 'cordis.patch.yml': '# Your patch layer for this dsh profile, applied after every bundle layer:\n# a top-level YAML array of loader patch entries (id-targeted config\n# overrides, disables, and insert lists; `!!js` expressions allowed).\n[]\n',
}.items():
 p=Path(profile)/name
 if not p.exists(): p.write_text(data)
secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
parent, child = socket.socketpair()
# Move the child end onto fd 3 before spawn without destroying the parent end.
parent_keep = os.dup(parent.fileno())
parent.close()
if child.fileno() != 3:
    os.dup2(child.fileno(), 3)
child.close()
parent = socket.socket(fileno=parent_keep)
log=open('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/commands-goal-plan-permission-residual/logs/desktop-host.stderr.log','wb')
p=subprocess.Popen(['/Users/devin/dsh-fleet46-runtime/dsh','desktop-host','/Users/devin/dsh41-integrated-build',profile], stdout=log, stderr=log, pass_fds=(3,), env={**os.environ,'DSH_HOME':home}, close_fds=True, start_new_session=True)
os.close(3)
print(json.dumps({'pid':p.pid,'launch_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())}))
parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
# Read newline-delimited host events until ready/fatal.
buf=b''; url=None; events=[]; deadline=time.time()+60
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
        if ev.get('type')=='ready': url=ev.get('url')
        if ev.get('type')=='fatal':
            print(json.dumps({'fatal':ev,'events':events})); sys.exit(2)
print(json.dumps({'events':events,'url':url,'poll':p.poll()}))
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
out={'url':url,'pid':p.pid,'secret_shape_len':len(secret),'launched_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())}
created=rpc('session/create',{'request':{'cwd':'/tmp/dsh46-gpp-runtime-workspace'}},'probe-create')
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
      ('goal_unknown_edit','/goal edit﻿objective'),
      ('goal_clear','/goal clear'),
      ('plan_on','/plan'),
      ('plan_off','/plan off'),
      ('permission_status','/permission'),
      ('permission_read_only','/permission read-only'),
      ('permission_feff','/permission ﻿'),
      ('permission_unknown','/permission not-a-preset'),
      ('permission_danger','/permission danger-full-access'),
      ('permission_workspace_write','/permission workspace-write'),
      ('unknown_command','/definitely-not-a-command'),
      ('plain_text','not a slash command'),
    ]
    out['command_results']={}
    for key,line in tests:
        out['command_results'][key]=rpc('commands/execute',{'agentId':sid,'line':line,'submittedAttachments':[]},'probe-'+key)
        time.sleep(.03)
    out['permission_presets_set']=rpc('permissionPresets/set',{'request':{'sessionId':sid,'preset':'read-only'}},'probe-permission-set')
    out['session_events']=rpc('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':300}},'probe-events')
open('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/commands-goal-plan-permission-residual/runtime-probe.json','w').write(json.dumps(out,indent=2,ensure_ascii=False))
# Ask host to shut down cleanly.
try: parent.sendall((json.dumps({'type':'shutdown'})+'\n').encode())
except Exception: pass
time.sleep(1)
if p.poll() is None:
    try: os.killpg(p.pid, signal.SIGTERM)
    except Exception: p.terminate()
print(json.dumps({'done':True,'pid':p.pid,'poll':p.poll()}))
