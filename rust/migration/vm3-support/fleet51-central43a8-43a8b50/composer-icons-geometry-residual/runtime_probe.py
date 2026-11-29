#!/usr/bin/env python3
"""Runtime visual probe for fleet51 composer-icons-geometry-residual.

Uses only the manifest-described candidate binary. Mutable app/profile state lives in
/tmp/dsh51-composer-icons-geometry-runtime and is removed before exit. The shared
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
import time

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/composer-icons-geometry-residual')
TMP = pathlib.Path('/tmp/dsh51-composer-icons-geometry-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json')
LOCK = pathlib.Path('/tmp/dsh51-runtime-lock')
GUI = ART / 'macgui.py'
ACTIONS = ART / 'logs/runtime-actions.jsonl'
COMMIT = '43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'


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


def acquire_lock(wait_seconds=1500):
    deadline = time.time() + wait_seconds
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
            (LOCK / 'owner').write_text(f'lane=composer-icons-geometry-residual\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.005)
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
    wid = '45454545-4646-4433-8444-474747474747'
    records = project / 'desktop-backend/workspace/records'
    records.mkdir(parents=True, exist_ok=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({
        'path': str(workspace.resolve()),
        'title': 'fleet51-composer-icons-workspace',
        'sessionIds': [],
        'createdAt': now,
        'updatedAt': now,
    }, indent=2))
    (project / 'desktop-backend/workspace/global.json').write_text(json.dumps({
        'initialized': True,
        'defaultWorkspaceId': wid,
        'workspaceIds': [wid],
        'archivedSessionIds': [],
        'pinnedSessionIds': [],
    }, indent=2))
    (runtime / 'package.json').write_text('{"name":"dsh-fleet51-composer-icons-runtime-probe","private":true,"dependencies":{}}\n')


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
    binary = pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh-gpui')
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
    try:
        env = os.environ.copy()
        env.update({
            'DSH_HOME': str(TMP / 'home'),
            'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
            'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
            'DSH_DESKTOP_USER_DATA_DIR': str(TMP / 'user-data'),
            'DSH_RUNTIME_DIR': str(TMP / 'runtime'),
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
        time.sleep(2)
        try:
            set_window(proc.pid, 40, 40, 1440, 900, 'oracle-size')
        except Exception as e:
            log('set_window_error', error=str(e))
        result['screenshots'].append(shot_window(proc.pid, '00-hero-initial-1440x900.png'))

        # Submit one ordinary prompt so the draft hero becomes an active session and the docked composer appears.
        # Click the text surface itself (not the bottom control row) and paste through the clipboard;
        # the first fleet51 run showed that clicking y=.53 lands in the control row and keystrokes never enter the draft.
        click_rel(proc.pid, .50, .505, 'hero-composer-text-surface-first')
        time.sleep(.22)
        click_rel(proc.pid, .50, .505, 'hero-composer-text-surface-second')
        time.sleep(.8)
        subprocess.run(['pbcopy'], input='visual probe'.encode('utf-8'), check=True)
        log('set_clipboard', label='create-session-draft', chars=len('visual probe'))
        key(9, 'command down')
        time.sleep(.45)
        result['screenshots'].append(shot_window(proc.pid, '00a-hero-draft-before-submit.png'))
        key(36)
        time.sleep(2.8)
        result['screenshots'].append(shot_window(proc.pid, '01-active-docked-composer.png'))

        # Exercise the command-claim ghost hint in the active composer.
        click_rel(proc.pid, .50, .89, 'active-composer-text-surface-first')
        time.sleep(.22)
        click_rel(proc.pid, .50, .89, 'active-composer-text-surface-second')
        time.sleep(.8)
        subprocess.run(['pbcopy'], input='/goal '.encode('utf-8'), check=True)
        log('set_clipboard', label='claim-hint-draft', chars=len('/goal '))
        key(9, 'command down')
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
        shutil.rmtree(TMP, ignore_errors=True)
        (ART / 'runtime-results.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    return result


if __name__ == '__main__':
    main()
