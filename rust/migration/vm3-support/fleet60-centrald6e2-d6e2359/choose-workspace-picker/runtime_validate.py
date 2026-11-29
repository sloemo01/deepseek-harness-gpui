#!/usr/bin/env python3
import base64, datetime, hashlib, json, os, pathlib, shutil, signal, socket, subprocess, sys, time, urllib.request

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/choose-workspace-picker')
TMP=pathlib.Path('/tmp/dsh60-choose-workspace-picker-runtime')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
GUI=ART/'macgui.py'
ACTIONS=ART/'runtime-actions.jsonl'
TOKEN=f'lane=choose-workspace-picker fleet60 pid={os.getpid()} token={time.time_ns()}'
DSH='/Users/devin/dsh-fleet60-runtime/dsh'
GPUI='/Users/devin/dsh-fleet60-runtime/dsh-gpui'
ORACLE_RUNTIME='/Users/devin/repos/deepseek-harness'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid): return tuple(int(x) for x in gui('metrics',pid).split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def move_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('move',label=label,x=x,y=y,rx=rx,ry=ry); gui('move',x,y)
def key(code,label,*mods): log('key',label=label,code=code,mods=mods); gui('key',code,*mods)
def type_text(text,label): log('type',label=label,text=text,chars=len(text)); gui('type',text)
def shot(pid,name,region=None):
    if hasattr(pid,'pid'): pid=pid.pid
    path=ART/name
    if region:
        x,y,w,h=metrics(pid); rx,ry,rw,rh=region
        gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    else: gui('shot',path)
    data=path.read_bytes() if path.exists() else b''
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),region=region,taken_at=utc())

def acquire_lock(max_seconds=1500):
    deadline=time.time()+max_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(TOKEN+'\nacquired='+utc()+'\n'); (LOCK/'pid').write_text(str(os.getpid())+'\n')
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.0001)
    log('runtime_lock_timeout')
    return False
def release_lock():
    try:
        if (LOCK/'owner').read_text().startswith(TOKEN):
            (LOCK/'owner').unlink(missing_ok=True); (LOCK/'pid').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
    except Exception as e: log('runtime_lock_release_error',error=str(e))

def write_frame(sock,obj): sock.sendall(json.dumps(obj,separators=(',',':')).encode()+b'\n')
def rpc(url,cookie,method,args,rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':method,'payload':{'args':args}},separators=(',',':')).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+method,data=body,headers={'Content-Type':'application/json','Cookie':cookie,'Origin':url.rstrip('/')},method='POST')
    with urllib.request.urlopen(req,timeout=20) as response: return json.loads(response.read().decode())
def control_pair():
    parent, child = socket.socketpair()
    if parent.fileno() == 3:
        moved=os.dup(parent.fileno()); parent.close(); parent=socket.socket(fileno=moved)
    if child.fileno()!=3:
        os.dup2(child.fileno(),3); child.close()
    else: child.detach()
    os.set_inheritable(3,True)
    return parent,3

def seed_host(result):
    root=TMP
    runtime=root/'runtime'; project=root/'project'; home=root/'home'; wroot=root/'workspaces'
    shutil.rmtree(root,ignore_errors=True)
    for p in (runtime,project,home,wroot): p.mkdir(parents=True,exist_ok=True)
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload')
    exact_payload=shared_payload/'0fbfbaab0731e7a9442e6a3a'
    if shared_payload.exists() and not (home/'legacy-plugin-payload').exists():
        os.symlink(shared_payload,home/'legacy-plugin-payload')
        result['payload_cache_symlinked']=True
    if (exact_payload/'node_modules').is_dir() and not (project/'node_modules').exists():
        os.symlink(exact_payload/'node_modules',project/'node_modules')
        result['exact_payload_node_modules_symlinked']=str(exact_payload/'node_modules')
    settings_dir=home/'profiles/desktop/desktop-backend'; settings_dir.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',settings_dir/'settings.json')
    project_settings_dir=project/'desktop-backend'; project_settings_dir.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',project_settings_dir/'settings.json')
    for rel in ['alpha','beta','one/Shared','two/Shared']:
        (wroot/rel).mkdir(parents=True,exist_ok=True)
    (runtime/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (project/'package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project/'cordis.patch.yml').write_text('[]\n')
    parent,childfd=control_pair(); out=(root/'seed-host.log').open('wb')
    env=os.environ.copy(); env.update({'HOME':str(home),'DSH_HOME':str(home),'DSH_DESKTOP_RUNTIME_DIR':str(runtime),'DSH_DESKTOP_PROJECT_DIR':str(project),'DSH_PRIMARY_RUNTIME':str(runtime/'runtime/primary-runtime'),'RUST_LOG':'info'})
    proc=subprocess.Popen([DSH,'desktop-host',str(runtime),str(project)],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,cwd=str(project),env=env,pass_fds=(childfd,),start_new_session=True)
    os.close(childfd); reader=parent.makefile('rb',buffering=0)
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
    events=[]; url=None; authed=False; deadline=time.time()+45
    try:
        while time.time()<deadline and url is None:
            line=reader.readline()
            if not line: raise RuntimeError('host control closed before ready')
            try: event=json.loads(line)
            except Exception: continue
            events.append(event)
            if event.get('type')=='starting' and not authed:
                write_frame(parent,{'type':'desktop-auth','secret':secret}); authed=True
            if event.get('type')=='ready': url=event['url']
            if event.get('type')=='fatal': raise RuntimeError('host fatal '+json.dumps(event))
        if url is None: raise RuntimeError('host not ready')
        result['seed_url']=url; result['seed_events']=events
        ids={}
        for name in ['alpha','beta','one/Shared','two/Shared']:
            response=rpc(url,cookie,'workspace/create',{'request':{'path':str(wroot/name)}},'seed-'+name.replace('/','-'))
            result.setdefault('seed_rpc',{})['workspace/create '+name]=response
            ids[name]=response['result']['value']['workspace']['workspaceId']
        # Deliberately do not create a session: the blank hero must stay inert so
        # composer-capsule clicks exercise RequestWorkspace rather than focusing a live editor.
        result.setdefault('seed_rpc',{})['session/create blank']={'skipped':'blank hero left sessionless/inert'}
        write_frame(parent,{'type':'shutdown'})
        end=time.time()+12
        while time.time()<end and proc.poll() is None: time.sleep(.2)
        if proc.poll() is None: proc.terminate()
        try: proc.wait(timeout=5)
        except Exception: proc.kill()
        result['seed_status']='ok'
    finally:
        if proc.poll() is None: proc.kill()
        try: parent.close()
        except Exception: pass
        out.close()

def main():
    ACTIONS.write_text('')
    manifest=json.loads(MANIFEST.read_text())
    result={'started_utc':utc(),'candidate_commit':COMMIT,'binary_built_at':manifest.get('built_at'),'manifest_candidate_matches':manifest.get('candidate_commit')==COMMIT,'binaries':{},'steps':{},'screenshots':[]}
    if not result['manifest_candidate_matches']: raise SystemExit('candidate mismatch')
    for name,path in [('dsh',DSH),('dsh-gpui',GPUI)]:
        actual=sha(path); st=os.stat(path)
        result['binaries'][name]={'path':path,'sha256':actual,'sha256_matches':actual==manifest['files'][name]['sha256'],'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest_mtime':manifest['files'][name]['mtime']}
        if actual!=manifest['files'][name]['sha256']: raise SystemExit(name+' hash mismatch')
    (ART/'runtime-preflight.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    if not acquire_lock():
        result['status']='blocked-lock'; (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)); return 2
    proc=None
    try:
        log('seed_start'); seed_host(result); log('seed_done')
        env=os.environ.copy(); env.update({
          'HOME':str(TMP/'home'),'DSH_HOME':str(TMP/'home'),
          'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),
          'DSH_DESKTOP_RUNTIME_DIR':str(TMP/'runtime'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
          'DSH_PRIMARY_RUNTIME':str(TMP/'runtime/runtime/primary-runtime'),'DSH_DESKTOP_HOST':DSH,'RUST_LOG':'info'})
        (TMP/'instance').mkdir(exist_ok=True); (TMP/'user-data').mkdir(exist_ok=True)
        out=(ART/'dsh-gpui.stdout.log').open('wb'); err=(ART/'dsh-gpui.stderr.log').open('wb')
        launch=utc(); result['launch_timestamp']=launch
        proc=subprocess.Popen([GPUI],cwd='/tmp',env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=proc.pid,binary=GPUI,launch_timestamp=launch)
        time.sleep(10)
        result['steps']['process_poll_after_10s']=proc.poll()
        if proc.poll() is not None: raise RuntimeError('dsh-gpui exited before interaction')
        gui('activate',proc.pid); time.sleep(.7)
        try:
            x,y,w,h=metrics(proc.pid); log('window_metrics',x=x,y=y,width=w,height=h)
        except Exception as e: log('window_metrics_error',error=str(e))
        shot(proc,'01-initial-hero.png'); shot(proc,'01z-initial-center.png',(.25,.25,.55,.45))
        move_rel(proc.pid,.365,.414,'workspace-chip-hover'); time.sleep(.3)
        shot(proc,'02-chip-hover.png',(.25,.34,.35,.18))
        click_rel(proc.pid,.365,.414,'workspace-chip-open'); time.sleep(.7)
        shot(proc,'03-picker-open-click.png'); shot(proc,'03z-picker-open.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.82,.82,'neutral-outside-while-picker-open'); time.sleep(.5)
        shot(proc,'04-after-outside-click.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.365,.414,'workspace-chip-toggle-close'); time.sleep(.45)
        shot(proc,'05-after-chip-toggle-close.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.58,.535,'composer-capsule-open-request'); time.sleep(.5)
        shot(proc,'06-after-composer-open.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.58,.535,'composer-capsule-repeat-while-open'); time.sleep(.5)
        shot(proc,'07-after-composer-repeat.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.365,.414,'workspace-chip-reopen-for-row-keys'); time.sleep(.45)
        for n in range(4): key(125,f'arrow-down-row-navigation-{n+1}'); time.sleep(.12)
        shot(proc,'08-after-four-arrow-downs.png',(.24,.34,.48,.43))
        key(53,'escape-from-row-focus'); time.sleep(.45)
        shot(proc,'09-after-row-escape.png',(.24,.34,.48,.43))
        # Probe the visible unfiltered plus footer before filtering changes the
        # popover height and pushes that footer behind the composer.
        click_rel(proc.pid,.40,.672,'pinned-plus-add-workspace'); time.sleep(.9)
        shot(proc,'10-after-plus-click.png'); shot(proc,'10z-after-plus-click-center.png',(.15,.15,.7,.65))
        key(53,'escape-native-directory-picker'); time.sleep(.7)
        shot(proc,'11-after-plus-cancel.png',(.15,.15,.7,.65))
        click_rel(proc.pid,.365,.414,'workspace-chip-reopen-for-search'); time.sleep(.45)
        shot(proc,'12-before-search.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.42,.45,'picker-search-field'); time.sleep(.2)
        type_text('sha','workspace-search-query'); time.sleep(.45)
        shot(proc,'13-after-search-sha.png',(.24,.34,.48,.43))
        key(36,'enter-in-search'); time.sleep(.55)
        shot(proc,'14-after-search-enter.png',(.24,.34,.48,.43))
        key(53,'escape-in-search'); time.sleep(.45)
        shot(proc,'15-after-search-escape.png',(.24,.34,.48,.43))
        click_rel(proc.pid,.42,.493,'first-filtered-workspace-row'); time.sleep(.9)
        shot(proc,'16-after-filtered-row-click.png'); shot(proc,'16z-after-filtered-row-click-center.png',(.2,.2,.6,.55))
        result['steps']['completed_interactions']=True
        try: key(12,'quit','command down')
        except Exception as e: log('quit_key_error',error=str(e))
        deadline=time.time()+6
        while time.time()<deadline and proc.poll() is None: time.sleep(.25)
        result['steps']['exit_after_quit']=proc.poll()
    except Exception as e:
        log('fatal',error=str(e)); result['fatal']=str(e)
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate(); time.sleep(.8)
        if proc is not None and proc.poll() is None: proc.kill()
        # terminate only host processes belonging to this lane temp root
        ps=subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout
        for line in ps.splitlines():
            parts=line.strip().split(None,1)
            if len(parts)==2 and str(TMP) in parts[1] and 'dsh' in parts[1] and proc is not None and int(parts[0])!=proc.pid:
                try: os.kill(int(parts[0]),signal.SIGTERM)
                except Exception: pass
        release_lock()
        result['finished_utc']=utc(); result['temp_removed']=True
        shutil.rmtree(TMP,ignore_errors=True)
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    return 0
if __name__=='__main__': raise SystemExit(main())
