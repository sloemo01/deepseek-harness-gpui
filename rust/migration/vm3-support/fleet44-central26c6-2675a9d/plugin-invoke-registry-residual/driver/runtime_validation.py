#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
from datetime import datetime, timezone

OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/plugin-invoke-registry-residual')
GUI=OUT/'driver/macgui.py'
TMP=pathlib.Path('/tmp/dsh44-plugin-invoke-runtime')
STATE=TMP/'state.json'
ACTIONS=OUT/'logs/runtime-actions.jsonl'
HOME=TMP/'isolated-home'
INSTANCE=TMP/'instance'
USERDATA=TMP/'user-data'
WORKSPACE=TMP/'workspace-plugin-invoke'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
COMMIT='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def shot(name):
    p=OUT/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
    gui('shot',p)
    data=p.read_bytes()
    rec={'file':str(p.relative_to(OUT)),'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'taken_at':utc()}
    log('screenshot',**rec)
    return rec
def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def save(d): STATE.parent.mkdir(parents=True,exist_ok=True); STATE.write_text(json.dumps(d,indent=2,sort_keys=True))
def pid(): return int(state()['pid'])
def metrics():
    vals=tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid()).strip().strip('()').split(','))
    return vals
def rel(rx,ry):
    x,y,w,h=metrics(); return round(x+w*rx),round(y+h*ry)
def click_rel(rx,ry,name):
    x,y=rel(rx,ry); log('click',name=name,rx=rx,ry=ry,x=x,y=y); gui('click',x,y)
def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
def type_text(text): log('type',chars=len(text),text=text); gui('type',text)
def activate(): gui('activate',pid())
def prepare():
    for p in [HOME,INSTANCE,USERDATA,WORKSPACE]:
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    settings=HOME/'profiles/desktop/desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'driver/seed-settings.json',settings)
    wid='11111111-2222-4333-8444-555555555555'
    records=HOME/'profiles/desktop/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(WORKSPACE),'title':'plugin-invoke-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (HOME/'profiles/desktop/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))

def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    binary=MANIFEST.parent/'dsh-gpui'
    data=binary.read_bytes()
    got=hashlib.sha256(data).hexdigest()
    expected=manifest['binaries']['dsh-gpui']['sha256']
    rec={'binary':str(binary),'sha256':got,'expected_sha256':expected,'sha256_match':got==expected,'size':len(data),'mtime':datetime.fromtimestamp(binary.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'manifest_built_at':manifest.get('built_at'),'manifest_candidate_commit':manifest.get('candidate_commit'),'verified_at':utc()}
    rec['commit_match']=manifest.get('candidate_commit')==COMMIT
    (OUT/'logs/binary-verification.json').write_text(json.dumps(rec,indent=2,sort_keys=True))
    if not rec['sha256_match'] or not rec['commit_match']: raise RuntimeError('stale or mismatched dsh-gpui binary')
    return binary,rec

def inspect_sessions():
    root=HOME/'profiles/desktop/desktop-backend/sessions'
    files=sorted(root.glob('**/session.v4.jsonl.zstd'),key=lambda p:p.stat().st_mtime) if root.exists() else []
    result={'sessions':len(files),'path':None,'events':0,'command_runs':[],'command_dones':[],'feedback':[],'goal':[],'user_messages':[],'event_kinds':[]}
    if not files:
        (OUT/'logs/session-inspection.json').write_text(json.dumps(result,indent=2))
        return result
    src=files[-1]
    r=subprocess.run(['zstd','-dc',str(src)],capture_output=True)
    if r.returncode:
        result['zstd_error']=r.stderr.decode(errors='replace')
    else:
        lines=r.stdout.decode(errors='replace').splitlines()
        (OUT/'logs/latest-session.jsonl').write_text('\n'.join(lines)+'\n')
        result.update({'path':str(src),'events':len(lines)})
        kinds=[]
        for i,line in enumerate(lines,1):
            try: ev=json.loads(line)
            except Exception: continue
            typ=ev.get('type'); data=ev.get('data') or {}
            kinds.append(typ)
            if typ=='command/run': result['command_runs'].append({'line':i,'name':data.get('name'),'args':data.get('args'),'commandId':data.get('commandId'),'source':data.get('source')})
            elif typ=='command/done': result['command_dones'].append({'line':i,'commandId':data.get('commandId'),'kind':data.get('kind'),'text':data.get('text'),'sourceEventSeq':data.get('sourceEventSeq')})
            elif typ=='feedback': result['feedback'].append({'line':i,'text':data.get('text')})
            elif typ and typ.startswith('goal'): result['goal'].append({'line':i,'type':typ,'data':data})
            elif typ=='agent/inbox/spliced':
                for item in data.get('inserted') or []:
                    if item.get('role')=='user':
                        text=''.join(part.get('text','') for part in item.get('content') or [] if isinstance(part,dict))
                        result['user_messages'].append({'line':i,'text':text,'source':item.get('source')})
        result['event_kinds']=kinds
    (OUT/'logs/session-inspection.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    return result

def main():
    OUT.joinpath('logs').mkdir(parents=True,exist_ok=True)
    if ACTIONS.exists(): ACTIONS.unlink()
    binary,binrec=verify_binary()
    prepare()
    stdout=(OUT/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(OUT/'logs/dsh-gpui.stderr.log').open('wb')
    env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA),'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b'})
    launch_at=utc()
    p=subprocess.Popen([str(binary)],cwd=str(WORKSPACE),env=env,stdin=subprocess.PIPE,stdout=stdout,stderr=stderr,start_new_session=True)
    save({'pid':p.pid,'launched_at':launch_at,'binary':str(binary)})
    log('launch',pid=p.pid,binary=str(binary),launch_at=launch_at)
    ready=False
    deadline=time.time()+45
    while time.time()<deadline:
        text=(OUT/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (OUT/'logs/dsh-gpui.stderr.log').exists() else ''
        if 'backend Ready' in text: ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    log('backend_ready',ready=ready,exit=p.poll(),ready_at=utc())
    time.sleep(1.0)
    try: activate()
    except Exception as e: log('activate_error',error=str(e))
    shots=[]
    shots.append(shot('00-launch-ready.png'))
    # Open the hero workspace picker and accept the single seeded workspace row.
    try:
        click_rel(.39,.31,'choose-workspace')
        time.sleep(.7)
        shots.append(shot('01-workspace-picker.png'))
        key(36)
        time.sleep(2.0)
        shots.append(shot('02-workspace-session-ready.png'))
    except Exception as e: log('workspace_select_error',error=str(e))
    def composer():
        activate(); click_rel(.47,.50,'composer-input'); time.sleep(.2)
    def clear():
        key(0,'command down'); time.sleep(.08); key(51); time.sleep(.15)
    # Slash catalog visible state.
    try:
        composer(); type_text('/'); time.sleep(.9); shots.append(shot('03-slash-catalog.png'))
        key(53); time.sleep(.2); clear()
    except Exception as e: log('slash_catalog_error',error=str(e))
    # Direct command invocation and chat-visible success state.
    try:
        composer(); type_text('/goal fleet44 plugin registry probe'); time.sleep(.25); key(36); time.sleep(1.5); shots.append(shot('04-after-goal-command.png'))
    except Exception as e: log('goal_action_error',error=str(e))
    try:
        composer(); type_text('/feedback fleet44 command card probe'); time.sleep(.25); key(36); time.sleep(1.5); shots.append(shot('05-after-feedback-command.png'))
    except Exception as e: log('feedback_action_error',error=str(e))
    # Plugin manager product surface: open the left-rail Plugins panel and capture whatever the live namespace renders.
    try:
        activate(); click_rel(.04,.20,'left-rail-plugins'); time.sleep(1.2); shots.append(shot('06-plugins-panel.png'))
    except Exception as e: log('plugins_panel_error',error=str(e))
    inspection=inspect_sessions()
    summary={'pid':p.pid,'ready':ready,'exit_before_quit':p.poll(),'launch_at':launch_at,'binary':binrec,'screenshots':shots,'inspection':inspection,'finished_at':utc()}
    (OUT/'logs/runtime-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True))
    log('runtime_summary',ready=ready,command_runs=len(inspection.get('command_runs',[])),command_dones=len(inspection.get('command_dones',[])),user_messages=len(inspection.get('user_messages',[])))
    try:
        activate(); key(12,'command down')
    except Exception as e: log('quit_error',error=str(e))
    deadline=time.time()+6
    while time.time()<deadline and p.poll() is None: time.sleep(.25)
    if p.poll() is None:
        try: os.killpg(p.pid,signal.SIGTERM)
        except ProcessLookupError: pass
        time.sleep(1)
    if p.poll() is None:
        try: os.killpg(p.pid,signal.SIGKILL)
        except ProcessLookupError: pass
    log('finish',exit=p.poll(),finished_at=utc())
    print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll(),'command_runs':len(inspection.get('command_runs',[])),'command_dones':len(inspection.get('command_dones',[])),'user_messages':len(inspection.get('user_messages',[]))}))

if __name__=='__main__': main()
