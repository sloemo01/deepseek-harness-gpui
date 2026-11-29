#!/usr/bin/env python3
"""fleet55 runtime-smoke-version-preview validation driver.
Evidence-only: uses the manifest-described fresh binaries, holds the fleet runtime
lock, captures GUI evidence, then removes all mutable runtime state.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time, zlib
from datetime import datetime, timezone

LANE='runtime-smoke-version-preview'
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/runtime-smoke-version-preview')
ROOT=pathlib.Path('/Users/devin/dsh-fleet55-runtime')
MANIFEST=ROOT/'build-manifest.json'
LOCK=pathlib.Path('/tmp/dsh55-runtime-lock')
TMP=pathlib.Path('/tmp/dsh55-runtime-smoke-version-preview')
FINDBIN=pathlib.Path('/tmp/dsh55-rsvp-find-window')
ACTIONS=ART/'logs/runtime-actions.jsonl'
SUMMARY=ART/'runtime-summary.json'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(ART/'macgui.py'),*map(str,args)])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()

def sha_file(p):
    h=hashlib.sha256(); n=0
    with open(p,'rb') as f:
        while True:
            b=f.read(1024*1024)
            if not b: break
            h.update(b); n+=len(b)
    return h.hexdigest(),n

def verify_binary(name):
    m=json.loads(MANIFEST.read_text())
    p=ROOT/name
    sha,size=sha_file(p)
    st=p.stat()
    expect=(m.get('binaries') or m.get('files'))[name]
    return {'path':str(p),'sha256':sha,'size':size,'mtime_epoch':st.st_mtime,
      'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),
      'expected_sha256':expect['sha256'],'expected_size':expect['size'],'expected_mtime':expect['mtime'],
      'sha256_match':sha==expect['sha256'],'size_match':size==expect['size']}

def find_window(pid):
    helper = [str(FINDBIN), str(pid)] if FINDBIN.exists() else ['swift', str(ART/'find-window.swift'), str(pid)]
    r=run(helper,timeout=10)
    line=(r.stdout.strip().splitlines() or [''])[0]
    if '|' not in line: return None
    parts=line.split('|')
    return {'id':parts[0],'pid':parts[1],'owner':parts[2],'x':parts[3],'y':parts[4],'w':parts[5],'h':parts[6],'raw':line}

def shot(name,pid):
    path=ART/'screenshots'/name
    path.parent.mkdir(exist_ok=True)
    win=find_window(pid)
    mode='full-screen-fallback'
    if win:
        mode='window-'+win['id']
        cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+win['id'],str(path)],capture_output=True)
        if cp.returncode: cp=subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True); mode='full-screen-window-capture-failed'
    else:
        subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True)
    entry={'file':'screenshots/'+name,'mode':mode,'window':win,'utc':utc()}
    if path.exists(): entry.update({'bytes':path.stat().st_size,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()})
    log('screenshot',**entry)
    return entry

def seed_project():
    for p in [TMP/'project',TMP/'home',TMP/'workspace',TMP/'instance',TMP/'runtime',TMP/'user-data',TMP/'web-state']: p.mkdir(parents=True,exist_ok=True)
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload')
    if shared_payload.exists() and not (TMP/'home/legacy-plugin-payload').exists():
        (TMP/'home/legacy-plugin-payload').symlink_to(shared_payload)
    settings={
      'ui-settings-general': {'value': {}, 'revision': 0},
      'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},
      'ui-settings-account': {'value': {'version':1,'step':'welcome','purpose':None,'process':None,'completion':None,'usage':'compact','developerTools':False},'revision':0},
      'ui-chat': {'value': {'transcriptView':None,'collapseTiming':'completion','foldedReplies':'all','performanceUsage':'detailed','linkOpening':'sidebar'},'revision':0},
      'ui-conversation': {'value': {'busyEnter':'queue'},'revision':0},
      'ui-settings': {'value': {'enabled': True},'revision':0},
      'locale': {'value': {'preference': None},'revision':0},
      'ui-theme': {'value': {'preference':'system','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''},'revision':0},
      'permission': {'value': {'defaultPreset': None},'revision':0},
      'action-cards': {'value': {'enabled': True},'revision':0},
      'session-log-deepseek': {'value': {'enabled': False},'revision':0},
      'llm': {'value': {'providers': {}},'revision':0},
    }
    settings_text=json.dumps(settings,indent=2)
    sp=TMP/'project/desktop-backend/settings.json'; sp.parent.mkdir(parents=True,exist_ok=True); sp.write_text(settings_text)
    hp=TMP/'home/profiles/desktop/desktop-backend/settings.json'; hp.parent.mkdir(parents=True,exist_ok=True); hp.write_text(settings_text)
    (TMP/'web-state/settings.json').write_text(settings_text)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet55-rsvp-runtime","private":true,"dependencies":{}}\n')
    # Seeded isolation pass: represent the oracle-mandated already-initialized
    # empty default Workspace so Preview Notice modal behavior can be measured
    # independently of first-boot Workspace initialization failure RSVP-005.
    wid='55555555-6666-4555-8666-777777777777'
    records=TMP/'web-state/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    record={'path':str((TMP/'workspace').resolve()),'title':'runtime-smoke-version-preview-workspace','sessionIds':[],'createdAt':now,'updatedAt':now}
    state={'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]}
    (records/f'{wid}.json').write_text(json.dumps(record,indent=2))
    (TMP/'web-state/workspace/global.json').write_text(json.dumps(state,indent=2))

def acquire_lock():
    # mkdir is the atomic fleet-wide mutex. Poll without ever removing or
    # overwriting another lane's owner; the sleep keeps host contention low.
    deadline = time.time() + 30*60
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
        except FileExistsError:
            time.sleep(0.05)
            continue
        owner_text=f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n'
        (LOCK/'owner').write_text(owner_text)
        try:
            (ART/'logs/lock-owner.txt').parent.mkdir(parents=True,exist_ok=True)
            (ART/'logs/lock-owner.txt').write_text(owner_text)
        except Exception:
            pass
        log('lock_acquired',owner=owner_text)
        return True
    return False

def release_lock():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir()
    except OSError: pass

def kill_tree(proc):
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGTERM)
        except Exception: pass
        time.sleep(1)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    # Only processes whose argv names this lane-private temp root.
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass

def modal_mask_fraction(path):
    try:
        width,height,rows=read_png_rgba(path)
    except Exception:
        return 0.0
    total=width*height; mask=0
    for row in rows:
        for x in range(width):
            r,g,b,a=row[x*4:x*4+4]
            if (r,g,b)==(194,194,194): mask+=1
    return mask/total if total else 0.0

def crop_center(src,name,w=1200,h=760):
    # sips crop is centered; kept as a small inspection aid, primary full/window captures remain authoritative.
    inp=ART/'screenshots'/src; out=ART/'screenshots'/name
    if inp.exists():
        shutil.copy2(inp,out)
        subprocess.run(['sips','-c',str(h),str(w),str(out),'--out',str(out)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        if out.exists(): log('crop',source=src,file='screenshots/'+name,bytes=out.stat().st_size)

def read_png_rgba(path):
    data=pathlib.Path(path).read_bytes()
    if data[:8] != b'\x89PNG\r\n\x1a\n': raise ValueError('not png')
    pos=8; raw=b''; width=height=None
    while pos < len(data):
        size=int.from_bytes(data[pos:pos+4],'big'); typ=data[pos+4:pos+8]; payload=data[pos+8:pos+8+size]; pos += 12+size
        if typ == b'IHDR':
            width=int.from_bytes(payload[0:4],'big'); height=int.from_bytes(payload[4:8],'big')
            if payload[8] != 8 or payload[9] != 6 or payload[12] != 0: raise ValueError('unsupported png encoding')
        elif typ == b'IDAT': raw += payload
        elif typ == b'IEND': break
    bpp=4; stride=width*bpp; encoded=zlib.decompress(raw); rows=[]; prev=bytearray(stride); offset=0
    for _y in range(height):
        filt=encoded[offset]; offset += 1
        scan=bytearray(encoded[offset:offset+stride]); offset += stride
        for x in range(stride):
            left=scan[x-bpp] if x >= bpp else 0; up=prev[x]; upper_left=prev[x-bpp] if x >= bpp else 0
            if filt == 1: scan[x]=(scan[x]+left)&255
            elif filt == 2: scan[x]=(scan[x]+up)&255
            elif filt == 3: scan[x]=(scan[x]+((left+up)//2))&255
            elif filt == 4:
                p=left+up-upper_left; pa=abs(p-left); pb=abs(p-up); pc=abs(p-upper_left)
                pred=left if pa <= pb and pa <= pc else up if pb <= pc else upper_left
                scan[x]=(scan[x]+pred)&255
        rows.append(bytes(scan)); prev=scan
    return width,height,rows

def detect_primary_button(path):
    """Locate the light-theme near-black filled primary button inside the centered notice."""
    try: width,height,rows=read_png_rgba(path)
    except Exception as error: return {'detected':False,'error':str(error)}
    # The light-theme primary fill is exact/near-exact (15,17,21). Measure a
    # 120px sliding window rather than one contiguous run so the white Continue
    # glyphs do not split the button into two vertical fragments.
    row_hits=[]
    x0=int(width*.20); x1=min(width,int(width*.82)); window_width=120
    for y in range(max(0,int(height*.18)),min(height,int(height*.92))):
        row=rows[y]; best_count=0; best_start=0
        dark=[]
        for x in range(x0,x1):
            base=x*4; r,g,b,a=row[base:base+4]
            dark.append(a > 220 and abs(r-15) <= 3 and abs(g-17) <= 3 and abs(b-21) <= 3)
        current=sum(dark[:window_width])
        best_count=current; best_start=x0
        for offset in range(1,len(dark)-window_width+1):
            current += int(dark[offset+window_width-1]) - int(dark[offset-1])
            if current > best_count:
                best_count=current; best_start=x0+offset
        if best_count >= 48:
            row_hits.append((y,best_count,best_start,best_start+window_width-1))
    groups=[]
    for hit in row_hits:
        y,count,xs,xe=hit
        if not groups or y > groups[-1][-1][0]+1: groups.append([])
        groups[-1].append(hit)
    candidates=[]
    for group in groups:
        if len(group) < 18: continue
        ys=[g[0] for g in group]; counts=[g[1] for g in group]
        # Use the modal action row's stable interior rather than rounded corners.
        mid=sorted(group,key=lambda item:item[1],reverse=True)[len(group)//3]
        xs=mid[2]+12; xe=mid[3]-12
        candidates.append({'x0':xs,'x1':xe,'y0':min(ys),'y1':max(ys),'center_x':(xs+xe)//2,'center_y':(min(ys)+max(ys))//2,'rows':len(group),'max_fill_pixels':max(counts)})
    if not candidates: return {'detected':False}
    # Choose the lowest substantial candidate: action buttons sit below copy, while title text never forms these runs.
    chosen=sorted(candidates,key=lambda c:(c['y0'],c['max_fill_pixels']))[-1]
    chosen['detected']=True; chosen['candidate_count']=len(candidates)
    return chosen

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    started=utc(); log('start',lane=LANE,commit=COMMIT)
    try:
        subprocess.run(['swiftc', str(ART/'find-window.swift'), '-o', str(FINDBIN)], timeout=15, check=True, capture_output=True)
        log('find_window_helper_compiled', path=str(FINDBIN))
    except Exception as e:
        log('find_window_helper_compile_failed', error=str(e), fallback='swift interpreter')
    if not acquire_lock():
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
        log('lock_blocked',owner=owner)
        SUMMARY.write_text(json.dumps({'status':'blocked','reason':'runtime lock held','owner':owner,'utc':utc()},indent=2))
        return 75
    proc=None; summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':started}
    try:
        shutil.rmtree(TMP,ignore_errors=True); seed_project()
        manifest=json.loads(MANIFEST.read_text())
        summary['manifest']={'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'built_at':manifest.get('built_at'),'candidate_match':manifest.get('candidate_commit')==COMMIT}
        summary['binaries']={'dsh':verify_binary('dsh'),'dsh-gpui':verify_binary('dsh-gpui')}
        log('binary_verification',**summary['binaries'])
        # CLI oracle probe under the same runtime serialization lock.
        cli_at=utc()
        cp=run([str(ROOT/'dsh'),'--version'],timeout=20)
        (ART/'logs/dsh-version.stdout').write_text(cp.stdout)
        (ART/'logs/dsh-version.stderr').write_text(cp.stderr)
        summary['cli_version']={'ran_at':cli_at,'exit_code':cp.returncode,'stdout':cp.stdout,'stderr':cp.stderr,'expected_stdout_exact':'0.2.3-alpha.2\n','oracle_expected_exit':0}
        log('cli_version',exit_code=cp.returncode,stdout=cp.stdout,stderr=cp.stderr)
        cli_probes={'--version':summary['cli_version']}
        for label,argv in [('short-V',['-V']),('profile-shorthand-version',['custom','--version'])]:
            probe_at=utc(); pc=run([str(ROOT/'dsh'),*argv],timeout=20)
            (ART/('logs/dsh-version-'+label+'.stdout')).write_text(pc.stdout)
            (ART/('logs/dsh-version-'+label+'.stderr')).write_text(pc.stderr)
            cli_probes[label]={'argv':argv,'ran_at':probe_at,'exit_code':pc.returncode,'stdout':pc.stdout,'stderr':pc.stderr,'expected_stdout_exact':'0.2.3-alpha.2\n','oracle_expected_exit':0}
            log('cli_version_probe',label=label,argv=argv,exit_code=pc.returncode,stdout=pc.stdout,stderr=pc.stderr)
        # The oracle's built-bin test requires --version not to load cwd .env.
        env_project=TMP/'version-project'; env_project.mkdir(parents=True,exist_ok=True)
        (env_project/'.env').write_text('PATH=/project-only-path\n')
        probe_at=utc(); pc=run([str(ROOT/'dsh'),'--version'],timeout=20,cwd=str(env_project))
        (ART/'logs/dsh-version-env-project.stdout').write_text(pc.stdout)
        (ART/'logs/dsh-version-env-project.stderr').write_text(pc.stderr)
        cli_probes['project-env-isolation']={'argv':['--version'],'cwd':str(env_project),'ran_at':probe_at,'exit_code':pc.returncode,'stdout':pc.stdout,'stderr':pc.stderr,'expected_stdout_exact':'0.2.3-alpha.2\n','oracle_expected_exit':0}
        log('cli_version_probe',label='project-env-isolation',exit_code=pc.returncode,stdout=pc.stdout,stderr=pc.stderr)
        summary['cli_version_probes']=cli_probes
        # GPUI launch.
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.pop('DSH_RUNTIME_DIR',None)
        env.update({'DSH_HOME':str(TMP/'home'),'HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_WEB_STATE_DIR':str(TMP/'web-state'),'DSH_RUNTIME_DIR':'/Users/devin/dsh-central-baea','RUST_LOG':'info','DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea'})
        launch_at=utc(); proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        summary['gui']={'launched_at':launch_at,'pid':proc.pid,'screenshots':[]}
        log('launch',pid=proc.pid,binary=str(ROOT/'dsh-gpui'))
        # First-paint series. Window capture begins as soon as the pid-owned window exists.
        for name,delay in [('00-paint-early-a.png',0.10),('00a-paint-early-aa.png',0.12),('00b-paint-early-ab.png',0.12),('00c-paint-early-ac.png',0.14),('01-paint-early-b.png',0.16),('02-paint-early-c.png',0.2),('03-paint-early-d.png',0.35)]:
            time.sleep(delay); summary['gui']['screenshots'].append(shot(name,proc.pid))
        try: gui('activate',proc.pid); log('activate',pid=proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+18
        while time.time()<deadline:
            txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in txt or proc.poll() is not None: break
            time.sleep(.35)
        summary['gui']['backend_ready']='backend Ready' in ((ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else '')
        summary['gui']['backend_wait_ended_at']=utc(); log('backend_ready',ready=summary['gui']['backend_ready'],exit=proc.poll())
        # central973e first boot reaches session/settings readiness later than
        # fleet53 while its native payload/profile bridge settles. Poll bounded
        # visual evidence instead of treating the fleet53 three-second timing as
        # a completed first-run state.
        settled_source=None
        for label,delay in [('03s',3.0),('07s',4.0),('12s',5.0),('18s',6.0),('25s',7.0),('35s',10.0),('45s',10.0)]:
            time.sleep(delay)
            wait_name=f'04w-{label}-waiting-preview-modal.png'
            entry=shot(wait_name,proc.pid)
            summary['gui']['screenshots'].append(entry)
            frac=modal_mask_fraction(ART/'screenshots'/wait_name)
            log('preview_modal_wait',label=label,file='screenshots/'+wait_name,mask_fraction=frac)
            if frac > .20:
                shutil.copy2(ART/'screenshots'/wait_name,ART/'screenshots/04-settled-preview-modal.png')
                settled_source=wait_name
                log('preview_modal_detected',source='screenshots/'+wait_name,target='screenshots/04-settled-preview-modal.png',mask_fraction=frac)
                break
        if settled_source is None:
            if not (ART/'screenshots/04-settled-preview-modal.png').exists():
                summary['gui']['screenshots'].append(shot('04-settled-preview-modal.png',proc.pid))
            log('preview_modal_not_detected_within_budget',seconds=45)
        else:
            summary['gui']['preview_modal_detected_from']='screenshots/'+settled_source
        crop_center('04-settled-preview-modal.png','04c-settled-preview-modal-center.png')
        # Blocking-modal negative controls: Escape and backdrop click must not dismiss.
        try:
            gui('activate',proc.pid); gui('key',53); log('key_escape')
        except Exception as e: log('escape_error',error=str(e))
        time.sleep(.7); summary['gui']['screenshots'].append(shot('05-after-escape.png',proc.pid))
        try:
            raw=gui('metrics',proc.pid); vals=tuple(int(float(v.strip().strip('()'))) for v in raw.strip().strip('()').split(',')); x,y,w,h=vals
            summary['gui']['window_metrics']={'x':x,'y':y,'w':w,'h':h}; log('window_metrics',x=x,y=y,w=w,h=h)
            bx=x+w-28; by=y+34
            gui('click',bx,by); log('click_backdrop',x=bx,y=by)
        except Exception as e: log('backdrop_error',error=str(e)); x=y=w=h=0
        time.sleep(.7); summary['gui']['screenshots'].append(shot('06-after-backdrop-click.png',proc.pid))
        # Positive acknowledge path: keyboard first, then coordinate click fallback/evidence.
        try:
            gui('activate',proc.pid); gui('key',48); log('key_tab')
        except Exception as e: log('tab_error',error=str(e))
        time.sleep(.5); summary['gui']['screenshots'].append(shot('07-after-tab.png',proc.pid))
        try:
            gui('key',36); log('key_enter')
        except Exception as e: log('enter_error',error=str(e))
        time.sleep(1.8); summary['gui']['screenshots'].append(shot('08-after-enter.png',proc.pid))
        crop_center('08-after-enter.png','08c-after-enter-center.png')
        if w and h:
            # If the keyboard path did not complete the acknowledgement, wheel-scroll
            # the modal toward the end and measure whether the hidden second paragraph
            # and primary action become reachable. This is diagnostic evidence; it is
            # not a substitute for the oracle's initial complete content at 1280x820.
            mx=x+int(w/2); my=y+int(h/2)
            try:
                for _ in range(8):
                    gui('scroll',mx,my,-30); time.sleep(.08)
                log('scroll_modal_end',x=mx,y=my,delta=-30,repetitions=8)
            except Exception as e: log('modal_scroll_error',error=str(e))
            time.sleep(.7); summary['gui']['screenshots'].append(shot('09-after-modal-scroll.png',proc.pid))
            detection=detect_primary_button(ART/'screenshots/09-after-modal-scroll.png')
            summary['gui']['primary_button_detection_after_scroll']=detection
            log('primary_button_detection_after_scroll',**detection)
            if detection.get('detected'):
                cx=x+int(detection['center_x']); cy=y+int(detection['center_y']); method='detected-primary-button'
            else:
                # Fallback center for the oracle-sized 600px notice at default geometry.
                cx=x+852; cy=y+554; method='estimated-oracle-geometry'
            try: gui('click',cx,cy); log('click_continue',x=cx,y=cy,method=method)
            except Exception as e: log('continue_click_error',error=str(e))
            time.sleep(1.8); summary['gui']['screenshots'].append(shot('10-after-continue-click.png',proc.pid))
            crop_center('10-after-continue-click.png','10c-after-continue-click-center.png')
            # Composer reachability probe after dismissal/flow completion.
            ccx=x+int(w*.73); ccy=y+int(h*.55)
            try:
                gui('click',ccx,ccy); log('click_composer',x=ccx,y=ccy); time.sleep(.4); gui('type','preview dismissal probe'); log('type_composer_probe')
            except Exception as e: log('composer_probe_error',error=str(e))
            time.sleep(.8); summary['gui']['screenshots'].append(shot('11-after-composer-probe.png',proc.pid))
        summary['gui']['process_alive_after_interactions']=proc.poll() is None
        errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
        summary['gui']['panic_in_stderr']='panic' in errtxt.lower()
        summary['status']='completed'
    finally:
        log('finish_begin')
        kill_tree(proc)
        try:
            if proc: summary['gui']['final_exit']=proc.poll()
        except Exception: pass
        shutil.rmtree(TMP,ignore_errors=True)
        try: FINDBIN.unlink()
        except FileNotFoundError: pass
        summary['runtime_state_removed']=not TMP.exists() and not FINDBIN.exists()
        summary['finished_at']=utc(); summary['lock_released_at']=utc()
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        release_lock(); log('finish',runtime_state_removed=not TMP.exists())
    return 0

if __name__=='__main__': sys.exit(main())
