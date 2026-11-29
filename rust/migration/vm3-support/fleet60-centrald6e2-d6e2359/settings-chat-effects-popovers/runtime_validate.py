#!/usr/bin/env python3
import base64, datetime, hashlib, json, os, pathlib, shutil, signal, socket, subprocess, time, urllib.request
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/settings-chat-effects-popovers')
TMP=pathlib.Path('/tmp/dsh60-settings-chat-effects-runtime')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
GUI=ART/'macgui.py'; ACTIONS=ART/'logs/runtime-actions.jsonl'
TOKEN=f'lane=settings-chat-effects-popovers pid={os.getpid()} token={time.time_ns()}'
DSH='/Users/devin/dsh-fleet60-runtime/dsh'; GPUI='/Users/devin/dsh-fleet60-runtime/dsh-gpui'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(exist_ok=True)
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
def move_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('move',label=label,x=x,y=y,rx=rx,ry=ry); gui('move',x,y)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def rightclick_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('rightclick',label=label,x=x,y=y,rx=rx,ry=ry); gui('rightclick',x,y)
def key(code,label,*mods): log('key',label=label,code=code,mods=mods); gui('key',code,*mods)
def shot(pid,name,region=None):
    if hasattr(pid,'pid'): pid=pid.pid
    path=ART/'screenshots'/name
    path.parent.mkdir(exist_ok=True)
    if region:
        x,y,w,h=metrics(pid); rx,ry,rw,rh=region
        gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    else: gui('shot',path)
    data=path.read_bytes() if path.exists() else b''
    entry={'file':name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'region':region,'taken_at':utc()}
    log('screenshot',**entry); return entry
def acquire_lock(max_seconds=1200):
    deadline=time.time()+max_seconds
    last_log=0.0
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(TOKEN+'\nacquired='+utc()+'\n')
            (LOCK/'pid').write_text(str(os.getpid())+'\n')
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            now=time.time()
            if now-last_log>=5.0:
                try: owner=(LOCK/'owner').read_text().strip().replace('\n','; ')
                except Exception: owner='unreadable'
                log('runtime_lock_observed',owner=owner)
                last_log=now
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
    req=urllib.request.Request(url.rstrip('/')+'/api/'+method,data=body,headers={'Content-Type':'application/json','Cookie':cookie},method='POST')
    with urllib.request.urlopen(req,timeout=20) as response: return json.loads(response.read().decode())
def control_pair():
    parent, child = socket.socketpair()
    if parent.fileno() == 3:
        moved=os.dup(parent.fileno()); parent.close(); parent=socket.socket(fileno=moved)
    if child.fileno()!=3: os.dup2(child.fileno(),3); child.close()
    else: child.detach()
    os.set_inheritable(3,True); return parent,3
def seed_host(result):
    root=TMP; runtime=root/'runtime'; project=root/'project'; home=root/'home'; workspace=root/'workspace-target'
    shutil.rmtree(root,ignore_errors=True)
    for p in (runtime,project,home,workspace): p.mkdir(parents=True,exist_ok=True)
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
    (runtime/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (project/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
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
        rr=result.setdefault('seed_rpc',{})
        ws=rpc(url,cookie,'workspace/create',{'request':{'path':str(workspace)}},'seed-workspace')
        rr['workspace/create']=ws; wid=ws['result']['value']['workspace']['workspaceId']
        s1=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid}},'seed-session-1')
        rr['session/create-1']=s1; sid1=s1['result']['value']['sessionId']
        rr['session/rename-1']=rpc(url,cookie,'session/rename',{'request':{'sessionId':sid1,'title':'Geometry validation row'}},'seed-rename-1')
        rr['session/prompt-1']=rpc(url,cookie,'session/prompt',{'request':{'requestId':'hslg-prompt-1','sessionId':sid1,'mode':'queue','content':[{'type':'text','text':'Reply with a short markdown table.'}]}},'seed-prompt-1')
        time.sleep(4)
        s2=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid,'sessionId':'hslg-blank-session'}},'seed-session-2')
        rr['session/create-2']=s2
        rr['workspace/pinSession-1']=rpc(url,cookie,'workspace/pinSession',{'request':{'sessionId':sid1}},'seed-pin-1')
        result['workspaceId']=wid; result['sessionIds']=[sid1,s2['result']['value']['sessionId']]
        write_frame(parent,{'type':'shutdown'}); end=time.time()+12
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
        result['binaries'][name]={'path':path,'sha256':actual,'sha256_matches':actual==manifest.get('files',manifest.get('binaries',{}))[name]['sha256'],'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest_mtime':manifest.get('files',manifest.get('binaries',{}))[name]['mtime']}
        if actual!=manifest.get('files',manifest.get('binaries',{}))[name]['sha256']: raise SystemExit(name+' hash mismatch')
    (ART/'logs/runtime-preflight.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    if not acquire_lock():
        result['status']='blocked-lock'; (ART/'logs/runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)); return 2
    proc=None
    try:
        log('seed_start'); seed_host(result); log('seed_done')
        env=os.environ.copy(); env.update({'HOME':str(TMP/'home'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_RUNTIME_DIR':str(TMP/'runtime'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_PRIMARY_RUNTIME':str(TMP/'runtime/runtime/primary-runtime'),'DSH_DESKTOP_HOST':DSH,'RUST_LOG':'info'})
        (TMP/'instance').mkdir(exist_ok=True); (TMP/'user-data').mkdir(exist_ok=True)
        out=(ART/'logs/dsh-gpui.stdout.log').open('wb'); err=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        launch=utc(); result['launch_timestamp']=launch
        proc=subprocess.Popen([GPUI],cwd='/tmp',env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=proc.pid,binary=GPUI,launch_timestamp=launch,binary_built_at=manifest.get('built_at'))
        time.sleep(10); result['steps']['process_poll_after_10s']=proc.poll()
        if proc.poll() is not None: raise RuntimeError('dsh-gpui exited before interaction')
        gui('activate',proc.pid); time.sleep(.8)
        result['window_metrics']=metrics(proc.pid)
        result['screenshots'].append(shot(proc,'01-full-initial-hero.png'))
        result['screenshots'].append(shot(proc,'01z-hero-center.png',(.23,.22,.58,.55)))
        result['screenshots'].append(shot(proc,'01z-sidebar-resting.png',(0,.08,.24,.68)))
        # Open the Settings modal with the registered Command+Comma shortcut.
        key(43,'open-settings-command-comma','command down'); time.sleep(1.2)
        result['screenshots'].append(shot(proc,'10-settings-general-initial.png'))
        result['screenshots'].append(shot(proc,'11-settings-content-initial.png',(.18,.10,.78,.84)))
        # Compute the wide settings panel geometry and click its controls in content coordinates.
        x,y,w,h=metrics(proc.pid)
        panel_w=min(824,max(0,w-48)); panel_h=min(800,max(0,h-136))
        px0=x+(w-panel_w)/2; py0=y+(h-panel_h)/2
        def panel_click(rx,ry,label):
            xx=round(px0+rx); yy=round(py0+ry); log('click',label=label,x=xx,y=yy,panel_x=px0,panel_y=py0,panel_w=panel_w,panel_h=panel_h); gui('click',xx,yy)
        def panel_shot(name,rx,ry,rw,rh):
            path=ART/'screenshots'/name; path.parent.mkdir(exist_ok=True)
            gui('shotregion',path,px0+rx,py0+ry,rw,rh)
            data=path.read_bytes() if path.exists() else b''
            entry={'file':name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'panel_region':[rx,ry,rw,rh],'taken_at':utc()}
            log('screenshot',**entry); return entry
        # Language is the first row in the general group. Open its menu, then click elsewhere in the panel.
        panel_click(panel_w-105,182,'language-selector-open'); time.sleep(.35)
        result['screenshots'].append(shot(proc,'12-language-menu-open.png'))
        result['screenshots'].append(panel_shot('12z-language-menu-panel.png',panel_w-330,90,320,260))
        panel_click(panel_w-350,410,'panel-away-after-language-menu'); time.sleep(.35)
        result['screenshots'].append(shot(proc,'13-language-menu-after-inside-panel-click.png'))
        # Choose the Dark appearance card. The selected theme and settings file are checked after quit.
        panel_click(518,294,'appearance-dark-card'); time.sleep(.8)
        result['screenshots'].append(shot(proc,'14-after-appearance-dark-click.png'))
        result['screenshots'].append(panel_shot('14z-appearance-cards.png',190,100,min(610,panel_w-210),210))
        # Open font disclosure. This exposes the editable family fields when the row is wired correctly.
        panel_click(panel_w-45,398,'font-settings-expander'); time.sleep(.5)
        result['screenshots'].append(shot(proc,'15-font-disclosure-open.png'))
        result['screenshots'].append(panel_shot('15z-font-rows.png',190,250,min(610,panel_w-210),350))
        for suffix,settings_path in [('home',TMP/'home/profiles/desktop/desktop-backend/settings.json'),('project',TMP/'project/desktop-backend/settings.json')]:
            try: result['settings_after_appearance_'+suffix]=json.loads(settings_path.read_text())
            except Exception as e: result['settings_after_appearance_'+suffix+'_error']=str(e)
        result['steps']['completed_interactions']=True
        try: key(12,'quit','command down')
        except Exception as e: log('quit_key_error',error=str(e))
        deadline=time.time()+6
        while time.time()<deadline and proc.poll() is None: time.sleep(.25)
        result['steps']['exit_after_quit']=proc.poll()
    except Exception as e:
        log('fatal',error=str(e)); result['fatal']=str(e)
    finally:
        if proc is not None and proc.poll() is None: proc.terminate(); time.sleep(.8)
        if proc is not None and proc.poll() is None: proc.kill()
        ps=subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout
        for line in ps.splitlines():
            parts=line.strip().split(None,1)
            if len(parts)==2 and str(TMP) in parts[1] and 'dsh' in parts[1] and proc is not None and int(parts[0])!=proc.pid:
                try: os.kill(int(parts[0]),signal.SIGTERM)
                except Exception: pass
        release_lock(); result['finished_utc']=utc()
        shutil.rmtree(TMP,ignore_errors=True); result['temp_removed']=True
        (ART/'logs/runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    return 0
if __name__=='__main__': raise SystemExit(main())
