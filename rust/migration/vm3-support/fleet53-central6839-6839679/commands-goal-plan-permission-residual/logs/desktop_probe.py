import os, socket, subprocess, json, base64, secrets, time, select, sys, urllib.request, urllib.error, pathlib
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/commands-goal-plan-permission-residual'
home='/tmp/dsh53-gpp-home'
profile=home+'/profiles/desktop'
workspace='/tmp/dsh53-gpp-runtime-workspace'
os.makedirs(workspace, exist_ok=True)
# Mirror rust/crates/host/src/desktop_runtime.rs ensure_project_profile exactly for a lane-owned temp profile.
os.makedirs(profile, exist_ok=True)
def write_missing(path, text):
    if not os.path.exists(path):
        with open(path,'x') as f: f.write(text)
write_missing(profile+'/package.json', json.dumps({
  'name':'dsh-profile-desktop','private':True,'dependencies':{},
  'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}
}, indent=2)+'\n')
write_missing(profile+'/pnpm-workspace.yaml', 'packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
write_missing(profile+'/cordis.patch.yml', '# Your patch layer for this dsh profile, applied after every bundle layer:\n# a top-level YAML array of loader patch entries (id-targeted config\n# overrides, disables, and insert lists; `!!js` expressions allowed).\n[]\n')
secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
parent, child = socket.socketpair()
parent_keep = os.dup(parent.fileno())
parent.close()
if child.fileno() != 3:
    os.dup2(child.fileno(), 3)
child.close()
parent = socket.socket(fileno=parent_keep)
log=open('/tmp/dsh53-desktop-host.stderr','wb')
launch_at=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
p=subprocess.Popen(['/Users/devin/dsh-fleet53-runtime/dsh','desktop-host','/Users/devin/dsh-central-baea',profile], stdout=log, stderr=log, pass_fds=(3,), env={**os.environ,'DSH_HOME':home}, close_fds=True)
os.close(3)
print(json.dumps({'pid':p.pid,'launch_at':launch_at}), flush=True)
parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
buf=b''; url=None; events=[]; deadline=time.time()+90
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
ready_at=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
print(json.dumps({'events':events,'url':url,'poll':p.poll(),'ready_at':ready_at}), flush=True)
if not url: sys.exit(3)
cookie='dsh-desktop-session='+secret
def rpc(endpoint,args,rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':endpoint,'payload':{'args':args}}).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+endpoint,data=body,headers={'content-type':'application/json','cookie':cookie},method='POST')
    try:
        with urllib.request.urlopen(req,timeout=20) as res:
            raw=res.read()
            try: parsed=json.loads(raw)
            except Exception: parsed=raw.decode('utf-8','replace')
            return {'status':res.status,'body':parsed}
    except urllib.error.HTTPError as e:
        return {'status':e.code,'body':e.read().decode('utf-8','replace')}
    except Exception as e:
        return {'exception':repr(e)}
out={'url':url,'pid':p.pid,'secret_shape_len':len(secret),'launch_at':launch_at,'ready_at':ready_at}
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
      ('goal_unknown_edit','/goal edit﻿objective'),
      ('goal_clear','/goal clear'),
      ('plan_on','/plan'),
      ('plan_off','/plan off'),
      ('permission_status','/permission'),
      ('permission_read_only','/permission read-only'),
      ('permission_feff','/permission ﻿'),
      ('permission_unknown','/permission not-a-preset'),
      ('unknown_command','/definitely-not-a-command'),
      ('plain_text','not a slash command'),
    ]
    out['command_results']={}
    for key,line in tests:
        out['command_results'][key]=rpc('commands/execute',{'agentId':sid,'line':line,'submittedAttachments':[]},'probe-'+key)
        time.sleep(.04)
    out['permission_presets_set']=rpc('permissionPresets/set',{'request':{'sessionId':sid,'preset':'read-only'}},'probe-permission-set')
    out['session_events']=rpc('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':300}},'probe-events')
out['probe_end_at']=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
pathlib.Path(ART+'/runtime-probe.json').write_text(json.dumps(out,indent=2,ensure_ascii=False))
try: parent.sendall((json.dumps({'type':'shutdown'})+'\n').encode())
except Exception: pass
time.sleep(1)
if p.poll() is None: p.terminate()
print(json.dumps({'done':True,'pid':p.pid,'poll':p.poll(),'end_at':out['probe_end_at']}), flush=True)
