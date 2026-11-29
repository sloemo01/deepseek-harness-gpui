#!/usr/bin/env python3
"""Serialized runtime driver for fleet44 slash-enter-execution-residual.

Mutable profile/runtime state is confined to /tmp/dsh44-slash-enter-runtime and removed in
finally. The artifact receives only screenshots, small logs, action JSONL, and session-event JSON.
"""
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/slash-enter-execution-residual')
TMP = pathlib.Path('/tmp/dsh44-slash-enter-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
UI = OUT / 'ui-driver.swift'
FIND_WINDOW = OUT / 'find-window.swift'
ACTIONS = OUT / 'logs/runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
SESSION_INSPECT = OUT / 'logs/session-inspection.json'
SESSION_JSONL = OUT / 'logs/latest-session.jsonl'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def osa(script):
    result = run(['osascript', '-e', script])
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()


def swift(script, *args):
    result = run(['swift', str(script), *map(str, args)], timeout=15)
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()


def ui(*args):
    result = run(['/tmp/dsh44-slash-ui-driver', *map(str, args)], timeout=10)
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()


def activate(pid):
    osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')


def metrics(pid):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    vals = tuple(int(float(v)) for v in osa(script).split(','))
    log('window_metrics', x=vals[0], y=vals[1], w=vals[2], h=vals[3])
    return vals


def click_rel(pid, rx, ry, name):
    x, y, w, h = metrics(pid)
    px = round(x + w * rx)
    py = round(y + h * ry)
    log('click', name=name, rx=rx, ry=ry, x=px, y=py)
    ui('click', px, py)


def click_abs(x, y, name):
    log('click', name=name, x=round(x, 1), y=round(y, 1))
    ui('click', x, y)


def key(code, *mods):
    log('key', code=code, mods=list(mods))
    if mods:
        using = ' using {' + ','.join(mods) + '}'
        osa(f'tell application "System Events" to key code {int(code)}{using}')
    else:
        ui('key', int(code))


def type_text(text):
    log('type', chars=len(text), text=text)
    ui('type', text)


def shot(name, pid):
    path = OUT / 'screenshots' / name
    path.parent.mkdir(parents=True, exist_ok=True)
    found = run(['/tmp/dsh44-slash-find-window', str(pid)], timeout=10)
    first = (found.stdout.splitlines() or [''])[0]
    window_id = first.split('|')[0] if '|' in first else ''
    if window_id:
        subprocess.run(['/usr/sbin/screencapture', '-x', '-o', '-l' + window_id, str(path)], check=True)
    else:
        subprocess.run(['/usr/sbin/screencapture', '-x', str(path)], check=True)
    data = path.read_bytes()
    entry = {'file': f'screenshots/{name}', 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'window_id': window_id, 'captured_at': utc()}
    log('screenshot', **entry)
    return entry


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    binary = pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh-gpui')
    data = binary.read_bytes()
    sha = hashlib.sha256(data).hexdigest()
    expected = manifest['binaries']['dsh-gpui']
    return manifest, binary, {
        'sha256': sha,
        'expected_sha256': expected['sha256'],
        'sha256_match': sha == expected['sha256'],
        'size': len(data),
        'expected_size': expected['size'],
        'size_match': len(data) == expected['size'],
        'candidate_commit_match': manifest.get('candidate_commit') == '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1',
    }


def prepare_profile():
    shutil.rmtree(TMP, ignore_errors=True)
    project = TMP / 'project'
    home = TMP / 'home'
    workspace = TMP / 'workspace'
    runtime = TMP / 'runtime'
    for path in (project, home, workspace, TMP / 'instance', TMP / 'user-data', runtime):
        path.mkdir(parents=True, exist_ok=True)
    (runtime / 'package.json').write_text('{"name":"dsh44-slash-enter-runtime-probe","private":true,"dependencies":{}}\n')
    settings = project / 'desktop-backend/settings.json'
    settings.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(OUT / 'seed-settings.json', settings)
    wid = '33333333-4444-4333-8444-777777777777'
    records = project / 'desktop-backend/workspace/records'
    records.mkdir(parents=True, exist_ok=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({
        'path': str(workspace.resolve()),
        'title': 'slash-enter-isolated-workspace',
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


def inspect_sessions(label):
    root = TMP / 'project/desktop-backend/sessions'
    files = sorted(root.glob('**/session.v4.jsonl.zstd'), key=lambda p: p.stat().st_mtime) if root.exists() else []
    result = {'label': label, 'inspected_at': utc(), 'sessions': len(files), 'path': None, 'events': 0, 'command_runs': [], 'command_dones': [], 'user_messages': [], 'errors': []}
    if not files:
        log('inspect_sessions', **result)
        return result
    src = files[-1]
    proc = subprocess.run(['zstd', '-dc', str(src)], capture_output=True)
    if proc.returncode:
        result['errors'].append(proc.stderr.decode(errors='replace'))
        log('inspect_sessions', **result)
        return result
    lines = proc.stdout.decode(errors='replace').splitlines()
    SESSION_JSONL.write_text('\n'.join(lines) + '\n')
    result.update({'path': str(src), 'events': len(lines)})
    for number, line in enumerate(lines, 1):
        try:
            event = json.loads(line)
        except Exception:
            continue
        typ = event.get('type')
        data = event.get('data') or {}
        if typ == 'command/run':
            result['command_runs'].append({'line': number, 'name': data.get('name'), 'args': data.get('args'), 'commandId': data.get('commandId'), 'source': data.get('source'), 'raw': data})
        elif typ == 'command/done':
            result['command_dones'].append({'line': number, 'commandId': data.get('commandId'), 'status': data.get('status'), 'kind': data.get('kind'), 'error': data.get('error'), 'raw': data})
        elif typ == 'agent/inbox/spliced':
            for item in data.get('inserted') or []:
                if item.get('role') == 'user':
                    text = ''.join(part.get('text', '') for part in item.get('content') or [] if isinstance(part, dict))
                    result['user_messages'].append({'line': number, 'text': text, 'source': item.get('source')})
    SESSION_INSPECT.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    log('inspect_sessions', label=label, sessions=result['sessions'], events=result['events'], command_runs=result['command_runs'], command_dones=result['command_dones'], user_messages=result['user_messages'])
    return result


def cleanup_processes(root_pid):
    try:
        os.killpg(root_pid, signal.SIGTERM)
    except Exception:
        pass
    time.sleep(1.0)
    ps = run(['ps', '-axo', 'pid=,args=']).stdout.splitlines()
    needle = str(TMP)
    for line in ps:
        parts = line.strip().split(None, 1)
        if len(parts) == 2 and needle in parts[1]:
            try:
                os.kill(int(parts[0]), signal.SIGKILL)
            except Exception:
                pass


def trim_log(path, keep=160_000):
    if path.exists() and path.stat().st_size > keep:
        data = path.read_bytes()[-keep:]
        path.write_bytes(b'[truncated to final bytes by validation lane]\n' + data)


def main():
    for directory in (OUT / 'logs', OUT / 'screenshots'):
        directory.mkdir(parents=True, exist_ok=True)
    if ACTIONS.exists():
        ACTIONS.unlink()
    manifest, binary, verification = verify_binary()
    if not all((verification['sha256_match'], verification['size_match'], verification['candidate_commit_match'])):
        raise SystemExit('binary verification failed')
    prepare_profile()
    stdout_path = OUT / 'logs/dsh-gpui.stdout.log'
    stderr_path = OUT / 'logs/dsh-gpui.stderr.log'
    stdout = stdout_path.open('wb')
    stderr = stderr_path.open('wb')
    env = os.environ.copy()
    env.pop('DSH_DESKTOP_RUNTIME_DIR', None)
    env.update({
        'DSH_HOME': str(TMP / 'home'),
        'DSH_RUNTIME_DIR': str(TMP / 'runtime'),
        'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
        'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
        'DSH_DESKTOP_USER_DATA_DIR': str(TMP / 'user-data'),
    })
    launched_at = utc()
    proc = subprocess.Popen([str(binary)], cwd=str((TMP / 'workspace').resolve()), env=env, stdout=stdout, stderr=stderr, start_new_session=True)
    screenshots = []
    inspections = {}
    summary = {
        'lane': 'slash-enter-execution-residual',
        'candidate_commit': manifest['candidate_commit'],
        'central_commit': manifest['central_commit'],
        'binary': str(binary),
        'binary_built_at': manifest['built_at'],
        'binary_verification': verification,
        'launched_at': launched_at,
        'pid': proc.pid,
    }
    log('launch', pid=proc.pid, binary=str(binary), binary_built_at=manifest['built_at'], launched_at=launched_at)
    try:
        time.sleep(1.0)
        try:
            activate(proc.pid)
            log('activate', pid=proc.pid)
        except Exception as exc:
            log('activate_error', error=str(exc))
        deadline = time.time() + 45
        ready = False
        while time.time() < deadline:
            text = stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in text:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(0.3)
        summary['backend_ready'] = ready
        summary['backend_ready_at'] = utc() if ready else None
        log('backend_ready', ready=ready, exit=proc.poll())
        screenshots.append(shot('00-backend-ready.png', proc.pid))
        if ready:
            # Cmd-N creates/connects the blank workspace session.
            key(45, 'command down')
            time.sleep(3.0)
            screenshots.append(shot('01-blank-session.png', proc.pid))
            inspections['initial'] = inspect_sessions('initial')

            # Warm and visually catalog the slash menu.
            click_rel(proc.pid, 0.38, 0.43, 'hero-composer')
            type_text('/')
            time.sleep(0.9)
            screenshots.append(shot('02-slash-menu-catalog.png', proc.pid))
            key(53)  # escape closes the menu; remove the probe slash afterwards
            time.sleep(0.2)
            key(0, 'command down')
            time.sleep(0.1)
            key(51)
            time.sleep(0.2)

            # Warm-catalog typed input command: must execute as a command, never as a literal prompt.
            type_text('/goal typed positive probe')
            time.sleep(0.4)
            key(36)
            time.sleep(1.8)
            screenshots.append(shot('03-after-typed-goal-enter.png', proc.pid))
            inspections['typed_goal'] = inspect_sessions('typed_goal')

            # Menu Enter on a highlighted input command claims/rewrites but must not execute yet.
            # Focus remains in the resident composer across submit/clear; clicking a
            # guessed coordinate after the hero switches to docked layout can defocus it.
            type_text('/go')
            time.sleep(0.6)
            screenshots.append(shot('04-menu-go-before-enter.png', proc.pid))
            key(36)
            time.sleep(0.7)
            screenshots.append(shot('05-after-menu-enter-claim.png', proc.pid))
            inspections['menu_claim'] = inspect_sessions('menu_claim')

            # A slash token inside claimed arguments must not reopen slash completion. Candidate
            # static reading predicts that it does; capture whether the first Enter dispatches.
            type_text('use /plan')
            time.sleep(0.6)
            screenshots.append(shot('06-claimed-args-slash.png', proc.pid))
            key(36)
            time.sleep(0.8)
            screenshots.append(shot('07-after-claimed-arg-enter.png', proc.pid))
            inspections['claimed_arg_first_enter'] = inspect_sessions('claimed_arg_first_enter')
            key(53)
            time.sleep(0.2)
            key(36)
            time.sleep(1.8)
            screenshots.append(shot('08-after-escape-second-enter.png', proc.pid))
            inspections['claimed_arg_second_enter'] = inspect_sessions('claimed_arg_second_enter')

            # No matching rows: Enter must pass through to ordinary submission adjudication.
            key(0, 'command down')
            time.sleep(0.1)
            key(51)
            time.sleep(0.2)
            type_text('/z')
            time.sleep(0.7)
            screenshots.append(shot('09-no-match-before-enter.png', proc.pid))
            key(125)  # down: empty-row menu keyboard probe
            time.sleep(0.2)
            key(36)
            time.sleep(1.5)
            screenshots.append(shot('10-after-no-match-enter.png', proc.pid))
            inspections['no_match_enter'] = inspect_sessions('no_match_enter')

            # Bare no-input command, menu dismissed first so this is typed dispatch rather than menu pick.
            key(0, 'command down')
            time.sleep(0.1)
            key(51)
            time.sleep(0.2)
            type_text('/compact')
            time.sleep(0.5)
            screenshots.append(shot('11-compact-menu-before-escape.png', proc.pid))
            key(53)
            time.sleep(0.25)
            key(36)
            time.sleep(2.0)
            screenshots.append(shot('12-after-typed-compact-enter.png', proc.pid))
            inspections['typed_compact'] = inspect_sessions('typed_compact')
    except Exception as exc:
        summary['drive_error'] = str(exc)
        log('drive_error', error=str(exc))
    finally:
        log('finish_begin', pid=proc.pid)
        try:
            activate(proc.pid)
            key(12, 'command down')
        except Exception:
            pass
        time.sleep(1.8)
        if proc.poll() is None:
            cleanup_processes(proc.pid)
        try:
            stdout.close()
            stderr.close()
        except Exception:
            pass
        trim_log(stderr_path)
        trim_log(stdout_path)
        inspections['final'] = inspect_sessions('final')
        shutil.rmtree(TMP, ignore_errors=True)
        summary['finished_at'] = utc()
        summary['process_exit'] = proc.poll()
        summary['runtime_state_removed'] = not TMP.exists()
        summary['screenshots'] = screenshots
        summary['inspections'] = inspections
        SUMMARY.write_text(json.dumps(summary, indent=2, sort_keys=True) + '\n')
        log('finish', exit=proc.poll(), runtime_state_removed=not TMP.exists())
    print(json.dumps(summary, sort_keys=True))


if __name__ == '__main__':
    main()
