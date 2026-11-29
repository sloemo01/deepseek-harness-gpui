#!/usr/bin/env python3
"""Exact-commit static validation for fleet54 lane composer-submit-draft-paste.

Reads candidate source exclusively through `git show <exact-commit>:path`; it never
uses the mutable parent checkout contents. Outputs small machine-readable evidence.
"""
import datetime, hashlib, json, pathlib, subprocess

COMMIT = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
BASELINE = '6839679c8d6163bd9a392e397c242a1b385b661f'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/composer-submit-draft-paste')
EX = ART / 'excerpts'
LOG = ART / 'logs'
EX.mkdir(parents=True, exist_ok=True)
LOG.mkdir(parents=True, exist_ok=True)
COMMANDS_LOG = LOG / 'commands-executed.jsonl'
COMMANDS_LOG.write_text('')


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def record_command(cmd, cwd, returncode):
    with COMMANDS_LOG.open('a') as f:
        f.write(json.dumps({'utc': utc(), 'cmd': cmd, 'cwd': str(cwd) if cwd is not None else None, 'returncode': returncode}, sort_keys=True) + '\n')


def run(cmd, cwd=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)
    record_command(cmd, cwd, r.returncode)
    if check and r.returncode:
        raise RuntimeError(f'{cmd}: {r.stderr}')
    return r.stdout


def gitshow(path, commit=COMMIT):
    return run(['git', 'show', f'{commit}:{path}'], cwd=RUST)


def h(text):
    return hashlib.sha256(text.encode()).hexdigest()


def write_excerpt(name, content, ranges):
    lines = content.splitlines()
    rows, seen = [], set()
    for a, b in ranges:
        for n in range(a, min(b, len(lines)) + 1):
            if n not in seen:
                rows.append((n, lines[n - 1])); seen.add(n)
    text = ''.join(f'{n}\t{line}\n' for n, line in rows)
    (EX / name).write_text(text)
    return text


def line_no(content, needle, occurrence=1):
    count = 0
    for n, line in enumerate(content.splitlines(), 1):
        if needle in line:
            count += 1
            if count == occurrence:
                return n
    return None


def rng_around(content, needle, before=12, after=24, occurrence=1):
    n = line_no(content, needle, occurrence)
    if n is None: return None
    return (max(1, n - before), n + after)

files = {
    'main': 'rust/apps/dsh-gpui/src/main.rs',
    'input_bar': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'composer_view': 'rust/crates/ui-prelude/src/composer_view.rs',
    'draft_state': 'rust/crates/client/ui-core/src/composer/draft_state.rs',
    'input_facade': 'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs',
    'rich_runtime': 'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs',
    'stores': 'rust/crates/client/ui-conversation/src/units/u125a/stores.rs',
    'session': 'rust/crates/api/session-controller/src/units/u003/session.rs',
}
contents = {k: gitshow(p) for k, p in files.items()}
old_hashes, new_hashes = {}, {}
for k, p in files.items():
    new_hashes[p] = h(contents[k])
    baseline_cmd = ['git', 'show', f'{BASELINE}:{p}']
    r = subprocess.run(baseline_cmd, cwd=RUST, text=True, capture_output=True)
    record_command(baseline_cmd, RUST, r.returncode)
    old_hashes[p] = h(r.stdout) if r.returncode == 0 else None

main = contents['main']; cv = contents['composer_view']; ib = contents['input_bar']; ds = contents['draft_state']
# Dynamic exact line positions in the current candidate. main.rs shifted after fleet53;
# other lane files are byte-identical and retain baseline line positions.
pos = {
    'command_submit_call': line_no(main, 'this.execute_command_line(line, true, cx);'),
    'execute_command_line': line_no(main, 'fn execute_command_line'),
    'command_preclear': line_no(main, 'input.set_draft(Draft::new(""), cx);', 2),
    'command_remote_call': line_no(main, 'session.command(line).await'),
    'ordinary_begin': line_no(main, 'runtime.begin_text_submission('),
    'ordinary_exact_equality': line_no(main, 'if admitted && this.composer_draft_text(cx) == draft_text'),
    'ordinary_clear': line_no(main, 'input.set_draft(Draft::new(""), cx);', 3),
    'reset_session': line_no(main, 'fn reset_session(&mut self'),
    'clear_previous_draft': line_no(main, 'if clear_previous_draft'),
    'install_session_runtime': line_no(main, 'fn install_session_runtime'),
    'select_workspace_session': line_no(main, 'fn select_workspace_session'),
    'draft_rev_zero': line_no(main, 'draft_rev: 0'),
    'composer_paste': line_no(cv, '"v" if shortcut'),
    'draft_insert': line_no(ds, 'pub fn insert'),
}

# Focused exact-candidate excerpts.
write_excerpt('candidate-main-command-submit-routing.txt', main, [tuple(x) for x in [rng_around(main, 'this.execute_command_line(line, true, cx);', 28, 8)] if x])
write_excerpt('candidate-main-execute-command.txt', main, [(max(1, pos['execute_command_line'] - 3), pos['execute_command_line'] + 24)])
write_excerpt('candidate-main-ordinary-admission.txt', main, [(max(1, pos['ordinary_begin'] - 12), pos['ordinary_clear'] + 8)])
write_excerpt('candidate-main-local-echo.txt', main, [(1657, 1725)])
write_excerpt('candidate-main-session-drafts.txt', main, [(pos['install_session_runtime'], pos['install_session_runtime'] + 68), (pos['reset_session'], pos['reset_session'] + 78), (pos['select_workspace_session'], pos['select_workspace_session'] + 22)])
write_excerpt('candidate-main-input-facts.txt', main, [(max(1, pos['draft_rev_zero'] - 7), pos['draft_rev_zero'] + 18)])
write_excerpt('candidate-input-bar.txt', ib, [(101, 125), (152, 247), (477, 500), (542, 633), (720, 735), (851, 879)])
write_excerpt('candidate-composer-view.txt', cv, [(15, 45), (60, 80), (90, 125), (155, 214), (300, 333)])
write_excerpt('candidate-draft-state.txt', ds, [(18, 34), (161, 178), (250, 294)])
write_excerpt('candidate-session-command.txt', contents['session'], [(648, 675)])
write_excerpt('candidate-rich-runtime-sanitizer.txt', contents['rich_runtime'], [(18, 28), (548, 615), (890, 898)])
write_excerpt('candidate-input-facade-paste.txt', contents['input_facade'], [(1155, 1175)])
write_excerpt('candidate-conversation-stores.txt', contents['stores'], [(1, 125)])

# Oracle excerpts. Oracle checkout HEAD is recorded; oracle files are read-only inputs.
oracle_head = run(['git', 'rev-parse', 'HEAD'], cwd=ORACLE).strip()
def reado(p): return (ORACLE / p).read_text()
oracle_specs = [
    ('oracle-machine.txt', 'packages/client/ui-conversation/src/client/input/machine.ts', [(1, 15), (131, 153), (185, 216)]),
    ('oracle-inputbar-editable.txt', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(154, 174)]),
    ('oracle-contenteditable.txt', 'packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx', [(25, 50)]),
    ('oracle-viewbinding-paste-gate.txt', 'packages/client/ui-conversation/src/client/input/editor/view-binding.ts', [(155, 169)]),
    ('oracle-runtime-paste.txt', 'packages/client/ui-conversation/src/client/input/editor/runtime.ts', [(41, 55), (245, 267), (422, 440)]),
    ('oracle-keymap-paste-files.txt', 'packages/client/ui-conversation/src/client/input/editor/keymap.ts', [(342, 358)]),
    ('oracle-file-intake.txt', 'packages/client/ui-conversation/src/client/input/file-intake.ts', [(1, 40)]),
    ('oracle-facade-submit-persistence.txt', 'packages/client/ui-conversation/src/client/input/facade.ts', [(336, 349), (721, 731), (801, 814), (911, 950)]),
    ('oracle-conversation-store.txt', 'packages/client/ui-conversation/src/client/contract/views.ts', [(18, 26)]),
    ('oracle-stores.txt', 'packages/client/ui-conversation/src/client/stores.ts', [(18, 35)]),
    ('oracle-default-views-persistence.txt', 'packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx', [(7, 32)]),
    ('oracle-input-matrix-tests.txt', 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx', [(159, 170), (315, 355)]),
    ('oracle-input-bar-paste-test.txt', 'packages/client/ui-conversation/tests/input-bar.client.spec.tsx', [(611, 627)]),
]
for name, p, ranges in oracle_specs:
    write_excerpt(name, reado(p), ranges)

# Delta and usage evidence.
diff_names = run(['git', 'diff', '--name-status', BASELINE, COMMIT], cwd=RUST)
(LOG / 'fleet53-to-candidate-name-status.txt').write_text(diff_names)
main_diff = run(['git', 'diff', BASELINE, COMMIT, '--', files['main']], cwd=RUST)
(LOG / 'fleet53-to-candidate-main.diff.txt').write_text(main_diff)
relevant_diff_lines = [l for l in main_diff.splitlines() if any(x in l for x in ['execute_command_line', 'begin_text_submission', 'composer_draft_text', 'InputPhase', 'Draft::new', 'set_draft', 'command_with_attachments', 'draft_rev', 'ComposerInput', 'paste'])]
# One added clipboard line is project-row copy, not composer paste; record it explicitly.
(LOG / 'fleet53-to-candidate-main-relevant-diff-lines.txt').write_text('\n'.join(relevant_diff_lines) + '\n')
usage_u125a = run(['git', 'grep', '-n', '-E', 'u125a|create_conversation_store|read_conversation_draft', COMMIT, '--', 'rust/apps/dsh-gpui', 'rust/crates/client/ui-conversation/src'], cwd=RUST, check=False)
(LOG / 'candidate-u125a-usage.txt').write_text(usage_u125a)
usage_sanitizer = run(['git', 'grep', '-n', 'sanitize_external_text', COMMIT, '--', 'rust/**/*.rs'], cwd=RUST, check=False)
(LOG / 'candidate-sanitizer-usage.txt').write_text(usage_sanitizer)

# Mechanical checks. `evidence_positive` means the named defect mechanism is present,
# not that product behavior passes.
exec_start = main.find('fn execute_command_line')
exec_end = main.find('\n    fn handle_command_menu_key', exec_start)
exec_block = main[exec_start:exec_end]
checks = []
def check(cid, description, evidence_positive, detail):
    checks.append({'id': cid, 'description': description, 'evidence_positive': bool(evidence_positive), 'detail': detail})

check('machine-busy-derived', 'InputBar derives machineBusy/editable for adjudicating/submitting/sending', 'let editable = live && !locked && !machine_busy;' in ib, 'input_bar.rs:152-167')
check('composer-input-no-editable-gate', 'ComposerInput document has no editable/read-only state gate', 'editable' not in cv and 'readonly' not in cv.lower(), 'composer_view.rs contains no editable/readonly occurrences')
check('paste-no-machine-gate', 'Live paste mutation lacks machineBusy/locked refusal', '"v" if shortcut' in cv and 'machineBusy' not in cv and 'machine_busy' not in cv, f"composer_view.rs:{pos['composer_paste']}")
check('paste-no-placeholder-strip', 'Integrated paste/Draft.insert does not strip U+FFFC or U+E100..U+E11D', '\\u{fffc}' not in ds and 'E100' not in ds and 'FFFC' not in ds, f"draft_state.rs:{pos['draft_insert']}")
check('paste-text-only', 'Live paste consumes only ClipboardItem.text and has no file/image intake event', 'ClipboardEntry' not in cv and '.entries()' not in cv and 'PasteFiles' not in ib and 'PasteImages' not in ib, 'composer_view.rs:15-19,203-206; input_bar.rs:479-496')
check('ordinary-clear-exact-equality', 'Accepted ordinary submission clears only if current mutable draft exactly equals frozen original', 'this.composer_draft_text(cx) == draft_text' in main, f"main.rs:{pos['ordinary_exact_equality']}")
check('command-clears-before-await', 'Recognized command draft is cleared before commands/execute settles', exec_block.find('Draft::new("")') != -1 and exec_block.find('Draft::new("")') < exec_block.find('session.command(line).await'), f"main.rs:{pos['command_preclear']} before {pos['command_remote_call']}")
check('command-no-failure-restore', 'Command error arm publishes error only and cannot restore draft/claim', 'runtime.error = Some(error.to_string())' in exec_block and 'set_draft' not in exec_block[exec_block.find('if let Err'):], f"main.rs:{pos['execute_command_line']}-{(pos['execute_command_line'] or 0)+24}")
check('command-ignores-ok-false', 'Command path treats Ok(false) as success because only Err is handled', 'if let Err(error) = session.command(line).await' in exec_block and 'Ok(false)' not in exec_block, f"main.rs:{pos['command_remote_call']}")
check('command-no-attachments-or-submitting-phase', 'Command path uses command(), not command_with_attachments(), and never enters InputPhase::Submitting', 'session.command(line).await' in exec_block and 'command_with_attachments' not in exec_block and 'InputPhase' not in exec_block, f"main.rs:{pos['execute_command_line']}-{(pos['execute_command_line'] or 0)+24}; session.rs:652-670")
check('draft-store-not-integrated', 'GPUI shell does not use converted per-session u125a draft store', 'u125a' not in main and 'create_conversation_store' not in main and 'read_conversation_draft' not in main, 'main.rs imports no u125a store symbols')
check('draft-revision-hardcoded-zero', 'Live InputBar facts hard-code draft_rev to zero', 'draft_rev: 0' in main, f"main.rs:{pos['draft_rev_zero']}")
main_lines = main.splitlines()
install_body = '\n'.join(main_lines[pos['install_session_runtime'] - 1:pos['install_session_runtime'] + 68])
select_body = '\n'.join(main_lines[pos['select_workspace_session'] - 1:pos['select_workspace_session'] + 22])
session_switch_no_draft = all(term not in install_body for term in ['set_draft', 'read_conversation_draft', 'create_conversation_store', 'composer_entity', 'composer_draft_text']) and all(term not in select_body for term in ['set_draft', 'read_conversation_draft', 'create_conversation_store', 'composer_entity', 'composer_draft_text'])
check('session-switch-no-draft-handoff', 'install_session_runtime/select_workspace_session replace runtime/window but perform no composer draft save or restore', session_switch_no_draft, 'candidate-main-session-drafts.txt')
check('fleet53-main-relevant-composer-logic-unchanged', 'Diff from fleet53 central6839 contains no composer submit/paste/draft logic hunks', len([l for l in relevant_diff_lines if l.startswith(('+', '-')) and not l.startswith(('+++', '---')) and 'write_to_clipboard' not in l]) == 0, 'logs/fleet53-to-candidate-main-relevant-diff-lines.txt')

# Binary freshness precheck; no process is launched by this static script.
manifest_path = pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
binary_verification = {'manifest_present': manifest_path.exists()}
if manifest_path.exists():
    manifest = json.loads(manifest_path.read_text())
    binary = pathlib.Path('/Users/devin/dsh-fleet54-runtime/dsh-gpui')
    digest = None
    if binary.exists():
        hh = hashlib.sha256()
        with binary.open('rb') as f:
            for chunk in iter(lambda: f.read(1024 * 1024), b''):
                hh.update(chunk)
        digest = hh.hexdigest()
    binary_verification.update({
        'manifest_candidate_commit': manifest.get('candidate_commit'),
        'candidate_commit_matches': manifest.get('candidate_commit') == COMMIT,
        'binary_built_at': manifest.get('built_at'),
        'binary_path': str(binary),
        'binary_exists': binary.exists(),
        'sha256': digest,
        'manifest_sha256': manifest.get('files', {}).get('dsh-gpui', {}).get('sha256'),
        'sha256_matches': digest == manifest.get('files', {}).get('dsh-gpui', {}).get('sha256'),
        'mtime_epoch': binary.stat().st_mtime if binary.exists() else None,
        'manifest_mtime': manifest.get('files', {}).get('dsh-gpui', {}).get('mtime'),
        'verified_at': utc(),
    })
(ART / 'binary-verification.json').write_text(json.dumps(binary_verification, indent=2, sort_keys=True) + '\n')

static = {
    'generated_utc': utc(),
    'candidate_commit': COMMIT,
    'fleet53_baseline_commit': BASELINE,
    'oracle_head': oracle_head,
    'method': 'exact git show static validation plus oracle line comparison; no mutable candidate working tree source used',
    'file_hashes_candidate': new_hashes,
    'file_hashes_fleet53_baseline': old_hashes,
    'lane_file_byte_comparison': {p: {'same_as_fleet53': new_hashes[p] == old_hashes[p]} for p in files.values()},
    'changed_files_fleet53_to_candidate_count': len([l for l in diff_names.splitlines() if l.strip()]),
    'changed_files_fleet53_to_candidate': diff_names.splitlines(),
    'checks': checks,
    'positions': pos,
    'binary_verification': binary_verification,
}
(ART / 'static-analysis.json').write_text(json.dumps(static, indent=2, sort_keys=True) + '\n')
print(json.dumps({'ok': True, 'checks': len(checks), 'positions': pos}, indent=2, sort_keys=True))
