#!/usr/bin/env python3
"""Runtime probe for fleet50 composer-submit-draft-paste.

Uses only the manifest-described fleet50 binary. Mutable app/profile state lives in
/tmp/dsh50-composer-submit-draft-paste-runtime and is removed before exit. The shared
runtime lock is held for every launched app process and GUI interaction.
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

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/composer-submit-draft-paste')
TMP = pathlib.Path('/tmp/dsh50-composer-submit-draft-paste-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
LOCK = pathlib.Path('/tmp/dsh50-runtime-lock')
GUI = ART / 'macgui.py'
ACTIONS = ART / 'logs/runtime-actions.jsonl'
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
    try:
        gui('activate', pid)
    except Exception as e:
        log('activate_before_click_error', label=label, error=str(e))
    # The first synthetic click can be consumed as window activation on macOS;
    # the second is the composer focus gesture measured by this probe.
    gui('click', x, y)
    time.sleep(.22)
    gui('click', x, y)
    time.sleep(.12)


def key(code, *mods):
    log('key', code=code, mods=list(mods))
    gui('key', code, *mods)


def type_text(text, label):
    log('type', label=label, chars=len(text), text=text)
    gui('type', text)


def set_clipboard(text, label):
    p = subprocess.run(['pbcopy'], input=text.encode('utf-8'))
    log('set_clipboard', label=label, chars=len(text), utf8_hex=text.encode('utf-8').hex(), returncode=p.returncode)


def shot(pid, name):
    path = ART / 'screenshots' / name
    path.parent.mkdir(parents=True, exist_ok=True)
    gui('shot', path)
    data = path.read_bytes()
    entry = {'file': f'screenshots/{name}', 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'taken_utc': utc()}
    log('screenshot', **entry)
    return entry


def acquire_lock(wait_seconds=600):
    deadline = time.time() + wait_seconds
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
            (LOCK / 'owner').write_text(f'lane=composer-submit-draft-paste\npid={os.getpid()}\nacquired={utc()}\n')
            (LOCK / 'pid').write_text(str(os.getpid()))
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.01)
    log('runtime_lock_timeout')
    return False


def release_lock():
    try:
        (LOCK / 'owner').unlink(missing_ok=True)
        (LOCK / 'pid').unlink(missing_ok=True)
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
    wid = '33333333-4444-4333-8444-777777777777'
    records = project / 'desktop-backend/workspace/records'
    records.mkdir(parents=True, exist_ok=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({
        'path': str(workspace.resolve()),
        'title': 'composer-submit-draft-paste-isolated-workspace',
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
    (runtime / 'package.json').write_text('{"name":"dsh-fleet50-composer-runtime-probe","private":true,"dependencies":{}}\n')


def summarize_sessions():
    roots = [TMP / 'project/desktop-backend/sessions', TMP / 'home/profiles/desktop/desktop-backend/sessions']
    files = []
    for root in roots:
        if root.exists():
            files.extend(root.glob('**/session.v4.jsonl*'))
    files = sorted(files, key=lambda p: p.stat().st_mtime)
    events = []
    source = ''
    for src in files[-1:]:
        source = str(src)
        try:
            if src.suffix == '.zstd':
                z = subprocess.run(['zstd', '-d', '-c', str(src)], capture_output=True)
                data = z.stdout.decode(errors='replace')
            else:
                data = src.read_text(errors='replace')
            for line in data.splitlines():
                try:
                    events.append(json.loads(line))
                except Exception:
                    pass
        except Exception as e:
            log('session_read_error', error=str(e), source=source)
    user = []
    counts = {}
    for e in events:
        t = e.get('type', '?')
        counts[t] = counts.get(t, 0) + 1
        d = e.get('data') or {}
        if t == 'agent/inbox/spliced':
            for row in d.get('inserted') or []:
                if row.get('role') == 'user':
                    user.append(''.join(c.get('text', '') for c in row.get('content', []) if c.get('type') == 'text'))
    summary = {'source_in_temporary_profile': source, 'event_count': len(events), 'event_counts': counts, 'user_texts': user, 'user_texts_hex': [x.encode('utf-8').hex() for x in user]}
    (ART / 'runtime-session-summary.json').write_text(json.dumps(summary, indent=2, sort_keys=True) + '\n')
    raw = '\n'.join(json.dumps(e, separators=(',', ':'), ensure_ascii=False) for e in events)
    if len(raw.encode('utf-8')) < 300000:
        (ART / 'logs/runtime-session-events.jsonl').write_text(raw + '\n', encoding='utf-8')
        summary['copied_raw'] = True
    else:
        summary['copied_raw'] = False
    log('session_summary', **{k: v for k, v in summary.items() if k != 'event_counts'})
    return summary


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
    binary = pathlib.Path('/Users/devin/dsh-fleet50-runtime/dsh-gpui')
    verification = {
        'manifest_candidate_commit': manifest.get('candidate_commit'),
        'candidate_commit_matches': manifest.get('candidate_commit') == COMMIT,
        'binary_built_at': manifest.get('built_at'),
        'sha256': sha(binary),
        'manifest_sha256': manifest['binaries']['dsh-gpui']['sha256'],
        'sha256_matches': sha(binary) == manifest['binaries']['dsh-gpui']['sha256'],
        'mtime_epoch': binary.stat().st_mtime,
        'verified_at': utc(),
    }
    result['binary_verification'] = verification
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
        time.sleep(1)
        try:
            gui('activate', proc.pid)
        except Exception as e:
            log('activate_error', error=str(e))
        result['screenshots'].append(shot(proc.pid, '00-boot.png'))

        # Start a session/hero composer if the restored workspace did not already open one.
        key(45, 'command down')  # Cmd+N
        time.sleep(1.6)
        result['screenshots'].append(shot(proc.pid, '01-hero.png'))

        # Plain paste insertion: CRLF/CR normalize to visible separate lines.
        click_rel(proc.pid, .37, .54, 'hero-composer')
        set_clipboard('paste_alpha\r\npaste_beta\rpaste_gamma', 'line-ending-paste')
        key(9, 'command down')  # Cmd+V
        time.sleep(.5)
        result['screenshots'].append(shot(proc.pid, '02-paste-line-endings.png'))
        key(0, 'command down')
        key(51)
        time.sleep(.25)

        # Unicode placeholder paste, then submit. The local echo/session log lets us
        # determine whether U+FFFC/U+E100 survived the integrated paste path.
        click_rel(proc.pid, .37, .54, 'hero-composer-unicode')
        unicode_probe = 'A\uFFFC\uE100B'
        set_clipboard(unicode_probe, 'unicode-placeholder-paste')
        key(9, 'command down')
        time.sleep(.25)
        result['screenshots'].append(shot(proc.pid, '03-unicode-before-submit.png'))
        key(36)
        time.sleep(1.4)
        result['screenshots'].append(shot(proc.pid, '04-unicode-after-submit.png'))

        # In-flight mutation probe: submit a fresh ordinary draft and immediately type drift.
        # This is best-effort timing evidence; static evidence is authoritative if the host
        # admission settles faster than the synthetic keystrokes.
        key(45, 'command down')
        time.sleep(1.2)
        click_rel(proc.pid, .37, .54, 'hero-composer-freeze')
        type_text('FLEET50 freeze probe', 'freeze-draft')
        log('freeze_probe_submit_then_type')
        gui('burst-freeze')
        time.sleep(.18)
        result['screenshots'].append(shot(proc.pid, '05-freeze-180ms.png'))
        time.sleep(1.4)
        result['screenshots'].append(shot(proc.pid, '06-freeze-1580ms.png'))

        result['session_summary'] = summarize_sessions()
        result['steps']['completed_actions'] = True
        result['runtime_status'] = 'completed'
    except Exception as e:
        result['runtime_status'] = 'error'
        result['error'] = str(e)
        log('fatal', error=str(e))
    finally:
        cleanup_process_tree(proc)
        release_lock()
        shutil.rmtree(TMP, ignore_errors=True)
        result['finished_utc'] = utc()
        (ART / 'runtime-results.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    return result


if __name__ == '__main__':
    print(json.dumps(main(), indent=2, sort_keys=True))
