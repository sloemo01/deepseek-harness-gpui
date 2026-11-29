#!/usr/bin/env python3
"""fleet60 goal/plan/permission runtime probe. Validation only; expects caller to hold /tmp/dsh60-runtime-lock."""
import base64, hashlib, json, os, re, select, signal, socket, subprocess, sys, tempfile, time, shutil
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-goal-plan-permission-residual')
BIN=Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
RUNTIME_REPO='/Users/devin/dsh-central-baea'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
    return h.hexdigest()
def logline(fp,obj): fp.write(json.dumps(obj,ensure_ascii=False)+'\n'); fp.flush()
def request(url,endpoint,args,cookie,rpcid):
    p=urlparse(url); conn=HTTPConnection(p.hostname,p.port,timeout=20)
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':endpoint,'payload':{'args':args}},separators=(',',':'),ensure_ascii=False).encode()
    started=utc()
    try:
        conn.request('POST','/api/'+endpoint,body=body,headers={'content-type':'application/json','cookie':cookie,'host':p.netloc})
        res=conn.getresponse(); data=res.read(); finished=utc()
        out={'endpoint':endpoint,'request_body':json.loads(body),'started_at':started,'finished_at':finished,'http_status':res.status,'http_reason':res.reason,'headers':dict(res.getheaders()),'body_text':data.decode('utf-8','replace')}
    except Exception as e:
        out={'endpoint':endpoint,'request_body':json.loads(body),'started_at':started,'finished_at':utc(),'transport_exception':repr(e)}
    finally:
        conn.close()
    try: out['body_json']=json.loads(out.get('body_text',''))
    except Exception as e: out['body_json_error']=str(e)
    return out
class SpawnedChild:
    def __init__(self,pid): self.pid=pid; self.returncode=None
    def poll(self):
        if self.returncode is not None: return self.returncode
        try: waited,status=os.waitpid(self.pid,os.WNOHANG)
        except ChildProcessError: return self.returncode
        if waited==0: return None
        self.returncode=os.WEXITSTATUS(status) if os.WIFEXITED(status) else (128+os.WTERMSIG(status) if os.WIFSIGNALED(status) else status)
        return self.returncode
    def wait(self,timeout):
        end=time.time()+timeout
        while time.time()<end:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        raise subprocess.TimeoutExpired(self.pid,timeout)
def kill_tree(pid):
    try: os.killpg(pid,signal.SIGTERM)
    except (ProcessLookupError,PermissionError): return
    end=time.time()+8
    while time.time()<end:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.1)
    try: os.killpg(pid,signal.SIGKILL)
    except (ProcessLookupError,PermissionError): pass

def main():
    ART.mkdir(parents=True,exist_ok=True)
    ev=open(ART/'logs/runtime-evidence.jsonl','w')
    manifest=json.loads(MANIFEST.read_text())
    actual=sha256(BIN); st=BIN.stat()
    facts={'path':str(BIN),'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_matches':manifest.get('candidate_commit')==CANDIDATE,'built_at':manifest.get('built_at'),'sha256':actual,'manifest_sha256':manifest['files']['dsh']['sha256'],'sha256_matches':actual==manifest['files']['dsh']['sha256'],'size':st.st_size,'mtime_epoch':st.st_mtime,'verified_at':utc()}
    logline(ev,{'type':'binary_facts','at':utc(),**facts})
    if not facts['candidate_matches'] or not facts['sha256_matches']: raise SystemExit('stale/mismatched binary')
    head=subprocess.check_output(['git','-C',RUNTIME_REPO,'rev-parse','HEAD'],text=True).strip()
    logline(ev,{'type':'runtime_repo_head','at':utc(),'head':head,'exact_candidate_match':head==CANDIDATE})
    if head!=CANDIDATE: raise SystemExit('runtime worktree is not exact candidate')
    temp=Path(tempfile.mkdtemp(prefix='dsh60-gpp-runtime-',dir='/tmp'))
    project=temp/'project'; workspace=temp/'workspace'; home=temp/'home'
    for p in (project,workspace,home): p.mkdir(parents=True,exist_ok=True)
    # Lane-private home seeded by symlinks to the immutable pre-materialized payload backing store; never copied to artifacts.
    key='0fbfbaab0731e7a9442e6a3a'; backing=Path('/Users/devin/.dsh/legacy-plugin-payload')/key; marker=backing/'.dsh-payload-complete.json'
    seeded=False
    if marker.exists():
        local=home/'legacy-plugin-payload'/key; local.mkdir(parents=True,exist_ok=True)
        for name in ('node_modules','package.json','package-lock.json'):
            if (backing/name).exists() and not (local/name).exists(): (local/name).symlink_to(backing/name,target_is_directory=(backing/name).is_dir())
        report=json.loads(marker.read_text()); old=report.get('root'); new=str(local); report['root']=new
        for pkg in report.get('packages',[]):
            if isinstance(pkg.get('dir'),str) and isinstance(old,str): pkg['dir']=pkg['dir'].replace(old,new,1)
        (local/'.dsh-payload-complete.json').write_text(json.dumps(report,separators=(',',':')))
        seeded=True
    (project/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project/'cordis.patch.yml').write_text('[]\n')
    stdout=open(temp/'host.stdout.log','wb'); stderr=open(temp/'host.stderr.log','wb')
    parent,child=socket.socketpair(); child_fd=child.fileno(); launch_at=utc()
    argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(project)]
    env=os.environ.copy(); env['DSH_HOME']=str(home); env['RUST_LOG']=env.get('RUST_LOG','info'); env.setdefault('DSH_BROWSER_MODEL','nvidia/nemotron-3.5-bolt-e4b'); env.setdefault('DSH_BROWSER_MODEL_PROVIDER','nvidia-nim'); env['SSH_CONNECTION']='validation-no-browser-handoff'
    devnull=os.open(os.devnull,os.O_RDONLY)
    actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stdout.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
    oldcwd=os.getcwd()
    try: os.chdir(workspace); pid=os.posix_spawn(str(BIN),argv,env,file_actions=actions,setsid=True)
    finally: os.chdir(oldcwd); os.close(devnull)
    proc=SpawnedChild(pid); child.close(); buf=b''
    logline(ev,{'type':'launch','at':launch_at,'argv':argv,'pid':pid,'payload_seed_corrected':seeded})
    def line(deadline):
        nonlocal buf
        while b'\n' not in buf:
            left=deadline-time.time()
            if left<=0: return None
            r,_,_=select.select([parent],[],[],min(5,left))
            if not r: continue
            chunk=parent.recv(65536)
            if not chunk: return b''
            buf+=chunk
        x,buf=buf.split(b'\n',1); return x+b'\n'
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
    ready=None; events=[]; errors=[]
    try:
        deadline=time.time()+75
        while time.time()<deadline and ready is None:
            x=line(deadline)
            if x is None: errors.append('control timeout before ready'); break
            if not x: errors.append('control closed before ready'); break
            try: event=json.loads(x)
            except Exception: event={'malformed':x.decode('utf-8','replace')}
            events.append(event); logline(ev,{'type':'control_event','at':utc(),'event':event})
            if event.get('type')=='starting':
                parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode()); logline(ev,{'type':'sent_desktop_auth','at':utc(),'secret_redacted':True})
            elif event.get('type')=='ready': ready=event
            elif event.get('type')=='fatal': errors.append('fatal '+json.dumps(event)); break
        if ready is None: raise RuntimeError('host did not become ready: '+repr(errors or events[-3:]))
        ready_at=utc(); base=ready['url'].rstrip('/'); logline(ev,{'type':'ready','at':ready_at,'url':base})
        exchanges=[]
        def unary(endpoint,args,rpcid):
            x=request(base,endpoint,args,cookie,rpcid); exchanges.append(x); logline(ev,{'type':'http_exchange','at':utc(),'exchange':x}); return x
        create=unary('session/create',{'request':{'cwd':str(workspace)}},'gpp60-create')
        val=((create.get('body_json') or {}).get('result') or {}).get('value') or {}; sid=val.get('sessionId') or val.get('id')
        if not sid: raise RuntimeError('session/create failed: '+create.get('body_text','<no body>'))
        catalog=unary('permissionPresets/catalog',{},'gpp60-permission-catalog')
        projections_initial=unary('session/projections',{'request':{'sessionId':sid}},'gpp60-projections-initial')
        list_live=unary('commands/list',{'agentId':sid},'gpp60-list-live')
        missing_id='session-00000000-0000-0000-0000-000000000000'
        list_stale=unary('commands/list',{'agentId':missing_id},'gpp60-list-stale')
        perm_set=unary('permissionPresets/set',{'request':{'sessionId':sid,'preset':'workspace-write'}},'gpp60-permission-set')
        cases=[
            ('permission-empty','/permission'),
            ('permission-feff','/permission \ufeff'),
            ('permission-switch-readonly','/permission read-only'),
            ('permission-switch-workspace','/permission workspace-write'),
            ('goal-create','/goal fleet60 runtime objective'),
            ('plan-on','/plan'),
            ('plan-off','/plan off'),
        ]
        command_results={}
        for label,text in cases:
            command_results[label]=unary('commands/execute',{'agentId':sid,'line':text,'submittedAttachments':[]},'gpp60-'+label)
        projections_after=unary('session/projections',{'request':{'sessionId':sid}},'gpp60-projections-after')
        list_after=unary('commands/list',{'agentId':sid},'gpp60-list-after')
        events_ex=unary('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':300}},'gpp60-events')
        records=(((events_ex.get('body_json') or {}).get('result') or {}).get('value') or {}).get('records') or []
        kinds=[]; command_done=[]; domain=[]
        for row in records:
            event=(row or {}).get('event') or {}; typ=event.get('type') or event.get('kind'); kinds.append(typ)
            if typ=='command/done': command_done.append(event)
            if typ in ('goal/change','plan/mode','permission/preset','sandbox/mode','approval/policy'): domain.append({'type':typ,'seq':event.get('seq'),'data':event.get('data')})
        def result_of(x): return (x.get('body_json') or {}).get('result')
        def value_of(x):
            r=result_of(x) or {}; return r.get('value')
        names=[]
        lv=value_of(list_live)
        if isinstance(lv,list): names=[row.get('name') for row in lv if isinstance(row,dict)]
        analysis={
            'session_id_present':bool(sid),'command_names':names,
            'stale_commands_list_result':result_of(list_stale),
            'permission_set_http_status':perm_set.get('http_status'),'permission_set_body':perm_set.get('body_text'),'permission_set_result':result_of(perm_set),
            'initial_permission_projection':(((value_of(projections_initial) or {}).get('values') or {}).get('permissions') if isinstance(value_of(projections_initial),dict) else None),
            'after_permission_projection':(((value_of(projections_after) or {}).get('values') or {}).get('permissions') if isinstance(value_of(projections_after),dict) else None),
            'command_results':{k:{'http_status':v.get('http_status'),'result':result_of(v),'body_text':v.get('body_text')} for k,v in command_results.items()},
            'commands_list_after_result':result_of(list_after),
            'event_kinds':kinds,'domain_events':domain,'command_done_events':command_done,
        }
        (ART/'runtime-results.json').write_text(json.dumps({'runtime_status':'completed','binary':facts,'launch_at':launch_at,'ready_at':ready_at,'analysis':analysis,'finished_at':utc()},indent=2,ensure_ascii=False)+'\n')
        parent.sendall(b'{"type":"shutdown"}\n'); logline(ev,{'type':'sent_shutdown','at':utc()})
        try: rc=proc.wait(timeout=15)
        except subprocess.TimeoutExpired: rc=None
        logline(ev,{'type':'process_exit','at':utc(),'returncode':rc})
        summary=json.loads((ART/'runtime-results.json').read_text()); summary['shutdown_returncode']=rc; (ART/'runtime-results.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
        return 0
    except Exception as e:
        (ART/'runtime-results.json').write_text(json.dumps({'runtime_status':'error','error':repr(e),'control_events':events,'errors':errors,'binary':facts,'launch_at':launch_at,'finished_at':utc()},indent=2,ensure_ascii=False)+'\n')
        raise
    finally:
        if proc.poll() is None:
            kill_tree(proc.pid)
            try: proc.wait(timeout=5)
            except Exception: pass
        try: parent.close()
        except Exception: pass
        stdout.close(); stderr.close()
        for name in ('host.stdout.log','host.stderr.log'):
            src=temp/name
            if src.exists():
                data=re.sub(rb'\?token=[A-Za-z0-9_-]+',b'?token=<redacted-runtime-token>',src.read_bytes())
                (ART/'logs'/name).write_bytes(data[:512*1024])
        shutil.rmtree(temp,ignore_errors=True); ev.close()
if __name__=='__main__': sys.exit(main())
