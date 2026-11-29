#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal, datetime
ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/right-sidebar-start-cards-residual')
RUN = ART / 'runtime'
LOG = RUN / 'actions.jsonl'
GUI = ART / 'macgui.py'
GUI_BIN = '/Users/devin/dsh-fleet57-runtime/dsh-gpui'
HOST_BIN = '/Users/devin/dsh-fleet57-runtime/dsh'
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')
CAND = '4265dcaee0524760e053106a80a1dab890e3831f'
LOCK = pathlib.Path('/tmp/dsh57-runtime-lock')


def utc():
    return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())


def log(action, **kw):
    RUN.mkdir(parents=True, exist_ok=True)
    with LOG.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def gui(*args):
    r = subprocess.run(['python3', str(GUI), *map(str, args)], text=True, capture_output=True)
    log('gui', args=list(map(str, args)), returncode=r.returncode, stderr=r.stderr.strip()[:300])
    if r.returncode:
        raise RuntimeError(r.stderr)
    return r.stdout.strip()


def shot(name):
    p = RUN / name
    gui('shot', p)
    data = p.read_bytes()
    log('screenshot', file=name, sha256=hashlib.sha256(data).hexdigest(), bytes=len(data))
    return data


def dismiss_notice(rounds=2):
    for _ in range(rounds):
        gui('key', 53)  # Escape
        time.sleep(.3)
        gui('key', 48)  # Tab
        time.sleep(.25)
        gui('key', 36)  # Return
        time.sleep(.5)


def metrics(pid):
    out = gui('metrics', pid)
    return tuple(int(float(x.strip().strip('()'))) for x in out.strip().strip('()').split(','))


def crop_sig(png_bytes, x0, y0, x1, y1):
    import tempfile
    with tempfile.NamedTemporaryFile(suffix='.png', delete=False) as t:
        t.write(png_bytes)
        tmp = t.name
    out = tmp + '.crop.png'
    subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', tmp, '-vf', f'crop={x1-x0}:{y1-y0}:{x0}:{y0},scale=16:16', out], check=True)
    data = pathlib.Path(out).read_bytes()
    os.unlink(tmp)
    os.unlink(out)
    return hashlib.sha256(data).hexdigest()


def crop_file(src, dest, x0, y0, x1, y1, scale=2):
    subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', str(src), '-vf', f'crop={x1-x0}:{y1-y0}:{x0}:{y0},scale=iw*{scale}:ih*{scale}', str(dest)], check=True)
    data = dest.read_bytes()
    log('crop', file=dest.name, sha256=hashlib.sha256(data).hexdigest(), bytes=len(data), box=[x0, y0, x1, y1])


def verify_binaries():
    man = json.loads(MANIFEST.read_text())
    out = {'verified_at': utc(), 'manifest_candidate': man.get('candidate_commit'), 'manifest_built_at': man.get('built_at'), 'files': {}, 'match': man.get('candidate_commit') == CAND}
    for name in ['dsh', 'dsh-gpui']:
        p = pathlib.Path('/Users/devin/dsh-fleet57-runtime') / name
        data = p.read_bytes()
        st = p.stat()
        rec = {
            'path': str(p), 'sha256': hashlib.sha256(data).hexdigest(), 'size': len(data),
            'mtime_epoch': st.st_mtime, 'manifest_sha256': man['files'][name]['sha256'], 'manifest_size': man['files'][name]['size'], 'manifest_mtime': man['files'][name]['mtime'],
        }
        rec['sha256_matches'] = rec['sha256'] == rec['manifest_sha256']
        rec['size_matches'] = rec['size'] == rec['manifest_size']
        out['files'][name] = rec
        out['match'] = out['match'] and rec['sha256_matches'] and rec['size_matches']
    (RUN / 'binary-verification-at-launch.json').write_text(json.dumps(out, indent=2, sort_keys=True))
    log('binary_verification', match=out['match'], verified_at=out['verified_at'], built_at=out['manifest_built_at'])
    if not out['match']:
        raise RuntimeError('binary manifest/hash mismatch')
    return out


def main():
    RUN.mkdir(parents=True, exist_ok=True)
    for name in ['home', 'instance', 'user-data', 'workspace']:
        p = RUN / name
        if p.exists():
            shutil.rmtree(p, ignore_errors=True)
        p.mkdir(parents=True)
    shared_payload = pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload / '.dsh-payload-complete.json').exists():
        payload_parent = RUN / 'home' / 'legacy-plugin-payload'
        payload_parent.mkdir(parents=True, exist_ok=True)
        os.symlink(shared_payload, payload_parent / shared_payload.name)

    acquired = False
    wait_started = time.time()
    existing = None
    while not acquired and time.time() - wait_started < 1500:
        try:
            LOCK.mkdir()
            acquired = True
        except FileExistsError:
            try:
                existing = (LOCK / 'owner').read_text().strip().replace('\n', ' | ')
            except Exception:
                existing = 'owner unreadable'
            time.sleep(0.01)
    if not acquired:
        log('ui_lock_timeout', existing_owner=existing)
        raise SystemExit('lock timeout')
    (LOCK / 'owner').write_text(f'lane=right-sidebar-start-cards-residual fleet57\npid={os.getpid()}\nacquired_at={utc()}\n')
    log('ui_lock_acquired', wait_wall_seconds=round(time.time() - wait_started, 3), prior_owner=existing)

    p = None
    session_opened = False
    try:
        verify = verify_binaries()
        env = os.environ.copy()
        env.update({
            'DSH_HOME': str(RUN / 'home'),
            'DSH_DESKTOP_INSTANCE_DIR': str(RUN / 'instance'),
            'DSH_DESKTOP_USER_DATA_DIR': str(RUN / 'user-data'),
            'DSH_DESKTOP_HOST': HOST_BIN,
            'HOME': str(RUN / 'home'),
        })
        out = (RUN / 'dsh-gpui.stdout.log').open('wb')
        err = (RUN / 'dsh-gpui.stderr.log').open('wb')
        launch_at = utc()
        p = subprocess.Popen([GUI_BIN], cwd=str(RUN / 'workspace'), env=env, stdout=out, stderr=err, start_new_session=True)
        log('launch', pid=p.pid, launch_at=launch_at, binary_built_at=verify['manifest_built_at'])
        time.sleep(8)
        x, y, w, h = metrics(p.pid)
        log('window_metrics', x=x, y=y, w=w, h=h)
        gui('click', x + 500, y + 300)
        time.sleep(.5)
        gui('click', x + 500, y + 300)
        time.sleep(.8)
        try:
            gui('activate', p.pid)
        except Exception as e:
            log('activate_error', error=str(e))
        gui('key', 48)
        time.sleep(.5)
        gui('key', 36)
        time.sleep(2.0)
        dismiss_notice(2)
        time.sleep(18)
        shot('10-pre-session.png')

        for attempt in range(1, 13):
            x, y, w, h = metrics(p.pid)
            dismiss_notice(1)
            # Same new-session click path as the fleet56 serialized probe.
            gui('click', x + 118, y + 113)
            time.sleep(.4)
            gui('click', x + 118, y + 113)
            time.sleep(9)
            before = shot('probe-before.png')
            sig_before = crop_sig(before, x + w - 380, y, x + w, y + h)
            gui('key', 38, 'command down')  # command-J
            time.sleep(1.6)
            after = shot('probe-after.png')
            sig_after = crop_sig(after, x + w - 380, y, x + w, y + h)
            changed = sig_before != sig_after
            log('dock_probe', attempt=attempt, changed=changed)
            if changed:
                (RUN / '11-start-guide.png').write_bytes(after)
                log('start_guide_screenshot', file='11-start-guide.png', sha256=hashlib.sha256(after).hexdigest(), bytes=len(after), screenshot_at=utc())
                session_opened = True
                break
        for probe in [RUN / 'probe-before.png', RUN / 'probe-after.png']:
            try:
                probe.unlink()
            except FileNotFoundError:
                pass

        if session_opened:
            x, y, w, h = metrics(p.pid)
            srcpng = RUN / '11-start-guide.png'
            # Broad right-dock crop and tight shortcut-chip crop; coordinates are relative to the live window.
            crop_file(srcpng, RUN / '11-cards-zoom.png', max(0, x + w - 520), y + 250, min(1600, x + w - 10), min(1200, y + 650), scale=2)
            crop_file(srcpng, RUN / '11-files-chip-zoom.png', max(0, x + w - 190), y + 300, min(1600, x + w - 20), min(1200, y + 390), scale=4)
            mx = x + w - 150
            my = round(y + h * 0.62)
            gui('click', mx, my)
            time.sleep(.8)
            shot('12-more-click.png')
        else:
            shot('11-start-guide-unopened.png')
            log('dock_never_opened')
        log('runtime_complete', opened=session_opened)
    finally:
        if p and p.poll() is None:
            try:
                gui('activate', p.pid)
                gui('key', 12, 'command down')  # command-Q
                time.sleep(1.2)
            except Exception:
                pass
        if p and p.poll() is None:
            try:
                os.killpg(os.getpgid(p.pid), signal.SIGTERM)
                log('terminated')
            except Exception as e:
                log('terminate_error', error=str(e))
        try:
            try:
                (LOCK / 'owner').unlink()
            except FileNotFoundError:
                pass
            LOCK.rmdir()
            log('ui_lock_released')
        except Exception as e:
            log('lock_release_error', error=str(e))
        for name in ['home', 'instance', 'user-data', 'workspace']:
            try:
                shutil.rmtree(RUN / name)
            except Exception:
                time.sleep(2)
                try:
                    shutil.rmtree(RUN / name)
                except Exception:
                    pass
    print(json.dumps({'status': 'done', 'opened': session_opened}))


if __name__ == '__main__':
    main()
