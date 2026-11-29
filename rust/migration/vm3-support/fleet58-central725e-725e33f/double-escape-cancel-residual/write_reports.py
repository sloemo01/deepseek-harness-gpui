#!/usr/bin/env python3
import json
import pathlib
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/double-escape-cancel-residual')
COMMIT = '725e33f29b3c3e336fa9aade145c7de68d95701b'
FLEET57 = '4265dcaee0524760e053106a80a1dab890e3831f'

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def load(name, default=None):
    try:
        return json.loads((ART / name).read_text())
    except FileNotFoundError:
        return default

static = load('static-checks.json', {})
runtime = load('runtime-summary.json', {})
binary = load('binary-verification.json', {})
try:
    action_rows = [json.loads(line) for line in (ART / 'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
except FileNotFoundError:
    action_rows = []
stream_probes = [row for row in action_rows if row.get('action') == 'streaming_visibility_probe']
stream_counts = '->'.join(str(row.get('count')) for row in stream_probes)
probe = runtime.get('probe') or {}
built_at = runtime.get('binary_built_at') or binary.get('manifest_built_at') or ''
runtime_status = runtime.get('runtime_status', 'not-run')
completed = runtime_status == 'completed'
quick_reasons = probe.get('quick_escape_turn_end_reasons') or []
expiry_reasons = probe.get('expiry_probe_turn_end_reasons') or []
final_reasons = probe.get('final_turn_end_reasons') or []
quick_intervals = probe.get('quick_escape_intervals_ms') or {}
quick_interval = quick_intervals.get('before_to_before_ms')
quick_after_interval = quick_intervals.get('after_to_after_ms')
quick_cancelled = bool(quick_reasons or probe.get('quick_escape_assistant_interrupted'))
expiry_cancelled = bool(expiry_reasons)
final_cancelled = bool(final_reasons or probe.get('final_assistant_interrupted'))
cancellation_absent = completed and not final_cancelled

if not completed:
    overall_status = 'fail' if static.get('checks') else 'blocked'
    runtime_conclusion = 'Runtime evidence is unavailable or incomplete; static exact-source evidence remains decisive for the native GPUI defects.'
elif cancellation_absent:
    overall_status = 'fail'
    runtime_conclusion = 'Runtime agrees with static inspection: quick double-Escape, expiry/rearm, and reset probes produced no turn/end or interrupted assistant event.'
elif quick_cancelled:
    overall_status = 'fail'
    runtime_conclusion = 'Quick double-Escape produced cancellation evidence, but static timing/reset/generation, metadata, and failure-surface defects remain.'
else:
    overall_status = 'fail'
    runtime_conclusion = 'Some cancellation evidence exists, but quick double-Escape or the oracle semantics still fail and static defects remain.'

defects = [
  {
    'id': 'D1',
    'title': 'Production native GPUI double-Escape cancellation is entirely absent/unwired',
    'severity': 'critical',
    'classification': 'residual-critical-regression-still-present-at-fleet58',
    'oracle_evidence': [
      'packages/client/ui-conversation/src/client/apply.ts:286-296',
      'packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64',
      'packages/client/ui-conversation/src/client/stop-sequence.ts:38-52'
    ],
    'rust_evidence': [
      'rust/apps/dsh-gpui/src/main.rs:9603-9613 Escape only calls close_drawer_surface and stops propagation',
      'rust/apps/dsh-gpui/src/main.rs:10719-10743 close_drawer_surface closes terminal menu/settings/more/drawer only',
      'rust/apps/dsh-gpui/src/main.rs:20900-20907 root registrations contain configurable shortcut capture, this Escape handler, and pointer modality capture, with no fixed stop input or reset wiring',
      'static-checks.json check 1: main StopSequence/EscapeShortcut/cancel_active_session/stop_sequence_ms/observe_fixed_input refs are all empty',
      'binary-string-checks.json: contains_response_stop=false, contains_dsh_gpui_stop_trace=false, contains_double_escape_doc=false'
    ],
    'runtime_evidence': [
      'runtime-summary.json quick_escape_turn_end_reasons=' + json.dumps(quick_reasons) + ', quick_escape_assistant_interrupted=' + json.dumps(probe.get('quick_escape_assistant_interrupted')),
      'runtime-summary.json final_turn_end_reasons=' + json.dumps(final_reasons) + ', final_assistant_interrupted=' + json.dumps(probe.get('final_assistant_interrupted')),
      'session-analysis.json/session-events-excerpt.txt: turn/start, step/start, and request/header establish an active model turn; runtime-actions.jsonl streaming_visibility_probe transitions ' + stream_counts + ' dark glyph pixels before Escape; no cancellation end exists in the negative runtime'
    ] if completed else ['runtime not completed; see runtime-summary.json'],
    'reproduction': 'Launch the exact fresh dsh-gpui binary in an isolated home with the artifact-recorded NVIDIA NIM profile overlay, submit the long-output ESCAPETEST prompt, wait for turn/start plus step/start plus request/header and visibly streaming assistant integers, then press Escape twice within 500 ms. Oracle behavior consumes the first press and cancels on the same-target second press; candidate turn 1 remains without turn/end or interrupted assistant message. A subsequent expiry/rearm triple-press probe also leaves the turn active.'
  },
  {
    'id': 'D2',
    'title': 'The orphan Rust stop sequence remains uncompiled and its outer timing/reset/generation semantics do not match the oracle',
    'severity': 'high',
    'classification': 'residual-incomplete-dead-implementation-still-present-at-fleet58',
    'oracle_evidence': [
      'packages/client/ui-conversation/src/client/stop-sequence.ts:20-23,38-52',
      'packages/client/ui-conversation/src/client/stop-shortcut.ts:25-30,56-62',
      'packages/client/shortcuts/src/client/dom.ts:37-40,90-101',
      'packages/client/shortcuts/src/index.ts:9-12',
      'packages/client/shortcuts/src/client/index.ts:46-60,84-86'
    ],
    'rust_evidence': [
      'rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled',
      'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-85 captures interval.as_millis() once and passes Arc::new(|| {}) as release',
      'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-121 hardcodes StopTarget generation to 0 instead of the live binding identity',
      'no production adapter establishes/releases the oracle turn/session/pending-interaction watchers or invalidates on non-Escape input/pointer/focus/lifecycle changes'
    ],
    'positive_dead_code_parity': 'rust/crates/client/ui-conversation/src/units/u121c/stop.rs:83-127 uses an inclusive deadline, clears prior state before cancel/rearm, rereads its interval callback per press, and uses interval+1 expiry; this is dead code and does not cure the outer shortcut mismatches.',
    'reproduction': 'Exact-source inspection. Compile or wire u121c stop/shortcut as written and volatile Host stopSequenceMs changes would not be reread because EscapeShortcut freezes the constructor Duration; watcher release is a no-op; generation identity never changes because it is always zero. In the actual product the defect is broader because these files are not compiled or wired at all.'
  },
  {
    'id': 'D3',
    'title': 'Native GPUI fixed response.stop registration and Esc Esc shortcut reference remain absent',
    'severity': 'medium',
    'classification': 'residual-fleet45-R4-native-GPUI; standalone-web-catalog-partially-changed',
    'oracle_evidence': ['packages/client/ui-conversation/src/client/apply.ts:289-296'],
    'rust_evidence': [
      'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:395-406 defines fixed_stop_shortcut but exact git grep finds no production caller',
      'rust/apps/dsh-gpui/src/shortcuts.rs:249-267 registers only ui::fixed_commands(locale)',
      'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:28-52 contains only fixed.move/fixed.select/fixed.dismiss',
      'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:59-62 has a sort-only response.stop mention, not native registration metadata',
      'binary-string-checks.json contains_response_stop=false for the native dsh-gpui binary',
      'changed adjacent evidence: rust/crates/client/web/src/browser_app.rs:8864 adds a standalone-Web display row for response.stop/Esc Esc, but that row is not the native GPUI registry and does not install native cancellation behavior'
    ],
    'reproduction': 'Open the native shortcut reference or inspect the production native registry metadata: there is no registered response.stop fixed row with keys Esc Esc. Exact source and fresh native-binary string evidence agree.'
  },
  {
    'id': 'D4',
    'title': 'Cancellation failure is not surfaced in the oracle composer promptError toast slot',
    'severity': 'medium',
    'classification': 'residual-fleet45-R5',
    'oracle_evidence': [
      'packages/api/session-controller/src/client/sessions/session.ts:371-388',
      'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141'
    ],
    'rust_evidence': [
      'rust/crates/api/session-controller/src/units/u003/session.rs:609-632 records prompt_error for cancel failure in the lower Session layer',
      'rust/apps/dsh-gpui/src/main.rs has no prompt_error projection/reference',
      'rust/apps/dsh-gpui/src/main.rs:13584-13598 stop_composer writes cancellation failure text only to runtime.error',
      'rust/apps/dsh-gpui/src/main.rs:19114-19124 constructs InputBarFacts with toast: None'
    ],
    'reproduction': 'Force or simulate a cancellation failure in the native composer. The lower Session records prompt_error, but the GPUI shell cannot project it into the composer toast because InputBarFacts.toast is hardcoded to None and stop_composer diverts the error to runtime.error.'
  }
]
(ART / 'defects.json').write_text(json.dumps({'candidate_commit': COMMIT, 'defects': defects}, indent=2, sort_keys=True) + '\n')

fleet45 = {
  'R1': {
    'classification': 'stale-subsumed-by-regression',
    'note': 'Fleet45 reset/over-cancellation reproduction cannot occur because no native cancellation path exists at all; missing reset/watch invalidation is subsumed by D1/D2.'
  },
  'R2': {
    'classification': 'stale-subsumed-by-regression',
    'note': 'Fleet45 non-Conversation focus over-cancellation cannot occur because no native cancellation path exists; target containment machinery is absent with the path.'
  },
  'R3': {
    'classification': 'stale-subsumed-by-regression',
    'note': 'Fleet45 capture/menu arbitration over-cancellation cannot occur because no native cancellation path exists.'
  },
  'R6': {
    'classification': 'stale-subsumed-by-regression',
    'note': 'Fleet45 approval/question pending-interaction mismatch cannot be exercised because no native cancellation path exists.'
  },
  'R4': {
    'classification': 'residual-native-GPUI; partially-changed-standalone-web-catalog',
    'note': 'Native response.stop registration is still absent. The standalone Web shortcut catalog now displays response.stop/Esc Esc at browser_app.rs:8864, which is a partial adjacent metadata change but not a native fix.'
  },
  'R5': {
    'classification': 'residual',
    'note': 'prompt_error is still not projected into the native composer toast slot.'
  }
}
(ART / 'fleet45-overlap-classification.json').write_text(json.dumps({'candidate_commit': COMMIT, 'fleet45_overlap': fleet45}, indent=2, sort_keys=True) + '\n')

rows = []
def row(id, surface, status, evidence, **extra):
    rows.append({'id': id, 'surface': surface, 'status': status, 'evidence': evidence, **extra})

row('B1', 'binary freshness', 'pass' if binary.get('exact_commit_matches') else 'fail',
    'binary-verification.json: dsh and dsh-gpui sha256/size/mtime match build-manifest-copy.json for exact candidate ' + COMMIT + '; built_at ' + str(built_at))
row('B2', 'runtime serialization and cleanup', 'pass' if completed else ('blocked' if runtime_status.startswith('blocked') else 'fail'),
    'runtime-summary.json lock_acquired_at=' + str(runtime.get('lock_acquired_at')) + ', lock_release_utc=' + str(runtime.get('lock_release_utc')) + ', driver_exit_code=' + str(runtime.get('driver_exit_code')) + '; /tmp/dsh58-double-escape-cancel-residual removed after the run')
row('R1', 'active live-streaming probe precondition', 'pass' if completed and probe.get('prompt_started') and probe.get('request_header_events') and probe.get('streaming_visible') else ('blocked' if not completed else 'fail'),
    'session-analysis.json/runtime-actions.jsonl: turn_start=' + str((load('session-analysis.json', {}) or {}).get('turn_start')) + ', request/header events=' + str(probe.get('request_header_events')) + ', primary_inserted=' + str((load('session-analysis.json', {}) or {}).get('primary_inserted')) + ', streaming_visible=' + str(probe.get('streaming_visible')) + ', streaming_visible_pixels=' + json.dumps(probe.get('streaming_visible_pixels'), sort_keys=True))
row('R2', 'quick double-Escape within 500 ms cancels the active turn', 'pass' if quick_cancelled else ('blocked' if not completed else 'fail'),
    'presses ' + str(quick_interval) + ' ms apart before-to-before (' + str(quick_after_interval) + ' ms after-to-after); quick_escape_turn_end_reasons=' + json.dumps(quick_reasons) + ' and assistant_interrupted=' + json.dumps(probe.get('quick_escape_assistant_interrupted')),
    oracle_expected='second same-target independent Escape inside the inclusive interval calls the same cancellation path as the stop button', defect='D1', classification='residual')
row('R3', 'expiry/rearm generation timing: third press pairs with expired second press', 'pass' if expiry_cancelled else ('blocked' if not completed else 'fail'),
    'expiry probe timestamps=' + json.dumps(probe.get('expiry_probe_timestamps'), sort_keys=True) + '; expiry_probe_turn_end_reasons=' + json.dumps(expiry_reasons),
    oracle_expected='after the first interval expires, the next press is a fresh first press; a further press inside its newly read interval cancels', defect='D1/D2', classification='residual')
row('R4', 'pointer/non-Escape reset semantics', 'inconclusive',
    'no cancellation occurred, but this is uninformative because no native cancellation path exists at all; static inspection also finds no production reset wiring',
    oracle_expected='pointer input between presses invalidates the armed first Escape, so the pair does not cancel', defect='D1/D2', classification='stale-subsumed-by-regression')
row('S1', 'production GPUI shell installs a double-Escape cancellation path', 'fail',
    'static-checks.json check 1; main.rs:9603-9613,10719-10743,20900-20907; no StopSequence/EscapeShortcut/observe_fixed_input production references', defect='D1', classification='residual')
row('S2', 'u121c stop/shortcut implementation is compiled and wired', 'fail',
    'u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs exist but have no production caller', defect='D2', classification='residual')
row('S3', 'timing/reset/generation oracle parity', 'fail',
    'shortcut.rs:81-85 fixed interval plus empty release; shortcut.rs:116-121 generation: 0; oracle stop-shortcut.ts:25-30,56-62 uses volatile stopSequenceMs, binding object identity, and watcher release/establishment', defect='D2', classification='residual-incomplete-even-if-wired')
row('S4', 'native response.stop fixed shortcut metadata', 'fail',
    'apply.rs:395-406 dead definition; shortcuts.rs:249-267 registers only ui::fixed_commands; fixed.rs:28-52 only move/select/dismiss; native binary lacks response.stop. Adjacent standalone Web catalog row exists at browser_app.rs:8864 but does not fix native GPUI.', defect='D3', classification='residual-fleet45-R4-native')
row('S5', 'stop failure composer promptError toast', 'fail',
    'session.rs:609-632 records prompt_error; main.rs has no prompt_error reference, stop_composer writes runtime.error at 13584-13598, InputBarFacts toast None at 19124', defect='D4', classification='residual-fleet45-R5')
(ART / 'pass-fail-matrix.json').write_text(json.dumps({'candidate_commit': COMMIT, 'generated_at': utc(), 'rows': rows}, indent=2, sort_keys=True) + '\n')

summary = ('Fresh exact-candidate runtime and static validation confirm the critical regression first isolated in fleet55 and residual through fleet57 remains residual: production native GPUI has no wired double-Escape cancellation path. '
           if completed and cancellation_absent else
           'Exact-candidate static validation confirms the production native GPUI double-Escape cancellation path remains absent/unwired. ')
if completed and cancellation_absent:
    summary += 'Escape presses ' + str(quick_interval) + ' ms apart inside the oracle interval and an expiry/rearm triple-press probe left active turn 1 without turn/end or interruption. '
summary += 'The orphan u121c stop files remain uncompiled and still mismatch volatile timing, watcher release, and generation identity even if wired. Fleet45 R1/R2/R3/R6 remain stale/subsumed; R4 remains residual in native GPUI (with only a partial standalone-Web catalog change) and R5 remains residual.'

result = {
  'lane': 'double-escape-cancel-residual',
  'status': overall_status,
  'central_commit': COMMIT,
  'artifact_dir': str(ART),
  'binary_built_at': built_at,
  'defect_count': len(defects),
  'summary': summary,
  'runtime': {
    'status': runtime_status,
    'binary_verified_at': runtime.get('binary_verified_at'),
    'lock_acquired_at': runtime.get('lock_acquired_at'),
    'launch_utc': runtime.get('launch_utc'),
    'backend_ready_utc': runtime.get('backend_ready_utc'),
    'first_screenshot_utc': runtime.get('first_screenshot_utc'),
    'final_screenshot_utc': runtime.get('final_screenshot_utc'),
    'lock_release_utc': runtime.get('lock_release_utc'),
    'driver_exit_code': runtime.get('driver_exit_code'),
    'result': probe.get('runtime_result'),
    'caveat': probe.get('streaming caveat')
  },
  'defects_file': 'defects.json',
  'pass_fail_matrix': 'pass-fail-matrix.json',
  'fleet45_overlap': {k: v['classification'] for k, v in fleet45.items()},
  'artifacts': sorted(p.name for p in ART.iterdir() if p.is_file())
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')

if probe.get('streaming_visible'):
    stream_counts = '->'.join(str(row.get('count')) for row in stream_probes) or str((probe.get('streaming_visible_pixels') or {}).get('count'))
    streaming_proof = 'Visible assistant-stream glyph pixels were detected in the transcript before Escape (`streaming_visible_pixels` in `runtime-summary.json`); the post-submit visibility probe transitioned ' + stream_counts + ' in the assistant text column, giving direct first-token evidence in addition to the active turn/request events.'
else:
    streaming_proof = 'Durable partial assistant chunks are not written before completion/interruption in this session format, and the pixel probe did not independently confirm first-token visibility; cancellation eligibility still does not depend on first-token visibility.'

md = f'''# fleet58 lane `double-escape-cancel-residual`

Candidate: `{COMMIT}` (direct central `gpui-rust-rewrite` snapshot)  
Immediate prior baseline: fleet57 `{FLEET57}`  
Lane result: **{overall_status} — residual critical regression**  
Artifacts: `{ART}`

## Verdict

The critical regression first isolated in fleet55 and residual through fleet57 is still present at exact central `725e33f2`. The production native GPUI shell has no wired double-Escape cancellation path. Exact-source inspection{' and the fresh runtime probe agree' if completed and cancellation_absent else ' establishes this independent of runtime'}:

- `rust/apps/dsh-gpui/src/main.rs:9603-9613` handles Escape only by calling `close_drawer_surface` and stopping propagation.
- `rust/apps/dsh-gpui/src/main.rs:10719-10743` closes terminal menu/settings/more/drawer surfaces only; it never resolves a session/turn or calls cancellation.
- `rust/apps/dsh-gpui/src/main.rs:20900-20907` registers configurable shortcut capture, this Escape handler, and pointer modality capture, but no fixed stop input, fixed-input observer, stop sequence, cancellation adapter, or reset invalidation.
- `rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5` exports only `contracts`; adjacent `stop.rs` and `shortcut.rs` remain orphan/dead code.
- The focused fleet57-to-fleet58 diff (`fleet57-to-fleet58-relevant-diff.txt`) contains no changes in the u121c stop/shortcut files, fixed-stop registration files, shortcut configuration, or cancellation session unit. `main.rs` changed substantially for unrelated candidate work, but exact hunk comparison proves its Escape close/stop/root-key blocks are unchanged apart from line shifts; `browser_app.rs` also changed for unrelated Web work while its Escape/cancel hunk and display row are byte-identical apart from line shifts.

This is not a blind carryover. Post-fleet57 standalone-Web catalog changes were checked: `rust/crates/client/web/src/browser_app.rs:8864` still has a display row for `response.stop`/`Esc Esc` (shifted from fleet57 line 8639 to candidate line 8864 by unrelated Web edits), but that is not the native GPUI fixed-command registry and does not install native cancellation behavior. The pre-existing standalone-Web document-level implementation is unchanged in the Escape/cancel hunk and remains outside this lane's native executable probe; it is a simplified hardcoded 700 ms selected-session branch without the oracle generation/region/reset identity (`browser-escape-comparison.json`), so it is not evidence of a native fix and does not contradict the native evidence.

## Runtime evidence

Binary freshness:

- Manifest copy: `build-manifest-copy.json`
- Verification: `binary-verification.json`
- `dsh-gpui` sha256: `{((binary.get('dsh-gpui') or {}).get('sha256'))}` (sha256/size/mtime match manifest)
- `dsh` sha256: `{((binary.get('dsh') or {}).get('sha256'))}` (sha256/size/mtime match manifest)
- Binary built at: `{built_at}`
- Binary verified at: `{runtime.get('binary_verified_at')}`

Serialized runtime:

- Status: `{runtime_status}`
- Lock acquired: `{runtime.get('lock_acquired_at')}`
- Launch: `{runtime.get('launch_utc')}`
- Backend ready: `{runtime.get('backend_ready_utc')}`
- First screenshot: `{runtime.get('first_screenshot_utc')}`
- Final screenshot: `{runtime.get('final_screenshot_utc')}`
- Lock released: `{runtime.get('lock_release_utc')}`
- Driver exit: `{runtime.get('driver_exit_code')}`
- Isolated temp `/tmp/dsh58-double-escape-cancel-residual` is removed by the driver after the run.

Runtime harness note: the first exploratory launch of the unmodified central725e live-profile default reached `INVALID_RETRY_POLICY` (`retryPolicy: unknown key "initialDelayMs"`, provider `deepseek-official`) before streaming, so it was not used as lane evidence. Its small logs/screenshots are preserved with the `invalid-retry-run1-` prefix. The lane measurement above uses the artifact-recorded NVIDIA NIM overlay and reaches visible live streaming before Escape; the overlay only supplies provider/model routing and does not alter candidate cancellation code.

{runtime_conclusion}

Probe details from `runtime-actions.jsonl`, `session-analysis.json`, and `runtime-summary.json`:

1. Seeded the artifact-recorded NVIDIA NIM `llm-pi-ai`/`agent-default-model` overlay (no credential persisted) because central725e now composes the live profile model into desktop sessions; submitted `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ...`.
2. Before Escape, session events included `turn/start`, `step/start`, `request/header`, `user/message`, and the primary inbox splice. Turn 1 had no `turn/end`; this proves an active model turn/request. {streaming_proof}
3. Quick Escape presses were `{quick_interval}` ms apart before-to-before and `{quick_after_interval}` ms apart after-to-after, inside the default 500 ms oracle interval. Result: `quick_escape_turn_end_reasons={json.dumps(quick_reasons)}`, `quick_escape_assistant_interrupted={json.dumps(probe.get('quick_escape_assistant_interrupted'))}`.
4. Expiry/rearm generation probe timestamps: `{json.dumps(probe.get('expiry_probe_timestamps'), sort_keys=True)}`. Result: `expiry_probe_turn_end_reasons={json.dumps(expiry_reasons)}`.
5. Pointer-reset probe: Escape, pointer click inside composer, Escape. Result is inconclusive for reset correctness because cancellation is entirely absent; static evidence shows no reset wiring.
6. Final state: `final_turn_end_reasons={json.dumps(final_reasons)}`, `final_assistant_interrupted={json.dumps(probe.get('final_assistant_interrupted'))}`, total session events `{probe.get('final_total_events')}` when the process tree was killed.

Screenshots: `01-initial.png` through `06-final.png` when runtime completed. Pixel similarity is corroboration only; the decisive negative evidence is the session event stream.

## Static oracle comparison

TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-commit.txt`). Exact excerpts are in `oracle-excerpts.txt`; candidate excerpts are in `candidate-excerpts.txt`; machine-readable checks are in `static-checks.json`. `native-relevant-file-comparison.json` proves every non-main native Escape/stop/cancellation file is byte-identical to fleet57 and that the relevant Escape close/stop/root-key hunks in changed `main.rs` are byte-identical apart from line shifts; `browser-escape-comparison.json` proves the adjacent standalone-Web Escape branch and catalog row are byte-identical apart from line shifts.

Key oracle behavior:

- `packages/client/ui-conversation/src/client/apply.ts:286-288` installs `installStopShortcut` as a scoped effect.
- `packages/client/ui-conversation/src/client/apply.ts:289-296` registers fixed `response.stop` with keys `['Esc', 'Esc']`.
- `packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64` receives fixed input, rejects repeat/composition/defaultPrevented/modifiers/modal/terminal/non-Conversation/approval/iframe/xterm/inert targets, resolves the current binding and turn, consumes valid Escape input, passes the live binding object as generation identity, and establishes watchers whose invalidation resets the pending press.
- `packages/client/shortcuts/src/client/dom.ts:37-40,90-101` routes every post-local keydown to the fixed consumer and emits reset for composition, focus, pointerdown, modal mutation, capture timeout, and window blur.
- `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52` clears prior state, compares session/turn/generation/region identity, uses an inclusive deadline, rereads the configured interval for each first press, and schedules expiry at interval+1.
- `packages/client/shortcuts/src/index.ts:9-12` declares `stopSequenceMs` volatile with default 500; `packages/client/shortcuts/src/client/index.ts:84-86` reads current synced config.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388` stores stop failure in `promptError`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141` surfaces that failure in the composer toast.

Candidate mismatches:

1. **No native production path**: no `StopSequence`, `EscapeShortcut`, `observe_fixed_input`, `cancel_active_session`, or `stop_sequence_ms` reference in the production GPUI shell. Native binary negative corroboration: no `response.stop` or double-Escape implementation strings.
2. **Dead implementation**: u121c `stop.rs` and `shortcut.rs` are present but not exported/compiled.
3. **Even if wired, incomplete outer semantics**: `shortcut.rs:81-85` freezes `interval.as_millis()` at construction; `shortcut.rs:84` passes an empty release closure; `shortcut.rs:116-121` hardcodes `generation: 0`; no production adapter invalidates on non-Escape input, pointer, focus/blur/composition/modal/lifecycle changes. Positive narrow parity: `stop.rs:83-127` mechanically resembles sequence-local oracle timing, but it is dead code and the outer shortcut negates important parts.
4. **Native `response.stop` metadata absent**: `apply.rs:395-406` is dead; production registration at `shortcuts.rs:249-267` loops only `ui::fixed_commands`; `fixed.rs:28-52` has only move/select/dismiss. `u142c/mod.rs:59-62` is ordering logic only. The standalone-Web catalog row is adjacent partial change, not a native fix.
5. **Failure surface absent**: lower `session.rs:609-632` records `prompt_error`, but `main.rs` has no `prompt_error` reference, hardcodes `InputBarFacts.toast` to `None` at `main.rs:19124`, and `stop_composer` writes cancellation failure only to `runtime.error` at `main.rs:13584-13598`.

## Defects and overlap classification

Defect count: **{len(defects)}**. See `defects.json` for full reproduction evidence.

- D1 residual critical: production native double-Escape cancellation absent/unwired.
- D2 residual high: orphan implementation remains uncompiled and outer timing/reset/generation semantics mismatch oracle even if wired.
- D3 residual fleet45 R4 in native GPUI: fixed `response.stop` registration/reference absent; standalone-Web catalog changed only partially/adjacently.
- D4 residual fleet45 R5: cancellation failure not surfaced in composer promptError toast slot.

Fleet45 overlap:

- R1/R2/R3/R6: **stale-subsumed-by-regression** — their over-cancellation/reset/eligibility reproductions cannot occur because no cancellation path exists; the missing semantics are subsumed by D1/D2.
- R4: **residual in native GPUI**, with a partial standalone-Web catalog change noted.
- R5: **residual**.

## Exact commands run

Also recorded in `commands.log`.

```sh
mkdir -p {ART}
cat /Users/devin/dsh-fleet58-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui
stat -f '%N %m %Sm %z' /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui grep -nE 'StopSequence|EscapeShortcut|stop_sequence|cancel_active_session|observe_fixed_input|observeFixedInput|response\\.stop|prompt_error|fixed_stop|close_drawer_surface|stopSequenceMs' {COMMIT} -- rust/apps rust/crates/client rust/crates/api
python3 static_validate.py
python3 run-runtime.py    # NVIDIA_NIM_API_KEY/NVIDIA_API_KEY bound as secrets in the process environment; no secret written to artifacts
python3 analyze_runtime.py
python3 write_reports.py
```

No product source was edited, no branch was switched, no commit/push/PR occurred, and no binaries or large runtime state were copied into artifacts.
'''
(ART / 'evidence.md').write_text(md)
result['artifacts'] = sorted(p.name for p in ART.iterdir() if p.is_file())
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
print(json.dumps({'status': overall_status, 'defect_count': len(defects), 'runtime_status': runtime_status}, sort_keys=True))
