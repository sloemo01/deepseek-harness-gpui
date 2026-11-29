#!/usr/bin/env python3
"""Exact-source mechanical validation for fleet51 double-escape-cancel-residual."""
import datetime
import hashlib
import json
import pathlib
import subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
PREV45 = '94dca89161d346718661593dcac0d0b06be36273'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def git(args, ok=True):
    r = subprocess.run(['git', '-C', REPO, *args], text=True, capture_output=True)
    if ok and r.returncode:
        raise RuntimeError(r.stderr)
    return r


def show(path, commit=COMMIT):
    return git(['show', f'{commit}:{path}']).stdout


def exists(path, commit=COMMIT):
    return git(['cat-file', '-e', f'{commit}:{path}'], ok=False).returncode == 0


def numbered(text, start, end):
    rows = text.splitlines()
    return ''.join(f'{i:6}\t{rows[i-1]}\n' for i in range(start, min(end, len(rows)) + 1))


def grep(pattern, paths):
    r = git(['grep', '-n', '-E', pattern, COMMIT, '--', *paths], ok=False)
    return r.stdout + r.stderr


def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def find_lines(text, needle):
    return [i for i, line in enumerate(text.splitlines(), 1) if needle in line]


def block(text, begin, end):
    a = text.index(begin)
    b = text.index(end, a)
    return text[a:b]

main = show('rust/apps/dsh-gpui/src/main.rs')
shortcuts = show('rust/apps/dsh-gpui/src/shortcuts.rs')
fixed = show('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs')
u121c_mod = show('rust/crates/client/ui-conversation/src/units/u121c/mod.rs')
u121c_shortcut = show('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs')
u121c_stop = show('rust/crates/client/ui-conversation/src/units/u121c/stop.rs')
apply = show('rust/crates/client/ui-conversation/src/units/u121a/apply.rs')
input_bar = show('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session = show('rust/crates/api/session-controller/src/units/u003/session.rs')
shortcuts_config = show('rust/crates/client/shortcuts/src/units/u144a/mod.rs')

# Exact oracle snippets from the frozen oracle checkout (no writes).
def oracle_excerpt(path, start, end):
    text = (ORACLE / path).read_text()
    return f'===== {path}:{start}-{end} =====\n' + numbered(text, start, end) + '\n'

oracle_parts = [
    oracle_excerpt('packages/client/ui-conversation/src/client/stop-sequence.ts', 14, 52),
    oracle_excerpt('packages/client/shortcuts/src/index.ts', 9, 12),
    oracle_excerpt('packages/client/shortcuts/README.md', 32, 32),
    oracle_excerpt('packages/client/ui-conversation/README.md', 159, 159),
    oracle_excerpt('packages/client/ui-conversation/src/client/stop-shortcut.ts', 18, 64),
    oracle_excerpt('packages/client/shortcuts/src/client/dom.ts', 31, 101),
    oracle_excerpt('packages/client/shortcuts/src/client/native.ts', 15, 31),
    oracle_excerpt('packages/client/ui-conversation/src/client/apply.ts', 262, 296),
    oracle_excerpt('packages/api/session-controller/src/client/sessions/session.ts', 371, 388),
    oracle_excerpt('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', 123, 141),
    oracle_excerpt('packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts', 74, 139),
]
(ART / 'oracle-excerpts.txt').write_text('\n'.join(oracle_parts))

candidate_ranges = [
    ('rust/apps/dsh-gpui/src/main.rs', main, 5218, 5250, 'composer event subscription: Stop exists, no Escape input event'),
    ('rust/apps/dsh-gpui/src/main.rs', main, 9540, 9605, 'shortcut_key_down: generic fixed/configurable shortcut dispatch; no Escape stop path'),
    ('rust/apps/dsh-gpui/src/main.rs', main, 9727, 9745, 'escape_key_down: only closes drawer surface'),
    ('rust/apps/dsh-gpui/src/main.rs', main, 13691, 13735, 'stop_composer: Stop-button session.cancel and runtime.error failure'),
    ('rust/apps/dsh-gpui/src/main.rs', main, 19070, 19092, 'InputBarFacts projection: toast hardcoded None'),
    ('rust/apps/dsh-gpui/src/main.rs', main, 20650, 20712, 'root event registration: capture shortcut dispatch, bubble escape fallback, pointer modality only'),
    ('rust/apps/dsh-gpui/src/shortcuts.rs', shortcuts, 238, 267, 'production fixed shortcut registration'),
    ('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs', fixed, 20, 75, 'production fixed command list'),
    ('rust/crates/client/ui-conversation/src/units/u121c/mod.rs', u121c_mod, 1, 10, 'u121c exports only contracts; stop/shortcut modules are not compiled'),
    ('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs', u121c_shortcut, 70, 135, 'orphan EscapeShortcut implementation'),
    ('rust/crates/client/ui-conversation/src/units/u121c/stop.rs', u121c_stop, 30, 132, 'orphan StopSequence implementation'),
    ('rust/crates/client/shortcuts/src/units/u144a/mod.rs', shortcuts_config, 22, 35, 'stop_sequence_ms data definition'),
    ('rust/crates/client/ui-conversation/src/units/u121a/apply.rs', apply, 385, 410, 'dead fixed input/response.stop helper definitions'),
    ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', input_bar, 479, 496, 'InputBarEvent enum has no Escape event'),
    ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', input_bar, 750, 775, 'composer menu child consumes Escape when menu open'),
    ('rust/crates/api/session-controller/src/units/u003/session.rs', session, 610, 635, 'lower session.cancel stores prompt_error on failure'),
]
parts = []
for path, text, start, end, note in candidate_ranges:
    parts.append(f'===== {path}:{start}-{end} — {note} =====\n' + numbered(text, start, end) + '\n')
(ART / 'candidate-excerpts.txt').write_text('\n'.join(parts))

# Machine-readable greps restricted to production-ish rust/apps and rust/crates (migration snapshots excluded).
grep_results = {
    'stop_sequence_references': grep('stop_sequence|StopSequence', ['rust/apps', 'rust/crates/client', 'rust/crates/api']),
    'escape_shortcut_references': grep('EscapeShortcut|EscapeTargetFacts|EscapeKeyEvent', ['rust/apps', 'rust/crates/client']),
    'cancel_host_route_references': grep('cancel_active_session|session/cancel-request', ['rust/apps', 'rust/crates']),
    'fixed_stop_references': grep('fixed_stop_shortcut|response\\.stop', ['rust/apps', 'rust/crates/client']),
    'stop_sequence_ms_references': grep('stop_sequence_ms|stopSequenceMs', ['rust/apps', 'rust/crates/client']),
    'prompt_error_projection_references': grep('prompt_error|prompt_error_text|PromptErrorSurface', ['rust/apps/dsh-gpui/src', 'rust/crates/client/ui-conversation/src']),
}
(ART / 'exact-commit-grep.json').write_text(json.dumps(grep_results, indent=2, sort_keys=True))
(ART / 'exact-commit-grep.txt').write_text('\n\n'.join(f'===== {k} =====\n{v}' for k, v in grep_results.items()))

checks = []
def check(name, passed, evidence, status_pass='pass_static', status_fail='fail'):
    checks.append({'check': name, 'status': status_pass if passed else status_fail, 'evidence': evidence})

escape_block = block(main, '    fn escape_key_down', '    fn begin_settings_open')
shortcut_block = block(main, '    fn shortcut_key_down', '    fn shortcut_key_up')
root_block = block(main, '.capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {', '.on_scroll_wheel')
constructor_stop_missing = 'stop_sequence' not in main
check('production double-Escape cancellation path exists', not constructor_stop_missing and 'cancel_active_session' in main, {
    'main_stop_sequence_references': find_lines(main, 'stop_sequence'),
    'main_cancel_active_session_references': find_lines(main, 'cancel_active_session'),
    'main_cancel_request_references': find_lines(main, 'session/cancel-request'),
    'stop_sequence_file_exists': exists('rust/apps/dsh-gpui/src/stop_sequence.rs'),
    'escape_block': escape_block.strip(),
})
check('first Escape arms and second Escape cancels through same scoped cancel operation as Stop button', 'stop_sequence.press' in main and 'cancel_active_session' in main, {
    'stop_composer_lines': find_lines(main, 'fn stop_composer') + find_lines(main, 'session.cancel().await'),
    'escape_block_lines': find_lines(main, 'fn escape_key_down'),
})
check('stopSequenceMs is validated/synchronized and reread by production sequence', 'stopSequenceMs' in main or 'stop_sequence_ms' in main, {
    'main_stopSequenceMs_lines': find_lines(main, 'stopSequenceMs') + find_lines(main, 'stop_sequence_ms'),
    'config_definition_lines': find_lines(shortcuts_config, 'stop_sequence_ms'),
    'grep': grep_results['stop_sequence_ms_references'],
})
check('inclusive endpoint, interval+1 expiry, and volatile reread operate in production', 'now <= first.deadline' in main and 'saturating_add(1)' in main, {
    'orphan_stop_rs_lines': find_lines(u121c_stop, 'now <= first.deadline') + find_lines(u121c_stop, 'saturating_add(1)'),
    'u121c_module_declares_stop_or_shortcut': 'mod stop' in u121c_mod or 'mod shortcut' in u121c_mod,
    'main_contains_sequence_logic': 'now <= first.deadline' in main,
})
check('session/turn/generation/region identity invalidation is production-wired', 'target_identity.2 == target.generation' in main, {
    'main_target_identity_lines': find_lines(main, 'target_identity'),
    'orphan_hardcoded_generation_lines': find_lines(u121c_shortcut, 'generation: 0'),
    'oracle_generation_is_binding_object': 'generation: binding' in (ORACLE / 'packages/client/ui-conversation/src/client/stop-shortcut.ts').read_text(),
})
check('non-Escape input, pointer, focus, blur, composition, modal mutation, and lifecycle reset production sequence', 'stop_sequence.reset' in shortcut_block or 'stop_sequence.reset' in root_block, {
    'shortcut_key_down_reset_lines': find_lines(shortcut_block, 'stop_sequence.reset'),
    'root_pointer_reset_lines': find_lines(root_block, 'stop_sequence.reset'),
    'main_reset_lines': find_lines(main, 'stop_sequence.reset'),
})
check('Conversation occurrence/region hit-test ownership equivalent exists', 'data-conversation-session' in main and 'data-conversation-region' in main, {
    'main_conversation_hit_test_lines': find_lines(main, 'data-conversation-session') + find_lines(main, 'data-conversation-region'),
    'escape_target_facts_use_lines_outside_own_module': [line for line in grep_results['escape_shortcut_references'].splitlines() if 'u121c/shortcut.rs' not in line],
})
check('composer menu/local child arbitration can run before shell bubble Escape fallback', '.on_key_down(cx.listener(Self::escape_key_down))' in main and 'cx.stop_propagation();' in input_bar, {
    'root_registration_lines': find_lines(main, '.on_key_down(cx.listener(Self::escape_key_down))'),
    'capture_shortcut_registration_lines': find_lines(main, '.capture_key_down(cx.listener(Self::shortcut_key_down))'),
    'input_menu_escape_lines': find_lines(input_bar, 'CommandMenuKey'),
    'note': 'This narrow fleet45 routing ordering changed; there is still no fixed stop sequence behind it.',
}, status_pass='pass_static_partial')
check('valid Escape is consumed into a production fixed stop sequence after arbitration', 'stop_sequence.press' in escape_block, {
    'escape_block': escape_block.strip(),
    'main_stop_sequence_references': find_lines(main, 'stop_sequence'),
})
check('approval/question pending interactions block and invalidate cancellation', 'pending_interactions' in escape_block or 'has_pending_interaction' in main, {
    'main_pending_interaction_lines': find_lines(main, 'pending_interaction') + find_lines(main, 'pending_interactions'),
    'orphan_has_pending_lines': find_lines(u121c_shortcut, 'has_pending_interaction'),
})
check('production fixed registry publishes response.stop Esc Esc metadata', 'response.stop' in shortcuts or 'response.stop' in fixed, {
    'shortcuts_response_stop_lines': find_lines(shortcuts, 'response.stop'),
    'fixed_response_stop_lines': find_lines(fixed, 'response.stop'),
    'fixed_command_ids': [line.strip() for line in fixed.splitlines() if 'fixed.' in line and '=>' in line],
    'dead_helper_lines': find_lines(apply, 'fixed_stop_shortcut') + find_lines(apply, 'response.stop'),
})
check('lower-level cancellation failure records promptError op stop', 'PromptOperation::Stop' in session and 'prompt_error = Some' in session, {
    'session_lines': find_lines(session, 'prompt_error = Some') + find_lines(session, 'PromptOperation::Stop'),
})
check('composer toast projects cancellation promptError', 'toast: None' not in main and 'prompt_error' in main, {
    'main_toast_none_lines': find_lines(main, 'toast: None'),
    'main_prompt_error_lines': find_lines(main, 'prompt_error'),
    'stop_runtime_error_lines': find_lines(main, 'runtime.error = Some(error.to_string())'),
})

hashes = {}
for path in [
    'rust/apps/dsh-gpui/src/main.rs',
    'rust/apps/dsh-gpui/src/shortcuts.rs',
    'rust/apps/dsh-gpui/src/stop_sequence.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/mod.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/stop.rs',
    'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
    'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
    'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'rust/crates/api/session-controller/src/units/u003/session.rs',
]:
    row = {}
    for label, commit in [('fleet45', PREV45), ('candidate', COMMIT)]:
        if exists(path, commit):
            text = show(path, commit)
            row[label] = {'exists': True, 'sha256': sha_text(text), 'bytes': len(text.encode())}
        else:
            row[label] = {'exists': False}
    row['changed_or_deleted'] = row['fleet45'] != row['candidate']
    hashes[path] = row
(ART / 'fleet45-file-comparison.json').write_text(json.dumps(hashes, indent=2, sort_keys=True))

summary = {
    'candidate_commit': COMMIT,
    'oracle_commit': subprocess.check_output(['git', '-C', str(ORACLE), 'rev-parse', 'HEAD'], text=True).strip(),
    'generated_at': utc(),
    'method': 'mechanical exact-source git-show validation; no mutable candidate checkout source used',
    'checks': checks,
    'failed_checks': [c['check'] for c in checks if c['status'].startswith('fail')],
    'critical_evidence': {
        'stop_sequence_rs_deleted_at_candidate': not exists('rust/apps/dsh-gpui/src/stop_sequence.rs'),
        'u121c_mod_rs': u121c_mod.strip(),
        'main_escape_handler': escape_block.strip(),
    },
}
(ART / 'static-checks.json').write_text(json.dumps(summary, indent=2, sort_keys=True))
(ART / 'pass-fail-matrix.json').write_text(json.dumps(checks, indent=2, sort_keys=True))
print(json.dumps({'failed': len(summary['failed_checks']), 'total': len(checks), 'stop_sequence_deleted': summary['critical_evidence']['stop_sequence_rs_deleted_at_candidate']}, sort_keys=True))
