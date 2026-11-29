#!/usr/bin/env python3
"""Runtime visual probe for fleet55 composer-icons-geometry-residual.

Uses only the manifest-described candidate binary. Mutable app/profile state lives in
/tmp/dsh55-composer-icons-geometry-runtime and is removed before exit. The shared
mkdir runtime lock is held for every launched app process and GUI interaction.
"""
import datetime
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from socketserver import ThreadingMixIn

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/composer-icons-geometry-residual')
TMP = pathlib.Path('/tmp/dsh55-composer-icons-geometry-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet55-runtime/build-manifest.json')
LOCK = pathlib.Path('/tmp/dsh55-runtime-lock')
GUI = ART / 'macgui.py'
ACTIONS = ART / 'logs/runtime-actions.jsonl'
COMMIT = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def sha(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

class ProviderState:
    def __init__(self):
        self.count = 0
        self.requests = []
        self.lock = threading.Lock()

PROVIDER = ProviderState()


def sse_openai_text(text):
    chunk = {'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'deepseek-chat','choices':[{'index':0,'delta':{'role':'assistant','content':text},'finish_reason':None}]}
    done = {'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'deepseek-chat','choices':[{'index':0,'delta':{},'finish_reason':'stop'}]}
    return (f'data: {json.dumps(chunk,separators=(",",":"))}\n\ndata: {json.dumps(done,separators=(",",":"))}\n\ndata: [DONE]\n\n').encode()


def sse_anthropic_text(text):
    events = [
      {'type':'message_start','message':{'id':'msg_fake','type':'message','role':'assistant','model':'fake','content':[],'usage':{'input_tokens':1,'output_tokens':1}}},
      {'type':'content_block_start','index':0,'content_block':{'type':'text','text':text}},
      {'type':'content_block_stop','index':0},
      {'type':'message_delta','delta':{'stop_reason':'end_turn'},'usage':{'input_tokens':0,'output_tokens':2}},
      {'type':'message_stop'},
    ]
    return ''.join('data: '+json.dumps(e,separators=(',',':'))+'\n\n' for e in events).encode()


class ProviderHandler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.rstrip('/').endswith('/models') or self.path.rstrip('/') == '/v1/models':
            payload = json.dumps({'object':'list','data':[{'id':'deepseek-chat','object':'model','owned_by':'deepseek'}]}).encode()
            self.send_response(200)
            self.send_header('content-type','application/json')
            self.send_header('content-length',str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
            return
        self.send_response(404); self.end_headers()

    def do_POST(self):
        length = int(self.headers.get('content-length','0'))
        raw = self.rfile.read(length)
        try:
            body = json.loads(raw)
        except Exception:
            body = {'malformed': raw.decode('utf8','replace')[:500]}
        with PROVIDER.lock:
            PROVIDER.count += 1
            PROVIDER.requests.append({'count':PROVIDER.count,'path':self.path,'model':body.get('model'),'stream':body.get('stream'),'message_count':len(body.get('messages') or [])})
            (ART/'logs/fake-provider-requests.json').write_text(json.dumps({'count':PROVIDER.count,'requests':PROVIDER.requests},indent=2))
        if self.path == '/v1/messages':
            payload = sse_anthropic_text('fleet55 fake provider visible reply')
            content_type = 'text/event-stream'
        elif self.path.endswith('/chat/completions'):
            payload = sse_openai_text('fleet55 fake provider visible reply')
            content_type = 'text/event-stream'
        else:
            self.send_response(404); self.end_headers(); return
        self.send_response(200)
        self.send_header('content-type',content_type)
        self.send_header('cache-control','no-cache')
        self.send_header('content-length',str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


class ProviderServer(ThreadingMixIn, HTTPServer):
    daemon_threads = True


def gui(*args):
    r = subprocess.run(['python3', str(GUI), *map(str, args)], text=True, capture_output=True)
    if r.returncode:
        raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()


def metrics(pid):
    raw = gui('metrics', pid).strip().strip('()')
    return tuple(int(float(x.strip().strip('()'))) for x in raw.split(','))


def rel(pid, rx, ry):
    x, y, w, h = metrics(pid)
    return round(x + w * rx), round(y + h * ry)


def click_rel(pid, rx, ry, label):
    x, y = rel(pid, rx, ry)
    log('click', label=label, x=x, y=y, rx=rx, ry=ry)
    gui('click', x, y)


def key(code, *mods):
    log('key', code=code, mods=list(mods))
    gui('key', code, *mods)


def type_text(text, label):
    log('type', label=label, chars=len(text), text=text)
    gui('type', text)


def activate(pid):
    gui('activate', pid)


def shot_window(pid, name):
    activate(pid)
    time.sleep(.18)
    x, y, w, h = metrics(pid)
    path = ART / 'screenshots' / name
    path.parent.mkdir(parents=True, exist_ok=True)
    region = f'{x},{y},{w},{h}'
    subprocess.run(['/usr/sbin/screencapture', '-x', f'-R{region}', str(path)], check=True)
    data = path.read_bytes()
    entry = {
        'file': f'screenshots/{name}', 'sha256': hashlib.sha256(data).hexdigest(),
        'bytes': len(data), 'taken_utc': utc(), 'window_geometry': [x, y, w, h], 'region': region,
    }
    log('screenshot', **entry)
    return entry


def acquire_lock(wait_seconds=900):
    deadline = time.time() + wait_seconds
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
            (LOCK / 'owner').write_text(f'lane=composer-icons-geometry-residual\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.2)
    log('runtime_lock_timeout')
    return False


def release_lock():
    try:
        (LOCK / 'owner').unlink(missing_ok=True)
        LOCK.rmdir()
        log('runtime_lock_released')
    except Exception as e:
        log('runtime_lock_release_error', error=str(e))


def prepare_profile():
    if TMP.exists():
        shutil.rmtree(TMP)
    project = TMP / 'project'
    home = TMP / 'home'
    workspace = TMP / 'workspace'
    runtime = TMP / 'runtime'
    for p in (project, home, workspace, runtime, TMP / 'instance', TMP / 'user-data'):
        p.mkdir(parents=True, exist_ok=True)
    settings = project / 'desktop-backend/settings.json'
    settings.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ART / 'seed-settings.json', settings)
    # Deliberately do not seed workspace records: the oracle-equivalent default
    # workspace/blank-session path is part of the composer comparison.
    (runtime / 'package.json').write_text('{"name":"dsh-fleet55-composer-icons-runtime-probe","private":true,"dependencies":{}}\n')


def set_window(pid, x, y, w, h, label):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
set position of window 1 to {{{x}, {y}}}
set size of window 1 to {{{w}, {h}}}
end tell
end tell'''
    r = subprocess.run(['osascript', '-e', script], text=True, capture_output=True)
    log('set_window', label=label, requested=[x, y, w, h], returncode=r.returncode, stderr=r.stderr.strip(), geometry=list(metrics(pid)) if r.returncode == 0 else None)


def cleanup_process_tree(proc):
    if proc and proc.poll() is None:
        try:
            os.killpg(proc.pid, signal.SIGTERM)
        except Exception:
            pass
        time.sleep(1)
    if proc and proc.poll() is None:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except Exception:
            pass
    needle = str(TMP)
    ps = subprocess.run(['ps', '-axo', 'pid=,args='], text=True, capture_output=True).stdout.splitlines()
    for line in ps:
        parts = line.strip().split(None, 1)
        if len(parts) == 2 and needle in parts[1]:
            try:
                os.kill(int(parts[0]), signal.SIGKILL)
            except Exception:
                pass


def main():
    if ACTIONS.exists():
        ACTIONS.unlink()
    result = {'started_utc': utc(), 'runtime_status': 'not-started', 'screenshots': [], 'steps': {}}
    manifest = json.loads(MANIFEST.read_text())
    binary = pathlib.Path('/tmp/dshcentralrel-target/release/dsh-gpui')
    verification = {
        'manifest_candidate_commit': manifest.get('candidate_commit'),
        'candidate_commit_matches': manifest.get('candidate_commit') == COMMIT,
        'binary_built_at': manifest.get('built_at'),
        'sha256': sha(binary),
        'manifest_sha256': manifest['files']['dsh-gpui']['sha256'],
        'sha256_matches': sha(binary) == manifest['files']['dsh-gpui']['sha256'],
        'mtime_epoch': binary.stat().st_mtime,
        'mtime_utc': datetime.datetime.fromtimestamp(binary.stat().st_mtime, datetime.UTC).isoformat().replace('+00:00', 'Z'),
        'verified_at': utc(),
    }
    result['binary_verification'] = verification
    (ART / 'binary-verification.json').write_text(json.dumps(verification, indent=2, sort_keys=True) + '\n')
    if not verification['candidate_commit_matches'] or not verification['sha256_matches']:
        result['runtime_status'] = 'blocked-stale-or-mismatched-binary'
        (ART / 'runtime-results.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
        raise SystemExit('binary verification failed')
    prepare_profile()
    if not acquire_lock():
        result['runtime_status'] = 'blocked-shared-runtime-lock-active'
        (ART / 'runtime-results.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
        return result
    proc = None
    provider_server = ProviderServer(('127.0.0.1', 0), ProviderHandler)
    provider_thread = threading.Thread(target=provider_server.serve_forever, daemon=True)
    provider_thread.start()
    provider_port = provider_server.server_port
    log('fake_provider_started', port=provider_port)
    try:
        env = os.environ.copy()
        env.update({
            'DSH_HOME': str(TMP / 'home'),
            'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
            'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
            'DSH_DESKTOP_USER_DATA_DIR': str(TMP / 'user-data'),
            'DSH_RUNTIME_DIR': str(TMP / 'runtime'),
            'DEEPSEEK_BASE_URL': f'http://127.0.0.1:{provider_port}',
            'DEEPSEEK_API_KEY': 'runtime-probe',
        })
        stdout = (ART / 'logs/dsh-gpui.stdout.log').open('wb')
        stderr = (ART / 'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc = utc()
        proc = subprocess.Popen([str(binary)], cwd=str((TMP / 'workspace').resolve()), env=env, stdout=stdout, stderr=stderr, start_new_session=True)
        result['launch'] = {'pid': proc.pid, 'launch_utc': launch_utc, 'binary': str(binary)}
        log('launch', pid=proc.pid, binary=str(binary), launch_utc=launch_utc)
        deadline = time.time() + 45
        ready = False
        while time.time() < deadline:
            text = (ART / 'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART / 'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(.3)
        result['steps']['backend_ready'] = ready
        result['steps']['process_exit_after_boot'] = proc.poll()
        log('backend_ready', ready=ready, exit=proc.poll())
        time.sleep(1)
        try:
            set_window(proc.pid, 40, 40, 1440, 900, 'oracle-size')
        except Exception as e:
            log('set_window_error', error=str(e))
        result['screenshots'].append(shot_window(proc.pid, '00-hero-initial-1440x900.png'))

        # Submit one ordinary prompt so the draft hero becomes an active session and the docked composer appears.
        click_rel(proc.pid, .50, .53, 'hero-composer')
        type_text('visual probe', 'create-session-draft')
        key(36)
        time.sleep(2.8)
        result['screenshots'].append(shot_window(proc.pid, '01-active-docked-composer.png'))

        # Exercise the command-claim ghost hint in the active composer.
        click_rel(proc.pid, .50, .86, 'active-composer')
        type_text('/goal ', 'claim-hint-draft')
        time.sleep(.7)
        result['screenshots'].append(shot_window(proc.pid, '02-active-claim-hint.png'))
        key(0, 'command down')  # select the draft; delete keeps the session active without submitting it
        key(51)

        # Narrow-width control row comparison (permission/model compaction surface).
        try:
            set_window(proc.pid, 120, 80, 640, 820, 'narrow-row')
            time.sleep(.6)
            result['screenshots'].append(shot_window(proc.pid, '03-active-narrow-composer.png'))
            set_window(proc.pid, 40, 40, 1440, 900, 'restore-oracle-size')
        except Exception as e:
            log('narrow_resize_error', error=str(e))

        # Return to the new-session hero after a session exists: this is the workspace/preset row comparison.
        key(45, 'command down')  # Cmd+N
        time.sleep(1.6)
        result['screenshots'].append(shot_window(proc.pid, '04-new-hero-after-session.png'))

        result['steps']['completed_actions'] = True
        result['runtime_status'] = 'completed'
    except Exception as e:
        result['runtime_status'] = 'error'
        result['error'] = str(e)
        log('runtime_error', error=str(e))
    finally:
        result['finished_utc'] = utc()
        cleanup_process_tree(proc)
        release_lock()
        try:
            stdout.close()
            stderr.close()
        except Exception:
            pass
        try:
            provider_server.shutdown()
            provider_server.server_close()
        except Exception:
            pass
        shutil.rmtree(TMP, ignore_errors=True)
        (ART / 'runtime-results.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    return result


if __name__ == '__main__':
    main()
