#!/usr/bin/env python3
"""Foreground bash cwd/env/truncation oracle-text runtime probe for fleet47.

Uses the exact candidate desktop-host binary through its production fd-3 control
socket. Acquires /tmp/dsh47-runtime-lock atomically and never steals another
lane's lock. Secret API keys are inherited only in process memory and are never
written to artifacts.
"""
import base64, hashlib, json, os, re, select, shutil, signal, socket, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/bash-foreground-env-cwd')
BIN=Path('/Users/devin/dsh-fleet47-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet47-runtime/build-manifest.json')
RUNTIME_REPO='/Users/devin/dsh41-integrated-build'
LOCK=Path('/tmp/dsh47-runtime-lock')
PROBE_COMMAND="python3 -c 'print(\"X\"*64100)'; printf '\\nMARKERS\\nPWD='; pwd; printf '\\nDSH_ENV_BEGIN\\n'; env | grep '^DSH_' | sort; printf 'DSH_ENV_END\\n'"
PROMPT=(
    'Use the bash tool exactly once, then answer DONE. Run this command verbatim, without changing any character:\n'
    + PROBE_COMMAND +
    '\nUse description "Probe shell environment and truncation". Do not use any other tool.'
)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def logline(fp,obj): fp.write(json.dumps(obj,ensure_ascii=False)+'\n'); fp.flush()
def sha256(path):
    m=hashlib.sha256()
    with open(path,'rb') as f:
        for b in iter(lambda:f.read(1024*1024),b''): m.update(b)
    return m.hexdigest()
def request(url,endpoint,args,cookie,rpc_id,timeout=25):
    parsed=urlparse(url); conn=HTTPConnection(parsed.hostname,parsed.port,timeout=timeout)
    body=json.dumps({'type':'client-request','rpcId':rpc_id,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
    started=utc(); conn.request('POST',f'/api/{endpoint}',body=body,headers={'content-type':'application/json','cookie':cookie,'host':parsed.netloc})
    response=conn.getresponse(); data=response.read(); finished=utc()
    out={'endpoint':endpoint,'request_body':json.loads(body),'started_at':started,'finished_at':finished,'http_status':response.status,'http_reason':response.reason,'headers':dict(response.getheaders()),'body_text':data.decode('utf-8','replace')}
    try: out['body_json']=json.loads(out['body_text'])
    except Exception as e: out['body_json_error']=str(e)
    conn.close(); return out
class SpawnedChild:
    def __init__(self,pid): self.pid=pid; self.returncode=None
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
        end=time.time()+timeout
        while time.time()<end:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        raise subprocess.TimeoutExpired(self.pid,timeout)
def kill_tree(pid):
    try: os.killpg(pid,signal.SIGTERM)
    except (ProcessLookupError,PermissionError): pass
    end=time.time()+8
    while time.time()<end:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.1)
    try: os.killpg(pid,signal.SIGKILL)
    except (ProcessLookupError,PermissionError): pass

def acquire_lock_or_block(evidence,facts,wait_seconds=600):
    deadline=time.time()+wait_seconds; attempts=[]; last_owner_text=None; last_log=0.0
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            at=utc()
            (LOCK/'owner').write_text(f'lane=bash-foreground-env-cwd acquired={at} pid={os.getpid()}\n')
            (LOCK/'pid').write_text(str(os.getpid())+'\n')
            logline(evidence,{'type':'runtime_lock_acquired','at':at,'pid':os.getpid(),'attempt_count':len(attempts)+1})
            return at,attempts
        except FileExistsError:
            owner={}
            for name in ('owner','pid'):
                try: owner[name]=(LOCK/name).read_text().strip()
                except Exception: pass
            owner_text=json.dumps(owner,sort_keys=True)
            now=time.time()
            if owner_text!=last_owner_text or now-last_log>=10:
                row={'at':utc(),'owner':owner}
                attempts.append(row)
                logline(evidence,{'type':'runtime_lock_busy',**row})
                last_owner_text=owner_text; last_log=now
            time.sleep(0.02)
    summary={'status':'blocked','blocked_reason':'runtime lock held continuously by other lanes','lock_attempts':attempts,'at':utc(),'binary_facts':facts}
    (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
    logline(evidence,{'type':'runtime_blocked','at':utc(),**summary})
    return None,attempts

def extract_events(page):
    value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
    events=[]
    for rec in value.get('records') or []:
        ev=rec.get('event') if isinstance(rec,dict) else None
        if ev: events.append(ev)
    return events,value

def text_of_tool_result(ev):
    content=(((ev.get('data') or {}).get('message') or {}).get('content'))
    if isinstance(content,str): return content
    parts=[]
    if isinstance(content,list):
        for block in content:
            if isinstance(block,dict) and isinstance(block.get('text'),str): parts.append(block['text'])
    return ''.join(parts)

def main():
    ART.mkdir(parents=True,exist_ok=True)
    evidence=open(ART/'runtime-evidence.jsonl','w')
    manifest=json.loads(MANIFEST.read_text()); actual=sha256(BIN); st=BIN.stat()
    facts={'path':str(BIN),'manifest_path':str(MANIFEST),'manifest_candidate_commit':manifest.get('candidate_commit'),'manifest_validation_head':manifest.get('validation_head'),'manifest_built_at':manifest.get('built_at'),'manifest_dsh_sha256':manifest['binaries']['dsh']['sha256'],'actual_sha256':actual,'actual_size':st.st_size,'actual_mtime_epoch':st.st_mtime,'verified_exact_manifest_match':manifest.get('candidate_commit')==CANDIDATE and manifest.get('validation_head')==CANDIDATE and manifest['binaries']['dsh']['sha256']==actual and manifest['binaries']['dsh']['size']==st.st_size}
    logline(evidence,{'type':'binary_facts','at':utc(),**facts})
    if not facts['verified_exact_manifest_match']:
        evidence.close(); raise SystemExit('stale/mismatched runtime binary')
    lock_at,attempts=acquire_lock_or_block(evidence,facts)
    if lock_at is None:
        evidence.close(); return 3
    temp_root=Path(tempfile.mkdtemp(prefix='dsh47-bash-foreground-',dir='/tmp'))
    proc=None; parent=None; stdout=None; stderr=None
    analysis={'probe_command':PROBE_COMMAND}
    launch_at=None; ready_at=None; rc=None
    try:
        project=temp_root/'project'; workspace=temp_root/'workspace'
        project.mkdir(parents=True); workspace.mkdir(parents=True)
        (project/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        (project/'cordis.patch.yml').write_text('# validation patch layer\n[]\n')
        stdout=open(temp_root/'host.stdout.log','wb'); stderr=open(temp_root/'host.stderr.log','wb')
        parent,child=socket.socketpair(); child_fd=child.fileno(); devnull=os.open(os.devnull,os.O_RDONLY)
        argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(project)]
        env=os.environ.copy(); env.pop('DSH_HOME',None); env['RUST_LOG']=env.get('RUST_LOG','info')
        actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stdout.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
        old=os.getcwd(); launch_at=utc()
        try:
            os.chdir(workspace)
            pid=os.posix_spawn(str(BIN),argv,env,file_actions=actions,setsid=True)
        finally:
            os.chdir(old); os.close(devnull); child.close()
        proc=SpawnedChild(pid)
        logline(evidence,{'type':'launch','at':launch_at,'argv':argv,'pid':pid,'cwd':str(workspace),'repo':RUNTIME_REPO,'harness_home':'default ~/.dsh shared cache','fd3_control_channel':'posix-spawn-dup2','api_key_envs_present':{k:(k in env) for k in ('NVIDIA_NIM_API_KEY','DEEPSEEK_API_KEY')}})
        secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
        buf=b''; ready=None
        def read_line(deadline):
            nonlocal buf
            while b'\n' not in buf:
                left=deadline-time.time()
                if left<=0: return None
                r,_,_=select.select([parent],[],[],min(5,left))
                if not r: continue
                chunk=parent.recv(65536)
                if not chunk: return b''
                buf+=chunk
            line,buf=buf.split(b'\n',1); return line+b'\n'
        deadline=time.time()+75
        while time.time()<deadline and ready is None:
            line=read_line(deadline)
            if line is None or line==b'': raise RuntimeError('host control channel closed before ready')
            event=json.loads(line); logline(evidence,{'type':'control_event','at':utc(),'event':event})
            if event.get('type')=='starting':
                parent.sendall(json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':')).encode()+b'\n')
                logline(evidence,{'type':'sent_desktop_auth','at':utc(),'secret_redacted':True})
            elif event.get('type')=='ready': ready=event
            elif event.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(event))
        if ready is None: raise RuntimeError('host not ready before deadline')
        ready_at=utc(); base=ready['url'].rstrip('/')
        create=request(base,'session/create',{'request':{'cwd':str(workspace)}},cookie,'bash47-create-1')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':create})
        (ART/'session-create-response.json').write_text(json.dumps(create,indent=2,ensure_ascii=False)+'\n')
        cj=create.get('body_json',{}); session_id=(((cj.get('result') or {}).get('value') or {}).get('sessionId'))
        if create.get('http_status')!=200 or not session_id: raise RuntimeError('session/create failed: '+create.get('body_text',''))
        prompt_req={'request':{'requestId':'fleet47-bash47-prompt-1','sessionId':session_id,'mode':'queue','content':[{'type':'text','text':PROMPT}],'clientTimeZone':'UTC'}}
        prompt=request(base,'session/prompt',prompt_req,cookie,'bash47-prompt-1',timeout=35)
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':prompt})
        (ART/'session-prompt-response.json').write_text(json.dumps(prompt,indent=2,ensure_ascii=False)+'\n')
        pages=[]; bash_result=None; bash_call=None; terminal=False; poll_deadline=time.time()+150
        while time.time()<poll_deadline and bash_result is None:
            page_req={'request':{'address':{'kind':'session','sessionId':session_id},'maxMessages':300,'turnWindow':{'minMessages':300,'minTurns':4}}}
            page=request(base,'session/events',page_req,cookie,'bash47-events-'+str(len(pages)+1),timeout=20)
            pages.append(page); logline(evidence,{'type':'http_exchange','at':utc(),'exchange':{'endpoint':'session/events','http_status':page.get('http_status'),'started_at':page.get('started_at'),'finished_at':page.get('finished_at'),'body_bytes':len(page.get('body_text',''))}})
            events,_=extract_events(page)
            for ev in events:
                if ev.get('type')=='tool/call' and (ev.get('data') or {}).get('name')=='bash': bash_call=ev
                if ev.get('type')=='tool/result':
                    callid=(((ev.get('data') or {}).get('message') or {}).get('toolCallId'))
                    if bash_call and callid==(bash_call.get('data') or {}).get('callId'): bash_result=ev
                    elif bash_result is None and 'output truncated' in text_of_tool_result(ev): bash_result=ev
                if ev.get('type') in ('turn/end','turn/error'): terminal=True
            if bash_result is not None: break
            time.sleep(1.5)
        final_page=pages[-1] if pages else {'error':'no events page collected'}
        # Persist the final wire page. It contains at most the bounded in-memory tail rather than runtime payload state.
        (ART/'session-events-final-response.json').write_text(json.dumps(final_page,indent=2,ensure_ascii=False)+'\n')
        events,value=extract_events(final_page)
        if bash_result is not None:
            text=text_of_tool_result(bash_result)
            envblock=''
            m=re.search(r'DSH_ENV_BEGIN\n(.*?)\n?DSH_ENV_END',text,re.S)
            if m: envblock=m.group(1)
            env={}
            for line in envblock.splitlines():
                if line.startswith('DSH_') and '=' in line:
                    k,v=line.split('=',1); env[k]=v
            pwdmatch=re.search(r'PWD=([^\n]+)',text)
            analysis.update({
                'bash_call_seen':bash_call is not None,
                'bash_result_seen':True,
                'bash_call_arguments':(bash_call.get('data') or {}).get('arguments') if bash_call else None,
                'command_exact_match':bool(bash_call and ((bash_call.get('data') or {}).get('arguments') or {}).get('command')==PROBE_COMMAND),
                'description_exact_match':bool(bash_call and ((bash_call.get('data') or {}).get('arguments') or {}).get('description')=='Probe shell environment and truncation'),
                'rendered_text_sha256':hashlib.sha256(text.encode()).hexdigest(),
                'rendered_text_bytes':len(text.encode()),
                'pwd_line':pwdmatch.group(1) if pwdmatch else None,
                'pwd_matches_session_workspace':bool(pwdmatch and pwdmatch.group(1)==str(workspace)),
                'dsh_env':env,
                'has_DSH_HOME':'DSH_HOME' in env,
                'has_DSH_SHELL':env.get('DSH_SHELL')=='1',
                'has_DSH_SESSION_ID':'DSH_SESSION_ID' in env,
                'has_DSH_PROFILE':'DSH_PROFILE' in env,
                'has_DSH_PROFILE_DIR':'DSH_PROFILE_DIR' in env,
                'has_DSH_INSTALL_DIR':'DSH_INSTALL_DIR' in env,
                'has_DSH_NODE_EXECUTABLE':'DSH_NODE_EXECUTABLE' in env,
                'contains_output_truncated_marker':'[output truncated;' in text,
                'contains_unavailable_spill':'[output truncated; full output: (unavailable)]' in text,
                'spill_path_extracted':(re.search(r'\[output truncated; full output: ([^\]]+)\]',text).group(1) if re.search(r'\[output truncated; full output: ([^\]]+)\]',text) else None),
                'contains_exit_code_marker':'[exit code:' in text,
                'result_error':(bash_result.get('data') or {}).get('error'),
                'result_meta':(bash_result.get('data') or {}).get('meta'),
                'text_tail_1000':text[-1000:],
                'text_head_300':text[:300],
            })
            (ART/'bash-rendered-output.txt').write_text(text)
        else:
            analysis.update({'bash_call_seen':bash_call is not None,'bash_result_seen':False,'event_kinds':[ev.get('type') for ev in events]})
        analysis['terminal_event_seen_before_stop']=terminal
        analysis['events_poll_pages']=len(pages)
        analysis['finished_polling_at']=utc()
        (ART/'runtime-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
        try:
            parent.sendall(b'{"type":"shutdown"}\n'); logline(evidence,{'type':'sent_shutdown','at':utc()})
            rc=proc.wait(timeout=12)
        except Exception: rc=None
        success=analysis.get('bash_result_seen') is True
        summary={'status':'pass-runtime-contact' if success else 'fail-runtime-probe','binary_facts':facts,'lock_acquired_at':lock_at,'launch_at':launch_at,'ready_at':ready_at,'screenshot_at':None,'screenshot_reason':'headless desktop-host probe; no GUI screenshot applicable','session_id_redacted':bool(session_id),'prompt_http_status':prompt.get('http_status'),'analysis':analysis,'shutdown_returncode':rc,'finished_at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
        return 0 if success else 2
    finally:
        if proc is not None and proc.poll() is None:
            kill_tree(proc.pid)
            try: proc.wait(timeout=5)
            except Exception: pass
        if parent is not None:
            try: parent.close()
            except Exception: pass
        if stdout is not None: stdout.close()
        if stderr is not None: stderr.close()
        for name in ('host.stdout.log','host.stderr.log'):
            src=temp_root/name
            if src.exists(): (ART/name).write_bytes(src.read_bytes()[:512*1024])
        shutil.rmtree(temp_root,ignore_errors=True)
        try:
            for name in ('owner','pid'):
                try: (LOCK/name).unlink()
                except FileNotFoundError: pass
            LOCK.rmdir(); logline(evidence,{'type':'runtime_lock_released','at':utc()})
        except Exception as e:
            logline(evidence,{'type':'runtime_lock_release_error','at':utc(),'error':repr(e)})
        evidence.close()
if __name__=='__main__':
    try: sys.exit(main())
    except Exception as e:
        failure={'status':'error','error':repr(e),'at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(failure,indent=2,ensure_ascii=False)+'\n')
        raise
