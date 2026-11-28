#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-26987798/lane-results/runtime-live-acceptance-269')
WORKTREE=pathlib.Path('/Users/devin/dsh20-lane-runtime-live-acceptance-269')
GUI=OUT/'macgui.py'
STATE=OUT/'runtime-state.json'
ACTIONS=OUT/'actions.jsonl'

def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'t':time.time(),'action':action,**kw},sort_keys=True)+'\n')

def state():
    return json.loads(STATE.read_text()) if STATE.exists() else {}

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
    x,y,w,h=metrics()
    path=OUT/name
    gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    data=path.read_bytes()
    log('screenshot_region',file=name,rx=rx,ry=ry,rw=rw,rh=rh,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data))
    return str(path)

def zoom_composer(name):
    return shot_region_rel(name,.58,.76,.40,.23)

def zoom_top(name):
    return shot_region_rel(name,.25,0.0,.72,.085)

def pid(): return int(state()['pid'])
def metrics():
    m=gui('metrics',pid())
    vals=tuple(int(x.strip().strip('()')) for x in m.strip().strip('()').split(','))
    st=state(); st['window']={'x':vals[0],'y':vals[1],'w':vals[2],'h':vals[3]}; save_state(st)
    return vals

def rel(rx,ry):
    x,y,w,h=metrics()
    return round(x+w*rx), round(y+h*ry)

def click_rel(rx,ry,name):
    x,y=rel(rx,ry); log('click',name=name,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)

def move_rel(rx,ry,name):
    x,y=rel(rx,ry); log('move',name=name,x=x,y=y,rx=rx,ry=ry); gui('move',x,y)

def key(code,*mods):
    log('key',code=code,mods=mods); gui('key',code,*mods)

def type_text(text):
    log('type',chars=len(text),text=text); gui('type',text)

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

def launch():
    for name in ['isolated-home','instance','user-data']:
        p=OUT/name
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    seed=OUT/'seed-settings.json'
    if seed.exists():
        target=OUT/'isolated-home/profiles/desktop/desktop-backend/settings.json'
        target.parent.mkdir(parents=True,exist_ok=True)
        shutil.copy2(seed,target)
        log('seed_settings',source=str(seed),target=str(target))
    binary='/tmp/dsh20-rta269-target/debug/dsh-gpui'
    stdout=(OUT/'dsh-gpui.stdout.log').open('wb')
    stderr=(OUT/'dsh-gpui.stderr.log').open('wb')
    env=os.environ.copy()
    env.update({
      'DSH_HOME':str(OUT/'isolated-home'),
      'DSH_DESKTOP_INSTANCE_DIR':str(OUT/'instance'),
      'DSH_DESKTOP_USER_DATA_DIR':str(OUT/'user-data'),
      'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b',
    })
    p=subprocess.Popen([binary],cwd=str(WORKTREE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    save_state({'pid':p.pid,'launched_at':time.time(),'binary':binary})
    log('launch',pid=p.pid,binary=binary)
    # Capture very early connecting/disconnected shell state.
    time.sleep(0.8)
    try: gui('activate',p.pid)
    except Exception as e: log('activate_error',error=str(e))
    shot('01-initial-connecting.png')
    deadline=time.time()+35
    ready=False
    while time.time()<deadline:
        try: text=(OUT/'dsh-gpui.stderr.log').read_text(errors='replace')
        except FileNotFoundError: text=''
        if 'backend Ready' in text:
            ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    time.sleep(2.2)
    shot('02-connected-hero.png')
    try: save_state({**state(),'ready':ready,'window':dict(zip(('x','y','w','h'),metrics()))})
    except Exception as e: log('metrics_error',error=str(e))
    memory('base')
    log('backend_ready',ready=ready,exit=p.poll())
    print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll()}))

def composer_submit(text, ry=.50):
    gui('activate',pid())
    click_rel(.47,ry,'composer-input')
    time.sleep(.15)
    type_text(text)
    key(36)

def turn1():
    composer_submit('Count from 1 to 200 with one number per line and no extra commentary.')
    time.sleep(0.9); shot('03-running-stop-visible.png'); zoom_composer('zoom-03-composer-button.png'); zoom_top('zoom-03-top-edge.png')
    time.sleep(1.2); shot('04-running-streaming-second-view.png'); zoom_composer('zoom-04-composer-button.png')
    time.sleep(1.2); shot('04b-running-streaming-third-view.png'); zoom_composer('zoom-04b-composer-button.png')
    # Oracle default stop sequence: two independent Escape presses inside 500ms.
    key(53); time.sleep(.16); key(53)
    time.sleep(.8); shot('05-after-double-escape-800ms.png'); zoom_composer('zoom-05-composer-button.png')
    time.sleep(2.2); shot('06-after-double-escape-3s.png'); zoom_composer('zoom-06-composer-button.png')
    memory('after-first-turn')

def turn2():
    composer_submit('Say OK.', .84)
    time.sleep(1.0); shot('07-second-turn-running.png'); zoom_composer('zoom-07-composer-button.png')
    time.sleep(5.0); shot('08-second-turn-complete-stats.png'); zoom_top('zoom-08-top-edge.png')
    memory('after-second-turn')

def usage_stats():
    gui('activate',pid())
    click_rel(.45,.80,'turn-usage-pill')
    time.sleep(.8); shot('09-turn-usage-panel.png')
    key(53)
    time.sleep(.3)
    click_rel(.47,.982,'session-stats-pill')
    time.sleep(.8); shot('10-session-stats-panel.png')
    key(53)
    time.sleep(.3); shot('11-after-stats-close.png')

def terminal():
    gui('activate',pid())
    key(50,'control down')
    time.sleep(2.0); shot('12-terminal-created.png')
    click_rel(.895,.42,'terminal-screen')
    type_text('echo TERM_OK')
    key(36)
    time.sleep(1.2); shot('13-terminal-input-output.png')
    # Close the zsh tab; the picker should return rather than leaving a dead terminal surface.
    click_rel(.812,.026,'terminal-tab-close')
    time.sleep(.8); shot('14-terminal-after-close-picker.png')

def workspace_files():
    gui('activate',pid())
    click_rel(.84,.51,'workspace-files-picker-row')
    time.sleep(1.4); shot('15-workspace-files-panel.png')
    shot_region_rel('zoom-15-search-placeholder.png',.72,.035,.27,.14)

def settings():
    gui('activate',pid())
    key(43,'command down')  # comma
    time.sleep(1.6); shot('16-settings-general.png')
    click_rel(.59,.45,'appearance-dark-card')
    time.sleep(1.0); shot('17-settings-dark-mutation.png')
    click_rel(.735,.45,'appearance-system-card')
    time.sleep(1.0); shot('18-settings-system-roundtrip.png')
    key(53)
    time.sleep(.6); shot('19-settings-closed-after-roundtrip.png')
    memory('final')

def finish():
    gui('activate',pid())
    key(12,'command down') # q
    deadline=time.time()+8
    root=pid()
    while time.time()<deadline:
        r=subprocess.run(['ps','-p',str(root)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        if r.returncode: break
        time.sleep(.3)
    shot('20-final-screen-after-quit.png')
    log('finish')

if __name__=='__main__':
    cmd=sys.argv[1]
    {'launch':launch,'turn1':turn1,'turn2':turn2,'usage_stats':usage_stats,'terminal':terminal,'workspace_files':workspace_files,'settings':settings,'finish':finish}[cmd]()
