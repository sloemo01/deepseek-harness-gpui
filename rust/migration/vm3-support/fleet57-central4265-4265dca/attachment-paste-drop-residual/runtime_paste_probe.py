#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time, zlib, struct
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/attachment-paste-drop-residual')
TMP=pathlib.Path('/tmp/dsh57-attachment-paste-runtime')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')
BIN=pathlib.Path('/Users/devin/dsh-fleet57-runtime/dsh-gpui')
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock')
GUI=ART/'macgui.py'
ACTIONS=ART/'logs/runtime-actions.jsonl'
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def shafile(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for c in iter(lambda:f.read(1024*1024),b''): h.update(c)
    return h.hexdigest()
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid): return tuple(int(float(x)) for x in gui('metrics',pid).strip().strip('()').split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def clickrel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y); gui('click',x,y)
def key(code,label,*mods): log('key',label=label,code=code,mods=list(mods)); gui('key',code,*mods)
def shot(pid,name):
    x,y,w,h=metrics(pid); raw=ART/'screenshots'/name; raw.parent.mkdir(parents=True,exist_ok=True)
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True); method='window-id'
    else: gui('shotregion',raw,x,y,w,h); method='region'
    data=raw.read_bytes(); entry={'file':f'screenshots/{name}','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'taken_utc':utc(),'method':method,'window_metrics':[x,y,w,h]}
    log('screenshot',**entry); return entry

def png_bytes():
    width=height=8; rows=[]
    for y in range(height):
        row=bytearray([0])
        for x in range(width): row.extend((220,40,40,255) if (x+y)%2==0 else (30,80,220,255))
        rows.append(bytes(row))
    def chunk(kind,data): return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(rows)))+chunk(b'IEND',b'')
def png_pixels(path):
    data=pathlib.Path(path).read_bytes(); pos=8; width=height=None; bd=ct=interlace=0; comp=b''
    while pos+8<=len(data):
        ln=struct.unpack('>I',data[pos:pos+4])[0]; typ=data[pos+4:pos+8]; body=data[pos+8:pos+8+ln]; pos += 12+ln
        if typ==b'IHDR': width,height,bd,ct,_,_,interlace=struct.unpack('>IIBBBBB',body)
        elif typ==b'IDAT': comp+=body
        elif typ==b'IEND': break
    if width is None or bd!=8 or interlace!=0 or ct not in (2,6): return 0,0,0,[]
    ch=3 if ct==2 else 4; stride=width*ch; raw=zlib.decompress(comp); rows=[]; prev=bytearray(stride); off=0
    for _ in range(height):
        filt=raw[off]; off+=1; row=bytearray(raw[off:off+stride]); off+=stride
        for i in range(stride):
            left=row[i-ch] if i>=ch else 0; up=prev[i]; ul=prev[i-ch] if i>=ch else 0
            if filt==1: row[i]=(row[i]+left)&255
            elif filt==2: row[i]=(row[i]+up)&255
            elif filt==3: row[i]=(row[i]+((left+up)//2))&255
            elif filt==4:
                p=left+up-ul; pa=abs(p-left); pb=abs(p-up); pc=abs(p-ul); pred=left if pa<=pb and pa<=pc else (up if pb<=pc else ul)
                row[i]=(row[i]+pred)&255
        rows.append(bytes(row)); prev=row
    return width,height,ch,rows
def detect_checker(path):
    try:
        w,h,ch,rows=png_pixels(path); count=0; xs=[]; ys=[]
        for y,row in enumerate(rows):
            if y<300: continue
            for x in range(250,w):
                i=x*ch; r,g,b=row[i],row[i+1],row[i+2]
                if (r>150 and g<105 and b<125) or (b>145 and r<110 and g<135): count+=1; xs.append(x); ys.append(y)
        return {'found':count>=20,'matches':count,'bbox':[min(xs),min(ys),max(xs),max(ys)] if xs else None}
    except Exception as e: return {'found':False,'error':str(e)}

def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace']: p.mkdir(parents=True,exist_ok=True)
    settings={'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 0},'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision': 0},'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},'ui-theme': {'value': {'preference':'light','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''}, 'revision': 0}}
    (TMP/'project/desktop-backend/settings.json').write_text(json.dumps(settings,indent=2))
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (TMP/'project/cordis.patch.yml').write_text('[]\n')
    (TMP/'checker.png').write_bytes(png_bytes())
    (TMP/'setpng.swift').write_text('import AppKit\nlet data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))\nlet pb = NSPasteboard.general\npb.clearContents()\nif !pb.setData(data, forType: .png) { fatalError("setData png failed") }\n')
    (ART/'seed-settings.json').write_text(json.dumps(settings,indent=2,sort_keys=True)+'\n')

def verify_binary():
    manifest=json.loads(MANIFEST.read_text()); st=BIN.stat(); actual=shafile(BIN); m=manifest['files']['dsh-gpui']
    mt=datetime.datetime.fromisoformat(m['mtime']).timestamp()
    return {'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'binary_path':str(BIN),'sha256':actual,'manifest_sha256':m['sha256'],'sha256_matches':actual==m['sha256'],'size':st.st_size,'manifest_size':m['size'],'size_matches':st.st_size==m['size'],'mtime_utc':datetime.datetime.fromtimestamp(st.st_mtime,datetime.UTC).isoformat().replace('+00:00','Z'),'manifest_mtime':m.get('mtime'),'mtime_matches':abs(st.st_mtime-mt)<0.001,'verified_at':utc()}
def acquire_lock():
    try:
        LOCK.mkdir(); (LOCK/'owner').write_text(f'lane=attachment-paste-drop-residual\npid={os.getpid()}\nacquired_at={utc()}\n'); return True,[]
    except FileExistsError:
        try: owner=(LOCK/'owner').read_text(errors='replace')
        except Exception as e: owner=f'unreadable:{e}'
        return False,[{'observed_at':utc(),'owner':owner}]
def release_lock():
    try:
        if f'pid={os.getpid()}' in (LOCK/'owner').read_text():
            (LOCK/'owner').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
    except Exception as e: log('runtime_lock_release_error',error=str(e))
def descendants(pid):
    out=subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines(); children={}
    for line in out:
        parts=line.split()
        if len(parts)==2: children.setdefault(int(parts[1]),[]).append(int(parts[0]))
    res=[]; stack=[pid]
    while stack:
        cur=stack.pop()
        for child in children.get(cur,[]): res.append(child); stack.append(child)
    return res
def kill_tree(pid):
    ids=descendants(pid)+[pid]; log('kill_tree',pids=ids)
    for target in ids:
        try: os.kill(target,signal.SIGTERM)
        except Exception: pass
    time.sleep(.6)
    for target in ids:
        try: os.kill(target,signal.SIGKILL)
        except Exception: pass

def main():
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    if ACTIONS.exists(): ACTIONS.unlink()
    result={'started_utc':utc(),'runtime_status':'not-started','screenshots':[],'steps':{}}
    verification=verify_binary(); result['binary_verification']=verification
    if not all(verification[k] for k in ('candidate_commit_matches','sha256_matches','size_matches','mtime_matches')):
        result['runtime_status']='blocked-stale-or-mismatched-binary'; (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return 2
    seed(); ok,obs=acquire_lock(); result['lock_acquired']=ok; result['lock_owner_observations']=obs
    if not ok:
        result['runtime_status']='blocked-shared-runtime-lock-active'; shutil.rmtree(TMP,ignore_errors=True); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return 3
    log('runtime_lock_acquired',pid=os.getpid())
    proc=None; stdout=None; stderr=None
    try:
        env=os.environ.copy(); env.update({'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_HOME':str(TMP/'dshhome'),'HOME':str(TMP/'userhome'),'DSH_TELEMETRY_DISABLED':'1'})
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc=utc(); proc=subprocess.Popen([str(BIN)],stdout=stdout,stderr=stderr,env=env,cwd=str(TMP/'workspace'),start_new_session=True)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(BIN)}; log('launch',pid=proc.pid,launch_utc=launch_utc)
        ready=False; deadline=time.time()+90
        while time.time()<deadline:
            txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.25)
        result['steps']['backend_ready']=ready
        if not ready: raise RuntimeError('backend did not become ready')
        time.sleep(1.2)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        time.sleep(.5)
        initial=shot(proc.pid,'00-initial.png'); result['screenshots'].append(initial)
        clickrel(proc.pid,.56,.525,'composer-focus')
        subprocess.run(['/bin/sh','-c','printf %s FLEET57_PASTE_CONTROL | pbcopy'],check=True)
        key(9,'paste-text-control','command down'); time.sleep(.5)
        textshot=shot(proc.pid,'01-after-text-paste-control.png'); result['screenshots'].append(textshot)
        result['steps']['text_control_changed_pixels']=textshot['sha256']!=initial['sha256']
        key(0,'select-all','command down'); key(51,'delete-control'); time.sleep(.3)
        clearshot=shot(proc.pid,'02-after-clear.png'); result['screenshots'].append(clearshot)
        r=subprocess.run(['swift',str(TMP/'setpng.swift'),str(TMP/'checker.png')],text=True,capture_output=True)
        result['steps']['png_clipboard_set']={'returncode':r.returncode,'stderr':r.stderr.strip()}
        key(9,'paste-image','command down'); time.sleep(2.2)
        imageshot=shot(proc.pid,'03-after-image-paste.png'); result['screenshots'].append(imageshot)
        result['steps']['image_paste_visual_change']=imageshot['sha256']!=clearshot['sha256']
        result['steps']['checker_detection_after_image_paste']=detect_checker(ART/'screenshots/03-after-image-paste.png')
        result['steps']['completed_drive']=True; result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=str(e); log('runtime_error',error=str(e))
    finally:
        result['finished_utc']=utc()
        if proc is not None: kill_tree(proc.pid)
        for f in (stdout,stderr):
            try: f.close()
            except Exception: pass
        release_lock(); shutil.rmtree(TMP,ignore_errors=True)
        result['runtime_state_removed']=not TMP.exists(); result['process_exit']=proc.poll() if proc else None
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return 0
if __name__=='__main__': sys.exit(main())
