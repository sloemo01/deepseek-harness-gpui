import base64, json, os, select, secrets, shutil, signal, socket, subprocess, sys, time, urllib.request, urllib.error, pathlib
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-goal-plan-permission-residual'
home='/tmp/dsh57-gpp-home'
profile='/tmp/dsh57-gpp-profile'
workspace='/tmp/dsh57-gpp-runtime-workspace'
# Lane-owned fixed temp scope only; removed again by the outer validation cleanup.
for path in (home, profile, workspace):
    shutil.rmtree(path, ignore_errors=True)
    os.makedirs(path, exist_ok=True)
# The exact candidate's TypeScript tree is byte-identical to fleet55, so the
# immutable legacy payload generation key is unchanged. Seed the lane-private
# home with symlinks to the already materialized shared generation; rewrite only
# the small marker's paths. This avoids copying another ~700 MB payload tree.
generation_key='d1d6fde956ba7769e3b77646'
shared_generation=pathlib.Path('/tmp/dsh57-terminal-basic-lifecycle-payload-seed')/generation_key
lane_generation=pathlib.Path(home)/'legacy-plugin-payload'/generation_key
payload_seed={'generation_key':generation_key,'seeded':False}
if (shared_generation/'.dsh-payload-complete.json').exists() and (shared_generation/'node_modules').is_dir():
    lane_generation.mkdir(parents=True, exist_ok=True)
    for leaf in ('node_modules','package.json','package-lock.json'):
        target=shared_generation/leaf
        link=lane_generation/leaf
        if target.exists() and not link.exists():
            link.symlink_to(target, target_is_directory=target.is_dir())
    marker=json.loads((shared_generation/'.dsh-payload-complete.json').read_text())
    old_root=marker.get('root','')
    marker['root']=str(lane_generation)
    for package in marker.get('packages',[]):
        if isinstance(package.get('dir'),str):
            package['dir']=package['dir'].replace(old_root,str(lane_generation),1)
    (lane_generation/'.dsh-payload-complete.json').write_text(json.dumps(marker,indent=2)+'\n')
    payload_seed={'generation_key':generation_key,'seeded':True,'method':'symlinked shared node_modules plus path-rewritten marker','shared_generation':str(shared_generation),'lane_generation':str(lane_generation)}
# Mirror rust/crates/host/src/desktop_runtime.rs ensure_project_profile exactly for a lane-owned temp profile.
pathlib.Path(profile,'package.json').write_text(json.dumps({
  'name':'dsh-profile-desktop','private':True,'dependencies':{},
  'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}
}, indent=2)+'\n')
pathlib.Path(profile,'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
pathlib.Path(profile,'cordis.patch.yml').write_text('# validation patch layer\n[]\n')

class SpawnedChild:
    def __init__(self, pid):
        self.pid=pid; self.returncode=None
    def poll(self):
        if self.returncode is not None: return self.returncode
        try: waited,status=os.waitpid(self.pid,os.WNOHANG)
        except ChildProcessError: return self.returncode
        if waited==0: return None
        if os.WIFEXITED(status): self.returncode=os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status): self.returncode=128+os.WTERMSIG(status)
        else: self.returncode=status
        return self.returncode
    def wait(self,timeout):
        deadline=time.time()+timeout
        while time.time()<deadline:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        raise subprocess.TimeoutExpired(self.pid,timeout)

def kill_tree(pid):
    try: os.killpg(pid,signal.SIGTERM)
    except (ProcessLookupError,PermissionError): return
    deadline=time.time()+6
    while time.time()<deadline:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.1)
    try: os.killpg(pid,signal.SIGKILL)
    except (ProcessLookupError,PermissionError): pass

parent, child = socket.socketpair()
log=open(ART+'/logs/desktop-host.stderr.log','wb')
devnull=os.open(os.devnull,os.O_RDONLY)
actions=[
  (os.POSIX_SPAWN_DUP2,devnull,0),
  (os.POSIX_SPAWN_DUP2,log.fileno(),1),
  (os.POSIX_SPAWN_DUP2,log.fileno(),2),
  (os.POSIX_SPAWN_DUP2,child.fileno(),3),
]
launch_at=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
argv=['/Users/devin/dsh-fleet57-runtime/dsh','desktop-host','/Users/devin/dsh-central-baea',profile]
env={**os.environ,'DSH_HOME':home,'SSH_CONNECTION':'validation-no-browser-handoff'}
previous_cwd=os.getcwd()
try:
    os.chdir(workspace)
    pid=os.posix_spawn(argv[0],argv,env,file_actions=actions,setsid=True)
finally:
    os.chdir(previous_cwd)
    os.close(devnull)
child.close()
p=SpawnedChild(pid)
print(json.dumps({'pid':p.pid,'launch_at':launch_at,'binary':'/Users/devin/dsh-fleet57-runtime/dsh'}),flush=True)
secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
out={'pid':p.pid,'secret_shape_len':len(secret),'launch_at':launch_at,'payload_seed':payload_seed}
buf=b''; url=None; events=[]
try:
    deadline=time.time()+90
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
                out['fatal']=ev; out['events']=events
                pathlib.Path(ART+'/runtime-probe.json').write_text(json.dumps(out,indent=2,ensure_ascii=False))
                raise RuntimeError('host fatal')
    ready_at=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
    out.update({'events':events,'url':url,'poll':p.poll(),'ready_at':ready_at})
    print(json.dumps({'events':events,'url':url,'poll':p.poll(),'ready_at':ready_at}),flush=True)
    if not url: raise RuntimeError('host did not become ready')
    cookie='dsh-desktop-session='+secret
    def rpc(endpoint,args,rpcid):
        body=json.dumps({'type':'client-request','rpcId':rpcid,'method':endpoint,'payload':{'args':args}},ensure_ascii=False).encode()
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
        out['commands_list_missing_agent']=rpc('commands/list',{'agentId':'session-definitely-missing-gpp57'},'probe-list-missing')
        out['commands_execute_missing_agent']=rpc('commands/execute',{'agentId':'session-definitely-missing-gpp57','line':'/permission','submittedAttachments':[]},'probe-execute-missing')
        out['permission_catalog']=rpc('permissionPresets/catalog',{},'probe-permission-catalog')
        tests=[
          ('goal_create','/goal runtime probe'),
          ('goal_status','/goal'),
          ('goal_pause','/goal pause'),
          ('goal_resume','/goal resume'),
          ('goal_feff_edit','/goal edit\ufeffobjective'),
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
            time.sleep(.04)
        out['commands_list_after_execute']=rpc('commands/list',{'agentId':sid},'probe-list-after-execute')
        out['permission_presets_set']=rpc('permissionPresets/set',{'request':{'sessionId':sid,'preset':'workspace-write'}},'probe-permission-set')
        out['permission_presets_set_missing_session']=rpc('permissionPresets/set',{'request':{'sessionId':'session-definitely-missing-gpp57','preset':'read-only'}},'probe-permission-set-missing')
        out['session_projections']=rpc('session/projections',{'request':{'sessionId':sid}},'probe-projections')
        out['session_events']=rpc('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':300}},'probe-events')
    out['probe_end_at']=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
    pathlib.Path(ART+'/runtime-probe.json').write_text(json.dumps(out,indent=2,ensure_ascii=False))
    try: parent.sendall((json.dumps({'type':'shutdown'})+'\n').encode())
    except Exception: pass
    try: rc=p.wait(10)
    except subprocess.TimeoutExpired: rc=None
    print(json.dumps({'done':True,'pid':p.pid,'poll':p.poll(),'wait_rc':rc,'end_at':out.get('probe_end_at')}),flush=True)
finally:
    if p.poll() is None:
        kill_tree(p.pid)
        try: p.wait(4)
        except Exception: pass
    try: parent.close()
    except Exception: pass
    log.close()
    # If an exception happened before the normal write, preserve partial machine evidence.
    if not pathlib.Path(ART+'/runtime-probe.json').exists():
        out['probe_end_at']=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
        out['partial_due_to_exception']=True
        pathlib.Path(ART+'/runtime-probe.json').write_text(json.dumps(out,indent=2,ensure_ascii=False))
    for path in (home, profile, workspace):
        shutil.rmtree(path, ignore_errors=True)
