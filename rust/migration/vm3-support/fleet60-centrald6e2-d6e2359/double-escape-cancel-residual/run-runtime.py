#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, shutil, signal, struct, subprocess, sys, time, zlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual')
TMP=pathlib.Path('/tmp/dsh60-double-escape-cancel-residual')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
GUI=ART/'macgui.py'
BIN=pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh-gpui')
DSH=pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ACTIONS=ART/'runtime-actions.jsonl'
P1='ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY CONTINUE UNTIL 5000 DO NOT USE TOOLS'
P2='ESCAPETEST QUEUED SECOND MESSAGE WRITE THE LETTERS A THROUGH Z ONE PER LINE DO NOT USE TOOLS'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def gui(*args,timeout=20):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=timeout)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
LAST_METRICS=None
def metrics(pid):
    global LAST_METRICS
    if LAST_METRICS is not None:
        return LAST_METRICS
    last_error=None
    for _ in range(8):
        try:
            value=tuple(int(float(x.strip())) for x in gui('metrics',pid).strip().strip('(){}').split(','))
            LAST_METRICS=value
            return value
        except Exception as e:
            last_error=e
            time.sleep(.2)
    if LAST_METRICS is not None:
        log('metrics_using_cached',pid=pid,error=repr(last_error),cached=LAST_METRICS)
        return LAST_METRICS
    raise last_error
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def clickrel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y); return x,y
def clickxy(x,y,label):
    log('click',label=label,x=x,y=y,source='detected-blue-stop'); gui('click',x,y)
def type_text(text,label):
    log('type',label=label,text=text); gui('type',text,timeout=30)
def enter(label):
    gui('key',36); log('enter',label=label)
def escape(label):
    log('escape_before',label=label)
    gui('key',53)
    log('escape_after',label=label)

def shot(pid,name):
    x,y,w,h=metrics(pid)
    raw=ART/(name+'.png')
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
    else:
        gui('shotregion',raw,x,y,w,h)
    data=raw.read_bytes() if raw.exists() else b''
    log('screenshot',file=name+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid)
    return raw

def png_rows(path):
    b=path.read_bytes(); pos=8; data=b''; w=h=ctype=None
    while pos < len(b):
        n=struct.unpack('>I',b[pos:pos+4])[0]; typ=b[pos+4:pos+8]; d=b[pos+8:pos+8+n]; pos += 12+n
        if typ==b'IHDR': w,h,bit,ctype,comp,fil,inter=struct.unpack('>IIBBBBB',d)
        elif typ==b'IDAT': data += d
        elif typ==b'IEND': break
    if bit != 8 or ctype not in (2,6) or inter != 0: raise ValueError('unsupported png')
    channels=3 if ctype==2 else 4; stride=w*channels; raw=zlib.decompress(data)
    rows=[]; prev=bytearray(stride); i=0
    for yy in range(h):
        ft=raw[i]; i+=1; cur=bytearray(raw[i:i+stride]); i+=stride
        for xx in range(stride):
            a=cur[xx-channels] if xx>=channels else 0; bb=prev[xx]; c=prev[xx-channels] if xx>=channels else 0
            if ft==1: cur[xx]=(cur[xx]+a)&255
            elif ft==2: cur[xx]=(cur[xx]+bb)&255
            elif ft==3: cur[xx]=(cur[xx]+((a+bb)//2))&255
            elif ft==4:
                p0=a+bb-c; pa=abs(p0-a); pb=abs(p0-bb); pc=abs(p0-c)
                pr=a if pa<=pb and pa<=pc else bb if pb<=pc else c
                cur[xx]=(cur[xx]+pr)&255
        rows.append((cur,channels)); prev=cur
    return w,h,rows

def saturated_blue_components(path):
    try:
        w,h,rows=png_rows(path)
    except Exception as e:
        return {'error':repr(e)}
    x0=int(w*.65); y0=int(h*.70)
    mask=set()
    for y in range(y0,h):
        row,ch=rows[y]
        for x in range(x0,w):
            r,g,b=row[x*ch:x*ch+3]
            # Saturated active primary/stop blue; deliberately excludes the pale idle send circle.
            if b>185 and g>85 and r<125 and b>r+75 and g>r+15:
                mask.add((x,y))
    comps=[]
    while mask:
        seed=mask.pop(); stack=[seed]; pts=[seed]
        while stack:
            x,y=stack.pop()
            for q in ((x+1,y),(x-1,y),(x,y+1),(x,y-1)):
                if q in mask:
                    mask.remove(q); stack.append(q); pts.append(q)
        xs=[p[0] for p in pts]; ys=[p[1] for p in pts]
        comps.append({'count':len(pts),'bbox':[min(xs),min(ys),max(xs),max(ys)],'center':[sum(xs)/len(xs),sum(ys)/len(ys)]})
    comps.sort(key=lambda c:c['count'],reverse=True)
    circular=[]
    for c in comps:
        bw=c['bbox'][2]-c['bbox'][0]+1; bh=c['bbox'][3]-c['bbox'][1]+1
        if 15<=bw<=55 and 15<=bh<=55 and .65<=bw/bh<=1.45 and c['count']>=100:
            circular.append(c)
    return {'width':w,'height':h,'components':comps[:8],'circular':circular[:4]}

def transcript_dark_count(path):
    try:
        w,h,rows=png_rows(path)
    except Exception as e:
        return {'error':repr(e)}
    # The native transcript's assistant text column begins left of the user bubble.
    # In the empty pre-stream state this region is blank; even one or two numeric
    # lines produce dozens of dark glyph pixels, while sustained streaming is >1000.
    x0=int(w*.34); x1=int(w*.45); y0=int(h*.08); y1=int(h*.76)
    count=0
    for y in range(y0,y1):
        row,ch=rows[y]
        for x in range(x0,x1):
            r,g,b=row[x*ch:x*ch+3]
            if r<130 and g<130 and b<130: count += 1
    return {'count':count,'region':[x0,y0,x1,y1]}

def descendants(root):
    rows=[]
    for line in subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines():
        try:
            pid,ppid=map(int,line.split()[:2]); rows.append((pid,ppid))
        except Exception: pass
    children={}
    for pid,ppid in rows: children.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        pid=stack.pop()
        for child in children.get(pid,[]): out.append(child); stack.append(child)
    return out
def kill_tree(pid):
    ids=descendants(pid)+[pid]
    log('kill_tree',pids=ids)
    for target in ids:
        try: os.kill(target,signal.SIGTERM)
        except (ProcessLookupError,PermissionError): pass
    time.sleep(1.2)
    for target in ids:
        try:
            os.kill(target,0); os.kill(target,signal.SIGKILL)
        except (ProcessLookupError,PermissionError,OSError): pass

def owns_lock():
    try: return f'pid={os.getpid()}' in (LOCK/'owner').read_text()
    except Exception: return False
def require_lock(label):
    if not owns_lock(): raise RuntimeError(f'runtime lock lost before {label}')

def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    rows={}
    for name,path in [('dsh',DSH),('dsh-gpui',BIN)]:
        st=path.stat(); actual=sha(path)
        rows[name]={'path':str(path),'sha256':actual,'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest':manifest.get('files',manifest.get('binaries',{})).get(name)}
        rows[name]['sha256_matches']=actual==manifest.get('files',manifest.get('binaries',{}))[name]['sha256']
        rows[name]['size_matches']=st.st_size==manifest.get('files',manifest.get('binaries',{}))[name]['size']
        try:
            manifest_mtime=datetime.datetime.fromisoformat(manifest.get('files',manifest.get('binaries',{}))[name]['mtime'].replace('Z','+00:00')).timestamp()
            rows[name]['mtime_matches']=abs(st.st_mtime-manifest_mtime)<0.01
            rows[name]['mtime_delta_seconds']=st.st_mtime-manifest_mtime
        except Exception as error:
            rows[name]['mtime_matches']=False
            rows[name]['mtime_error']=repr(error)
    rows['manifest_candidate_commit']=manifest.get('candidate_commit')
    rows['manifest_built_at']=manifest.get('built_at')
    rows['exact_commit_matches']=manifest.get('candidate_commit')==COMMIT
    rows['verified_at']=utc()
    (ART/'binary-verification.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
    if not (rows['exact_commit_matches'] and all(rows[n]['sha256_matches'] and rows[n]['size_matches'] and rows[n]['mtime_matches'] for n in ('dsh','dsh-gpui'))):
        raise RuntimeError('binary freshness verification failed')
    return rows

def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace']: p.mkdir(parents=True,exist_ok=True)
    settings={
      'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 0},
      'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision': 0}
    }
    (TMP/'project/desktop-backend/settings.json').write_text(json.dumps(settings,indent=2))
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    # centrald6e2 composes the live profile default model into desktop sessions;
    # the unmodified shipped default is deepseek-official. Route this isolated
    # validation profile to the explicit NVIDIA NIM test provider instead, with
    # no credentials persisted to disk.
    (TMP/'project/cordis.patch.yml').write_text('''- id: llm-pi-ai
  config:
    providers:
      nvidia:
        displayName: NVIDIA NIM
        apiKeyEnv: NVIDIA_NIM_API_KEY
        api: openai-completions
        baseURL: https://integrate.api.nvidia.com/v1
        models:
          - id: nvidia/nemotron-3.5-bolt-e4b
            name: Nemotron 3.5 Bolt E4B
            input: [text]
- id: agent-default-model
  config:
    provider: nvidia
    model: nvidia/nemotron-3.5-bolt-e4b
''')

def read_session_texts():
    root=TMP/'project/desktop-backend/sessions'
    texts=[]
    if not root.exists(): return texts
    for p in sorted(root.rglob('*')):
        if not p.is_file() or p.stat().st_size >= 5_000_000: continue
        try:
            if p.suffix == '.zstd':
                r=subprocess.run(['zstd','-dc',str(p)],text=True,capture_output=True,timeout=3)
                text=r.stdout
                if not text: continue
            else:
                text=p.read_text(errors='replace')
        except Exception: continue
        if text: texts.append((str(p.relative_to(root)),text))
    return texts

def scan_events():
    events=[]; raw_files=[]
    for rel,text in read_session_texts():
        raw_files.append({'path':rel,'bytes':len(text)})
        for line in text.splitlines():
            if not line.startswith('{'): continue
            try: ev=json.loads(line)
            except Exception: continue
            events.append(ev)
    return events,raw_files

def event_summary():
    events,files=scan_events()
    s={'files':files,'total_events':len(events),'type_counts':{},'turn_start':0,'turn_end_reasons':[],'primary_inserted':False,'queued_inserted':False,'queued_removed':False,'queued_user_message':False,'assistant_interrupted':False,'turn1_end_before_queue_insert':None,'first_turn_end_seq':None,'queue_insert_seq':None,'queue_remove_seq':None,'turn2_start':False}
    for ev in events:
        typ=ev.get('type'); data=ev.get('data') or {}; text=json.dumps(ev)
        s['type_counts'][typ]=s['type_counts'].get(typ,0)+1
        if typ=='turn/start':
            s['turn_start']+=1
            if data.get('turn')==2: s['turn2_start']=True
        if typ=='turn/end':
            reason=data.get('reason'); s['turn_end_reasons'].append(reason)
            if data.get('turn')==1 and s['first_turn_end_seq'] is None: s['first_turn_end_seq']=ev.get('seq')
        if typ=='assistant/message' and data.get('interrupted') is True: s['assistant_interrupted']=True
        if typ=='agent/inbox/spliced':
            inserted=data.get('inserted') or []
            if any('ESCAPETEST PRIMARY' in json.dumps(item) for item in inserted):
                s['primary_inserted']=True
            if any('ESCAPETEST QUEUED' in json.dumps(item) for item in inserted):
                s['queued_inserted']=True; s['queue_insert_seq']=ev.get('seq'); s['queue_insert_time']=ev.get('time')
            if data.get('removedCount') and s.get('queue_insert_seq') is not None and ev.get('seq')>s['queue_insert_seq']:
                # In this narrow two-prompt run the only later ordinary next-turn removal is the queued prompt.
                if data.get('target')=='next-turn':
                    s['queued_removed']=True; s.setdefault('queue_remove_seq',ev.get('seq'))
        if typ=='user/message' and 'ESCAPETEST QUEUED' in text: s['queued_user_message']=True
    if s.get('queue_insert_seq') is not None and s.get('first_turn_end_seq') is not None:
        s['turn1_end_before_queue_insert']=s['first_turn_end_seq'] < s['queue_insert_seq']
    return s

def wait_event(predicate, timeout, label):
    end=time.time()+timeout
    while time.time()<end:
        s=event_summary()
        if predicate(s): log('wait_event_satisfied',label=label,summary=s); return s
        time.sleep(.15)
    s=event_summary(); log('wait_event_timeout',label=label,summary=s); return s

def collect_session_evidence():
    combined=[]; files=[]
    for rel,text in read_session_texts():
        if 'ESCAPETEST' in text or 'turn/end' in text or 'agent/inbox/spliced' in text:
            files.append({'path':rel,'chars':len(text)})
            combined.append('--- '+rel+'\n'+text[:200000])
    (ART/'session-events-excerpt.txt').write_text('\n'.join(combined))
    analysis=event_summary(); analysis['collected_files']=files; analysis['collected_at']=utc()
    (ART/'session-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
    log('session_analysis',**{k:v for k,v in analysis.items() if k!='files'})
    return analysis

def main():
    ACTIONS.write_text('')
    log('runtime_script_start',key_present=bool(os.environ.get('NVIDIA_NIM_API_KEY')))
    verification=verify_binary(); log('binary_verified',built_at=verification['manifest_built_at'])
    # Atomic mkdir acquisition. Never delete another lane's lock.
    deadline=time.time()+20*60; acquired=False
    while time.time()<deadline:
        try:
            LOCK.mkdir(); acquired=True; break
        except FileExistsError:
            time.sleep(0.005)
    if not acquired:
        log('lock_timeout'); return 4
    owner=f'lane=double-escape-cancel-residual\npid={os.getpid()}\nacquired_at={utc()}\n'
    (LOCK/'owner').write_text(owner)
    log('lock_acquired',pid=os.getpid())
    pid=None; code=0
    try:
        seed()
        env=os.environ.copy()
        env.update({
          'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),
          'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
          'DSH_HOME':str(TMP/'dshhome'),
          'HOME':str(TMP/'userhome'),
          'DSH_TELEMETRY_DISABLED':'1',
          'DSH_TRACE_STOP':'1',
        })
        launch_utc=utc(); log('launch',binary=str(BIN),launch_utc=launch_utc)
        out=(ART/'gpui-stdout.log').open('wb'); err=(ART/'gpui-stderr.log').open('wb')
        proc=subprocess.Popen([str(BIN)],stdout=out,stderr=err,env=env,cwd=str(TMP/'workspace'),start_new_session=True)
        pid=proc.pid; (ART/'gpui.pid').write_text(str(pid)); log('launched',pid=pid)
        ready=False; end=time.time()+90
        while time.time()<end:
            txt=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        log('backend_ready_wait',ready=ready,returncode=proc.poll())
        if not ready: raise RuntimeError('backend did not become ready')
        time.sleep(2)
        require_lock('initial GUI driving')
        try: gui('activate',pid)
        except Exception as e: log('activate_error',error=str(e))
        time.sleep(.8)
        shot(pid,'01-initial')
        clickrel(pid,.55,.48,'hero-composer-focus'); time.sleep(.15)
        type_text(P1,'primary'); time.sleep(.1); enter('primary-submit')
        first=wait_event(lambda s:s['turn_start']>=1,8.0,'first-turn-started')
        streaming_visible=False; stream_probe={}
        for attempt in range(24):
            streamshot=shot(pid,'02-live-stream-before-escape')
            stream_probe=transcript_dark_count(streamshot)
            log('streaming_visibility_probe',attempt=attempt,threshold=30,**stream_probe)
            if stream_probe.get('count',0) >= 30:
                streaming_visible=True
                break
            time.sleep(.5)
        pre_escape=event_summary(); pre_escape['streaming_visible_pixels']=stream_probe; pre_escape['streaming_visible']=streaming_visible
        log('pre_escape_summary',summary={k:v for k,v in pre_escape.items() if k!='files'})
        require_lock('quick double Escape probe')
        escape('quick-first')
        time.sleep(.14)
        escape('quick-second-inside-500ms')
        time.sleep(1.4)
        shot(pid,'03-after-quick-double-escape')
        quick=event_summary(); log('quick_double_escape_summary',summary={k:v for k,v in quick.items() if k!='files'})
        if not quick['turn_end_reasons']:
            # Oracle timing/generation semantics: the expired second press becomes a fresh
            # first press, so a third press inside its new interval is the cancelling pair.
            escape('expiry-first')
            time.sleep(.72)
            escape('expiry-second-after-default-500ms')
            time.sleep(.16)
            escape('expiry-third-within-new-interval')
            time.sleep(1.2)
            shot(pid,'04-after-expiry-generation-probe')
            expiry=event_summary(); log('expiry_generation_summary',summary={k:v for k,v in expiry.items() if k!='files'})
        else:
            log('expiry_probe_skipped_turn_already_ended')
            expiry=quick
        if not expiry['turn_end_reasons']:
            # Oracle reset semantics: pointerdown between presses invalidates the armed press.
            escape('pointer-reset-first')
            time.sleep(.12)
            clickrel(pid,.55,.74,'pointerdown-inside-composer-between-presses')
            time.sleep(.12)
            escape('pointer-reset-second-after-click')
            time.sleep(.9)
            shot(pid,'05-after-pointer-reset-probe')
            pointer=event_summary(); log('pointer_reset_summary',summary={k:v for k,v in pointer.items() if k!='files'})
        else:
            log('pointer_probe_skipped_turn_already_ended')
        time.sleep(.8); finalshot=shot(pid,'06-final')
        analysis=collect_session_evidence()
        analysis['runtime_probe']='quick-double-escape then expiry/generation then pointer reset, each skipped after turn end'
        (ART/'session-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
        log('runtime_done')
    except Exception as e:
        code=2; log('runtime_exception',error=repr(e))
    finally:
        if pid is not None: kill_tree(pid)
        try: collect_session_evidence()
        except Exception as e: log('collect_error',error=repr(e))
        if owns_lock():
            log('lock_release',pid=os.getpid())
            try: (LOCK/'owner').unlink()
            except FileNotFoundError: pass
            try: LOCK.rmdir()
            except OSError as e: log('lock_release_error',error=str(e))
        else:
            log('lock_release_skipped_not_owner',pid=os.getpid())
        try: shutil.rmtree(TMP)
        except Exception as e: log('tmp_cleanup_error',error=repr(e))
    return code
if __name__=='__main__': sys.exit(main())
