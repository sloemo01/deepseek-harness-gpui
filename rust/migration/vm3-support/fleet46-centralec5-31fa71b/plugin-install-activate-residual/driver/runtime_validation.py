#!/usr/bin/env python3
"""Validation-only desktop-host runtime probe for fleet46 plugin-install-activate-residual.

This owns no product code. It speaks the documented parent side of the desktop
Host control socket, invokes pluginManager unary endpoints, extracts small JSON
facts, and removes its temporary isolated runtime tree before exit.
"""
import base64
import hashlib
import json
import os
import pathlib
import select
import shutil
import signal
import socket
import subprocess
import threading
import time
import urllib.request
import urllib.error
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/plugin-install-activate-residual')
TMP = pathlib.Path('/tmp/dsh46-plugin-install-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet46-runtime/build-manifest.json')
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
RPC_LOG = OUT / 'logs' / 'runtime-rpc.jsonl'
ACTION_LOG = OUT / 'logs' / 'runtime-actions.jsonl'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def append(path, row):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('a') as f:
        f.write(json.dumps({'utc': utc(), **row}, sort_keys=True) + '\n')


def action(name, **kw):
    append(ACTION_LOG, {'action': name, **kw})


def secret():
    return base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('=')


class Control:
    def __init__(self, sock):
        self.sock = sock
        self.sock.setblocking(False)
        self.buffer = b''

    def send(self, obj):
        data = json.dumps(obj, separators=(',', ':')).encode() + b'\n'
        self.sock.sendall(data)

    def read(self, timeout=1.0):
        deadline = time.time() + timeout
        while time.time() < deadline:
            pos = self.buffer.find(b'\n')
            if pos >= 0:
                frame = self.buffer[:pos]
                self.buffer = self.buffer[pos + 1:]
                return json.loads(frame.decode())
            remaining = max(0.0, deadline - time.time())
            ready, _, _ = select.select([self.sock], [], [], min(0.2, remaining))
            if ready:
                chunk = self.sock.recv(65536)
                if not chunk:
                    return None
                self.buffer += chunk
        raise TimeoutError('control frame timeout')

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


class Host:
    def __init__(self, binary, runtime_dir, project_dir, home, label):
        self.binary = pathlib.Path(binary)
        self.runtime_dir = pathlib.Path(runtime_dir)
        self.project_dir = pathlib.Path(project_dir)
        self.home = pathlib.Path(home)
        self.label = label
        self.secret = secret()
        self.cookie = 'dsh-desktop-session=' + self.secret
        self.process = None
        self.control = None
        self.ready = None
        self.launched_at = None
        self.ready_at = None

    def start(self):
        stdout = open(OUT / 'logs' / f'{self.label}-desktop-host.stdout.log', 'wb')
        stderr = open(OUT / 'logs' / f'{self.label}-desktop-host.stderr.log', 'wb')
        parent, child = socket.socketpair()
        child_fd = child.fileno()

        def preexec():
            os.setsid()
            if child_fd != 3:
                os.dup2(child_fd, 3)
            os.set_inheritable(3, True)

        env = os.environ.copy()
        env['HOME'] = str(self.home)
        env['DSH_HOME'] = str(self.home / '.dsh')
        self.launched_at = utc()
        self.process = subprocess.Popen(
            [str(self.binary), 'desktop-host', str(self.runtime_dir), str(self.project_dir)],
            cwd=str(self.project_dir), env=env, stdin=subprocess.DEVNULL,
            stdout=stdout, stderr=stderr, preexec_fn=preexec, pass_fds=(child_fd,),
        )
        child.close()
        self.control = Control(parent)
        action('host-launch', label=self.label, pid=self.process.pid, launched_at=self.launched_at)
        first = self.control.read(5)
        if not first or first.get('type') != 'starting':
            raise RuntimeError(f'first host control frame was not starting: {first}')
        action('host-starting', label=self.label, runId=first.get('runId'))
        self.control.send({'type': 'desktop-auth', 'secret': self.secret})
        deadline = time.time() + 45
        events = []
        while time.time() < deadline:
            frame = self.control.read(2)
            if frame is None:
                break
            events.append({k: v for k, v in frame.items() if k != 'secret'})
            action('host-frame', label=self.label, frame=events[-1])
            if frame.get('type') == 'ready':
                self.ready = frame
                self.ready_at = utc()
                action('host-ready', label=self.label, url=frame.get('url'), ready_at=self.ready_at)
                return
            if frame.get('type') == 'fatal':
                raise RuntimeError('host fatal: ' + str(frame))
        raise RuntimeError(f'host did not become ready; process exit={self.process.poll()} frames={events}')

    def rpc(self, method, args, timeout=30):
        if not self.ready:
            raise RuntimeError('host is not ready')
        started = time.time()
        started_at = utc()
        rpc_id = 'fleet46-' + hashlib.sha256((method + started_at + str(time.time_ns())).encode()).hexdigest()[:16]
        body = json.dumps({
            'type': 'client-request', 'rpcId': rpc_id, 'method': method,
            'payload': {'args': args},
        }).encode()
        request = urllib.request.Request(
            self.ready['url'].rstrip('/') + '/api/' + method,
            data=body,
            headers={'Content-Type': 'application/json', 'Cookie': self.cookie},
            method='POST',
        )
        row = {'method': method, 'args': args, 'rpcId': rpc_id, 'started_at': started_at}
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                payload = json.loads(response.read().decode())
                row['httpStatus'] = response.status
                row['response'] = payload
        except urllib.error.HTTPError as error:
            row['httpStatus'] = error.code
            row['errorBody'] = error.read().decode(errors='replace')[:8192]
        except Exception as error:
            row['exception'] = repr(error)
        row['finished_at'] = utc()
        row['durationMs'] = round((time.time() - started) * 1000, 3)
        append(RPC_LOG, row)
        return row

    def stop(self):
        if self.control:
            try:
                self.control.send({'type': 'shutdown'})
            except OSError as error:
                action('host-shutdown-send-error', label=self.label, error=str(error))
        deadline = time.time() + 8
        while time.time() < deadline and self.process and self.process.poll() is None:
            time.sleep(0.1)
        if self.process and self.process.poll() is None:
            try:
                os.killpg(self.process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
        deadline = time.time() + 3
        while time.time() < deadline and self.process and self.process.poll() is None:
            time.sleep(0.1)
        if self.process and self.process.poll() is None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        if self.process:
            try:
                self.process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                pass
        if self.control:
            self.control.close()
        action('host-stopped', label=self.label, exit=self.process.poll() if self.process else None, stopped_at=utc())


def read_json(path):
    try:
        return json.loads(pathlib.Path(path).read_text())
    except Exception as error:
        return {'readError': str(error)}


def profile_facts(project_dir):
    project_dir = pathlib.Path(project_dir)
    manifest = read_json(project_dir / 'package.json')
    patch = ''
    try:
        patch = (project_dir / 'cordis.patch.yml').read_text()
    except Exception as error:
        patch = 'readError: ' + str(error)
    return {
        'packageJson': manifest,
        'dependencies': manifest.get('dependencies') if isinstance(manifest, dict) else None,
        'profileBundles': (((manifest.get('dsh') or {}).get('profile') or {}).get('bundles') if isinstance(manifest, dict) else None),
        'cordisPatch': patch[:16384],
    }


def prepare():
    if TMP.exists():
        shutil.rmtree(TMP)
    runtime = TMP / 'runtime'
    project = TMP / 'project'
    home = TMP / 'home'
    plugin = TMP / 'plugin-probe'
    for path in (runtime, project, home, plugin):
        path.mkdir(parents=True, exist_ok=True)
    (runtime / 'package.json').write_text('{"name":"@deepseek-ai/dsh","version":"0.0.0","dependencies":{}}\n')
    (project / 'package.json').write_text(json.dumps({
        'name': 'dsh-profile-desktop', 'private': True, 'dependencies': {},
        'dsh': {'profile': {'bundles': ['@deepseek-ai/dsh-base', '@deepseek-ai/dsh-web-app']}},
    }, indent=2) + '\n')
    (project / 'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project / 'cordis.patch.yml').write_text('[]\n')
    (plugin / 'package.json').write_text(json.dumps({
        'name': '@fleet46/plugin-probe', 'version': '0.1.0', 'private': True,
        'description': 'fleet46 validation-only local plugin bundle',
        'dsh': {'bundle': {'patch': 'cordis.yml'}},
    }, indent=2) + '\n')
    (plugin / 'cordis.yml').write_text('[]\n')
    return runtime, project, home, plugin


def verify_binary():
    manifest = json.loads(MANIFEST.read_text())
    binary = MANIFEST.parent / 'dsh'
    data = binary.read_bytes()
    row = {
        'binary': str(binary), 'sha256': hashlib.sha256(data).hexdigest(),
        'expected_sha256': manifest['binaries']['dsh']['sha256'],
        'sha256_match': hashlib.sha256(data).hexdigest() == manifest['binaries']['dsh']['sha256'],
        'size': len(data), 'expected_size': manifest['binaries']['dsh']['size'],
        'mtime_utc': datetime.fromtimestamp(binary.stat().st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z'),
        'manifest_built_at': manifest.get('built_at'), 'manifest_candidate_commit': manifest.get('candidate_commit'),
        'candidate_commit_match': manifest.get('candidate_commit') == COMMIT, 'verified_at': utc(),
    }
    (OUT / 'logs' / 'runtime-binary-verification.json').write_text(json.dumps(row, indent=2, sort_keys=True) + '\n')
    if not row['sha256_match'] or not row['candidate_commit_match']:
        raise RuntimeError('stale or mismatched dsh binary')
    return binary, row


def main():
    for path in (RPC_LOG, ACTION_LOG):
        if path.exists():
            path.unlink()
    binary, binary_row = verify_binary()
    runtime, project, home, plugin = prepare()
    summary = {'binary': binary_row, 'started_at': utc(), 'runtime_tmp': str(TMP), 'checks': {}}
    host = Host(binary, runtime, project, home, 'first')
    try:
        host.start()
        summary['firstLaunch'] = {'launched_at': host.launched_at, 'ready_at': host.ready_at, 'url': host.ready.get('url')}
        summary['checks']['initialListBundles'] = host.rpc('pluginManager/listBundles', {})
        summary['checks']['initialListPlugins'] = host.rpc('pluginManager/listPlugins', {})
        summary['checks']['registries'] = host.rpc('pluginManager/registries', {})
        summary['checks']['inspectLocal'] = host.rpc('pluginManager/inspect', {'spec': str(plugin)})
        summary['checks']['inspectUnreachableRegistry'] = host.rpc('pluginManager/inspect', {
            'spec': '@fleet46/definitely-not-present', 'options': {'registry': 'http://127.0.0.1:9'},
        }, timeout=35)

        # Cancellation probe: the blackholed registry keeps pnpm in flight long enough
        # for a concurrent cancellation request. Failure of the install is expected;
        # the measured surface is cancellation acknowledgement timing/shape.
        cancel_result = {}
        def background_install():
            cancel_result['install'] = host.rpc('pluginManager/installBundle', {
                'spec': '@fleet46/definitely-not-present',
                'options': {'requestId': 'fleet46-cancel-probe', 'enabled': False, 'registry': 'http://10.255.255.1/'},
            }, timeout=45)
        thread = threading.Thread(target=background_install)
        cancel_started_at = utc()
        thread.start()
        time.sleep(0.8)
        cancel_result['cancel'] = host.rpc('pluginManager/cancelInstall', {'requestId': 'fleet46-cancel-probe'}, timeout=10)
        cancel_returned_at = utc()
        thread.join(timeout=50)
        cancel_result['threadJoined'] = not thread.is_alive()
        cancel_result['cancelStartedAt'] = cancel_started_at
        cancel_result['cancelReturnedAt'] = cancel_returned_at
        summary['checks']['cancellationProbe'] = cancel_result

        summary['checks']['installLocal'] = host.rpc('pluginManager/installBundle', {
            'spec': str(plugin), 'options': {'requestId': 'fleet46-install-local', 'enabled': True},
        }, timeout=90)
        summary['checks']['profileAfterInstall'] = profile_facts(project)
        summary['checks']['disableProbeBundle'] = host.rpc('pluginManager/setBundleEnabled', {'name': '@fleet46/plugin-probe', 'enabled': False}, timeout=30)
        summary['checks']['profileAfterDisable'] = profile_facts(project)
        summary['checks']['enableProbeBundle'] = host.rpc('pluginManager/setBundleEnabled', {'name': '@fleet46/plugin-probe', 'enabled': True}, timeout=30)
        summary['checks']['profileAfterEnable'] = profile_facts(project)
        plugins_value = (((summary['checks']['initialListPlugins'].get('response') or {}).get('result') or {}).get('value'))
        candidates = []
        if isinstance(plugins_value, list):
            for row in plugins_value:
                if isinstance(row, dict) and row.get('patchId') and row.get('readOnlyReason') is None:
                    candidates.append(row.get('entryId'))
        summary['checks']['rowToggleCandidates'] = candidates[:20]
        if candidates:
            row_id = candidates[0]
            summary['checks']['disablePluginRow'] = host.rpc('pluginManager/setPluginEnabled', {'id': row_id, 'enabled': False}, timeout=30)
            summary['checks']['profileAfterRowDisable'] = profile_facts(project)
            summary['checks']['enablePluginRow'] = host.rpc('pluginManager/setPluginEnabled', {'id': row_id, 'enabled': True}, timeout=30)
            summary['checks']['profileAfterRowEnable'] = profile_facts(project)
    finally:
        host.stop()

    # Relaunch the same isolated project and verify persisted enablement survives process restart.
    host2 = Host(binary, runtime, project, home, 'relaunch')
    try:
        host2.start()
        summary['relaunch'] = {'launched_at': host2.launched_at, 'ready_at': host2.ready_at, 'url': host2.ready.get('url')}
        summary['checks']['relaunchListBundles'] = host2.rpc('pluginManager/listBundles', {})
        summary['checks']['relaunchListPlugins'] = host2.rpc('pluginManager/listPlugins', {})
        summary['checks']['relaunchProfile'] = profile_facts(project)
    finally:
        host2.stop()

    summary['finished_at'] = utc()
    (OUT / 'logs' / 'runtime-summary.json').write_text(json.dumps(summary, indent=2, sort_keys=True) + '\n')
    action('runtime-finished', finished_at=summary['finished_at'])
    print(json.dumps({'status': 'completed', 'finished_at': summary['finished_at']}))


if __name__ == '__main__':
    try:
        main()
    finally:
        # Temp runtime state, pnpm payload, node_modules, and local plugin copies are not artifacts.
        shutil.rmtree(TMP, ignore_errors=True)
