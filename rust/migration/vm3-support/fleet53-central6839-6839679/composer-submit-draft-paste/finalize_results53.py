#!/usr/bin/env python3
"""Write final machine-readable fleet53 lane artifacts from exact static and runtime evidence."""
import datetime
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/composer-submit-draft-paste')
COMMIT = '6839679c8d6163bd9a392e397c242a1b385b661f'
PREV = 'c9ff5b7565c004d124b2c523119c712b01256938'
NOW = datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

static = json.loads((ART / 'static-analysis.json').read_text())
runtime_path = ART / 'runtime-results.json'
runtime = json.loads(runtime_path.read_text()) if runtime_path.exists() else {
    'runtime_status': 'not-run-lock-or-finalization-incomplete',
    'binary_verification': {'binary_built_at': '', 'sha256': ''},
    'screenshots': [],
}
verification = runtime.get('binary_verification') or {}
if not verification.get('binary_built_at'):
    bv = json.loads((ART / 'binary-verification.json').read_text())
    verification = {
        'binary_built_at': bv.get('binary_built_at', ''),
        'sha256': bv.get('files', {}).get('dsh-gpui', {}).get('sha256', ''),
    }

session_summary = runtime.get('session_summary') or {}
user_texts = session_summary.get('user_texts') or []
freeze_sent = 'FLEET53 freeze probe' in user_texts
runtime_completed = runtime.get('runtime_status') == 'completed'
shot_times = {x.get('file'): x.get('taken_utc') for x in runtime.get('screenshots', []) if isinstance(x, dict)}

# The visual conclusions are intentionally conservative: the static integrated-source proof is
# authoritative; runtime screenshots/session events are corroboration only when the synthetic
# interaction visibly landed.
runtime_corroborated = runtime_completed and bool(user_texts)
runtime_d1 = (
    'Runtime corroboration is available in the freeze screenshots plus runtime-session-summary.json.'
    if runtime_corroborated else
    'Runtime launch completed under the lock, but synthetic keyboard delivery was inconclusive: screenshots show no pasted/typed text and the session log has no user message, so the exact integrated-source proof is authoritative.'
)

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
            'rust/crates/ui-prelude/src/composer_view.rs:171-207',
            'rust/crates/ui-prelude/src/composer_view.rs:312-333',
            'rust/apps/dsh-gpui/src/main.rs:19042-19056',
        ],
        'evidence': (
            'InputBar derives editable=false for Adjudicating/Submitting/Sending, but publishes that only '
            'as the Enter can_submit gate. ComposerInput has no editable/read-only state: backspace/delete, '
            'undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft '
            'directly. Paste has no machineBusy/locked refusal. ' + runtime_d1
        ),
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
        'candidate_refs': ['rust/apps/dsh-gpui/src/main.rs:13647-13684'],
        'evidence': (
            'The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` before clearing. '
            'If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and already-sent '
            'text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history.'
        ),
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
        'evidence': (
            'Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR '
            'to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists only in the '
            'unintegrated u121b rich-document runtime; the unintegrated u119b facade paste wrapper also passes '
            'unsanitized text to replace_text.'
        ),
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
            'rust/apps/dsh-gpui/src/main.rs:5198-5224',
            'rust/apps/dsh-gpui/src/main.rs:12295-12315',
            'rust/crates/api/session-controller/src/units/u003/session.rs:652-670',
        ],
        'evidence': (
            'The composer submit handler canonicalizes a recognized bare/input command and calls '
            'execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` before awaiting '
            '`session.command(line)`; its error arm only publishes runtime.error and cannot restore draft or claim. '
            'It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses '
            'command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized '
            'into commands/execute, and no InputPhase::Submitting transaction exists.'
        ),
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
        'evidence': (
            'ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, '
            'and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never '
            'routes them to intake. Mixed image+text paste can preserve text but silently loses the binary payload; '
            'image-only paste inserts nothing.'
        ),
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
            'rust/apps/dsh-gpui/src/main.rs:1872-1925',
            'rust/apps/dsh-gpui/src/main.rs:10919-11067',
            'rust/apps/dsh-gpui/src/main.rs:18849-18850',
            'rust/apps/dsh-gpui/src/main.rs:19042-19056',
            'rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120',
        ],
        'evidence': (
            'Oracle drafts are semantic per-Session documents persisted under the conversation store and survive '
            'session switches/reloads. Candidate installs session runtime without reading/writing any draft store, '
            'renders whatever text is in the single resident composer, hard-codes `draft_rev: 0`, and never uses the '
            'converted u125a store. Starting a new session can explicitly clear prior text; switching sessions carries '
            'the same text rather than restoring each session draft; reload has no restoration path.'
        ),
        'reproduction': [
            'Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.',
            'Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.',
        ],
    },
]

matrix = [
    {'row': 'in-flight draft immutable/read-only', 'status': 'fail', 'defect': 'D1', 'evidence': 'input_bar.rs editable derivation is wired only to can_submit; composer_view.rs mutation methods have no editable gate'},
    {'row': 'in-flight paste refused', 'status': 'fail', 'defect': 'D1', 'evidence': 'composer_view.rs:203-206 paste lacks machineBusy/locked refusal'},
    {'row': 'accepted ordinary submission clears committed draft', 'status': 'fail', 'defect': 'D2', 'evidence': 'exact-current-draft equality at main.rs:13676'},
    {'row': 'accepted command clears only after success', 'status': 'fail', 'defect': 'D4', 'evidence': 'main.rs:12299-12315 clears before await'},
    {'row': 'failed/refused ordinary submission preserves draft', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'clear is gated by admitted; does not excuse D1/D2'},
    {'row': 'failed command preserves draft/claim', 'status': 'fail', 'defect': 'D4', 'evidence': 'draft and claim discarded before settlement'},
    {'row': 'command uses frozen submitting phase', 'status': 'fail', 'defect': 'D4', 'evidence': 'execute_command_line never updates input phase'},
    {'row': 'local echo before Host prompt', 'status': 'pass-static', 'defect': None, 'evidence': 'begin_text_submission/pending submission path remains present'},
    {'row': 'one ordinary in-flight Enter lock', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked'},
    {'row': 'successful exact-match clear cuts undo', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'set_draft(Draft::new("")) replaces document object/history; contingent on exact equality'},
    {'row': 'paste inserts over selection and normalizes line endings', 'status': 'pass-static', 'defect': None, 'evidence': 'draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR'},
    {'row': 'paste is one undo boundary', 'status': 'pass-static', 'defect': None, 'evidence': 'single Draft.insert replacement records one snapshot'},
    {'row': 'mixed image/file+text paste preserves both', 'status': 'fail', 'defect': 'D5', 'evidence': 'only item.text() is consumed; no PasteFiles/PasteImages event'},
    {'row': 'paste strips reference placeholders', 'status': 'fail', 'defect': 'D3', 'evidence': 'no integrated sanitizer for U+FFFC/U+E100..U+E11D'},
    {'row': 'per-session drafts survive switch/reload', 'status': 'fail', 'defect': 'D6', 'evidence': 'single resident composer, draft_rev 0, no store integration'},
]

analysis = {
    'generated_utc': NOW,
    'candidate_commit': COMMIT,
    'previous_central_candidate_compared': PREV,
    'oracle_head': static['oracle_head'],
    'defect_count': len(defects),
    'defects': defects,
    'pass_fail_matrix': matrix,
    'runtime_status': runtime.get('runtime_status'),
    'binary_built_at': verification.get('binary_built_at', ''),
    'launch': runtime.get('launch'),
    'session_user_texts': user_texts,
    'freeze_sent_in_session_log': freeze_sent,
    'mechanical_basis': static.get('central_delta_note'),
}
(ART / 'analysis-matrix.json').write_text(json.dumps(analysis, indent=2, sort_keys=True) + '\n')

overlap = {
    'generated_utc': NOW,
    'baseline': 'fleet45-central028-94dca89 composer-submit-draft-paste D1-D3, with fleet50-52 post-fleet45 classifications rechecked mechanically',
    'classification': {
        'D1_in_flight_mutable': 'residual',
        'D2_accepted_clear_exact_equality': 'residual for ordinary messages; command-side mechanism stale/changed into D4',
        'D3_paste_placeholder_sanitization': 'residual',
        'D4_command_premature_clear': 'stale/changed replacement of fleet45 command aspect; residual at exact candidate',
        'D5_clipboard_file_image_drop': 'new relative to fleet45 evidence; residual at exact candidate',
        'D6_per_session_draft_persistence_absent': 'newly classified after fleet45; residual at exact candidate',
    },
    'fixed_fleet45_defects': [],
    'mechanical_basis': static.get('central_delta_note'),
    'unchanged_lane_files_since_c9ff': static.get('unchanged_lane_files_since_previous_candidate'),
    'changed_lane_files_since_c9ff': static.get('changed_lane_files_since_previous_candidate'),
}
(ART / 'fleet45-overlap.json').write_text(json.dumps(overlap, indent=2, sort_keys=True) + '\n')

visual = {
    'reviewed_utc': NOW,
    'runtime_status': runtime.get('runtime_status'),
    'screenshots': {pathlib.Path(x.get('file', '')).name: {'taken_utc': x.get('taken_utc'), 'sha256': x.get('sha256'), 'bytes': x.get('bytes')} for x in runtime.get('screenshots', []) if isinstance(x, dict)},
    'interpretation': 'Attempt 4 screenshots were directly inspected: the composer focus ring appears, but no pasted or typed text appears; 04a/05 are byte-identical empty states and the session log contains no user text. The macOS menu bar remains System Settings, a known synthetic activation limitation. Runtime is therefore inconclusive for product input behavior; exact candidate static source is authoritative.',
}
(ART / 'runtime-visual-review.json').write_text(json.dumps(visual, indent=2, sort_keys=True) + '\n')

commands = f'''# Exact command/evidence operations for fleet53 composer-submit-draft-paste
# Candidate source inspection used git show {COMMIT}:<path>; no branch switch, product edit, commit, push, or PR.

mkdir -p {ART}
cat /Users/devin/dsh-fleet53-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet53-runtime/dsh /Users/devin/dsh-fleet53-runtime/dsh-gpui
stat -f '%N %m %Sm' /Users/devin/dsh-fleet53-runtime/dsh /Users/devin/dsh-fleet53-runtime/dsh-gpui

cd /Users/devin/repos/deepseek-harness-gpui
git cat-file -e {COMMIT}^{{commit}}
git diff --name-only {PREV} {COMMIT}
git diff --stat {PREV} {COMMIT} -- rust/crates/api/session-controller/src/units/u002/composer.rs rust/crates/api/session-controller/src/units/u002/composition.rs rust/crates/api/session-controller/src/units/u002/live.rs rust/crates/api/session-controller/src/units/u002/presets.rs
python3 {ART}/gen_static53.py

cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose

python3 {ART}/runtime_validate.py
# Runtime lock path required by lane: /tmp/dsh53-runtime-lock. The probe writes owner/pid while held and removes it only after killing its isolated process tree.
# Runtime stdout/stderr, actions, session summary, and screenshots are under logs/ and screenshots/.
python3 {ART}/finalize_results53.py
'''
(ART / 'logs/commands.log').write_text(commands)

runtime_line = (
    f"Runtime binary matched the fleet53 manifest and launched at {runtime.get('launch', {}).get('launch_utc', 'unknown launch time')}; GUI keyboard/paste delivery was inconclusive (no session user text), so runtime screenshots are not product-behavior proof."
    if runtime_completed and not user_texts else
    f"Runtime binary matched the fleet53 manifest and the interaction completed at {runtime.get('launch', {}).get('launch_utc', 'unknown launch time')}."
    if runtime_completed else
    f"Runtime interaction status is {runtime.get('runtime_status')}; conclusions rest on exact candidate source and oracle parity tests."
)
summary = (
    'Exact candidate 6839679c remains failing for composer submission/draft/paste parity. Six defects are present: '
    'residual mutable in-flight composer and exact-equality clear; residual missing placeholder sanitization; '
    'command submission clears before outcome and cannot restore failure/claim/attachments; clipboard image/file '
    'paste payload is dropped; per-session draft persistence/restoration is absent. All lane-critical GPUI composer/input '
    'files are byte-identical to c9ff5b75, and the only central delta with composer-like names is backend session-controller '
    'u002 composition, outside the input machine/paste/draft integration. ' + runtime_line + ' No fleet45 defect is fixed.'
)
result = {
    'lane': 'composer-submit-draft-paste',
    'status': 'fail',
    'summary': summary,
    'artifact_dir': str(ART),
    'defect_count': len(defects),
    'central_commit': COMMIT,
    'binary_built_at': verification.get('binary_built_at', ''),
    'updated_utc': NOW,
    'runtime_status': runtime.get('runtime_status'),
    'oracle_head': static['oracle_head'],
    'binary_sha256': verification.get('sha256', ''),
    'launch_utc': (runtime.get('launch') or {}).get('launch_utc'),
    'screenshot_times': shot_times,
    'defects': defects,
    'pass_fail_matrix': matrix,
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')

rows = '\n'.join(
    f"| {r['row']} | {r['status']} | {r['defect'] or '-'} | {r['evidence']} |" for r in matrix
)
defect_md = []
for d in defects:
    defect_md.append(
        f"### {d['id']} — {d['title']} ({d['severity']}; fleet45: {d['fleet45_overlap']})\n\n"
        f"**Candidate exact-source refs:** " + ', '.join(f"`{x}`" for x in d['candidate_refs']) + "  \n"
        f"**Oracle refs:** " + ', '.join(f"`{x}`" for x in d['oracle_refs']) + "\n\n"
        + d['evidence'] + "\n\nReproduction:\n" + '\n'.join(f"{i+1}. {step}" for i, step in enumerate(d['reproduction']))
    )

evidence = f'''# fleet53 composer-submit-draft-paste evidence

- Lane: `composer-submit-draft-paste`
- Exact candidate: `{COMMIT}`
- TypeScript oracle HEAD: `{static['oracle_head']}`
- Verdict: **fail**, {len(defects)} defects
- Generated: `{NOW}`
- Runtime status: `{runtime.get('runtime_status')}`
- Binary built at: `{verification.get('binary_built_at', '')}`
- Binary sha256: `{verification.get('sha256', '')}`
- Launch UTC: `{(runtime.get('launch') or {}).get('launch_utc')}`
- Screenshot times: `{json.dumps(shot_times, sort_keys=True)}`

## Freshness and serialization

`/Users/devin/dsh-fleet53-runtime/build-manifest.json` names candidate `{COMMIT}` and was copied to `build-manifest-copy.json`.
`binary-verification.json` records sha256, size, mtime, and verification time for both `dsh` and `dsh-gpui`; the launched GUI binary is the manifest-described `/Users/devin/dsh-fleet53-runtime/dsh-gpui`. The runtime probe serializes all app launch/GUI interaction through `/tmp/dsh53-runtime-lock`, writes owner/pid inside that directory, kills only its isolated process tree, deletes `/tmp/dsh53-composer-submit-draft-paste-runtime`, and then removes the lock.

## Mechanical candidate-delta review

The exact lane-critical files are byte-identical between `{PREV}` and `{COMMIT}`:

{chr(10).join(f"- `{p}` `{static['candidate_file_hashes'][p]}`" for p in sorted(static['candidate_file_hashes']))}

`git diff --name-only {PREV} {COMMIT}` reports 31 changed files. The only composer/input-like names are backend `session-controller/u002` composition files. `rust/apps/dsh-gpui/src/main.rs`, `ui-conversation`, `ui-prelude`, `ui-core` composer/draft files, and `session-controller/u003/session.rs` are unchanged. The u002 delta concerns JS pre-step/tool mirroring and prompt/session composition; it does not intersect the input machine, paste sanitizer, command pre-clearing in `main.rs`, or draft-store integration. See `logs/c9ff-to-6839679-all.diffstat`, `logs/c9ff-to-6839679-session-u002.diff.txt`, and `static-analysis.json`.

## Oracle evidence

Focused oracle tests were rerun at oracle HEAD `{static['oracle_head']}`:

- `pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose` — exit 0, 16/16 passed (`oracle-input-matrix.log`).
- `pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose` — exit 0, 8 passed / 142 skipped by the paste filter (`oracle-input-bar-paste.log`).

Numbered exact candidate and oracle source excerpts are under `excerpts/`.

## Runtime evidence

Runtime probe output is in `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json`, `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`, and `screenshots/`. {runtime_line}

## Defects

{chr(10).join(defect_md)}

## Pass/fail matrix

| behavior row | status | defect | evidence |
|---|---:|---|---|
{rows}

## Artifact index

- `result.json`: machine-readable lane result and defect list.
- `analysis-matrix.json`: matrix plus overlap classification and session-log facts.
- `static-analysis.json`: exact candidate hashes, mechanical checks, oracle HEAD, central-delta assessment.
- `fleet45-overlap.json`: fixed/stale/residual/new classification.
- `binary-verification.json`, `build-manifest-copy.json`: freshness proof.
- `runtime-results.json`, `runtime-session-summary.json`, `runtime-visual-review.json`, `logs/runtime-actions.jsonl`, `logs/runtime-session-events.jsonl`: runtime proof when completed.
- `screenshots/*.png`: runtime screenshots.
- `oracle-input-matrix.log`, `oracle-input-bar-paste.log`: focused oracle test output.
- `excerpts/*.txt`: numbered exact candidate/oracle source excerpts.
- `logs/commands.log`: exact command families and runtime timestamps.
'''
(ART / 'evidence.md').write_text(evidence)
print(json.dumps({'written': True, 'defect_count': len(defects), 'runtime_status': runtime.get('runtime_status'), 'now': NOW}, sort_keys=True))
