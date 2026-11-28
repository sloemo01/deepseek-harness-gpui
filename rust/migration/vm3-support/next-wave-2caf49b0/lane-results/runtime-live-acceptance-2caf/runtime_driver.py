#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2caf49b0/lane-results/runtime-live-acceptance-2caf')
WORKTREE=pathlib.Path('/Users/devin/dsh22-lane-runtime-live-acceptance-2caf')
GUI=OUT/'macgui.py'
STATE=OUT/'runtime-state.json'
ACTIONS=OUT/'actions.jsonl'
BINARY='/tmp/dsh22-runtime-live-acceptance-2caf-target/debug/dsh-gpui'

def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'t':time.time(),'action':action,**kw},sort_keys=True)+'\n')

def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def save_state(d): STATE.write_text(json.dumps(d,indent=2,sort_keys=True))

def gui(*args, check=True):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if check and r.returncode: raise RuntimeError(f'gui {args}: {r.stderr}')
    return r.stdout.strip()

def shot(name):
    path=OUT/name
    gui('shot',path)
    data=path.read_bytes()
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data))
    return str(path)

def shot_rel(name,rx,ry,rw,rh):
    x,y,w,h=metrics()
    path=OUT/name
    gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    data=path.read_bytes()
    log('screenshot-region',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),rect=[rx,ry,rw,rh])
    return str(path)

def pid(): return int(state()['pid'])
def running():
    try: os.kill(pid(),0); return True
    except Exception: return False

def metrics():
    m=gui('metrics',pid())
    vals=tuple(int(float(x.strip().strip('()'))) for x in m.strip().strip('()').split(','))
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
    log('memory',label=label,total_rss_kib=d['total_rss_kib'],total_rss_mib=d['total_rss_mib'],processes=[(p['pid'],p['comm'],p['rss_kib']) for p in d['processes']])
    return d

def prepare_home():
    for name in ['isolated-home','instance','user-data']:
        p=OUT/name
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    seed=OUT/'seed-settings.json'
    target=OUT/'isolated-home/profiles/desktop/desktop-backend/settings.json'
    target.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(seed,target)
    fixture=OUT/'isolated-home/profiles/desktop/rta-search-file.txt'
    fixture.write_text('workspace search fixture\n')
    log('seed_settings',target=str(target),fixture=str(fixture))

def spawn(tag):
    stdout=(OUT/f'dsh-gpui.{tag}.stdout.log').open('wb')
    stderr=(OUT/f'dsh-gpui.{tag}.stderr.log').open('wb')
    env=os.environ.copy()
    env.update({
      'DSH_HOME':str(OUT/'isolated-home'),
      'DSH_DESKTOP_INSTANCE_DIR':str(OUT/'instance'),
      'DSH_DESKTOP_USER_DATA_DIR':str(OUT/'user-data'),
      'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b',
      'DSH_BROWSER_MODEL_PROVIDER':'nvidia-nim',
      'RUST_BACKTRACE':'1',
    })
    p=subprocess.Popen([BINARY],cwd=str(WORKTREE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    save_state({'pid':p.pid,'launched_at':time.time(),'binary':BINARY,'tag':tag})
    log('launch',pid=p.pid,binary=BINARY,tag=tag)
    time.sleep(0.8)
    try: gui('activate',p.pid)
    except Exception as e: log('activate_error',error=str(e),tag=tag)
    shot(f'01-{tag}-connecting.png')
    deadline=time.time()+35
    ready=False
    while time.time()<deadline:
        try: text=(OUT/f'dsh-gpui.{tag}.stderr.log').read_text(errors='replace')
        except FileNotFoundError: text=''
        if 'backend Ready' in text:
            ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    time.sleep(2.2)
    shot(f'02-{tag}-ready.png')
    try: save_state({**state(),'ready':ready,'window':dict(zip(('x','y','w','h'),metrics()))})
    except Exception as e: log('metrics_error',error=str(e))
    log('backend_ready',ready=ready,exit=p.poll(),tag=tag)
    return {'pid':p.pid,'ready':ready,'exit':p.poll()}

def launch():
    if ACTIONS.exists(): ACTIONS.unlink()
    prepare_home()
    result=spawn('initial')
    memory('base')
    print(json.dumps(result))

def quit_current(label):
    if not running(): return True
    try: gui('activate',pid())
    except Exception as e: log('activate_before_quit_error',error=str(e))
    key(12,'command down')
    root=pid(); deadline=time.time()+10
    while time.time()<deadline:
        try: os.kill(root,0)
        except OSError: log('quit',label=label,clean=True); return True
        time.sleep(.3)
    log('quit',label=label,clean=False)
    return False

def relaunch():
    quit_current('initial-relaunch-check')
    time.sleep(1.0)
    result=spawn('relaunch')
    memory('relaunch-base')
    # Hover the workspace/project/session rows whose oracle display switching previously
    # exposed the GPUI prepaint/paint lifecycle defect.
    for rx,ry,name in [(.11,.385,'workspace-row-hover'),(.11,.435,'session-row-hover'),(.18,.328,'workspace-header-hover')]:
        move_rel(rx,ry,name); time.sleep(.45)
    shot('03-hover-workspace-rows.png')
    log('hover_process_alive',alive=running())
    # Open the sidebar workspace/session search and capture placeholder localization before typing.
    click_rel(.166,.328,'sidebar-workspace-search-icon')
    time.sleep(.7)
    shot('04-sidebar-workspace-search-empty.png')
    shot_rel('zoom-04-sidebar-workspace-search-placeholder.png',.025,.29,.25,.16)
    type_text('count')
    time.sleep(.6)
    shot('05-sidebar-workspace-search-query.png')
    key(53)
    time.sleep(.3)
    print(json.dumps(result))

def workspace_sidebar_search_corrected():
    gui('activate',pid())
    key(53)
    time.sleep(.3)
    click_rel(.143,.328,'sidebar-workspace-search-icon-corrected')
    time.sleep(.7)
    shot('06-sidebar-workspace-search-empty-corrected.png')
    shot_rel('zoom-06-sidebar-workspace-search-placeholder.png',.025,.29,.25,.16)
    type_text('count')
    time.sleep(.6)
    shot('07-sidebar-workspace-search-query-corrected.png')
    key(53)
    time.sleep(.3)

def composer_submit(text, ry=.84):
    gui('activate',pid())
    click_rel(.47,ry,'composer-input')
    time.sleep(.15)
    type_text(text)
    key(36)

def turn1():
    composer_submit('Count from 1 to 200 with one number per line and no extra commentary.', .50)
    time.sleep(1.1); shot('10-turn1-running.png'); shot_rel('zoom-10-composer-stop.png',.30,.82,.62,.16)
    time.sleep(1.1); shot('11-turn1-streaming.png'); shot_rel('zoom-11-composer-stop.png',.30,.82,.62,.16)
    key(53); time.sleep(.16); key(53)
    time.sleep(.8); shot('12-turn1-after-double-escape-800ms.png')
    time.sleep(2.0); shot('13-turn1-stopped-state.png')
    shot_rel('zoom-13-session-title.png',.025,.34,.25,.14)
    memory('after-first-turn')

def turn2():
    composer_submit('Say OK.', .84)
    time.sleep(1.0); shot('14-turn2-running.png')
    time.sleep(5.0); shot('15-turn2-complete-stats.png')
    memory('after-second-turn')

def stopclick():
    composer_submit('Count from 1 to 120 with one number per line and no extra commentary.', .84)
    time.sleep(1.2); shot('16-stopclick-running.png'); shot_rel('zoom-16-stopclick-button-before.png',.76,.84,.20,.13)
    click_rel(.868,.928,'composer-stop-button')
    time.sleep(.8); shot('17-stopclick-after-800ms.png'); shot_rel('zoom-17-stopclick-button-after.png',.76,.84,.20,.13)
    time.sleep(2.2); shot('18-stopclick-stopped-state.png')
    memory('after-stop-click')

def toolturn():
    composer_submit('Use the bash tool exactly once to run printf TOOL_OK and then reply exactly TOOL_DONE.', .84)
    time.sleep(4.0); shot('19-tool-turn-4s.png')
    time.sleep(5.0); shot('20-tool-turn-9s.png')
    time.sleep(7.0); shot('21-tool-turn-16s.png')
    memory('after-tool-turn')

def stats():
    click_rel(.43,.799,'usage-pill')
    time.sleep(1.3); shot('22-turn-usage-panel.png')
    key(53)
    time.sleep(.3)
    click_rel(.505,.975,'stats-pills')
    time.sleep(1.3); shot('23-session-stats-panel.png')
    key(53)
    time.sleep(.3)

def terminal():
    gui('activate',pid())
    key(50,'control down')
    time.sleep(2.0); shot('24-terminal-created.png')
    click_rel(.86,.30,'terminal-screen')
    type_text('echo TERM_OK')
    key(36)
    time.sleep(1.5); shot('25-terminal-input-output.png')
    click_rel(.81,.029,'terminal-tab-close-x')
    time.sleep(1.0); shot('26-terminal-after-close.png')

def workspace_files():
    # After terminal close the panel picker is visible; choose Workspace files.
    click_rel(.857,.412,'workspace-files-row')
    time.sleep(1.4); shot('27-workspace-files-panel.png')
    shot_rel('zoom-27-workspace-search-placeholder.png',.74,.07,.25,.14)
    click_rel(.84,.12,'workspace-files-search-field')
    type_text('rta-search')
    time.sleep(1.0); shot('28-workspace-files-search-query.png')
    shot_rel('zoom-28-workspace-search-query.png',.74,.07,.25,.25)
    key(53)
    time.sleep(.3)

def settings():
    gui('activate',pid())
    click_rel(.048,.961,'sidebar-settings-button')
    time.sleep(1.8); shot('29-settings-general-permission-catalog.png')
    shot_rel('zoom-29-settings-permission-catalog.png',.30,.12,.55,.60)
    click_rel(.581,.465,'appearance-dark')
    time.sleep(1.2); shot('30-settings-dark.png')
    click_rel(.723,.465,'appearance-system')
    time.sleep(1.0); shot('31-settings-system-roundtrip.png')
    key(53)
    time.sleep(.8); shot('32-settings-closed.png')

def final_memory():
    memory('final')

def finish():
    quit_current('final')
    time.sleep(.6)
    shot('33-final-screen-after-quit.png')
    log('finish')

if __name__=='__main__':
    cmd=sys.argv[1]
    {'launch':launch,'relaunch':relaunch,'turn1':turn1,'turn2':turn2,'stopclick':stopclick,'toolturn':toolturn,'stats':stats,'terminal':terminal,'workspace_files':workspace_files,'workspace_sidebar_search_corrected':workspace_sidebar_search_corrected,'settings':settings,'final_memory':final_memory,'finish':finish}[cmd]()
