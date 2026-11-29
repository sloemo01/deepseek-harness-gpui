#!/usr/bin/env python3
"""Serialized fresh-runtime backend probe for fleet60 slash catalog backend corroboration.
Validation only: isolated /tmp profile, exact manifest binary, shared mkdir lock.
"""
import base64, datetime, hashlib, json, os, pathlib, secrets, select, shutil, signal, socket, subprocess, sys, time, urllib.error, urllib.request

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/slash-catalog-residual')
TMP=pathlib.Path('/tmp/dsh60-slash-catalog-runtime')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
BIN=pathlib.Path('/tmp/dshcentralrel-target/release/dsh')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
ACTIONS=ART/'logs/runtime-actions.jsonl'
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
WAIT_SECONDS=int(os.environ.get('DSH60_LOCK_WAIT_SECONDS','120'))

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def lock_owner():
    if not LOCK.exists(): return {'exists':False}
    out={'exists':True}
    for n in ('owner','pid'):
        try: out[n]=(LOCK/n).read_text(errors='replace')
        except Exception as e: out[n+'_error']=str(e)
    return out
def acquire_lock(wait_seconds):
    deadline=time.time()+wait_seconds; observations=[]; last=None
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            owner=f'lane=slash-catalog-residual\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid()))
            log('runtime_lock_acquired'); return True,observations
        except FileExistsError:
            cur=lock_owner(); cur['observed_at']=utc()
            key=cur.get('owner','')
            if key!=last:
                observations.append(cur); log('runtime_lock_observed',owner=key[:200]); last=key
            time.sleep(.5)
    log('runtime_lock_timeout',observation_count=len(observations))
    return False,observations
def release_lock():
    try:
        if (LOCK/'owner').exists() and 'lane=slash-catalog-residual' in (LOCK/'owner').read_text(errors='replace'):
            (LOCK/'owner').unlink(missing_ok=True); (LOCK/'pid').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
        else: log('runtime_lock_not_released_owner_changed')
    except Exception as e: log('runtime_lock_release_error',error=str(e))
def prepare():
    if TMP.exists(): shutil.rmtree(TMP)
    home=TMP/'home'; profile=home/'profiles/desktop'; install=TMP/'install'; workspace=TMP/'workspace'
    for p in (profile,install,workspace): p.mkdir(parents=True,exist_ok=True)
    (install/'package.json').write_text('{"name":"dsh-fleet60-slash-runtime-probe","private":true,"version":"0.0.0"}\n')
    (profile/'package.json').write_text('{\n  "name": "dsh-profile-desktop",\n  "private": true,\n  "dependencies": {},\n  "dsh": {"profile": {"bundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"]}}\n}\n')
    (profile/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (profile/'cordis.patch.yml').write_text('[]\n')
    return home,profile,install,workspace
def cleanup_tree(proc):
    if proc and proc.poll() is None:
        try: proc.terminate()
        except Exception: pass
        time.sleep(1)
    if proc and proc.poll() is None:
        try: proc.kill()
        except Exception: pass
    needle=str(TMP)
    for line in subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1] and int(parts[0])!=os.getpid():
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    result={'started_utc':utc(),'runtime_status':'not-started','probe_kind':'desktop-host-unary-command-plane'}
    manifest=json.loads(MANIFEST.read_text())
    verification={'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'binary':str(BIN),'sha256':sha(BIN),'manifest_sha256':manifest['files']['dsh']['sha256'],'size':BIN.stat().st_size,'manifest_size':manifest['files']['dsh']['size'],'mtime_epoch':BIN.stat().st_mtime,'mtime_local':datetime.datetime.fromtimestamp(BIN.stat().st_mtime).isoformat(),'verified_at':utc()}
    verification['sha256_matches']=verification['sha256']==verification['manifest_sha256']
    verification['size_matches']=verification['size']==verification['manifest_size']
    result['binary_verification']=verification
    if not verification['candidate_commit_matches'] or not verification['sha256_matches'] or not verification['size_matches']:
        result['runtime_status']='blocked-stale-or-mismatched-binary'; result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return result
    home,profile,install,workspace=prepare()
    ok,observations=acquire_lock(WAIT_SECONDS); result['lock_observations']=observations
    if not ok:
        result['runtime_status']='blocked-shared-runtime-lock-active'; result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); shutil.rmtree(TMP,ignore_errors=True); return result
    proc=None; parent=None
    try:
        secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
        parent, child = socket.socketpair()
        parent_keep=os.dup(parent.fileno()); parent.close()
        if child.fileno()!=3: os.dup2(child.fileno(),3)
        child.close(); parent=socket.socket(fileno=parent_keep)
        stderr=(ART/'logs/dsh-desktop-host.stderr.log').open('wb')
        env={**os.environ,'DSH_HOME':str(home)}
        launch_utc=utc()
        proc=subprocess.Popen([str(BIN),'desktop-host',str(install),str(profile)],stdout=stderr,stderr=stderr,pass_fds=(3,),env=env,close_fds=True)
        os.close(3)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(BIN),'argv':[str(BIN),'desktop-host',str(install),str(profile)]}
        log('launch',pid=proc.pid,launch_utc=launch_utc)
        parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
        buf=b''; url=None; events=[]; deadline=time.time()+60
        while time.time()<deadline and url is None:
            r,_,_=select.select([parent],[],[],1)
            if not r:
                if proc.poll() is not None: break
                continue
            chunk=parent.recv(65536)
            if not chunk: break
            buf+=chunk
            while b'\n' in buf:
                line,buf=buf.split(b'\n',1)
                try: ev=json.loads(line)
                except Exception: continue
                events.append(ev)
                if ev.get('type')=='ready': url=ev.get('url')
                if ev.get('type')=='fatal': raise RuntimeError('desktop host fatal: '+json.dumps(ev))
        result['host_events']=events; result['host_url_present']=bool(url)
        log('backend_ready',ready=bool(url),events=events)
        if not url: raise RuntimeError('desktop host did not become ready')
        cookie='dsh-desktop-session='+secret
        def rpc(endpoint,args,rpcid):
            body=json.dumps({'type':'client-request','rpcId':rpcid,'method':endpoint,'payload':{'args':args}}).encode()
            req=urllib.request.Request(url.rstrip('/')+'/api/'+endpoint,data=body,headers={'content-type':'application/json','cookie':cookie},method='POST')
            started=utc()
            try:
                with urllib.request.urlopen(req,timeout=15) as res:
                    raw=res.read(); parsed=json.loads(raw)
                    out={'status':res.status,'body':parsed,'started_utc':started,'finished_utc':utc()}
            except urllib.error.HTTPError as e:
                out={'status':e.code,'body':e.read().decode('utf-8','replace'),'started_utc':started,'finished_utc':utc()}
            except Exception as e:
                out={'exception':repr(e),'started_utc':started,'finished_utc':utc()}
            log('rpc',endpoint=endpoint,rpcid=rpcid,status=out.get('status'),exception=out.get('exception'))
            return out
        created=rpc('session/create',{'request':{'cwd':str(workspace)}},'slashcat60-create')
        result['session_create']=created
        sid=None
        try:
            if created['body']['result']['ok']:
                value=created['body']['result']['value']; sid=value.get('sessionId') or value.get('id')
        except Exception: pass
        result['session_id']=sid
        if sid:
            result['commands_list']=rpc('commands/list',{'agentId':sid},'slashcat60-list')
            result['command_results']={
              'goal_input':rpc('commands/execute',{'agentId':sid,'line':'/goal runtime probe','submittedAttachments':[]},'slashcat60-goal'),
              'compact_bare':rpc('commands/execute',{'agentId':sid,'line':'/compact','submittedAttachments':[]},'slashcat60-compact'),
              'unknown':rpc('commands/execute',{'agentId':sid,'line':'/definitely-not-a-command','submittedAttachments':[]},'slashcat60-unknown'),
            }
            result['session_events']=rpc('session/events',{'request':{'address':{'sessionId':sid},'maxMessages':200}},'slashcat60-events')
        result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=str(e); log('fatal',error=str(e))
    finally:
        try:
            if parent: parent.sendall((json.dumps({'type':'shutdown'})+'\n').encode())
        except Exception: pass
        time.sleep(.5)
        cleanup_tree(proc); release_lock(); shutil.rmtree(TMP,ignore_errors=True)
        result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return result
if __name__=='__main__': print(json.dumps(main(),indent=2,sort_keys=True))
