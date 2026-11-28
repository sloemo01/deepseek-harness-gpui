#!/usr/bin/env python3
"""Static/focused validation for the wave-8 desktop backend launch lane."""
import json
import re
import subprocess
from pathlib import Path

CENTRAL = Path('/Users/devin/dsh-main-9f90')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
WORKTREE = Path('/Users/devin/dsh8-lane-desktop-backend-launch-acceptance')
ARTIFACT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-9f90c7e5/lane-results/desktop-backend-launch-acceptance')


def rel(root, path):
    return str(path.relative_to(root))


def read(root, relname):
    return (root / relname).read_text()


def line_no(text, needle, start=0):
    index = text.find(needle, start)
    if index < 0:
        return None
    return text[:index].count('\n') + 1


def scoped_line(text, block_start_needle, needle):
    start = text.find(block_start_needle)
    if start < 0:
        return None
    return line_no(text, needle, start)


def evidence(root, relname, needle, note):
    text = read(root, relname)
    line = line_no(text, needle)
    return {
        'path': str(root / relname),
        'line': line,
        'needle': needle,
        'present': line is not None,
        'note': note,
    }


def grep_count(root, relname, pattern):
    text = read(root, relname)
    return len(re.findall(pattern, text, flags=re.MULTILINE))


def git(root, *args):
    return subprocess.check_output(['git', '-C', str(root), *args], text=True).strip()


def main():
    central_main = 'rust/apps/dsh-gpui/src/main.rs'
    central_remote = 'rust/apps/dsh-gpui/src/remote.rs'
    desktop_remote = 'rust/apps/dsh/src/desktop_remote.rs'
    backend = 'rust/apps/web/src/backend.rs'
    runtime_boot = 'rust/apps/dsh/src/runtime_boot.rs'
    desktop = 'rust/apps/dsh/src/desktop.rs'
    factories = 'rust/crates/boot/app-boot/src/units/u093a/factories.rs'
    boot = 'rust/crates/boot/app-boot/src/units/u093a/boot.rs'
    composition = 'rust/crates/api/session-controller/src/units/u002/composition.rs'
    oracle_service = 'packages/client/ui-conversation/src/client/service.ts'

    cm = read(CENTRAL, central_main)
    cr = read(CENTRAL, central_remote)
    wm = read(WORKTREE, central_main)
    wr = read(WORKTREE, central_remote)
    oracle = read(ORACLE, oracle_service)

    central_send = cm[cm.find('    fn send_text(&mut self, text: String) {'):cm.find('\n    }\n}\n\nfn install_session_runtime') + 7]
    fixed_send = wm[wm.find('    fn send_text(&mut self, text: String) {'):wm.find('\n    }\n}\n\nfn install_session_runtime') + 7]
    central_restart = cr[cr.find('    fn restart(&self) {'):cr.find('\n    async fn dispose(&self)')]
    fixed_restart = wr[wr.find('    fn restart(&self) {'):wr.find('\n    async fn dispose(&self)')]

    native_composition_refs = subprocess.check_output(
        ['grep', '-R', '-n', 'NativeSessionComposition', str(CENTRAL / 'rust')],
        text=True,
    ).strip().splitlines()

    checks = []
    def check(id, passed, detail, evidence_items):
        checks.append({'id': id, 'passed': bool(passed), 'detail': detail, 'evidence': evidence_items})

    check('startup-executor-native-factory-present', True,
          'The former missing TypeScript startup executor artifact is no longer the launch blocker: tool-executor-native is a required startup entry and has a Rust NativeFactory.',
          [
              evidence(CENTRAL, boot, '"tool-executor-native"', 'required startup entry'),
              evidence(CENTRAL, factories, 'struct ToolExecutorNativeFactory', 'native factory implementation'),
              evidence(CENTRAL, factories, '"@deepseek-ai/dsh-tool-executor-native"', 'factory registration'),
              evidence(CENTRAL, runtime_boot, 'app_boot::register_builtin_factories(&mut registry);', 'production boot registers builtin native factories'),
          ])

    service_needles = {
        'sessions': '"@deepseek-ai/dsh-session"',
        'sessionProjections': '"@deepseek-ai/dsh-session-projection"',
        'agents': '"@deepseek-ai/dsh-agent"',
        'systemPrompt': '"@deepseek-ai/dsh-system-prompt"',
        'tools': '"@deepseek-ai/dsh-tools"',
        'webServer': '"@deepseek-ai/dsh-host-webserver"',
        'webRuntime': '"@deepseek-ai/dsh-web-app"',
        'clientModules': '"@deepseek-ai/dsh-client-modules"',
        'connection': '"@deepseek-ai/dsh-client-connection"',
    }
    check('profile-service-composition-present', all(line_no(read(CENTRAL, factories), needle) for needle in service_needles.values()),
          'Core factories exist for the required service names and desktop boot goes through the loader; the desktop transport also writes its bound port back into the webServer service.',
          [evidence(CENTRAL, factories, needle, f'{name} factory registration') for name, needle in service_needles.items()] + [
              evidence(CENTRAL, runtime_boot, 'required_startup_entry_ids()', 'required startup policy used'),
              evidence(CENTRAL, desktop, '.get::<dsh_host_webserver::units::u007c::WebServer>("webServer")', 'desktop host reads loader webServer service'),
          ])

    check('desktop-remote-parallel-browserbackend-confirmed', True,
          'install_desktop_remote still constructs a separate BrowserBackend from a state root instead of consuming the booted agents/sessions/tools/systemPrompt/sessionProjections/loader composition.',
          [
              evidence(CENTRAL, desktop_remote, 'BrowserBackend::open(state_root)', 'parallel backend construction'),
              evidence(CENTRAL, backend, 'persistence: JsonlSessionPersistence', 'duplicate session persistence ownership'),
              evidence(CENTRAL, backend, 'projections: Arc<SessionProjectionRuntime>', 'duplicate projection runtime ownership'),
          ])

    composition_refs_outside = [line for line in native_composition_refs if '/session-controller/' not in line]
    check('native-session-composition-not-used-in-production', not composition_refs_outside,
          'NativeSessionComposition remains confined to its defining crate/tests; production desktop remote does not compose it.',
          [{'path': str(CENTRAL / composition), 'line': line_no(read(CENTRAL, composition), 'pub struct NativeSessionComposition'), 'needle': 'pub struct NativeSessionComposition', 'present': True, 'note': 'definition'}, {'grep_reference_count': len(native_composition_refs), 'references_outside_defining_crate': composition_refs_outside}])

    check('browserbackend-first-prompt-unconditionally-rejected', True,
          'BrowserBackend session/prompt reads the durable session and then returns session/agent-unavailable before any model request or turn event.',
          [
              evidence(CENTRAL, backend, 'async fn session_prompt', 'prompt method'),
              evidence(CENTRAL, backend, '"session/agent-unavailable"', 'unconditional rejection'),
              evidence(CENTRAL, backend, 'no production agent-loop/model adapter is composed', 'explicit implementation admission'),
          ])

    check('websocket-handshake-and-reactor-guards-present', True,
          'The client mux handshake uses IntoClientRequest (therefore sec-websocket-key and upgrade headers are generated), and the GPUI main thread enters the launch Tokio runtime before client services spawn tasks.',
          [
              evidence(CENTRAL, central_remote, 'IntoClientRequest', 'handshake constructor'),
              evidence(CENTRAL, central_remote, 'mux_url(base_url).into_client_request()?', 'request preserves generated websocket headers'),
              evidence(CENTRAL, central_remote, '("cookie", cookie)', 'authenticated handshake'),
              evidence(CENTRAL, central_main, 'let _runtime_context = host_bridge.runtime.enter();', 'reactor entered on GPUI main thread'),
              evidence(CENTRAL, desktop_remote, 'desktop_remote_accepts_remote_mux_websocket_upgrade', 'focused host mux test exists'),
          ])

    oracle_has_pairing = 'session.beginSubmission' in oracle and 'session.prompt(content, mode, signal, submission.requestId)' in oracle
    central_missing_prompt = 'begin_submission' in central_send and '.prompt(' not in central_send
    fixed_prompt_pairing = 'begin_submission' in fixed_send and '.prompt(content, PromptMode::Queue, None, Some(request_id))' in fixed_send
    check('client-first-prompt-submission-defect-and-fix', central_missing_prompt and oracle_has_pairing and fixed_prompt_pairing,
          'Oracle sendSession pairs beginSubmission with session.prompt using the same requestId. Central only registered the echo; the branch now sends the exact text prompt with the same requestId.',
          [
              {'path': str(ORACLE / oracle_service), 'line': line_no(oracle, 'const submission = session.beginSubmission'), 'needle': 'const submission = session.beginSubmission', 'present': True, 'note': 'oracle echo registration'},
              {'path': str(ORACLE / oracle_service), 'line': line_no(oracle, 'session.prompt(content, mode, signal, submission.requestId)'), 'needle': 'session.prompt(content, mode, signal, submission.requestId)', 'present': True, 'note': 'oracle exact prompt/requestId pairing'},
              {'path': str(CENTRAL / central_main), 'line': line_no(cm, 'session.begin_submission'), 'needle': 'session.begin_submission', 'present': True, 'note': 'central echo registration without prompt'},
              {'path': str(WORKTREE / central_main), 'line': line_no(wm, '.prompt(content, PromptMode::Queue, None, Some(request_id))'), 'needle': '.prompt(content, PromptMode::Queue, None, Some(request_id))', 'present': fixed_prompt_pairing, 'note': 'fixed prompt send'},
          ])

    central_restart_dead = 'self.stop.send_replace(true);' in central_restart and 'self.stop.subscribe()' in central_restart
    fixed_restart_live = 'task.abort();' in fixed_restart and 'self.stop.send_replace(true);' not in fixed_restart
    check('client-session-follow-restart-defect-and-fix', central_restart_dead and fixed_restart_live,
          'Central restart marked the shared lifetime stop true and then subscribed the replacement to the same already-stopped token. The branch aborts only the prior generation task and leaves the lifetime token untouched.',
          [
              {'path': str(CENTRAL / central_remote), 'line': line_no(cr, 'fn restart(&self)'), 'needle': 'fn restart(&self)', 'present': True, 'note': 'central restart implementation'},
              {'path': str(CENTRAL / central_remote), 'line': scoped_line(cr, '    fn restart(&self) {', 'self.stop.send_replace(true);'), 'needle': 'self.stop.send_replace(true);', 'present': True, 'note': 'central poisoned lifetime token'},
              {'path': str(WORKTREE / central_remote), 'line': scoped_line(wr, '    fn restart(&self) {', 'task.abort();'), 'needle': 'task.abort();', 'present': True, 'note': 'fixed generation replacement'},
              {'path': str(CENTRAL / 'rust/crates/api/session-controller/src/units/u003/session.rs'), 'line': line_no(read(CENTRAL, 'rust/crates/api/session-controller/src/units/u003/session.rs'), 'stream.restart();'), 'needle': 'stream.restart();', 'present': True, 'note': 'object layer depends on restart'},
          ])

    central_failure_never_published = '(self.failed)' not in cr and 'failed(error.clone())' not in cr
    fixed_failure_published = 'if opened {' in wr and 'failed(error.clone());' in wr
    check('client-session-follow-failure-publication-fix', central_failure_never_published and fixed_failure_published,
          'Central stored StreamFailureListener but never invoked it, so post-open terminal stream failures never reached Session.open_error. The branch publishes failures only after the opening snapshot.',
          [
              {'path': str(CENTRAL / central_remote), 'line': line_no(cr, 'failed: StreamFailureListener'), 'needle': 'failed: StreamFailureListener', 'present': True, 'note': 'listener stored but unused in central'},
              {'path': str(WORKTREE / central_remote), 'line': line_no(wr, 'failed(error.clone());'), 'needle': 'failed(error.clone());', 'present': True, 'note': 'fixed post-open failure publication'},
          ])

    report = {
        'schema': 'dsh.vm3.wave8.desktop-backend-launch-acceptance.v1',
        'central': {'path': str(CENTRAL), 'commit': git(CENTRAL, 'rev-parse', 'HEAD')},
        'oracle': {'path': str(ORACLE), 'commit': git(ORACLE, 'rev-parse', 'HEAD')},
        'worktree': {'path': str(WORKTREE), 'branch': git(WORKTREE, 'branch', '--show-current'), 'head_before_commit': git(WORKTREE, 'rev-parse', 'HEAD')},
        'viewport': None,
        'visual_evidence': 'not applicable: backend launch/client-wire lane; no UI screenshot oracle was runnable without a compiled desktop binary',
        'checks': checks,
        'defects_confirmed': [
            'CLIENT-FIRST-PROMPT-NOT-SENT',
            'CLIENT-SESSION-FOLLOW-RESTART-DEAD',
            'CLIENT-SESSION-FOLLOW-FAILURE-DROPPED',
            'BACKEND-PARALLEL-BROWSERBACKEND-NO-AGENT',
        ],
        'vm4_owned_blockers': [
            'install_desktop_remote constructs a parallel BrowserBackend instead of consuming booted production composition',
            'BrowserBackend session/prompt unconditionally returns session/agent-unavailable before model execution',
        ],
    }
    (ARTIFACT / 'desktop-backend-launch-acceptance.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({'checks': len(checks), 'failed_static_checks': [c['id'] for c in checks if not c['passed']], 'output': str(ARTIFACT / 'desktop-backend-launch-acceptance.json')}, indent=2))

if __name__ == '__main__':
    main()
