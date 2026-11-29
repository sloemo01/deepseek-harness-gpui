# fleet58 lane `double-escape-cancel-residual`

Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite` snapshot)  
Immediate prior baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`  
Lane result: **fail — residual critical regression**  
Artifacts: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/double-escape-cancel-residual`

## Verdict

The critical regression first isolated in fleet55 and residual through fleet57 is still present at exact central `725e33f2`. The production native GPUI shell has no wired double-Escape cancellation path. Exact-source inspection and the fresh runtime probe agree:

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
- `dsh-gpui` sha256: `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda` (sha256/size/mtime match manifest)
- `dsh` sha256: `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd` (sha256/size/mtime match manifest)
- Binary built at: `2026-11-29T14:26:27.184922+00:00`
- Binary verified at: `2026-11-29T14:40:58.942658Z`

Serialized runtime:

- Status: `completed`
- Lock acquired: `2026-11-29T14:42:39.376391Z`
- Launch: `2026-11-29T14:42:39.377128Z`
- Backend ready: `2026-11-29T14:42:55.022597Z`
- First screenshot: `2026-11-29T14:42:58.577694Z`
- Final screenshot: `2026-11-29T14:43:09.426957Z`
- Lock released: `2026-11-29T14:43:10.666608Z`
- Driver exit: `0`
- Isolated temp `/tmp/dsh58-double-escape-cancel-residual` is removed by the driver after the run.

Runtime harness note: the first exploratory launch of the unmodified central725e live-profile default reached `INVALID_RETRY_POLICY` (`retryPolicy: unknown key "initialDelayMs"`, provider `deepseek-official`) before streaming, so it was not used as lane evidence. Its small logs/screenshots are preserved with the `invalid-retry-run1-` prefix. The lane measurement above uses the artifact-recorded NVIDIA NIM overlay and reaches visible live streaming before Escape; the overlay only supplies provider/model routing and does not alter candidate cancellation code.

Runtime agrees with static inspection: quick double-Escape, expiry/rearm, and reset probes produced no turn/end or interrupted assistant event.

Probe details from `runtime-actions.jsonl`, `session-analysis.json`, and `runtime-summary.json`:

1. Seeded the artifact-recorded NVIDIA NIM `llm-pi-ai`/`agent-default-model` overlay (no credential persisted) because central725e now composes the live profile model into desktop sessions; submitted `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ...`.
2. Before Escape, session events included `turn/start`, `step/start`, `request/header`, `user/message`, and the primary inbox splice. Turn 1 had no `turn/end`; this proves an active model turn/request. Visible assistant-stream glyph pixels were detected in the transcript before Escape (`streaming_visible_pixels` in `runtime-summary.json`); the post-submit visibility probe transitioned 0->1102 in the assistant text column, giving direct first-token evidence in addition to the active turn/request events.
3. Quick Escape presses were `234.632` ms apart before-to-before and `241.301` ms apart after-to-after, inside the default 500 ms oracle interval. Result: `quick_escape_turn_end_reasons=[]`, `quick_escape_assistant_interrupted=false`.
4. Expiry/rearm generation probe timestamps: `{"first_before": "2026-11-29T14:43:03.031803Z", "second_before": "2026-11-29T14:43:03.843373Z", "third_before": "2026-11-29T14:43:04.086435Z"}`. Result: `expiry_probe_turn_end_reasons=[]`.
5. Pointer-reset probe: Escape, pointer click inside composer, Escape. Result is inconclusive for reset correctness because cancellation is entirely absent; static evidence shows no reset wiring.
6. Final state: `final_turn_end_reasons=[]`, `final_assistant_interrupted=false`, total session events `17` when the process tree was killed.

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

Defect count: **4**. See `defects.json` for full reproduction evidence.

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
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/double-escape-cancel-residual
cat /Users/devin/dsh-fleet58-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui
stat -f '%N %m %Sm %z' /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui grep -nE 'StopSequence|EscapeShortcut|stop_sequence|cancel_active_session|observe_fixed_input|observeFixedInput|response\.stop|prompt_error|fixed_stop|close_drawer_surface|stopSequenceMs' 725e33f29b3c3e336fa9aade145c7de68d95701b -- rust/apps rust/crates/client rust/crates/api
python3 static_validate.py
python3 run-runtime.py    # NVIDIA_NIM_API_KEY/NVIDIA_API_KEY bound as secrets in the process environment; no secret written to artifacts
python3 analyze_runtime.py
python3 write_reports.py
```

No product source was edited, no branch was switched, no commit/push/PR occurred, and no binaries or large runtime state were copied into artifacts.
