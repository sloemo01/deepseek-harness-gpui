#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/double-escape-cancel-residual')
TMP = pathlib.Path('/tmp/dsh48-double-escape-cancel-residual')
LOCK = pathlib.Path('/tmp/dsh48-runtime-lock')
GUI = ART / 'macgui.py'
BIN = pathlib.Path('/Users/devin/dsh-fleet48-runtime/dsh-gpui')
DSH = pathlib.Path('/Users/devin/dsh-fleet48-runtime/dsh')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet48-runtime/build-manifest.json')
ACTIONS = ART / 'runtime-actions.jsonl'
PROMPT = 'ESCAPETEST WRITE EVERY INTEGER FROM 1 THROUGH 20000 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY DO NOT USE TOOLS'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def log(action, **kw):
    with ACTIONS.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'action': action, **kw}, sort_keys=True) + '\n')


def sha(path):
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()


def gui(*args, timeout=20):
    r = subprocess.run(['python3', str(GUI), *map(str, args)], text=True, capture_output=True, timeout=timeout)
    if r.returncode:
        raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()


def metrics(pid):
    raw = gui('metrics', pid).strip().strip('(){}')
    return tuple(int(float(x.strip())) for x in raw.split(','))


def rel(pid, rx, ry):
    x, y, w, h = metrics(pid)
    return round(x + w * rx), round(y + h * ry)


def clickrel(pid, rx, ry, label):
    x, y = rel(pid, rx, ry)
    log('click', label=label, x=x, y=y, rx=rx, ry=ry)
    gui('click', x, y)
    return x, y


def type_text(text, label):
    log('type', label=label, text=text)
    gui('type', text, timeout=30)


def enter(label):
    log('enter', label=label)
    gui('key', 36)


def escape(label):
    log('escape_before', label=label)
    gui('key', 53)
    log('escape_after', label=label)


def shot(pid, name):
    x, y, w, h = metrics(pid)
    raw = ART / (name + '.png')
    out = subprocess.run(['swift', str(ART / 'find-window.swift'), str(pid)], text=True, capture_output=True)
    wid = (out.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture', '-x', '-o', '-l' + wid, str(raw)], check=True)
    else:
        gui('shotregion', raw, x, y, w, h)
    data = raw.read_bytes() if raw.exists() else b''
    log('screenshot', file=name + '.png', sha256=hashlib.sha256(data).hexdigest(), bytes=len(data), window=[x, y, w, h], window_id=wid)


def descendants(root):
    rows = []
    for line in subprocess.run(['ps', '-axo', 'pid=,ppid='], text=True, capture_output=True).stdout.splitlines():
        try:
            pid, ppid = map(int, line.split()[:2])
            rows.append((pid, ppid))
        except Exception:
            pass
    children = {}
    for pid, ppid in rows:
        children.setdefault(ppid, []).append(pid)
    out, stack = [], [root]
    while stack:
        pid = stack.pop()
        for child in children.get(pid, []):
            out.append(child)
            stack.append(child)
    return out


def kill_tree(pid):
    ids = descendants(pid) + [pid]
    log('kill_tree', pids=ids)
    for target in ids:
        try:
            os.kill(target, signal.SIGTERM)
        except (ProcessLookupError, PermissionError):
            pass
    time.sleep(1.2)
    for target in ids:
        try:
            os.kill(target, 0)
            os.kill(target, signal.SIGKILL)
        except (ProcessLookupError, PermissionError, OSError):
            pass


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    rows = {}
    for name, path in [('dsh', DSH), ('dsh-gpui', BIN)]:
        st = path.stat()
        actual = sha(path)
        rows[name] = {
            'path': str(path), 'sha256': actual, 'size': st.st_size,
            'mtime_epoch': st.st_mtime, 'manifest': manifest['binaries'].get(name),
        }
        rows[name]['sha256_matches'] = actual == manifest['binaries'][name]['sha256']
        rows[name]['size_matches'] = st.st_size == manifest['binaries'][name]['size']
    rows['manifest_candidate_commit'] = manifest.get('candidate_commit')
    rows['manifest_built_at'] = manifest.get('built_at')
    rows['exact_commit_matches'] = manifest.get('candidate_commit') == '95f4830e7a686e3877023d3e25579d64674e42f2'
    rows['verified_at'] = utc()
    (ART / 'binary-verification.json').write_text(json.dumps(rows, indent=2, sort_keys=True))
    if not (rows['exact_commit_matches'] and all(rows[n]['sha256_matches'] and rows[n]['size_matches'] for n in ('dsh', 'dsh-gpui'))):
        raise RuntimeError('binary freshness verification failed')
    return rows


def seed():
    if TMP.exists():
        shutil.rmtree(TMP)
    for p in [TMP / 'instance', TMP / 'project/desktop-backend', TMP / 'dshhome', TMP / 'userhome', TMP / 'workspace']:
        p.mkdir(parents=True, exist_ok=True)
    settings = {
        'ui-settings-general': {'value': {'welcomeNoticeVersion': '2026-09-28.1'}, 'revision': 0},
        'ui-conversation': {'value': {'busyEnter': 'queue'}, 'revision': 0},
    }
    (TMP / 'project/desktop-backend/settings.json').write_text(json.dumps(settings, indent=2))
    (TMP / 'project/package.json').write_text(json.dumps({'name': 'dsh-profile-desktop', 'private': True, 'dependencies': {}, 'dsh': {'profile': {'bundles': ['@deepseek-ai/dsh-base', '@deepseek-ai/dsh-web-app']}}}, indent=2) + '\n')
    (TMP / 'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (TMP / 'project/cordis.patch.yml').write_text('[]\n')


def submit(pid, hero, label):
    clickrel(pid, .55, .48 if hero else .745, label + '-composer-focus')
    time.sleep(.18)
    type_text(PROMPT, label)
    time.sleep(.12)
    enter(label + '-submit')


def collect_session_evidence():
    root = TMP / 'project/desktop-backend/sessions'
    combined = []
    files = []
    if root.exists():
        for p in sorted(root.rglob('*')):
            if p.is_file() and p.stat().st_size < 5_000_000:
                try:
                    if p.suffix == '.zstd':
                        text = subprocess.run(['zstd', '-dc', str(p)], text=True, capture_output=True, check=True).stdout
                    else:
                        text = p.read_text(errors='replace')
                except Exception:
                    continue
                if 'ESCAPETEST' in text or 'turn/end' in text or 'turn/start' in text:
                    files.append({'path': str(p.relative_to(root)), 'bytes': p.stat().st_size})
                    combined.append('--- ' + str(p.relative_to(root)) + '\n' + text[:200000])
    (ART / 'session-events-excerpt.txt').write_text('\n'.join(combined))
    analysis = {'files': files, 'turn_starts': [], 'turn_end_reasons': [], 'prompt_events': 0}
    for chunk in combined:
        for line in chunk.splitlines():
            if not line.startswith('{'):
                continue
            try:
                ev = json.loads(line)
            except Exception:
                continue
            data = ev.get('data') or {}
            if 'ESCAPETEST' in json.dumps(ev):
                analysis['prompt_events'] += 1
            if ev.get('type') == 'turn/start':
                analysis['turn_starts'].append(data.get('turn'))
            if ev.get('type') == 'turn/end':
                analysis['turn_end_reasons'].append({'turn': data.get('turn'), 'reason': data.get('reason')})
    (ART / 'session-analysis.json').write_text(json.dumps(analysis, indent=2, sort_keys=True))
    return analysis


def collect_trace():
    text = (ART / 'gpui-stderr.log').read_text(errors='replace') if (ART / 'gpui-stderr.log').exists() else ''
    lines = [line for line in text.splitlines() if 'dsh-gpui stop:' in line]
    (ART / 'stop-trace.log').write_text('\n'.join(lines) + ('\n' if lines else ''))
    summary = {
        'target_resolution_start': sum('target resolution start' in line for line in lines),
        'target_unavailable': sum('target unavailable' in line for line in lines),
        'press_false': sum('cancelled=false' in line for line in lines),
        'press_true': sum('cancelled=true' in line for line in lines),
        'cancel_enqueue': sum('double escape matched' in line for line in lines),
        'cancel_invocations': sum('invoking session.cancel' in line for line in lines),
        'cancel_accepted': sum('session.cancel accepted' in line for line in lines),
        'lines': lines,
    }
    (ART / 'stop-trace-summary.json').write_text(json.dumps(summary, indent=2, sort_keys=True))
    return summary


def owns_lock():
    try:
        return f'pid={os.getpid()}' in (LOCK / 'owner').read_text()
    except Exception:
        return False


def main():
    ACTIONS.write_text('')
    log('runtime_script_start')
    verification = verify_binary()
    log('binary_verified', built_at=verification['manifest_built_at'])
    deadline = time.time() + 25 * 60
    acquired = False
    observations = []
    while time.time() < deadline:
        try:
            LOCK.mkdir()
            acquired = True
            break
        except FileExistsError:
            try:
                owner = (LOCK / 'owner').read_text().strip().replace('\n', ' ')
            except Exception:
                owner = 'owner unreadable'
            if not observations or observations[-1] != owner:
                observations.append(owner)
                log('lock_busy', owner=owner)
            time.sleep(.25)
    (ART / 'lock-observations.json').write_text(json.dumps(observations, indent=2))
    if not acquired:
        log('lock_timeout')
        (ART / 'runtime-status.json').write_text(json.dumps({'runtime_status':'blocked_lock_contention','lock_path':str(LOCK),'lock_acquired':False,'process_launched':False,'binary_verified':True,'binary_verified_at':verification.get('verified_at'),'runtime_driver_started_at':None,'note':'mandatory mkdir lock remained owned by other lanes; never stole or removed lock'}, indent=2, sort_keys=True))
        return 4
    owner = f'lane=double-escape-cancel-residual\npid={os.getpid()}\nacquired={utc()}\n'
    (LOCK / 'owner').write_text(owner)
    (LOCK / 'pid').write_text(str(os.getpid()))
    log('lock_acquired', pid=os.getpid())
    pid = None
    code = 0
    try:
        seed()
        env = os.environ.copy()
        env.update({
            'DSH_DESKTOP_INSTANCE_DIR': str(TMP / 'instance'),
            'DSH_DESKTOP_PROJECT_DIR': str(TMP / 'project'),
            'DSH_HOME': str(TMP / 'dshhome'),
            'HOME': str(TMP / 'userhome'),
            'DSH_TELEMETRY_DISABLED': '1',
            'DSH_TRACE_STOP': '1',
        })
        launch_utc = utc()
        log('launch', binary=str(BIN), launch_utc=launch_utc)
        out = (ART / 'gpui-stdout.log').open('wb')
        err = (ART / 'gpui-stderr.log').open('wb')
        proc = subprocess.Popen([str(BIN)], stdout=out, stderr=err, env=env, cwd=str(TMP / 'workspace'), start_new_session=True)
        pid = proc.pid
        (ART / 'gpui.pid').write_text(str(pid))
        log('launched', pid=pid)
        ready = False
        end = time.time() + 90
        while time.time() < end:
            txt = (ART / 'gpui-stderr.log').read_text(errors='replace') if (ART / 'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(.5)
        log('backend_ready_wait', ready=ready, returncode=proc.poll())
        time.sleep(2)
        if not owns_lock():
            raise RuntimeError('runtime lock lost before GUI driving')
        try:
            gui('activate', pid)
        except Exception as e:
            log('activate_error', error=str(e))
        time.sleep(.8)
        shot(pid, '01-initial')

        # Timing/expiry generation check: first press, expired second press, then a quick third press.
        submit(pid, True, 'timing-primary')
        time.sleep(1.2)
        shot(pid, '02-timing-streaming')
        escape('timing-first')
        time.sleep(.72)
        escape('timing-second-after-expiry')
        time.sleep(.16)
        escape('timing-third-within-new-interval')
        time.sleep(2.2)
        shot(pid, '03-after-timing-sequence')
        collect_trace()

        # Pointer reset probe: a pointerdown between presses must reset under the oracle.
        time.sleep(2.0)
        submit(pid, False, 'pointer-primary')
        time.sleep(1.2)
        shot(pid, '04-pointer-streaming')
        escape('pointer-first')
        time.sleep(.12)
        clickrel(pid, .55, .745, 'pointerdown-inside-composer-between-presses')
        time.sleep(.12)
        escape('pointer-second-after-click')
        time.sleep(.55)
        shot(pid, '05-after-pointer-probe')
        # Cleanup if the candidate correctly treated the post-click press as a new first press.
        escape('cleanup-third-if-needed')
        time.sleep(1.8)
        shot(pid, '06-final')
        analysis = collect_session_evidence()
        trace = collect_trace()
        log('session_analysis', **analysis)
        log('stop_trace_summary', **{k: v for k, v in trace.items() if k != 'lines'})
        log('runtime_done')
        (ART / 'runtime-status.json').write_text(json.dumps({'runtime_status':'completed','lock_path':str(LOCK),'lock_acquired':True,'process_launched':pid is not None,'binary_verified':True,'binary_verified_at':verification.get('verified_at'),'binary_built_at':verification.get('manifest_built_at'),'launch_recorded_in_actions':True}, indent=2, sort_keys=True))
    except Exception as e:
        code = 2
        log('runtime_exception', error=repr(e))
        (ART / 'runtime-status.json').write_text(json.dumps({'runtime_status':'exception','error':repr(e),'lock_path':str(LOCK),'lock_acquired':True,'process_launched':pid is not None,'binary_verified':True,'binary_verified_at':verification.get('verified_at')}, indent=2, sort_keys=True))
    finally:
        if pid is not None:
            kill_tree(pid)
        try:
            collect_session_evidence()
            collect_trace()
        except Exception as e:
            log('collect_error', error=repr(e))
        log('lock_release', pid=os.getpid())
        try:
            (LOCK / 'owner').unlink()
        except FileNotFoundError:
            pass
        try:
            (LOCK / 'pid').unlink()
        except FileNotFoundError:
            pass
        try:
            LOCK.rmdir()
        except OSError as e:
            log('lock_release_error', error=str(e))
    return code


if __name__ == '__main__':
    sys.exit(main())
