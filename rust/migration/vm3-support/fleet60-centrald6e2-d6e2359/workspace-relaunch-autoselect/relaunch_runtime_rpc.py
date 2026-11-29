#!/usr/bin/env python3
"""Deterministic RPC-seeded relaunch/auto-selection probe for exact fleet60 candidate binaries."""
import base64, datetime, hashlib, json, os, pathlib, shutil, signal, socket, subprocess, time, urllib.request
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-relaunch-autoselect')
TMP=pathlib.Path('/tmp/dsh60-workspace-relaunch-rpc-runtime')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
DSH='/tmp/dshcentralrel-target/release/dsh'; GPUI='/tmp/dshcentralrel-target/release/dsh-gpui'
GUI=ART/'macgui.py'; FINDWIN=ART/'find-window.swift'; ACTIONS=ART/'logs/runtime-rpc-actions.jsonl'; SUMMARY=ART/'runtime-rpc-summary.json'
PROMPT='fleet60 relaunch hydration probe alpha'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f:f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def gui(*args,check=True):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    log('gui',args=list(map(str,args)),exit=r.returncode,stderr=r.stderr.strip()[:300])
    if check and r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def metrics(pid): return tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid).strip().strip('()').split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('activate',pid,check=False); gui('click',x,y); time.sleep(.2); gui('click',x,y)
def window_info(pid):
    r=subprocess.run(['swift',str(FINDWIN),str(pid)],text=True,capture_output=True)
    line=(r.stdout.strip().splitlines() or [''])[0]; return {'window_id':line.split('|')[0] if line else '', 'raw':line}
def shot(pid,name):
    path=ART/'screenshots'/name; path.parent.mkdir(exist_ok=True)
    info=window_info(pid)
    if info['window_id']: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+info['window_id'],str(path)],check=True)
    else: gui('shot',path)
    data=path.read_bytes(); entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(),**info}; log('screenshot',**entry); return entry
def acquire_lock(max_seconds=1800):
    deadline=time.time()+max_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK); (LOCK/'owner').write_text(f'lane=workspace-relaunch-autoselect-rpc\npid={os.getpid()}\nacquired={utc()}\n'); log('lock_acquired',pid=os.getpid()); return True
        except FileExistsError: time.sleep(0.0005)
    return False
def release_lock():
    try:(LOCK/'owner').unlink(missing_ok=True); LOCK.rmdir(); log('lock_released')
    except Exception as e: log('lock_release_error',error=str(e))
def write_frame(sock,obj): sock.sendall(json.dumps(obj,separators=(',',':')).encode()+b'\n')
def rpc(url,cookie,method,args,rpcid):
    body=json.dumps({'type':'client-request','rpcId':rpcid,'method':method,'payload':{'args':args}},separators=(',',':')).encode()
    req=urllib.request.Request(url.rstrip('/')+'/api/'+method,data=body,headers={'Content-Type':'application/json','Cookie':cookie},method='POST')
    with urllib.request.urlopen(req,timeout=20) as response: return json.loads(response.read().decode())
def control_pair():
    parent,child=socket.socketpair()
    if parent.fileno()==3:
        moved=os.dup(parent.fileno()); parent.close(); parent=socket.socket(fileno=moved)
    if child.fileno()!=3: os.dup2(child.fileno(),3); child.close()
    else: child.detach()
    os.set_inheritable(3,True); return parent,3
def seed_host(result):
    root=TMP; runtime=root/'runtime'; project=root/'project'; home=root/'home'; workspace=root/'workspace-target'
    shutil.rmtree(root,ignore_errors=True)
    for p in (runtime,project,home,workspace): p.mkdir(parents=True,exist_ok=True)
    for settings_dir in (home/'profiles/desktop/desktop-backend',project/'desktop-backend'):
        settings_dir.mkdir(parents=True,exist_ok=True); shutil.copy2(ART/'seed-settings.json',settings_dir/'settings.json')
    (runtime/'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (project/'package.json').write_text(json.dumps({'name':'dsh-profile-project','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project/'cordis.patch.yml').write_text('[]\n')
    parent,childfd=control_pair(); out=(root/'seed-host.log').open('wb')
    env=os.environ.copy(); env.update({'HOME':str(home),'DSH_HOME':str(home),'DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea','DSH_DESKTOP_PROJECT_DIR':str(project),'DSH_PRIMARY_RUNTIME':str(runtime/'runtime/primary-runtime'),'RUST_LOG':'info'})
    proc=subprocess.Popen([DSH,'desktop-host','/Users/devin/dsh-central-baea',str(project)],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,cwd=str(project),env=env,pass_fds=(childfd,),start_new_session=True)
    os.close(childfd); reader=parent.makefile('rb',buffering=0)
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('='); cookie='dsh-desktop-session='+secret
    events=[]; url=None; authed=False; deadline=time.time()+45
    try:
      while time.time()<deadline and url is None:
        line=reader.readline()
        if not line: raise RuntimeError('host control closed before ready')
        try:event=json.loads(line)
        except Exception:continue
        events.append(event)
        if event.get('type')=='starting' and not authed: write_frame(parent,{'type':'desktop-auth','secret':secret}); authed=True
        if event.get('type')=='ready': url=event['url']
        if event.get('type')=='fatal': raise RuntimeError('host fatal '+json.dumps(event))
      if url is None: raise RuntimeError('host not ready')
      rr=result.setdefault('seed_rpc',{})
      ws=rpc(url,cookie,'workspace/create',{'request':{'path':str(workspace)}},'seed-workspace'); rr['workspace/create']=ws
      wid=ws['result']['value']['workspace']['workspaceId']
      s1=rpc(url,cookie,'session/create',{'request':{'workspaceId':wid}},'seed-session'); rr['session/create']=s1
      sid=s1['result']['value']['sessionId']
      rr['session/rename']=rpc(url,cookie,'session/rename',{'request':{'sessionId':sid,'title':'fleet60 relaunch probe row'}},'seed-rename')
      rr['session/prompt']=rpc(url,cookie,'session/prompt',{'request':{'requestId':'wra60-prompt','sessionId':sid,'mode':'queue','content':[{'type':'text','text':PROMPT}]}},'seed-prompt')
      if not rr['session/prompt'].get('result',{}).get('ok'):
        raise RuntimeError('seed session/prompt failed: '+json.dumps(rr['session/prompt'])[:2000])
      time.sleep(4)
      result['workspaceId']=wid; result['targetSessionId']=sid; result['seed_url']=url; result['seed_events']=events
      write_frame(parent,{'type':'shutdown'}); end=time.time()+12
      while time.time()<end and proc.poll() is None: time.sleep(.2)
      if proc.poll() is None: proc.terminate()
      try: proc.wait(timeout=5)
      except Exception: proc.kill()
      result['seed_status']='ok'; log('seed_done',workspace_id=wid,session_id=sid)
    finally:
      if proc.poll() is None: proc.kill()
      try: parent.close()
      except Exception: pass
      out.close()
def env_gui():
    env=os.environ.copy(); env.update({'HOME':str(TMP/'home'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea','DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_PRIMARY_RUNTIME':str(TMP/'runtime/runtime/primary-runtime'),'DSH_DESKTOP_HOST':DSH,'RUST_LOG':'info'}); return env
def launch_gui(round_name):
    (TMP/'instance').mkdir(exist_ok=True); (TMP/'user-data').mkdir(exist_ok=True)
    out=(ART/f'logs/dsh-gpui-rpc-{round_name}.stdout.log').open('wb'); err_path=ART/f'logs/dsh-gpui-rpc-{round_name}.stderr.log'; err=err_path.open('wb')
    started=utc(); p=subprocess.Popen([GPUI],cwd='/tmp',env=env_gui(),stdout=out,stderr=err,start_new_session=True)
    log('launch',round=round_name,pid=p.pid,at=started)
    deadline=time.time()+45; ready=False; ready_at=None
    while time.time()<deadline:
        text=err_path.read_text(errors='replace') if err_path.exists() else ''
        if 'backend Ready' in text: ready=True; ready_at=utc(); break
        if p.poll() is not None: break
        time.sleep(.1)
    log('backend_ready',round=round_name,ready=ready,exit=p.poll())
    return p,out,err,started,ready,ready_at
def stop_gui(p,round_name):
    gui('activate',p.pid,check=False); gui('key',12,'command down',check=False); log('quit_requested',round=round_name)
    end=time.time()+8
    while time.time()<end and p.poll() is None: time.sleep(.2)
    if p.poll() is None:
        try: os.killpg(p.pid,signal.SIGKILL)
        except Exception: pass
    log('process_finished',round=round_name,exit=p.poll())
def selection_path(): return TMP/'instance/client-local-storage.json'
def read_selection():
    p=selection_path()
    if not p.exists(): return {'exists':False,'path':str(p)}
    raw=json.loads(p.read_text()); cur=raw.get('dsh.sessions.current'); return {'exists':True,'raw':raw,'parsed':json.loads(cur) if isinstance(cur,str) else cur,'path':str(p)}
def write_selection(sid):
    p=selection_path(); p.parent.mkdir(parents=True,exist_ok=True); p.write_text(json.dumps({'dsh.sessions.current':json.dumps({'sessionId':sid},separators=(',',':'))},separators=(',',':'))); log('oracle_selection_seeded',session_id=sid,path=str(p))
def state_summary(round_name):
    root=TMP/'project/desktop-backend'; sessions=[]
    sroot=root/'sessions'
    if sroot.exists():
      for p in sorted(sroot.rglob('session.v4.jsonl.zstd')):
        rec={'session_id':p.parent.name,'size':p.stat().st_size,'sha256':sha(p)}
        try:
          data=subprocess.run(['zstd','-dc',str(p)],capture_output=True,timeout=3).stdout.decode(errors='replace')
          rec['event_lines']=len(data.splitlines()); rec['contains_probe']=PROMPT in data; rec['text_excerpt']='\n'.join(data.splitlines()[:8])[:2000]
        except Exception as e: rec['inspect_error']=str(e)
        sessions.append(rec)
    st={'round':round_name,'captured_at':utc(),'selection':read_selection(),'sessions':sessions}
    (ART/f'logs/{round_name}-rpc-state.json').write_text(json.dumps(st,indent=2,sort_keys=True)); return st
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    manifest=json.loads(MANIFEST.read_text()); result={'started_at':utc(),'candidate_commit':COMMIT,'binary_built_at':manifest.get('built_at'),'binaries':{},'screenshots':[],'status':'error'}
    for name,path in [('dsh',DSH),('dsh-gpui',GPUI)]:
      actual=sha(path); result['binaries'][name]={'path':path,'sha256':actual,'matches':actual==manifest['files'][name]['sha256'],'size':os.stat(path).st_size}
    result['binary_verified']=manifest.get('candidate_commit')==COMMIT and all(x['matches'] for x in result['binaries'].values())
    if not result['binary_verified']: result['status']='blocked-binary'; SUMMARY.write_text(json.dumps(result,indent=2,sort_keys=True)); return 2
    if not acquire_lock(): result['status']='blocked-lock'; SUMMARY.write_text(json.dumps(result,indent=2,sort_keys=True)); return 3
    processes=[]
    try:
      seed_host(result); result['seeded_state']=state_summary('seeded')
      # Round 1 has existing nonblank history but no persisted selection. It tests oracle explicit-selection/no-create behavior, correct-row manual hydration, and whether any selection file is written.
      p1,out1,err1,launched,ready,ready_at=launch_gui('round1'); processes.append(p1); result['round1_launched_at']=launched; result['round1_backend_ready_at']=ready_at
      result['screenshots'].append(shot(p1.pid,'10-round1-unseeded-ready.png')); time.sleep(2)
      result['screenshots'].append(shot(p1.pid,'11-round1-unseeded-settled.png'))
      click_rel(p1.pid,.105,.458,'round1-nonblank-session-row'); time.sleep(2.5)
      result['screenshots'].append(shot(p1.pid,'12-round1-manual-nonblank-hydration.png'))
      result['round1_selection_before_quit']=read_selection(); result['round1_state']=state_summary('round1-after-quit')
      stop_gui(p1,'round1'); out1.close(); err1.close()
      # Round 2 seeds the exact oracle persistence shape and tests whether relaunch consumes it.
      write_selection(result['targetSessionId'])
      p2,out2,err2,launched,ready,ready_at=launch_gui('round2'); processes.append(p2); result['round2_launched_at']=launched; result['round2_backend_ready_at']=ready_at
      result['screenshots'].append(shot(p2.pid,'13-round2-seeded-at-ready.png')); time.sleep(1.2)
      result['screenshots'].append(shot(p2.pid,'14-round2-seeded-early.png')); time.sleep(7)
      result['screenshots'].append(shot(p2.pid,'15-round2-seeded-settled.png'))
      result['round2_selection_before_click']=read_selection(); result['round2_state_before_click']=state_summary('round2-before-click')
      click_rel(p2.pid,.105,.458,'round2-nonblank-session-row'); time.sleep(7)
      result['screenshots'].append(shot(p2.pid,'16-round2-manual-nonblank-hydration.png'))
      result['round2_state']=state_summary('round2-after-quit')
      stop_gui(p2,'round2'); out2.close(); err2.close()
      result['status']='runtime-complete'
    except Exception as e:
      result['error']=repr(e); log('fatal',error=repr(e))
    finally:
      for p in processes:
        if p.poll() is None:
          try: os.killpg(p.pid,signal.SIGKILL)
          except Exception: pass
      shutil.rmtree(TMP,ignore_errors=True); result['runtime_state_removed']=not TMP.exists(); result['finished_at']=utc(); SUMMARY.write_text(json.dumps(result,indent=2,sort_keys=True)); log('finish',status=result['status']); release_lock()
    print(json.dumps(result,sort_keys=True)); return 0
if __name__=='__main__': raise SystemExit(main())
