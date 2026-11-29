#!/usr/bin/env python3
"""Fleet56 lane runtime runner. Acquires /tmp/dsh60-runtime-lock before launching any dsh process."""
import json, os, shutil, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/bash-jobs-lifecycle-residual')
BIN='/tmp/dshcentralrel-target/release/dsh'
LOCK=Path('/tmp/dsh60-runtime-lock')
PROMPT='Use the bash tool exactly once to run exactly this command: printf runtime-bash-ok. Do not answer from memory. Then report the tool result exactly.'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def write_json(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def read_events(path):
    evs=[]
    for line in Path(path).read_text(errors='replace').splitlines():
        try: evs.append(json.loads(line))
        except Exception: pass
    return evs

def analyze_headless(path):
    evs=read_events(path)
    system_sections=[]; request_header=None; final_text=''
    for ev in evs:
        if ev.get('type')=='system/message':
            sections=(((ev.get('data') or {}).get('message') or {}).get('source') or {}).get('sections') or []
            system_sections=[s.get('name') for s in sections]
        elif ev.get('type')=='request/header' and request_header is None:
            request_header=ev
        elif ev.get('type')=='assistant/message':
            parts=(((ev.get('data') or {}).get('message') or {}).get('content') or [])
            texts=[p.get('text','') for p in parts if isinstance(p,dict) and p.get('type')=='text']
            if texts: final_text=''.join(texts)
    tools_key=bool(request_header and 'tools' in ((request_header.get('data') or {}).get('header') or {}))
    out={
      'session_file':Path(path).name,
      'event_count':len(evs),
      'system_sections':system_sections,
      'request_header':request_header,
      'request_header_has_tools_key':tools_key,
      'tool_call_events':sum(1 for e in evs if e.get('type')=='tool/call'),
      'tool_result_events':sum(1 for e in evs if e.get('type')=='tool/result'),
      'final_assistant_text':final_text,
    }
    out['classification']=('pass: production headless profile exposes model-visible tools' if tools_key and out['tool_call_events'] else 'fail: production headless profile exposes no model-visible bash/jobs tools or no durable tool use')
    write_json('headless-analysis.json',out)

def event_list(result):
    evs=[]; seen=set()
    for page in result.get('event_pages') or []:
        value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
        for rec in value.get('records') or []:
            ev=rec.get('event') if isinstance(rec,dict) else None
            if not ev: continue
            # Polled session/events pages overlap. Durable seq is unique within a session.
            key=(ev.get('seq'),ev.get('type'))
            if key in seen: continue
            seen.add(key); evs.append(ev)
    return evs

def tool_text(message):
    parts=(message or {}).get('content') or []
    return ''.join(p.get('text','') for p in parts if isinstance(p,dict) and p.get('type')=='text')

def analyze_desktop(result):
    evs=event_list(result)
    calls={}; pairs=[]
    for ev in evs:
        d=ev.get('data') or {}
        if ev.get('type')=='tool/call':
            args=d.get('arguments')
            try: args=json.loads(args) if isinstance(args,str) else (args or {})
            except Exception: args={'_unparsed':args}
            calls[d.get('callId')]={'seq':ev.get('seq'),'name':d.get('name'),'arguments':args}
        elif ev.get('type')=='tool/result':
            msg=d.get('message') or {}; cid=msg.get('toolCallId') or ((msg.get('source') or {}).get('callId'))
            base=calls.get(cid,{'seq':None,'name':None,'arguments':{}}).copy()
            base.update({'isError':msg.get('isError'),'text':tool_text(msg),'error':d.get('error')})
            pairs.append(base)
    header=None
    for ev in evs:
        if ev.get('type')=='request/header': header=ev; break
    tools=[]; bashprops={}
    if header:
        tools=(((header.get('data') or {}).get('header') or {}).get('tools') or [])
        for t in tools:
            if t.get('name')=='bash': bashprops=((t.get('parameters') or {}).get('properties') or {})
    backgrounds=[p for p in pairs if p.get('name')=='bash' and (p.get('arguments') or {}).get('run_in_background') is True]
    ctrl_events=[]
    for ev in evs:
        if ev.get('type')=='tool/call' and (ev.get('data') or {}).get('name') in ('job_list','job_output','job_kill'):
            ctrl_events.append({'seq':ev.get('seq'),'type':ev.get('type'),'callId':(ev.get('data') or {}).get('callId'),'name':(ev.get('data') or {}).get('name'),'arguments':json.loads((ev.get('data') or {}).get('arguments') or '{}') if isinstance((ev.get('data') or {}).get('arguments'),str) else (ev.get('data') or {}).get('arguments')})
    adjacent=[]
    for a,b in zip(ctrl_events,ctrl_events[1:]):
        if b.get('seq')==a.get('seq',0)+1: adjacent.append({'first':a,'second':b})
    create=result.get('session_create') or {}
    sid=((((create.get('body_json') or {}).get('result') or {}).get('value') or {}).get('sessionId'))
    out={
      'runtime_status':result.get('runtime_status'),
      'started_at':result.get('started_at'),'ready_at':result.get('ready_at'),'finished_at':result.get('finished_at'),
      'session_create_http_status':create.get('http_status'),'session_id':sid,
      'tool_call_count':sum(1 for e in evs if e.get('type')=='tool/call'),
      'tool_result_count':sum(1 for e in evs if e.get('type')=='tool/result'),
      'event_count':len(evs),
      'request_header':{
        'seq':header.get('seq') if header else None,
        'type':header.get('type') if header else None,
        'tool_count':len(tools),
        'required_tools_present':{n:any(t.get('name')==n for t in tools) for n in ('bash','job_output','job_list','job_kill')},
        'bash_timeout_description':(bashprops.get('timeoutMs') or bashprops.get('timeout_ms') or {}).get('description'),
        'bash_run_in_background_description':(bashprops.get('run_in_background') or {}).get('description'),
      },
      'tool_pairs':pairs,
      'background_start_results':backgrounds,
      'background_start_owner_not_live_count':sum(1 for p in backgrounds if 'JOB_OWNER_NOT_LIVE' in json.dumps(p)),
      'job_list_texts':[p.get('text') for p in pairs if p.get('name')=='job_list'],
      'unknown_job_error_texts':[p.get('text') for p in pairs if p.get('name') in ('job_output','job_kill') and 'unknown job' in (p.get('text') or '')],
      'parallel_job_control_call_pairs':adjacent,
      'completion_notice_events':[e for e in evs if e.get('type')=='user/message' and (((e.get('data') or {}).get('source') or {}).get('kind')=='tool-jobs')],
      'completion_notice_texts':[tool_text((e.get('data') or {})) for e in evs if e.get('type')=='user/message' and (((e.get('data') or {}).get('source') or {}).get('kind')=='tool-jobs')],
      'job_registered_events':[e for e in evs if e.get('type')=='job/registered'],
      'job_settled_events':[e for e in evs if e.get('type')=='job/settled'],
      'process_tree_probe_before_shutdown':result.get('process_tree_probe_before_shutdown'),
    }
    owner_fail=out['background_start_owner_not_live_count']
    out['interpretation']={
      'desktop_tools_admitted':'pass' if all(out['request_header']['required_tools_present'].values()) else 'fail',
      'background_job_admission':('fail: both run_in_background bash calls returned JOB_OWNER_NOT_LIVE, so no job ids, output, wait, kill, completion notices, or process tree could be dynamically exercised' if owner_fail else 'pass-or-mixed: inspect tool_pairs'),
      'schema_copy':('fail: request/header carries non-oracle timeout/background descriptions' if 'kills the command on expiry' in str(out['request_header']['bash_timeout_description']) else 'pass-or-changed: inspect exact descriptions'),
      'job_output_concurrency':('runtime-consistent: adjacent job-control calls observed before results, consistent with static is_concurrency_safe=true defect' if adjacent else 'no adjacent job-control batch observed'),
      'process_tree_probe':'negative control: ps contained no sleep 987654 because the job never started' if owner_fail else 'inspect ps output',
    }
    write_json('desktop-lifecycle-analysis.json',out)

def main():
    # Wait cooperatively for the fleet-wide runtime serialization lock. This
    # loop only attempts atomic mkdir; it never removes or steals another lane's lock.
    wait_started=time.time(); acquired=False; last_report=0.0
    while time.time()-wait_started < 1800:
        try:
            os.mkdir(LOCK); acquired=True; break
        except FileExistsError:
            if time.time()-last_report >= 30:
                owner=''
                try: owner=(LOCK/'owner').read_text()
                except Exception: pass
                print(json.dumps({'status':'waiting-for-lock','owner':owner}),flush=True)
                last_report=time.time()
            time.sleep(0.001)
    if not acquired:
        print(json.dumps({'status':'lock-timeout'}))
        return 2
    pid=os.getpid(); acquired=utc()
    (LOCK/'owner').write_text(f'lane=bash-jobs-lifecycle-residual fleet60\npid={pid}\nacquired_at={acquired}\n')
    times={'lock_acquired_at':acquired,'lock_owner_pid':pid}
    status='error'
    try:
        home=Path(tempfile.mkdtemp(prefix='dsh60-jobs-headless-home-',dir='/tmp'))
        try:
            env=os.environ.copy(); env['DSH_HOME']=str(home)
            cmd=[BIN,'--profile','headless','--patch',str(ART/'nvidia-model-kimi.patch.yml'),'--json','--approval-policy','never',PROMPT]
            times['headless_launch_at']=utc()
            cp=subprocess.run(cmd,env=env,cwd='/Users/devin',capture_output=True,text=True,timeout=180)
            times['headless_exit_at']=utc(); times['headless_exit_code']=cp.returncode
            (ART/'headless-admission.jsonl').write_text(cp.stdout)
            (ART/'headless-admission.stderr').write_text(cp.stderr)
            zfiles=list((home/'sessions').glob('**/session.v4.jsonl.zstd')) if (home/'sessions').exists() else []
            times['headless_session_files_found']=len(zfiles)
            if zfiles:
                out=ART/(zfiles[0].parent.name+'-decompressed.jsonl')
                dec=subprocess.run(['zstd','-dc',str(zfiles[0])],capture_output=True)
                out.write_bytes(dec.stdout)
                (ART/'zstd.err').write_bytes(dec.stderr)
                analyze_headless(out)
        finally:
            shutil.rmtree(home,ignore_errors=True)
        env=os.environ.copy()
        times['desktop_probe_launch_at']=utc()
        cp=subprocess.run(['python3',str(ART/'desktop_lifecycle_probe.py')],env=env,capture_output=True,text=True,timeout=240)
        times['desktop_probe_exit_at']=utc(); times['desktop_probe_exit_code']=cp.returncode
        (ART/'desktop-lifecycle-probe.stdout').write_text(cp.stdout)
        (ART/'desktop-lifecycle-probe.stderr').write_text(cp.stderr)
        rp=ART/'desktop-lifecycle-result.json'
        if rp.exists():
            result=json.loads(rp.read_text())
            analyze_desktop(result)
            status='completed' if result.get('runtime_status')=='completed' else 'desktop-error'
        else: status='desktop-no-result'
    except Exception as e:
        times['runner_error']=repr(e)
    finally:
        times['lock_released_at']=utc()
        write_json('runtime-probe-run.json',{'status':status,'times':times})
        # remove only the lock this process created
        try:
            owner=(LOCK/'owner').read_text()
            if f'pid={pid}' in owner:
                (LOCK/'owner').unlink(missing_ok=True)
                LOCK.rmdir()
        except FileNotFoundError: pass
        except Exception as e:
            (ART/'lock-release-error.txt').write_text(repr(e))
    return 0 if status=='completed' else 1
if __name__=='__main__': sys.exit(main())
