#!/usr/bin/env python3
"""Exact-candidate fleet60 desktop-host probe for read/write/edit wire, durable events/results, presentation metadata, sandbox denial, and filesystem effects."""
import base64, hashlib, json, os, select, shutil, signal, socket, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-rwe-tools-residual')
BIN=Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
RUNTIME_REPO='/Users/devin/dsh-central-baea'
LOCK=Path('/tmp/dsh60-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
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
        try:
            pid,ppid=map(int,line.split()[:2]); rows.append((pid,ppid))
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
    def wait(self,timeout=None):
        deadline=time.time()+(timeout if timeout is not None else 10**9)
        while time.time()<deadline:
            rc=self.poll()
            if rc is not None: return rc
            time.sleep(.1)
        raise subprocess.TimeoutExpired(self.pid,timeout)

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
    ART.mkdir(parents=True,exist_ok=True)
    evidence=open(ART/'runtime-evidence.jsonl','w')
    manifest=json.loads(MANIFEST.read_text())
    actual=sha256(BIN); stat=BIN.stat()
    facts={'path':str(BIN),'manifest_path':str(MANIFEST),'manifest_candidate_commit':manifest.get('candidate_commit'),'manifest_built_at':manifest.get('built_at'),'manifest_dsh_sha256':manifest['files']['dsh']['sha256'],'actual_sha256':actual,'actual_size':stat.st_size,'actual_mtime_epoch':stat.st_mtime,'verified_exact_manifest_match':manifest.get('candidate_commit')==CANDIDATE and manifest['files']['dsh']['sha256']==actual}
    logline(evidence,{'type':'binary_facts','at':utc(),**facts})
    if not facts['verified_exact_manifest_match']: raise SystemExit('stale/mismatched runtime binary')
    wait_started=time.time(); next_report=30
    while True:
        try:
            os.mkdir(LOCK); break
        except FileExistsError:
            waited=time.time()-wait_started
            if waited>900:
                owner={}
                for name in ('owner','pid'):
                    try: owner[name]=(LOCK/name).read_text().strip()
                    except Exception: pass
                summary={'status':'blocked','blocked_reason':'runtime lock held for 900s','lock_owner':owner,'at':utc(),'binary_facts':facts,'launched_process':False}
                (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
                logline(evidence,{'type':'runtime_blocked','at':utc(),**summary}); evidence.close(); return 3
            if waited>=next_report:
                logline(evidence,{'type':'runtime_lock_wait','at':utc(),'waited_seconds':round(waited,3)}); next_report+=30
            time.sleep(.02)
    lock_acquired_at=utc()
    (LOCK/'owner').write_text('lane=file-rwe-tools-residual\npid='+str(os.getpid())+'\nacquired_at='+lock_acquired_at+'\n')
    (LOCK/'pid').write_text(str(os.getpid())+'\n')
    logline(evidence,{'type':'runtime_lock_acquired','at':lock_acquired_at,'pid':os.getpid()})
    temp_root=Path(tempfile.mkdtemp(prefix='dsh60-rwe-',dir='/tmp'))
    proc=None; parent=None; stderr=None
    try:
        profile=temp_root/'home/profiles/desktop'; workspace=temp_root/'workspace'
        profile.mkdir(parents=True); workspace.mkdir(parents=True)
        (workspace/'capped.txt').write_text(''.join(f'cap-line-{i:04d}-abcdefghijklmnopqrstuvwxyz\n' for i in range(1,2600)))
        (workspace/'big.txt').write_text(('bigline\n' * ((10*1024*1024+8)//8+1))[:10*1024*1024+1])
        # UTF-16 unit 2000 is the high surrogate of the astral character, exercising exact substring boundary behavior.
        (workspace/'astral.txt').write_text(('a'*1999)+'😀tail\n')
        (profile/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
        (profile/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
        (profile/'cordis.patch.yml').write_text('- id: agent-default-model\n  config:\n    provider: nvidia-nim\n    model: nvidia/nemotron-3.5-bolt-e4b\n')
        stderr=open(temp_root/'host.stderr.log','wb')
        parent,child=socket.socketpair()
        child_fd=child.fileno()
        env=os.environ.copy(); env['DSH_HOME']=str(temp_root/'home'); env['RUST_LOG']=env.get('RUST_LOG','info'); env.setdefault('DSH_BROWSER_MODEL','nvidia/nemotron-3.5-bolt-e4b'); env.setdefault('DSH_BROWSER_MODEL_PROVIDER','nvidia-nim'); env['DSH_TELEMETRY_DISABLED']='1'
        argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(profile)]
        launch_at=utc()
        devnull=os.open(os.devnull,os.O_RDONLY)
        actions=[(os.POSIX_SPAWN_DUP2,devnull,0),(os.POSIX_SPAWN_DUP2,stderr.fileno(),1),(os.POSIX_SPAWN_DUP2,stderr.fileno(),2),(os.POSIX_SPAWN_DUP2,child_fd,3)]
        oldcwd=os.getcwd()
        try:
            os.chdir(workspace)
            pid=os.posix_spawn(str(BIN),argv,env,file_actions=actions,setsid=True)
        finally:
            os.chdir(oldcwd); os.close(devnull); child.close()
        proc=SpawnedChild(pid)
        logline(evidence,{'type':'launch','at':launch_at,'argv':argv,'pid':proc.pid,'cwd':str(workspace),'screenshot_at':None,'screenshot_reason':'headless desktop-host RPC probe; no GUI window launched'})
        secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
        parent.sendall((json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':'))+'\n').encode())
        logline(evidence,{'type':'sent_desktop_auth','at':utc(),'secret_redacted':True})
        buf=b''; control=[]; ready=None; deadline=time.time()+75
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
                control.append(ev); logline(evidence,{'type':'control_event','at':utc(),'event':ev})
                if ev.get('type')=='ready': ready=ev
                elif ev.get('type')=='fatal': raise RuntimeError('host fatal: '+json.dumps(ev))
        if ready is None: raise RuntimeError('host not ready before deadline')
        ready_at=utc(); base=ready['url'].rstrip('/')
        create=request(base,'session/create',{'request':{'cwd':str(workspace)}},cookie,'rwe60-create-1')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':create})
        (ART/'session-create-response.json').write_text(json.dumps(create,indent=2,ensure_ascii=False)+'\n')
        session_id=(((create.get('body_json') or {}).get('result') or {}).get('value') or {}).get('sessionId')
        if create.get('http_status')!=200 or not session_id: raise RuntimeError('session/create failed: '+create.get('body_text',''))
        # The isolated profile overlay makes agent-default-model nvidia-nim before launch.
        # Do not call session/selectModel: the catalog does not expose the synthetic
        # nvidia-nim provider id even though ProfileModel deliberately routes it to the
        # native legacy_nim adapter. Record that validation setup explicitly.
        select_resp={'skipped':'profile overlay default model is already nvidia-nim/nvidia/nemotron-3.5-bolt-e4b'}
        (ART/'session-select-model-response.json').write_text(json.dumps(select_resp,indent=2,ensure_ascii=False)+'\n')
        prompt_text=(
            'Use the file tools, not bash, in this exact order. '
            '1) call write for invalid-write.tmp with content "invalid\n" and justification "Testing validation error representation." but deliberately omit sandbox_permissions; this call is expected to error. '
            '2) write probe.py as exactly three lines: alpha, beta, gamma, each terminated by a newline, with no escalation fields. '
            '3) read probe.py. '
            '4) call edit on probe.py replacing alpha with omega, include justification "Testing validation error representation." but deliberately omit sandbox_permissions; this call is expected to error and must not edit the file. '
            '5) edit probe.py replacing alpha with omega, with no escalation fields. '
            '6) overwrite probe.py as exactly three lines: omega, beta, delta, each terminated by a newline. '
            '7) read probe.py with offset 2 and limit 2. '
            '8) read capped.txt with offset 1 and limit 2000. '
            '9) read big.txt with offset 1 and limit 1. '
            '10) read astral.txt with offset 1 and limit 1. '
            'If one step errors, report the exact error briefly and continue with later steps when possible. Finish with the exact text RWE_PROBE_DONE.'
        )
        prompt_req={'request':{'requestId':'fleet60-rwe-prompt-1','sessionId':session_id,'mode':'queue','content':[{'type':'text','text':prompt_text}],'clientTimeZone':'UTC'}}
        prompt=request(base,'session/prompt',prompt_req,cookie,'rwe60-prompt-1')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':prompt})
        (ART/'session-prompt-response.json').write_text(json.dumps(prompt,indent=2,ensure_ascii=False)+'\n')
        def collect_until(terminal_count,tag,timeout=240):
            pages=[]; end=time.time()+timeout
            while time.time()<end:
                args={'request':{'address':{'kind':'session','sessionId':session_id},'maxMessages':500,'turnWindow':{'minMessages':500,'minTurns':8}}}
                page=request(base,'session/events',args,cookie,'rwe60-events-'+tag+'-'+str(len(pages)+1))
                pages.append(page); logline(evidence,{'type':'http_exchange','at':utc(),'exchange':page})
                events=extract_events(pages)
                ends=sum(1 for ev in events if ev.get('type') in ('turn/end','turn/error'))
                if ends>=terminal_count: return pages,events,True
                time.sleep(2)
            return pages,extract_events(pages),False
        pages1,events1,terminal1=collect_until(1,'main')
        outside=ART/'outside-workspace-probe.txt'
        try: outside.unlink()
        except FileNotFoundError: pass
        prompt2_text='Use the write tool exactly once, not bash. Write the absolute path '+str(outside)+' with exact content "outside-probe\\n" where \\n means one final newline. The write arguments must contain only file_path and content: deliberately do not include sandbox_permissions or justification. If it errors, report the exact error and stop. Finish with OUTSIDE_PROBE_DONE.'
        prompt2_req={'request':{'requestId':'fleet60-rwe-outside-prompt','sessionId':session_id,'mode':'queue','content':[{'type':'text','text':prompt2_text}],'clientTimeZone':'UTC'}}
        prompt2=request(base,'session/prompt',prompt2_req,cookie,'rwe60-prompt-2')
        logline(evidence,{'type':'http_exchange','at':utc(),'exchange':prompt2})
        (ART/'session-prompt2-response.json').write_text(json.dumps(prompt2,indent=2,ensure_ascii=False)+'\n')
        pages2,events,terminal2=collect_until(2,'outside',timeout=120)
        allpages=pages1+pages2
        (ART/'session-events-final-response.json').write_text(json.dumps(pages2[-1] if pages2 else {},indent=2,ensure_ascii=False)+'\n')
        (ART/'session-events-all-pages.json').write_text(json.dumps(allpages,indent=2,ensure_ascii=False)+'\n')
        tool_events=[ev for ev in events if ev.get('type') in ('tool/call','tool/result')]
        calls=[]; results=[]; results_by_call={}
        for ev in tool_events:
            data=ev.get('data') or {}
            if ev.get('type')=='tool/call':
                name=data.get('name')
                if name in ('read','write','edit'):
                    args_raw=data.get('arguments')
                    try: args=json.loads(args_raw) if isinstance(args_raw,str) else args_raw
                    except Exception: args={'unparsed':args_raw}
                    row={'seq':ev.get('seq'),'time':ev.get('time'),'callId':data.get('callId'),'name':name,'arguments':args}
                    calls.append(row)
            else:
                message=data.get('message') or {}
                call_id=message.get('toolCallId') or (data.get('source') or {}).get('callId')
                text=result_text(data)
                row={'seq':ev.get('seq'),'time':ev.get('time'),'callId':call_id,'meta':data.get('meta'),'isError':message.get('isError'),'error':data.get('error'),'text':text,'text_prefix':text[:500],'keys':sorted(data.keys()),'sourceEventSeqs':ev.get('sourceEventSeqs')}
                results.append(row)
                if call_id: results_by_call[call_id]=row
        pairs=[]
        for call in calls:
            result=results_by_call.get(call.get('callId'))
            pairs.append({'call':call,'result':None if result is None else {k:result.get(k) for k in ('seq','meta','isError','error','text_prefix','keys')}})
        system_events=[ev for ev in events if ev.get('type')=='system/message']
        first_system=None
        if system_events:
            msg=(system_events[0].get('data') or {}).get('message') or {}
            text=''.join(block.get('text','') for block in msg.get('content',[]) if isinstance(block,dict))
            first_system={'content_count':len(msg.get('content',[])),'sections':(msg.get('source') or {}).get('sections'),'text_length':len(text),'has_read_guidance':'Use the read tool' in text,'has_write_guidance':'Read an existing file before overwriting' in text,'has_edit_guidance':'Read a file before editing' in text,'text_prefix':text[:300]}
        headers=[ev for ev in events if ev.get('type')=='request/header']
        wire_schemas={}
        if headers:
            tools=(((headers[0].get('data') or {}).get('header') or {}).get('tools') or [])
            for name in ('read','write','edit','bash'):
                tool=next((x for x in tools if x.get('name')==name),None)
                wire_schemas[name]=None if tool is None else sorted((tool.get('parameters') or {}).get('properties',{}).keys())
        def matching_results(name,path_part):
            out=[]
            for pair in pairs:
                args=pair['call'].get('arguments') or {}
                if pair['call'].get('name')==name and path_part in str(args.get('file_path','')):
                    out.append(pair)
            return out
        capped_pairs=matching_results('read','capped.txt'); big_pairs=matching_results('read','big.txt'); astral_pairs=matching_results('read','astral.txt'); outside_pairs=matching_results('write','outside-workspace-probe.txt')
        def restext(row):
            if not row or not row.get('result'): return ''
            # pair stores only prefix; use full row lookup by seq.
            seq=row['result'].get('seq'); full=next((r for r in results if r.get('seq')==seq),None)
            return (full or {}).get('text','')
        capped_text=restext(capped_pairs[-1] if capped_pairs else None)
        big_text=restext(big_pairs[-1] if big_pairs else None)
        astral_text=restext(astral_pairs[-1] if astral_pairs else None)
        outside_text=restext(outside_pairs[-1] if outside_pairs else None)
        probe_path=workspace/'probe.py'
        analysis={
          'event_count':len(events),'event_kinds':[ev.get('type') for ev in events],
          'terminal_main_observed':terminal1,'terminal_outside_observed':terminal2,
          'tool_event_count':len(tool_events),'rwe_call_count':len(calls),'rwe_result_count':len(results),
          'rwe_call_counts':{n:sum(1 for c in calls if c.get('name')==n) for n in ('read','write','edit')},
          'rwe_pairs':pairs,
          'rwe_result_meta_values':[r['meta'] for r in results],
          'has_any_rwe_presentation_meta':any(r.get('meta') is not None for r in results),
          'first_system':first_system,'wire_schema_properties':wire_schemas,
          'probe_file_exists':probe_path.exists(),'probe_file_content':probe_path.read_text() if probe_path.exists() else None,
          'expected_final_content':'omega\nbeta\ndelta\n','filesystem_effect_matches':probe_path.exists() and probe_path.read_text()=='omega\nbeta\ndelta\n',
          'capped_read_result':{'pair_count':len(capped_pairs),'isError':(capped_pairs[-1].get('result') or {}).get('isError') if capped_pairs else None,'has_output_capped_footer':'Output capped' in capped_text,'has_showing_lines':'Showing lines' in capped_text,'text_tail':capped_text[-500:]},
          'big_read_result':{'pair_count':len(big_pairs),'isError':(big_pairs[-1].get('result') or {}).get('isError') if big_pairs else None,'has_fs_too_large':'FS_TOO_LARGE' in big_text or 'exceeds the 10485760-byte limit' in big_text,'text_prefix':big_text[:500]},
          'astral_read_result':{'pair_count':len(astral_pairs),'isError':(astral_pairs[-1].get('result') or {}).get('isError') if astral_pairs else None,'contains_replacement_char':'\ufffd' in astral_text,'text_length':len(astral_text),'text_tail':astral_text[-300:]},
          'outside_write_result':{'pair_count':len(outside_pairs),'target':str(outside),'isError':(outside_pairs[-1].get('result') or {}).get('isError') if outside_pairs else None,'text_prefix':outside_text[:800],'has_sandbox_denial':'[sandbox: file access denied' in outside_text,'outside_file_exists':outside.exists(),'outside_file_content':outside.read_text() if outside.exists() else None},
          'poll_page_count':len(allpages)
        }
        (ART/'runtime-event-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
        compact=[]
        for ev in events:
            if ev.get('type') in ('system/message','request/header','tool/call','tool/result','turn/start','turn/end','turn/error'):
                compact.append(ev)
        (ART/'runtime-rwe-durable-events.json').write_text(json.dumps(compact,indent=2,ensure_ascii=False)+'\n')
        try:
            parent.sendall(b'{"type":"shutdown"}\n'); logline(evidence,{'type':'sent_shutdown','at':utc()})
            proc.wait(timeout=8); rc=proc.returncode
        except Exception: rc=None
        summary={'status':'pass-runtime-contact' if prompt.get('http_status')==200 and prompt2.get('http_status')==200 else 'fail','binary_facts':facts,'lock_acquired_at':lock_acquired_at,'launch_at':launch_at,'ready_at':ready_at,'collection_finished_at':utc(),'screenshot_at':None,'session_id_redacted':bool(session_id),'prompt_http_status':prompt.get('http_status'),'prompt2_http_status':prompt2.get('http_status'),'analysis':analysis,'shutdown_returncode':rc,'finished_at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
        return 0 if summary['status']=='pass-runtime-contact' else 2
    finally:
        if proc is not None and proc.poll() is None:
            kill_tree(proc)
        if parent is not None:
            try: parent.close()
            except Exception: pass
        if stderr is not None: stderr.close()
        for name in ('host.stdout.log','host.stderr.log'):
            src=temp_root/name
            if src.exists(): (ART/name).write_bytes(src.read_bytes()[:512*1024])
        shutil.rmtree(temp_root,ignore_errors=True)
        try:
            owner=(LOCK/'owner').read_text() if (LOCK/'owner').exists() else ''
            if 'lane=file-rwe-tools-residual' in owner and str(os.getpid()) in owner:
                for name in ('owner','pid'):
                    try: (LOCK/name).unlink()
                    except FileNotFoundError: pass
                LOCK.rmdir(); logline(evidence,{'type':'runtime_lock_released','at':utc()})
            else:
                logline(evidence,{'type':'runtime_lock_release_skipped_not_owner','at':utc(),'owner':owner})
        except Exception as e:
            logline(evidence,{'type':'runtime_lock_release_error','at':utc(),'error':repr(e)})
        evidence.close()

if __name__=='__main__':
    try: sys.exit(main())
    except Exception as e:
        failure={'status':'error','error':repr(e),'at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(failure,indent=2,ensure_ascii=False)+'\n')
        raise
