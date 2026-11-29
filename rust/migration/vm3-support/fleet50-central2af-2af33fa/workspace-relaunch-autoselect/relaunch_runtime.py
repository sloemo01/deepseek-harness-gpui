#!/usr/bin/env python3
"""fleet50 workspace-relaunch-autoselect runtime driver.

Launches only the manifest-verified fleet50 dsh-gpui binary, in an isolated
lane-owned profile. The first run creates/submits a unique prompt; the second
run reuses the same profile and captures whether selection and transcript
hydration are visible without any click. Mutable runtime state is removed.
"""
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import threading
import time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from socketserver import ThreadingMixIn

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-relaunch-autoselect')
TMP = pathlib.Path('/tmp/dsh50-workspace-relaunch-autoselect-runtime')
LOCK = pathlib.Path('/tmp/dsh50-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
BIN = pathlib.Path('/Users/devin/dsh-fleet50-runtime/dsh-gpui')
MACGUI = OUT / 'macgui.py'
FINDWIN = OUT / 'find-window.swift'
ACTIONS = OUT / 'logs/runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
PROMPT = 'fleet50 relaunch hydration probe alpha'
EXPECTED_COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')


def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def gui(*args, check=True):
    result = run(['python3', str(MACGUI), *map(str,args)])
    if check and result.returncode:
        raise RuntimeError(f'gui {args}: {result.stderr.strip()}')
    return result.stdout.strip()


def window_info(pid):
    found = run(['swift', str(FINDWIN), str(pid)], timeout=10)
    line = (found.stdout.strip().splitlines() or [''])[0]
    parts = line.split('|')
    return {'window_id': parts[0] if len(parts)>0 else '', 'raw': line}


def shot(name, pid=None):
    path = OUT / 'screenshots' / name
    path.parent.mkdir(parents=True, exist_ok=True)
    info = window_info(pid) if pid else {'window_id':'','raw':''}
    if info['window_id']:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+info['window_id'],str(path)], check=True)
    else:
        gui('shot', path)
    data = path.read_bytes()
    entry = {'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(), **info}
    log('screenshot', **entry)
    return entry

class ProviderState:
    def __init__(self):
        self.count = 0
        self.requests = []
        self.lock = threading.Lock()
STATE = ProviderState()

def sse_anthropic_text(text):
    events = [
      {'type':'message_start','message':{'id':'msg_fake','type':'message','role':'assistant','model':'fake','content':[],'usage':{'input_tokens':1,'output_tokens':1}}},
      {'type':'content_block_start','index':0,'content_block':{'type':'text','text':text}},
      {'type':'content_block_stop','index':0},
      {'type':'message_delta','delta':{'stop_reason':'end_turn'},'usage':{'input_tokens':0,'output_tokens':2}},
      {'type':'message_stop'},
    ]
    return ''.join('data: '+json.dumps(e,separators=(',',':'))+'\n\n' for e in events).encode()

def sse_openai_text(text):
    chunk = {'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'fake','choices':[{'index':0,'delta':{'role':'assistant','content':text},'finish_reason':None}]}
    done = {'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'fake','choices':[{'index':0,'delta':{},'finish_reason':'stop'}]}
    return (f'data: {json.dumps(chunk,separators=(",",":"))}\n\ndata: {json.dumps(done,separators=(",",":"))}\n\ndata: [DONE]\n\n').encode()

class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_POST(self):
        length = int(self.headers.get('content-length','0'))
        raw = self.rfile.read(length)
        try: body = json.loads(raw)
        except Exception: body = {'malformed': raw.decode('utf8','replace')[:500]}
        with STATE.lock:
            STATE.count += 1
            count = STATE.count
            compact = {'count': count, 'path': self.path, 'model': body.get('model'), 'stream': body.get('stream'), 'message_count': len(body.get('messages') or [])}
            STATE.requests.append(compact)
            reqout = OUT/'logs/fake-provider-requests.json'
            reqout.write_text(json.dumps({'count':STATE.count,'requests':STATE.requests}, indent=2))
        if self.path == '/v1/messages':
            payload = sse_anthropic_text('fleet50 fake provider visible reply')
            content_type = 'text/event-stream'
        elif self.path.endswith('/chat/completions'):
            payload = sse_openai_text('fleet50 fake provider visible reply')
            content_type = 'text/event-stream'
        else:
            self.send_response(404); self.end_headers(); return
        self.send_response(200)
        self.send_header('content-type', content_type)
        self.send_header('cache-control','no-cache')
        self.send_header('content-length', str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

class Server(ThreadingMixIn, HTTPServer): daemon_threads=True


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    expected = manifest['binaries']['dsh-gpui']
    data = BIN.read_bytes()
    st = BIN.stat()
    expected_mtime_epoch = datetime.fromisoformat(expected['mtime'].replace('Z','+00:00')).timestamp()
    actual = {'sha256':hashlib.sha256(data).hexdigest(),'size':len(data),'mtime_epoch':st.st_mtime}
    mtime_ok = abs(actual['mtime_epoch'] - expected_mtime_epoch) < 0.01
    actual['mtime_matches_manifest'] = mtime_ok
    ok = manifest.get('candidate_commit') == EXPECTED_COMMIT and actual['sha256'] == expected['sha256'] and actual['size'] == expected['size'] and mtime_ok
    return manifest, actual, ok


def prepare():
    shutil.rmtree(TMP, ignore_errors=True)
    for p in [TMP/'home', TMP/'os-home', TMP/'instance', TMP/'project', TMP/'runtime', TMP/'workspace', TMP/'user-data']:
        p.mkdir(parents=True, exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet50-relaunch-runtime-probe","private":true,"dependencies":{}}\n')
    # Settings seed suppresses first-run notices/model onboarding when the legacy-compatible
    # backend settings reader honors it. It is small, inspectable lane-owned input only.
    seed = {
      'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 1},
      'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},
      'ui-settings-account': {'value': {'version':1,'step':'welcome','purpose':None,'process':None,'completion':None,'usage':{'transcriptView':'compact','performanceUsage':'compact'},'developerTools':False}, 'revision': 0},
      'ui-settings': {'value': {'enabled': True}, 'revision': 0},
      'locale': {'value': {'preference': None}, 'revision': 0},
      'ui-theme': {'value': {'preference':'system','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''}, 'revision': 0},
      'llm': {'value': {'providers': {}}, 'revision': 0},
    }
    settings = TMP/'project/desktop-backend/settings.json'
    settings.parent.mkdir(parents=True, exist_ok=True)
    settings.write_text(json.dumps(seed, indent=2))


def env_for(port):
    env = os.environ.copy()
    env.pop('DSH_DESKTOP_RUNTIME_DIR', None)
    env.update({
      'HOME': str(TMP/'os-home'),
      'DSH_HOME': str(TMP/'home'),
      'DSH_DESKTOP_INSTANCE_DIR': str(TMP/'instance'),
      'DSH_DESKTOP_PROJECT_DIR': str(TMP/'project'),
      'DSH_DESKTOP_USER_DATA_DIR': str(TMP/'user-data'),
      'DSH_RUNTIME_DIR': str(TMP/'runtime'),
      'DEEPSEEK_BASE_URL': f'http://127.0.0.1:{port}',
      'DEEPSEEK_API_KEY': 'runtime-probe',
    })
    return env


def launch(round_name, port):
    stdout_path = OUT/f'logs/dsh-gpui-{round_name}.stdout.log'
    stderr_path = OUT/f'logs/dsh-gpui-{round_name}.stderr.log'
    stdout = stdout_path.open('wb'); stderr = stderr_path.open('wb')
    started = utc()
    proc = subprocess.Popen([str(BIN)], cwd=str(TMP/'workspace'), env=env_for(port), stdout=stdout, stderr=stderr, start_new_session=True)
    log('launch', round=round_name, pid=proc.pid, utc=started, binary=str(BIN), cwd=str(TMP/'workspace'))
    return proc, stdout, stderr, stderr_path, started


def wait_ready(proc, stderr_path, timeout=50):
    deadline = time.time()+timeout
    while time.time()<deadline:
        text = stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
        if 'backend Ready' in text:
            return True, utc()
        if proc.poll() is not None:
            return False, utc()
        time.sleep(.2)
    return False, utc()


def read_selection():
    path = TMP/'instance/client-local-storage.json'
    if not path.exists(): return {'exists':False}
    try:
        raw = json.loads(path.read_text())
        current = raw.get('dsh.sessions.current')
        parsed = json.loads(current) if isinstance(current,str) else current
        return {'exists':True,'raw':raw,'parsed':parsed,'path':str(path)}
    except Exception as e:
        return {'exists':True,'parse_error':str(e),'text':path.read_text(errors='replace')[:2000], 'path':str(path)}


def inspect_session_logs(round_name):
    """Summarize lane-owned session logs without copying payload caches.

    Session logs in this probe are a few KiB because the provider is fake. Keep
    only ids, sizes, event types, and whether the unique lane prompt is present.
    """
    root = TMP/'project/desktop-backend/sessions'
    catalog = []
    if root.exists():
        for path in sorted(root.rglob('session.v4.jsonl.zstd')):
            entry = {
                'session_id': path.parent.name,
                'path': str(path.relative_to(root)),
                'compressed_size': path.stat().st_size,
            }
            try:
                decoded = subprocess.run(['zstd','-dc',str(path)], text=True, capture_output=True, timeout=5)
                entry['decode_exit'] = decoded.returncode
                lines = decoded.stdout.splitlines()
                entry['line_count'] = len(lines)
                entry['prompt_present'] = PROMPT in decoded.stdout
                types=[]; snippets=[]
                for line in lines[:80]:
                    try:
                        obj=json.loads(line)
                        typ=obj.get('type') or obj.get('eventType') or obj.get('event_type')
                        if typ and typ not in types: types.append(typ)
                        if PROMPT in line: snippets.append(line[:500])
                    except Exception:
                        pass
                    if len(snippets)>=2: break
                entry['event_types_first80']=types[:30]
                entry['prompt_line_excerpts']=snippets
                entry['decoded_bytes']=len(decoded.stdout.encode())
            except Exception as exc:
                entry['decode_error']=str(exc)
            catalog.append(entry)
    catalog.sort(key=lambda item:item['path'])
    (OUT/f'logs/{round_name}-session-catalog.json').write_text(json.dumps({'round':round_name,'captured_at':utc(),'sessions':catalog}, indent=2, sort_keys=True))
    return catalog


def compact_state(round_name):
    state = {'round':round_name,'captured_at':utc(),'selection':read_selection(),'files':[],'session_catalog':inspect_session_logs(round_name)}
    root = TMP/'project/desktop-backend'
    if root.exists():
        for p in sorted(root.rglob('*')):
            if p.is_file():
                try: size=p.stat().st_size
                except Exception: size=-1
                # Do not copy payload content into the state summary; path+size
                # is enough, with small session-log facts in session_catalog.
                state['files'].append({'path':str(p.relative_to(root)),'size':size})
    # Copy only tiny selection/workspace metadata, never session payloads or caches.
    sel = TMP/'instance/client-local-storage.json'
    if sel.exists() and sel.stat().st_size < 20000:
        shutil.copy2(sel, OUT/f'logs/{round_name}-client-local-storage.json')
    (OUT/f'logs/{round_name}-state-summary.json').write_text(json.dumps(state, indent=2, sort_keys=True))
    return state


def stop_gui(proc, round_name):
    try:
        gui('activate', proc.pid, check=False)
        gui('key', 12, 'command down', check=False)  # Cmd-Q
        log('quit_requested', round=round_name, pid=proc.pid)
    except Exception as e:
        log('quit_request_error', round=round_name, error=str(e))
    deadline=time.time()+8
    while time.time()<deadline and proc.poll() is None:
        time.sleep(.3)
    if proc.poll() is None:
        try: os.killpg(proc.pid, signal.SIGTERM)
        except Exception: pass
        time.sleep(1)
    if proc.poll() is None:
        try: os.killpg(proc.pid, signal.SIGKILL)
        except Exception: pass
    log('process_finished', round=round_name, exit=proc.poll())


def acquire_lock(wait_seconds=1800):
    deadline=time.time()+wait_seconds
    last_log=0.0
    while time.time()<deadline:
        try:
            LOCK.mkdir()
            (LOCK/'owner').write_text(f'lane=workspace-relaunch-autoselect\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired', pid=os.getpid())
            return True
        except FileExistsError:
            now=time.time()
            if now-last_log >= 10:
                owner=''
                try: owner=(LOCK/'owner').read_text(errors='replace').replace('\n','; ')
                except Exception: pass
                log('runtime_lock_wait', owner=owner)
                last_log=now
            time.sleep(.001)
    return False


def release_lock():
    try: (LOCK/'owner').unlink()
    except Exception: pass
    try: LOCK.rmdir(); log('runtime_lock_released')
    except Exception as e: log('runtime_lock_release_error', error=str(e))


def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    for sub in ['screenshots','logs']:
        (OUT/sub).mkdir(parents=True, exist_ok=True)
    manifest, actual, verified = verify_binary()
    (OUT/'logs/build-manifest-copy.json').write_text(json.dumps(manifest,indent=2,sort_keys=True))
    (OUT/'logs/binary-verification.txt').write_text(json.dumps({'checked_at':utc(),'expected':manifest['binaries']['dsh-gpui'],'actual':actual,'verified':verified},indent=2,sort_keys=True)+'\n')
    summary={'central_commit':manifest.get('central_commit'),'candidate_commit':manifest.get('candidate_commit'),'binary_built_at':manifest.get('built_at'),'binary':str(BIN),'binary_verification':{'expected':manifest['binaries']['dsh-gpui'],'actual':actual,'verified':verified},'prompt':PROMPT}
    log('binary_verification', verified=verified, actual=actual, expected=manifest['binaries']['dsh-gpui'])
    if not verified:
        summary['status']='blocked-binary-verification'
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); return 2
    if not acquire_lock():
        summary['status']='blocked-runtime-lock-timeout'
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); return 3
    server = Server(('127.0.0.1',0), Handler)
    port = server.server_port
    thread = threading.Thread(target=server.serve_forever, daemon=True); thread.start()
    summary['fake_provider_port']=port
    processes=[]
    try:
        prepare()
        # Round 1: create a real workspace-backed session, submit unique text, persist selection.
        p1,out1,err1,stderr1,launched1 = launch('round1',port); processes.append(p1)
        summary['round1_launched_at']=launched1
        ready1,ready_at1 = wait_ready(p1,stderr1)
        summary['round1_backend_ready']=ready1; summary['round1_backend_ready_at']=ready_at1
        log('backend_ready',round='round1',ready=ready1,exit=p1.poll())
        shots=[]
        shots.append(shot('01-round1-ready.png',p1.pid))
        if ready1:
            try:
                gui('activate',p1.pid)
                metrics = gui('metrics',p1.pid)
                vals = tuple(int(float(v.strip().strip('()'))) for v in metrics.strip().strip('()').split(','))
                x,y,w,h = vals
                log('window_metrics',round='round1',x=x,y=y,w=w,h=h)
                cx=x+w//2; cy=int(y+h*0.51)
                gui('click',cx,cy)
                time.sleep(.35)
                gui('type',PROMPT)
                log('typed_prompt',round='round1',x=cx,y=cy)
                time.sleep(.4)
                shots.append(shot('02a-round1-after-type.png',p1.pid))
                gui('key',36)
                log('submit_key',round='round1')
                time.sleep(6)
            except Exception as e:
                summary['round1_drive_error']=str(e); log('drive_error',round='round1',error=str(e))
        shots.append(shot('02-round1-after-submit.png',p1.pid))
        summary['round1_selection_before_quit']=read_selection()
        compact_state('round1-before-quit')
        stop_gui(p1,'round1')
        try: out1.close(); err1.close()
        except Exception: pass
        summary['round1_exit']=p1.poll()
        summary['round1_state']=compact_state('round1-after-quit')

        # The 2af33fae candidate is expected not to write dsh.sessions.current.
        # Seed the oracle-compatible persisted selection after measuring that
        # natural round-1 absence. This isolates the read/restore half: if the
        # candidate honors the oracle schema, round 2 must reopen this exact
        # nonblank session rather than manufacturing another blank.
        round1_entries = summary['round1_state'].get('session_catalog', [])
        round1_session_id = next((x.get('session_id') for x in round1_entries if x.get('prompt_present')), None) or (round1_entries[0].get('session_id') if round1_entries else None)
        if round1_session_id:
            selection_path = TMP/'instance/client-local-storage.json'
            selection_path.parent.mkdir(parents=True, exist_ok=True)
            selection_payload = json.dumps({'sessionId': round1_session_id}, separators=(',',':'))
            selection_path.write_text(json.dumps({'dsh.sessions.current': selection_payload}, indent=2))
            summary['round2_seeded_selection']={'path':str(selection_path),'sessionId':round1_session_id,'raw':{'dsh.sessions.current':selection_payload},'reason':'candidate natively wrote no selection in round1; seed isolates whether startup reads oracle-compatible persistence'}
            shutil.copy2(selection_path, OUT/'logs/round2-seeded-client-local-storage.json')
            log('seeded_round2_selection', session_id=round1_session_id, path=str(selection_path))

        # Round 2: same instance/project/home; no input at all. Capture visible startup hydration.
        p2,out2,err2,stderr2,launched2 = launch('round2',port); processes.append(p2)
        summary['round2_launched_at']=launched2
        ready2,ready_at2 = wait_ready(p2,stderr2)
        summary['round2_backend_ready']=ready2; summary['round2_backend_ready_at']=ready_at2
        log('backend_ready',round='round2',ready=ready2,exit=p2.poll())
        # Capture the first ready frame and later hydration frames without clicking.
        shots.append(shot('03-round2-at-backend-ready.png',p2.pid))
        time.sleep(1.0)
        shots.append(shot('04-round2-hydrated-early.png',p2.pid))
        time.sleep(5)
        shots.append(shot('05-round2-hydrated-settled.png',p2.pid))
        # Hydration control: automatic restoration evidence above remains
        # strictly no-click. If both the round-1 nonblank session and a round-2
        # blank exist, manually click the two workspace rows afterward so the
        # artifact separates auto-selection failure from transcript hydration.
        try:
            existing = summary.get('round2_state',{}).get('session_catalog',[])
        except Exception:
            existing = []
        # round2_state is not assigned until below; use the live filesystem for
        # the count because compact_state has not run yet.
        live_catalog = inspect_session_logs('round2-premanual-provisional')
        if ready2 and len(live_catalog) >= 2:
            try:
                gui('activate',p2.pid,check=False)
                metrics = gui('metrics',p2.pid)
                x,y,w,h = tuple(int(float(v.strip().strip('()'))) for v in metrics.strip().strip('()').split(','))
                # In the 1280x820 lane window the workspace header is near
                # y+247 and session row centers are near y+275/y+306.
                row_x = x + 110
                first_y = y + 275
                second_y = y + 306
                gui('click',row_x,first_y)
                log('manual_row_click',round='round2',row='first',x=row_x,y=first_y)
                time.sleep(1.8)
                shots.append(shot('06-round2-manual-first-row.png',p2.pid))
                gui('click',row_x,second_y)
                log('manual_row_click',round='round2',row='second',x=row_x,y=second_y)
                time.sleep(1.8)
                shots.append(shot('07-round2-manual-second-row-early.png',p2.pid))
                time.sleep(3.5)
                shots.append(shot('08-round2-manual-second-row-settled.png',p2.pid))
            except Exception as e:
                summary['round2_manual_drive_error']=str(e); log('manual_drive_error',round='round2',error=str(e))
        summary['round2_selection']=read_selection()
        summary['round2_state']=compact_state('round2-before-quit')
        stop_gui(p2,'round2')
        try: out2.close(); err2.close()
        except Exception: pass
        summary['round2_exit']=p2.poll()
        r1ids={x.get('session_id') for x in summary.get('round1_state',{}).get('session_catalog',[])}
        r2ids={x.get('session_id') for x in summary.get('round2_state',{}).get('session_catalog',[])}
        summary['session_id_comparison']={
            'round1_session_ids':sorted(x for x in r1ids if x),
            'round2_session_ids':sorted(x for x in r2ids if x),
            'round1_ids_still_present_round2':sorted(x for x in r1ids & r2ids if x),
            'new_ids_in_round2':sorted(x for x in r2ids - r1ids if x),
        }
        summary['screenshots']=shots
        summary['provider_requests']=STATE.requests
        summary['status']='runtime-complete'
    finally:
        for p in processes:
            if p.poll() is None:
                try: os.killpg(p.pid,signal.SIGKILL)
                except Exception: pass
        server.shutdown()
        shutil.rmtree(TMP, ignore_errors=True)
        summary['runtime_state_removed']=not TMP.exists()
        summary['finished_at']=utc()
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        log('finish', status=summary.get('status'), runtime_state_removed=summary['runtime_state_removed'])
        release_lock()
    print(json.dumps(summary,sort_keys=True))
    return 0

if __name__ == '__main__':
    raise SystemExit(main())
