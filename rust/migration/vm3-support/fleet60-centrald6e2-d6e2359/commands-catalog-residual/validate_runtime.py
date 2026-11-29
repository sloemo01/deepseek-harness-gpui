#!/usr/bin/env python3
"""Fresh-runtime desktop-host commands/list validation for fleet60.

Spawns the exact fleet60 dsh binary in its production desktop-host mode using
the inherited fd-3 control socket, supplies a private Desktop credential over
that channel, then performs the same unary HTTP request shape as the GPUI
shell. Writes all evidence under the lane artifact directory.
"""
import base64, hashlib, json, os, select, signal, socket, subprocess, sys, tempfile, time, shutil
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE = "d6e23593aa48c69ef4e823a842eaddb61d2ad200"
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-catalog-residual')
BIN = Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST = Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
RUNTIME_REPO = '/Users/devin/dsh-central-baea'  # read-only exact candidate worktree used for the fleet60 build

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def logline(fp, obj):
    fp.write(json.dumps(obj, ensure_ascii=False) + '\n')
    fp.flush()

def sha256(path):
    import hashlib
    m=hashlib.sha256()
    with open(path,'rb') as f:
        for b in iter(lambda:f.read(1024*1024), b''):
            m.update(b)
    return m.hexdigest()

def request(url, endpoint, args, cookie, rpc_id):
    parsed = urlparse(url)
    conn = HTTPConnection(parsed.hostname, parsed.port, timeout=15)
    body = json.dumps({
        'type':'client-request',
        'rpcId':rpc_id,
        'method':endpoint,
        'payload':{'args':args},
    }, separators=(',',':'))
    started=utc()
    conn.request('POST', f'/api/{endpoint}', body=body, headers={
        'content-type':'application/json',
        'cookie':cookie,
        'host':parsed.netloc,
    })
    response=conn.getresponse()
    data=response.read()
    finished=utc()
    out={
        'endpoint':endpoint,
        'request_body':json.loads(body),
        'started_at':started,
        'finished_at':finished,
        'http_status':response.status,
        'http_reason':response.reason,
        'headers':dict(response.getheaders()),
        'body_text':data.decode('utf-8','replace'),
    }
    try:
        out['body_json']=json.loads(out['body_text'])
    except Exception as e:
        out['body_json_error']=str(e)
    conn.close()
    return out

def child_preexec(child_fd):
    def inner():
        os.setsid()
        if child_fd != 3:
            os.dup2(child_fd, 3)
        os.set_inheritable(3, True)
    return inner

class SpawnedChild:
    def __init__(self, pid):
        self.pid = pid
        self.returncode = None

    def poll(self):
        if self.returncode is not None:
            return self.returncode
        try:
            waited, status = os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError:
            return self.returncode
        if waited == 0:
            return None
        if os.WIFEXITED(status):
            self.returncode = os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status):
            self.returncode = 128 + os.WTERMSIG(status)
        else:
            self.returncode = status
        return self.returncode

    def wait(self, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            rc = self.poll()
            if rc is not None:
                return rc
            time.sleep(0.1)
        raise subprocess.TimeoutExpired(self.pid, timeout)

def kill_tree(pid):
    # The launcher creates a process group; a group TERM reaches compatibility
    # workers and the host. Escalate only if shutdown does not settle.
    try:
        os.killpg(pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    except PermissionError:
        pass
    deadline=time.time()+8
    while time.time()<deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.1)
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass

def main():
    ART.mkdir(parents=True, exist_ok=True)
    evidence_log = open(ART/'runtime-evidence.jsonl','w')
    errors=[]
    manifest=json.loads(MANIFEST.read_text())
    actual_sha=sha256(BIN)
    stat=BIN.stat()
    files = manifest.get('files', {})
    manifest_dsh = files.get('dsh', {})
    manifest_ok=(manifest.get('candidate_commit')==CANDIDATE and manifest_dsh.get('sha256')==actual_sha and manifest_dsh.get('size')==stat.st_size)
    binary_facts={
        'path':str(BIN),
        'manifest_path':str(MANIFEST),
        'manifest_candidate_commit':manifest.get('candidate_commit'),
        'manifest_built_at':manifest.get('built_at'),
        'manifest_dsh_sha256':manifest_dsh.get('sha256'),
        'manifest_dsh_size':manifest_dsh.get('size'),
        'manifest_dsh_mtime':manifest_dsh.get('mtime'),
        'actual_sha256':actual_sha,
        'actual_size':stat.st_size,
        'actual_mtime_epoch':stat.st_mtime,
        'verified_exact_manifest_match':manifest_ok,
    }
    import subprocess as _sp
    repo_head=_sp.check_output(['git','-C',RUNTIME_REPO,'rev-parse','HEAD'], text=True).strip()
    repo_dirty=bool(_sp.check_output(['git','-C',RUNTIME_REPO,'status','--porcelain=v1'], text=True).strip())
    binary_facts['runtime_source_root']=RUNTIME_REPO
    binary_facts['runtime_source_root_head']=repo_head
    binary_facts['runtime_source_root_clean']=not repo_dirty
    logline(evidence_log, {'type':'binary_facts','at':utc(),**binary_facts})
    if repo_head != CANDIDATE or repo_dirty:
        raise SystemExit('runtime source root is not exact clean candidate; refusing ambiguous runtime')
    if not manifest_ok:
        raise SystemExit('binary manifest mismatch; refusing stale runtime')

    temp_root=Path(tempfile.mkdtemp(prefix='dsh60-commands-catalog-', dir='/tmp'))
    project=temp_root/'project'
    workspace=temp_root/'workspace'
    # Use a lane-private Harness home so concurrent lanes cannot poison one
    # another's payload cache. Seed the exact candidate immutable generation with symlinks
    # to an already-materialized shared payload when present instead of copying ~700 MB;
    # rewrite only the small completion marker's absolute paths into this lane.
    home=temp_root/'home'
    payload_seed_notes=[]
    shared_payload_parent=Path.home()/'.dsh'/'legacy-plugin-payload'
    payload_parent=home/'legacy-plugin-payload'
    generation_key='fca1598b06715c9272f37d16'
    shared_generation=shared_payload_parent/generation_key
    fleet60_terminal_seed=Path('/tmp/dsh60-terminal-basic-lifecycle-payload-seed')/generation_key
    lane_seed=Path('/tmp/dsh60-commands-catalog-payload-seed')/generation_key
    if not (shared_generation/'.dsh-payload-complete.json').exists() and (lane_seed/'.dsh-payload-complete.json').exists():
        shared_generation=lane_seed
    if not (shared_generation/'.dsh-payload-complete.json').exists() and (fleet60_terminal_seed/'.dsh-payload-complete.json').exists():
        shared_generation=fleet60_terminal_seed
    # Reuse the small TypeScript compiler toolchain through a temporary symlink;
    # this avoids a redundant compiler install while still allowing the production
    # binary itself to materialize the exact immutable payload generation.
    shared_build_tools=shared_payload_parent/'.build-tools'
    lane_build_tools=payload_parent/'.build-tools'
    payload_parent.mkdir(parents=True, exist_ok=True)
    if shared_build_tools.is_dir() and not lane_build_tools.exists():
        lane_build_tools.symlink_to(shared_build_tools, target_is_directory=True)
        payload_seed_notes.append({'method':'symlinked shared TypeScript .build-tools only; temp only, cleaned after measurement','shared_build_tools':str(shared_build_tools)})
    shared_marker_path=shared_generation/'.dsh-payload-complete.json'
    if shared_generation.is_dir() and shared_marker_path.exists():
        lane_generation=payload_parent/generation_key
        lane_generation.mkdir(parents=True, exist_ok=True)
        for leaf in ('node_modules','package.json','package-lock.json'):
            target=shared_generation/leaf
            link=lane_generation/leaf
            if target.exists() and not link.exists():
                link.symlink_to(target, target_is_directory=target.is_dir())
        marker=json.loads(shared_marker_path.read_text())
        old_root=marker.get('root','')
        marker['root']=str(lane_generation)
        for package in marker.get('packages',[]):
            if isinstance(package.get('dir'),str):
                package['dir']=package['dir'].replace(old_root,str(lane_generation),1)
        (lane_generation/'.dsh-payload-complete.json').write_text(json.dumps(marker,indent=2)+'\n')
        payload_seed_notes.append({'generation_key':generation_key,'shared_payload':str(shared_generation),'lane_payload':str(lane_generation),'method':'symlinked node_modules plus path-rewritten small marker; temp only, cleaned after measurement'})
    for p in (project,workspace,home): p.mkdir(parents=True, exist_ok=True)
    # Mirror dsh_host::desktop_runtime::ensure_project_profile exactly; the
    # production GPUI launcher performs this initialization before spawning
    # desktop-host, while the Host child correctly requires the profile manifest.
    (project/'package.json').write_text(json.dumps({
        'name':'dsh-profile-desktop',
        'private':True,
        'dependencies':{},
        'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}},
    }, indent=2)+'\n')
    (project/'pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (project/'cordis.patch.yml').write_text('# validation patch layer\n[]\n')
    stdout=open(temp_root/'host.stdout.log','wb')
    stderr=open(temp_root/'host.stderr.log','wb')
    parent, child = socket.socketpair()
    child_fd=child.fileno()
    launch_at=utc()
    argv=[str(BIN),'desktop-host',RUNTIME_REPO,str(project)]
    env=os.environ.copy()
    env['DSH_HOME']=str(home)
    env['RUST_LOG']=env.get('RUST_LOG','info')
    devnull = os.open(os.devnull, os.O_RDONLY)
    # posix_spawn file actions are required here: subprocess closes fd 3 after
    # preexec when pass_fds is used, which breaks the production control channel.
    actions = [
        (os.POSIX_SPAWN_DUP2, devnull, 0),
        (os.POSIX_SPAWN_DUP2, stdout.fileno(), 1),
        (os.POSIX_SPAWN_DUP2, stderr.fileno(), 2),
        (os.POSIX_SPAWN_DUP2, child_fd, 3),
    ]
    previous_cwd = os.getcwd()
    try:
        os.chdir(workspace)
        pid = os.posix_spawn(str(BIN), argv, env, file_actions=actions, setsid=True)
    finally:
        os.chdir(previous_cwd)
        os.close(devnull)
    proc = SpawnedChild(pid)
    child.close()
    logline(evidence_log, {'type':'launch','at':launch_at,'argv':argv,'pid':proc.pid,'cwd':str(workspace),'harness_home':str(home),'legacy_payload_seed':payload_seed_notes,'fd3_control_channel':'posix-spawn-dup2'})
    control_buffer = b""
    def read_control_line(deadline_epoch):
        nonlocal control_buffer
        while b"\n" not in control_buffer:
            remaining = deadline_epoch - time.time()
            if remaining <= 0:
                return None
            readable, _, _ = select.select([parent], [], [], min(5.0, remaining))
            if not readable:
                continue
            chunk = parent.recv(65536)
            if not chunk:
                return b"" if not control_buffer else None
            control_buffer += chunk
        line, control_buffer = control_buffer.split(b"\n", 1)
        return line + b"\n"
    secret=base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip('=')
    cookie=f'dsh-desktop-session={secret}'
    ready=None
    control_events=[]
    deadline=time.time()+75
    try:
        # The host sends starting first, then waits for the private credential.
        while time.time()<deadline and ready is None:
            line=read_control_line(deadline)
            if line is None:
                errors.append({'type':'control_read_timeout_before_ready','at':utc(),'process_returncode':proc.poll()})
                break
            if not line:
                errors.append({'type':'control_closed_before_ready','at':utc(),'process_returncode':proc.poll()})
                break
            try:
                event=json.loads(line)
            except Exception:
                event={'malformed':line.decode('utf-8','replace')}
            control_events.append({'at':utc(),'event':event})
            logline(evidence_log, {'type':'control_event','at':utc(),'event':event})
            if event.get('type')=='starting' and not any(e.get('type')=='sent_desktop_auth' for e in control_events):
                auth=json.dumps({'type':'desktop-auth','secret':secret}, separators=(',',':')).encode()+b'\n'
                parent.sendall(auth)
                control_events.append({'at':utc(),'type':'sent_desktop_auth','secret_redacted':True})
                logline(evidence_log, {'type':'sent_desktop_auth','at':utc(),'secret_redacted':True})
            elif event.get('type')=='ready':
                ready=event
            elif event.get('type')=='fatal':
                errors.append({'type':'host_fatal','at':utc(),'event':event})
                break
        if ready is None:
            raise RuntimeError(f'host did not become ready: {errors or control_events[-3:]}')
        ready_at=utc()
        base_url=ready['url'].rstrip('/')
        logline(evidence_log, {'type':'ready','at':ready_at,'url':base_url})

        create=request(base_url,'session/create',{'request':{'cwd':str(workspace)}},cookie,'commands-catalog-create-1')
        logline(evidence_log, {'type':'http_exchange','at':utc(),'exchange':create})
        (ART/'session-create-response.json').write_text(json.dumps(create, indent=2, ensure_ascii=False)+'\n')
        cj=create.get('body_json',{})
        create_result_ok=(cj.get('result') or {}).get('ok') is True
        session_id=(((cj.get('result') or {}).get('value') or {}).get('sessionId')) if create_result_ok else None
        session_id_source='session/create'
        # commands/list treats agentId as an opaque scope key and does not
        # validate session existence. If cross-lane payload-cache contamination
        # prevents session construction, still measure the unary catalog route
        # with a stable probe scope rather than losing the lane's direct signal.
        if not session_id:
            session_id='commands-catalog-probe-agent'
            session_id_source='fallback probe scope after session/create failure'
        logline(evidence_log, {'type':'session_scope_selection','at':utc(),'session_create_http_status':create['http_status'],'session_create_result_ok':create_result_ok,'session_id_source':session_id_source})

        listed=request(base_url,'commands/list',{'agentId':session_id},cookie,'commands-catalog-list-1')
        logline(evidence_log, {'type':'http_exchange','at':utc(),'exchange':listed})
        (ART/'commands-list-response.json').write_text(json.dumps(listed, indent=2, ensure_ascii=False)+'\n')
        expected=json.loads((ART/'oracle-catalog.expected.json').read_text())
        body=listed.get('body_json') or {}
        result=body.get('result') or {}
        value=result.get('value')
        comparison={
            'http_status':listed['http_status'],
            'not_404':listed['http_status']!=404,
            'http_success':200<=listed['http_status']<300,
            'result_ok':result.get('ok'),
            'value_present':value is not None,
            'exact_oracle_catalog_equal':value==expected,
            'actual_value':value,
            'expected_value':expected,
            'actual_names':[row.get('name') for row in value] if isinstance(value,list) else None,
            'expected_names':[row.get('name') for row in expected],
            'request_started_at':listed['started_at'],
            'response_finished_at':listed['finished_at'],
        }
        (ART/'commands-list-comparison.json').write_text(json.dumps(comparison, indent=2, ensure_ascii=False)+'\n')
        expected_by_name={row.get('name'):row for row in expected}
        actual_by_name={row.get('name'):row for row in value} if isinstance(value,list) else {}
        row_comparison=[]
        for name in sorted(set(expected_by_name)|set(actual_by_name)):
            row_comparison.append({
                'name':name,
                'expected':expected_by_name.get(name),
                'actual':actual_by_name.get(name),
                'present_in_expected':name in expected_by_name,
                'present_in_actual':name in actual_by_name,
                'exact_row_equal':expected_by_name.get(name)==actual_by_name.get(name),
            })
        (ART/'commands-list-row-comparison.json').write_text(json.dumps({'rows':row_comparison,'all_expected_rows_exact':all(r['exact_row_equal'] for r in row_comparison if r['present_in_expected']) and len(actual_by_name)==len(expected_by_name)}, indent=2, ensure_ascii=False)+'\n')
        logline(evidence_log, {'type':'comparison','at':utc(),'comparison':comparison})
        # Additional non-authoritative probes make a registration/scope race visible.
        # The canonical oracle equality verdict remains the immediate first response above.
        probes=[]
        for delay, probe_rpc in ((0.5,'commands-catalog-list-probe-500ms'),(2.0,'commands-catalog-list-probe-2s')):
            time.sleep(delay)
            probe=request(base_url,'commands/list',{'agentId':session_id},cookie,probe_rpc)
            pj=probe.get('body_json') or {}
            pv=((pj.get('result') or {}).get('value'))
            prow={
                'probe_rpc':probe_rpc,
                'http_status':probe['http_status'],
                'result_ok':(pj.get('result') or {}).get('ok'),
                'exact_oracle_catalog_equal':pv==expected,
                'actual_names':[row.get('name') for row in pv] if isinstance(pv,list) else None,
                'request_started_at':probe['started_at'],
                'response_finished_at':probe['finished_at'],
            }
            probes.append(prow)
            logline(evidence_log, {'type':'commands_list_probe','at':utc(),'probe':prow})
        (ART/'commands-list-probes.json').write_text(json.dumps({'note':'canonical verdict uses commands-list-comparison.json immediate first response; these probes only characterize races','probes':probes}, indent=2, ensure_ascii=False)+'\n')
        # Request shutdown through the production control protocol.
        parent.sendall(b'{"type":"shutdown"}\n')
        logline(evidence_log, {'type':'sent_shutdown','at':utc()})
        try:
            rc=proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            rc=None
        logline(evidence_log, {'type':'process_exit','at':utc(),'returncode':rc})
        passed=all([comparison['not_404'],comparison['http_success'],comparison['result_ok'] is True,comparison['exact_oracle_catalog_equal'] is True])
        summary={
            'status':'pass' if passed else 'fail',
            'binary_facts':binary_facts,
            'launch_at':launch_at,
            'ready_at':ready_at,
            'session_create_status':create['http_status'],
            'session_create_result_ok':create_result_ok,
            'session_id_source':session_id_source,
            'commands_list_status':listed['http_status'],
            'commands_list_result_ok':comparison['result_ok'],
            'exact_oracle_catalog_equal':comparison['exact_oracle_catalog_equal'],
            'session_id_redacted':bool(session_id),
            'shutdown_returncode':rc,
            'finished_at':utc(),
        }
        (ART/'runtime-summary.json').write_text(json.dumps(summary, indent=2, ensure_ascii=False)+'\n')
        return 0 if passed else 2
    finally:
        if proc.poll() is None:
            kill_tree(proc.pid)
            try: proc.wait(timeout=5)
            except subprocess.TimeoutExpired: pass
        try: parent.close()
        except Exception: pass
        stdout.close(); stderr.close()
        # Copy small text logs/config only; remove payload/cache-heavy isolated runtime state.
        for name in ('host.stdout.log','host.stderr.log'):
            src=temp_root/name
            if src.exists():
                data=src.read_bytes()
                (ART/name).write_bytes(data[:512*1024])
        materializer_config = home/'legacy-plugin-payload'/'legacy-payload-materializer.config.json'
        if materializer_config.exists():
            (ART/'legacy-payload-materializer.config.snapshot.json').write_bytes(materializer_config.read_bytes())
        shutil.rmtree(temp_root, ignore_errors=True)
        evidence_log.close()

if __name__=='__main__':
    try:
        sys.exit(main())
    except Exception as e:
        failure={'status':'error','error':repr(e),'at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(failure, indent=2, ensure_ascii=False)+'\n')
        raise
