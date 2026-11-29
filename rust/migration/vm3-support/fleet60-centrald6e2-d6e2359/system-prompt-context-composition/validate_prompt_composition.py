#!/usr/bin/env python3
"""fleet60 system-prompt/context-composition runtime validator.

Captures keyless local-wire evidence for the TypeScript oracle headless profile,
the exact-candidate Rust headless profile, and exact-candidate browser/native
HTTP host surfaces. No product source is modified.
"""
import base64, hashlib, json, os, re, select, shutil, signal, socket, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlparse

CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
LANE='system-prompt-context-composition'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/system-prompt-context-composition')
BIN=Path('/tmp/dshcentralrel-target/release/dsh')
GPUIBIN=Path('/tmp/dshcentralrel-target/release/dsh-gpui')
MANIFEST=Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
RUNTIME_REPO='/Users/devin/dsh-central-baea'
ORACLE_REPO=Path('/Users/devin/repos/deepseek-harness')
PROMPT='Reply with exactly the word ok.'
LOCK=Path('/tmp/dsh60-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def write_json(path,obj): path.write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def append_log(name,obj):
    with open(ART/name,'a') as f: f.write(json.dumps(obj,ensure_ascii=False)+'\n')

def kill_tree(pid):
    try: os.killpg(pid, signal.SIGTERM)
    except (ProcessLookupError,PermissionError): pass
    deadline=time.time()+6
    while time.time()<deadline:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.1)
    try: os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError,PermissionError): pass

def start_mock(label):
    d=ART/'captures'/label
    d.mkdir(parents=True,exist_ok=True)
    for p in (d/'requests.jsonl', d/'port.txt'):
        try: p.unlink()
        except FileNotFoundError: pass
    proc=subprocess.Popen([sys.executable,str(ART/'mock_deepseek.py'),str(d)],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,start_new_session=True)
    deadline=time.time()+5
    while time.time()<deadline and not (d/'port.txt').exists(): time.sleep(.05)
    port=int((d/'port.txt').read_text().strip())
    return proc,port,d

def stop_mock(proc):
    try: os.killpg(proc.pid,signal.SIGTERM)
    except Exception: pass
    try: proc.wait(timeout=3)
    except Exception:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass

def read_requests(d):
    path=d/'requests.jsonl'
    if not path.exists(): return []
    rows=[]
    for line in path.read_text(errors='replace').splitlines():
        try: rows.append(json.loads(line))
        except Exception: pass
    return rows

def utf16len(s): return len(s.encode('utf-16-le'))//2
def ceil4(n): return (n+3)//4

def estimate_wire_tokens(body):
    """Mirror token-meter heuristic at oracle packages/llm/token-meter/src/estimate.ts."""
    if not isinstance(body,dict): return {'total':0,'system':0,'messages':0,'tools':0,'note':'missing body'}
    system_text=''
    system=body.get('system')
    if isinstance(system,str): system_text=system.strip()
    elif isinstance(system,list):
        system_text='\n\n'.join((x.get('text','') if isinstance(x,dict) else str(x)).strip() for x in system).strip()
    system_tokens=(ceil4(utf16len(system_text))+4) if system_text else 0
    msg_tokens=0; rows=[]
    for msg in body.get('messages') or []:
        if not isinstance(msg,dict): continue
        mt=4; texts=[]; blocks=0
        content=msg.get('content')
        if isinstance(content,str):
            mt+=ceil4(utf16len(content))+4; texts.append(content); blocks=1
        elif isinstance(content,list):
            for block in content:
                blocks+=1
                if isinstance(block,dict) and block.get('type') in ('text','thinking'):
                    text=block.get('text') or block.get('thinking') or ''
                    mt+=ceil4(utf16len(text))+4
                    if block.get('type')=='text': texts.append(text)
                else:
                    mt+=4+ceil4(utf16len(json.dumps(block,separators=(',',':'),ensure_ascii=False)))
        msg_tokens+=mt
        rows.append({'role':msg.get('role'),'tokens':mt,'blocks':blocks,'text_prefix':('\n'.join(texts))[:120]})
    tools=body.get('tools') or []
    tools_tokens=(ceil4(utf16len(json.dumps(tools,separators=(',',':'),ensure_ascii=False)))+4) if tools else 0
    return {'total':system_tokens+msg_tokens+tools_tokens,'system':system_tokens,'messages':msg_tokens,'tools':tools_tokens,'message_rows':rows,'system_chars':utf16len(system_text),'tool_count':len(tools)}

def text_of_content(content):
    if isinstance(content,str): return content
    if isinstance(content,list):
        return '\n'.join((b.get('text') or b.get('thinking') or '') for b in content if isinstance(b,dict))
    return ''

def context_decomposition(body):
    rows=[]
    if not isinstance(body,dict): return rows
    for i,msg in enumerate(body.get('messages') or []):
        if not isinstance(msg,dict) or msg.get('role')!='user': continue
        text=text_of_content(msg.get('content'))
        kind='user'
        if 'A skill is a reusable set of task-specific instructions.' in text: kind='skill-catalog'
        elif 'The following information describes your current session' in text: kind='runtime-context'
        elif 'Current time:' in text or 'current time' in text and '<system-reminder>' in text: kind='time-context'
        elif text.startswith('<system-reminder>'): kind='system-reminder-other'
        rows.append({'index':i,'kind':kind,'chars':utf16len(text),'estimated_tokens':ceil4(utf16len(text))+8,'prefix':text[:240]})
    return rows

def summarize_capture(label,d):
    requests=read_requests(d)
    messages=[r for r in requests if r.get('path','').endswith('/messages')]
    out={'label':label,'request_count':len(requests),'messages_request_count':len(messages),'captured_at':utc()}
    if messages:
        # The production turn may make title/side requests; the largest messages body is the agent turn.
        rec=max(messages,key=lambda r:r.get('body_length',0))
        body=rec.get('body_json')
        out.update({
            'path':rec.get('path'),'body_length':rec.get('body_length'),
            'wire_estimate':estimate_wire_tokens(body),
            'context_rows':context_decomposition(body),
            'model':(body or {}).get('model'),
            'has_system':bool((body or {}).get('system')),
            'system_prefix':((body or {}).get('system') if isinstance((body or {}).get('system'),str) else '')[:500],
            'message_count':len((body or {}).get('messages') or []),
            'tool_names':[t.get('name') for t in ((body or {}).get('tools') or []) if isinstance(t,dict)][:100],
        })
        # Redacted compact copy retains complete model-visible input but strips extension metadata and headers.
        compact={'model':(body or {}).get('model'),'system':(body or {}).get('system'),'messages':(body or {}).get('messages'),'tools':(body or {}).get('tools')}
        write_json(d/'largest-request.redacted.json',compact)
    return out

def run_headless(label, cmd, cwd, home, extra_env, timeout=150):
    mock,port,capdir=start_mock(label)
    env=os.environ.copy(); env.update(extra_env)
    env['DSH_HOME']=str(home)
    env['DEEPSEEK_BASE_URL']=f'http://127.0.0.1:{port}'
    env['DEEPSEEK_API_KEY']='validation-local-key'
    env['DSH_BROWSER_MODEL_PROVIDER']='deepseek-official'
    env['DSH_BROWSER_MODEL']='deepseek-flash'
    started=utc(); t0=time.time()
    stdout_path=capdir/'stdout.log'; stderr_path=capdir/'stderr.log'
    with open(stdout_path,'wb') as out, open(stderr_path,'wb') as err:
        proc=subprocess.Popen(cmd,cwd=str(cwd),env=env,stdout=out,stderr=err,start_new_session=True)
        try: rc=proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            kill_tree(proc.pid); rc='timeout'
    result={'label':label,'argv':cmd,'cwd':str(cwd),'started_at':started,'finished_at':utc(),'elapsed_seconds':round(time.time()-t0,3),'returncode':rc,'stdout_log':str(stdout_path),'stderr_log':str(stderr_path)}
    result['capture']=summarize_capture(label,capdir)
    stop_mock(mock)
    write_json(capdir/'run-result.json',result)
    return result

def unary(base_url,endpoint,args,cookie,rpc_id,timeout=20):
    p=urlparse(base_url); conn=HTTPConnection(p.hostname,p.port,timeout=timeout)
    body=json.dumps({'type':'client-request','rpcId':rpc_id,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
    started=utc(); conn.request('POST',f'/api/{endpoint}',body=body,headers={'content-type':'application/json','cookie':cookie,'host':p.netloc})
    res=conn.getresponse(); data=res.read(); finished=utc(); conn.close()
    out={'endpoint':endpoint,'started_at':started,'finished_at':finished,'http_status':res.status,'body_text':data.decode('utf-8','replace'),'request_body':json.loads(body)}
    try: out['body_json']=json.loads(out['body_text'])
    except Exception: pass
    return out

def wait_for_turn(events_func, capdir, timeout=35):
    deadline=time.time()+timeout; last=None
    while time.time()<deadline:
        try:
            last=events_func()
            text=json.dumps(last)
            if 'turn/end' in text and read_requests(capdir): return last,True
        except Exception as e:
            last={'error':repr(e)}
        time.sleep(.35)
    return last,False

def extract_records(events_ex):
    val=(((events_ex.get('body_json') or {}).get('result') or {}).get('value') or {})
    rows=val.get('records') or val.get('events') or []
    out=[]
    for row in rows:
        ev=(row or {}).get('event') or row
        if isinstance(ev,dict): out.append(ev)
    return out

def analyze_events(events):
    rows=[]; system=[]
    for ev in events:
        kind=ev.get('type') or ev.get('kind')
        data=ev.get('data') if isinstance(ev.get('data'),dict) else ev
        msg=(data or {}).get('message') if isinstance((data or {}).get('message'),dict) else data
        if kind=='system/message':
            text=text_of_content((msg or {}).get('content'))
            source=(msg or {}).get('source') or {}
            system.append({'chars':utf16len(text),'prefix':text[:500],'sections':source.get('sections'),'complete':source.get('complete')})
        if kind=='user/message':
            text=text_of_content((msg or {}).get('content'))
            source=(msg or {}).get('source') or {}
            sk=source.get('kind','user')
            rows.append({'kind':sk,'chars':utf16len(text),'prefix':text[:240],'sections':source.get('sections') or source.get('entries')})
    return {'system_messages':system,'user_context_rows':rows,'user_row_kinds':[r['kind'] for r in rows]}

def browser_probe(label,base_url,cookie,workspace,capdir):
    write_json(capdir/'probe-input.json',{'base_url':base_url,'workspace':str(workspace),'cookie_redacted':bool(cookie)})
    create=unary(base_url,'session/create',{'request':{'cwd':str(workspace)}},cookie,label+'-create')
    write_json(capdir/'session-create-response.json',create)
    cj=create.get('body_json') or {}; sid=(((cj.get('result') or {}).get('value') or {}).get('sessionId'))
    if not sid: return {'label':label,'fatal':'no sessionId','create':create}
    req={'requestId':label+'-rpc-1','sessionId':sid,'mode':'queue','content':[{'type':'text','text':PROMPT}],'clientTimeZone':'UTC'}
    prompt=unary(base_url,'session/prompt',{'request':req},cookie,label+'-prompt',timeout=25)
    write_json(capdir/'session-prompt-response.json',prompt)
    def events_func(): return unary(base_url,'session/events',{'request':{'address':{'sessionId':sid},'maxMessages':512}},cookie,label+'-events',timeout=15)
    events_ex,complete=wait_for_turn(events_func,capdir)
    write_json(capdir/'session-events-response.json',events_ex)
    events=extract_records(events_ex)
    capture=summarize_capture(label,capdir)
    return {'label':label,'session_id':sid,'prompt_response':prompt,'turn_end_observed':complete,'capture':capture,'session_projection':analyze_events(events),'event_count':len(events)}

def seed_payload(home):
    payload_key='0fbfbaab0731e7a9442e6a3a'
    backing=Path('/Users/devin/.dsh/legacy-plugin-payload')/payload_key
    marker=backing/'.dsh-payload-complete.json'
    if not marker.exists(): return {'seeded':False,'reason':'backing payload absent','key':payload_key}
    local=home/'legacy-plugin-payload'/payload_key
    local.mkdir(parents=True,exist_ok=True)
    for name in ('node_modules','package.json','package-lock.json'):
        target=backing/name; link=local/name
        if target.exists() and not link.exists(): link.symlink_to(target,target_is_directory=target.is_dir())
    try:
        report=json.loads(marker.read_text()); old=report.get('root'); new=str(local); report['root']=new
        for package in report.get('packages',[]):
            if isinstance(package.get('dir'),str) and isinstance(old,str): package['dir']=package['dir'].replace(old,new,1)
        (local/'.dsh-payload-complete.json').write_text(json.dumps(report,separators=(',',':')))
        return {'seeded':True,'key':payload_key}
    except Exception as e: return {'seeded':False,'error':repr(e),'key':payload_key}

class SpawnedChild:
    def __init__(self,pid): self.pid=pid; self.returncode=None
    def poll(self):
        if self.returncode is not None: return self.returncode
        try: waited,status=os.waitpid(self.pid,os.WNOHANG)
        except ChildProcessError: return self.returncode
        if waited==0: return None
        self.returncode=os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128+os.WTERMSIG(status) if os.WIFSIGNALED(status) else status
        return self.returncode

def desktop_host_probe(temp_root,home):
    label='clone-native-desktop-host'
    mock,port,capdir=start_mock(label)
    project=temp_root/'native-project'; workspace=temp_root/'native-workspace'
    project.mkdir(parents=True,exist_ok=True); workspace.mkdir(parents=True,exist_ok=True)
    (project/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project/'cordis.patch.yml').write_text('# validation patch layer\n[]\n')
    stdout=open(capdir/'host.stdout.log','wb'); stderr=open(capdir/'host.stderr.log','wb')
    parent,child=socket.socketpair(); child_fd=child.fileno(); devnull=os.open(os.devnull,os.O_RDONLY)
    env=os.environ.copy(); env['DSH_HOME']=str(home); env['RUST_LOG']='info'; env['SSH_CONNECTION']='validation-no-browser-handoff'
    env['DEEPSEEK_BASE_URL']=f'http://127.0.0.1:{port}'; env['DEEPSEEK_API_KEY']='validation-local-key'
    env['DSH_BROWSER_MODEL_PROVIDER']='deepseek-official'; env['DSH_BROWSER_MODEL']='deepseek-flash'
    argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(project)]
    actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stdout.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
    oldcwd=os.getcwd(); os.chdir(workspace)
    try: pid=os.posix_spawn(str(BIN),argv,env,file_actions=actions,setsid=True)
    finally: os.chdir(oldcwd); os.close(devnull)
    child.close(); proc=SpawnedChild(pid); launched=utc()
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie=f'dsh-desktop-session={secret}'
    buf=b''; ready=None; control=[]
    def line(deadline):
        nonlocal buf
        while b'\n' not in buf:
            left=deadline-time.time()
            if left<=0: return None
            r,_,_=select.select([parent],[],[],min(2,left))
            if not r: continue
            chunk=parent.recv(65536)
            if not chunk: return b''
            buf+=chunk
        x,buf=buf.split(b'\n',1); return x+b'\n'
    deadline=time.time()+80
    try:
        while time.time()<deadline and ready is None:
            x=line(deadline)
            if not x: break
            try: ev=json.loads(x)
            except Exception: ev={'malformed':x.decode('utf-8','replace')}
            control.append({'at':utc(),'event':ev})
            if ev.get('type')=='starting':
                parent.sendall(json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':')).encode()+b'\n')
            elif ev.get('type')=='ready': ready=ev
            elif ev.get('type')=='fatal': break
        if not ready: return {'label':label,'fatal':'desktop host not ready','control':control,'launched_at':launched}
        base=ready['url'].rstrip('/')
        result=browser_probe(label,base,cookie,workspace,capdir)
        result.update({'launched_at':launched,'ready':{k:v for k,v in ready.items() if k!='secret'},'control_event_types':[list(x.get('event',{}).keys()) for x in control],'argv':argv})
        return result
    finally:
        kill_tree(pid)
        try: parent.close()
        except Exception: pass
        stdout.close(); stderr.close(); stop_mock(mock)

def web_probe(temp_root,home):
    label='clone-browser-web'
    mock,port,capdir=start_mock(label)
    workspace=temp_root/'browser-workspace'; workspace.mkdir(parents=True,exist_ok=True)
    env=os.environ.copy(); env['DSH_HOME']=str(home); env['RUST_LOG']='info'; env['SSH_CONNECTION']='validation-no-browser-handoff'
    env['DEEPSEEK_BASE_URL']=f'http://127.0.0.1:{port}'; env['DEEPSEEK_API_KEY']='validation-local-key'
    env['DSH_BROWSER_MODEL_PROVIDER']='deepseek-official'; env['DSH_BROWSER_MODEL']='deepseek-flash'
    stdout_path=capdir/'web.stdout.log'; stderr_path=capdir/'web.stderr.log'
    out=open(stdout_path,'wb'); err=open(stderr_path,'wb')
    argv=[str(BIN),'web','--no-open','--port','0']
    proc=subprocess.Popen(argv,cwd=str(workspace),env=env,stdout=out,stderr=err,start_new_session=True)
    launched=utc(); base=None; token=None
    try:
        deadline=time.time()+90
        while time.time()<deadline and token is None:
            out.flush(); err.flush()
            text=''
            for p in (stdout_path,stderr_path):
                try: text+=p.read_text(errors='replace')+'\n'
                except Exception: pass
            m=re.search(r'(https?://[^\s"\'<>]+/?\?token=([A-Za-z0-9_-]+))',text)
            if m: base=m.group(1).split('?')[0].rstrip('/'); token=m.group(2); break
            if proc.poll() is not None: break
            time.sleep(.4)
        if token is None:
            return {'label':label,'fatal':'browser web URL/token not observed','launched_at':launched,'returncode':proc.poll(),'argv':argv}
        # Exchange launch token for the ordinary browser cookie exactly as the sign-in flow does.
        p=urlparse(base); conn=HTTPConnection(p.hostname,p.port,timeout=15); conn.request('GET','/?token='+token,headers={'host':p.netloc})
        res=conn.getresponse(); body=res.read(); headers=list(res.getheaders()); conn.close()
        cookie=None
        for name,value in headers:
            if name.lower()=='set-cookie':
                first=value.split(';',1)[0]
                if first.startswith('dsh-auth-'): cookie=first; break
        signin={'http_status':res.status,'set_cookie_count':sum(1 for n,v in headers if n.lower()=='set-cookie'),'minted_auth_cookie':cookie is not None,'body_length':len(body)}
        write_json(capdir/'browser-signin.json',signin)
        if cookie is None: return {'label':label,'fatal':'browser signin did not mint cookie','signin':signin,'launched_at':launched}
        result=browser_probe(label,base,cookie,workspace,capdir)
        result.update({'launched_at':launched,'signin':signin,'argv':argv,'base_url_redacted':base})
        return result
    finally:
        kill_tree(proc.pid); out.close(); err.close(); stop_mock(mock)

def acquire_lock():
    try:
        os.mkdir(LOCK)
        acquired=utc()
        (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired_at={acquired}\n')
        (LOCK/'pid').write_text(str(os.getpid()))
        return acquired,True
    except FileExistsError:
        return None,False

def release_lock():
    if LOCK.exists():
        try:
            owner=(LOCK/'owner').read_text(errors='replace')
        except Exception: owner=''
        if f'pid={os.getpid()}' in owner:
            for x in LOCK.iterdir():
                try: x.unlink()
                except Exception: pass
            try: LOCK.rmdir()
            except Exception: pass

def main():
    ART.mkdir(parents=True,exist_ok=True)
    (ART/'captures').mkdir(exist_ok=True)
    evidence=[]; errors=[]
    manifest=json.loads(MANIFEST.read_text())
    binary={
      'manifest_built_at':manifest.get('built_at'),'candidate_commit':manifest.get('candidate_commit'),
      'dsh_sha256':sha256(BIN),'dsh_mtime':datetime.fromtimestamp(BIN.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
      'gpui_sha256':sha256(GPUIBIN),'gpui_mtime':datetime.fromtimestamp(GPUIBIN.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
      'dsh_exact_match':manifest.get('files',{}).get('dsh',{}).get('sha256')==sha256(BIN),
      'gpui_exact_match':manifest.get('files',{}).get('dsh-gpui',{}).get('sha256')==sha256(GPUIBIN),
    }
    head=subprocess.check_output(['git','-C',RUNTIME_REPO,'rev-parse','HEAD'],text=True).strip()
    binary['runtime_repo_head']=head; binary['runtime_repo_exact_match']=head==CANDIDATE
    write_json(ART/'binary-verification.json',binary)
    if not (binary['dsh_exact_match'] and binary['gpui_exact_match'] and binary['runtime_repo_exact_match'] and manifest.get('candidate_commit')==CANDIDATE):
        raise SystemExit('stale or mismatched runtime binary/source')
    acquired_at=None
    lock_wait_started=utc()
    while acquired_at is None:
        acquired_at,ok=acquire_lock()
        if not ok:
            owner=''
            try: owner=(LOCK/'owner').read_text(errors='replace')
            except Exception: pass
            evidence.append({'type':'lock-wait','at':utc(),'owner':owner})
            time.sleep(5)
            if time.time() - datetime.fromisoformat(lock_wait_started.replace('Z','+00:00')).timestamp() > 25*60:
                raise SystemExit('runtime lock wait expired')
    append_log('runtime-evidence.jsonl',{'type':'binary','at':utc(),**binary})
    append_log('runtime-evidence.jsonl',{'type':'lock-acquired','at':acquired_at,'pid':os.getpid(),'wait_started':lock_wait_started})
    temp_root=Path(tempfile.mkdtemp(prefix='dsh60-sysprompt-',dir='/tmp'))
    results=[]
    try:
        # Oracle first, same fixed prompt and same local DeepSeek Messages wire endpoint shape.
        oracle_home=temp_root/'oracle-home'; oracle_home.mkdir()
        oracle=run_headless('oracle-headless',['pnpm','dsh','headless','--json',PROMPT],ORACLE_REPO,oracle_home,{},timeout=150)
        results.append(oracle)
        # Candidate headless is the direct Rust loop check and helps isolate host-independent composition.
        clone_home=temp_root/'clone-headless-home'; clone_home.mkdir()
        seed=seed_payload(clone_home)
        clone=run_headless('clone-headless',[str(BIN),'headless','--json',PROMPT],temp_root,clone_home,{},timeout=150)
        clone['payload_seed']=seed; results.append(clone)
        # Native desktop-host backend: production composition behind the GPUI shell.
        native_home=temp_root/'native-home'; native_home.mkdir(); seed_native=seed_payload(native_home)
        native=desktop_host_probe(temp_root,native_home); native['payload_seed']=seed_native; results.append(native)
        # Browser host: direct `dsh web` server, browser-auth cookie, same unary session prompt plane.
        web_home=temp_root/'web-home'; web_home.mkdir(); seed_web=seed_payload(web_home)
        web=web_probe(temp_root,web_home); web['payload_seed']=seed_web; results.append(web)
    finally:
        append_log('runtime-evidence.jsonl',{'type':'lock-release','at':utc(),'pid':os.getpid()})
        release_lock()
        # Retain small logs/JSON in captures; remove only large private runtime state.
        shutil.rmtree(temp_root,ignore_errors=True)
    write_json(ART/'runtime-results.json',results)
    # Paired pass/fail matrix: oracle is the live reference, not commit claims.
    def cap(row): return row.get('capture') or {}
    oracle_cap=cap(results[0]) if results else {}
    oracle_rows=[r['kind'] for r in oracle_cap.get('context_rows',[])]
    matrix=[]
    for row in results:
        c=cap(row); rows=[r['kind'] for r in c.get('context_rows',[])]
        expected_context=[x for x in oracle_rows if x!='user']
        actual_context=[x for x in rows if x!='user']
        missing=[x for x in expected_context if x not in actual_context]
        matrix.append({
          'label':row.get('label'),'captured':c.get('messages_request_count',0)>0,
          'estimated_total_tokens':(c.get('wire_estimate') or {}).get('total'),
          'oracle_estimated_total_tokens':(oracle_cap.get('wire_estimate') or {}).get('total'),
          'system_chars':(c.get('wire_estimate') or {}).get('system_chars'),
          'oracle_system_chars':(oracle_cap.get('wire_estimate') or {}).get('system_chars'),
          'tool_count':(c.get('wire_estimate') or {}).get('tool_count'),
          'oracle_tool_count':(oracle_cap.get('wire_estimate') or {}).get('tool_count'),
          'context_row_kinds':rows,'oracle_context_row_kinds':oracle_rows,
          'missing_context_rows_vs_oracle':missing,
          'turn_end_observed':row.get('turn_end_observed'),
          'headless_returncode':row.get('returncode'),
          'pass': bool(c.get('messages_request_count',0)>0 and c.get('has_system') and not missing),
        })
    write_json(ART/'pass-fail-matrix.json',matrix)
    write_json(ART/'oracle-reference-summary.json',oracle_cap)
    print(json.dumps({'ok':True,'results':len(results),'matrix':matrix},ensure_ascii=False))
if __name__=='__main__': main()
