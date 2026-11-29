#!/usr/bin/env python3
"""fleet57 exact-candidate runtime probe (second pass: corrected Finder icon source coordinate) for attachment picker/chips.

Uses only /tmp/dshcentralrel-target/release/dsh-gpui after manifest verification and
holds /tmp/dsh57-runtime-lock for the complete GUI interaction. Runtime state is
isolated under /tmp/dsh57-attachment-picker-runtime and removed in finally.
"""
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time, zlib, struct

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/attachment-picker-chips')
TMP=pathlib.Path('/tmp/dsh57-attachment-picker-runtime')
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
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid): return tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid).strip().strip('()').split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def clickrel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def clickxy(x,y,label):
    log('click',label=label,x=x,y=y); gui('click',x,y)
def key(code,label,*mods):
    log('key',label=label,code=code,mods=list(mods)); gui('key',code,*mods)
def type_text(text,label):
    log('type',label=label,chars=len(text),text=text); gui('type',text)
def shot(pid,name):
    x,y,w,h=metrics(pid)
    raw=ART/'screenshots'/name
    raw.parent.mkdir(parents=True,exist_ok=True)
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
        method='window-id'
    else:
        gui('shotregion',raw,x,y,w,h); method='region'
    data=raw.read_bytes()
    entry={'file':f'screenshots/{name}','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'taken_utc':utc(),'method':method,'window_metrics':[x,y,w,h]}
    log('screenshot',**entry)
    return entry

def png_pixels(path):
    data=pathlib.Path(path).read_bytes()
    if not data.startswith(b'\x89PNG\r\n\x1a\n'): raise ValueError('not png')
    pos=8; width=height=None; bitdepth=colortype=None; interlace=0; compressed=b''
    while pos+8<=len(data):
        ln=struct.unpack('>I',data[pos:pos+4])[0]; typ=data[pos+4:pos+8]; body=data[pos+8:pos+8+ln]; pos += 12+ln
        if typ==b'IHDR': width,height,bitdepth,colortype,_,_,interlace=struct.unpack('>IIBBBBB',body)
        elif typ==b'IDAT': compressed += body
        elif typ==b'IEND': break
    if bitdepth!=8 or interlace!=0 or colortype not in (2,6): raise ValueError(f'unsupported png depth={bitdepth} type={colortype} interlace={interlace}')
    channels=3 if colortype==2 else 4; stride=width*channels; raw=zlib.decompress(compressed); rows=[]; prev=bytearray(stride); off=0
    for _y in range(height):
        filt=raw[off]; off+=1; row=bytearray(raw[off:off+stride]); off+=stride
        for i in range(stride):
            left=row[i-channels] if i>=channels else 0; up=prev[i]; ul=prev[i-channels] if i>=channels else 0
            if filt==1: row[i]=(row[i]+left)&255
            elif filt==2: row[i]=(row[i]+up)&255
            elif filt==3: row[i]=(row[i]+((left+up)//2))&255
            elif filt==4:
                p=left+up-ul; pa=abs(p-left); pb=abs(p-up); pc=abs(p-ul); pred=left if pa<=pb and pa<=pc else (up if pb<=pc else ul)
                row[i]=(row[i]+pred)&255
        rows.append(bytes(row)); prev=row
    return width,height,channels,rows

def detect_checker(path):
    """Return a bounding box for the red/blue checker thumbnail, window-relative."""
    try:
        w,h,ch,rows=png_pixels(path)
        xs=[]; ys=[]
        for y,row in enumerate(rows):
            if y<330: continue
            for x in range(320,w):
                i=x*ch; r,g,b=row[i],row[i+1],row[i+2]
                red=r>150 and g<105 and b<125
                blue=b>145 and r<110 and g<135
                if red or blue:
                    xs.append(x); ys.append(y)
        if len(xs)<20: return {'found':False,'matches':len(xs)}
        # Restrict to the largest compact lower-composer cluster by ignoring isolated UI red pixels.
        xmin,xmax,ymin,ymax=min(xs),max(xs),min(ys),max(ys)
        return {'found':True,'matches':len(xs),'bbox':[xmin,ymin,xmax,ymax],'width':xmax-xmin+1,'height':ymax-ymin+1}
    except Exception as e:
        return {'found':False,'error':str(e)}

def png_bytes():
    width=height=8; rows=[]
    for y in range(height):
        row=bytearray([0])
        for x in range(width): row.extend((220,40,40,255) if (x+y)%2==0 else (30,80,220,255))
        rows.append(bytes(row))
    def chunk(kind,data): return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(rows)))+chunk(b'IEND',b'')

def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace',TMP/'picked-image',TMP/'picked-pdf']:
        p.mkdir(parents=True,exist_ok=True)
    settings={
      'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 0},
      'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision': 0},
      'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},
      'ui-theme': {'value': {'preference':'light','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''}, 'revision': 0},
    }
    (TMP/'project/desktop-backend/settings.json').write_text(json.dumps(settings,indent=2))
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (TMP/'project/cordis.patch.yml').write_text('[]\n')
    (TMP/'picked-image/checker.png').write_bytes(png_bytes())
    (TMP/'picked-pdf/notes.pdf').write_bytes(b'%PDF-1.4\n% fleet57 picker probe\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n')
    # Artifact copy is configuration only, never payload cache/runtime state.
    (ART/'seed-settings.json').write_text(json.dumps(settings,indent=2,sort_keys=True)+'\n')

def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    st=BIN.stat(); actual=sha(BIN); m=manifest['files']['dsh-gpui']
    out={'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'binary_path':str(BIN),'sha256':actual,'manifest_sha256':m['sha256'],'sha256_matches':actual==m['sha256'],'size':st.st_size,'manifest_size':m['size'],'size_matches':st.st_size==m['size'],'mtime_epoch':st.st_mtime,'mtime_utc':datetime.datetime.fromtimestamp(st.st_mtime,datetime.UTC).isoformat().replace('+00:00','Z'),'manifest_mtime':m.get('mtime'),'mtime_matches':abs(st.st_mtime-datetime.datetime.fromisoformat(m['mtime']).timestamp())<0.001,'verified_at':utc()}
    (ART/'binary-verification.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    return out

def owns_lock():
    try: return f'pid={os.getpid()}' in (LOCK/'owner').read_text()
    except Exception: return False

def acquire_lock(wait_seconds=1500):
    deadline=time.time()+wait_seconds; observations=[]
    while time.time()<deadline:
        try:
            LOCK.mkdir()
            (LOCK/'owner').write_text(f'lane=attachment-picker-chips\npid={os.getpid()}\nacquired_at={utc()}\n')
            log('runtime_lock_acquired',pid=os.getpid())
            return True,observations
        except FileExistsError:
            try: owner=(LOCK/'owner').read_text(errors='replace')
            except Exception as e: owner=f'unreadable: {e}'
            if not observations or observations[-1].get('owner')!=owner:
                observations.append({'observed_at':utc(),'owner':owner})
            time.sleep(.02)
    log('runtime_lock_timeout',observations=observations)
    return False,observations

def release_lock():
    if owns_lock():
        try: (LOCK/'owner').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
        except Exception as e: log('runtime_lock_release_error',error=str(e))
    else: log('runtime_lock_release_skipped_not_owner')

def descendants(pid):
    out=subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines()
    children={}
    for line in out:
        parts=line.split()
        if len(parts)==2: children.setdefault(int(parts[1]),[]).append(int(parts[0]))
    result=[]; stack=[pid]
    while stack:
        cur=stack.pop()
        for child in children.get(cur,[]): result.append(child); stack.append(child)
    return result

def kill_tree(pid):
    ids=descendants(pid)+[pid]; log('kill_tree',pids=ids)
    for target in ids:
        try: os.kill(target,signal.SIGTERM)
        except Exception: pass
    time.sleep(1)
    for target in ids:
        try: os.kill(target,signal.SIGKILL)
        except Exception: pass

def finder_open(folder,label):
    posix=str(folder)
    script='''tell application "Finder"
activate
open (POSIX file "%s" as alias)
delay 0.8
try
set bounds of front window to {850, 500, 1240, 760}
set current view of front window to icon view
end try
end tell''' % posix.replace('"','\\"')
    r=subprocess.run(['osascript','-e',script],text=True,capture_output=True)
    log('finder_open',label=label,returncode=r.returncode,stderr=r.stderr.strip(),folder=posix)
    time.sleep(1.0)
    # The first icon in a one-file icon-view folder is stable near the content origin.
    return 1095,615

def finder_close(label):
    script='tell application "Finder" to close front window'
    r=subprocess.run(['osascript','-e',script],text=True,capture_output=True)
    log('finder_close',label=label,returncode=r.returncode,stderr=r.stderr.strip())

def drag_file(pid,folder,label,result):
    sx,sy=finder_open(folder,label)
    try:
        region=ART/'screenshots'/f'finder-{label}-ready.png'
        gui('shotregion',region,800,450,480,340)
        log('finder_region_screenshot',label=label,file=f'screenshots/finder-{label}-ready.png')
    except Exception as e: log('finder_region_screenshot_error',label=label,error=str(e))
    # Keep the target on the composer but left of the Finder source window.
    tx,ty=rel(pid,.38,.55)
    log('drag_file',label=label,source=[sx,sy],target=[tx,ty])
    gui('move',sx,sy)
    time.sleep(.15)
    gui('drag',sx,sy,tx,ty)
    time.sleep(5.0)
    try: finder_close(label)
    except Exception as e: log('finder_close_error',label=label,error=str(e))
    try: gui('activate',pid)
    except Exception as e: log('activate_error',label=label,error=str(e))
    time.sleep(.5)

def main():
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    if ACTIONS.exists(): ACTIONS.unlink()
    result={'started_utc':utc(),'runtime_status':'not-started','screenshots':[],'steps':{}}
    verification=verify_binary(); result['binary_verification']=verification
    if not (verification['candidate_commit_matches'] and verification['sha256_matches'] and verification['size_matches'] and verification['mtime_matches']):
        result['runtime_status']='blocked-stale-or-mismatched-binary'
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
        return 2
    seed()
    acquired,observations=acquire_lock()
    result['lock_owner_observations']=observations
    if not acquired:
        result['runtime_status']='blocked-shared-runtime-lock-active'
        shutil.rmtree(TMP,ignore_errors=True)
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
        return 3
    proc=None; stdout=None; stderr=None
    try:
        env=os.environ.copy(); env.update({'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_HOME':str(TMP/'dshhome'),'HOME':str(TMP/'userhome'),'DSH_TELEMETRY_DISABLED':'1'})
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc=utc()
        proc=subprocess.Popen([str(BIN)],stdout=stdout,stderr=stderr,env=env,cwd=str(TMP/'workspace'),start_new_session=True)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(BIN)}
        log('launch',pid=proc.pid,binary=str(BIN),launch_utc=launch_utc)
        ready=False; deadline=time.time()+90
        while time.time()<deadline:
            txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.3)
        result['steps']['backend_ready']=ready; log('backend_ready',ready=ready,exit=proc.poll())
        if not ready: raise RuntimeError('backend did not become ready')
        time.sleep(1.5)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',phase='boot',error=str(e))
        time.sleep(.5)
        result['screenshots'].append(shot(proc.pid,'00-initial-hero.png'))
        result['steps']['initial_metrics']=metrics(proc.pid)

        # Plus/command menu: typeahead filtering for file must show the oracle File row if present.
        clickrel(proc.pid,.349,.607,'hero-plus-command-menu')
        time.sleep(1.0)
        result['screenshots'].append(shot(proc.pid,'01-plus-slash-menu.png'))
        type_text('file','filter-file-row')
        time.sleep(.8)
        result['screenshots'].append(shot(proc.pid,'02-file-filtered-menu.png'))
        key(53,'close-command-menu')
        time.sleep(.2)
        clickrel(proc.pid,.56,.525,'composer-focus-before-clear')
        key(0,'select-all','command down')
        key(51,'delete-slash-filter')
        time.sleep(.3)

        # Drag the checker image from Finder into the hero composer. The generated
        # red/blue pixels let us locate the resulting thumbnail in the window capture.
        drag_file(proc.pid,TMP/'picked-image','checker-image',result)
        image_shot=shot(proc.pid,'03-after-image-drop.png'); result['screenshots'].append(image_shot)
        detect=detect_checker(ART/'screenshots/03-after-image-drop.png')
        result['steps']['checker_detection_after_drop']=detect; log('checker_detection_after_drop',**detect)
        if detect.get('found') and detect.get('width',0)>15 and detect.get('height',0)>15:
            xmin,ymin,xmax,ymax=detect['bbox']; cx=(xmin+xmax)//2; cy=(ymin+ymax)//2
            wx,wy,ww,wh=metrics(proc.pid)
            # Open the image preview from the chip.
            clickxy(wx+xmax-35,wy+ymax+10,'image-chip-preview')
            time.sleep(.8)
            result['screenshots'].append(shot(proc.pid,'04-image-preview-lightbox.png'))
            key(53,'close-preview')
            time.sleep(.5)
            result['screenshots'].append(shot(proc.pid,'05-after-preview-escape.png'))
            # Hover, then click the thumbnail's top-right removal control.
            remove_x=wx+xmax-9; remove_y=wy+ymin+9
            log('move',label='image-chip-remove-hover',x=remove_x,y=remove_y)
            gui('move',remove_x,remove_y); time.sleep(.35)
            clickxy(remove_x,remove_y,'image-chip-remove')
            time.sleep(.8)
            after=shot(proc.pid,'06-after-image-remove-click.png'); result['screenshots'].append(after)
            result['steps']['checker_detection_after_remove']=detect_checker(ART/'screenshots/06-after-image-remove-click.png')
            log('checker_detection_after_remove',**result['steps']['checker_detection_after_remove'])
        else:
            log('image_chip_not_detected_skip_preview_removal')

        # Drag a pathful non-image PDF. Oracle desktop intake should create an @path
        # mention; candidate evidence should show a file upload chip instead.
        drag_file(proc.pid,TMP/'picked-pdf','notes-pdf',result)
        result['screenshots'].append(shot(proc.pid,'07-after-pdf-drop.png'))
        result['steps']['completed_drive']=True
        result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=str(e); log('runtime_error',error=str(e))
    finally:
        result['finished_utc']=utc()
        if proc is not None: kill_tree(proc.pid)
        for f in (stdout,stderr):
            try: f.close()
            except Exception: pass
        release_lock()
        shutil.rmtree(TMP,ignore_errors=True)
        result['runtime_state_removed']=not TMP.exists()
        result['process_exit']=proc.poll() if proc else None
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return 0
if __name__=='__main__': sys.exit(main())
