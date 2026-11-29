#!/usr/bin/env python3
"""Fresh-runtime desktop-host compact/export/feedback/unmatched/export-route validation for fleet55 central973e.

Spawns the exact fleet55 dsh binary in its production desktop-host mode using
the inherited fd-3 control socket, supplies a private Desktop credential over
that channel, then performs the same unary HTTP request shape as the GPUI
shell. Writes all evidence under the lane artifact directory.
"""
import base64, hashlib, json, os, re, select, signal, socket, subprocess, sys, tempfile, time, shutil
from datetime import datetime, timezone
from pathlib import Path
from http.client import HTTPConnection
from urllib.parse import urlparse

CANDIDATE = "973e20525b92dc7cd03d9f693c4dac30531dc9eb"
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-compact-export-feedback-residual')
BIN = Path('/Users/devin/dsh-fleet55-runtime/dsh')
MANIFEST = Path('/Users/devin/dsh-fleet55-runtime/build-manifest.json')
RUNTIME_REPO = '/Users/devin/dsh-central-baea'  # read-only exact candidate worktree used for the fleet55 build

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

def raw_request(url, method, path, cookie):
    parsed = urlparse(url)
    conn = HTTPConnection(parsed.hostname, parsed.port, timeout=20)
    started=utc()
    conn.request(method, path, headers={'cookie':cookie,'host':parsed.netloc})
    response=conn.getresponse()
    data=response.read()
    finished=utc()
    out={
        'method':method,
        'path':path,
        'started_at':started,
        'finished_at':finished,
        'http_status':response.status,
        'http_reason':response.reason,
        'headers':dict(response.getheaders()),
        'body_length':len(data),
        'body_sha256':hashlib.sha256(data).hexdigest(),
        'body_prefix_hex':data[:16].hex(),
    }
    conn.close()
    return out, data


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
    manifest_ok=(manifest.get('candidate_commit')==CANDIDATE and manifest['files']['dsh']['sha256']==actual_sha)
    stat=BIN.stat()
    binary_facts={
        'path':str(BIN),
        'manifest_path':str(MANIFEST),
        'manifest_candidate_commit':manifest.get('candidate_commit'),
        'manifest_validation_head':manifest.get('post_candidate_central_at_copy'),
        'manifest_built_at':manifest.get('built_at'),
        'manifest_dsh_sha256':manifest['files']['dsh']['sha256'],
        'actual_sha256':actual_sha,
        'actual_size':stat.st_size,
        'actual_mtime_epoch':stat.st_mtime,
        'verified_exact_manifest_match':manifest_ok,
    }
    logline(evidence_log, {'type':'binary_facts','at':utc(),**binary_facts})
    if not manifest_ok:
        raise SystemExit('binary manifest mismatch; refusing stale runtime')
    repo_head=subprocess.check_output(['git','-C',RUNTIME_REPO,'rev-parse','HEAD'],text=True).strip()
    logline(evidence_log, {'type':'runtime_repo_head','at':utc(),'path':RUNTIME_REPO,'head':repo_head,'exact_candidate_match':repo_head==CANDIDATE})
    if repo_head != CANDIDATE:
        raise SystemExit('runtime repo is not exact candidate; refusing launch')

    temp_root=Path(tempfile.mkdtemp(prefix='dsh55-cef-residual-', dir='/tmp'))
    project=temp_root/'project'
    workspace=temp_root/'workspace'
    # Use a lane-private Harness home so concurrent fleet lanes cannot invalidate
    # the materialized legacy payload by cleaning their own isolated homes. The
    # whole temporary home is deleted in finally and is never copied to artifacts.
    home=temp_root/'home'
    for p in (project,workspace,home): p.mkdir(parents=True, exist_ok=True)
    # fleet55 runtime lanes use the machine-wide legacy payload backing store.
    # Its completion manifest may embed the first lane's deleted temporary root;
    # seed this lane-private home with symlinks to the immutable backing payload
    # plus a corrected small manifest. This is test harness setup, not a product
    # edit, and the whole temporary home is removed below without copying payload
    # content into artifacts.
    payload_key='0fbfbaab0731e7a9442e6a3a'
    backing=Path('/Users/devin/.dsh/legacy-plugin-payload')/payload_key
    backing_marker=backing/'.dsh-payload-complete.json'
    payload_seed_corrected=False
    if backing_marker.exists():
        local_payload=home/'legacy-plugin-payload'/payload_key
        local_payload.mkdir(parents=True, exist_ok=True)
        for name in ('node_modules','package.json','package-lock.json'):
            target=backing/name
            link=local_payload/name
            if target.exists() and not link.exists():
                link.symlink_to(target, target_is_directory=target.is_dir())
        report=json.loads(backing_marker.read_text())
        old_root=report.get('root')
        new_root=str(local_payload)
        report['root']=new_root
        for package in report.get('packages',[]):
            if isinstance(package.get('dir'),str) and isinstance(old_root,str):
                package['dir']=package['dir'].replace(old_root,new_root,1)
        (local_payload/'.dsh-payload-complete.json').write_text(json.dumps(report,separators=(',',':')))
        payload_seed_corrected=True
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
    env.setdefault('DSH_BROWSER_MODEL','nvidia/nemotron-3.5-bolt-e4b')
    env.setdefault('DSH_BROWSER_MODEL_PROVIDER','nvidia-nim')
    env['SSH_CONNECTION']='validation-no-browser-handoff'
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
    logline(evidence_log, {'type':'launch','at':launch_at,'argv':argv,'pid':proc.pid,'cwd':str(workspace),'harness_home':str(home),'fd3_control_channel':'posix-spawn-dup2','payload_seed_corrected':payload_seed_corrected})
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

        create=request(base_url,'session/create',{'request':{'cwd':str(workspace)}},cookie,'cef55-create-1')
        logline(evidence_log, {'type':'http_exchange','at':utc(),'exchange':create})
        (ART/'session-create-response.json').write_text(json.dumps(create, indent=2, ensure_ascii=False)+'\n')
        if create['http_status']!=200:
            raise RuntimeError(f"session/create HTTP {create['http_status']}: {create['body_text']}")
        cj=create.get('body_json',{})
        session_id=(((cj.get('result') or {}).get('value') or {}).get('sessionId'))
        if not session_id:
            raise RuntimeError(f'session/create did not return sessionId: {create["body_text"]}')

        exchanges=[]
        def unary(endpoint,args,rpc_id):
            try:
                exchange=request(base_url,endpoint,args,cookie,rpc_id)
            except Exception as error:
                exchange={
                    'endpoint':endpoint,
                    'request_body':{'type':'client-request','rpcId':rpc_id,'method':endpoint,'payload':{'args':args}},
                    'started_at':utc(),
                    'finished_at':utc(),
                    'transport_exception':repr(error),
                }
            exchanges.append(exchange)
            logline(evidence_log, {'type':'http_exchange','at':utc(),'exchange':exchange})
            (ART/(rpc_id+'-response.json')).write_text(json.dumps(exchange, indent=2, ensure_ascii=False)+'\n')
            return exchange

        commands_list_ex=unary('commands/list',{'agentId':session_id},'cef55-commands-list')
        commands_list_value=(((commands_list_ex.get('body_json') or {}).get('result') or {}).get('value'))
        command_names=[]
        if isinstance(commands_list_value,list):
            command_names=[row.get('name') for row in commands_list_value if isinstance(row,dict)]

        command_cases=[
            ('compact-bare','/compact'),
            ('export-bare','/export'),
            ('export-args','/export anywhere'),
            ('feedback-empty','/feedback   '),
            ('feedback-text','/feedback fleet55 validation feedback'),
            ('unmatched','/cef55-unmatched-command'),
        ]
        command_results={}
        for label,line in command_cases:
            ex=unary('commands/execute',{'agentId':session_id,'line':line,'submittedAttachments':[]},'cef55-'+label)
            body=ex.get('body_json') or {}
            command_results[label]={
                'line':line,
                'http_status':ex.get('http_status'),
                'result':body.get('result'),
                'transport_exception':ex.get('transport_exception'),
                'started_at':ex['started_at'],
                'finished_at':ex['finished_at'],
            }

        events_ex=unary('session/events',{'request':{'address':{'sessionId':session_id},'maxMessages':256}},'cef55-session-events')
        event_records=(((events_ex.get('body_json') or {}).get('result') or {}).get('value') or {}).get('records') or []
        event_kinds=[]
        feedback_records=[]
        command_runs=[]
        command_dones=[]
        for row in event_records:
            event=(row or {}).get('event') or {}
            kind=event.get('type') or event.get('kind')
            event_kinds.append(kind)
            if kind in ('feedback','feedback/record'):
                feedback_records.append(event)
            if kind=='command/run': command_runs.append(event)
            if kind=='command/done': command_dones.append(event)

        from urllib.parse import urlencode
        export_query=urlencode({'sessionId':session_id,'includeDescendants':'true'})
        head, _ = raw_request(base_url,'HEAD','/api/session.export?'+export_query,cookie)
        logline(evidence_log, {'type':'raw_http_exchange','at':utc(),'exchange':head})
        get, body = raw_request(base_url,'GET','/api/session.export?'+export_query,cookie)
        logline(evidence_log, {'type':'raw_http_exchange','at':utc(),'exchange':{**get,'body_omitted':True}})
        zip_entries=[]
        zip_valid=False
        zip_error=None
        if get['http_status']==200 and body.startswith(b'PK'):
            try:
                import io, zipfile
                with zipfile.ZipFile(io.BytesIO(body)) as zf:
                    zip_entries=zf.namelist()
                    zip_valid=True
            except Exception as e:
                zip_error=repr(e)
        archive_observation={
            'head':head,
            'get':{**get,'body_omitted':True},
            'zip_magic':body.startswith(b'PK'),
            'zip_valid':zip_valid,
            'zip_entries':zip_entries,
            'zip_error':zip_error,
        }
        (ART/'export-route-observation.json').write_text(json.dumps(archive_observation, indent=2, ensure_ascii=False)+'\n')

        # Independent archive probe: exchange the process-launch browser token
        # printed by the child for the ordinary signed web owner cookie. This
        # does not weaken CEF54 desktop authentication check: GPUI uses the private desktop credential,
        # which the private-cookie probe above proves is rejected. The token
        # and minted cookie are secrets and are redacted before evidence write.
        stdout.flush(); stderr.flush()
        token = None
        try:
            launch_text = (temp_root/'host.stdout.log').read_text(errors='replace') + '\n' + (temp_root/'host.stderr.log').read_text(errors='replace')
            match = re.search(r'\?token=([A-Za-z0-9_-]+)', launch_text)
            token = match.group(1) if match else None
        except Exception:
            token = None
        authenticated_archive = {'token_present_in_child_stdout': token is not None}
        if token is not None:
            parsed = urlparse(base_url)
            conn = HTTPConnection(parsed.hostname, parsed.port, timeout=20)
            conn.request('GET', '/?token='+token, headers={'host':parsed.netloc})
            signin_response = conn.getresponse()
            signin_body = signin_response.read()
            signin_headers = list(signin_response.getheaders())
            conn.close()
            set_cookies = [value for name,value in signin_headers if name.lower() == 'set-cookie']
            auth_cookie = None
            for value in set_cookies:
                first = value.split(';',1)[0]
                if first.startswith('dsh-auth-'):
                    auth_cookie = first
                    break
            authenticated_archive['signin'] = {
                'http_status': signin_response.status,
                'http_reason': signin_response.reason,
                'set_cookie_count': len(set_cookies),
                'minted_auth_cookie': auth_cookie is not None,
                'location': dict(signin_headers).get('location'),
                'body_length': len(signin_body),
            }
            if auth_cookie is not None:
                ahead, _ = raw_request(base_url,'HEAD','/api/session.export?'+export_query,auth_cookie)
                aget, abody = raw_request(base_url,'GET','/api/session.export?'+export_query,auth_cookie)
                for item in (ahead, aget):
                    item.pop('headers', None)
                zip_entries=[]
                zip_valid=False
                zip_error=None
                if aget['http_status']==200 and abody.startswith(b'PK'):
                    try:
                        import io, zipfile
                        with zipfile.ZipFile(io.BytesIO(abody)) as zf:
                            zip_entries=zf.namelist(); zip_valid=True
                    except Exception as e:
                        zip_error=repr(e)
                authenticated_archive.update({
                    'head':ahead,
                    'get':{**aget,'body_omitted':True},
                    'get_body_length':len(abody),
                    'get_body_prefix_text':abody[:160].decode('utf-8','replace') if not abody.startswith(b'PK') else None,
                    'zip_magic':abody.startswith(b'PK'),
                    'zip_valid':zip_valid,
                    'zip_entries':zip_entries,
                    'zip_error':zip_error,
                })
        (ART/'authenticated-export-archive-observation.json').write_text(json.dumps(authenticated_archive, indent=2, ensure_ascii=False)+'\n')

        def result_value(label):
            result=(command_results[label].get('result') or {})
            return result.get('value'), result
        compact_value, compact_result = result_value('compact-bare')
        export_value, export_result = result_value('export-bare')
        export_args_value, export_args_result = result_value('export-args')
        feedback_empty_value, feedback_empty_result = result_value('feedback-empty')
        feedback_text_value, feedback_text_result = result_value('feedback-text')
        unmatched_value, unmatched_result = result_value('unmatched')
        def result_text(value):
            if not isinstance(value,dict): return None
            return ((value.get('result') or {}).get('text'))
        def result_kind(value):
            if not isinstance(value,dict): return None
            return ((value.get('result') or {}).get('kind'))
        analysis={
            'compact':{
                'http_status':command_results['compact-bare']['http_status'],
                'remote_result':compact_result,
                'decoded_value':compact_value,
                'oracle_expected_fresh_session':'success text `No compactable history yet.`',
                'unsupported_fallback_observed':bool(compact_result.get('error') and 'not composed in the Rust host' in str(compact_result.get('error'))),
                'passes_oracle':result_kind(compact_value)=='success' and result_text(compact_value)=='No compactable history yet.',
            },
            'export_bare':{
                'decoded_value':export_value,
                'exact_oracle_success_copy':result_kind(export_value)=='success' and result_text(export_value)=='Session log download requested.',
            },
            'export_args':{
                'decoded_value':export_args_value,
                'exact_oracle_error_copy':result_kind(export_args_value)=='error' and result_text(export_args_value)=='The Web /export command does not accept a path.',
            },
            'feedback_empty':{
                'decoded_value':feedback_empty_value,
                'exact_oracle_usage_error':result_kind(feedback_empty_value)=='error' and result_text(feedback_empty_value)=='Feedback text is required. Usage: /feedback <text>',
            },
            'feedback_text':{
                'decoded_value':feedback_text_value,
                'durable_feedback_kinds':[event.get('type') or event.get('kind') for event in feedback_records],
                'feedback_events':feedback_records,
                'oracle_requires_kind':'feedback/record',
                'oracle_requires_no_source_event_seq_on_result':True,
                'uses_hardcoded_anonymous':'Anonymous user: anonymous.' in str(result_text(feedback_text_value)),
                'result_has_source_event_seq':isinstance(feedback_text_value,dict) and ((feedback_text_value.get('result') or {}).get('sourceEventSeq') is not None or (feedback_text_value.get('result') or {}).get('source_event_seq') is not None),
                'event_kind_matches_oracle':'feedback/record' in event_kinds,
            },
            'unmatched':{
                'remote_result':unmatched_result,
                'decoded_value':unmatched_value,
                'host_admission_none_or_null':unmatched_value is None,
            },
            'commands_list':{
                'http_status':commands_list_ex['http_status'],
                'names':command_names,
                'count':len(command_names),
                'has_compact':'compact' in command_names,
                'has_export':'export' in command_names,
                'has_feedback':'feedback' in command_names,
            },
            'export_route':archive_observation,
            'event_kinds':event_kinds,
            'command_run_events':command_runs,
            'command_done_events':command_dones,
        }
        (ART/'runtime-command-analysis.json').write_text(json.dumps(analysis, indent=2, ensure_ascii=False)+'\n')
        logline(evidence_log, {'type':'analysis','at':utc(),'analysis':analysis})
        passed=False  # lane verdict is defect-oriented; summary reports observations, not a catalog pass
        # Request shutdown through the production control protocol.
        parent.sendall(b'{"type":"shutdown"}\n')
        logline(evidence_log, {'type':'sent_shutdown','at':utc()})
        try:
            rc=proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            rc=None
        logline(evidence_log, {'type':'process_exit','at':utc(),'returncode':rc})
        passed=False
        summary={
            'status':'pass' if passed else 'fail',
            'binary_facts':binary_facts,
            'launch_at':launch_at,
            'ready_at':ready_at,
            'session_create_status':create['http_status'],
            'command_cases':{k:{'http_status':v.get('http_status'),'result':v.get('result'),'transport_exception':v.get('transport_exception')} for k,v in command_results.items()},
            'commands_list_names':command_names,
            'feedback_event_kinds':analysis['feedback_text']['durable_feedback_kinds'],
            'export_head_status':head['http_status'],
            'export_get_status':get['http_status'],
            'export_zip_entries':zip_entries,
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
        # Copy small text logs only; remove payload/cache-heavy isolated runtime state.
        for name in ('host.stdout.log','host.stderr.log'):
            src=temp_root/name
            if src.exists():
                data=src.read_bytes()
                data = re.sub(rb'\?token=[A-Za-z0-9_-]+', b'?token=<redacted-runtime-token>', data)
                (ART/name).write_bytes(data[:512*1024])
        shutil.rmtree(temp_root, ignore_errors=True)
        evidence_log.close()

if __name__=='__main__':
    try:
        sys.exit(main())
    except Exception as e:
        failure={'status':'error','error':repr(e),'at':utc()}
        (ART/'runtime-summary.json').write_text(json.dumps(failure, indent=2, ensure_ascii=False)+'\n')
        raise
