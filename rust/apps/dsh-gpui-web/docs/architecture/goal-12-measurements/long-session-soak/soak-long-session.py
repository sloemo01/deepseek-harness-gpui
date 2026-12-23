#!/usr/bin/env python3
"""Packaged-app long-session soak: UI-driven prompt loop plus minute RSS samples."""
import argparse, json, os, shutil, subprocess, sys, tempfile, time
from pathlib import Path
TOOLS=Path('/Users/devin/repos/deepseek-harness-gpui/rust/apps/dsh-gpui-web/tools')
sys.path.insert(0,str(TOOLS))
import bench_common

def copy_fixture(store,work):
    for directory in ('home','web-backend'):
        shutil.copytree(store/directory,work/directory,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))

def write_replay(path,cycles,cycle_ms):
    steps=[{"size":[1440,900]}]
    for index in range(cycles):
        if index:
            steps += [{"click":[140,135]},{"wait":3000}]
        steps += [
            {"click":[860,445]},{"wait":300},
            {"type":f"soak probe {index+1}: reply briefly"},
            {"click":[1220,513]},
        ]
        if index==0: steps.append({"shot":"first-turn"})
        steps.append({"wait":cycle_ms})
    path.write_text(json.dumps(steps,separators=(',',':')))

def descendants(pid):
    rows=subprocess.run(['/bin/ps','-axo','pid=,ppid='],check=True,capture_output=True,text=True).stdout
    children={}
    for row in rows.splitlines():
        parts=row.split()
        if len(parts)==2:children.setdefault(int(parts[1]),[]).append(int(parts[0]))
    todo=children.get(pid,[])[:];out=[]
    while todo:
        child=todo.pop();out.append(child);todo.extend(children.get(child,[]))
    return out

def stop_tree(pid):
    ds=descendants(pid)
    try:os.kill(pid,15)
    except ProcessLookupError:pass
    deadline=time.monotonic()+5
    while time.monotonic()<deadline:
        try:os.kill(pid,0)
        except ProcessLookupError:break
        time.sleep(.1)
    for child in reversed(ds):
        for sig in (15,9):
            try:os.kill(child,sig)
            except ProcessLookupError:break
            time.sleep(.05)

def memory(pid):
    table=bench_common.capture_ps_table()
    tree=bench_common.sample_tree(pid,table,root_role='client',footprint=False)
    roles=tree['role_totals']
    return {
        'client_rss_kib':roles.get('client',{}).get('rss_kib',0),
        'worker_rss_kib':roles.get('worker',{}).get('rss_kib',0),
        'host_rss_kib':roles.get('host',{}).get('rss_kib',0),
        'other_rss_kib':roles.get('other',{}).get('rss_kib',0),
        'total_rss_kib':tree['totals']['rss_kib'],
        'process_count':tree['process_count'],
        'processes':[{'pid':p['pid'],'role':p['role'],'rss_kib':p['rss_kib'],'command':p['command'][:180]} for p in tree['processes']],
    },tree

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--binary',type=Path,default=Path('/Users/devin/loader-app/DSH.app/Contents/MacOS/dsh-native'))
    ap.add_argument('--fixture',type=Path,default=Path('/Users/devin/loader-stores/count-0'))
    ap.add_argument('--out',type=Path,default=Path('/Users/devin/soak-results'))
    ap.add_argument('--minutes',type=float,default=130)
    ap.add_argument('--cycle-seconds',type=int,default=60)
    ap.add_argument('--test-replay-only',action='store_true')
    args=ap.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    work=Path(tempfile.mkdtemp(prefix='soak-home-',dir=str(args.out))).resolve()
    copy_fixture(args.fixture,work)
    cycles=max(1,int(args.minutes*60//args.cycle_seconds)+2)
    replay=work/'replay.json';write_replay(replay,cycles,args.cycle_seconds*1000)
    frames=work/'frames';frames.mkdir()
    source=args.binary.resolve();resources=source.parent.parent/'Resources'
    env=os.environ.copy()
    env.update({
        'DSH_HOME':str(work/'home'),
        'DSH_WEB_STATE_DIR':str(work/'web-backend'),
        'DSH_DESKTOP_USER_DATA_DIR':str(work/'profile'),
        'DSH_DESKTOP_INSTANCE_DIR':str(work/'instance'),
        'DSH_DESKTOP_HOST':str(resources/'dsh'),
        'DSH_DESKTOP_RUNTIME_DIR':str(resources),
        'DSH_RUNTIME_DIR':str(resources),
        'DSH_NODE_EXECUTABLE':str(resources/'runtime/bin/node'),
        'DSH_NATIVE_REPLAY':str(replay),
        'DSH_NATIVE_FRAME_DIR':str(frames),
    })
    env.pop('DSH_NATIVE_OPEN_SESSION',None);env.pop('RUST_LOG',None);env.pop('DSH_PLUGIN_LOAD_MODE',None)
    stderr=(args.out/'soak-app.stderr.log').open('w')
    launch_ms=time.time_ns()//1_000_000;start=time.monotonic()
    p=subprocess.Popen([str(source),'--launch-trace',str(work/'launch-trace.jsonl')],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=stderr)
    meta={'binary':str(source),'fixture':str(args.fixture),'work':str(work),'pid':p.pid,'launch_epoch_ms':launch_ms,'minutes':args.minutes,'cycle_seconds':args.cycle_seconds,'replay_steps':cycles}
    samples=args.out/'soak-samples.jsonl'
    with samples.open('w') as out:
        print(json.dumps({'kind':'start',**meta}),file=out,flush=True)
        exited=False
        while time.monotonic()-start < args.minutes*60:
            now=time.time_ns()//1_000_000
            row={'kind':'sample','epoch_ms':now,'elapsed_seconds':round(time.monotonic()-start,3),'app_poll':p.poll()}
            try:row.update(memory(p.pid)[0])
            except Exception as error:row['memory_error']=str(error)
            print(json.dumps(row),file=out,flush=True)
            if p.poll() is not None:
                exited=True;break
            if args.test_replay_only and time.monotonic()-start>=20:break
            remaining=args.cycle_seconds-(time.monotonic()-start)%args.cycle_seconds
            time.sleep(min(args.cycle_seconds,max(1,remaining)))
        end={'kind':'end','epoch_ms':time.time_ns()//1_000_000,'elapsed_seconds':round(time.monotonic()-start,3),'app_poll':p.poll(),'exited_before_deadline':exited}
        print(json.dumps(end),file=out,flush=True)
    if p.poll() is None:stop_tree(p.pid)
    stderr.close()
    shutil.copy2(work/'replay.json',args.out/'soak-replay.json')
    print(json.dumps({'samples':str(samples),'work':str(work),'stderr':str(args.out/'soak-app.stderr.log'),'returncode':p.poll()},indent=2))
if __name__=='__main__':main()
