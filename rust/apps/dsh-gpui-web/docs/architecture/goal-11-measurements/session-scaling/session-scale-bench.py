#!/usr/bin/env python3
"""Warm session-count scaling measurement for packaged DSH.

One cell per invocation: a copied market-plugin fixture, one conditioning
launch that creates lazy recordings, then warm measured launches. Memory is
sampled only after shell.live, activation settlement, and the lazy decision
scan have all been observed, plus a configurable quiet delay.
"""
import argparse, json, math, os, re, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

TOOLS=Path('/Users/devin/repos/deepseek-harness-gpui/rust/apps/dsh-gpui-web/tools')
sys.path.insert(0,str(TOOLS))
import bench_common

MARKS=('process.start','frame.first.presented','input.ready','focus.ready','shell.live')
REQUIRED=('process.start','frame.first.presented','input.ready','focus.ready')

def copy_fixture_directory(store,work,directory):
    shutil.copytree(store/directory,work/directory,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))

def replace_binary(source,binary):
    candidate=binary.with_suffix('.new')
    if subprocess.run(['/bin/cp','-c',str(source),str(candidate)],stderr=subprocess.DEVNULL).returncode:
        shutil.copy2(source,candidate)
    os.utime(candidate)
    candidate.replace(binary)
    return binary.stat()

def read_marks(trace):
    marks=dict.fromkeys(MARKS)
    if trace.exists():
        with trace.open(errors='replace') as rows:
            for row in rows:
                if not row.endswith('\n'): break
                try: entry=json.loads(row)
                except json.JSONDecodeError: continue
                event=entry.get('event')
                if event in marks and marks[event] is None: marks[event]=entry.get('time')
    return marks

def descendant_pids(pid):
    rows=subprocess.run(['/bin/ps','-axo','pid=,ppid='],check=True,capture_output=True,text=True).stdout
    children={}
    for row in rows.splitlines():
        parts=row.split()
        if len(parts)==2: children.setdefault(int(parts[1]),[]).append(int(parts[0]))
    descendants=children.get(pid,[])[:]; result=[]
    while descendants:
        child=descendants.pop(); result.append(child); descendants.extend(children.get(child,[]))
    return result

def stop_process(pid):
    try: os.kill(pid,15)
    except ProcessLookupError: return
    deadline=time.monotonic()+2
    while time.monotonic()<deadline:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.05)
    try: os.kill(pid,9)
    except ProcessLookupError: pass

def memory_snapshot(pid):
    table=bench_common.capture_ps_table()
    tree=bench_common.sample_tree(pid,table,root_role='client',footprint=False)
    roles=tree['role_totals']
    return {
        'client':roles.get('client',{}).get('rss_kib',0),
        'worker':roles.get('worker',{}).get('rss_kib',0),
        'host':roles.get('host',{}).get('rss_kib',0),
        'other':roles.get('other',{}).get('rss_kib',0),
        'total':tree['totals']['rss_kib'],
        'process_count':tree['process_count'],
    },tree

ANSI=re.compile(r'\x1b\[[0-9;]*m')

def read_log(path):
    try:return ANSI.sub('',path.read_text(errors='replace'))
    except FileNotFoundError:return ''

def log_state(text):
    decisions=[]
    for line in text.splitlines():
        if 'lazy loader boot decision' not in line:continue
        match=re.search(r'\bdecision=("[^"]+"|[^\s]+)',line)
        if match:decisions.append(match.group(1).strip('"'))
    return {
        'activation_settled':'profile boot: activation settled' in text,
        'scan_complete':'lazy loader decision scan complete' in text,
        'deferred_mounts':text.count('row deferred: stand-ins mounted'),
        'recording_write_failures':text.count('lazy recording write failed'),
        'late_violations':text.count('lazy recording discarded after late guard violation'),
        'scan_decisions':decisions,
    }

def launch(binary,trace,log_path,env):
    launch_ms=time.time_ns()//1_000_000
    log=log_path.open('w')
    p=subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=log)
    return p,log,launch_ms

def terminate(p,log):
    descendants=descendant_pids(p.pid)
    if p.poll() is None:
        p.terminate()
        try:p.wait(timeout=5)
        except subprocess.TimeoutExpired:p.kill();p.wait()
    for pid in reversed(descendants):stop_process(pid)
    log.close()

def condition(binary,work,env,timeout):
    trace=work/'condition.jsonl'; log_path=work/'condition.log'
    p,log,launch_ms=launch(binary,trace,log_path,env)
    deadline=time.monotonic()+timeout
    try:
        while time.monotonic()<deadline:
            marks=read_marks(trace); state=log_state(read_log(log_path))
            now_ms=time.time_ns()//1_000_000
            shell=marks['shell.live']
            settled_evidence=(state['activation_settled'] and state['scan_complete']) if env.get('RUST_LOG') else True
            if shell is not None and settled_evidence and now_ms-shell>=3000:break
            if p.poll() is not None:break
            time.sleep(.1)
    finally:terminate(p,log)
    return {'launch_epoch_ms':launch_ms,'marks':read_marks(trace),**log_state(read_log(log_path))}

def measure(binary,trace,log_path,env,settle_after_shell_ms,max_observe_seconds):
    p,log,launch_ms=launch(binary,trace,log_path,env)
    memory={};tree={};sample_reason='timeout';sample_elapsed_ms=None
    deadline=time.monotonic()+max_observe_seconds
    try:
        while time.monotonic()<deadline:
            now_ms=time.time_ns()//1_000_000
            marks=read_marks(trace); state=log_state(read_log(log_path))
            shell=marks.get('shell.live')
            settled_evidence=(state['activation_settled'] and state['scan_complete']) if env.get('RUST_LOG') else True
            if shell is not None and settled_evidence:
                if now_ms-shell>=settle_after_shell_ms:
                    sample_reason='settled'
                    sample_elapsed_ms=now_ms-launch_ms
                    memory,tree=memory_snapshot(p.pid)
                    time.sleep(1)
                    memory2,tree=memory_snapshot(p.pid)
                    stability={key:memory2.get(key,0)-memory.get(key,0) for key in ('client','worker','host','other','total')}
                    memory=memory2
                    memory['_stability_delta_kib']=stability
                    break
            if p.poll() is not None:
                sample_reason=f'exited:{p.returncode}'
                break
            time.sleep(.05)
        if sample_reason=='timeout':
            try:
                sample_elapsed_ms=time.time_ns()//1_000_000-launch_ms
                memory,tree=memory_snapshot(p.pid)
            except Exception as error:sample_reason=f'timeout-no-memory:{error}'
    finally:terminate(p,log)
    marks=read_marks(trace)
    text=read_log(log_path);state=log_state(text)
    decisions={}
    for decision in state['scan_decisions']:decisions[decision]=decisions.get(decision,0)+1
    missing=[m for m in REQUIRED if marks[m] is None]
    row={'launch_epoch_ms':launch_ms,'mark_epoch_ms':marks,'elapsed_ms':{k:(v-launch_ms if v is not None else None) for k,v in marks.items()},
         'rss_kib':memory,'process_tree':tree,'sample_reason':sample_reason,'sample_elapsed_ms':sample_elapsed_ms,
         'scan_complete':state['scan_complete'],'activation_settled':state['activation_settled'],
         'deferred_mounts':state['deferred_mounts'],'recording_write_failures':state['recording_write_failures'],
         'late_violations':state['late_violations'],'scan_decision_counts':decisions,'missing_required_marks':missing}
    return row

def pct(values,unit):
    values=sorted(value for value in values if value is not None)
    return {'n':len(values),f'median_{unit}':statistics.median(values) if values else None,f'p90_{unit}':values[math.ceil(len(values)*.9)-1] if values else None,'values':values}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--binary',type=Path,required=True)
    ap.add_argument('--plugin-cohort',type=Path,required=True)
    ap.add_argument('--jsonl',type=Path,required=True)
    ap.add_argument('--log-dir',type=Path,required=True)
    ap.add_argument('--load-mode',choices=('compat','classifier'),required=True)
    ap.add_argument('--runs',type=int,default=5)
    ap.add_argument('--settle-after-shell-ms',type=int,default=3000)
    ap.add_argument('--max-observe-seconds',type=float,default=25)
    ap.add_argument('--condition-timeout-seconds',type=float,default=60)
    ap.add_argument('--invalidate-recordings-each-run',action='store_true')
    ap.add_argument('--instrumented',action='store_true')
    args=ap.parse_args()
    source=args.binary.resolve();store=args.plugin_cohort.resolve()
    if args.jsonl.exists():raise SystemExit(f'output exists: {args.jsonl}')
    args.log_dir.mkdir(parents=True,exist_ok=False)
    cohort=json.loads((store/'plugin-cohort.json').read_text())
    metadata={'host':'supervised','workload':'supervised','build':'packaged-dist','plugin_cohort':cohort,'plugin_count':len(cohort),'harness':'session-scale-bench','load_mode':args.load_mode,'warm':True}
    with tempfile.TemporaryDirectory(prefix='.loader-payoff-',dir=str(args.jsonl.parent)) as scratch:
        work=Path(scratch).resolve();env=os.environ.copy()
        env['DSH_DESKTOP_USER_DATA_DIR']=str(work/'profile');env['DSH_DESKTOP_INSTANCE_DIR']=str(work/'instance')
        resources=source.parent.parent/'Resources'
        env['DSH_DESKTOP_HOST']=str(resources/'dsh')
        env['DSH_DESKTOP_RUNTIME_DIR']=str(resources)
        env['DSH_RUNTIME_DIR']=str(resources)
        env['DSH_NODE_EXECUTABLE']=str(resources/'runtime/bin/node')
        env.pop('DSH_NATIVE_OPEN_SESSION',None)
        if args.instrumented:env['RUST_LOG']='info'
        else:env.pop('RUST_LOG',None)
        env['DSH_PLUGIN_LOAD_MODE']=args.load_mode
        copy_fixture_directory(store,work,'home');env['DSH_HOME']=str(work/'home')
        copy_fixture_directory(store,work,'web-backend');env['DSH_WEB_STATE_DIR']=str(work/'web-backend')
        binary=work/source.name;identity=replace_binary(source,binary)
        recordings=work/'home/profiles/desktop/cache/lazy-recordings'
        condition_env=env.copy()
        condition_env['RUST_LOG']='info'
        conditioning=condition(binary,work,condition_env,args.condition_timeout_seconds)
        index_root=work/'web-backend/session-list-index'
        conditioning['session_index_entries']=len([p for p in index_root.glob('session-*.json')]) if index_root.exists() else 0
        session_root=work/'web-backend/sessions'
        conditioning['session_store_dirs']=len([p for p in session_root.glob('*/*') if p.is_dir()]) if session_root.exists() else 0
        shutil.copy2(work/'condition.log',args.log_dir/'condition.log')
        rows=[]
        with args.jsonl.open('x') as output:
            print(json.dumps(dict(metadata,kind='conditioning',**conditioning)),file=output,flush=True)
            for index in range(1,args.runs+1):
                if args.invalidate_recordings_each_run and recordings.exists():
                    # Keep package-hashes.json and the other support stores so
                    # the eager control pays the same warm decision-scan cost;
                    # remove only the hex-key recordings whose use would leak
                    # lazy behavior into compat mode.
                    for path in recordings.iterdir():
                        if path.is_file() and len(path.stem)==64 and all(c in '0123456789abcdef' for c in path.stem) and path.suffix=='.json':
                            path.unlink()
                trace=work/f'warm-{index}.jsonl';log_path=work/f'warm-{index}.log'
                row=measure(binary,trace,log_path,env,args.settle_after_shell_ms,args.max_observe_seconds)
                shutil.copy2(log_path,args.log_dir/f'warm-{index}.log')
                row.update(metadata,kind='sample',mode='warm',run=index,binary_inode=identity.st_ino,binary_mtime_ns=identity.st_mtime_ns,position=index)
                rows.append(row);print(json.dumps(row),file=output,flush=True)
            summary=dict(metadata,kind='summary',mode='warm')
            summary['marks']={mark:pct([r['elapsed_ms'][mark] for r in rows if r['elapsed_ms'][mark] is not None],'ms') for mark in MARKS}
            summary['rss_kib']={key:pct([r['rss_kib'].get(key) for r in rows if r['rss_kib']],'kib') for key in ('client','worker','host','other','total')}
            summary['sample_elapsed_ms']=pct([r['sample_elapsed_ms'] for r in rows],'ms')
            summary['settled_samples']=sum(1 for r in rows if r['sample_reason']=='settled')
            summary['deferred_mounts']=pct([r['deferred_mounts'] for r in rows],'count')
            summary['scan_decision_counts']={}
            for row in rows:
                for key,value in row['scan_decision_counts'].items():summary['scan_decision_counts'][key]=summary['scan_decision_counts'].get(key,0)+value
            print(json.dumps(summary),file=output,flush=True)
            print(json.dumps({'input.ready':summary['marks']['input.ready'],'shell.live':summary['marks']['shell.live'],'rss_kib':summary['rss_kib'],'settled_samples':summary['settled_samples'],'deferred_mounts':summary['deferred_mounts'],'scan_decision_counts':summary['scan_decision_counts']},indent=2),flush=True)
if __name__=='__main__':main()
