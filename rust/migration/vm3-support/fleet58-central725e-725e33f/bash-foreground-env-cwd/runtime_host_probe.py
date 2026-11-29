#!/usr/bin/env python3
"""Exact-candidate fleet58 desktop-host RPC probe for foreground bash schema/env/cwd/truncation.
Writes only small logs/JSON under this lane's artifact directory and serializes product launch."""
import base64, hashlib, json, os, select, shutil, signal, socket, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE='725e33f29b3c3e336fa9aade145c7de68d95701b'
LANE='bash-foreground-env-cwd'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/bash-foreground-env-cwd')
LOGS=ART/'runtime-logs'
BIN=Path('/Users/devin/dsh-fleet58-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet58-runtime/build-manifest.json')
RUNTIME_REPO='/Users/devin/dsh-central-baea'
LOCK=Path('/tmp/dsh58-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def write_json(path,obj): path.write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def logline(fp,obj): fp.write(json.dumps(obj,ensure_ascii=False)+'\n'); fp.flush()
def request(url,endpoint,args,cookie,rpc_id,timeout=20):
    parsed=urlparse(url); conn=HTTPConnection(parsed.hostname,parsed.port,timeout=timeout)
    body=json.dumps({'type':'client-request','rpcId':rpc_id,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
    started=utc(); conn.request('POST',f'/api/{endpoint}',body=body,headers={'content-type':'application/json','cookie':cookie,'host':parsed.netloc})
    response=conn.getresponse(); data=response.read(); finished=utc()
    out={'endpoint':endpoint,'rpcId':rpc_id,'started_at':started,'finished_at':finished,'http_status':response.status,'body_text':data.decode('utf-8','replace')}
    try: out['body_json']=json.loads(out['body_text'])
    except Exception as e: out['body_json_error']=str(e)
    conn.close(); return out

def descendants(root):
    rows=[]
    for line in subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines():
        try: pid,ppid=map(int,line.split()[:2]); rows.append((pid,ppid))
        except Exception: pass
    children={}
    for pid,ppid in rows: children.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        pid=stack.pop()
        for child in children.get(pid,[]): out.append(child); stack.append(child)
    return out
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
    def wait(self,timeout=5):
        deadline=time.time()+timeout
        while time.time()<deadline:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        return None
def kill_tree(proc):
    if proc is None or proc.poll() is not None: return
    ids=descendants(proc.pid)+[proc.pid]
    for pid in ids:
        try: os.kill(pid,signal.SIGTERM)
        except (ProcessLookupError,PermissionError): pass
    deadline=time.time()+5
    while time.time()<deadline and proc.poll() is None: time.sleep(.1)
    for pid in ids:
        try: os.kill(pid,signal.SIGKILL)
        except (ProcessLookupError,PermissionError,OSError): pass

def extract_events(pages):
    events=[]; seen=set()
    for page in pages:
        value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
        for rec in value.get('records') or []:
            ev=rec.get('event') if isinstance(rec,dict) else None
            if ev and ev.get('seq') not in seen:
                seen.add(ev.get('seq')); events.append(ev)
    events.sort(key=lambda ev: ev.get('seq') if isinstance(ev.get('seq'),int) else -1)
    return events
def result_text(data):
    parts=[]
    for block in ((data.get('message') or {}).get('content') or []):
        if isinstance(block,dict) and block.get('type')=='text': parts.append(block.get('text',''))
    return ''.join(parts)

def main():
    LOGS.mkdir(parents=True,exist_ok=True)
    evidence=open(LOGS/'runtime-evidence.jsonl','w')
    result={'lane':LANE,'central_commit':CANDIDATE,'started_at':utc(),'runtime_status':'not-started','errors':[]}
    manifest=json.loads(MANIFEST.read_text()); stat=BIN.stat(); actual=sha256(BIN); mf=manifest['files']['dsh']
    verification={'binary':str(BIN),'manifest':str(MANIFEST),'verified_at':utc(),'candidate_commit':manifest.get('candidate_commit'),'commit_matches':manifest.get('candidate_commit')==CANDIDATE,'built_at':manifest.get('built_at'),'mtime_utc':datetime.fromtimestamp(stat.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'size':stat.st_size,'size_matches':stat.st_size==mf.get('size'),'sha256':actual,'sha256_matches':actual==mf.get('sha256')}
    result['binary_verification']=verification; write_json(LOGS/'binary-verification.json',verification)
    logline(evidence,{'type':'binary_facts','at':utc(),**verification})
    if not (verification['commit_matches'] and verification['size_matches'] and verification['sha256_matches']):
        result['runtime_status']='blocked-stale-binary'; result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); return 2
    wait_started=time.time(); observations=[]; last_owner_read=0.0; owner='not yet observed'
    while True:
        try:
            os.mkdir(LOCK); break
        except FileExistsError:
            waited=time.time()-wait_started
            now=time.time()
            if now-last_owner_read>=0.5:
                last_owner_read=now
                try: owner=(LOCK/'owner').read_text()
                except Exception as exc: owner='owner unreadable: '+repr(exc)
                if len(observations)<20 or waited//30>=len(observations): observations.append({'at':utc(),'waited_seconds':round(waited,3),'owner':owner})
            if waited>=1200:
                result['runtime_status']='blocked-runtime-lock'; result['runtime_lock']={'path':str(LOCK),'acquired':False,'waited_seconds':waited,'observations':observations}; result['errors'].append('runtime lock remained occupied/malformed for 1200 seconds; no product process launched')
                result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); logline(evidence,{'type':'runtime_blocked','at':utc(),'reason':'runtime-lock'}); evidence.close(); return 75
            os.sched_yield()
    acquired_at=utc(); owner=f'lane={LANE}\npid={os.getpid()}\nacquired_at={acquired_at}\n'
    (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid())+'\n')
    result['runtime_lock']={'path':str(LOCK),'acquired':True,'waited_seconds':time.time()-wait_started,'acquired_at':acquired_at,'owner':owner,'observations':observations}
    logline(evidence,{'type':'runtime_lock_acquired','at':acquired_at,'pid':os.getpid(),'waited_seconds':time.time()-wait_started})
    temp_root=Path(tempfile.mkdtemp(prefix='dsh58-bashprobe-',dir='/tmp'))
    proc=None; stderr=None
    try:
        profile=temp_root/'home/profiles/desktop'; workspace=temp_root/'workspace'
        profile.mkdir(parents=True); workspace.mkdir(parents=True)
        (profile/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (profile/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        patch='- id: bash-sandbox\n  config:\n    maxOutputBytes: 2048\n- id: agent-default-model\n  config:\n    provider: nvidia-nim\n    model: nvidia/nemotron-3.5-bolt-e4b\n'
        (profile/'cordis.patch.yml').write_text(patch)
        (LOGS/'profile-patch.yml').write_text(patch)
        stderr=open(temp_root/'host.stderr.log','wb')
        parent,child=socket.socketpair(); child_fd=child.fileno()
        env=os.environ.copy(); env['DSH_HOME']=str(temp_root/'home'); env['RUST_LOG']=env.get('RUST_LOG','info'); env['DSH_BROWSER_MODEL']='nvidia/nemotron-3.5-bolt-e4b'; env['DSH_BROWSER_MODEL_PROVIDER']='nvidia-nim'; env['DSH_TELEMETRY_DISABLED']='1'
        argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(profile)]
        launch_at=utc(); devnull=os.open(os.devnull,os.O_RDONLY)
        actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stderr.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
        oldcwd=os.getcwd()
        try:
            os.chdir(workspace)
            pid=os.posix_spawn(str(BIN),argv,env,file_actions=actions,setsid=True)
        finally:
            os.chdir(oldcwd); os.close(devnull); child.close()
        proc=SpawnedChild(pid)
        result['launch']={'at':launch_at,'argv':argv,'pid':pid,'cwd':str(workspace),'screenshot_time':None,'screenshot_note':'headless desktop-host RPC probe; no GUI driven'}
        logline(evidence,{'type':'launch','at':launch_at,'pid':pid,'cwd':str(workspace)})
        secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
        parent.sendall((json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':'))+'\n').encode())
        buf=b''; ready=None; deadline=time.time()+75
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
                logline(evidence,{'type':'control_event','at':utc(),'event':ev})
                if ev.get('type')=='ready': ready=ev
                elif ev.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(ev))
        if ready is None: raise RuntimeError('host not ready before deadline')
        result['ready_at']=utc(); base=ready['url'].rstrip('/')
        create=request(base,'session/create',{'request':{'cwd':str(workspace)}},cookie,'bash58-create')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':create})
        write_json(LOGS/'session-create-response.json',create)
        session_id=(((create.get('body_json') or {}).get('result') or {}).get('value') or {}).get('sessionId')
        if create.get('http_status')!=200 or not session_id: raise RuntimeError('session/create failed: '+create.get('body_text',''))
        probe_command='python3 -c \'print("X"*2100,end="")\'; printf \'\\nMARKERS\\nPWD=\'; pwd; printf \'\\nDSH_ENV_BEGIN\\n\'; env | grep \'^DSH_\' | sort; printf \'DSH_ENV_END\\n\''
        prompt_text='Use the bash tool exactly once, then answer DONE. Run this command verbatim, without changing any character:\n'+probe_command+'\nUse description "Probe shell environment and truncation". Do not use any other tool.'
        (LOGS/'probe-command.txt').write_text(probe_command+'\n'); (LOGS/'probe-task.txt').write_text(prompt_text+'\n')
        prompt_req={'request':{'requestId':'fleet58-bash-env-cwd','sessionId':session_id,'mode':'queue','content':[{'type':'text','text':prompt_text}],'clientTimeZone':'UTC'}}
        prompt=request(base,'session/prompt',prompt_req,cookie,'bash58-prompt')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':prompt})
        write_json(LOGS/'session-prompt-response.json',prompt)
        pages=[]; events=[]; terminal=False; end=time.time()+180
        while time.time()<end and not terminal:
            args={'request':{'address':{'kind':'session','sessionId':session_id},'maxMessages':500,'turnWindow':{'minMessages':500,'minTurns':8}}}
            page=request(base,'session/events',args,cookie,'bash58-events-'+str(len(pages)+1))
            pages.append(page); logline(evidence,{'type':'http_exchange','at':utc(),'exchange':page})
            events=extract_events(pages)
            terminal=any(ev.get('type') in ('turn/end','turn/error') for ev in events)
            if not terminal: time.sleep(2)
        result['collection_finished_at']=utc(); result['terminal_event_observed']=terminal
        write_json(LOGS/'session-events-final-response.json',pages[-1] if pages else {})
        write_json(LOGS/'runtime-durable-events.json',events)
        headers=[ev for ev in events if ev.get('type')=='request/header']
        bash_schema=None
        if headers:
            tools=(((headers[0].get('data') or {}).get('header') or {}).get('tools') or [])
            bash_schema=next((x for x in tools if x.get('name')=='bash'),None)
        if bash_schema is not None: write_json(LOGS/'bash-tool-runtime-schema.json',bash_schema)
        calls=[]; results=[]
        for ev in events:
            data=ev.get('data') or {}
            if ev.get('type')=='tool/call' and data.get('name')=='bash':
                raw=data.get('arguments')
                try: args=json.loads(raw) if isinstance(raw,str) else raw
                except Exception: args={'unparsed':raw}
                calls.append({'seq':ev.get('seq'),'callId':data.get('callId'),'arguments':args})
            elif ev.get('type')=='tool/result':
                text=result_text(data); message=data.get('message') or {}
                results.append({'seq':ev.get('seq'),'callId':message.get('toolCallId') or (data.get('source') or {}).get('callId'),'isError':message.get('isError'),'error':data.get('error'),'text':text,'keys':sorted(data.keys())})
        write_json(LOGS/'bash-calls-results.json',{'calls':calls,'results':results})
        result_text_all='\n'.join(r['text'] for r in results)
        begin=result_text_all.find('MARKERS\n'); endpos=result_text_all.find('DSH_ENV_END',begin) if begin>=0 else -1
        marker_excerpt=result_text_all[begin:endpos+len('DSH_ENV_END')] if begin>=0 and endpos>=0 else ''
        (LOGS/'tool-result-marker-excerpt.txt').write_text(marker_excerpt+'\n')
        dsh_vars={}; in_env=False
        for line in marker_excerpt.splitlines():
            if line=='DSH_ENV_BEGIN': in_env=True; continue
            if line=='DSH_ENV_END': in_env=False; continue
            if in_env and line.startswith('DSH_') and '=' in line:
                key,value=line.split('=',1); dsh_vars[key]=value
        trunc_notice='[output truncated; full output:' in result_text_all
        unavailable='[output truncated; full output: (unavailable)]' in result_text_all
        params=(bash_schema or {}).get('parameters') or {}; props=params.get('properties') or {}
        result['tool_events']={'bash_call_count':len(calls),'tool_result_count':len(results),'bash_inputs':[c['arguments'] for c in calls]}
        result['schema_checks']={'runtime_schema_present':bash_schema is not None,'top_level_additionalProperties_present':'additionalProperties' in params,'timeoutMs_description':(props.get('timeoutMs') or {}).get('description'),'timeout_promote_oracle_exact':(props.get('timeoutMs') or {}).get('description')=='Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed.','run_in_background_present':'run_in_background' in props,'run_in_background_oracle_exact':(props.get('run_in_background') or {}).get('description')=='Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.'}
        result['checks']={'bash_exactly_once':len(calls)==1,'stdout_truncation_notice_present':trunc_notice,'truncation_notice_unavailable':unavailable,'spill_path_present_in_notice':trunc_notice and not unavailable,'pwd_is_launch_workspace':f'PWD={workspace}' in marker_excerpt,'dsh_vars':dsh_vars,'has_DSH_HOME':'DSH_HOME' in dsh_vars,'has_DSH_SHELL':'DSH_SHELL' in dsh_vars,'has_DSH_SESSION_ID':'DSH_SESSION_ID' in dsh_vars,'has_DSH_PROFILE':'DSH_PROFILE' in dsh_vars,'has_DSH_PROFILE_DIR':'DSH_PROFILE_DIR' in dsh_vars,'has_DSH_INSTALL_DIR':'DSH_INSTALL_DIR' in dsh_vars,'has_DSH_NODE_EXECUTABLE':'DSH_NODE_EXECUTABLE' in dsh_vars}
        result['defect_evidence']={'BASH-ENV-BUILTINS':'runtime-confirmed-missing' if result['checks']['has_DSH_HOME'] and not any(result['checks'][k] for k in ('has_DSH_PROFILE','has_DSH_PROFILE_DIR','has_DSH_INSTALL_DIR','has_DSH_NODE_EXECUTABLE')) else 'runtime-inconclusive','BASH-SPILL-LOSS':'runtime-confirmed-unavailable' if unavailable else 'runtime-inconclusive'}
        result['runtime_status']='completed' if terminal and len(calls)==1 else 'completed-with-errors'
        if not terminal: result['errors'].append('turn terminal event not observed before collection deadline')
        if len(calls)!=1: result['errors'].append(f'expected exactly one bash call, observed {len(calls)}')
    except Exception as exc:
        result['runtime_status']='error'; result['errors'].append(repr(exc)); logline(evidence,{'type':'runtime_error','at':utc(),'error':repr(exc)})
    finally:
        if proc is not None: kill_tree(proc)
        if stderr is not None: stderr.close()
        try:
            if (temp_root/'host.stderr.log').exists(): shutil.copyfile(temp_root/'host.stderr.log',LOGS/'host.stderr.log')
        except Exception: pass
        result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); logline(evidence,{'type':'runtime_finished','at':result['finished_at'],'status':result['runtime_status']}); evidence.close()
        try: (LOCK/'owner').unlink()
        except FileNotFoundError: pass
        try: (LOCK/'pid').unlink()
        except FileNotFoundError: pass
        try: LOCK.rmdir()
        except OSError: pass
        shutil.rmtree(temp_root,ignore_errors=True)
    return 0 if result['runtime_status']=='completed' else 1
if __name__=='__main__': sys.exit(main())
