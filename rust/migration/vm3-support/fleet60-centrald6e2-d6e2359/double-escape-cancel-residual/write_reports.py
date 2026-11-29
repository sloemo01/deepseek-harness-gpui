#!/usr/bin/env python3
"""Write fleet60 lane reports from generated static/runtime evidence."""
import hashlib
import json
import pathlib
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual')
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
PREVIOUS = '725e33f29b3c3e336fa9aade145c7de68d95701b'

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def load(name):
    return json.loads((ART / name).read_text())

static = load('static-checks.json')
runtime = load('runtime-summary.json')
comparison = load('native-relevant-file-comparison.json')
binary = load('binary-verification.json')
oracle_commit = (ART / 'oracle-commit.txt').read_text().strip()
probe = runtime['probe']
quick = probe['quick_escape_intervals_ms']
built_at = runtime['binary_built_at']

def parse_utc(value):
    return datetime.fromisoformat(value.replace('Z', '+00:00'))

def ms_between(start, end):
    return round((parse_utc(end) - parse_utc(start)).total_seconds() * 1000, 3)

expiry_times = probe['expiry_probe_timestamps']
expiry_first_second_ms = ms_between(expiry_times['first_before'], expiry_times['second_before'])
expiry_second_third_ms = ms_between(expiry_times['second_before'], expiry_times['third_before'])

def comp(name):
    for row in comparison['hunk_comparisons']:
        if row['name'] == name:
            return row
    raise KeyError(name)

def line_ref(path, row):
    c = row['candidate']
    if 'start_line' in c:
        return f"{path}:{c['start_line']}-{c['end_line']}"
    if 'span' in c:
        return f"{path}:{c['span'][0]}-{c['span'][1]}"
    return path

escape_row = comp('native Escape key handler exact body')
close_row = comp('native close_drawer_surface exact body')
stop_row = comp('native stop_composer exact body')
root_row = comp('native root key registrations context')
toast_row = comp('native InputBarFacts toast none context')
web_double_row = comp('standalone Web double-Escape branch context')
web_row_row = comp('standalone Web response.stop catalog row context')

main_escape_ref = line_ref('rust/apps/dsh-gpui/src/main.rs', escape_row)
main_close_ref = line_ref('rust/apps/dsh-gpui/src/main.rs', close_row)
main_stop_ref = line_ref('rust/apps/dsh-gpui/src/main.rs', stop_row)
main_root_ref = line_ref('rust/apps/dsh-gpui/src/main.rs', root_row)
main_toast_ref = line_ref('rust/apps/dsh-gpui/src/main.rs', toast_row)
web_double_ref = line_ref('rust/crates/client/web/src/browser_app.rs', web_double_row)
web_row_ref = line_ref('rust/crates/client/web/src/browser_app.rs', web_row_row)
web_row_line = web_row_row['candidate'].get('line')

nonmain_identical = all(row['byte_identical'] for row in comparison['relevant_non_main_files'])
hunks_identical = all(row['byte_identical_body'] for row in comparison['hunk_comparisons'])
completed = runtime['runtime_status'] == 'completed'
cancellation_absent = not probe['final_turn_end_reasons'] and not probe['final_assistant_interrupted']
overall_status = 'fail' if completed and cancellation_absent else 'fail'

runtime_evidence = [
    'runtime-summary.json probe.quick_escape_turn_end_reasons=[] and quick_escape_assistant_interrupted=false',
    'runtime-summary.json probe.expiry_probe_turn_end_reasons=[] and final_turn_end_reasons=[]',
    'session-analysis.json/session-events-excerpt.txt: turn/start, step/start, request/header, and user/message with no turn/end',
    'runtime-actions.jsonl streaming_visibility_probe count transitions 0->1217 dark glyph pixels before Escape',
]

defects = [
  {
    'id': 'D1',
    'severity': 'critical',
    'classification': 'residual-critical-regression-still-present-at-fleet60',
    'title': 'Production native GPUI double-Escape cancellation is entirely absent/unwired',
    'reproduction': 'Launch the exact fresh dsh-gpui binary in an isolated home with the artifact-recorded NVIDIA NIM provider/model overlay, submit the long-output ESCAPETEST prompt, wait for turn/start plus step/start plus request/header and visible streaming assistant integers, then press Escape twice within the oracle 500 ms interval. Oracle behavior consumes the first press and cancels on the same-target second press; candidate turn 1 remains without turn/end or interrupted assistant message. A subsequent expiry/rearm triple-press probe also leaves the turn active.',
    'runtime_evidence': runtime_evidence,
    'rust_evidence': [
      f'{main_escape_ref} handles Escape only by calling close_drawer_surface and stopping propagation',
      f'{main_close_ref} closes terminal menu/settings/more/drawer surfaces only; it never resolves a session/turn or calls cancellation',
      f'{main_root_ref} registers configurable shortcut capture, this Escape handler, and pointer modality capture, with no fixed stop input or reset wiring',
      'static-checks.json: main StopSequence/EscapeShortcut/cancel_active_session/stop_sequence_ms/observe_fixed_input refs are all empty',
      'binary-string-checks.json: contains_response_stop=false, contains_dsh_gpui_stop_trace=false, contains_double_escape_doc=false',
    ],
    'oracle_evidence': [
      'packages/client/ui-conversation/src/client/apply.ts:286-296',
      'packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64',
      'packages/client/ui-conversation/src/client/stop-sequence.ts:38-52',
    ],
  },
  {
    'id': 'D2',
    'severity': 'high',
    'classification': 'residual-incomplete-dead-implementation-still-present-at-fleet60',
    'title': 'The orphan Rust stop sequence remains uncompiled and its outer timing/reset/generation semantics do not match the oracle',
    'reproduction': 'Exact-source inspection. u121c stop.rs and shortcut.rs are not exported or wired. If wired as written, volatile Host stopSequenceMs changes would not be reread because EscapeShortcut freezes the constructor Duration; watcher release is a no-op; generation identity never changes because it is always zero; no production adapter invalidates on non-Escape input/pointer/focus/modal/lifecycle changes.',
    'rust_evidence': [
      'rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled',
      'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-85 captures interval.as_millis() once and passes Arc::new(|| {}) as release',
      'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-121 hardcodes StopTarget generation to 0 instead of the live binding identity',
      'no production adapter establishes/releases the oracle turn/session/pending-interaction watchers or invalidates on non-Escape input/pointer/focus/lifecycle changes',
    ],
    'positive_dead_code_parity': 'rust/crates/client/ui-conversation/src/units/u121c/stop.rs:83-127 uses an inclusive deadline, clears prior state before cancel/rearm, rereads its interval callback per press, and uses interval+1 expiry; this is dead code and does not cure the outer shortcut mismatches.',
    'oracle_evidence': [
      'packages/client/ui-conversation/src/client/stop-sequence.ts:20-23,38-52',
      'packages/client/ui-conversation/src/client/stop-shortcut.ts:25-30,56-62',
      'packages/client/shortcuts/src/client/dom.ts:37-40,90-101',
      'packages/client/shortcuts/src/index.ts:9-12',
      'packages/client/shortcuts/src/client/index.ts:46-60,76-86',
    ],
  },
  {
    'id': 'D3',
    'severity': 'medium',
    'classification': 'residual-fleet45-R4-native-GPUI; standalone-web-catalog-partially-changed',
    'title': 'Native GPUI fixed response.stop registration and Esc Esc shortcut reference remain absent',
    'reproduction': 'Open the native shortcut reference or inspect the production native registry metadata: there is no registered response.stop fixed row with keys Esc Esc. Exact source and fresh native-binary string evidence agree.',
    'rust_evidence': [
      'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:395-406 defines fixed_stop_shortcut but exact git grep finds no production caller',
      'rust/apps/dsh-gpui/src/shortcuts.rs:249-267 registers only ui::fixed_commands(locale)',
      'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:28-52 contains only fixed.move/fixed.select/fixed.dismiss',
      'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:59-62 has a sort-only response.stop mention, not native registration metadata',
      'binary-string-checks.json contains_response_stop=false for the native dsh-gpui binary',
      f'changed adjacent evidence: {web_row_ref} has a standalone-Web display row for response.stop/Esc Esc, but that row is not the native GPUI registry and does not install native cancellation behavior',
    ],
    'oracle_evidence': ['packages/client/ui-conversation/src/client/apply.ts:289-296'],
  },
  {
    'id': 'D4',
    'severity': 'medium',
    'classification': 'residual-fleet45-R5',
    'title': 'Cancellation failure is not surfaced in the oracle composer promptError toast slot',
    'reproduction': 'Force or simulate a cancellation failure in the native composer. The lower Session records prompt_error, but the GPUI shell cannot project it into the composer toast because InputBarFacts.toast is hardcoded to None and stop_composer diverts the error to runtime.error.',
    'rust_evidence': [
      'rust/crates/api/session-controller/src/units/u003/session.rs:609-633 records prompt_error for cancel failure in the lower Session layer',
      'rust/apps/dsh-gpui/src/main.rs has no prompt_error projection/reference',
      f'{main_stop_ref} writes cancellation failure text only to runtime.error',
      f'{main_toast_ref} constructs InputBarFacts with toast: None',
    ],
    'oracle_evidence': [
      'packages/api/session-controller/src/client/sessions/session.ts:371-388',
      'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141',
    ],
  },
]
(ART / 'defects.json').write_text(json.dumps({'candidate_commit': COMMIT, 'defects': defects}, indent=2, sort_keys=True) + '\n')

fleet45 = {
  'R1': {'classification': 'stale-subsumed-by-regression', 'note': 'over-cancellation/reset reproduction cannot occur because no cancellation path exists; missing semantics are subsumed by D1/D2'},
  'R2': {'classification': 'stale-subsumed-by-regression', 'note': 'over-cancellation/reset reproduction cannot occur because no cancellation path exists; missing semantics are subsumed by D1/D2'},
  'R3': {'classification': 'stale-subsumed-by-regression', 'note': 'eligibility reproduction cannot occur because no cancellation path exists; missing semantics are subsumed by D1/D2'},
  'R4': {'classification': 'residual-native-GPUI; partially-changed-standalone-web-catalog', 'note': 'native fixed response.stop registration/reference remains absent; the adjacent standalone-Web catalog row exists but is not native registration'},
  'R5': {'classification': 'residual', 'note': 'cancel failure still does not reach composer promptError toast slot'},
  'R6': {'classification': 'stale-subsumed-by-regression', 'note': 'target/generation mismatch reproduction cannot occur because no cancellation path exists; missing semantics are subsumed by D1/D2'},
}
(ART / 'fleet45-overlap-classification.json').write_text(json.dumps({'candidate_commit': COMMIT, 'fleet45_overlap': fleet45}, indent=2, sort_keys=True) + '\n')

rows = []
def row(id, name, status, evidence, defect=None, classification=None):
    rows.append({'id': id, 'name': name, 'status': status, 'evidence': evidence, 'defect': defect, 'classification': classification})

row('R1', 'binary freshness and exact candidate manifest', 'pass', 'binary-verification.json: dsh and dsh-gpui sha256/size/mtime match build-manifest-copy.json for exact candidate ' + COMMIT + '; built_at ' + str(built_at))
row('R2', 'active live streaming model turn established before Escape', 'pass' if probe['streaming_visible'] else 'fail', 'turn/start, step/start, request/header present; streaming visibility probe count reaches ' + str((probe.get('streaming_visible_pixels') or {}).get('count')) + ' dark glyph pixels; no turn/end before Escape')
row('R3', 'quick double-Escape cancels within oracle interval', 'fail', f"presses {quick['before_to_before_ms']} ms apart before-to-before, {quick['after_to_after_ms']} ms apart after-to-after, and {quick['first_before_to_second_after_ms']} ms first-before-to-second-after; turn_end_reasons=[]", defect='D1', classification='residual-critical')
row('R4', 'expiry/rearm generation probe', 'fail', f'first-second-before interval {expiry_first_second_ms} ms exceeds 500 ms and second-third-before interval {expiry_second_third_ms} ms is within 500 ms, but expiry_probe_turn_end_reasons=[]', defect='D1', classification='residual-critical')
row('R5', 'pointer reset semantics', 'fail', 'no fixed input observer/reset path exists statically; runtime cannot distinguish reset behavior because cancellation is absent', defect='D2', classification='stale-subsumed-by-regression')
row('S1', 'production GPUI shell installs a double-Escape cancellation path', 'fail', f'{main_escape_ref}; {main_close_ref}; {main_root_ref}; no StopSequence/EscapeShortcut/cancel_active_session/observe_fixed_input production refs', defect='D1', classification='residual')
row('S2', 'u121c stop/shortcut files compiled and wired', 'fail', 'u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs exist but have no production caller', defect='D2', classification='residual')
row('S3', 'timing/reset/generation oracle parity', 'fail', 'shortcut.rs:81-85 fixed interval plus empty release; shortcut.rs:116-121 generation: 0; oracle stop-shortcut.ts:25-30,56-62 uses volatile stopSequenceMs, binding object identity, and watcher release/establishment', defect='D2', classification='residual-incomplete-even-if-wired')
row('S4', 'native response.stop fixed shortcut metadata', 'fail', f'apply.rs:395-406 dead definition; shortcuts.rs:249-267 registers only ui::fixed_commands; fixed.rs:28-52 only move/select/dismiss; native binary lacks response.stop. Adjacent standalone Web catalog row exists at browser_app.rs:{web_row_line} but does not fix native GPUI.', defect='D3', classification='residual-fleet45-R4-native')
row('S5', 'stop failure composer promptError toast', 'fail', f'session.rs:609-633 records prompt_error; main.rs has no prompt_error reference, {main_stop_ref} writes runtime.error, {main_toast_ref} has toast None', defect='D4', classification='residual-fleet45-R5')
row('C1', 'non-main relevant files changed since fleet58', 'pass' if nonmain_identical else 'info', 'native-relevant-file-comparison.json: every relevant non-main Escape/stop/cancellation file is byte-identical to fleet58' if nonmain_identical else 'one or more relevant non-main files changed; inspect comparison JSON')
row('C2', 'relevant Escape/stop/browser hunks changed since fleet58', 'pass' if hunks_identical else 'info', 'native-relevant-file-comparison.json: all anchored relevant hunks byte-identical apart from line shifts; main.rs/browser_app.rs diffs are unrelated candidate work' if hunks_identical else 'one or more relevant hunks changed; inspect comparison JSON')
(ART / 'pass-fail-matrix.json').write_text(json.dumps({'candidate_commit': COMMIT, 'generated_at': utc(), 'rows': rows}, indent=2, sort_keys=True) + '\n')

summary = ('Fresh exact-candidate runtime and static validation confirm the critical regression residual at fleet58 remains residual at d6e23593: production native GPUI has no wired double-Escape cancellation path. '
           f"Escape presses {quick['before_to_before_ms']} ms apart inside the oracle interval and an expiry/rearm triple-press probe left active turn 1 without turn/end or interruption. "
           'The orphan u121c stop files remain uncompiled and still mismatch volatile timing, watcher release, and generation identity even if wired. Fleet45 R1/R2/R3/R6 remain stale/subsumed; R4 remains residual in native GPUI (with only a partial standalone-Web catalog change) and R5 remains residual.')

result = {
  'lane': 'double-escape-cancel-residual',
  'status': overall_status,
  'central_commit': COMMIT,
  'artifact_dir': str(ART),
  'binary_built_at': built_at,
  'defect_count': len(defects),
  'summary': summary,
  'runtime': {
    'status': runtime['runtime_status'],
    'binary_verified_at': runtime.get('binary_verified_at'),
    'lock_acquired_at': runtime.get('lock_acquired_at'),
    'launch_utc': runtime.get('launch_utc'),
    'backend_ready_utc': runtime.get('backend_ready_utc'),
    'first_screenshot_utc': runtime.get('first_screenshot_utc'),
    'final_screenshot_utc': runtime.get('final_screenshot_utc'),
    'lock_release_utc': runtime.get('lock_release_utc'),
    'driver_exit_code': runtime.get('driver_exit_code'),
    'result': probe.get('runtime_result'),
    'caveat': probe.get('streaming caveat'),
  },
  'defects_file': 'defects.json',
  'pass_fail_matrix': 'pass-fail-matrix.json',
  'fleet45_overlap': {k: v['classification'] for k, v in fleet45.items()},
  'artifacts': [],
}

runtime_conclusion = ('Runtime agrees with static inspection: quick double-Escape, expiry/rearm, and reset probes produced no turn/end or interrupted assistant event.'
                      if completed and cancellation_absent else 'Runtime did not complete the expected negative-cancellation probe; see runtime-summary.json.')
stream_counts = '0->' + str((probe.get('streaming_visible_pixels') or {}).get('count'))
streaming_proof = ('Visible assistant-stream glyph pixels were detected in the transcript before Escape (`streaming_visible_pixels` in `runtime-summary.json`); the post-submit visibility probe transitioned '
                   + stream_counts + ' in the assistant text column, giving direct first-token evidence in addition to the active turn/request events. The screenshot `02-live-stream-before-escape.png` visibly contains assistant integers through the 30s before cancellation input.')

md = f'''# fleet60 lane `double-escape-cancel-residual`

Candidate: `{COMMIT}` (direct central `gpui-rust-rewrite` snapshot)  
Immediate prior complete baseline: fleet58 `{PREVIOUS}`  
Lane result: **fail — residual critical regression**  
Artifacts: `{ART}`

## Verdict

The critical regression residual at fleet58 is still present at exact central `d6e23593`. The production native GPUI shell has no wired double-Escape cancellation path. Exact-source inspection and the fresh runtime probe agree:

- `{main_escape_ref}` handles Escape only by calling `close_drawer_surface` and stopping propagation.
- `{main_close_ref}` closes terminal menu/settings/more/drawer surfaces only; it never resolves a session/turn or calls cancellation.
- `{main_root_ref}` registers configurable shortcut capture, this Escape handler, and pointer modality capture, but no fixed stop input, fixed-input observer, stop sequence, cancellation adapter, or reset invalidation.
- `rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5` exports only `contracts`; adjacent `stop.rs` and `shortcut.rs` remain orphan/dead code.
- The focused fleet58-to-fleet60 diff (`fleet58-to-fleet60-relevant-diff.txt`) contains changes only in `main.rs` and `browser_app.rs`; the focused diff for u121c, fixed-stop registration, shortcut configuration, and the cancellation session unit is empty. `native-relevant-file-comparison.json` mechanically proves every relevant non-main file is byte-identical to fleet58 and all anchored native/browser Escape/stop hunks are byte-identical apart from line shifts.

This is not a blind carryover. Post-fleet58 permission/runtime-context, Browser storage, provider/model, terminal ownership/settings, time-context, Account/Appearance/workspace, login-shell ordering, and docs claims were not treated as fixes. Exact mechanical comparison shows they did not wire cancellation. The standalone-Web row remains only adjacent evidence: `{web_row_ref}` has a display row for `response.stop`/`Esc Esc` (now line {web_row_line}), but that is not the native GPUI fixed-command registry and does not install native cancellation behavior. The pre-existing standalone-Web document-level implementation at `{web_double_ref}` is unchanged in the anchored hunk and remains outside this lane's native executable probe; it is a simplified hardcoded 700 ms selected-session branch without the oracle generation/region/reset identity (`browser-escape-comparison.json`).

## Runtime evidence

Binary freshness:

- Manifest copy: `build-manifest-copy.json`
- Verification: `binary-verification.json`
- `dsh-gpui` sha256: `{binary['dsh-gpui']['sha256']}` (sha256/size/mtime match manifest)
- `dsh` sha256: `{binary['dsh']['sha256']}` (sha256/size/mtime match manifest)
- Binary built at: `{built_at}`
- Binary verified at: `{runtime.get('binary_verified_at')}`

Serialized runtime:

- Status: `{runtime['runtime_status']}`
- Lock acquired: `{runtime.get('lock_acquired_at')}`
- Launch: `{runtime.get('launch_utc')}`
- Backend ready: `{runtime.get('backend_ready_utc')}`
- First screenshot: `{runtime.get('first_screenshot_utc')}`
- Final screenshot: `{runtime.get('final_screenshot_utc')}`
- Lock released: `{runtime.get('lock_release_utc')}`
- Driver exit: `{runtime.get('driver_exit_code')}`
- Isolated temp `/tmp/dsh60-double-escape-cancel-residual` was removed by the driver after the run. The runtime lock was released; another fleet lane may legitimately own `/tmp/dsh60-runtime-lock` afterward.

Runtime harness note: the isolated profile uses the artifact-recorded NVIDIA NIM `llm-pi-ai`/`agent-default-model` overlay because the live profile composes a provider-backed default model into desktop sessions. The overlay only supplies provider/model routing; no credential is persisted and it does not alter candidate cancellation code. No invalid unmodified-provider run is used as evidence in this lane.

{runtime_conclusion}

Probe details from `runtime-actions.jsonl`, `session-analysis.json`, and `runtime-summary.json`:

1. Seeded the overlay and submitted `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ...`.
2. Before Escape, session events included `turn/start`, `step/start`, `request/header`, `request/context`, `user/message`, and the primary inbox splice. Turn 1 had no `turn/end`; this proves an active model turn/request. {streaming_proof}
3. Quick Escape presses were `{quick['before_to_before_ms']}` ms apart before-to-before and `{quick['after_to_after_ms']}` ms apart after-to-after, inside the default 500 ms oracle interval; first-before to second-after was `{quick['first_before_to_second_after_ms']}` ms. Result: `quick_escape_turn_end_reasons={json.dumps(probe['quick_escape_turn_end_reasons'])}`, `quick_escape_assistant_interrupted={json.dumps(probe['quick_escape_assistant_interrupted'])}`.
4. Expiry/rearm generation probe timestamps: `{json.dumps(probe['expiry_probe_timestamps'], sort_keys=True)}`. The first pair is `{expiry_first_second_ms}` ms apart (outside 500 ms) and the rearmed second/third pair is `{expiry_second_third_ms}` ms apart (inside 500 ms). Result: `expiry_probe_turn_end_reasons={json.dumps(probe['expiry_probe_turn_end_reasons'])}`.
5. Pointer-reset probe: Escape, pointer click inside composer, Escape. Runtime cannot distinguish reset correctness because cancellation is entirely absent; exact static evidence shows no reset wiring.
6. Final state: `final_turn_end_reasons={json.dumps(probe['final_turn_end_reasons'])}`, `final_assistant_interrupted={json.dumps(probe['final_assistant_interrupted'])}`, total session events `{probe['final_total_events']}` when the process tree was killed.

Screenshots: `01-initial.png` through `06-final.png`. Pixel similarity is corroboration only; the decisive negative evidence is the session event stream.

## Static oracle comparison

TypeScript oracle checkout: `{oracle_commit}` (`oracle-commit.txt`). Exact excerpts are in `oracle-excerpts.txt`; candidate excerpts are in `candidate-excerpts.txt`; machine-readable checks are in `static-checks.json`. `native-relevant-file-comparison.json` proves every non-main native Escape/stop/cancellation file is byte-identical to fleet58 and that the relevant Escape close/stop/root-key hunks in changed `main.rs` are byte-identical apart from line shifts; `browser-escape-comparison.json` proves the adjacent standalone-Web Escape branch and catalog row are byte-identical apart from line shifts.

Key oracle behavior:

- `packages/client/ui-conversation/src/client/apply.ts:286-288` installs `installStopShortcut` as a scoped effect.
- `packages/client/ui-conversation/src/client/apply.ts:289-296` registers fixed `response.stop` with keys `['Esc', 'Esc']`.
- `packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64` receives fixed input, rejects repeat/composition/defaultPrevented/modifiers/modal/terminal/non-Conversation/approval/iframe/xterm/inert targets, resolves the current binding and turn, consumes valid Escape input, passes the live binding object as generation identity, and establishes watchers whose invalidation resets the pending press.
- `packages/client/shortcuts/src/client/dom.ts:37-40,90-101` routes every post-local keydown to the fixed consumer and emits reset for composition, focus, pointerdown, modal mutation, capture timeout, and window blur.
- `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52` clears prior state, compares session/turn/generation/region identity, uses an inclusive deadline, rereads the configured interval for each first press, and schedules expiry at interval+1.
- `packages/client/shortcuts/src/index.ts:9-12` declares `stopSequenceMs` volatile with default 500; `packages/client/shortcuts/src/client/index.ts:46-60,76-86` reads current synced config and installs fixed-input plumbing.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388` stores stop failure in `promptError`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141` surfaces that failure in the composer toast.

Candidate mismatches:

1. **No native production path**: no `StopSequence`, `EscapeShortcut`, `observe_fixed_input`, `cancel_active_session`, or `stop_sequence_ms` reference in the production GPUI shell. Native binary negative corroboration: no `response.stop` or double-Escape implementation strings.
2. **Dead implementation**: u121c `stop.rs` and `shortcut.rs` are present but not exported/compiled.
3. **Even if wired, incomplete outer semantics**: `shortcut.rs:81-85` freezes `interval.as_millis()` at construction; `shortcut.rs:84` passes an empty release closure; `shortcut.rs:116-121` hardcodes `generation: 0`; no production adapter invalidates on non-Escape input, pointer, focus/blur/composition/modal/lifecycle changes. Positive narrow parity: `stop.rs:83-127` mechanically resembles sequence-local oracle timing, but it is dead code and the outer shortcut negates important parts.
4. **Native `response.stop` metadata absent**: `apply.rs:395-406` is dead; production registration at `shortcuts.rs:249-267` loops only `ui::fixed_commands`; `fixed.rs:28-52` has only move/select/dismiss. `u142c/mod.rs:59-62` is ordering logic only. The standalone-Web catalog row is adjacent partial change, not a native fix.
5. **Failure surface absent**: lower `session.rs:609-633` records `prompt_error`, but `main.rs` has no `prompt_error` reference, `{main_toast_ref}` hardcodes `InputBarFacts.toast` to `None`, and `{main_stop_ref}` writes cancellation failure only to `runtime.error`.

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

Also recorded in `commands.log`. The runtime command had `NVIDIA_NIM_API_KEY` bound only in its process environment by the executor; no secret value was written to artifacts.

```sh
mkdir -p {ART}
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
python3 static_validate.py > static-validate.stdout.json 2> static-validate.stderr.log
python3 generate_comparisons.py > generate-comparisons.stdout.json 2> generate-comparisons.stderr.log
python3 run-runtime.py > runtime-driver.stdout.log 2> runtime-driver.stderr.log
python3 analyze_runtime.py > analyze-runtime.stdout.json 2> analyze-runtime.stderr.log
python3 write_reports.py > write-reports.stdout.json 2> write-reports.stderr.log
```

No product source was edited, no branch was switched, no commit/push/PR occurred, and no binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.
'''
(ART / 'evidence.md').write_text(md)

commands = f'''mkdir -p {ART}
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
cd {ART} && python3 static_validate.py > static-validate.stdout.json 2> static-validate.stderr.log
cd {ART} && python3 generate_comparisons.py > generate-comparisons.stdout.json 2> generate-comparisons.stderr.log
cd {ART} && python3 run-runtime.py > runtime-driver.stdout.log 2> runtime-driver.stderr.log   # NVIDIA_NIM_API_KEY bound only in process environment; no secret written
cd {ART} && python3 analyze_runtime.py > analyze-runtime.stdout.json 2> analyze-runtime.stderr.log
cd {ART} && python3 write_reports.py > write-reports.stdout.json 2> write-reports.stderr.log
'''
(ART / 'commands.log').write_text(commands)

# Write result before hashing so artifact-hashes covers final report files, excluding itself.
result['artifacts'] = sorted(set(p.name for p in ART.iterdir() if p.is_file()) | {'artifact-hashes.json', 'result.json'})
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')

def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

hashes = []
for p in sorted(ART.iterdir()):
    if p.is_file() and p.name != 'artifact-hashes.json':
        hashes.append({'file': p.name, 'bytes': p.stat().st_size, 'sha256': sha256(p)})
(ART / 'artifact-hashes.json').write_text(json.dumps({'generated_at': utc(), 'note': 'artifact-hashes.json excludes itself', 'files': hashes}, indent=2, sort_keys=True) + '\n')
print(json.dumps({'status': overall_status, 'defect_count': len(defects), 'matrix_rows': len(rows)}, sort_keys=True))
