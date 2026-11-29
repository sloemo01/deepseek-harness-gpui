#!/usr/bin/env python3
"""Runtime visual probe for fleet44 composer-icons-geometry-residual.

Uses the fleet44 manifest binary, an isolated disposable home/workspace, and the
shared /tmp/dsh44-runtime-lock mkdir mutex. Writes screenshots/logs/JSON only
under this lane's artifact directory; all runtime payload state is removed.
"""
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import time
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/composer-icons-geometry-residual')
TMP = pathlib.Path('/tmp/dsh44-composer-icons-geometry-runtime')
LOCK = pathlib.Path('/tmp/dsh44-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
BIN = pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh-gpui')
DRIVER_SRC = ART / 'ui-driver.swift'
DRIVER_BIN = TMP / 'ui-driver-bin'
STATE = ART / 'runtime-state.json'
ACTIONS = ART / 'runtime-actions.jsonl'
HOME = TMP / 'home'
INSTANCE = TMP / 'instance'
USERDATA = TMP / 'userdata'
WORKSPACE = TMP / 'workspace'
EXPECTED_COMMIT = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def log(action, **kw):
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def osa(script):
    r = run(['osascript', '-e', script])
    if r.returncode:
        raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()


def metrics(pid):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return tuple(int(float(x)) for x in osa(script).split(','))


def rel(pid, rx, ry):
    x, y, w, h = metrics(pid)
    return round(x + w * rx), round(y + h * ry)


def gui(*args):
    r = run([str(DRIVER_BIN), *map(str, args)])
    if r.returncode:
        raise RuntimeError('driver ' + repr(args) + ': ' + r.stderr.strip())
    return r.stdout.strip()


def activate(pid):
    osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')


def click_rel(pid, rx, ry, name):
    x, y = rel(pid, rx, ry)
    log('click', name=name, rx=rx, ry=ry, x=x, y=y)
    gui('click', x, y)


def shot(pid, name):
    activate(pid)
    time.sleep(0.15)
    p = ART / 'screenshots' / name
    p.parent.mkdir(exist_ok=True)
    subprocess.run(['/usr/sbin/screencapture', '-x', str(p)], check=True)
    data = p.read_bytes()
    log('screenshot', file='screenshots/' + name, sha256=hashlib.sha256(data).hexdigest(), bytes=len(data), screenshot_timestamp=utc())


def prepare():
    if TMP.exists():
        shutil.rmtree(TMP)
    for p in [HOME, INSTANCE, USERDATA, WORKSPACE]:
        p.mkdir(parents=True)
    settings = HOME / 'profiles/desktop/desktop-backend/settings.json'
    settings.parent.mkdir(parents=True)
    shutil.copy2(ART / 'seed-settings.json', settings)
    wid = '31111111-2222-4333-8444-555555555555'
    records = HOME / 'profiles/desktop/desktop-backend/workspace/records'
    records.mkdir(parents=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({
        'path': str(WORKSPACE),
        'title': 'Default workspace',
        'sessionIds': [],
        'createdAt': now,
        'updatedAt': now,
    }, indent=2))
    (HOME / 'profiles/desktop/desktop-backend/workspace/global.json').write_text(json.dumps({
        'initialized': True,
        'defaultWorkspaceId': wid,
        'workspaceIds': [wid],
        'archivedSessionIds': [],
        'pinnedSessionIds': [],
    }, indent=2))


def acquire_lock(wait_seconds=600):
    deadline = time.time() + wait_seconds
    while time.time() < deadline:
        try:
            LOCK.mkdir()
            (LOCK / 'owner').write_text(f'lane=composer-icons-geometry-residual\npid={os.getpid()}\nacquired={utc()}\n')
            log('lock_acquired', pid=os.getpid())
            return True
        except FileExistsError:
            owner = (LOCK / 'owner').read_text(errors='replace') if (LOCK / 'owner').exists() else 'unknown'
            # Log at most once per second while polling aggressively for sub-second free windows.
            if int(time.time() * 10) % 50 == 0:
                log('lock_busy', owner=owner.replace('\n', ';'))
            time.sleep(0.02)
    return False


def main():
    ACTIONS.write_text('')
    manifest = json.loads(MANIFEST.read_text())
    if manifest.get('candidate_commit') != EXPECTED_COMMIT:
        raise SystemExit('manifest candidate commit mismatch')
    entry = manifest['binaries']['dsh-gpui']
    sha = hashlib.sha256(BIN.read_bytes()).hexdigest()
    mtime = datetime.fromtimestamp(BIN.stat().st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z')
    verification = {
        'binary': str(BIN),
        'sha256': sha,
        'manifest_sha256': entry['sha256'],
        'sha256_match': sha == entry['sha256'],
        'mtime_utc': mtime,
        'manifest_mtime': entry['mtime'],
        'size': BIN.stat().st_size,
        'manifest_size': entry['size'],
        'binary_built_at': manifest['built_at'],
        'verified_at': utc(),
    }
    (ART / 'binary-verification.json').write_text(json.dumps(verification, indent=2) + '\n')
    if sha != entry['sha256']:
        raise SystemExit('dsh-gpui sha mismatch')
    if not acquire_lock():
        (ART / 'runtime-blocked.json').write_text(json.dumps({'reason': 'runtime lock busy for 600s', 'utc': utc()}, indent=2))
        return 3

    proc = None
    stdout = None
    stderr = None
    try:
        prepare()
        compile_r = run(['swiftc', str(DRIVER_SRC), '-o', str(DRIVER_BIN)])
        if compile_r.returncode:
            raise RuntimeError('swiftc driver failed: ' + compile_r.stderr[-1000:])
        stdout = (ART / 'gpui-stdout.log').open('wb')
        stderr = (ART / 'gpui-stderr.log').open('wb')
        env = os.environ.copy()
        env.update({
            'HOME': str(HOME),
            'DSH_HOME': str(HOME),
            'DSH_DESKTOP_INSTANCE_DIR': str(INSTANCE),
            'DSH_DESKTOP_USER_DATA_DIR': str(USERDATA),
        })
        launch_ts = utc()
        proc = subprocess.Popen([str(BIN)], cwd=str(WORKSPACE), env=env, stdout=stdout, stderr=stderr, start_new_session=True)
        STATE.write_text(json.dumps({'pid': proc.pid, 'launch_timestamp': launch_ts, **verification}, indent=2))
        log('launch', pid=proc.pid, launch_timestamp=launch_ts, binary_built_at=manifest['built_at'], sha256=sha)
        deadline = time.time() + 35
        ready = False
        while time.time() < deadline:
            txt = (ART / 'gpui-stderr.log').read_text(errors='replace') if (ART / 'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt or 'Ready' in txt:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(.25)
        time.sleep(2.0)
        log('backend_ready', ready=ready, exit=proc.poll())
        try:
            log('window_geometry_initial', geometry=metrics(proc.pid))
        except Exception as e:
            log('window_geometry_error', error=str(e))
        shot(proc.pid, '00-hero-initial.png')

        # Open/create the blank session in the seeded default workspace, matching the oracle hero capture.
        try:
            click_rel(proc.pid, .10, .12, 'new-session')
        except Exception as e:
            log('click_error', name='new-session', error=str(e))
        time.sleep(2.5)
        shot(proc.pid, '01-hero-session-composer.png')

        # Narrow the window through the accessibility API to inspect the compact control row.
        try:
            osa(f'tell application "System Events" to tell (first process whose unix id is {proc.pid}) to set size of window 1 to {{640, 820}}')
            time.sleep(1.0)
            log('window_geometry_narrow', geometry=metrics(proc.pid))
            shot(proc.pid, '02-narrow-composer-row.png')
        except Exception as e:
            log('narrow_resize_error', error=str(e))

        final = {'pid': proc.pid, 'ready': ready, 'exit_before_finish': proc.poll(), 'finished_at': utc()}
        prior = json.loads(STATE.read_text())
        prior.update(final)
        STATE.write_text(json.dumps(prior, indent=2))
        log('finish_probe', **final)
    finally:
        if proc is not None and proc.poll() is None:
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=3)
        if stdout is not None:
            stdout.close()
        if stderr is not None:
            stderr.close()
        try:
            shutil.rmtree(LOCK)
        except FileNotFoundError:
            pass
        log('lock_released')
        shutil.rmtree(TMP, ignore_errors=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
