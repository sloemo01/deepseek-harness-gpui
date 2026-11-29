#!/usr/bin/env python3
"""Stepwise runtime controller for fleet44 attachment-picker-chips.
Keeps only screenshots/logs/JSON in the artifact directory; isolated runtime state is deleted by finish."""
import base64
import datetime
import hashlib
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import time
import zlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/attachment-picker-chips')
TMP = pathlib.Path('/tmp/dsh44-attachment-picker-chips-runtime')
LOCK = pathlib.Path('/tmp/dsh44-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
STATE = ART / 'runtime-state.json'
ACTIONS = ART / 'runtime-actions.jsonl'
COMMIT = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
DSH = pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh')
GPUI = pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh-gpui')
GUI = ART / 'macgui.py'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def log(action, **kw):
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


def state():
    return json.loads(STATE.read_text()) if STATE.exists() else {}


def write_state(**kw):
    cur = state()
    cur.update(kw)
    STATE.write_text(json.dumps(cur, indent=2, sort_keys=True))


def pid():
    return int(state()['pid'])


def metrics():
    return tuple(int(x) for x in gui('metrics', pid()).split(','))


def rel(rx, ry):
    x, y, w, h = metrics()
    return round(x + w * rx), round(y + h * ry)


def shot(name, region=None):
    path = ART / name
    gui('activate', pid())
    if region:
        x, y, w, h = metrics()
        rx, ry, rw, rh = region
        gui('shotregion', path, x + w * rx, y + h * ry, w * rw, h * rh)
    else:
        gui('shot', path)
    data = path.read_bytes()
    entry = {'file': name, 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data), 'screenshot_timestamp': utc(), 'region': region}
    shots = state().get('screenshots', [])
    shots.append(entry)
    write_state(screenshots=shots)
    log('screenshot', **entry)


def png_fixture(path, width=320, height=200):
    # Deterministic RGB noise-like gradient compressed as a valid PNG. Kept in /tmp, never copied to artifacts.
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            row.extend(((x * 37 + y * 11) % 256, (x * 5 + y * 29) % 256, (x * 17 + y * 7) % 256))
        rows.append(bytes(row))
    raw = b''.join(rows)
    def chunk(kind, data):
        return len(data).to_bytes(4, 'big') + kind + data + zlib.crc32(kind + data).to_bytes(4, 'big')
    data = b'\x89PNG\r\n\x1a\n'
    data += chunk(b'IHDR', width.to_bytes(4, 'big') + height.to_bytes(4, 'big') + bytes([8, 2, 0, 0, 0]))
    data += chunk(b'IDAT', zlib.compress(raw, 1))
    data += chunk(b'IEND', b'')
    path.write_bytes(data)


def prepare():
    if TMP.exists():
        shutil.rmtree(TMP)
    home = TMP / 'isolated-home'
    instance = TMP / 'instance'
    userdata = TMP / 'user-data'
    workspace = TMP / 'workspace'
    fixtures = TMP / 'fixtures'
    for p in (home, instance, userdata, workspace, fixtures):
        p.mkdir(parents=True)
    backend = home / 'profiles/desktop/desktop-backend'
    backend.mkdir(parents=True)
    shutil.copy2(ART / 'seed-settings.json', backend / 'settings.json')
    wid = '21111111-2222-4333-8444-555555555555'
    records = backend / 'workspace/records'
    records.mkdir(parents=True)
    now = utc()
    (records / f'{wid}.json').write_text(json.dumps({'path': str(workspace), 'title': 'attachment-picker-isolated-workspace', 'sessionIds': [], 'createdAt': now, 'updatedAt': now}, indent=2))
    (backend / 'workspace/global.json').write_text(json.dumps({'initialized': True, 'defaultWorkspaceId': wid, 'workspaceIds': [wid], 'archivedSessionIds': [], 'pinnedSessionIds': []}, indent=2))
    png_fixture(fixtures / 'fleet44-picker-image.png')
    (fixtures / 'fleet44-picker-notes.pdf').write_bytes(b'%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n% small validation fixture\n' + b'x' * 262144)
    return home, instance, userdata, workspace, fixtures


def summarize_sessions():
    sroot = TMP / 'isolated-home/profiles/desktop/desktop-backend/sessions'
    files = sorted(sroot.glob('**/session.v4.jsonl*'), key=lambda p: p.stat().st_mtime) if sroot.exists() else []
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
    counts = {}
    content_types = []
    user_texts = []
    attachment_events = []
    for e in events:
        t = e.get('type', '?')
        counts[t] = counts.get(t, 0) + 1
        text = json.dumps(e, sort_keys=True)
        if 'attachment' in text or 'receipt' in text or 'image' in text:
            attachment_events.append(e)
        d = e.get('data') or {}
        if t == 'agent/inbox/spliced':
            for row in d.get('inserted') or []:
                if row.get('role') == 'user':
                    content_types.append([c.get('type') for c in row.get('content', [])])
                    user_texts.append(''.join(c.get('text', '') for c in row.get('content', []) if c.get('type') == 'text'))
    summary = {'source_in_temporary_profile': source, 'event_count': len(events), 'event_counts': counts, 'user_content_types': content_types, 'user_texts': user_texts, 'attachment_related_event_count': len(attachment_events)}
    raw = '\n'.join(json.dumps(e, separators=(',', ':')) for e in attachment_events[-80:])
    if raw:
        (ART / 'runtime-attachment-events.jsonl').write_text(raw + '\n')
    (ART / 'runtime-session-summary.json').write_text(json.dumps(summary, indent=2, sort_keys=True))
    log('session_summary', **summary)


def begin():
    manifest = json.loads(MANIFEST.read_text())
    if manifest.get('candidate_commit') != COMMIT or manifest.get('validation_head') != COMMIT:
        raise SystemExit('manifest commit mismatch')
    pre = {'checked_utc': utc(), 'manifest': str(MANIFEST), 'built_at': manifest.get('built_at'), 'binaries': {}}
    for name, binary in [('dsh', DSH), ('dsh-gpui', GPUI)]:
        entry = manifest['binaries'][name]
        actual = sha(binary)
        pre['binaries'][name] = {'path': str(binary), 'sha256': actual, 'sha256_matches': actual == entry['sha256'], 'size': binary.stat().st_size, 'size_matches': binary.stat().st_size == entry['size'], 'mtime_epoch': binary.stat().st_mtime, 'manifest_mtime': entry['mtime']}
        if actual != entry['sha256']:
            raise SystemExit(f'{name} sha mismatch')
    (ART / 'runtime-preflight.json').write_text(json.dumps(pre, indent=2, sort_keys=True))
    try:
        LOCK.mkdir()
    except FileExistsError:
        owner = (LOCK / 'owner').read_text(errors='replace') if (LOCK / 'owner').exists() else 'unknown'
        log('lock_busy', owner=owner)
        raise SystemExit('runtime lock busy: ' + owner)
    (LOCK / 'owner').write_text(f'lane=attachment-picker-chips\npid={os.getpid()}\nacquired={utc()}\n')
    log('lock_acquired')
    home, instance, userdata, workspace, fixtures = prepare()
    env = os.environ.copy()
    env.update({
        'HOME': str(home),
        'DSH_HOME': str(home),
        'DSH_DESKTOP_INSTANCE_DIR': str(instance),
        'DSH_DESKTOP_USER_DATA_DIR': str(userdata),
        'DSH_DESKTOP_HOST': str(DSH),
        'DSH_BROWSER_MODEL': 'nvidia/nemotron-3-ultra-550b-a55b',
    })
    out = (ART / 'dsh-gpui.stdout.log').open('wb')
    err = (ART / 'dsh-gpui.stderr.log').open('wb')
    launch = utc()
    proc = subprocess.Popen([str(GPUI)], cwd=str(workspace), env=env, stdout=out, stderr=err, start_new_session=True)
    write_state(pid=proc.pid, launch_timestamp=launch, binary=str(GPUI), binary_built_at=manifest.get('built_at'), fixtures={'image': str(fixtures / 'fleet44-picker-image.png'), 'pdf': str(fixtures / 'fleet44-picker-notes.pdf')}, finished=False)
    log('launch', pid=proc.pid, launch_timestamp=launch, binary=str(GPUI), binary_built_at=manifest.get('built_at'))
    deadline = time.time() + 100
    ready = False
    while time.time() < deadline:
        text = (ART / 'dsh-gpui.stderr.log').read_text(errors='replace') if (ART / 'dsh-gpui.stderr.log').exists() else ''
        if 'backend Ready' in text:
            ready = True
            break
        if proc.poll() is not None:
            break
        time.sleep(.25)
    write_state(backend_ready=ready, backend_ready_timestamp=utc(), exit_after_boot=proc.poll())
    log('backend_ready', ready=ready, exit=proc.poll())
    time.sleep(1.2)
    shot('00-hero.png')
    print(json.dumps(state()))


def clickrel(rx, ry, label):
    x, y = rel(float(rx), float(ry))
    log('click', label=label, rx=float(rx), ry=float(ry), x=x, y=y)
    gui('click', x, y)


def picker(path):
    log('picker_open_path_start', path=path)
    gui('key', 5, 'command down', 'shift down')
    time.sleep(.5)
    gui('type', path)
    log('picker_path_typed', path=path)
    gui('key', 36)
    time.sleep(.7)
    shot('zz-picker-after-path-enter.png')
    gui('key', 36)
    log('picker_confirm_enter_sent')
    time.sleep(.35)


def finish():
    st = state()
    summarize_sessions()
    p = st.get('pid')
    if p:
        try:
            os.killpg(int(p), signal.SIGTERM)
            log('process_group_terminated', pid=p)
            time.sleep(1.5)
        except ProcessLookupError:
            pass
        except Exception as e:
            log('terminate_error', error=str(e))
        try:
            os.killpg(int(p), signal.SIGKILL)
        except Exception:
            pass
    try:
        (LOCK / 'owner').unlink(missing_ok=True)
        LOCK.rmdir()
        log('lock_released')
    except Exception as e:
        log('lock_release_error', error=str(e))
    shutil.rmtree(TMP, ignore_errors=True)
    write_state(finished=True, finished_timestamp=utc())
    print(json.dumps(state()))


def main():
    cmd = sys.argv[1]
    if cmd == 'begin': begin()
    elif cmd == 'shot': shot(sys.argv[2])
    elif cmd == 'shotregion': shot(sys.argv[2], tuple(map(float, sys.argv[3:7])))
    elif cmd == 'clickrel': clickrel(sys.argv[2], sys.argv[3], sys.argv[4])
    elif cmd == 'type': log('type', text=sys.argv[2], chars=len(sys.argv[2])); gui('type', sys.argv[2])
    elif cmd == 'key': log('key', code=sys.argv[2], mods=sys.argv[3:]); gui('key', sys.argv[2], *sys.argv[3:])
    elif cmd == 'picker': picker(sys.argv[2])
    elif cmd == 'metrics': print(metrics())
    elif cmd == 'activate': gui('activate', pid())
    elif cmd == 'finish': finish()
    else: raise SystemExit('unknown command')


if __name__ == '__main__':
    main()
