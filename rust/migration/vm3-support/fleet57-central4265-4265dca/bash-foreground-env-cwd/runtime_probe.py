#!/usr/bin/env python3
"""Runtime probe for fleet57 bash-foreground-env-cwd.
Uses the exact manifest binary only after verifying its hash/mtime, serializes all
product-process launch behind /tmp/dsh57-runtime-lock, writes only small logs/JSON
to the lane artifact directory, and removes lane temp state."""
import hashlib, json, os, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/bash-foreground-env-cwd')
LOGS=ART/'runtime-logs'
TMP=Path('/tmp/dsh57-bash-foreground-env-cwd-runtime')
BIN=Path('/Users/devin/dsh-fleet57-runtime/dsh')
MANIFEST=Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')
RUNTIME_DIR='/Users/devin/dsh-central-baea'
LOCK=Path('/tmp/dsh57-runtime-lock')
CANDIDATE='4265dcaee0524760e053106a80a1dab890e3831f'
LANE='bash-foreground-env-cwd'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def write_json(path,obj): path.write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def acquire_lock(max_wait=1200):
    started=time.time(); observations=[]
    while True:
        try:
            os.mkdir(LOCK)
            owner=f'lane={LANE}\npid={os.getpid()}\nacquired_at={utc()}\n'
            (LOCK/'owner').write_text(owner)
            return True,owner,time.time()-started,observations
        except FileExistsError:
            try: owner=(LOCK/'owner').read_text()
            except Exception as exc: owner='owner unreadable: '+repr(exc)
            observations.append({'at':utc(),'owner':owner})
            if time.time()-started>=max_wait:
                return False,owner,time.time()-started,observations
            time.sleep(1.0)
def release_lock():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir()
    except OSError: pass

def kill_tree(proc):
    if proc.poll() is not None: return
    try: os.killpg(proc.pid,signal.SIGTERM)
    except (ProcessLookupError,PermissionError): pass
    try: proc.wait(timeout=8)
    except subprocess.TimeoutExpired:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except (ProcessLookupError,PermissionError): pass
        try: proc.wait(timeout=4)
        except subprocess.TimeoutExpired: pass

def parse_ndjson(text):
    events=[]; bad=[]
    for index,line in enumerate(text.splitlines(),1):
        if not line.strip(): continue
        try: events.append(json.loads(line))
        except Exception as exc: bad.append({'line':index,'error':str(exc),'prefix':line[:200]})
    return events,bad

def main():
    LOGS.mkdir(parents=True,exist_ok=True)
    result={'lane':LANE,'started_at':utc(),'runtime_status':'not-started','checks':{},'defect_evidence':{},'errors':[]}
    manifest=json.loads(MANIFEST.read_text())
    st=BIN.stat(); actual=sha256(BIN)
    files=manifest.get('files') or manifest.get('binaries') or {}
    mf=files.get('dsh',{})
    verification={
      'binary':str(BIN),'manifest':str(MANIFEST),'verified_at':utc(),
      'candidate_commit':manifest.get('candidate_commit'),'commit_matches':manifest.get('candidate_commit')==CANDIDATE,
      'built_at':manifest.get('built_at'),'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
      'size':st.st_size,'manifest_size':mf.get('size'),'size_matches':st.st_size==mf.get('size'),
      'sha256':actual,'manifest_sha256':mf.get('sha256'),'sha256_matches':actual==mf.get('sha256'),
    }
    result['binary_verification']=verification
    write_json(LOGS/'binary-verification.json',verification)
    (LOGS/'binary-verification.txt').write_text('\n'.join(f'{k}={v}' for k,v in verification.items())+'\n')
    if not (verification['commit_matches'] and verification['size_matches'] and verification['sha256_matches']):
        result['runtime_status']='blocked-stale-binary'; result['errors'].append('manifest/binary freshness verification failed; no process launched')
        result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); return 2
    if not (os.environ.get('DEEPSEEK_API_KEY') or os.environ.get('NVIDIA_NIM_API_KEY')):
        result['runtime_status']='blocked-no-api-key'; result['errors'].append('neither DEEPSEEK_API_KEY nor NVIDIA_NIM_API_KEY present; no process launched')
        result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); return 3
    acquired,owner,waited,observations=acquire_lock()
    result['runtime_lock']={'path':str(LOCK),'acquired':acquired,'waited_seconds':waited,'owner_observed_or_written':owner,'observations':observations,'checked_at':utc()}
    if not acquired:
        result['runtime_status']='blocked-runtime-lock'; result['errors'].append('runtime lock remained occupied; no product process launched')
        result['finished_at']=utc(); write_json(LOGS/'runtime-result.json',result); return 75
    proc=None; lock_held=True
    try:
        shutil.rmtree(TMP,ignore_errors=True)
        home=TMP/'home'; work=TMP/'work'; home.mkdir(parents=True); work.mkdir(parents=True)
        legacy=Path('/Users/devin/.dsh/legacy-plugin-payload')
        if legacy.exists() and not (home/'legacy-plugin-payload').exists():
            os.symlink(legacy,home/'legacy-plugin-payload')
        patch=TMP/'bash-probe.patch.yml'
        patch.write_text('- id: bash-sandbox\n  config:\n    maxOutputBytes: 2048\n- id: agent-default-model\n  config:\n    provider: nvidia-nim\n    model: nvidia/nemotron-3.5-bolt-e4b\n')
        task=(
            'Use the bash tool exactly once, then answer DONE. Run this command verbatim, without changing any character:\n'
            'python3 -c \'print("X"*2100,end="")\'; printf \'\\nMARKERS\\nPWD=\'; pwd; printf \'\\nDSH_ENV_BEGIN\\n\'; env | grep \'^DSH_\' | sort; printf \'DSH_ENV_END\\n\'\n'
            'Use description "Probe shell environment and truncation". Do not use any other tool.'
        )
        probe_command='python3 -c \'print("X"*2100,end="")\'; printf \'\\nMARKERS\\nPWD=\'; pwd; printf \'\\nDSH_ENV_BEGIN\\n\'; env | grep \'^DSH_\' | sort; printf \'DSH_ENV_END\\n\''
        (LOGS/'probe-task.txt').write_text(task+'\n')
        (LOGS/'probe-command.txt').write_text(probe_command+'\n')
        (LOGS/'headless-patch.yml').write_text(patch.read_text())
        dump_argv=[str(BIN),'headless','--patch',str(patch),'--dump-config']
        dump_started=utc()
        try:
            dump_env=os.environ.copy(); dump_env['DSH_HOME']=str(home); dump_env['DSH_RUNTIME_DIR']=RUNTIME_DIR
            dump=subprocess.run(dump_argv,cwd=str(work),env=dump_env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,timeout=30,start_new_session=True)
            (LOGS/'dump-config.stdout.log').write_text(dump.stdout)
            (LOGS/'dump-config.stderr.log').write_text(dump.stderr)
            result['dump_config']={'argv':[dump_argv[0],'headless','--patch','<lane-temp-patch>','--dump-config'],'started_at':dump_started,'finished_at':utc(),'returncode':dump.returncode,'stdout_bytes':len(dump.stdout.encode()),'stderr_bytes':len(dump.stderr.encode()),'contains_nvidia_route':'provider: nvidia-nim' in dump.stdout or 'provider: nvidia-nim' in dump.stderr or '"provider": "nvidia-nim"' in dump.stdout or '"provider":"nvidia-nim"' in dump.stdout}
        except Exception as exc:
            result['dump_config']={'argv':[dump_argv[0],'headless','--patch','<lane-temp-patch>','--dump-config'],'started_at':dump_started,'error':repr(exc)}
        argv=[str(BIN),'headless','--patch',str(patch),'--json',task]
        env=os.environ.copy()
        env['DSH_HOME']=str(home)
        env['DSH_RUNTIME_DIR']=RUNTIME_DIR
        env.setdefault('RUST_LOG','info')
        launch_at=utc()
        proc=subprocess.Popen(argv,cwd=str(work),env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,start_new_session=True)
        result['launch']={'at':launch_at,'argv':[argv[0],'headless','--patch','<lane-temp-patch>','--json','<probe-task>'],'cwd':str(work),'pid':proc.pid,'home':str(home),'runtime_dir':RUNTIME_DIR}
        try:
            stdout,stderr=proc.communicate(timeout=180)
            finished_at=utc(); timed_out=False
        except subprocess.TimeoutExpired:
            kill_tree(proc)
            stdout,stderr=proc.communicate(timeout=10)
            finished_at=utc(); timed_out=True
            result['errors'].append('headless probe timed out after 180 seconds and was killed')
        result['process']={'finished_at':finished_at,'returncode':proc.returncode,'timed_out':timed_out,'stdout_bytes':len(stdout.encode()),'stderr_bytes':len(stderr.encode())}
        (LOGS/'headless.stdout.ndjson').write_text(stdout)
        (LOGS/'headless.stderr.log').write_text(stderr)
        events,bad=parse_ndjson(stdout)
        result['ndjson']={'event_count':len(events),'event_types':[e.get('type') for e in events],'parse_errors':bad}
        tool_calls=[e for e in events if e.get('type')=='tool_call']
        tool_results=[e for e in events if e.get('type')=='tool_result']
        bash_calls=[e for e in tool_calls if e.get('tool')=='bash']
        result['tool_events']={'tool_call_count':len(tool_calls),'bash_call_count':len(bash_calls),'tool_result_count':len(tool_results),'bash_inputs':[e.get('input') for e in bash_calls]}
        result_text='\n'.join(str(e.get('result','')) for e in tool_results)
        begin=result_text.find('MARKERS\n')
        end=result_text.find('DSH_ENV_END',begin) if begin>=0 else -1
        marker_excerpt=result_text[begin:end+len('DSH_ENV_END')] if begin>=0 and end>=0 else ''
        (LOGS/'tool-result-marker-excerpt.txt').write_text(marker_excerpt+'\n')
        dsh_vars={}
        in_env=False
        for line in marker_excerpt.splitlines():
            if line=='DSH_ENV_BEGIN': in_env=True; continue
            if line=='DSH_ENV_END': in_env=False; continue
            if in_env and line.startswith('DSH_') and '=' in line:
                key,value=line.split('=',1); dsh_vars[key]=value
        trunc_notice='[output truncated; full output:' in result_text
        unavailable='[output truncated; full output: (unavailable)]' in result_text
        result['checks']={
          'bash_exactly_once':len(bash_calls)==1,
          'stdout_truncation_notice_present':trunc_notice,
          'truncation_notice_unavailable':unavailable,
          'spill_path_present_in_notice':trunc_notice and not unavailable,
          'pwd_is_launch_workspace':f'PWD={work}' in marker_excerpt,
          'dsh_vars':dsh_vars,
          'has_DSH_HOME':'DSH_HOME' in dsh_vars,
          'has_DSH_SHELL':'DSH_SHELL' in dsh_vars,
          'has_DSH_SESSION_ID':'DSH_SESSION_ID' in dsh_vars,
          'has_DSH_PROFILE':'DSH_PROFILE' in dsh_vars,
          'has_DSH_PROFILE_DIR':'DSH_PROFILE_DIR' in dsh_vars,
          'has_DSH_INSTALL_DIR':'DSH_INSTALL_DIR' in dsh_vars,
          'has_DSH_NODE_EXECUTABLE':'DSH_NODE_EXECUTABLE' in dsh_vars,
        }
        result['defect_evidence']={
          'BASH-ENV-BUILTINS':'runtime-confirmed-missing' if all(not result['checks'][k] for k in ['has_DSH_PROFILE','has_DSH_PROFILE_DIR','has_DSH_INSTALL_DIR','has_DSH_NODE_EXECUTABLE']) and result['checks']['has_DSH_HOME'] else 'runtime-inconclusive',
          'BASH-SPILL-LOSS':'runtime-confirmed-unavailable' if unavailable else 'runtime-inconclusive',
        }
        relevant=[e for e in events if e.get('type') in {'session','tool_call','tool_result','final','error'}]
        write_json(LOGS/'relevant-events.json',{'events':relevant,'note':'production --json projection strings are bounded by the candidate runner; raw stdout is preserved in headless.stdout.ndjson'})
        result['runtime_status']='completed' if proc.returncode==0 and not timed_out else 'completed-with-errors'
    except Exception as exc:
        result['runtime_status']='error'; result['errors'].append(repr(exc))
    finally:
        if proc is not None: kill_tree(proc)
        result['finished_at']=utc()
        write_json(LOGS/'runtime-result.json',result)
        if lock_held: release_lock()
        shutil.rmtree(TMP,ignore_errors=True)
    return 0 if result['runtime_status']=='completed' else 1
if __name__=='__main__': sys.exit(main())
