#!/usr/bin/env python3
"""Cold input/RSS measurement for packaged DSH plugin cohorts.

This deliberately reuses launch-bench.py's fixture copying, process-tree memory
sampler, purge-cold policy, and one-at-a-time process lifecycle, but requires
only the marks this goal-11 scaling cell uses: process.start,
frame.first.presented, input.ready and focus.ready. shell.live remains in the
trace when it happens, but is not a completion condition because the assigned
scaling measurement is input readiness and memory, not sidebar reconciliation.
"""
import argparse, json, math, os, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

TOOLS=Path('/Users/devin/repos/deepseek-harness-gpui/rust/apps/dsh-gpui-web/tools')
sys.path.insert(0,str(TOOLS))
import bench_common

MARKS=("process.start","frame.first.presented","input.ready","focus.ready","shell.live")
REQUIRED=MARKS[:4]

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
        with trace.open() as rows:
            for row in rows:
                if not row.endswith('\n'): break
                entry=json.loads(row); event=entry['event']
                if event in marks and marks[event] is None: marks[event]=entry['time']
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

def memory_snapshot(pid,footprint):
    table=bench_common.capture_ps_table()
    tree=bench_common.sample_tree(pid,table,root_role='client',footprint=footprint)
    descendants=sum(p['rss_kib'] for p in tree['processes'] if p['pid']!=pid)
    return {'client':tree['processes'][0]['rss_kib'],'host_tree':descendants},tree

def measure(binary,trace,env,observe_seconds,rss=True,footprint=True,preflight=False):
    launch_ms=time.time_ns()//1_000_000
    memory={}; tree={}
    with subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL) as child:
        try:
            if preflight:
                deadline=time.monotonic()+180
                while time.monotonic()<deadline:
                    marks=read_marks(trace)
                    if all(marks[m] is not None for m in REQUIRED): break
                    if child.poll() is not None: raise RuntimeError(f'exited during preflight status {child.returncode}')
                    time.sleep(.1)
            else:
                try:
                    status=child.wait(timeout=observe_seconds)
                    raise RuntimeError(f'exited during observation status {status}')
                except subprocess.TimeoutExpired:
                    if rss: memory,tree=memory_snapshot(child.pid,footprint)
        finally:
            if child.poll() is None:
                descendants=descendant_pids(child.pid)
                child.terminate()
                try: child.wait(timeout=5)
                except subprocess.TimeoutExpired: child.kill(); child.wait()
                for pid in reversed(descendants): stop_process(pid)
    marks=read_marks(trace)
    missing=[m for m in REQUIRED if marks[m] is None]
    if missing: raise RuntimeError('missing required launch marks: '+','.join(missing))
    row={'launch_epoch_ms':launch_ms,'mark_epoch_ms':marks,'elapsed_ms':{k:(v-launch_ms if v is not None else None) for k,v in marks.items()}}
    if memory: row['rss_kib']=memory
    if tree: row['process_tree']=tree
    return row

def pct(values,unit):
    values=sorted(values)
    return {'n':len(values),f'median_{unit}':statistics.median(values) if values else None,f'p90_{unit}':values[math.ceil(len(values)*.9)-1] if values else None,'values':values}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--binary',type=Path,required=True)
    ap.add_argument('--plugin-cohort',type=Path,required=True)
    ap.add_argument('--jsonl',type=Path,required=True)
    ap.add_argument('--runs',type=int,default=5)
    ap.add_argument('--observe-seconds',type=float,default=8)
    ap.add_argument('--block',required=True)
    ap.add_argument('--modes',default='cold',help='comma-separated cold,warm sequence (default: cold)')
    args=ap.parse_args()
    source=args.binary.resolve(); store=args.plugin_cohort.resolve()
    if args.jsonl.exists(): raise SystemExit(f'output exists: {args.jsonl}')
    cohort=json.loads((store/'plugin-cohort.json').read_text())
    metadata={'host':'supervised','workload':'supervised','build':'packaged-dist','plugin_cohort':cohort,'plugin_count':len(cohort),'harness':'input-cold-bench'}
    with tempfile.TemporaryDirectory(prefix='.input-cold-bench-',dir=str(args.jsonl.parent)) as scratch:
        work=Path(scratch).resolve()
        env=os.environ.copy()
        env['DSH_DESKTOP_USER_DATA_DIR']=str(work/'profile')
        env['DSH_DESKTOP_INSTANCE_DIR']=str(work/'instance')
        env.pop('DSH_NATIVE_OPEN_SESSION',None)
        copy_fixture_directory(store,work,'home'); env['DSH_HOME']=str(work/'home')
        copy_fixture_directory(store,work,'web-backend'); env['DSH_WEB_STATE_DIR']=str(work/'web-backend')
        binary=work/source.name; identity=replace_binary(source,binary)
        measure(binary,work/'preflight.jsonl',env,args.observe_seconds,preflight=True)
        modes=[mode.strip() for mode in args.modes.split(',') if mode.strip()]
        if any(mode not in ('cold','warm') for mode in modes): raise SystemExit('--modes entries must be cold or warm')
        summaries=[]
        with args.jsonl.open('x') as output:
            for mode in modes:
                rows=[]
                for index in range(1,args.runs+1):
                    if mode=='cold':
                        subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,timeout=60,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                    trace=work/f'{mode}-{index}.jsonl'
                    row=measure(binary,trace,env,args.observe_seconds)
                    row.update(metadata,kind='sample',mode=mode,run=index,binary_inode=identity.st_ino,binary_mtime_ns=identity.st_mtime_ns,observe_seconds=args.observe_seconds,block=args.block,position=index)
                    rows.append(row); print(json.dumps(row),file=output,flush=True)
                summary=dict(metadata,kind='summary',mode=mode)
                summary['marks']={mark:pct([r['elapsed_ms'][mark] for r in rows if r['elapsed_ms'][mark] is not None],'ms') for mark in MARKS}
                summary['rss_kib']={key:pct([r['rss_kib'][key] for r in rows],'kib') for key in ('client','host_tree')}
                summary['role_memory']=bench_common.summarize_role_memory(rows)
                summaries.append(summary)
                print(json.dumps(summary),file=output,flush=True)
                print(mode,json.dumps({'input.ready':summary['marks']['input.ready'],'rss_kib':summary['rss_kib'],'role_memory':summary['role_memory']},indent=2),flush=True)

if __name__=='__main__': main()
