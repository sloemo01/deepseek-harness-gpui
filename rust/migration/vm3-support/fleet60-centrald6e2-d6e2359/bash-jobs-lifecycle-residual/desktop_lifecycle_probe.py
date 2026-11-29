#!/usr/bin/env python3
"""Lane-local controlled desktop-host admission probe. Assumes this lane already owns /tmp/dsh60-runtime-lock."""
import base64, json, os, select, shutil, signal, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-jobs-lifecycle-residual')
BIN='/tmp/dshcentralrel-target/release/dsh'
RUNTIME_REPO='/Users/devin/dsh-central-baea'
LOCK=Path('/tmp/dsh60-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def write(name,obj):
    (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n' if not isinstance(obj,str) else obj)

def rpc(base, endpoint, args, cookie, rid, timeout=20):
    body=json.dumps({'type':'client-request','rpcId':rid,'method':endpoint,'payload':{'args':args}},separators=(',',':')).encode()
    req=urllib.request.Request(base.rstrip('/')+'/api/'+endpoint,data=body,headers={'content-type':'application/json','cookie':cookie},method='POST')
    started=utc()
    try:
        with urllib.request.urlopen(req,timeout=timeout) as res:
            text=res.read().decode('utf-8','replace'); status=res.status
    except urllib.error.HTTPError as e:
        text=e.read().decode('utf-8','replace'); status=e.code
    out={'endpoint':endpoint,'rpcId':rid,'started_at':started,'finished_at':utc(),'http_status':status,'body_text':text}
    try: out['body_json']=json.loads(text)
    except Exception as e: out['body_json_error']=str(e)
    return out

def kill_tree(proc):
    if proc.poll() is not None: return
    proc.terminate()
    try: proc.wait(timeout=5); return
    except subprocess.TimeoutExpired: pass
    proc.kill()
    try: proc.wait(timeout=3)
    except subprocess.TimeoutExpired: pass

def main():
    owner=(LOCK/'owner').read_text() if (LOCK/'owner').exists() else ''
    if 'lane=bash-jobs-lifecycle-residual' not in owner:
        raise SystemExit('lane does not own runtime lock; refusing launch')
    tmp=Path(tempfile.mkdtemp(prefix='dsh60-jobs-desktop-',dir='/tmp'))
    proc=None; parent=None
    result={'started_at':utc(),'runtime_status':'started'}
    try:
        home=tmp/'home'; profile=home/'profiles/desktop'; workspace=tmp/'workspace'
        profile.mkdir(parents=True); workspace.mkdir(parents=True)
        (profile/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (profile/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        (profile/'cordis.patch.yml').write_text('- id: agent-default-model\n  config:\n    provider: nvidia-nim\n    model: moonshotai/kimi-k3.1-pro\n')
        parent,child=socket.socketpair()
        parent_fd=os.dup(parent.fileno()); parent.close()
        if child.fileno()!=3: os.dup2(child.fileno(),3)
        child.close(); parent=socket.socket(fileno=parent_fd)
        env=os.environ.copy(); env['DSH_HOME']=str(home); env.setdefault('DSH_BROWSER_MODEL','nvidia/nemotron-3.5-bolt-e4b'); env.setdefault('DSH_BROWSER_MODEL_PROVIDER','nvidia-nim')
        launch=utc()
        stderr=open(tmp/'host.stderr.log','wb')
        proc=subprocess.Popen([BIN,'desktop-host',RUNTIME_REPO,str(profile)],stdin=subprocess.DEVNULL,stdout=stderr,stderr=stderr,pass_fds=(3,),env=env,cwd=str(workspace),close_fds=True)
        os.close(3)
        result['launch']={'at':launch,'pid':proc.pid,'argv':[BIN,'desktop-host',RUNTIME_REPO,str(profile)],'cwd':str(workspace)}
        secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('=')
        cookie='dsh-desktop-session='+secret
        parent.sendall((json.dumps({'type':'desktop-auth','secret':secret})+'\n').encode())
        buf=b''; events=[]; ready=None; deadline=time.time()+75
        while time.time()<deadline and ready is None:
            r,_,_=select.select([parent],[],[],1)
            if not r:
                if proc.poll() is not None: raise RuntimeError('desktop-host exited before ready')
                continue
            chunk=parent.recv(65536)
            if not chunk: break
            buf+=chunk
            while b'\n' in buf:
                line,buf=buf.split(b'\n',1)
                try: ev=json.loads(line)
                except Exception: continue
                events.append(ev)
                if ev.get('type')=='ready': ready=ev
                if ev.get('type')=='fatal': raise RuntimeError('desktop-host fatal '+json.dumps(ev))
        result['control_events']=events
        if not ready: raise RuntimeError('desktop-host did not become ready')
        result['ready_at']=utc(); base=ready['url']
        created=rpc(base,'session/create',{'request':{'cwd':str(workspace)}},cookie,'jobs58life-create')
        result['session_create']=created
        value=(((created.get('body_json') or {}).get('result') or {}).get('value') or {})
        sid=value.get('sessionId') or value.get('id')
        result['session_id_present']=bool(sid)
        if not sid: raise RuntimeError('session/create failed')
        prompt_text=(
 'Use tools in exactly this order and do not use any other tools. Do not merely describe the calls. '
 '1. bash command exactly printf completion-marker, description Start completion job, run_in_background true. '
 '2. bash command exactly sh -c \'sleep 987654 & wait\', description Start process tree job, run_in_background true. '
 '3. job_list. '
 '4. job_output for the process tree job only, wait false. '
 '5. job_kill for the process tree job with reason lifecycle probe. '
 '6. job_output for the process tree job, wait true timeout_ms 5000. '
 '7. job_output for the completion job, wait true timeout_ms 5000. '
 '8. job_list. '
 'Then finish with a concise report including exact visible outputs and job ids.'
)
        prompt_args={'request':{'requestId':'jobs58life-prompt','sessionId':sid,'mode':'queue','content':[{'type':'text','text':prompt_text}],'clientTimeZone':'UTC'}}
        result['prompt']=rpc(base,'session/prompt',prompt_args,cookie,'jobs58life-prompt')
        pages=[]; saw_terminal=False; saw_tool=False
        deadline=time.time()+150
        while time.time()<deadline and not (saw_terminal and saw_tool):
            args={'request':{'address':{'kind':'session','sessionId':sid},'maxMessages':300,'turnWindow':{'minMessages':300,'minTurns':4}}}
            page=rpc(base,'session/events',args,cookie,'jobs58life-events-'+str(len(pages)+1))
            pages.append(page)
            value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
            evs=[]
            for rec in value.get('records') or []:
                ev=rec.get('event') if isinstance(rec,dict) else None
                if ev: evs.append(ev)
            kinds=[ev.get('type') for ev in evs]
            saw_tool=saw_tool or any(k in ('tool/call','tool/result') for k in kinds)
            saw_terminal=saw_terminal or any(k in ('turn/end','turn/error') for k in kinds)
            if saw_terminal and (saw_tool or len(pages)>=4): break
            time.sleep(2)
        result['event_pages']=pages
        final=pages[-1] if pages else {}
        value=(((final.get('body_json') or {}).get('result') or {}).get('value') or {})
        evs=[]
        for rec in value.get('records') or []:
            ev=rec.get('event') if isinstance(rec,dict) else None
            if ev: evs.append(ev)
        result['process_tree_probe_before_shutdown']={'at':utc(),'ps_sleep_987654':subprocess.run(['sh','-c','ps -axo pid,ppid,command | grep "sleep 987654" | grep -v grep || true'],capture_output=True,text=True).stdout}
        result['analysis']={
          'event_count':len(evs),
          'event_kinds':[ev.get('type') for ev in evs],
          'tool_call_count':sum(1 for ev in evs if ev.get('type')=='tool/call'),
          'tool_result_count':sum(1 for ev in evs if ev.get('type')=='tool/result'),
          'bash_call_count':sum(1 for ev in evs if ev.get('type')=='tool/call' and (ev.get('data') or {}).get('name')=='bash'),
          'request_headers':[ev for ev in evs if ev.get('type')=='request/header'],
          'saw_terminal':saw_terminal,
          'saw_tool':saw_tool,
        }
        result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=repr(e)
    finally:
        try:
            if parent: parent.sendall(b'{"type":"shutdown"}\n')
        except Exception: pass
        time.sleep(.5)
        if proc: kill_tree(proc)
        if parent:
            try: parent.close()
            except Exception: pass
        stderr_path=tmp/'host.stderr.log'
        if stderr_path.exists(): (ART/'desktop-host.stderr.log').write_bytes(stderr_path.read_bytes()[:200000])
        shutil.rmtree(tmp,ignore_errors=True)
        result['finished_at']=utc()
        write('desktop-lifecycle-result.json',result)
    return 0 if result.get('runtime_status')=='completed' else 1
if __name__=='__main__': sys.exit(main())
