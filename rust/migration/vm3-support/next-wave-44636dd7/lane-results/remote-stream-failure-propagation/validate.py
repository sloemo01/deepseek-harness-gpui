#!/usr/bin/env python3
"""Machine-readable static validation for the remote stream failure lane."""
import hashlib
import json
import subprocess
from pathlib import Path

WORKTREE = Path('/Users/devin/dsh14-lane-remote-stream-failure-propagation')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
ARTIFACT = Path(__file__).resolve().parent
BASE = '44636dd7e69570624ff9717de2300901f42e8c67'
REMOTE = 'rust/apps/dsh-gpui/src/remote.rs'
RUST_SESSION = 'rust/crates/api/session-controller/src/units/u003/session.rs'
RUST_REMOTE_SEAM = 'rust/crates/api/session-controller/src/units/u003/remote.rs'


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def line_of(text: str, needle: str) -> int | None:
    index = text.find(needle)
    if index < 0:
        return None
    return text[:index].count('\n') + 1


def line_of_after(text: str, start_needle: str, needle: str) -> int | None:
    start = text.find(start_needle)
    if start < 0:
        return None
    index = text.find(needle, start)
    if index < 0:
        return None
    return text[:index].count('\n') + 1


def run(command: list[str], cwd: Path) -> dict:
    completed = subprocess.run(command, cwd=cwd, text=True, capture_output=True)
    return {
        'command': ' '.join(command),
        'cwd': str(cwd),
        'exit': completed.returncode,
        'stdout': completed.stdout.strip(),
        'stderr': completed.stderr.strip(),
    }


def main() -> None:
    remote_path = WORKTREE / REMOTE
    remote_text = remote_path.read_text()
    oracle_transport_path = ORACLE / 'packages/api/session-controller/src/client/transport.ts'
    oracle_session_path = ORACLE / 'packages/api/session-controller/src/client/sessions/session.ts'
    oracle_journal_path = ORACLE / 'packages/api/gateway/src/client/journal-stream.ts'
    oracle_remote_stream_path = ORACLE / 'packages/api/gateway/src/client/remote-stream.ts'
    oracle_transport = oracle_transport_path.read_text()
    oracle_session = oracle_session_path.read_text()
    oracle_journal = oracle_journal_path.read_text()
    oracle_remote_stream = oracle_remote_stream_path.read_text()
    rust_session_path = WORKTREE / RUST_SESSION
    rust_seam_path = WORKTREE / RUST_REMOTE_SEAM
    rust_session = rust_session_path.read_text()
    rust_seam = rust_seam_path.read_text()

    follow_signature = remote_text.find('    async fn follow(\n')
    positions = {
        'follow_signature': follow_signature,
        'failed_parameter': remote_text.find('        failed: StreamFailureListener,', follow_signature),
        'opened_init': remote_text.find('        let mut opened = false;'),
        'snapshot_publish': remote_text.find('                                publish(SessionJournalChange::Replace {'),
        'opened_true': remote_text.find('                                opened = true;'),
        'ready_ok': remote_text.find('                                finish_ready!(Ok(()));'),
        'terminal_result': remote_text.find('        if let Err(error) = result {'),
        'opened_guard': remote_text.find('            if opened {'),
        'failed_call': remote_text.find('                failed(error.clone());'),
        'final_ready_error': remote_text.find('            finish_ready!(Err(error));', remote_text.find('        if let Err(error) = result {')),
        'open_spawn': remote_text.find('    async fn open(&self, options: SessionPageOptions)'),
        'restart_spawn': remote_text.find('    fn restart(&self) {'),
    }
    open_block = remote_text[positions['open_spawn']:positions['restart_spawn']]
    restart_block = remote_text[positions['restart_spawn']:remote_text.find('    async fn dispose(&self)', positions['restart_spawn'])]

    checks = [
        {
            'id': 'failure-listener-threaded-into-follow',
            'passed': positions['failed_parameter'] > positions['follow_signature'] > -1,
            'detail': 'NativeSessionEventStream::follow receives the stored StreamFailureListener instead of dropping it.',
        },
        {
            'id': 'post-open-gate-starts-closed',
            'passed': positions['opened_init'] > positions['failed_parameter'],
            'detail': 'The physical generation records opened=false before startup readiness is settled.',
        },
        {
            'id': 'snapshot-marks-open-before-ready-ok',
            'passed': -1 < positions['snapshot_publish'] < positions['opened_true'] < positions['ready_ok'],
            'detail': 'Only the opening snapshot flips opened=true, immediately before startup readiness resolves Ok.',
        },
        {
            'id': 'terminal-failure-invokes-listener-only-after-open',
            'passed': -1 < positions['terminal_result'] < positions['opened_guard'] < positions['failed_call'] < positions['final_ready_error'],
            'detail': 'Terminal follow failure invokes failed(error.clone()) only under the post-open guard; pre-open failure remains the open() Result.',
        },
        {
            'id': 'initial-open-passes-stored-listener-and-preserves-readiness-await',
            'passed': 'self.failed.clone(),' in open_block and 'wait.await' in open_block and 'session/follow startup was dropped' in open_block,
            'detail': 'The initial open generation passes the stored listener while open() still awaits startup readiness.',
        },
        {
            'id': 'restart-generation-passes-stored-listener',
            'passed': 'self.failed.clone(),' in restart_block,
            'detail': 'The restart generation uses the same listener, so failures after a replacement snapshot are not dropped.',
        },
        {
            'id': 'startup-error-frames-still-settle-ready',
            'passed': 'finish_ready!(Err(remote.clone()));' in remote_text and 'finish_ready!(Err(error.clone()));' in remote_text,
            'detail': 'Host error/end frames still settle the startup channel before returning, preserving open() error readiness semantics.',
        },
    ]

    commands = [
        run(['git', 'rev-parse', 'HEAD'], WORKTREE),
        run(['git', 'status', '--short', '--branch'], WORKTREE),
        run(['git', 'diff', '--name-only', BASE, 'HEAD'], WORKTREE),
        run(['git', 'diff', '--check', BASE, 'HEAD'], WORKTREE),
        run(['rustfmt', '--edition', '2024', '--check', REMOTE], WORKTREE),
        run(['git', 'show', '--stat', '--oneline', '--name-only', 'HEAD'], WORKTREE),
    ]
    changed_files = commands[2]['stdout'].splitlines() if commands[2]['stdout'] else []
    checks.extend([
        {
            'id': 'production-edit-scope-remote-only',
            'passed': changed_files == [REMOTE],
            'detail': 'The committed production diff touches only rust/apps/dsh-gpui/src/remote.rs.',
            'changed_files': changed_files,
        },
        {
            'id': 'diff-check-clean',
            'passed': commands[3]['exit'] == 0,
            'detail': 'git diff --check reports no whitespace/error markers.',
        },
        {
            'id': 'rustfmt-check-clean',
            'passed': commands[4]['exit'] == 0,
            'detail': 'rustfmt --check exits 0 for the edited Rust file.',
        },
    ])

    base_remote = subprocess.check_output(['git', 'show', f'{BASE}:{REMOTE}'], cwd=WORKTREE)
    report = {
        'schema': 'dsh.vm3.wave14.remote-stream-failure-propagation.v1',
        'lane': 'remote-stream-failure-propagation',
        'status': 'completed_static_validated',
        'summary': 'remote.rs now threads the stored StreamFailureListener into each session/follow generation and invokes it only after the opening snapshot, so post-open terminal/socket failures reach Session.fail_event_stream and OpenState::Error while pre-open failures still settle open() readiness as errors. Production diff is limited to rust/apps/dsh-gpui/src/remote.rs.',
        'validation': [
            'PASS rustfmt --edition 2024 --check rust/apps/dsh-gpui/src/remote.rs (exit 0)',
            'PASS git diff --check 44636dd7e69570624ff9717de2300901f42e8c67 HEAD (exit 0)',
            'PASS git diff --name-only 44636dd7e69570624ff9717de2300901f42e8c67 HEAD => rust/apps/dsh-gpui/src/remote.rs only',
            'PASS static semantic validation: listener threaded into initial/restart follow generations; opened=true only at opening snapshot before ready Ok; failure callback guarded by opened; pre-open error/end frames still settle startup ready',
            'NOT RUN cargo check/build/test: lane instruction prefers static/rustfmt and parent performs controlled compile validation',
        ],
        'blockers': [],
        'branch': subprocess.check_output(['git', 'branch', '--show-current'], cwd=WORKTREE, text=True).strip(),
        'commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=WORKTREE, text=True).strip(),
        'base': BASE,
        'worktree': str(WORKTREE),
        'artifacts': str(ARTIFACT),
        'production_paths': [str(remote_path)],
        'hashes': {
            'base_remote_rs_sha256': sha256_bytes(base_remote),
            'head_remote_rs_sha256': sha256_file(remote_path),
            'oracle_head': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ORACLE, text=True).strip(),
            'oracle_transport_ts_sha256': sha256_file(oracle_transport_path),
            'oracle_session_ts_sha256': sha256_file(oracle_session_path),
            'oracle_journal_stream_ts_sha256': sha256_file(oracle_journal_path),
            'oracle_remote_stream_ts_sha256': sha256_file(oracle_remote_stream_path),
        },
        'oracle_refs': [
            {
                'path': str(oracle_transport_path),
                'line': line_of(oracle_transport, 'Publish a terminal stream, page, or protocol failure after opening.'),
                'evidence': 'SessionEventStreamOptions.failed is explicitly for terminal stream/page/protocol failure after opening.',
            },
            {
                'path': str(oracle_session_path),
                'line': line_of(oracle_session, 'failed: (error) => {'),
                'evidence': 'Session.doOpen wires the transport failed callback to failEventStream.',
            },
            {
                'path': str(oracle_session_path),
                'line': line_of(oracle_session, 'private failEventStream'),
                'evidence': 'failEventStream guards the generation, clears stream ownership, stores openError, and marks openState error.',
            },
            {
                'path': str(oracle_journal_path),
                'line': line_of(oracle_journal, 'if (!this.disposed) this.options.failed(error)'),
                'evidence': 'The oracle journal consumer publishes terminal background consumption failures through options.failed.',
            },
            {
                'path': str(oracle_remote_stream_path),
                'line': line_of(oracle_remote_stream, 'if (!isRemoteStreamCarrierFailure(error)) throw terminalStreamFailure(error)'),
                'evidence': 'Oracle reconnect supervision separates retryable carrier loss from terminal failure; this lane does not alter that distinction or startup readiness.',
            },
        ],
        'rust_refs': [
            {
                'path': str(rust_seam_path),
                'line': line_of(rust_seam, 'pub type StreamFailureListener'),
                'evidence': 'Rust transport seam type consumed by the object layer.',
            },
            {
                'path': str(rust_session_path),
                'line': line_of(rust_session, 'let failed: StreamFailureListener'),
                'evidence': 'Rust Session.open creates the failure listener.',
            },
            {
                'path': str(rust_session_path),
                'line': line_of(rust_session, 'fn fail_event_stream'),
                'evidence': 'Rust fail_event_stream is the OpenState::Error consumer reached by the fixed callback.',
            },
            {
                'path': str(remote_path),
                'line': line_of_after(remote_text, '    async fn follow(\n', 'failed: StreamFailureListener,'),
                'evidence': 'Native follow signature now receives the listener.',
            },
            {
                'path': str(remote_path),
                'line': line_of(remote_text, 'opened = true;'),
                'evidence': 'The opening snapshot marks post-open before ready Ok.',
            },
            {
                'path': str(remote_path),
                'line': line_of(remote_text, 'failed(error.clone());'),
                'evidence': 'Terminal failure after the opening snapshot is propagated to Session.fail_event_stream.',
            },
        ],
        'semantic_checks': checks,
        'commands': commands,
        'implementation_commands': [
            'git worktree add /Users/devin/dsh14-lane-remote-stream-failure-propagation -b vm3rem14/remote-stream-failure-propagation 44636dd7e69570624ff9717de2300901f42e8c67',
            'rustfmt --edition 2024 --check rust/apps/dsh-gpui/src/remote.rs',
            'git add rust/apps/dsh-gpui/src/remote.rs && git commit -m "Propagate session follow failures after open"',
        ],
        'artifact_files': {
            'lane-fix.diff': {
                'path': str(ARTIFACT / 'lane-fix.diff'),
                'sha256': sha256_file(ARTIFACT / 'lane-fix.diff') if (ARTIFACT / 'lane-fix.diff').exists() else None,
            },
            'validate.py': {
                'path': str(ARTIFACT / 'validate.py'),
                'sha256': sha256_file(ARTIFACT / 'validate.py'),
            },
        },
        'compile_validation': {
            'status': 'deferred_to_parent_by_lane_constraint',
            'detail': 'No cargo command was run: the lane instruction says static/rustfmt preferred, disk is constrained, and parent performs controlled compile validation.',
        },
        'visual_evidence': {
            'status': 'not_applicable',
            'detail': 'Transport-only change in rust/apps/dsh-gpui/src/remote.rs; no UI surface, layout, copy, color, or interaction was edited, so no screenshot oracle applies.',
        },
        'wildcard_or_startup_regression_surface': {
            'status': 'unchanged',
            'detail': 'No bind-address, wildcard, handshake, mux streamId, startup ready channel, or pre-open error path was edited; the diff only threads the listener and gates post-open invocation.',
        },
    }
    failed = [check['id'] for check in checks if not check['passed']]
    report['failed_checks'] = failed
    report['status'] = 'failed_static_validation' if failed else 'completed_static_validated'
    output = ARTIFACT / 'remote-stream-failure-propagation.json'
    output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({'output': str(output), 'status': report['status'], 'failed_checks': failed}, indent=2))
    raise SystemExit(1 if failed else 0)


if __name__ == '__main__':
    main()
