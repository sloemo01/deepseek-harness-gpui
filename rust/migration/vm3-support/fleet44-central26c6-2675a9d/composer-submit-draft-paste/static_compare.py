#!/usr/bin/env python3
"""Exact-candidate mechanical comparison for fleet44 composer-submit-draft-paste."""
import datetime
import hashlib
import json
import os
import pathlib
import re
import subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/composer-submit-draft-paste')
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
FLEET40 = 'b94d86436aaa20a324f00ddacd43788c1bc2ffb0'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')


def rust(path, commit=COMMIT):
    return subprocess.check_output(['git', '-C', RUST_REPO, 'show', f'{commit}:{path}'], text=True)


def oracle(path):
    with open(os.path.join(ORACLE_REPO, path), encoding='utf-8') as f:
        return f.read()


def line_no(text, needle):
    i = text.find(needle)
    return None if i < 0 else text[:i].count('\n') + 1


def lines_containing(text, pat):
    return [n for n, line in enumerate(text.splitlines(), 1) if re.search(pat, line)]


def numbered_excerpt(label, text, start, end):
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        if start <= n <= end:
            out.append(f'{n:5d}\t{line}')
    dest = ART / 'excerpts' / f'{label}.txt'
    dest.write_text('\n'.join(out) + '\n', encoding='utf-8')
    return str(dest.relative_to(ART))


def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


or_machine = oracle('packages/client/ui-conversation/src/client/input/machine.ts')
or_service = oracle('packages/client/ui-conversation/src/client/service.ts')
or_facade = oracle('packages/client/ui-conversation/src/client/input/facade.ts')
or_bar = oracle('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
or_editor = oracle('packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx')
or_runtime = oracle('packages/client/ui-conversation/src/client/input/editor/runtime.ts')
or_binding = oracle('packages/client/ui-conversation/src/client/input/editor/view-binding.ts')
or_matrix = oracle('packages/client/ui-conversation/tests/input-matrix.client.spec.tsx')
or_inputbar_tests = oracle('packages/client/ui-conversation/tests/input-bar.client.spec.tsx')

ru_main = rust('rust/apps/dsh-gpui/src/main.rs')
ru_bar = rust('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
ru_input = rust('rust/crates/ui-prelude/src/composer_view.rs')
ru_machine = rust('rust/crates/client/ui-core/src/composer/input_machine.rs')
ru_draft = rust('rust/crates/client/ui-core/src/composer/draft_state.rs')
ru_u121b = rust('rust/crates/client/ui-conversation/src/units/u121b/runtime.rs')

# Numbered source evidence. Windows are deliberately small and locally relevant.
excerpts = {
    'oracle-machine-readonly-and-settle': numbered_excerpt('oracle-machine-readonly-and-settle', or_machine, 1, 216),
    'oracle-inputbar-editable': numbered_excerpt('oracle-inputbar-editable', or_bar, 154, 174),
    'oracle-contenteditable': numbered_excerpt('oracle-contenteditable', or_editor, 25, 50),
    'oracle-paste-runtime': numbered_excerpt('oracle-paste-runtime', or_runtime, 41, 70),
    'oracle-paste-method': numbered_excerpt('oracle-paste-method', or_runtime, 245, 267),
    'oracle-paste-busy-gate': numbered_excerpt('oracle-paste-busy-gate', or_binding, 160, 170),
    'oracle-commit-draft': numbered_excerpt('oracle-commit-draft', or_facade, 801, 814),
    'oracle-clear-committed-draft': numbered_excerpt('oracle-clear-committed-draft', or_runtime, 421, 440),
    'oracle-failure-preserves': numbered_excerpt('oracle-failure-preserves', or_facade, 853, 888),
    'oracle-local-echo': numbered_excerpt('oracle-local-echo', or_service, 285, 320),
    'oracle-matrix-submit': numbered_excerpt('oracle-matrix-submit', or_matrix, 159, 170),
    'oracle-matrix-readonly-failure': numbered_excerpt('oracle-matrix-readonly-failure', or_matrix, 315, 355),
    'oracle-paste-undo-test': numbered_excerpt('oracle-paste-undo-test', or_inputbar_tests, 1093, 1116),
    'rust-main-submit-admission': numbered_excerpt('rust-main-submit-admission', ru_main, 13196, 13331),
    'rust-inputbar-editable': numbered_excerpt('rust-inputbar-editable', ru_bar, 154, 235),
    'rust-inputbar-update-gate': numbered_excerpt('rust-inputbar-update-gate', ru_bar, 620, 724),
    'rust-composer-input-mutations': numbered_excerpt('rust-composer-input-mutations', ru_input, 145, 330),
    'rust-composer-input-platform-input': numbered_excerpt('rust-composer-input-platform-input', ru_input, 414, 456),
    'rust-draft-insert-undo': numbered_excerpt('rust-draft-insert-undo', ru_draft, 160, 292),
    'rust-u121b-sanitizer-unintegrated': numbered_excerpt('rust-u121b-sanitizer-unintegrated', ru_u121b, 548, 605),
    'rust-u121b-sanitizer-definition': numbered_excerpt('rust-u121b-sanitizer-definition', ru_u121b, 17, 27),
}

mutation_lines = lines_containing(ru_input, r'self\.draft\.(insert|delete|undo|redo|commit_text|mark_text)')
paste_lines = lines_containing(ru_input, r'read_from_clipboard|PasteImages|item\.text\(\)|self\.draft\.insert\(&text\)')
input_edit_gate = bool(re.search(r'\beditable\b|\bread_only\b|\breadonly\b|\bcan_edit\b', ru_input))
oracle_readonly = all([
    'read-only editor until the Host accepts it' in or_machine,
    'const editable = live && !locked && !machineBusy' in or_bar,
    'contentEditable={editor !== null && editable}' in or_editor,
    'if (gate.current.machineBusy || gate.current.locked) return' in or_binding,
])
rust_derives_busy_editable = 'let editable = live && !locked && !machine_busy;' in ru_bar

exact_clear_needle = 'if admitted && this.composer_draft_text(cx) == draft_text {'
exact_clear_line = line_no(ru_main, exact_clear_needle)
oracle_success_clear = "const effects: InputEffect[] = ev.ok ? [{ type: 'commit-draft', retainSuffixOf: null }] : []" in or_machine

failure_lines = lines_containing(ru_main, r'failure = Some|runtime\.error = Some\(message\)')
rust_failure_preserves = exact_clear_line is not None and bool(failure_lines)
oracle_failure_no_commit = oracle_success_clear and 'Any other outcome keeps the draft' in or_facade

oracle_echo = 'const submission = session.beginSubmission({' in or_service and 'Promise.race([session.prompt(content, mode, signal, submission.requestId), acceptance.promise])' in or_service
begin_pos = ru_main.find('runtime.begin_text_submission(')
prompt_pos = ru_main.find('submit_composer_prompt(&submission).await')
rust_echo_before_prompt = begin_pos >= 0 and prompt_pos > begin_pos

history_reset = 'input.set_draft(Draft::new(""), cx);' in ru_main and 'pub struct Draft' in ru_draft and 'undo: VecDeque<Snapshot>' in ru_draft
single_slot = 'if self.composer_submitting {' in ru_main and 'InputPhase::Adjudicating | InputPhase::Submitting | InputPhase::Sending' in ru_machine

# Paste mechanics in the integrated editor.
rust_insert_line = line_no(ru_draft, 'pub fn insert(&mut self, text: &str) -> bool')
rust_normalizes = 'text.replace("\\r\\n", "\\n").replace(\'\\r\', "\\n")' in ru_draft
rust_selection_insert = 'self.replace(self.selection(), &text)' in ru_draft
rust_one_paste_undo_step = 'changed = self.draft.insert(&text);' in ru_input and 'self.record(before);' in ru_draft
rust_mixed_paste = 'ClipboardEntry::Image' in ru_input and 'cx.emit(ComposerInputEvent::PasteImages(images));' in ru_input and 'if let Some(text) = item.text()' in ru_input and 'InputBarEvent::PasteFiles(files)' in ru_main
oracle_reference_sanitizer = 'REFERENCE_PLACEHOLDER_RE' in or_runtime and '\\uE100-\\uE11D\\uFFFC' in or_runtime and 'const clean = text.replace(REFERENCE_PLACEHOLDER_RE' in or_runtime
rust_integrated_sanitizer = bool(re.search(r'E100|E11D|FFFC|fffc|e100|sanitize_external_text', ru_input + ru_draft))
# The correct migrated helper exists in u121b but is not called by the integrated ComposerInput path.
unintegrated_helper = 'fn sanitize_external_text' in ru_u121b and not rust_integrated_sanitizer

checks = []

def check(check_id, passed, oracle_refs, rust_refs, detail, fleet40='new'):
    checks.append({
        'id': check_id,
        'status': 'pass' if passed else 'fail',
        'oracle_refs': oracle_refs,
        'rust_refs': rust_refs,
        'detail': detail,
        'fleet40_overlap': fleet40,
    })

check(
    'in_flight_draft_is_immutable_read_only',
    oracle_readonly and rust_derives_busy_editable and input_edit_gate,
    ['packages/client/ui-conversation/src/client/input/machine.ts:6-9', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-172', 'packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42', 'packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168', 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330'],
    [f'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:170', f'rust/crates/ui-prelude/src/composer_view.rs:{mutation_lines}'],
    'Oracle derives editable=false in busy phases, binds it to contentEditable, and explicitly refuses paste while machineBusy/locked. Rust derives editable=false but ComposerInput has no editable/read-only/can-edit gate; insert/delete/undo/redo/cut/paste/native-input/IME mutations remain live. Mutation lines: ' + ','.join(map(str, mutation_lines)),
    'residual-fleet40-D1',
)
check(
    'accepted_message_clears_committed_draft',
    oracle_success_clear and exact_clear_line is None,
    ['packages/client/ui-conversation/src/client/input/machine.ts:205-216', 'packages/client/ui-conversation/src/client/input/facade.ts:801-814', 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170'],
    [f'rust/apps/dsh-gpui/src/main.rs:{exact_clear_line}'],
    'Oracle default-sink acceptance always emits commit-draft with retainSuffixOf null. Rust clears only when current composer text is byte-identical to the original submitted text, so any in-flight drift leaves the already-sent text in the composer.',
    'residual-fleet40-D2',
)
check(
    'failed_or_refused_submission_preserves_draft',
    oracle_failure_no_commit and rust_failure_preserves,
    ['packages/client/ui-conversation/src/client/input/machine.ts:205-216', 'packages/client/ui-conversation/src/client/input/facade.ts:853-858', 'packages/client/ui-conversation/src/client/input/facade.ts:884-888', 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355'],
    [f'rust/apps/dsh-gpui/src/main.rs:{failure_lines}'],
    'Both implementations avoid commit/clear on failure and preserve the current draft for correction. Rust surfaces the failure through runtime.error rather than the oracle composer notice channel; placement is partial but visibility exists.',
    'unchanged-pass-with-presentation-caveat',
)
check(
    'local_echo_registered_before_host_prompt',
    oracle_echo and rust_echo_before_prompt,
    ['packages/client/ui-conversation/src/client/service.ts:285-320'],
    ['rust/apps/dsh-gpui/src/main.rs:13240-13283'],
    'Rust registers begin_text_submission with requestId/on_accept before awaiting session.prompt, matching oracle local-echo-first submission shape.',
    'unchanged-pass',
)
check(
    'one_in_flight_submission_and_enter_lock',
    single_slot,
    ['packages/client/ui-conversation/src/client/input/machine.ts:138-153', 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330'],
    ['rust/apps/dsh-gpui/src/main.rs:13202-13204', 'rust/crates/client/ui-core/src/composer/input_machine.rs', 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:479-500'],
    'Rust has an app-level composer_submitting guard and machine/Enter arbitration refuses frozen-phase repeat submission.',
    'unchanged-pass',
)
check(
    'successful_clear_cuts_undo_history',
    history_reset,
    ['packages/client/ui-conversation/src/client/input/facade.ts:801-814'],
    ['rust/apps/dsh-gpui/src/main.rs:13316-13324', 'rust/crates/client/ui-core/src/composer/draft_state.rs:23-31'],
    'On the exact-match happy path Rust replaces the whole Draft with Draft::new(""); a new Draft has empty undo/redo stacks, so that clear itself cuts undo history.',
    'unchanged-pass-with-D2-caveat',
)
check(
    'paste_inserts_plain_text_over_selection_and_normalizes_line_endings',
    rust_insert_line is not None and rust_normalizes and rust_selection_insert,
    ['packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267'],
    [f'rust/crates/client/ui-core/src/composer/draft_state.rs:{rust_insert_line}', 'rust/crates/ui-prelude/src/composer_view.rs:294-319'],
    'Integrated Rust paste inserts the clipboard string over the current selection and normalizes CRLF/CR to LF.',
    'pass',
)
check(
    'paste_is_one_undo_boundary',
    rust_one_paste_undo_step,
    ['packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267', 'packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1093-1116'],
    ['rust/crates/ui-prelude/src/composer_view.rs:294-319', 'rust/crates/client/ui-core/src/composer/draft_state.rs:262-292'],
    'A clipboard paste is one Draft.insert/replace operation and records one prior snapshot, so one undo removes the paste as a unit. Rust lacks oracle typing coalescing generally, but the paste-boundary assertion itself is met.',
    'pass',
)
check(
    'mixed_image_and_text_paste_preserves_text',
    rust_mixed_paste,
    ['packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-632'],
    ['rust/crates/ui-prelude/src/composer_view.rs:294-319', 'rust/apps/dsh-gpui/src/main.rs:4853-4855'],
    'Fleet40 attachment-paste-drop D2 is changed at this candidate for clipboard images: ComposerInput now emits PasteImages and still inserts item.text() in the same paste branch; InputBar routes PasteFiles to the attachment owner.',
    'fixed-fleet40-attachment-paste-drop-D2-for-image-plus-text-static',
)
check(
    'paste_strips_reference_placeholders',
    oracle_reference_sanitizer and rust_integrated_sanitizer,
    ['packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47', 'packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267'],
    ['rust/crates/ui-prelude/src/composer_view.rs:294-319', f'rust/crates/client/ui-core/src/composer/draft_state.rs:{rust_insert_line}', 'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25', 'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:548-605'],
    'Oracle strips U+E100..U+E11D and U+FFFC from every external pasted/seeded text. The candidate contains sanitize_external_text in the u121b rich-editor model, but the integrated GPUI ComposerInput/Draft path bypasses that model and performs only line-ending normalization; forged placeholders remain in the visible/submittable draft.',
    'newly-identified-at-fleet44',
)

# Defects correspond exactly to failed behavioral checks.
defects = [
    {
        'id': 'composer-submit-draft-paste-D1',
        'fleet40_classification': 'residual (fleet40 composer-submit-draft-D1)',
        'severity': 'high',
        'title': 'In-flight composer draft remains editable instead of immutable/read-only',
        'oracle_refs': checks[0]['oracle_refs'],
        'rust_refs': checks[0]['rust_refs'],
        'reproduction': 'Start a text submission that remains awaiting Host admission. While Send is in the sending state, type characters, paste, delete, cut, undo, or use IME in the composer. Rust ComposerInput has no editable/read-only gate and applies those mutations; oracle contentEditable=false plus the paste busy gate rejects them.',
    },
    {
        'id': 'composer-submit-draft-paste-D2',
        'fleet40_classification': 'residual (fleet40 composer-submit-draft-D2)',
        'severity': 'high',
        'title': 'Accepted submission fails to clear the committed draft after any in-flight drift',
        'oracle_refs': checks[1]['oracle_refs'],
        'rust_refs': checks[1]['rust_refs'],
        'reproduction': 'Submit "hello". Before Host acceptance append " world" (possible because of D1). When the Host accepts, Rust compares current text with the original and leaves "hello world" in the composer because it differs; oracle success emits commit-draft and clears the committed editor content.',
    },
    {
        'id': 'composer-submit-draft-paste-D3',
        'fleet40_classification': 'new in fleet44 lane scope (not present in the fleet40 composer-submit-draft register)',
        'severity': 'medium',
        'title': 'Integrated paste path does not strip reference placeholder codepoints',
        'oracle_refs': checks[9]['oracle_refs'],
        'rust_refs': checks[9]['rust_refs'],
        'reproduction': 'Paste text containing U+FFFC or any U+E100..U+E11D private-use reference placeholder into the composer. Oracle paste sanitizes those codepoints out; integrated Rust Draft::insert only normalizes line endings, so the placeholders remain visible/submittable. The migrated sanitizer exists in u121b but is bypassed by the integrated ComposerInput path.',
    },
]

manifest_path = pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
manifest = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
binary_verification = {}
for name, entry in (manifest.get('binaries') or {}).items():
    p = pathlib.Path('/Users/devin/dsh-fleet44-runtime') / name
    if p.exists():
        binary_verification[name] = {
            'path': str(p),
            'sha256': sha256(p),
            'manifest_sha256': entry.get('sha256'),
            'sha256_matches': sha256(p) == entry.get('sha256'),
            'size': p.stat().st_size,
            'manifest_size': entry.get('size'),
            'mtime_epoch': p.stat().st_mtime,
            'manifest_mtime': entry.get('mtime'),
        }

out = {
    'generated_utc': utc(),
    'candidate_commit': COMMIT,
    'central_commit': COMMIT,
    'fleet40_baseline_commit': FLEET40,
    'oracle_head': subprocess.check_output(['git', '-C', ORACLE_REPO, 'rev-parse', 'HEAD'], text=True).strip(),
    'source_mode': 'exact git show blobs for Rust candidate; oracle working tree at recorded HEAD',
    'manifest': {
        'path': str(manifest_path),
        'candidate_commit': manifest.get('candidate_commit'),
        'manifest_central_commit': manifest.get('central_commit'),
        'candidate_commit_matches': manifest.get('candidate_commit') == COMMIT,
        'built_at': manifest.get('built_at'),
        'binary_verification': binary_verification,
    },
    'excerpts': excerpts,
    'static_checks': checks,
    'passed_evidence': {
        'oracle_readonly_contract': oracle_readonly,
        'rust_derives_busy_editable': rust_derives_busy_editable,
        'rust_composer_input_has_edit_gate': input_edit_gate,
        'rust_mutation_lines': mutation_lines,
        'rust_paste_lines': paste_lines,
        'exact_clear_line': exact_clear_line,
        'rust_integrated_sanitizer_present': rust_integrated_sanitizer,
        'unintegrated_u121b_sanitizer_present': unintegrated_helper,
    },
    'defects': defects,
    'defect_count': len(defects),
}
(ART / 'static-analysis.json').write_text(json.dumps(out, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
print(json.dumps({'checks': len(checks), 'failures': sum(1 for c in checks if c['status'] == 'fail'), 'defects': len(defects), 'exact_clear_line': exact_clear_line, 'mutation_lines': mutation_lines}, indent=2))
