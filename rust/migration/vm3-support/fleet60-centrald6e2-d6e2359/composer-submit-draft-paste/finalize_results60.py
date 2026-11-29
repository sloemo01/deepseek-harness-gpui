#!/usr/bin/env python3
"""Assemble fleet60 composer-submit-draft-paste result/evidence from exact static
analysis and whatever runtime probe outcome exists."""
import datetime
import hashlib
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/composer-submit-draft-paste')
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
FLEET58 = '725e33f29b3c3e336fa9aade145c7de68d95701b'

def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

def load(name, default):
    p = ART / name
    return json.loads(p.read_text()) if p.exists() else default

static = load('static-analysis.json', {})
binary = load('binary-verification.json', {})
runtime = load('runtime-results.json', None)
session_summary = load('runtime-session-summary.json', {})
lock_static = load('runtime-lock-state-static-phase.json', {})
lock_final = load('runtime-lock-state-final-phase.json', {})
attempt1 = load('runtime-results-attempt1.json', {})
attempt2 = load('runtime-results-attempt2.json', {})

runtime_status = (runtime or {}).get('runtime_status') or 'blocked-shared-runtime-lock-active-or-timeout-pending'
launch = (runtime or {}).get('launch')
launch_time = (launch or {}).get('launch_utc')
screenshots = (runtime or {}).get('screenshots') or []
screenshot_times = [s.get('taken_utc') for s in screenshots]
user_texts = session_summary.get('user_texts') or []
user_hex = session_summary.get('user_texts_hex') or []

def attempt_text(row):
    if not row:
        return ''
    return f"attempt started {row.get('started_utc')} and ended as {row.get('runtime_status')}"

runtime_note = None
if runtime_status == 'completed':
    runtime_note = 'Runtime probe completed using the manifest-verified exact-candidate binary; screenshots and durable session events are artifacted.'
elif runtime_status == 'error':
    runtime_note = 'Runtime probe launched/attempted but ended in harness error; see runtime-results.json and logs.'
else:
    owner_static = lock_static.get('owner', '').strip().replace('\n', '; ')
    owner_final = lock_final.get('owner', '').strip().replace('\n', '; ')
    attempts = '; '.join(x for x in [attempt_text(attempt1), attempt_text(attempt2)] if x) or 'mkdir acquisition timed out'
    runtime_note = f'Runtime GUI interaction was blocked by the shared /tmp/dsh60-runtime-lock: {attempts}. This lane never acquired, launched, removed, or stole the lock. Static-phase owner evidence: {owner_static or "unavailable"}; final owner evidence: {owner_final or "unavailable"}. See runtime-results*.json, logs/runtime-actions*.jsonl, runtime-lock-state-static-phase.json, and runtime-lock-state-final-phase.json. Exact candidate static source evidence remains conclusive for the listed defects.'

defects = [
  {
    'id': 'composer-submit-draft-paste-D1',
    'title': 'In-flight composer remains mutable; busy state gates only Enter, not editing or paste',
    'severity': 'high',
    'fleet45_overlap': 'residual',
    'candidate_refs': [
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-166',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621',
      'rust/crates/ui-prelude/src/composer_view.rs:21-34',
      'rust/crates/ui-prelude/src/composer_view.rs:171-205',
      'rust/crates/ui-prelude/src/composer_view.rs:312-333',
      'rust/apps/dsh-gpui/src/main.rs:19132-19146',
    ],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/input/machine.ts:131-153',
      'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171',
      'packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42',
      'packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168',
      'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330',
    ],
    'evidence': 'InputBar derives editable=false for Adjudicating/Submitting/Sending, but uses that only as the Enter can_submit gate. ComposerInput has no editable/read-only state at all: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste has no machineBusy/locked refusal. Exact candidate grep evidence: composer_view.rs contains no editable/readonly/machine_busy/locked occurrence.',
    'reproduction': [
      'Submit an ordinary message and keep composer focus.',
      'Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.',
      'Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.',
      'Recognized commands do not even enter a busy Submitting transaction (D4).',
    ],
  },
  {
    'id': 'composer-submit-draft-paste-D2',
    'title': 'Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text',
    'severity': 'high',
    'fleet45_overlap': 'residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4',
    'candidate_refs': ['rust/apps/dsh-gpui/src/main.rs:13586-13597'],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/input/machine.ts:205-216',
      'packages/client/ui-conversation/src/client/input/facade.ts:801-814',
      'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170',
    ],
    'evidence': 'The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` at main.rs:13589 before clearing. If D1 mutates even one byte while admission is frozen, acceptance skips the clear and already-sent text remains in the composer. Oracle commit-draft removes committed content while retaining only a pure newer suffix and cuts history.',
    'reproduction': [
      'Submit `hello`.',
      'Append ` world` before admission settlement (possible through D1).',
      'Observe Host acceptance. Oracle clears committed `hello` and retains only the suffix; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.',
    ],
  },
  {
    'id': 'composer-submit-draft-paste-D3',
    'title': 'Integrated paste does not strip reference placeholder codepoints',
    'severity': 'medium',
    'fleet45_overlap': 'residual',
    'candidate_refs': [
      'rust/crates/ui-prelude/src/composer_view.rs:203-206',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:12',
      'rust/crates/client/ui-core/src/composer/draft_state.rs:173-178',
      'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25',
      'rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-604',
      'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172',
    ],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47',
      'packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267',
    ],
    'evidence': 'Live paste reads ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The live InputBar imports ComposerInput from dsh_ui_prelude at input_bar.rs:12, not u121b. The correct sanitizer exists only in the unintegrated u121b rich-document runtime; the u119b facade paste wrapper also forwards unsanitized text. Exact `git grep sanitize_external_text` finds production uses only inside u121b itself.',
    'reproduction': [
      'Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).',
      'Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.',
    ],
  },
  {
    'id': 'composer-submit-draft-paste-D4',
    'title': 'Claimed-command transaction clears before outcome and loses failure recovery',
    'severity': 'high',
    'fleet45_overlap': 'stale/changed replacement for the fleet45 command-side exact-equality defect; residual at exact candidate',
    'candidate_refs': [
      'rust/apps/dsh-gpui/src/main.rs:5105-5123',
      'rust/apps/dsh-gpui/src/main.rs:12208-12230',
      'rust/crates/api/session-controller/src/units/u003/session.rs:652-670',
    ],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/input/machine.ts:138-145',
      'packages/client/ui-conversation/src/client/input/machine.ts:185-203',
      'packages/client/ui-conversation/src/client/input/facade.ts:911-950',
      'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355',
    ],
    'evidence': 'The submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line installs `Draft::new("")` at main.rs:12215 before awaiting `session.command(line)` at main.rs:12221; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized, and no InputPhase::Submitting transaction exists.',
    'reproduction': [
      'Submit `/goal test` or another recognized input command.',
      'The draft disappears before commands/execute settles.',
      'Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.',
    ],
  },
  {
    'id': 'composer-submit-draft-paste-D5',
    'title': 'Clipboard image/file payload is silently dropped on paste',
    'severity': 'high',
    'fleet45_overlap': 'new relative to fleet45 evidence; residual at exact candidate',
    'candidate_refs': [
      'rust/crates/ui-prelude/src/composer_view.rs:15-19',
      'rust/crates/ui-prelude/src/composer_view.rs:203-206',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496',
    ],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358',
      'packages/client/ui-conversation/src/client/input/file-intake.ts:21-33',
      'packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627',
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
    'title': 'Per-session draft persistence/restoration is absent',
    'severity': 'medium',
    'fleet45_overlap': 'newly classified after fleet45; residual at exact candidate',
    'candidate_refs': [
      'rust/apps/dsh-gpui/src/main.rs:1811-1877',
      'rust/apps/dsh-gpui/src/main.rs:10809-10891',
      'rust/apps/dsh-gpui/src/main.rs:12016-12038',
      'rust/apps/dsh-gpui/src/main.rs:19137',
      'rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120',
    ],
    'oracle_refs': [
      'packages/client/ui-conversation/src/client/contract/views.ts:18-21',
      'packages/client/ui-conversation/src/client/stores.ts:18-35',
      'packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx:7-30',
      'packages/client/ui-conversation/src/client/input/facade.ts:336-348',
      'packages/client/ui-conversation/src/client/input/facade.ts:721-731',
    ],
    'evidence': 'Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0` at main.rs:19137, and never uses the converted u125a store. Starting a new session explicitly clears prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.',
    'reproduction': [
      'Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.',
      'Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.',
    ],
  },
]

matrix = [
  {'row': 'in-flight draft immutable/read-only', 'status': 'fail', 'defect': 'D1', 'evidence': 'input_bar.rs editable derivation is wired only to can_submit; composer_view.rs mutation methods have no editable gate'},
  {'row': 'in-flight paste refused', 'status': 'fail', 'defect': 'D1', 'evidence': 'composer_view.rs:203-206 paste lacks machineBusy/locked refusal'},
  {'row': 'accepted ordinary submission clears committed draft', 'status': 'fail', 'defect': 'D2', 'evidence': 'exact-current-draft equality at main.rs:13589'},
  {'row': 'accepted command clears only after success', 'status': 'fail', 'defect': 'D4', 'evidence': 'main.rs:12215 clear precedes main.rs:12221 await'},
  {'row': 'failed/refused ordinary submission preserves draft', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'clear is gated by admitted; this narrow row does not excuse D1/D2'},
  {'row': 'failed command preserves draft/claim', 'status': 'fail', 'defect': 'D4', 'evidence': 'draft and claim discarded before settlement'},
  {'row': 'command uses frozen submitting phase', 'status': 'fail', 'defect': 'D4', 'evidence': 'execute_command_line never updates input phase'},
  {'row': 'local echo before Host prompt', 'status': 'pass-static', 'defect': None, 'evidence': 'begin_text_submission/session.begin_submission path remains present at main.rs:1684-1742'},
  {'row': 'one ordinary in-flight Enter lock', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked'},
  {'row': 'successful exact-match clear cuts undo', 'status': 'pass-static-narrow', 'defect': None, 'evidence': 'set_draft(Draft::new("")) replaces document object/history; contingent on exact equality'},
  {'row': 'paste inserts over selection and normalizes line endings', 'status': 'pass-static', 'defect': None, 'evidence': 'draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR'},
  {'row': 'paste is one undo boundary', 'status': 'pass-static', 'defect': None, 'evidence': 'single Draft.insert replacement records one snapshot at draft_state.rs:267-293'},
  {'row': 'mixed image/file+text paste preserves both', 'status': 'fail', 'defect': 'D5', 'evidence': 'only item.text() is consumed; no PasteFiles/PasteImages event'},
  {'row': 'paste strips reference placeholders', 'status': 'fail', 'defect': 'D3', 'evidence': 'no integrated sanitizer for U+FFFC/U+E100..U+E11D'},
  {'row': 'per-session drafts survive switch/reload', 'status': 'fail', 'defect': 'D6', 'evidence': 'single resident composer, draft_rev 0, no store integration'},
]
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True) + '\n')

commands_txt = '''Exact principal commands executed (full exact-commit argv log for static extraction: logs/commands-executed.jsonl):

1. python3 static_validate60.py
   - executed twice after a metadata-only wording correction; both runs read candidate content only through `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>`
   - internally used `git diff 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- <lane files>`
   - internally used exact-commit `git grep` for u125a and sanitize_external_text
2. shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh-gpui /Users/devin/dsh-fleet60-runtime/dsh
3. stat -f '%Sm %N' /Users/devin/dsh-fleet60-runtime/dsh-gpui /Users/devin/dsh-fleet60-runtime/dsh
4. python3 mechanical_compare60.py
   - mechanically matches exact oracle and exact candidate behavioral patterns into oracle-candidate-mechanical-comparison.json
5. python3 runtime_validate60.py
   - executed twice (started 2026-11-29T15:25:30Z and 2026-11-29T15:26:58Z)
   - verifies manifest commit/hash before any launch
   - attempts /tmp/dsh60-runtime-lock only with mkdir, never by removal/stealing
   - would launch /Users/devin/dsh-fleet60-runtime/dsh-gpui only if the lock were acquired; both attempts timed out before acquisition
6. python3 finalize_results60.py
   - assembles result.json/evidence.md/pass-fail-matrix.json and hashes small artifacts

No cargo build, broad test suite, dependency installation, product-source edit, commit, push, branch switch, or PR operation was performed.
'''
(ART / 'commands.txt').write_text(commands_txt)

runtime_input_assessment = {
  'generated_utc': utc(),
  'runtime_status': runtime_status,
  'runtime_note': runtime_note,
  'static_source_sufficient_for_defects': True,
  'runtime_would_add': ['visual line-ending paste', 'freeze/mutation timing screenshots', 'durable session user-text hex'],
  'lock_never_stolen': True,
}
(ART / 'runtime-input-assessment.json').write_text(json.dumps(runtime_input_assessment, indent=2, sort_keys=True) + '\n')

result = {
  'lane': 'composer-submit-draft-paste',
  'status': 'fail',
  'summary': 'FAIL: six composer submission/draft/paste defects remain residual at exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200. The post-fleet58 lane-file delta contains no composer submit/paste/draft logic change; exact static candidate/oracle evidence is conclusive. ' + runtime_note,
  'artifact_dir': str(ART),
  'defect_count': len(defects),
  'central_commit': COMMIT,
  'candidate_commit': COMMIT,
  'fleet58_baseline_commit': FLEET58,
  'oracle_head': static.get('oracle_head'),
  'binary_built_at': binary.get('binary_built_at', ''),
  'binary_manifest_mtime': binary.get('manifest_mtime'),
  'binary_sha256': binary.get('binary_sha256'),
  'binary_sha256_matches': binary.get('sha256_matches'),
  'binary_mtime_epoch': binary.get('binary_mtime_epoch'),
  'binary_verified_at': binary.get('verified_at'),
  'binary_used_for_runtime': runtime_status == 'completed' or bool(launch),
  'launch': launch,
  'launch_time': launch_time,
  'screenshot_times': screenshot_times,
  'runtime_status': runtime_status,
  'runtime_note': runtime_note,
  'session_user_texts': user_texts,
  'session_user_texts_hex': user_hex,
  'defects': defects,
  'pass_fail_matrix': matrix,
  'mechanical_basis': 'Between immediate fleet58 central 725e33f29b3c3e336fa9aade145c7de68d95701b and exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200, every lane-relevant implementation file except rust/apps/dsh-gpui/src/main.rs is byte-identical. main.rs changed by 172 insertions and 29 deletions for permission/runtime-context, Browser storage, provider-model, terminal ownership/settings, Account/Appearance, workspace review/preview, and login-shell ordering work, but the mechanical lane-term extraction is empty and exact revalidation relocates the same composer defects at main.rs:5105-5123, 12208-12230, 13586-13597, 1811-1877, 10809-10891, 12016-12038, and 19137. The complete lane-file diff is logs/fleet58-to-candidate-lane-files.diff.txt; lane-term extraction is logs/fleet58-to-candidate-relevant-diff-lines.txt. Post-fleet58 candidate changes do not alter this composer submit/draft/paste implementation surface.',
  'static_analysis': 'static-analysis.json',
  'generated_utc': utc(),
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')

md = []
md.append('# fleet60 composer-submit-draft-paste validation\n')
md.append(f'- Candidate: `{COMMIT}`')
md.append(f'- Immediate baseline: fleet58 `{FLEET58}`')
md.append(f'- Oracle checkout: `{static.get("oracle_head")}`')
md.append(f'- Binary built at: `{binary.get("binary_built_at")}`; sha256 match: `{binary.get("sha256_matches")}`; verified at: `{binary.get("verified_at")}`')
md.append(f'- Launch time: `{launch_time}`; screenshot times: `{screenshot_times}`')
md.append(f'- Runtime status: `{runtime_status}` — {runtime_note}')
md.append(f'- Result: **FAIL**, {len(defects)} defects. No runtime contradiction is required: exact candidate source mechanically establishes each defect.\n')
md.append('## Mechanical freshness / regression check\n')
md.append(result['mechanical_basis'])
md.append('\n\n## Pass/fail matrix\n')
md.append('| behavior row | status | defect | evidence |')
md.append('|---|---:|---|---|')
for row in matrix:
    md.append(f"| {row['row']} | {row['status']} | {row.get('defect') or '-'} | {row['evidence']} |")
md.append('\n## Defects\n')
for d in defects:
    md.append(f"### {d['id']}: {d['title']} ({d['severity']}; fleet45 overlap: {d['fleet45_overlap']})")
    md.append(d['evidence'])
    md.append('Candidate refs: ' + '; '.join(f'`{x}`' for x in d['candidate_refs']))
    md.append('Oracle refs: ' + '; '.join(f'`{x}`' for x in d['oracle_refs']))
    md.append('Reproduction:')
    for index, step in enumerate(d['reproduction'], 1):
        md.append(f'{index}. {step}')
    md.append('')
md.append('## Runtime evidence\n')
md.append(runtime_note)
if user_texts:
    md.append(f'Durable user texts: `{user_texts}`; hex: `{user_hex}`')
else:
    md.append('No durable runtime user texts were captured.')
md.append('\n## Artifact key\n')
md.append('- `static-analysis.json`: exact mechanical checks, exact source positions, binary verification, lock state.')
md.append('- `excerpts/candidate-*.txt` and `excerpts/oracle-*.txt`: small exact line-numbered source evidence.')
md.append('- `logs/fleet58-to-candidate-lane-files.diff.txt`: complete lane-file diff; `logs/fleet58-to-candidate-relevant-diff-lines.txt`: lane-term diff extraction.')
md.append('- `pass-fail-matrix.json`, `result.json`, `runtime-input-assessment.json`, `binary-verification.json`, `oracle-candidate-mechanical-comparison.json`.')
md.append('- `logs/commands-executed.jsonl` and `commands.txt`: exact validation commands.')
(ART / 'evidence.md').write_text('\n'.join(md) + '\n')

# Hash small evidence artifacts. Exclude generated artifact-hashes itself and any accidental oversized payload.
hashes = []
for p in sorted(ART.rglob('*')):
    if not p.is_file() or p.name == 'artifact-hashes.json':
        continue
    data = p.read_bytes()
    hashes.append({'path': str(p.relative_to(ART)), 'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()})
(ART / 'artifact-hashes.json').write_text(json.dumps({'generated_utc': utc(), 'files': hashes}, indent=2, sort_keys=True) + '\n')
print(json.dumps({'status': result['status'], 'defect_count': len(defects), 'runtime_status': runtime_status}, sort_keys=True))
