#!/usr/bin/env python3
"""Serialized exact-candidate runtime probe for attachment picker/chips.

The probe uses only /Users/devin/dsh-fleet50-runtime/dsh-gpui after checking the
fleet50 manifest hash. Runtime state is isolated under /tmp and removed in
finally. Secrets are inherited from the validation environment only and are
never written by this script.
"""
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, time, zlib, struct

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/attachment-picker-chips')
TMP = pathlib.Path('/tmp/dsh50-attachment-picker-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
BINARY = pathlib.Path('/Users/devin/dsh-fleet50-runtime/dsh-gpui')
LOCK = pathlib.Path('/tmp/dsh50-runtime-lock')
GUI = ART / 'macgui.py'
ACTIONS = ART / 'logs/runtime-actions.jsonl'
SUMMARY = ART / 'runtime-results.json'
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'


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
    entry = {'file': f'screenshots/{name}', 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'taken_utc': utc(), 'window_geometry': [x, y, w, h], 'region': region}
    log('screenshot', **entry)
    return entry


def acquire_lock(wait_seconds=300):
    deadline = time.time() + wait_seconds
    observations = []
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
            (LOCK / 'owner').write_text(f'lane=attachment-picker-chips\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired')
            return True, observations
        except FileExistsError:
            try:
                owner = (LOCK / 'owner').read_text(errors='replace')
            except Exception as e:
                owner = f'unreadable: {e}'
            if not observations or observations[-1] != owner:
                observations.append(owner)
            time.sleep(.5)
    log('runtime_lock_timeout', observations=observations)
    return False, observations


def release_lock():
    try:
        (LOCK / 'owner').unlink(missing_ok=True)
        LOCK.rmdir()
        log('runtime_lock_released')
    except Exception as e:
        log('runtime_lock_release_error', error=str(e))


def png_bytes():
    # 8x8 RGBA red/blue checker PNG, generated without storing runtime payload in artifacts.
    width = height = 8
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            row.extend((220, 40, 40, 255) if (x + y) % 2 == 0 else (30, 80, 220, 255))
        rows.append(bytes(row))
    raw = b''.join(rows)
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')


def prepare_profile():
    if TMP.exists():
        shutil.rmtree(TMP)
    project = TMP / 'project'; home = TMP / 'home'; workspace = TMP / 'workspace'; runtime = TMP / 'runtime'; picked = TMP / 'picked'
    for p in (project, home, workspace, runtime, picked, TMP / 'instance', TMP / 'user-data', TMP / 'user-home'):
        p.mkdir(parents=True, exist_ok=True)
    settings = project / 'desktop-backend/settings.json'
    settings.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ART / 'seed-settings.json', settings)
    wid = '50505050-4646-4433-8444-474747474747'
    records = project / 'desktop-backend/workspace/records'
    records.mkdir(parents=True, exist_ok=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({'path': str(workspace.resolve()), 'title': 'fleet50-attachment-picker-workspace', 'sessionIds': [], 'createdAt': now, 'updatedAt': now}, indent=2))
    (project / 'desktop-backend/workspace/global.json').write_text(json.dumps({'initialized': True, 'defaultWorkspaceId': wid, 'workspaceIds': [wid], 'archivedSessionIds': [], 'pinnedSessionIds': []}, indent=2))
    (runtime / 'package.json').write_text('{"name":"dsh-fleet50-attachment-picker-runtime-probe","private":true,"dependencies":{}}\n')
    (picked / 'notes.pdf').write_bytes(b'%PDF-1.4\n% fleet50 picker probe\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n')
    (picked / 'checker.png').write_bytes(png_bytes())
    (picked / 'notes with space.txt').write_text('fleet50 pathful text file\n')


def set_window(pid, x, y, w, h, label):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
set position of window 1 to {{{x}, {y}}}
set size of window 1 to {{{w}, {h}}}
end tell
end tell'''
    r = subprocess.run(['osascript', '-e', script], text=True, capture_output=True)
    log('set_window', label=label, requested=[x, y, w, h], returncode=r.returncode, stderr=r.stderr.strip())


def cleanup_process_tree(proc):
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid, signal.SIGTERM)
        except Exception: pass
        time.sleep(1)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid, signal.SIGKILL)
        except Exception: pass
    needle = str(TMP)
    for line in subprocess.run(['ps', '-axo', 'pid=,args='], text=True, capture_output=True).stdout.splitlines():
        parts = line.strip().split(None, 1)
        if len(parts) == 2 and needle in parts[1]:
            try: os.kill(int(parts[0]), signal.SIGKILL)
            except Exception: pass


def pick_path(pid, path, tag):
    # Native open panel: Cmd+Shift+G, type an absolute file path, confirm the go-to sheet, then Open.
    key(5, 'command down', 'shift down')
    time.sleep(.45)
    type_text(path, f'{tag}-path')
    key(36)
    time.sleep(.55)
    key(36)
    time.sleep(2.4)


def main():
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    if ACTIONS.exists(): ACTIONS.unlink()
    result = {'started_utc': utc(), 'runtime_status': 'not-started', 'screenshots': [], 'steps': {}}
    manifest = json.loads(MANIFEST.read_text())
    verification = {
        'manifest_candidate_commit': manifest.get('candidate_commit'),
        'candidate_commit_matches': manifest.get('candidate_commit') == COMMIT,
        'binary_built_at': manifest.get('built_at'),
        'sha256': sha(BINARY),
        'manifest_sha256': manifest['binaries']['dsh-gpui']['sha256'],
        'sha256_matches': sha(BINARY) == manifest['binaries']['dsh-gpui']['sha256'],
        'size': BINARY.stat().st_size,
        'manifest_size': manifest['binaries']['dsh-gpui']['size'],
        'size_matches': BINARY.stat().st_size == manifest['binaries']['dsh-gpui']['size'],
        'mtime_epoch': BINARY.stat().st_mtime,
        'mtime_utc': datetime.datetime.fromtimestamp(BINARY.stat().st_mtime, datetime.UTC).isoformat().replace('+00:00', 'Z'),
        'verified_at': utc(),
    }
    result['binary_verification'] = verification
    (ART / 'binary-verification.json').write_text(json.dumps(verification, indent=2, sort_keys=True) + '\n')
    if not (verification['candidate_commit_matches'] and verification['sha256_matches'] and verification['size_matches']):
        result['runtime_status'] = 'blocked-stale-or-mismatched-binary'
        SUMMARY.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
        return 2
    prepare_profile()
    acquired, observations = acquire_lock()
    result['lock_owner_observations'] = observations
    if not acquired:
        result['runtime_status'] = 'blocked-shared-runtime-lock-active'
        SUMMARY.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
        return 3
    proc = None; stdout = None; stderr = None
    try:
        env = os.environ.copy()
        env.pop('DSH_DESKTOP_RUNTIME_DIR', None)
        env.update({
            'DSH_HOME': str(TMP / 'home'),
            'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
            'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
            'DSH_DESKTOP_USER_DATA_DIR': str(TMP / 'user-data'),
            'DSH_RUNTIME_DIR': str(TMP / 'runtime'),
            'HOME': str(TMP / 'user-home'),
        })
        stdout = (ART / 'logs/dsh-gpui.stdout.log').open('wb')
        stderr = (ART / 'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc = utc()
        proc = subprocess.Popen([str(BINARY)], cwd=str((TMP / 'workspace').resolve()), env=env, stdout=stdout, stderr=stderr, start_new_session=True)
        result['launch'] = {'pid': proc.pid, 'launch_utc': launch_utc, 'binary': str(BINARY)}
        log('launch', pid=proc.pid, binary=str(BINARY), launch_utc=launch_utc)
        deadline = time.time() + 45; ready = False
        while time.time() < deadline:
            text = (ART / 'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART / 'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text:
                ready = True; break
            if proc.poll() is not None: break
            time.sleep(.3)
        result['steps']['backend_ready'] = ready
        result['steps']['process_exit_after_boot'] = proc.poll()
        log('backend_ready', ready=ready, exit=proc.poll())
        time.sleep(.8)
        try: set_window(proc.pid, 40, 40, 1440, 900, 'oracle-size')
        except Exception as e: log('set_window_error', error=str(e))
        result['screenshots'].append(shot_window(proc.pid, '00-backend-ready.png'))

        # Create an ordinary session so the docked composer and its Session-bound picker gate are live.
        key(45, 'command down')
        time.sleep(1.2)
        click_rel(proc.pid, .50, .54, 'hero-composer')
        type_text('attachment picker runtime probe', 'create-session-draft')
        key(36)
        time.sleep(3.2)
        result['screenshots'].append(shot_window(proc.pid, '01-active-session.png'))

        # Leading slash menu: the synthetic File row should be visible/highlighted.
        click_rel(proc.pid, .50, .86, 'active-composer')
        type_text('/', 'slash-open')
        time.sleep(.65)
        result['screenshots'].append(shot_window(proc.pid, '02-slash-menu-file-row.png'))

        # Pick a pathful non-image file through the native picker.
        key(36)
        time.sleep(1.0)
        result['screenshots'].append(shot_window(proc.pid, '03-native-picker-open-or-dismissed.png'))
        pick_path(proc.pid, str(TMP / 'picked/notes.pdf'), 'pdf')
        result['screenshots'].append(shot_window(proc.pid, '04-after-pdf-picked.png'))

        # Pick an image through the same row, then open its preview lightbox.
        click_rel(proc.pid, .50, .86, 'active-composer-image')
        type_text('/', 'slash-open-image')
        time.sleep(.55)
        key(36)
        time.sleep(.8)
        pick_path(proc.pid, str(TMP / 'picked/checker.png'), 'image')
        result['screenshots'].append(shot_window(proc.pid, '05-after-image-picked.png'))
        # Image tiles are at the leading end of the attachment rail above the composer in a 1440x900 window.
        click_rel(proc.pid, .275, .765, 'image-chip-preview-candidate')
        time.sleep(.8)
        result['screenshots'].append(shot_window(proc.pid, '06-preview-lightbox-or-composer.png'))
        key(53)  # Escape closes the lightbox when open.
        time.sleep(.7)
        result['screenshots'].append(shot_window(proc.pid, '07-after-preview-escape.png'))

        result['steps']['completed_drive'] = True
        result['runtime_status'] = 'completed'
    except Exception as e:
        result['runtime_status'] = 'error'
        result['error'] = str(e)
        log('runtime_error', error=str(e))
    finally:
        result['finished_utc'] = utc()
        cleanup_process_tree(proc)
        release_lock()
        for f in (stdout, stderr):
            try: f.close()
            except Exception: pass
        shutil.rmtree(TMP, ignore_errors=True)
        result['runtime_state_removed'] = not TMP.exists()
        result['process_exit'] = proc.poll() if proc else None
        SUMMARY.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
