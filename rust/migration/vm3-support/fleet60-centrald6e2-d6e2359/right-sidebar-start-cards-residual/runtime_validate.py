#!/usr/bin/env python3
"""Serialized runtime validation for fleet60 right-sidebar Start guide cards."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-start-cards-residual')
SHOTS = ART / 'screenshots'
LOGS = ART / 'logs'
TMP = pathlib.Path('/tmp/dsh60-right-sidebar-start-cards-runtime')
LOCK = pathlib.Path('/tmp/dsh60-runtime-lock')
GUI = ART / 'macgui.py'
GUI_BIN = pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh-gpui')
HOST_BIN = pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
EXPECTED_COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
ACTIONS = LOGS / 'runtime-actions.jsonl'
SUMMARY = ART / 'runtime-summary.json'


def utc():
    return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())


def log(action, **kw):
    LOGS.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def gui(*args):
    result = run(['python3', str(GUI), *map(str, args)])
    if result.returncode:
        raise RuntimeError('gui {}: {}'.format(args, result.stderr.strip()))
    return result.stdout.strip()


def sha(path):
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()


def shot(name):
    path = SHOTS / name
    gui('shot', path)
    data = path.read_bytes()
    entry = {'file': 'screenshots/' + name, 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'captured_at': utc()}
    dims = run(['sips', '-g', 'pixelWidth', '-g', 'pixelHeight', str(path)]).stdout
    for line in dims.splitlines():
        if 'pixelWidth:' in line:
            entry['width'] = int(line.rsplit(' ', 1)[-1])
        if 'pixelHeight:' in line:
            entry['height'] = int(line.rsplit(' ', 1)[-1])
    log('screenshot', **entry)
    return path, data, entry


def crop(src, name, x0, y0, x1, y1):
    out = SHOTS / name
    subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', str(src), '-vf', f'crop={int(x1-x0)}:{int(y1-y0)}:{int(x0)}:{int(y0)}', str(out)], check=True)
    data = out.read_bytes()
    entry = {'file': 'screenshots/' + name, 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'captured_at': utc(), 'crop': [int(x0), int(y0), int(x1), int(y1)]}
    log('screenshot_crop', **entry)
    return entry


def crop_sig(png_path, x0, y0, x1, y1):
    out = pathlib.Path(str(png_path) + '.sig.png')
    subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', str(png_path), '-vf', f'crop={int(x1-x0)}:{int(y1-y0)}:{int(x0)}:{int(y0)},scale=16:16', str(out)], check=True)
    data = out.read_bytes()
    try:
        out.unlink()
    except FileNotFoundError:
        pass
    return hashlib.sha256(data).hexdigest()


def metrics(pid):
    raw = gui('metrics', pid).strip().strip('()')
    return tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))


def key(code, *mods):
    log('key', code=code, mods=list(mods))
    gui('key', code, *mods)


def click(x, y, name):
    log('click', name=name, x=round(float(x), 1), y=round(float(y), 1))
    gui('click', x, y)


def dismiss_notice(pid):
    try:
        x, y, w, h = metrics(pid)
        gui('activate', pid)
        cx = x + w // 2
        cy = y + h // 2
        gui('click', cx, cy)
        time.sleep(0.15)
        for _ in range(4):
            gui('scroll', cx, cy, -12)
            time.sleep(0.08)
        gui('click', cx + 220, cy + 118)
        time.sleep(0.35)
        for _ in range(3):
            gui('key', 48)
            time.sleep(0.12)
        gui('key', 36)
        time.sleep(0.45)
        log('notice_dismiss_attempted', window={'x': x, 'y': y, 'width': w, 'height': h})
    except Exception as exc:
        log('notice_dismiss_error', error=str(exc))


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    result = {'verified_at': utc(), 'manifest': str(MANIFEST), 'manifest_candidate_commit': manifest.get('candidate_commit'), 'manifest_built_at': manifest.get('built_at'), 'binaries': {}, 'mismatches': []}
    for name, path in [('dsh-gpui', GUI_BIN), ('dsh', HOST_BIN)]:
        st = path.stat()
        actual = {'path': str(path), 'sha256': sha(path), 'size': st.st_size, 'mtime_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(st.st_mtime))}
        actual['manifest'] = manifest['files'][name]
        result['binaries'][name] = actual
        if actual['sha256'] != manifest['files'][name]['sha256']:
            result['mismatches'].append(name + ' sha256')
        if actual['size'] != manifest['files'][name]['size']:
            result['mismatches'].append(name + ' size')
    if manifest.get('candidate_commit') != EXPECTED_COMMIT:
        result['mismatches'].append('candidate_commit')
    result['fresh'] = not result['mismatches']
    (LOGS / 'binary-verification.json').write_text(json.dumps(result, indent=2, sort_keys=True))
    return result


def prepare_profile():
    shutil.rmtree(TMP, ignore_errors=True)
    for rel in ['project/desktop-backend/workspace/records', 'home', 'instance', 'user-data', 'workspace']:
        (TMP / rel).mkdir(parents=True, exist_ok=True)
    shutil.copy2(ART / 'seed-settings.json', TMP / 'project/desktop-backend/settings.json')
    wid = '22222222-3333-4333-8444-666666666666'
    now = utc()
    workspace = (TMP / 'workspace').resolve()
    (TMP / 'project/desktop-backend/workspace/records' / (wid + '.json')).write_text(json.dumps({
        'path': str(workspace), 'title': 'right-sidebar-start-cards-isolated-workspace', 'sessionIds': [], 'createdAt': now, 'updatedAt': now,
    }, indent=2))
    (TMP / 'project/desktop-backend/workspace/global.json').write_text(json.dumps({
        'initialized': True, 'defaultWorkspaceId': wid, 'workspaceIds': [wid], 'archivedSessionIds': [], 'pinnedSessionIds': [],
    }, indent=2))
    shared_payload = pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    linked = False
    if (shared_payload / '.dsh-payload-complete.json').exists():
        payload_home = TMP / 'home/legacy-plugin-payload'
        payload_home.mkdir(parents=True, exist_ok=True)
        os.symlink(shared_payload, payload_home / shared_payload.name)
        shared_tools = shared_payload.parent / '.build-tools'
        if shared_tools.exists():
            os.symlink(shared_tools, payload_home / '.build-tools')
        linked = True
    return linked


def trim_log(path, keep=180000):
    if path.exists() and path.stat().st_size > keep:
        path.write_bytes(b'[truncated to final bytes by validation lane]\n' + path.read_bytes()[-keep:])


def cleanup_process_tree(proc):
    if proc.poll() is None:
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGTERM)
        except Exception:
            pass
        time.sleep(1.5)
    if proc.poll() is None:
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
        except Exception:
            pass


def main():
    SHOTS.mkdir(parents=True, exist_ok=True)
    LOGS.mkdir(parents=True, exist_ok=True)
    if ACTIONS.exists():
        ACTIONS.unlink()
    verification = verify_binary()
    if not verification['fresh']:
        raise SystemExit('binary verification failed: ' + ','.join(verification['mismatches']))
    payload_linked = prepare_profile()
    acquired = False
    wait_start = time.time()
    last_owner_log = 0.0
    log('ui_lock_wait_begin')
    while not acquired and time.time() - wait_start < 1500:
        try:
            LOCK.mkdir()
            acquired = True
            break
        except FileExistsError:
            elapsed = time.time() - wait_start
            if elapsed - last_owner_log >= 30:
                try:
                    owner = (LOCK / 'owner').read_text().replace('\n', '; ')
                except Exception:
                    owner = 'unreadable'
                log('ui_lock_waiting', elapsed_seconds=round(elapsed, 1), owner=owner)
                last_owner_log = elapsed
            time.sleep(0.05)
    if not acquired:
        summary = {'lane': 'right-sidebar-start-cards-residual', 'central_commit': EXPECTED_COMMIT, 'binary_built_at': verification['manifest_built_at'], 'binary_verification': verification, 'runtime_status': 'blocked_lock_timeout', 'finished_at': utc()}
        SUMMARY.write_text(json.dumps(summary, indent=2, sort_keys=True))
        log('ui_lock_timeout')
        raise SystemExit('runtime blocked: /tmp/dsh60-runtime-lock timeout')
    (LOCK / 'owner').write_text(f'lane=right-sidebar-start-cards-residual\npid={os.getpid()}\nacquired_at={utc()}\n')
    (LOCK / 'pid').write_text(str(os.getpid()))
    lock_acquired_at = utc()
    log('ui_lock_acquired', wait_seconds=round(time.time() - wait_start, 2))
    proc = None
    screenshots = []
    session_opened = False
    stdout_path = LOGS / 'dsh-gpui.stdout.log'
    stderr_path = LOGS / 'dsh-gpui.stderr.log'
    stdout = stdout_path.open('wb')
    stderr = stderr_path.open('wb')
    summary = {
        'lane': 'right-sidebar-start-cards-residual', 'central_commit': EXPECTED_COMMIT,
        'binary': str(GUI_BIN), 'binary_built_at': verification['manifest_built_at'],
        'binary_verification': verification, 'lock': {'path': str(LOCK), 'acquired_at': lock_acquired_at, 'owner_pid': os.getpid()},
        'shared_legacy_payload_cache_symlinked': payload_linked,
    }
    try:
        env = os.environ.copy()
        env.pop('DSH_DESKTOP_RUNTIME_DIR', None)
        env.pop('DSH_RUNTIME_DIR', None)
        env.update({
            'HOME': str(TMP / 'home'),
            'DSH_HOME': str(TMP / 'home'),
            'DSH_DESKTOP_HOST': str(HOST_BIN),
            'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
            'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
            'DSH_DESKTOP_USER_DATA_DIR': str(TMP / 'user-data'),
        })
        launch_at = utc()
        proc = subprocess.Popen([str(GUI_BIN)], cwd=str((TMP / 'workspace').resolve()), env=env, stdout=stdout, stderr=stderr, start_new_session=True)
        summary['launched_at'] = launch_at
        summary['pid'] = proc.pid
        log('launch', pid=proc.pid, binary=str(GUI_BIN), binary_built_at=verification['manifest_built_at'])
        deadline = time.time() + 70
        ready = False
        while time.time() < deadline:
            text = stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in text:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(0.4)
        summary['backend_ready'] = ready
        summary['backend_ready_at'] = utc() if ready else None
        log('backend_ready', ready=ready, exit=proc.poll())
        try:
            gui('activate', proc.pid)
        except Exception as exc:
            log('activate_error', error=str(exc))
        dismiss_notice(proc.pid)
        shot('00-backend-ready.png')
        probe_before = TMP / 'probe-before.png'
        probe_after = TMP / 'probe-after.png'
        for attempt in range(1, 8):
            x, y, w, h = metrics(proc.pid)
            dismiss_notice(proc.pid)
            click(x + 118, y + 113, 'new-session-control')
            time.sleep(0.35)
            click(x + 118, y + 113, 'new-session-control-second')
            time.sleep(6.0)
            dismiss_notice(proc.pid)
            x, y, w, h = metrics(proc.pid)
            gui('shot', probe_before)
            before_sig = crop_sig(probe_before, x + w - 576, y, x + w, y + h)
            key(38, 'command down')
            time.sleep(1.5)
            gui('shot', probe_after)
            after_sig = crop_sig(probe_after, x + w - 576, y, x + w, y + h)
            changed = before_sig != after_sig
            log('dock_probe', attempt=attempt, changed=changed)
            if changed:
                shutil.copy2(probe_after, SHOTS / '01-start-guide.png')
                data = (SHOTS / '01-start-guide.png').read_bytes()
                entry = {'file': 'screenshots/01-start-guide.png', 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'captured_at': utc(), 'attempt': attempt}
                log('screenshot', **entry)
                screenshots.append(entry)
                session_opened = True
                break
        for p in [probe_before, probe_after]:
            try:
                p.unlink()
            except FileNotFoundError:
                pass
        if session_opened:
            x, y, w, h = metrics(proc.pid)
            summary['window_metrics_after_open'] = {'x': x, 'y': y, 'width': w, 'height': h}
            screenshots.append(crop(SHOTS / '01-start-guide.png', '01a-start-guide-right576.png', x + w - 576, y, x + w, y + h))
            screenshots.append(crop(SHOTS / '01-start-guide.png', '01b-guide-cards-zoom.png', x + w - 500, y + round(h * 0.30), x + w - 20, y + round(h * 0.86)))
            # Open the More card once for visual evidence of its position/menu, then capture it.
            click(x + w - 150, y + h * 0.65, 'more-tools-card')
            time.sleep(0.9)
            shot('02-more-tools-menu.png')
        else:
            shot('01-start-guide-unopened.png')
        summary['session_opened'] = session_opened
        summary['screenshots'] = screenshots
        summary['runtime_status'] = 'measured' if session_opened else 'launch_completed_guide_not_opened'
        log('runtime_measurements_complete', session_opened=session_opened)
    except Exception as exc:
        summary['drive_error'] = str(exc)
        summary['runtime_status'] = 'drive_error'
        log('drive_error', error=str(exc))
    finally:
        log('finish_begin', pid=proc.pid if proc else None)
        if proc and proc.poll() is None:
            try:
                gui('activate', proc.pid)
                gui('key', 12, 'command down')
                time.sleep(1.5)
            except Exception:
                pass
        if proc:
            cleanup_process_tree(proc)
        try:
            stdout.close(); stderr.close()
        except Exception:
            pass
        trim_log(stdout_path); trim_log(stderr_path)
        shutil.rmtree(TMP, ignore_errors=True)
        try:
            try:
                (LOCK / 'owner').unlink()
            except FileNotFoundError:
                pass
            try:
                (LOCK / 'pid').unlink()
            except FileNotFoundError:
                pass
            LOCK.rmdir()
            summary['lock_released_at'] = utc()
            log('ui_lock_released')
        except Exception as exc:
            summary['lock_release_error'] = str(exc)
            log('lock_release_error', error=str(exc))
        summary['finished_at'] = utc()
        summary['process_exit'] = proc.poll() if proc else None
        summary['runtime_state_removed'] = not TMP.exists()
        SUMMARY.write_text(json.dumps(summary, indent=2, sort_keys=True))
        log('finish', exit=summary['process_exit'], runtime_state_removed=summary['runtime_state_removed'])
    print(json.dumps({'status': 'done', 'session_opened': session_opened, 'backend_ready': summary.get('backend_ready')}, sort_keys=True))


if __name__ == '__main__':
    main()
