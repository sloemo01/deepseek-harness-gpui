#!/usr/bin/env python3
"""Assemble fleet55 composer-submit-draft-paste result artifacts from exact static/runtime evidence."""
import datetime, json, pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/composer-submit-draft-paste')
COMMIT = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'
BASELINE = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
NOW = datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')
static = json.loads((ART / 'static-analysis.json').read_text())
runtime = json.loads((ART / 'runtime-results.json').read_text()) if (ART / 'runtime-results.json').exists() else {}
verification = runtime.get('binary_verification') or static.get('binary_verification') or {}
runtime_status = runtime.get('runtime_status', 'static-only')
user_texts = (runtime.get('session_summary') or {}).get('user_texts', [])
runtime_note = {
    'completed': 'Runtime launch completed under /tmp/dsh55-runtime-lock, but runtime-input-assessment.json classifies integrated input delivery as inconclusive: the New Session click did not create a visible session, paste/type produced no visible text, and the session log had zero events. The runtime therefore proves only binary freshness/launch; exact static candidate source controls the classifications.',
    'blocked-shared-runtime-lock-active': 'Runtime was not launched because /tmp/dsh55-runtime-lock was already present with owner lane bash-jobs-lifecycle-residual pid 40072 acquired at 2026-11-29T12:17:04Z. The owner pid was not visible in ps, but this lane still treated the directory as another lane\'s lock under the no-steal rule, did not remove it, and did not launch any dsh/dsh-gpui process (runtime-lock-blocker.json). Exact candidate static source evidence is authoritative.',
    'static-only': 'No runtime process was launched; exact candidate static source evidence is authoritative.',
}.get(runtime_status, f'Runtime status {runtime_status}; exact candidate static source evidence remains authoritative.')

defects = [
    {
        'id': 'composer-submit-draft-paste-D1',
        'severity': 'high',
        'fleet45_overlap': 'residual',
        'title': 'In-flight composer remains mutable; busy state gates only Enter, not editing or paste',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/input/machine.ts:6-9',
            'packages/client/ui-conversation/src/client/input/machine.ts:131-153',
            'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171',
            'packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42',
            'packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168',
            'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330',
        ],
        'candidate_refs': [
            'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-167',
            'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551',
            'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621',
            'rust/crates/ui-prelude/src/composer_view.rs:21-34',
            'rust/crates/ui-prelude/src/composer_view.rs:68-74',
            'rust/crates/ui-prelude/src/composer_view.rs:96-105',
            'rust/crates/ui-prelude/src/composer_view.rs:171-207',
            'rust/crates/ui-prelude/src/composer_view.rs:312-333',
            'rust/apps/dsh-gpui/src/main.rs:18880-18902',
        ],
        'evidence': 'InputBar derives editable=false for Adjudicating/Submitting/Sending, but publishes that only as the Enter can_submit gate. ComposerInput has no editable/read-only state: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste has no machineBusy/locked refusal. ' + runtime_note,
        'reproduction': [
            'Submit an ordinary message and keep composer focus.',
            'Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.',
            'Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.',
            'For recognized commands there is no busy Submitting phase at all (D4).',
        ],
    },
    {
        'id': 'composer-submit-draft-paste-D2',
        'severity': 'high',
        'fleet45_overlap': 'residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4',
        'title': 'Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/input/machine.ts:205-216',
            'packages/client/ui-conversation/src/client/input/facade.ts:801-814',
            'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170',
        ],
        'candidate_refs': ['rust/apps/dsh-gpui/src/main.rs:13498-13521'],
        'evidence': 'The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` at main.rs:13510 before clearing. If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history.',
        'reproduction': [
            'Submit `hello`.',
            'Append ` world` before admission settlement (possible through D1).',
            'Observe Host acceptance. Oracle clears committed content; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.',
        ],
    },
    {
        'id': 'composer-submit-draft-paste-D3',
        'severity': 'medium',
        'fleet45_overlap': 'residual',
        'title': 'Integrated paste does not strip reference placeholder codepoints',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47',
            'packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267',
        ],
        'candidate_refs': [
            'rust/crates/ui-prelude/src/composer_view.rs:203-206',
            'rust/crates/client/ui-core/src/composer/draft_state.rs:173-178',
            'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25',
            'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-615',
            'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172',
        ],
        'evidence': 'Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists only in the unintegrated u121b rich-document runtime; the unintegrated u119b facade paste wrapper also passes unsanitized text to replace_text. Exact `git grep sanitize_external_text` finds no production caller outside u121b itself.',
        'reproduction': [
            'Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).',
            'Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.',
        ],
    },
    {
        'id': 'composer-submit-draft-paste-D4',
        'severity': 'high',
        'fleet45_overlap': 'stale/changed replacement for the fleet45 command-side exact-equality defect; residual at exact candidate',
        'title': 'Claimed-command transaction clears before outcome and loses failure recovery',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/input/machine.ts:138-145',
            'packages/client/ui-conversation/src/client/input/machine.ts:185-203',
            'packages/client/ui-conversation/src/client/input/facade.ts:911-950',
            'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355',
        ],
        'candidate_refs': [
            'rust/apps/dsh-gpui/src/main.rs:5060-5085',
            'rust/apps/dsh-gpui/src/main.rs:12129-12153',
            'rust/crates/api/session-controller/src/units/u003/session.rs:652-670',
        ],
        'evidence': 'The composer submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` at main.rs:12136 before awaiting `session.command(line)` at main.rs:12142; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized into commands/execute, and no InputPhase::Submitting transaction exists.',
        'reproduction': [
            'Submit `/goal test` or another recognized input command.',
            'The draft disappears before commands/execute settles.',
            'Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.',
        ],
    },
    {
        'id': 'composer-submit-draft-paste-D5',
        'severity': 'high',
        'fleet45_overlap': 'new relative to fleet45 evidence; residual at exact candidate',
        'title': 'Clipboard image/file payload is silently dropped on paste',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358',
            'packages/client/ui-conversation/src/client/input/file-intake.ts:21-33',
            'packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627',
        ],
        'candidate_refs': [
            'rust/crates/ui-prelude/src/composer_view.rs:15-19',
            'rust/crates/ui-prelude/src/composer_view.rs:203-206',
            'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496',
        ],
        'evidence': 'ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. Mixed image+text paste can preserve text but silently loses the binary payload; image-only paste inserts nothing.',
        'reproduction': [
            'Copy a mixed image+text payload or an image-only payload.',
            'Paste into the composer.',
            'Oracle routes files/images to intake and still inserts text; candidate inserts at most text and drops the binary payload without notice.',
        ],
    },
    {
        'id': 'composer-submit-draft-paste-D6',
        'severity': 'medium',
        'fleet45_overlap': 'newly classified after fleet45; residual at exact candidate',
        'title': 'Per-session draft persistence/restoration is absent',
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/contract/views.ts:18-21',
            'packages/client/ui-conversation/src/client/stores.ts:18-35',
            'packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx:7-30',
            'packages/client/ui-conversation/src/client/input/facade.ts:336-348',
            'packages/client/ui-conversation/src/client/input/facade.ts:721-731',
        ],
        'candidate_refs': [
            'rust/apps/dsh-gpui/src/main.rs:1785-1854',
            'rust/apps/dsh-gpui/src/main.rs:10732-10810',
            'rust/apps/dsh-gpui/src/main.rs:11938-11960',
            'rust/apps/dsh-gpui/src/main.rs:18880-18895',
            'rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120',
        ],
        'evidence': 'Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0` at main.rs:18885, and never uses the converted u125a store. Starting a new session explicitly clears prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.',
        'reproduction': [
            'Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.',
            'Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.',
        ],
    },
]

matrix = [
    {'row': 'in-flight draft immutable/read-only', 'status': 'fail', 'defect': 'D1', 'evidence': 'input_bar.rs editable derivation is wired only to can_submit; composer_view.rs mutation methods have no editable gate'},
    {'row': 'in-flight paste refused', 'status': 'fail', 'defect': 'D1', 'evidence': 'composer_view.rs:203-206 paste lacks machineBusy/locked refusal'},
    {'row': 'accepted ordinary submission clears committed draft', 'status': 'fail', 'defect': 'D2', 'evidence': 'exact-current-draft equality at main.rs:13510'},
    {'row': 'accepted command clears only after success', 'status': 'fail', 'defect': 'D4', 'evidence': 'main.rs:12136 clear precedes main.rs:12142 await'},
    {'row': 'failed/refused ordinary submission preserves draft', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'clear is gated by admitted; does not excuse D1/D2'},
    {'row': 'failed command preserves draft/claim', 'status': 'fail', 'defect': 'D4', 'evidence': 'draft and claim discarded before settlement'},
    {'row': 'command uses frozen submitting phase', 'status': 'fail', 'defect': 'D4', 'evidence': 'execute_command_line never updates input phase'},
    {'row': 'local echo before Host prompt', 'status': 'pass-static', 'defect': None, 'evidence': 'begin_text_submission/session.begin_submission path remains present at main.rs:1657-1710'},
    {'row': 'one ordinary in-flight Enter lock', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked'},
    {'row': 'successful exact-match clear cuts undo', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'set_draft(Draft::new("")) replaces document object/history; contingent on exact equality'},
    {'row': 'paste inserts over selection and normalizes line endings', 'status': 'pass-static', 'defect': None, 'evidence': 'draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR'},
    {'row': 'paste is one undo boundary', 'status': 'pass-static', 'defect': None, 'evidence': 'single Draft.insert replacement records one snapshot'},
    {'row': 'mixed image/file+text paste preserves both', 'status': 'fail', 'defect': 'D5', 'evidence': 'only item.text() is consumed; no PasteFiles/PasteImages event'},
    {'row': 'paste strips reference placeholders', 'status': 'fail', 'defect': 'D3', 'evidence': 'no integrated sanitizer for U+FFFC/U+E100..U+E11D'},
    {'row': 'per-session drafts survive switch/reload', 'status': 'fail', 'defect': 'D6', 'evidence': 'single resident composer, draft_rev 0, no store integration'},
]

mechanical_basis = (
    'Between fleet54 central 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 and exact candidate '
    '973e20525b92dc7cd03d9f693c4dac30531dc9eb, 34 files changed. Every lane file except '
    'rust/apps/dsh-gpui/src/main.rs is byte-identical. The main.rs diff contains no added or removed '
    'composer submit, ordinary admission, command execution, paste, draft-store, InputPhase, editable-gate, '
    'or draft_rev line; the composer-adjacent delta is user-question rendering ahead of the composer plus '
    'an AnyElement conversion. The post-fleet54 permission/browser/model/question changes are outside this '
    'lane or do not alter the cited composer mechanism.'
)
launched = bool(runtime.get('launch'))
result = {
    'lane': 'composer-submit-draft-paste',
    'status': 'fail',
    'generated_utc': NOW,
    'candidate_commit': COMMIT,
    'central_commit': COMMIT,
    'fleet54_baseline_commit': BASELINE,
    'oracle_head': static['oracle_head'],
    'defect_count': len(defects),
    'defects': defects,
    'pass_fail_matrix': matrix,
    'runtime_status': runtime_status,
    'runtime_note': runtime_note,
    'binary_built_at': verification.get('binary_built_at', '') if launched else '',
    'manifest_binary_built_at': verification.get('binary_built_at', ''),
    'binary_verified_at': verification.get('verified_at', ''),
    'binary_sha256': verification.get('binary_sha256') or verification.get('sha256', ''),
    'binary_sha256_matches': verification.get('sha256_matches', False),
    'launch': runtime.get('launch'),
    'session_user_texts': user_texts,
    'session_user_texts_hex': (runtime.get('session_summary') or {}).get('user_texts_hex', []),
    'mechanical_basis': mechanical_basis,
    'artifact_dir': str(ART),
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True) + '\n')
overlap = {
    'generated_utc': NOW,
    'baseline': 'fleet45-central028-94dca89 composer-submit-draft-paste D1-D3, with fleet54 immediate baseline revalidated mechanically at exact candidate',
    'classification': {
        'D1_in_flight_mutable': 'residual',
        'D2_accepted_clear_exact_equality': 'residual for ordinary messages; command-side mechanism stale/changed into D4',
        'D3_paste_placeholder_sanitization': 'residual',
        'D4_command_premature_clear': 'stale/changed replacement of fleet45 command aspect; residual at exact candidate',
        'D5_clipboard_file_image_drop': 'new relative to fleet45 evidence; residual at exact candidate',
        'D6_per_session_draft_persistence_absent': 'newly classified after fleet45; residual at exact candidate',
    },
    'fixed_fleet45_defects': [],
    'mechanical_basis': mechanical_basis,
    'unchanged_lane_files_since_fleet54': [p for p, row in static['lane_file_byte_comparison'].items() if row['same_as_fleet54']],
    'changed_lane_files_since_fleet54': [p for p, row in static['lane_file_byte_comparison'].items() if not row['same_as_fleet54']],
}
(ART / 'fleet45-overlap.json').write_text(json.dumps(overlap, indent=2, sort_keys=True) + '\n')

md = f"""# fleet55 composer-submit-draft-paste evidence

Status: **fail** — {len(defects)} defects remain residual at exact central commit `{COMMIT}`.

## Method and freshness

- Candidate source was read only with `git show {COMMIT}:<path>`; the mutable parent checkout was not used as evidence.
- TypeScript oracle checkout HEAD: `{static['oracle_head']}`.
- Static generation UTC: `{static['generated_utc']}`; result assembly UTC: `{NOW}`.
- Manifest binary commit: `{verification.get('manifest_candidate_commit')}`; SHA256 match: `{verification.get('sha256_matches')}`; manifest build time: `{verification.get('binary_built_at')}`; verification time: `{verification.get('verified_at')}`.
- Runtime status: `{runtime_status}`. {runtime_note}
- Runtime lock: the probe uses `/tmp/dsh55-runtime-lock` and never steals an existing lock. No product source was edited, committed, pushed, or built.

## Mechanical delta from fleet54 immediate baseline

{mechanical_basis}

Lane-file byte comparison is in `static-analysis.json`; exact source excerpts are in `excerpts/`; oracle excerpts are paired there with the same behavioral rows.

## Defects

"""
for d in defects:
    md += f"### {d['id']} — {d['title']} ({d['severity']}; {d['fleet45_overlap']})\n\n{d['evidence']}\n\nReproduction: " + '; '.join(d['reproduction']) + "\n\n"
md += """## Pass/fail matrix

See `pass-fail-matrix.json` for the machine-readable rows. Narrow static passes do not offset the six fail rows: local echo exists, repeated ordinary Enter is gated, CRLF/CR paste normalization exists, and exact-match replacement cuts undo, but the immutable in-flight document, paste sanitization/binary payload intake, command failure transaction, and per-session draft persistence requirements still fail.

## Evidence index

- `static-analysis.json`: mechanical checks, exact positions, file hashes, fleet54 delta.
- `excerpts/candidate-*.txt` and `excerpts/oracle-*.txt`: exact line-numbered source evidence.
- `logs/fleet54-to-candidate-main-relevant-diff-lines.txt`: one context-only `composer_draft_text` line adjacent to user-question rendering; `logs/fleet54-to-candidate-main-relevant-added-removed-lines.txt` is empty, confirming no relevant added/removed main.rs logic line.
- `binary-verification.json`: manifest/commit/hash/mtime verification.
- `runtime-results.json`, `runtime-input-assessment.json`, `runtime-session-summary.json`, `logs/runtime-actions.jsonl`, `screenshots/`: final serialized runtime launch/input evidence.
- `runtime-lock-blocker.json`: historical first-attempt owner/pid/process state for the runtime lock that blocked launch before the later successful serialized launch.
- `logs/commands-executed.jsonl`: exact timestamped static git invocations and exit codes.
- `commands.txt`: exact validation command inventory.
"""
(ART / 'evidence.md').write_text(md)
(ART / 'commands.txt').write_text(f"""# Commands used for this lane (no cargo builds, no product-source edits)
mkdir -p {ART}
cat /Users/devin/dsh-fleet55-runtime/build-manifest.json
python3 {ART}/static_validate55.py
python3 {ART}/runtime_validate55.py   # verifies manifest hash, waits for mkdir /tmp/dsh55-runtime-lock, launches only /Users/devin/dsh-fleet55-runtime/dsh-gpui if acquired
python3 {ART}/finalize_results55.py
# static_validate55.py internally uses exact-commit commands of these forms:
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:<candidate-path>
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-status {BASELINE} {COMMIT}
git -C /Users/devin/repos/deepseek-harness-gpui diff {BASELINE} {COMMIT} -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E 'u125a|create_conversation_store|read_conversation_draft' {COMMIT} -- rust/apps/dsh-gpui rust/crates/client/ui-conversation/src
git -C /Users/devin/repos/deepseek-harness-gpui grep -n sanitize_external_text {COMMIT} -- 'rust/**/*.rs'
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
""")
print(json.dumps({'ok': True, 'defect_count': len(defects), 'runtime_status': runtime_status}, sort_keys=True))
