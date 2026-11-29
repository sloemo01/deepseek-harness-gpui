#!/usr/bin/env python3
"""Serialized live double-Escape runtime probe for exact fleet50 binaries."""
import datetime, hashlib, json, os, pathlib, shutil, signal, struct, subprocess, sys, time, zlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/double-escape-cancel-residual')
TMP=pathlib.Path('/tmp/dsh51-double-escape-cancel-residual')
LOCK=pathlib.Path('/tmp/dsh51-runtime-lock')
GUI=ART/'macgui.py'
BIN=pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh-gpui')
DSH=pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json')
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ACTIONS=ART/'runtime-actions.jsonl'
PROMPT='ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 1000 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY CONTINUE UNTIL 1000 DO NOT USE TOOLS'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def gui(*args,timeout=20):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=timeout)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
_metrics_cache=(0,0,0,0)
def metrics(pid):
    global _metrics_cache
    raw=gui('metrics',pid).strip().strip('(){}')
    try:
        got=tuple(int(float(x.strip())) for x in raw.split(','))
    except Exception:
        got=(0,0,0,0)
    if got != (0,0,0,0) and got[2] and got[3]:
        _metrics_cache=got
    return got if got != (0,0,0,0) and got[2] and got[3] else _metrics_cache
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def clickrel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def clickxy(x,y,label):
    log('click',label=label,x=x,y=y,source='detected-blue-stop'); gui('click',x,y)
def type_text(text,label): log('type',label=label,text=text); gui('type',text,timeout=30)
def enter(label): gui('key',36); log('enter',label=label)
def escape(label):
    log('escape_before',label=label); gui('key',53); log('escape_after',label=label)

def shot(pid,name):
    x,y,w,h=metrics(pid); raw=ART/(name+'.png')
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
    else: gui('shotregion',raw,x,y,w,h)
    data=raw.read_bytes() if raw.exists() else b''
    log('screenshot',file=name+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid,screenshot_utc=utc())
    return raw

def png_rows(path):
    b=path.read_bytes(); pos=8; data=b''
    while pos < len(b):
        n=struct.unpack('>I',b[pos:pos+4])[0]; typ=b[pos+4:pos+8]; d=b[pos+8:pos+8+n]; pos += 12+n
        if typ==b'IHDR': w,h,bit,ctype,comp,fil,inter=struct.unpack('>IIBBBBB',d)
        elif typ==b'IDAT': data += d
        elif typ==b'IEND': break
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
    try: w,h,rows=png_rows(path)
    except Exception as e: return {'error':repr(e)}
    x0=int(w*.65); y0=int(h*.70); mask=set()
    for y in range(y0,h):
        row,ch=rows[y]
        for x in range(x0,w):
            r,g,b=row[x*ch:x*ch+3]
            if b>185 and g>85 and r<125 and b>r+75 and g>r+15: mask.add((x,y))
    comps=[]
    while mask:
        seed=mask.pop(); stack=[seed]; pts=[seed]
        while stack:
            x,y=stack.pop()
            for q in ((x+1,y),(x-1,y),(x,y+1),(x,y-1)):
                if q in mask: mask.remove(q); stack.append(q); pts.append(q)
        xs=[p[0] for p in pts]; ys=[p[1] for p in pts]
        comps.append({'count':len(pts),'bbox':[min(xs),min(ys),max(xs),max(ys)],'center':[sum(xs)/len(xs),sum(ys)/len(ys)]})
    comps.sort(key=lambda c:c['count'],reverse=True)
    circular=[]
    for c in comps:
        bw=c['bbox'][2]-c['bbox'][0]+1; bh=c['bbox'][3]-c['bbox'][1]+1
        if 15<=bw<=55 and 15<=bh<=55 and .65<=bw/bh<=1.45 and c['count']>=100: circular.append(c)
    return {'width':w,'height':h,'components':comps[:8],'circular':circular[:4]}

def descendants(root):
    rows=[]
    for line in subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines():
        try: rows.append(tuple(map(int,line.split()[:2])))
        except Exception: pass
    children={}
    for pid,ppid in rows: children.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        pid=stack.pop()
        for child in children.get(pid,[]): out.append(child); stack.append(child)
    return out
def kill_tree(pid):
    ids=descendants(pid)+[pid]; log('kill_tree',pids=ids)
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
        entries=manifest.get('binaries') or manifest.get('files') or {}
        rows[name]={'path':str(path),'sha256':actual,'size':st.st_size,'mtime_epoch':st.st_mtime,'mtime_utc':datetime.datetime.fromtimestamp(st.st_mtime,datetime.UTC).isoformat().replace('+00:00','Z'),'manifest':entries.get(name)}
        rows[name]['sha256_matches']=actual==entries[name]['sha256']
        rows[name]['size_matches']=st.st_size==entries[name]['size']
    rows['manifest_candidate_commit']=manifest.get('candidate_commit')
    rows['manifest_built_at']=manifest.get('built_at')
    rows['exact_commit_matches']=manifest.get('candidate_commit')==COMMIT
    rows['verified_at']=utc()
    (ART/'binary-verification.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
    shutil.copy2(MANIFEST, ART/'build-manifest-copy.json')
    if not (rows['exact_commit_matches'] and all(rows[n]['sha256_matches'] and rows[n]['size_matches'] for n in ('dsh','dsh-gpui'))): raise RuntimeError('binary freshness verification failed')
    return rows

def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace']: p.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',TMP/'project/desktop-backend/settings.json')
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    shutil.copy2(ART/'isolated-cordis.patch.yml.copy',TMP/'project/cordis.patch.yml')

def read_session_texts():
    root=TMP/'project/desktop-backend/sessions'; texts=[]
    if not root.exists(): return texts
    for p in sorted(root.rglob('*')):
        if not p.is_file() or p.stat().st_size >= 5_000_000: continue
        try:
            if p.suffix=='.zstd':
                r=subprocess.run(['zstd','-dc',str(p)],text=True,capture_output=True,timeout=3); text=r.stdout
                if not text: continue
            else: text=p.read_text(errors='replace')
        except Exception: continue
        if text: texts.append((str(p.relative_to(root)),text))
    return texts

def event_summary():
    s={'files':[],'turn_start':0,'turn_end_reasons':[],'primary_prompt_events':0,'assistant_interrupted':False}
    events=[]
    for rel,text in read_session_texts():
        s['files'].append({'path':rel,'chars':len(text)})
        for line in text.splitlines():
            if not line.startswith('{'): continue
            try: ev=json.loads(line)
            except Exception: continue
            events.append(ev)
    for ev in events:
        typ=ev.get('type'); data=ev.get('data') or {}; text=json.dumps(ev)
        if typ=='turn/start': s['turn_start']+=1
        if typ=='turn/end': s['turn_end_reasons'].append({'turn':data.get('turn'),'reason':data.get('reason'),'seq':ev.get('seq'),'time':ev.get('time')})
        if typ=='assistant/message' and data.get('interrupted') is True: s['assistant_interrupted']=True
        if 'ESCAPETEST PRIMARY' in text: s['primary_prompt_events']+=1
    return s

def mock_counts():
    p=ART/'mock-server.log'
    text=p.read_text(errors='replace') if p.exists() else ''
    return {'request_start':text.count('request start'),'client_closed':text.count('client closed'),'request_complete':text.count('request complete'),'lines':text.splitlines()[-20:]}

def user_cancel_count(summary):
    count=0
    for row in summary.get('turn_end_reasons',[]):
        reason=row.get('reason')
        if isinstance(reason,dict) and reason.get('kind') in ('aborted','cancelled','interrupted'):
            count+=1
    if summary.get('assistant_interrupted'):
        count+=1
    return count

def wait_for(predicate,timeout,label):
    end=time.time()+timeout
    while time.time()<end:
        s=event_summary(); m=mock_counts()
        if predicate(s,m):
            log('wait_satisfied',label=label,event_summary=s,mock_counts={k:v for k,v in m.items() if k!='lines'}); return s,m,True
        time.sleep(.15)
    s=event_summary(); m=mock_counts(); log('wait_timeout',label=label,event_summary=s,mock_counts={k:v for k,v in m.items() if k!='lines'}); return s,m,False

def collect_session_evidence():
    combined=[]; files=[]
    for rel,text in read_session_texts():
        if 'ESCAPETEST' in text or 'turn/end' in text or 'turn/start' in text:
            files.append({'path':rel,'chars':len(text)}); combined.append('--- '+rel+'\n'+text[:120000])
    (ART/'session-events-excerpt.txt').write_text('\n'.join(combined))
    analysis=event_summary(); analysis['mock_counts']=mock_counts(); analysis['collected_files']=files; analysis['collected_at']=utc()
    (ART/'session-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
    return analysis

def main():
    ACTIONS.write_text(''); log('runtime_script_start')
    verification=verify_binary(); log('binary_verified',built_at=verification['manifest_built_at'])
    deadline=time.time()+10*60; acquired=False; owners=[]
    while time.time()<deadline:
        try: LOCK.mkdir(); acquired=True; break
        except FileExistsError:
            try: owner=(LOCK/'owner').read_text().strip().replace('\n',' ')
            except Exception: owner='owner unreadable'
            if not owners or owners[-1]!=owner: owners.append(owner); log('lock_busy',owner=owner)
            time.sleep(1.0)
    (ART/'lock-observations.json').write_text(json.dumps(owners,indent=2))
    if not acquired: log('lock_timeout'); return 4
    owner=f'lane=double-escape-cancel-residual\npid={os.getpid()}\nacquired_at={utc()}\n'
    (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid()))
    log('lock_acquired',pid=os.getpid())
    pid=None; code=0; mock_proc=None
    try:
        seed()
        try: (ART/'mock-server.log').unlink()
        except FileNotFoundError: pass
        mock_proc=subprocess.Popen(['python3',str(ART/'mock-openai-server.py'),str(ART/'mock-server.log')],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
        log('mock_launch',pid=mock_proc.pid,port=49551); time.sleep(.25)
        env=os.environ.copy(); env.update({'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_HOME':str(TMP/'dshhome'),'HOME':str(TMP/'userhome'),'DSH_TELEMETRY_DISABLED':'1','MOCK_STREAM_API_KEY':'mock-key'})
        log('provider_env_presence',nvidia_nim_api_key=bool(env.get('NVIDIA_NIM_API_KEY')),deepseek_api_key=bool(env.get('DEEPSEEK_API_KEY')))
        launch_utc=utc(); log('launch',binary=str(BIN),launch_utc=launch_utc)
        out=(ART/'gpui-stdout.log').open('wb'); err=(ART/'gpui-stderr.log').open('wb')
        proc=subprocess.Popen([str(BIN)],stdout=out,stderr=err,env=env,cwd=str(TMP/'workspace'),start_new_session=True)
        pid=proc.pid; (ART/'gpui.pid').write_text(str(pid)); log('launched',pid=pid,launched_at=utc())
        ready=False; end=time.time()+90
        while time.time()<end:
            txt=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        log('backend_ready_wait',ready=ready,returncode=proc.poll())
        if not ready: raise RuntimeError('backend did not become ready')
        time.sleep(2); require_lock('initial GUI driving')
        try: gui('activate',pid)
        except Exception as e: log('activate_error',error=str(e))
        time.sleep(.8); shot(pid,'01-initial')
        clickrel(pid,.55,.48,'hero-composer-focus'); time.sleep(.15); type_text(PROMPT,'primary'); time.sleep(.1); enter('primary-submit')
        s,m,started=wait_for(lambda s,m:s['turn_start']>=1,4,'primary-stream-started')
        if not started: raise RuntimeError('primary stream did not start')
        time.sleep(2.2); shot(pid,'02-live-stream-before-escape')
        pre=event_summary(); premock=mock_counts(); log('before_double_escape',event_summary=pre,mock_counts={k:v for k,v in premock.items() if k!='lines'})
        require_lock('double escape probe')
        escape('first-escape'); time.sleep(.12); escape('second-escape-within-500ms')
        time.sleep(3.5); shot(pid,'03-after-double-escape')
        afteresc=event_summary(); aftermock=mock_counts(); log('after_double_escape',event_summary=afteresc,mock_counts={k:v for k,v in aftermock.items() if k!='lines'})
        escape_cancelled=(user_cancel_count(afteresc)>user_cancel_count(pre) or aftermock['client_closed']>premock['client_closed'])
        # Control: use the visible Stop button so a negative Escape result cannot be explained
        # by an uncancellable mock/provider path. This is evidence only; the lane verdict remains double-Escape.
        detect=saturated_blue_components(ART/'02-live-stream-before-escape.png'); log('blue_detection_before_control_stop',**detect)
        chosen=(detect.get('circular') or detect.get('components') or [None])[0]
        if chosen:
            x0,y0,w,h=metrics(pid); clickxy(round(x0+chosen['center'][0]),round(y0+chosen['center'][1]),'control-visible-stop')
        else:
            clickrel(pid,.858,.939,'control-visible-stop-fallback')
        s,m,control=wait_for(lambda s,m:user_cancel_count(s)>user_cancel_count(afteresc) or m['client_closed']>aftermock['client_closed'],6,'control-stop-cancelled')
        time.sleep(1.0); shot(pid,'04-after-control-stop')
        final=collect_session_evidence()
        verdict={
          'escape_cancelled':escape_cancelled,
          'control_stop_cancelled':control,
          'expected_oracle_escape_cancelled':True,
          'runtime_matches_oracle':escape_cancelled,
          'turn_end_reasons':final['turn_end_reasons'],
          'assistant_interrupted':final['assistant_interrupted'],
          'mock_counts':final['mock_counts'],
          'interpretation':'double Escape did not cancel the live stream' if not escape_cancelled else 'double Escape cancellation fired',
          'generated_at':utc(),
        }
        (ART/'runtime-verdict.json').write_text(json.dumps(verdict,indent=2,sort_keys=True))
        log('runtime_verdict',**{k:v for k,v in verdict.items() if k not in ('mock_counts','turn_end_reasons')})
        log('runtime_done')
    except Exception as e:
        code=2; log('runtime_exception',error=repr(e))
    finally:
        if pid is not None: kill_tree(pid)
        if mock_proc is not None and mock_proc.poll() is None:
            try: os.killpg(mock_proc.pid,signal.SIGTERM)
            except (ProcessLookupError,PermissionError,OSError): pass
        try: collect_session_evidence()
        except Exception as e: log('collect_error',error=repr(e))
        if owns_lock():
            log('lock_release',pid=os.getpid())
            for name in ['owner','pid']:
                try: (LOCK/name).unlink()
                except FileNotFoundError: pass
            try: LOCK.rmdir()
            except OSError as e: log('lock_release_error',error=str(e))
        else: log('lock_release_skipped_not_owner',pid=os.getpid())
        try: shutil.rmtree(TMP)
        except Exception as e: log('tmp_cleanup_error',error=repr(e))
    return code
if __name__=='__main__': sys.exit(main())
