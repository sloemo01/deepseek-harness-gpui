#!/usr/bin/env python3
"""Purge-cold/warm input and RSS measurement for packaged OpenCode (Rune).

The input mark is the first wall-clock inspect-socket tree containing the real
session draft composer prompt as a focusable textbox. It is an observational
proxy for Rune input readiness, not an in-product launch-trace mark; polling
uses one JSON-RPC tree request every 50 ms and is reported as part of the
method. Cold runs stop the isolated opencode service before purge. Warm runs
keep that service alive, matching Rune's daemon-assisted normal launch shape.
"""
import argparse,json,math,os,shutil,socket,statistics,subprocess,sys,tempfile,time
from pathlib import Path

APP=Path('/Users/devin/g11p-opencode/OpenCode (Rune).app')
BIN=APP/'Contents/MacOS/opencode-desktop'
ROOT=Path('/Users/devin/g11p-opencode/bench-home')

def pct(values,unit):
    values=sorted(values)
    return {'n':len(values),f'median_{unit}':statistics.median(values) if values else None,f'p90_{unit}':values[math.ceil(len(values)*.9)-1] if values else None,'values':values}

def ps_table():
    out=subprocess.run(['/bin/ps','-axo','pid=,ppid=,rss=,command='],check=True,capture_output=True,text=True).stdout
    table={}
    for line in out.splitlines():
        parts=line.split(None,3)
        if len(parts)==4 and parts[0].isdigit(): table[int(parts[0])]={'ppid':int(parts[1]),'rss_kib':int(parts[2]),'command':parts[3]}
    return table

def descendants(pid,table):
    children={}
    for p,row in table.items(): children.setdefault(row['ppid'],[]).append(p)
    out=[]; stack=list(children.get(pid,[]))
    while stack:
        p=stack.pop(); out.append(p); stack.extend(children.get(p,[]))
    return out

def service_pids(table):
    marker=str(ROOT/'Library/Application Support/rune-opencode/cli')
    return [pid for pid,row in table.items() if row['command'].startswith(marker) and 'opencode-cli' in row['command']]

def stop(pid):
    try: os.kill(pid,15)
    except ProcessLookupError: return
    deadline=time.monotonic()+2
    while time.monotonic()<deadline:
        try: os.kill(pid,0)
        except ProcessLookupError: return
        time.sleep(.05)
    try: os.kill(pid,9)
    except ProcessLookupError: pass

def stop_services():
    table=ps_table()
    for pid in service_pids(table): stop(pid)

def rpc_tree(sockpath):
    s=socket.socket(socket.AF_UNIX); s.settimeout(1.5); s.connect(sockpath)
    s.sendall(json.dumps({'jsonrpc':'2.0','id':1,'method':'tree','params':{}}).encode()+b'\n')
    data=b''
    try:
        while not data.endswith(b'\n') and len(data)<20_000_000:
            chunk=s.recv(65536)
            if not chunk: break
            data+=chunk
    except socket.timeout: pass
    s.close()
    if not data: raise RuntimeError('empty tree response')
    return json.loads(data)['result']

def prompt_state(tree):
    prompt=False; focused=False; textboxes=0
    for e in tree.get('tree',{}).get('elements',[]):
        if e.get('role')=='textbox':
            textboxes+=1
            if e.get('key')=='prompt' and e.get('focusable'):
                prompt=True; focused=focused or bool(e.get('focused'))
    return prompt,focused,textboxes

def memory(client_pid):
    table=ps_table()
    selected=[]; seen=set()
    def add_tree(root,role):
        if root not in table or root in seen: return
        for pid in [root]+descendants(root,table):
            if pid in seen or pid not in table: continue
            seen.add(pid); row=table[pid]
            base=os.path.basename(row['command'].split(None,1)[0] if row['command'].split() else '')
            assigned=role if pid==root else ('service' if 'opencode-cli' in row['command'] else 'other')
            selected.append({'pid':pid,'ppid':row['ppid'],'role':assigned,'rss_kib':row['rss_kib'],'command':base})
    add_tree(client_pid,'client')
    for pid in service_pids(table): add_tree(pid,'service')
    roles={}
    for row in selected: roles[row['role']]=roles.get(row['role'],0)+row['rss_kib']
    return {'processes':selected,'role_rss_kib':roles,'total_rss_kib':sum(x['rss_kib'] for x in selected)}

def launch(index,mode,home,sockpath,observe):
    env=os.environ.copy()
    env.update(HOME=str(home),XDG_STATE_HOME=str(home/'state'),XDG_CONFIG_HOME=str(home/'config'),XDG_DATA_HOME=str(home/'data'))
    start=time.time_ns()//1_000_000
    p=subprocess.Popen([str(BIN),'--inspect-socket',sockpath],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    first_tree=None; input_ms=None; focus_ms=None; tree_error=None; frames=0
    deadline=time.monotonic()+observe
    while time.monotonic()<deadline:
        if os.path.exists(sockpath):
            try:
                tree=rpc_tree(sockpath); frames+=1
                now=time.time_ns()//1_000_000
                if first_tree is None: first_tree=now-start
                prompt,focused,textboxes=prompt_state(tree)
                if prompt and input_ms is None: input_ms=now-start
                if focused and focus_ms is None: focus_ms=now-start
                if input_ms is not None and focus_ms is not None: break
            except Exception as error:
                tree_error=str(type(error).__name__)
        if p.poll() is not None: raise RuntimeError(f'opencode exited status {p.returncode}')
        time.sleep(.05)
    # Continue through the fixed memory observation window after input is ready.
    while time.monotonic()<deadline:
        if p.poll() is not None: raise RuntimeError(f'opencode exited status {p.returncode}')
        time.sleep(.05)
    mem=memory(p.pid)
    child_desc=descendants(p.pid,ps_table())
    p.terminate()
    try:p.wait(timeout=5)
    except subprocess.TimeoutExpired:p.kill();p.wait()
    if mode=='cold':
        for pid in child_desc: stop(pid)
        stop_services()
    else:
        # The app owns no service relationship after termination in Rune's
        # daemon model. Keep the isolated service alive for warm launches.
        pass
    try: os.unlink(sockpath)
    except FileNotFoundError: pass
    return {'kind':'sample','mode':mode,'run':index,'launch_epoch_ms':start,'input_ms':input_ms,'focus_ms':focus_ms,'first_tree_ms':first_tree,'tree_polls':frames,'tree_error':tree_error,'memory':mem}

def one_preflight(home,sockpath):
    row=launch(0,'preflight',home,sockpath,8)
    stop_services()
    return row

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--jsonl',type=Path,required=True)
    ap.add_argument('--runs',type=int,default=5)
    ap.add_argument('--observe-seconds',type=float,default=8)
    args=ap.parse_args()
    if args.jsonl.exists(): raise SystemExit(f'output exists: {args.jsonl}')
    shutil.rmtree(ROOT,ignore_errors=True); ROOT.mkdir(parents=True)
    sock='/tmp/opencode-rune-bench.sock'
    try: os.unlink(sock)
    except FileNotFoundError: pass
    rows=[]
    pre=one_preflight(ROOT,sock)
    rows.append({**pre,'kind':'preflight'})
    with args.jsonl.open('x') as out:
        for row in rows: out.write(json.dumps(row)+'\n')
        for mode in ('cold','warm'):
            mode_rows=[]
            if mode=='warm':
                # Re-prime the service after the cold series, then leave it running.
                warm_prime=launch(0,'warm-prime',ROOT,sock,args.observe_seconds)
                out.write(json.dumps({**warm_prime,'kind':'warm-prime'})+'\n')
            for i in range(1,args.runs+1):
                if mode=='cold':
                    stop_services(); subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,timeout=60,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                try:
                    row=launch(i,mode,ROOT,sock,args.observe_seconds)
                finally:
                    pass
                row['position']=i
                out.write(json.dumps(row)+'\n'); out.flush(); mode_rows.append(row)
            summary={'kind':'summary','mode':mode,'runs':len(mode_rows),
                'input_ms':pct([r['input_ms'] for r in mode_rows if r['input_ms'] is not None],'ms'),
                'focus_ms':pct([r['focus_ms'] for r in mode_rows if r['focus_ms'] is not None],'ms'),
                'first_tree_ms':pct([r['first_tree_ms'] for r in mode_rows if r['first_tree_ms'] is not None],'ms'),
                'total_rss_kib':pct([r['memory']['total_rss_kib'] for r in mode_rows],'kib')}
            roles=sorted({role for r in mode_rows for role in r['memory']['role_rss_kib']})
            summary['role_rss_kib']={role:pct([r['memory']['role_rss_kib'].get(role,0) for r in mode_rows],'kib') for role in roles}
            out.write(json.dumps(summary)+'\n'); out.flush()
            print(mode,json.dumps(summary,indent=2),flush=True)
    stop_services()

if __name__=='__main__': main()
