#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, glob
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-b22f89a8/lane-results/runtime-live-acceptance-b22')
WORKTREE=pathlib.Path('/Users/devin/dsh21-lane-runtime-live-acceptance-b22')
GUI=OUT/'macgui.py'
STATE=OUT/'runtime-state.json'
ACTIONS=OUT/'actions.jsonl'
BINARY='/tmp/dsh21rtab22-mnt/target/debug/dsh-gpui'

def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'t':time.time(),'action':action,**kw},sort_keys=True)+'\n')

def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def save_state(d): STATE.write_text(json.dumps(d,indent=2,sort_keys=True))

def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr}')
    return r.stdout.strip()

def shot(name):
    path=OUT/name
    gui('shot',path)
    data=path.read_bytes()
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data))
    return str(path)

def shot_region_rel(name,rx,ry,rw,rh):
    x,y,w,h=metrics(); path=OUT/name
    gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    data=path.read_bytes()
    log('screenshot_region',file=name,rx=rx,ry=ry,rw=rw,rh=rh,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data))
    return str(path)

def zoom_composer(name): return shot_region_rel(name,.56,.73,.43,.25)
def zoom_top(name): return shot_region_rel(name,.25,0.0,.72,.09)

def pid(): return int(state()['pid'])
def metrics():
    m=gui('metrics',pid())
    vals=tuple(int(float(x.strip().strip('()'))) for x in m.strip().strip('()').split(','))
    st=state(); st['window']={'x':vals[0],'y':vals[1],'w':vals[2],'h':vals[3]}; save_state(st)
    return vals

def rel(rx,ry):
    x,y,w,h=metrics(); return round(x+w*rx), round(y+h*ry)
def click_rel(rx,ry,name):
    x,y=rel(rx,ry); log('click',name=name,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def key(code,*mods): log('key',code=code,mods=mods); gui('key',code,*mods)
def type_text(text): log('type',chars=len(text),text=text); gui('type',text)

def process_tree(root):
    r=subprocess.run(['ps','-axo','pid=,ppid=,rss=,vsz=,stat=,comm=,args='],text=True,capture_output=True)
    rows=[]
    for line in r.stdout.splitlines():
        parts=line.split(None,6)
        if len(parts)<7: continue
        try: row={'pid':int(parts[0]),'ppid':int(parts[1]),'rss_kib':int(parts[2]),'vsz':int(parts[3]),'stat':parts[4],'comm':parts[5],'args':parts[6]}
        except ValueError: continue
        rows.append(row)
    bypp={}
    for row in rows: bypp.setdefault(row['ppid'],[]).append(row)
    out=[]
    def walk(p):
        for row in rows:
            if row['pid']==p: out.append(row)
        for ch in bypp.get(p,[]): walk(ch['pid'])
    walk(root)
    total=sum(r['rss_kib'] for r in out)
    return {'root_pid':root,'total_rss_kib':total,'total_rss_mib':round(total/1024,3),'processes':out}

def memory(label):
    d=process_tree(pid())
    (OUT/f'memory-{label}.json').write_text(json.dumps(d,indent=2))
    log('memory',label=label,total_rss_kib=d['total_rss_kib'],processes=[(p['pid'],p['comm'],p['rss_kib']) for p in d['processes']])
    return d

def session_events():
    root=OUT/'isolated-home/profiles/desktop/desktop-backend/sessions'
    files=sorted(root.glob('**/session.v4.jsonl*'), key=lambda p:p.stat().st_mtime) if root.exists() else []
    events=[]
    for src in files[-2:]:
        try:
            if src.suffix=='.zstd':
                data=subprocess.run(['zstd','-d','-c',str(src)],capture_output=True).stdout.decode(errors='replace')
            else: data=src.read_text(errors='replace')
            for line in data.splitlines():
                try: events.append(json.loads(line))
                except Exception: pass
        except Exception: pass
    return events

def aborted_count():
    n=0
    for e in session_events():
        if e.get('type')=='turn/end':
            reason=e.get('data',{}).get('reason') or {}
            if reason.get('kind')=='aborted': n+=1
    return n

def stderr_text():
    try: return (OUT/'dsh-gpui.stderr.log').read_text(errors='replace')
    except FileNotFoundError: return ''

def launch(fresh=True):
    if fresh:
        for name in ['isolated-home','instance','user-data']:
            p=OUT/name
            if p.exists(): shutil.rmtree(p)
            p.mkdir(parents=True)
        seed=OUT/'seed-settings.json'
        if seed.exists():
            target=OUT/'isolated-home/profiles/desktop/desktop-backend/settings.json'
            target.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2(seed,target)
    stdout=(OUT/'dsh-gpui.stdout.log').open('wb'); stderr=(OUT/'dsh-gpui.stderr.log').open('wb')
    env=os.environ.copy()
    env.update({
      'DSH_HOME':str(OUT/'isolated-home'),
      'DSH_DESKTOP_INSTANCE_DIR':str(OUT/'instance'),
      'DSH_DESKTOP_USER_DATA_DIR':str(OUT/'user-data'),
      'DSH_TRACE_STOP':'1',
      'RUST_BACKTRACE':'1',
    })
    p=subprocess.Popen([BINARY],cwd=str(WORKTREE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    save_state({'pid':p.pid,'launched_at':time.time(),'binary':BINARY})
    log('launch',pid=p.pid,binary=BINARY,fresh=fresh)
    time.sleep(.8)
    try: gui('activate',p.pid)
    except Exception as e: log('activate_error',error=str(e))
    shot('01-initial-startup.png')
    deadline=time.time()+35; ready=False
    while time.time()<deadline:
        text=stderr_text()
        if 'backend Ready' in text: ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    time.sleep(2.0)
    shot('02-ready-hero-or-session.png')
    try: save_state({**state(),'ready':ready,'window':dict(zip(('x','y','w','h'),metrics()))})
    except Exception as e: log('metrics_error',error=str(e))
    memory('base')
    log('backend_ready',ready=ready,exit=p.poll())
    print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll()}))

def composer_submit(text, ry=.50):
    gui('activate',pid()); click_rel(.47,ry,'composer-input'); time.sleep(.15); type_text(text); key(36)

def turn_escape():
    composer_submit('Count from 1 to 1000 with one number per line and no extra commentary.')
    time.sleep(1.0); shot('10-running-stop-visible.png'); zoom_composer('zoom-10-composer-stop.png'); zoom_top('zoom-10-header.png')
    time.sleep(1.3); shot('11-running-streaming-second-frame.png'); zoom_composer('zoom-11-composer-stop.png')
    key(53); time.sleep(.16); key(53)
    time.sleep(.7); shot('12-after-double-escape-700ms.png'); zoom_composer('zoom-12-composer-after-escape.png')
    time.sleep(2.0); shot('13-after-double-escape-3s.png'); zoom_top('zoom-13-header.png')
    memory('after-first')
    log('escape_abort_count_observed',count=aborted_count())

def turn_click():
    before=aborted_count()
    if before:
        composer_submit('Count from 5000 down to 1 with one number per line and no extra commentary.', .84)
        time.sleep(1.2); shot('20-click-test-running.png'); zoom_composer('zoom-20-composer-stop.png')
    else:
        log('click_test_uses_first_still_running_turn')
        shot('20-click-test-running.png')
    click_rel(.872,.795,'stop-button')
    time.sleep(.7); shot('21-after-stop-click-700ms.png'); zoom_composer('zoom-21-composer-after-stop-click.png')
    time.sleep(2.0); shot('22-after-stop-click-3s.png')
    memory('after-stop-click')
    log('click_abort_count_observed',before=before,count=aborted_count())

def complete_stats():
    composer_submit('Say OK.', .84)
    time.sleep(5.0); shot('30-completed-stats-visible.png'); zoom_top('zoom-30-header.png')
    memory('after-complete')
    click_rel(.53,.982,'turn-usage-pill')
    time.sleep(.9); shot('31-turn-usage-panel.png')
    key(53); time.sleep(.35)
    click_rel(.75,.982,'session-stats-pill')
    time.sleep(.9); shot('32-session-stats-panel.png')
    key(53); time.sleep(.35); shot('33-after-stats-close.png')

def workspace():
    gui('activate',pid())
    click_rel(.16,.376,'workspace-search-icon')
    time.sleep(1.0); shot('40-workspace-search-expanded.png')
    type_text('set')
    time.sleep(.8); shot('41-workspace-search-localized-results.png')
    key(53); time.sleep(.4)

def settings():
    gui('activate',pid())
    key(43,'command down')
    time.sleep(1.6); shot('50-settings-general-permission-catalog.png')
    click_rel(.59,.45,'appearance-dark-card')
    time.sleep(.8); shot('51-settings-dark-mutation.png')
    click_rel(.735,.45,'appearance-system-card')
    time.sleep(.8); shot('52-settings-system-roundtrip.png')
    key(53); time.sleep(.5); shot('53-settings-closed.png')

def terminal():
    gui('activate',pid())
    key(50,'control down')
    time.sleep(2.0); shot('60-terminal-created.png')
    click_rel(.895,.42,'terminal-screen')
    type_text('echo TERM_OK')
    key(36)
    time.sleep(1.2); shot('61-terminal-input-output.png')
    key(50,'control down')
    time.sleep(.8); shot('62-terminal-after-toggle.png')

def relaunch():
    try: key(12,'command down')
    except Exception as e: log('quit_key_error',error=str(e))
    time.sleep(2.0)
    launch(fresh=False)
    shot('70-relaunch-same-home.png')
    memory('relaunch')

def finish():
    try:
        gui('activate',pid()); key(12,'command down')
    except Exception as e: log('finish_key_error',error=str(e))
    time.sleep(2)
    memory('final')
    log('finish')

if __name__=='__main__':
    cmd=sys.argv[1]
    {'launch':launch,'relaunch_only':lambda: launch(fresh=False),'turn_escape':turn_escape,'turn_click':turn_click,'complete_stats':complete_stats,'workspace':workspace,'settings':settings,'terminal':terminal,'relaunch':relaunch,'finish':finish}[cmd]()
