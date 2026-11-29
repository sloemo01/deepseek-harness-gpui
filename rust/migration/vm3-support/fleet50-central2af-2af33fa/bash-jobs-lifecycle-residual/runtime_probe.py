#!/usr/bin/env python3
"""Serialized runtime probe: capture the production model-request tool payload.

No secrets are required or written. The probe only needs the request trace emitted
before the model network call. It launches no process until /tmp/dsh50-runtime-lock
is acquired and cleans its process tree before releasing that lock.
"""
import base64, hashlib, json, os, secrets, select, shutil, signal, socket, time, urllib.request, uuid
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/bash-jobs-lifecycle-residual')
TMP=Path('/tmp/dsh50-bash-jobs-runtime')
LOCK=Path('/tmp/dsh50-runtime-lock')
BIN=Path('/Users/devin/dsh-fleet50-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
RUNTIME_DIR='/Users/devin/repos/deepseek-harness'
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
LANE='bash-jobs-lifecycle-residual'

def utc(): return datetime.now(timezone.utc).isoformat()
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def log(result,kind,**data):
    row={'at':utc(),'kind':kind,**data}
    result['events'].append(row)
    (ART/'runtime-events.jsonl').write_text(''.join(json.dumps(x,separators=(',',':'))+'\n' for x in result['events']))
def jwrite(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
def acquire(max_seconds=420):
    start=time.time()
    while True:
        try:
            os.mkdir(LOCK)
            owner=f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner)
            return True,owner,time.time()-start
        except FileExistsError:
            try: owner=(LOCK/'owner').read_text()
            except Exception as e: owner='owner unreadable: '+repr(e)
            if time.time()-start>=max_seconds: return False,owner,time.time()-start
            time.sleep(1)
def release():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir()
    except OSError: pass
def descendants(root):
    rows=[]
    import subprocess
    ps=subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout
    for line in ps.splitlines():
        try: rows.append(tuple(map(int,line.split()[:2])))
        except Exception: pass
    kids={}
    for pid,ppid in rows: kids.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        pid=stack.pop()
        for child in kids.get(pid,[]): out.append(child); stack.append(child)
    return out
def kill_tree(pid,result):
    ids=descendants(pid)+[pid]
    log(result,'kill-tree',pids=ids)
    for target in ids:
        try: os.kill(target,signal.SIGTERM)
        except (ProcessLookupError,PermissionError): pass
    time.sleep(1.0)
    for target in ids:
        try:
            os.kill(target,0); os.kill(target,signal.SIGKILL)
        except (ProcessLookupError,PermissionError,OSError): pass

def main():
    result={'lane':LANE,'started_at':utc(),'events':[],'errors':[],'status':'running'}
    shutil.rmtree(TMP,ignore_errors=True)
    (TMP/'project').mkdir(parents=True,exist_ok=True)
    (TMP/'workspace').mkdir(parents=True,exist_ok=True)
    (TMP/'home').mkdir(parents=True,exist_ok=True)
    manifest=json.loads(MANIFEST.read_text())
    st=BIN.stat(); actual=sha(BIN); expected=manifest['binaries']['dsh']
    result['binary']={'path':str(BIN),'built_at':manifest.get('built_at'),'candidate_commit':manifest.get('candidate_commit'),'commit_matches':manifest.get('candidate_commit')==COMMIT,'sha256':actual,'manifest_sha256':expected['sha256'],'sha256_matches':actual==expected['sha256'],'size':st.st_size,'manifest_size':expected['size'],'size_matches':st.st_size==expected['size'],'verified_at':utc()}
    if not (result['binary']['commit_matches'] and result['binary']['sha256_matches'] and result['binary']['size_matches']):
        result['status']='blocked'; result['errors'].append('binary freshness verification failed'); jwrite('runtime-result.json',result); return 2
    ok,owner,waited=acquire()
    result['runtime_lock']={'path':str(LOCK),'acquired':ok,'waited_seconds':waited,'owner_observed_or_written':owner,'checked_at':utc()}
    if not ok:
        result['status']='blocked'; result['errors'].append('runtime lock remained held by another lane; no product process launched'); result['finished_at']=utc(); jwrite('runtime-result.json',result); return 75
    pid=None; parent=None
    try:
        (TMP/'project'/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (TMP/'project'/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        (TMP/'project'/'cordis.patch.yml').write_text('[]\n')
        secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
        parent,child=socket.socketpair(); cfd=child.fileno()
        env=dict(os.environ); env['DSH_HOME']=str(TMP/'home'); env['DSH_TOOL_TRACE_LOG']=str(TMP/'tool-chain-trace.jsonl'); env['NVIDIA_NIM_API_KEY']='fleet50-schema-probe-not-a-secret'
        outfd=os.open(TMP/'host-stdout.log',os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
        errfd=os.open(TMP/'host-stderr.log',os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
        result['launch_time']=utc(); log(result,'launch',binary=str(BIN))
        pid=os.posix_spawn(BIN,[str(BIN),'desktop-host',RUNTIME_DIR,str(TMP/'project')],env,file_actions=[(os.POSIX_SPAWN_DUP2,cfd,3),(os.POSIX_SPAWN_DUP2,outfd,1),(os.POSIX_SPAWN_DUP2,errfd,2)])
        os.close(outfd); os.close(errfd); child.close()
        buf=b''; base=None; authed=False
        def frame(timeout):
            nonlocal buf,base,authed
            deadline=time.time()+timeout
            while time.time()<deadline:
                if b'\n' in buf:
                    line,buf=buf.split(b'\n',1)
                    if line.strip(): return json.loads(line)
                ready,_,_=select.select([parent],[],[],1)
                if ready:
                    chunk=parent.recv(65536)
                    if not chunk: raise RuntimeError('control channel closed')
                    buf+=chunk
            raise TimeoutError('control frame timeout')
        deadline=time.time()+110
        while time.time()<deadline and base is None:
            fr=frame(max(1,deadline-time.time())); log(result,'control-frame',frame=fr)
            if fr.get('type')=='starting' and not authed:
                parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode()); authed=True
            elif fr.get('type')=='ready': base=fr['url'].rstrip('/'); result['ready_time']=utc()
            elif fr.get('type')=='fatal': raise RuntimeError('host fatal '+json.dumps(fr))
        if base is None: raise TimeoutError('host ready timeout')
        cookie='dsh-desktop-session='+secret
        def unary(endpoint,args,timeout=20):
            body=json.dumps({'type':'client-request','rpcId':str(uuid.uuid4()),'method':endpoint,'payload':{'args':args}}).encode()
            req=urllib.request.Request(base+'/api/'+endpoint,data=body,headers={'Cookie':cookie,'Content-Type':'application/json'},method='POST')
            with urllib.request.urlopen(req,timeout=timeout) as resp: envelope=json.loads(resp.read())
            out=envelope.get('result',{})
            if out.get('ok') is True: return out.get('value')
            raise RuntimeError(endpoint+' failed '+json.dumps(out))
        created=unary('session/create',{'request':{'cwd':str(TMP/'workspace')}})
        sid=created['sessionId']; log(result,'session-create',session_id=sid)
        unary('session/prompt',{'request':{'requestId':'bg-schema-probe','sessionId':sid,'mode':'queue','content':[{'type':'text','text':'Do not use tools; reply with the word ready.'}],'clientTimeZone':'UTC'}})
        log(result,'session-prompt',session_id=sid)
        trace=TMP/'tool-chain-trace.jsonl'; model_line=None
        deadline=time.time()+50
        while time.time()<deadline and model_line is None:
            if trace.exists():
                for line in trace.read_text(errors='replace').splitlines():
                    try:
                        row=json.loads(line)
                        if row.get('event')=='model_request': model_line=row; break
                    except Exception: pass
            if model_line is None: time.sleep(.5)
        if model_line is None: raise TimeoutError('model_request trace timeout')
        tools=model_line.get('facts',{}).get('tools') or []
        names=[t.get('function',{}).get('name') or t.get('name') for t in tools if isinstance(t,dict)]
        bash=next((t for t in tools if isinstance(t,dict) and (t.get('function',{}).get('name') or t.get('name'))=='bash'),{})
        fn=bash.get('function',bash)
        params=fn.get('parameters') or {}
        props=(params.get('properties') if isinstance(params,dict) else {}) or {}
        result['model_request_analysis']={
          'trace_time':utc(),'tool_count':len(tools),'tool_names':names,
          'has_job_output':'job_output' in names,'has_job_list':'job_list' in names,'has_job_kill':'job_kill' in names,
          'bash_parameter_keys':sorted(props.keys()),'bash_has_run_in_background':'run_in_background' in props,'bash_has_workdir':'workdir' in props,
          'bash_timeout_description':(props.get('timeoutMs') or {}).get('description'),
          'bash_run_in_background_description':(props.get('run_in_background') or {}).get('description'),
          'bash_output_schema':fn.get('output_schema') or fn.get('outputSchema') or bash.get('output_schema') or bash.get('outputSchema'),
        }
        result['status']='completed'
        log(result,'model-request-captured',analysis=result['model_request_analysis'])
        # Preserve the small exact trace; it contains schemas and lengths, not secrets/message bodies.
        shutil.copyfile(trace,ART/'runtime-tool-chain-trace.jsonl')
    except Exception as e:
        result['status']='error'; result['errors'].append(repr(e)); log(result,'error',error=repr(e))
    finally:
        if parent:
            try: parent.close()
            except Exception: pass
        if pid:
            kill_tree(pid,result)
            try: os.waitpid(pid,0)
            except Exception: pass
        for name in ('host-stdout.log','host-stderr.log'):
            src=TMP/name
            if src.exists() and src.stat().st_size < 512*1024: shutil.copyfile(src,ART/name)
        release(); log(result,'lock-released')
        shutil.rmtree(TMP,ignore_errors=True)
        result['finished_at']=utc(); jwrite('runtime-result.json',result)
    return 0 if result['status']=='completed' else 1

if __name__=='__main__': raise SystemExit(main())
