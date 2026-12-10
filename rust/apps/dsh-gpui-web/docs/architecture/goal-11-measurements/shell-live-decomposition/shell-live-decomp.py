#!/usr/bin/env python3
"""Packaged cold shell.live decomposition harness.

Runs one untimed profile-preparation launch, then purge-cold measured launches.
It externally observes child process appearance/RSS/CPU at 50 ms granularity and
parses the packaged app's own timestamped INFO boot log. It does not modify the
app or measurement target. stderr is captured per run and token values are
redacted before evidence is written.
"""
import argparse,datetime,json,math,os,re,shutil,statistics,subprocess,tempfile,threading,time
from pathlib import Path

APP=Path('/Users/devin/g13-app/DSH.app')
BIN=APP/'Contents/MacOS/dsh-native'
MARKS=('process.start','backend.spawned','gpui.app.start','input.ready','focus.ready','frame.first.presented','shell.live')
KEY_PATTERNS={
 'composing':'profile boot: composing entries',
 'host_ready':'dsh host ready',
 'composition_settled':'profile boot: composition settled',
 'activation_waiting':'profile boot: activation waiting for demand',
 'activation_demanded':'profile boot: activation demanded',
 'browser_bound':'profile boot: browser compatibility entries bound natively',
 'legacy_payload_start':'profile boot: materializing legacy payload',
 'legacy_payload_settled':'profile boot: legacy payload settled',
 'activation_started':'profile boot: activation started',
 'module_roots':'watching module roots',
 'activation_settled':'profile boot: activation settled',
 'composition_diff':'profile composition activation diff',
}
ANSI=re.compile(r'\x1b\[[0-9;]*m')
LOGTS=re.compile(r'^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d+Z)\s+(INFO|DEBUG|WARN|ERROR)\s+')
TOKEN=re.compile(r'token=[^\s]+')

def parse_ps_time(value):
    try:
        bits=value.split(':')
        if len(bits)==2: return int(bits[0])*60+float(bits[1])
        if len(bits)==3: return int(bits[0])*3600+int(bits[1])*60+float(bits[2])
    except Exception: pass
    return None

def ps_table():
    out=subprocess.run(['/bin/ps','-axo','pid=,ppid=,rss=,time=,command='],check=True,capture_output=True,text=True).stdout
    table={}
    for line in out.splitlines():
        parts=line.split(None,4)
        if len(parts)==5 and parts[0].isdigit():
            table[int(parts[0])]={'ppid':int(parts[1]),'rss_kib':int(parts[2]),'cpu_seconds':parse_ps_time(parts[3]),'command':parts[4]}
    return table

def descendant_pids(root,table):
    children={}
    for pid,row in table.items(): children.setdefault(row['ppid'],[]).append(pid)
    out=[]; stack=list(children.get(root,[]))
    while stack:
        pid=stack.pop(); out.append(pid); stack.extend(children.get(pid,[]))
    return out

def stop_pid(pid):
    try: os.kill(pid,15)
    except ProcessLookupError: return

class Monitor(threading.Thread):
    def __init__(self,root_pid):
        super().__init__(daemon=True)
        self.root_pid=root_pid; self.stop_event=threading.Event(); self.samples=[]; self.first_node=None; self.errors=[]
    def run(self):
        while not self.stop_event.is_set():
            now=time.time_ns()//1_000_000
            try:
                table=ps_table()
                rows=[]
                for pid in [self.root_pid]+descendant_pids(self.root_pid,table):
                    row=table.get(pid)
                    if row: rows.append({'pid':pid,'ppid':row['ppid'],'rss_kib':row['rss_kib'],'cpu_seconds':row['cpu_seconds'],'command':row['command']})
                self.samples.append({'time':now,'processes':rows})
                if self.first_node is None:
                    for row in rows:
                        if row['pid']!=self.root_pid and ('/runtime/bin/node' in row['command'] or row['command'].endswith(' node') or '/node ' in row['command']):
                            self.first_node={'time':now,'pid':row['pid'],'command':row['command']}
                            break
            except Exception as error:
                self.errors.append({'time':now,'error':repr(error)})
            self.stop_event.wait(.05)
    def finish(self):
        self.stop_event.set(); self.join(timeout=2)

def read_marks(path):
    marks={}
    if not path.exists(): return marks
    for line in path.read_text().splitlines():
        try:
            row=json.loads(line)
            if row.get('event') and row.get('time') is not None: marks[row['event']]=int(row['time'])
        except Exception: pass
    return marks

def parse_log(path,launch_ms):
    events={}; counts={'legacy_plugin_lines':0}; fields={}
    if not path.exists(): return events,counts,fields
    for raw in path.read_text(errors='replace').splitlines():
        line=ANSI.sub('',raw)
        if line.startswith('dsh: plugin '): counts['legacy_plugin_lines']+=1
        match=LOGTS.match(line)
        if not match: continue
        try:
            epoch=int(datetime.datetime.fromisoformat(match.group(1).replace('Z','+00:00')).timestamp()*1000)
        except Exception: continue
        rel=epoch-launch_ms
        for key,pattern in KEY_PATTERNS.items():
            if pattern in line and key not in events: events[key]=rel
        if 'profile boot: activation started' in line:
            m=re.search(r'required_entries=(\d+)',line)
            if m: fields['required_entries']=int(m.group(1))
        if 'profile boot: activation settled' in line:
            m=re.search(r'active=(\d+)',line)
            if m: fields['active_count']=int(m.group(1))
        if 'profile boot: composition settled' in line:
            m=re.search(r'entries=(\d+)',line)
            if m: fields['composed_entries']=int(m.group(1))
    return events,counts,fields

def rel_marks(marks,launch_ms):
    return {mark:marks[mark]-launch_ms for mark in sorted(marks)}

def summarize(values):
    values=sorted(v for v in values if v is not None)
    if not values:return {'n':0,'median':None,'p90':None,'values':[]}
    return {'n':len(values),'median':statistics.median(values),'p90':values[math.ceil(len(values)*.9)-1],'values':values}

def launch_once(work,env,log_path,observe,binary,preflight=False):
    trace=work/('preflight-trace.jsonl' if preflight else f'trace-{log_path.stem}.jsonl')
    launch_ms=time.time_ns()//1_000_000
    with log_path.open('wb') as log:
        child=subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=log,stderr=subprocess.STDOUT)
        monitor=Monitor(child.pid); monitor.start()
        deadline=time.monotonic()+observe
        if preflight:
            # Match the canonical input-cold preflight exactly: stop once the
            # input/focus marks exist. That is just before activation is demanded;
            # it deliberately does not warm plugin activation.
            preflight_marks=('process.start','frame.first.presented','input.ready','focus.ready')
            while time.monotonic()<deadline:
                marks=read_marks(trace)
                if all(mark in marks for mark in preflight_marks): break
                if child.poll() is not None: break
                time.sleep(.05)
        else:
            while time.monotonic()<deadline and child.poll() is None: time.sleep(.05)
        table=ps_table()
        descendants=descendant_pids(child.pid,table)
        memory=[]
        for pid in [child.pid]+descendants:
            row=table.get(pid)
            if row: memory.append({'pid':pid,'ppid':row['ppid'],'rss_kib':row['rss_kib'],'cpu_seconds':row['cpu_seconds'],'command':row['command']})
        monitor.finish()
        if child.poll() is None:
            child.terminate()
            try: child.wait(timeout=5)
            except subprocess.TimeoutExpired: child.kill(); child.wait()
        for pid in reversed(descendants): stop_pid(pid)
    marks=read_marks(trace)
    # Scrub the local web auth token before the log becomes evidence.
    if log_path.exists():
        text=log_path.read_text(errors='replace')
        log_path.write_text(TOKEN.sub('token=REDACTED',text))
    events,counts,fields=parse_log(log_path,launch_ms)
    row={'launch_epoch_ms':launch_ms,'marks':rel_marks(marks,launch_ms),'log_events':events,'log_counts':counts,'log_fields':fields,
         'first_node':None,'memory':memory,'monitor_error_count':len(monitor.errors),'monitor_samples':len(monitor.samples)}
    if monitor.first_node:
        row['first_node']={**monitor.first_node,'elapsed_ms':monitor.first_node['time']-launch_ms}
    # Keep only node/client lifecycle samples, not every process-list sample, in
    # the committed evidence. The 50 ms cadence is recorded in the methodology.
    node_samples=[]
    for sample in monitor.samples:
        nodes=[p for p in sample['processes'] if p['pid']!=child.pid and ('/runtime/bin/node' in p['command'] or p['command'].endswith(' node') or '/node ' in p['command'])]
        client=next((p for p in sample['processes'] if p['pid']==child.pid),None)
        if nodes or client:
            node_samples.append({'time':sample['time']-launch_ms,'client':client,'nodes':nodes})
    row['process_samples']=node_samples
    return row

def pct_interval(rows,a,b):
    return summarize([r['log_events'].get(b,r['marks'].get(b))-r['log_events'].get(a,r['marks'].get(a)) if r['log_events'].get(b,r['marks'].get(b)) is not None and r['log_events'].get(a,r['marks'].get(a)) is not None else None for r in rows])

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--store',type=Path,required=True)
    ap.add_argument('--out',type=Path,required=True)
    ap.add_argument('--label',required=True)
    ap.add_argument('--runs',type=int,default=5)
    ap.add_argument('--observe-seconds',type=float,default=12)
    args=ap.parse_args()
    if args.out.exists(): raise SystemExit(f'output exists: {args.out}')
    args.out.mkdir(parents=True)
    with tempfile.TemporaryDirectory(dir='/Users/devin/g11p-results',prefix='.shell-decomp-',ignore_cleanup_errors=True) as td:
        work=Path(td)
        for directory in ('home','web-backend'):
            shutil.copytree(args.store/directory,work/directory,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))
        env=os.environ.copy()
        env.update({
            'DSH_DESKTOP_USER_DATA_DIR':str(work/'profile'),'DSH_DESKTOP_INSTANCE_DIR':str(work/'instance'),
            'DSH_HOME':str(work/'home'),'DSH_WEB_STATE_DIR':str(work/'web-backend'),
            'DSH_DESKTOP_HOST':str(APP/'Contents/Resources/dsh'),
            'DSH_DESKTOP_RUNTIME_DIR':str(APP/'Contents/Resources'),'DSH_RUNTIME_DIR':str(APP/'Contents/Resources'),
            'DSH_NODE_EXECUTABLE':str(APP/'Contents/Resources/runtime/bin/node'),
        })
        env['RUST_LOG']='info'; env.pop('DSH_NATIVE_OPEN_SESSION',None)
        # Copy the executable exactly as input-cold-bench.py does so launch
        # identity and filesystem layout match the canonical ruler.
        binary=work/BIN.name
        shutil.copy2(BIN,binary)
        rows=[]
        pre=launch_once(work,env,args.out/'preflight.log',20,binary,preflight=True)
        (args.out/'preflight.json').write_text(json.dumps(pre,indent=2))
        for index in range(1,args.runs+1):
            subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,timeout=60,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            row=launch_once(work,env,args.out/f'run-{index}.log',args.observe_seconds,binary)
            row.update(kind='sample',label=args.label,run=index,observe_seconds=args.observe_seconds)
            rows.append(row)
            with (args.out/f'run-{index}.json').open('w') as f: json.dump(row,f,indent=2)
            print(args.label,index,'shell',row['marks'].get('shell.live'),'activation',row['log_events'].get('activation_started'),row['log_events'].get('activation_settled'),flush=True)
        keys=sorted({key for row in rows for key in row['log_events']}|{key for row in rows for key in row['marks']}|{'first_node'})
        timing={}
        for key in keys:
            vals=[]
            for row in rows:
                value=row['log_events'].get(key,row['marks'].get(key))
                if key=='first_node': value=row.get('first_node',{}).get('elapsed_ms') if row.get('first_node') else None
                vals.append(value)
            timing[key]=summarize(vals)
        intervals={
            'input_to_activation_demand':pct_interval(rows,'input.ready','activation_demanded'),
            'demand_to_activation_started':pct_interval(rows,'activation_demanded','activation_started'),
            'activation_duration':pct_interval(rows,'activation_started','activation_settled'),
            'settled_to_shell_live':pct_interval(rows,'activation_settled','shell.live'),
            'input_to_shell_live':pct_interval(rows,'input.ready','shell.live'),
            'backend_spawned_to_input':pct_interval(rows,'backend.spawned','input.ready'),
            'node_spawn_to_activation_started':summarize([(row['log_events'].get('activation_started')-row['first_node']['elapsed_ms']) if row['log_events'].get('activation_started') is not None and row.get('first_node') else None for row in rows]),
        }
        summary={'kind':'summary','label':args.label,'runs':len(rows),'timing_ms':timing,'intervals_ms':intervals,
                 'log_fields':{key:summarize([row['log_fields'].get(key) for row in rows]) for key in sorted({k for row in rows for k in row['log_fields']})},
                 'legacy_plugin_lines':summarize([row['log_counts']['legacy_plugin_lines'] for row in rows])}
        (args.out/'summary.json').write_text(json.dumps(summary,indent=2))
        print(json.dumps(summary,indent=2),flush=True)

if __name__=='__main__': main()
