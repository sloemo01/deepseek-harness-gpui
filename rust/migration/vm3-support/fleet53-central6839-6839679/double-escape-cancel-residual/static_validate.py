#!/usr/bin/env python3
"""Exact-source mechanical validation for fleet53 double-escape-cancel-residual.

Uses git show at the exact candidate commit only; never reads the mutable gpui checkout.
"""
import hashlib
import json
import pathlib
import subprocess
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '6839679c8d6163bd9a392e397c242a1b385b661f'
BIN = pathlib.Path('/Users/devin/dsh-fleet53-runtime/dsh-gpui')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json')

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def git_show(path):
    return subprocess.check_output(['git', '-C', REPO, 'show', f'{COMMIT}:{path}'], text=True)

def grep_commit(pattern, paths):
    cmd = ['git', '-C', REPO, 'grep', '-nE', pattern, COMMIT, '--'] + paths
    result = subprocess.run(cmd, text=True, capture_output=True)
    return [line for line in result.stdout.splitlines() if line]

def numbered(text, start, end):
    rows = text.splitlines()
    return '\n'.join(f'{i:5}: {rows[i-1]}' for i in range(start, min(end, len(rows)) + 1))

def line_numbers(text, needle):
    return [i for i, line in enumerate(text.splitlines(), 1) if needle in line]

def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

main = git_show('rust/apps/dsh-gpui/src/main.rs')
shortcuts = git_show('rust/apps/dsh-gpui/src/shortcuts.rs')
registry = git_show('rust/crates/client/shortcuts/src/units/u144a/registry.rs')
shortcut_mod = git_show('rust/crates/client/shortcuts/src/units/u144a/mod.rs')
apply = git_show('rust/crates/client/ui-conversation/src/units/u121a/apply.rs')
fixed = git_show('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs')
u121c_mod = git_show('rust/crates/client/ui-conversation/src/units/u121c/mod.rs')
u121c_stop = git_show('rust/crates/client/ui-conversation/src/units/u121c/stop.rs')
u121c_shortcut = git_show('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs')
session = git_show('rust/crates/api/session-controller/src/units/u003/session.rs')

production_refs = {
    'main_StopSequence': line_numbers(main, 'StopSequence'),
    'main_EscapeShortcut': line_numbers(main, 'EscapeShortcut'),
    'main_mod_stop_sequence': line_numbers(main, 'mod stop_sequence'),
    'main_cancel_active_session': line_numbers(main, 'cancel_active_session'),
    'main_stop_sequence_ms': line_numbers(main, 'stop_sequence_ms'),
    'fixed_stop_shortcut_refs': grep_commit('fixed_stop_shortcut', ['rust']),
    'production_observe_fixed_input_refs': grep_commit('observeFixedInput|observe_fixed_input', ['rust/apps', 'rust/crates/client']),
    'production_data_conversation_refs': grep_commit('data-conversation-session|data-conversation-region', ['rust/apps', 'rust/crates/client']),
}

# Binary freshness/string facts. strings(1) is used only as negative corroboration;
# exact source remains primary evidence.
manifest = json.loads(MANIFEST.read_text())
strings = subprocess.run(['strings', str(BIN)], text=True, capture_output=True).stdout
binary_checks = {
    'path': str(BIN),
    'sha256': sha256(BIN),
    'manifest_sha256': manifest['files']['dsh-gpui']['sha256'],
    'sha256_matches': sha256(BIN) == manifest['files']['dsh-gpui']['sha256'],
    'candidate_commit': manifest.get('candidate_commit'),
    'built_at': manifest.get('built_at'),
    'contains_response_stop': 'response.stop' in strings,
    'contains_dsh_gpui_stop_trace': 'dsh-gpui stop:' in strings,
    'contains_double_escape_doc': 'Double-Escape stop sequencing' in strings,
    'checked_at': utc(),
}
(ART / 'binary-string-checks.json').write_text(json.dumps(binary_checks, indent=2, sort_keys=True) + '\n')

checks = []
def check(name, status, evidence, classification, oracle):
    checks.append({
        'check': name,
        'status': status,
        'classification': classification,
        'evidence': evidence,
        'oracle': oracle,
    })

stop_integration_absent = not production_refs['main_StopSequence'] and not production_refs['main_EscapeShortcut'] and not production_refs['main_mod_stop_sequence']
check(
    'production GPUI shell installs a double-Escape cancellation path',
    'fail' if stop_integration_absent else 'pass',
    {
        'production_refs': production_refs,
        'escape_key_down_lines': line_numbers(main, 'fn escape_key_down'),
        'escape_close_lines': line_numbers(main, 'close_drawer_surface(window, cx)'),
        'root_key_registration_lines': line_numbers(main, 'capture_key_down(cx.listener(Self::shortcut_key_down))') + line_numbers(main, 'on_key_down(cx.listener(Self::escape_key_down))'),
        'binary_negative_corroboration': binary_checks,
    },
    'new-critical-regression' if stop_integration_absent else 'pass',
    'packages/client/ui-conversation/src/client/apply.ts:286-288 installs installStopShortcut; stop-shortcut.ts:31-64 handles fixed Escape input',
)

orphan_uncompiled = 'pub mod stop' not in u121c_mod and 'pub mod shortcut' not in u121c_mod
check(
    'u121c stop/shortcut sequence files are compiled and wired',
    'fail' if orphan_uncompiled else 'pass',
    {
        'u121c_mod_text': u121c_mod,
        'stop_file_exists_lines': len(u121c_stop.splitlines()),
        'shortcut_file_exists_lines': len(u121c_shortcut.splitlines()),
        'production_refs': production_refs,
    },
    'new-dead-implementation' if orphan_uncompiled else 'pass',
    'oracle StopSequence is a live production class installed by apply.ts',
)

interval_fixed_once = 'let interval_ms = interval.as_millis() as u64;' in u121c_shortcut and 'Arc::new(move || interval_ms)' in u121c_shortcut
empty_release = 'Arc::new(|| {})' in u121c_shortcut
generation_zero = 'generation: 0,' in u121c_shortcut
check(
    'timing/reset/generation semantics in the Rust sequence implementation match oracle',
    'fail' if (interval_fixed_once or empty_release or generation_zero) else 'pass',
    {
        'shortcut_new_lines': line_numbers(u121c_shortcut, 'pub fn new') + line_numbers(u121c_shortcut, 'interval.as_millis') + line_numbers(u121c_shortcut, 'Arc::new(move || interval_ms)') + line_numbers(u121c_shortcut, 'Arc::new(|| {})'),
        'generation_zero_lines': line_numbers(u121c_shortcut, 'generation: 0,'),
        'stop_inclusive_deadline_lines': line_numbers(u121c_stop, 'now <= first.deadline'),
        'stop_expiry_lines': line_numbers(u121c_stop, 'saturating_add(1)'),
        'interval_fixed_once': interval_fixed_once,
        'empty_release': empty_release,
        'generation_zero': generation_zero,
    },
    'new-incomplete-even-if-wired',
    'oracle stop-sequence.ts:20-23,38-52 rereads interval and compares object generation; stop-shortcut.ts:25-30,58-62 releases/establishes watchers',
)

fixed_stop_only_definition = len(production_refs['fixed_stop_shortcut_refs']) == 1 and 'pub fn fixed_stop_shortcut' in production_refs['fixed_stop_shortcut_refs'][0]
registry_omits_response_stop = 'response.stop' not in shortcuts and 'fixed_stop_shortcut' not in shortcuts
fixed_menu_only_three = 'fixed.dismiss' in fixed and 'response.stop' not in fixed
check(
    'response.stop fixed shortcut reference is registered in production metadata',
    'fail' if (fixed_stop_only_definition and registry_omits_response_stop and fixed_menu_only_three) else 'pass',
    {
        'fixed_stop_shortcut_refs': production_refs['fixed_stop_shortcut_refs'],
        'apply_definition_lines': line_numbers(apply, 'pub fn fixed_stop_shortcut'),
        'create_registry_fixed_commands_lines': line_numbers(shortcuts, 'fixed_commands(locale)'),
        'fixed_commands_rows': line_numbers(fixed, '"move"') + line_numbers(fixed, '"select"') + line_numbers(fixed, '"dismiss"'),
        'binary_contains_response_stop': binary_checks['contains_response_stop'],
    },
    'residual-fleet45-R4',
    'packages/client/ui-conversation/src/client/apply.ts:289-296 registers response.stop with keys [Esc, Esc]',
)

lower_records_prompt_error = 'PromptOperation::Stop' in session and 'prompt_error = Some' in session
toast_missing = 'toast: None' in main and 'prompt_error' not in main
runtime_error_cancel = 'runtime.error = Some(error.to_string())' in main
check(
    'cancellation failure reaches the composer promptError toast slot',
    'fail' if (lower_records_prompt_error and toast_missing and runtime_error_cancel) else 'pass',
    {
        'session_prompt_error_lines': line_numbers(session, 'prompt_error = Some') + line_numbers(session, 'PromptOperation::Stop'),
        'toast_none_lines': line_numbers(main, 'toast: None'),
        'main_prompt_error_lines': line_numbers(main, 'prompt_error'),
        'stop_composer_error_lines': line_numbers(main, 'runtime.error = Some(error.to_string())'),
    },
    'residual-fleet45-R5',
    'packages/api/session-controller/src/client/sessions/session.ts:371-388 and packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:131-140',
)

# Exact candidate excerpts, intentionally small.
candidate_sections = [
    ('rust/apps/dsh-gpui/src/main.rs:9513-9594 shortcut region/dispatch', numbered(main, 9513, 9594)),
    ('rust/apps/dsh-gpui/src/main.rs:9727-9737 Escape handling', numbered(main, 9727, 9737)),
    ('rust/apps/dsh-gpui/src/main.rs:10828-10850 close_drawer_surface', numbered(main, 10828, 10850)),
    ('rust/apps/dsh-gpui/src/main.rs:13691-13705 stop_composer', numbered(main, 13691, 13705)),
    ('rust/apps/dsh-gpui/src/main.rs:19042-19091 InputBarFacts toast None', numbered(main, 19042, 19091)),
    ('rust/apps/dsh-gpui/src/main.rs:20660-20701 root key/mouse registrations', numbered(main, 20660, 20701)),
    ('rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5', numbered(u121c_mod, 1, 5)),
    ('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:75-132', numbered(u121c_shortcut, 75, 132)),
    ('rust/crates/client/ui-conversation/src/units/u121c/stop.rs:82-128', numbered(u121c_stop, 82, 128)),
    ('rust/crates/client/ui-conversation/src/units/u121a/apply.rs:389-406 fixed_stop_shortcut', numbered(apply, 389, 406)),
    ('rust/apps/dsh-gpui/src/shortcuts.rs:240-267 production fixed registration', numbered(shortcuts, 240, 267)),
    ('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-69 fixed command rows', numbered(fixed, 27, 69)),
    ('rust/crates/client/shortcuts/src/units/u144a/mod.rs:20-35 stop_sequence_ms config struct', numbered(shortcut_mod, 20, 35)),
    ('rust/crates/api/session-controller/src/units/u003/session.rs:610-631 cancellation prompt_error', numbered(session, 610, 631)),
]
(ART / 'candidate-excerpts.txt').write_text('\n\n'.join('===== ' + title + ' =====\n' + body for title, body in candidate_sections) + '\n')

# Oracle excerpts use numbered file lines from the immutable oracle checkout state.
def oracle_file(path, ranges):
    rows = (ORACLE / path).read_text().splitlines()
    parts = []
    for start, end in ranges:
        parts.append(f'===== {path}:{start}-{end} =====\n' + '\n'.join(f'{i:5}: {rows[i-1]}' for i in range(start, min(end, len(rows)) + 1)))
    return '\n\n'.join(parts)
oracle_parts = [
    oracle_file('packages/client/ui-conversation/src/client/stop-sequence.ts', [(1, 52)]),
    oracle_file('packages/client/ui-conversation/src/client/stop-shortcut.ts', [(18, 64)]),
    oracle_file('packages/client/shortcuts/src/client/dom.ts', [(31, 101)]),
    oracle_file('packages/client/shortcuts/src/index.ts', [(9, 12)]),
    oracle_file('packages/client/shortcuts/src/client/index.ts', [(46, 60), (76, 86)]),
    oracle_file('packages/client/ui-conversation/src/client/apply.ts', [(283, 296)]),
    oracle_file('packages/api/session-controller/src/client/sessions/session.ts', [(371, 388)]),
    oracle_file('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(123, 141)]),
]
(ART / 'oracle-excerpts.txt').write_text('\n\n'.join(oracle_parts) + '\n')

summary = {
    'candidate_commit': COMMIT,
    'validated_at': utc(),
    'method': 'git show exact candidate source plus oracle file/line comparison; binary strings are corroborating negative evidence only',
    'checks': checks,
    'production_refs': production_refs,
}
(ART / 'static-checks.json').write_text(json.dumps(summary, indent=2, sort_keys=True) + '\n')
print(json.dumps({'checks': len(checks), 'failed': sum(c['status'] == 'fail' for c in checks)}, sort_keys=True))
