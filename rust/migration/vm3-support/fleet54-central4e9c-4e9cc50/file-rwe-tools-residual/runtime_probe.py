#!/usr/bin/env python3
"""Exact-candidate desktop-host runtime probe for read/write/edit wire, result metadata, and filesystem effects.
Uses the production fd-3 control channel, creates an isolated workspace with two
text files, admits one model prompt that strongly requests read/write/edit in order, and reads the
session/events wire page plus the final workspace file. No secrets or runtime payloads are written here.
"""
import base64, hashlib, json, os, select, shutil, signal, socket, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE = "4e9cc5011a648ce53bcf7f3de5bf58f6454b7057"
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/file-rwe-tools-residual')
BIN = Path('/Users/devin/dsh-fleet54-runtime/dsh')
MANIFEST = Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
RUNTIME_REPO = '/Users/devin/dsh-central-baea'
LOCK = Path('/tmp/dsh54-runtime-lock')

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def sha256(path):
    m=hashlib.sha256()
    with open(path,'rb') as f:
        for b in iter(lambda:f.read(1024*1024), b''): m.update(b)
    return m.hexdigest()

def logline(fp, obj):
    fp.write(json.dumps(obj, ensure_ascii=False) + '\n'); fp.flush()

def request(url, endpoint, args, cookie, rpc_id, timeout=20):
    parsed=urlparse(url); conn=HTTPConnection(parsed.hostname, parsed.port, timeout=timeout)
    body=json.dumps({'type':'client-request','rpcId':rpc_id,'method':endpoint,'payload':{'args':args}}, separators=(',',':'))
    started=utc(); conn.request('POST', f'/api/{endpoint}', body=body, headers={'content-type':'application/json','cookie':cookie,'host':parsed.netloc})
    response=conn.getresponse(); data=response.read(); finished=utc()
    out={'endpoint':endpoint,'request_body':json.loads(body),'started_at':started,'finished_at':finished,'http_status':response.status,'http_reason':response.reason,'headers':dict(response.getheaders()),'body_text':data.decode('utf-8','replace')}
    try: out['body_json']=json.loads(out['body_text'])
    except Exception as e: out['body_json_error']=str(e)
    conn.close(); return out

class SpawnedChild:
    def __init__(self, pid): self.pid=pid; self.returncode=None
    def poll(self):
        if self.returncode is not None: return self.returncode
        try: waited,status=os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError: return self.returncode
        if waited==0: return None
        if os.WIFEXITED(status): self.returncode=os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status): self.returncode=128+os.WTERMSIG(status)
        else: self.returncode=status
        return self.returncode
    def wait(self, timeout):
        deadline=time.time()+timeout
        while time.time()<deadline:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        raise subprocess.TimeoutExpired(self.pid, timeout)

def kill_tree(pid):
    try: os.killpg(pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError): pass
    deadline=time.time()+8
    while time.time()<deadline:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.1)
    try: os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError): pass

def main():
    ART.mkdir(parents=True, exist_ok=True)
    evidence=open(ART/'runtime-evidence.jsonl','w')
    manifest=json.loads(MANIFEST.read_text())
    actual=sha256(BIN); stat=BIN.stat()
    facts={'path':str(BIN),'manifest_path':str(MANIFEST),'manifest_candidate_commit':manifest.get('candidate_commit'),'manifest_built_at':manifest.get('built_at'),'manifest_dsh_sha256':manifest['files']['dsh']['sha256'],'actual_sha256':actual,'actual_size':stat.st_size,'actual_mtime_epoch':stat.st_mtime,'verified_exact_manifest_match':manifest.get('candidate_commit')==CANDIDATE and manifest['files']['dsh']['sha256']==actual}
    logline(evidence, {'type':'binary_facts','at':utc(),**facts})
    if not facts['verified_exact_manifest_match']: raise SystemExit('stale/mismatched runtime binary')
    # Atomic runtime serialization lock. Never steal an existing owner. While waiting,
    # this process launches nothing; frequent atomic mkdir attempts catch sub-minute gaps.
    wait_started=time.time(); next_wait_report=30
    while True:
        try:
            os.mkdir(LOCK)
            break
        except FileExistsError:
            waited=time.time()-wait_started
            if waited>600:
                owner={}
                for name in ('owner','pid'):
                    try: owner[name]=(LOCK/name).read_text().strip()
                    except Exception: pass
                summary={'status':'blocked','blocked_reason':'runtime lock held for 600s','lock_owner':owner,'at':utc(),'binary_facts':facts}
                (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
                logline(evidence, {'type':'runtime_blocked','at':utc(),**summary})
                evidence.close(); return 3
            if waited>=next_wait_report:
                logline(evidence, {'type':'runtime_lock_wait','at':utc(),'waited_seconds':round(waited,3)})
                next_wait_report+=30
            time.sleep(0.1)
    lock_acquired_at=utc()
    (LOCK/'owner').write_text('lane=file-rwe-tools-residual acquired='+lock_acquired_at+'\n')
    (LOCK/'pid').write_text(str(os.getpid())+'\n')
    logline(evidence, {'type':'runtime_lock_acquired','at':lock_acquired_at,'pid':os.getpid()})
    temp_root=Path(tempfile.mkdtemp(prefix='dsh54-rwe-', dir='/tmp'))
    proc=None; parent=None; stdout=None; stderr=None
    try:
        project=temp_root/'project'; workspace=temp_root/'workspace'
        project.mkdir(parents=True); workspace.mkdir(parents=True)
        (workspace/'capped.txt').write_text(''.join(f'cap-line-{i:04d}-abcdefghijklmnopqrstuvwxyz\n' for i in range(1,2600)))
        # 10 MiB + 1 byte exercises the oracle streaming threshold without copying payload state.
        (workspace/'big.txt').write_text(('bigline\n' * ((10 * 1024 * 1024 + 8)//8 + 1))[:10*1024*1024+1])
        (workspace/'astral.txt').write_text(('😀𝒳' * 1300)+'\n')
        (project/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        (project/'cordis.patch.yml').write_text('# validation patch layer\n[]\n')
        stdout=open(temp_root/'host.stdout.log','wb'); stderr=open(temp_root/'host.stderr.log','wb')
        parent,child=socket.socketpair(); child_fd=child.fileno(); devnull=os.open(os.devnull, os.O_RDONLY)
        argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(project)]
        env=os.environ.copy(); env['DSH_HOME']=str(temp_root/'home'); env['RUST_LOG']=env.get('RUST_LOG','info')
        actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stdout.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
        old=os.getcwd(); launch_at=utc()
        try:
            os.chdir(workspace)
            pid=os.posix_spawn(str(BIN), argv, env, file_actions=actions, setsid=True)
        finally:
            os.chdir(old); os.close(devnull); child.close()
        proc=SpawnedChild(pid)
        logline(evidence, {'type':'launch','at':launch_at,'argv':argv,'pid':pid,'cwd':str(workspace),'screenshot_at':None,'screenshot_reason':'headless desktop-host probe; no GUI screenshot applicable'})
        secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
        buf=b''; ready=None; control=[]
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
            event=json.loads(line); control.append(event); logline(evidence, {'type':'control_event','at':utc(),'event':event})
            if event.get('type')=='starting':
                parent.sendall(json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':')).encode()+b'\n')
                logline(evidence, {'type':'sent_desktop_auth','at':utc(),'secret_redacted':True})
            elif event.get('type')=='ready': ready=event
            elif event.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(event))
        if ready is None: raise RuntimeError('host not ready before deadline')
        ready_at=utc(); base=ready['url'].rstrip('/')
        create=request(base,'session/create',{'request':{'cwd':str(workspace)}},cookie,'rwe-create-1')
        logline(evidence, {'type':'http_exchange','at':utc(),'exchange':create})
        (ART/'session-create-response.json').write_text(json.dumps(create,indent=2,ensure_ascii=False)+'\n')
        cj=create.get('body_json',{}); session_id=(((cj.get('result') or {}).get('value') or {}).get('sessionId'))
        if create.get('http_status')!=200 or not session_id: raise RuntimeError('session/create failed: '+create.get('body_text',''))
        prompt_text=(
            'Use the file tools, not bash, in this exact order. '
            '1) write probe.py as exactly three lines: alpha, beta, gamma, each terminated by a newline. '
            '2) read probe.py. '
            '3) edit probe.py replacing alpha with omega. '
            '4) overwrite probe.py as exactly three lines: omega, beta, delta, each terminated by a newline. '
            '5) read probe.py with offset 2 and limit 2. '
            '6) read capped.txt with offset 1 and limit 2000. '
            '7) read big.txt with offset 1 and limit 1. '
            '8) read astral.txt with offset 1 and limit 1. '
            'If one step errors, report it briefly and stop. Finish with the exact text RWE_PROBE_DONE.'
        )
        prompt_req={'request':{'requestId':'fleet54-rwe-prompt-1','sessionId':session_id,'mode':'queue','content':[{'type':'text','text':prompt_text}],'clientTimeZone':'UTC'}}
        prompt=request(base,'session/prompt',prompt_req,cookie,'rwe-prompt-1')
        logline(evidence, {'type':'http_exchange','at':utc(),'exchange':prompt})
        (ART/'session-prompt-response.json').write_text(json.dumps(prompt,indent=2,ensure_ascii=False)+'\n')
        pages=[]; saw_terminal=False; saw_tool=False
        poll_deadline=time.time()+120
        while time.time()<poll_deadline and not saw_terminal:
            page_req={'request':{'address':{'kind':'session','sessionId':session_id},'maxMessages':300,'turnWindow':{'minMessages':300,'minTurns':4}}}
            page=request(base,'session/events',page_req,cookie,'rwe-events-'+str(len(pages)+1))
            pages.append(page); logline(evidence, {'type':'http_exchange','at':utc(),'exchange':page})
            value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
            events=[]
            for rec in value.get('records') or []:
                ev=rec.get('event') if isinstance(rec,dict) else None
                if ev: events.append(ev)
            kinds=[ev.get('type') for ev in events]
            saw_tool=saw_tool or any(k in ('tool/call','tool/result') for k in kinds)
            saw_terminal=saw_terminal or any(k in ('turn/end','turn/error') for k in kinds)
            if saw_terminal: break
            time.sleep(2)
        final_page=pages[-1] if pages else {'error':'no events page collected'}
        (ART/'session-events-final-response.json').write_text(json.dumps(final_page,indent=2,ensure_ascii=False)+'\n')
        (ART/'session-events-all-pages.json').write_text(json.dumps(pages,indent=2,ensure_ascii=False)+'\n')
        value=(((final_page.get('body_json') or {}).get('result') or {}).get('value') or {})
        events=[]
        for rec in value.get('records') or []:
            ev=rec.get('event') if isinstance(rec,dict) else None
            if ev: events.append(ev)
        tool_events=[ev for ev in events if ev.get('type') in ('tool/call','tool/result')]
        rwe_events=[]
        for ev in tool_events:
            blob=json.dumps(ev.get('data',{}),ensure_ascii=False)
            if any(name in blob for name in ('"read"','"write"','"edit"')): rwe_events.append(ev)
        calls={}; results=[]
        for ev in rwe_events:
            data=ev.get('data') or {}
            if ev.get('type')=='tool/call':
                name=data.get('name') or (data.get('call') or {}).get('name')
                if name in ('read','write','edit'): calls.setdefault(name,0); calls[name]+=1
            elif ev.get('type')=='tool/result':
                results.append({'seq':ev.get('seq'),'meta':data.get('meta'),'isError':(data.get('message') or {}).get('isError'),'keys':sorted(data.keys())})
        system_events=[ev for ev in events if ev.get('type')=='system/message']
        first_system=None
        if system_events:
            msg=(system_events[0].get('data') or {}).get('message') or {}
            text=''.join(block.get('text','') for block in msg.get('content',[]) if isinstance(block,dict))
            first_system={'content_count':len(msg.get('content',[])),'sections':(msg.get('source') or {}).get('sections'),'has_read_guidance':'Use the read tool' in text,'has_edit_guidance':'Read a file before editing' in text,'text_prefix':text[:300]}
        headers=[ev for ev in events if ev.get('type')=='request/header']
        wire_schemas={}
        if headers:
            tools=(((headers[0].get('data') or {}).get('header') or {}).get('tools') or [])
            for name in ('read','write','edit','bash'):
                tool=next((x for x in tools if x.get('name')==name),None)
                wire_schemas[name]=None if tool is None else sorted((tool.get('parameters') or {}).get('properties',{}).keys())
        probe_path=workspace/'probe.py'
        analysis={'event_count':len(events),'event_kinds':[ev.get('type') for ev in events],'tool_event_count':len(tool_events),'rwe_event_count':len(rwe_events),'rwe_call_counts':calls,'rwe_result_meta_values':[r['meta'] for r in results],'rwe_result_rows':results,'has_any_rwe_presentation_meta':any(r['meta'] is not None for r in results),'first_system':first_system,'wire_schema_properties':wire_schemas,'probe_file_exists':probe_path.exists(),'probe_file_content':probe_path.read_text() if probe_path.exists() else None,'expected_final_content':'omega\nbeta\ndelta\n','filesystem_effect_matches':probe_path.exists() and probe_path.read_text()=='omega\nbeta\ndelta\n','saw_terminal':saw_terminal,'poll_page_count':len(pages)}
        (ART/'runtime-event-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
        try:
            parent.sendall(b'{"type":"shutdown"}\n'); logline(evidence, {'type':'sent_shutdown','at':utc()})
            rc=proc.wait(timeout=12)
        except Exception: rc=None
        summary={'status':'pass-runtime-contact' if prompt.get('http_status')==200 else 'fail','binary_facts':facts,'lock_acquired_at':lock_acquired_at,'launch_at':launch_at,'ready_at':ready_at,'screenshot_at':None,'session_id_redacted':bool(session_id),'prompt_http_status':prompt.get('http_status'),'prompt_result':(prompt.get('body_json') or {}).get('result'),'analysis':analysis,'shutdown_returncode':rc,'finished_at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
        return 0 if prompt.get('http_status')==200 else 2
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
        shutil.rmtree(temp_root, ignore_errors=True)
        try:
            for name in ('owner','pid'):
                try: (LOCK/name).unlink()
                except FileNotFoundError: pass
            LOCK.rmdir()
            logline(evidence, {'type':'runtime_lock_released','at':utc()})
        except Exception as e:
            logline(evidence, {'type':'runtime_lock_release_error','at':utc(),'error':repr(e)})
        evidence.close()

if __name__=='__main__':
    try: sys.exit(main())
    except Exception as e:
        failure={'status':'error','error':repr(e),'at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(failure,indent=2,ensure_ascii=False)+'\n')
        raise
