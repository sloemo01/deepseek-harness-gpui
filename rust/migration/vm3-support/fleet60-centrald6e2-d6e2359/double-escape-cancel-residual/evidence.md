# fleet60 lane `double-escape-cancel-residual`

Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (direct central `gpui-rust-rewrite` snapshot)  
Immediate prior complete baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Lane result: **fail — residual critical regression**  
Artifacts: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual`

## Verdict

The critical regression residual at fleet58 is still present at exact central `d6e23593`. The production native GPUI shell has no wired double-Escape cancellation path. Exact-source inspection and the fresh runtime probe agree:

- `rust/apps/dsh-gpui/src/main.rs:9623-9633` handles Escape only by calling `close_drawer_surface` and stopping propagation.
- `rust/apps/dsh-gpui/src/main.rs:10739-10763` closes terminal menu/settings/more/drawer surfaces only; it never resolves a session/turn or calls cancellation.
- `rust/apps/dsh-gpui/src/main.rs:20948-20954` registers configurable shortcut capture, this Escape handler, and pointer modality capture, but no fixed stop input, fixed-input observer, stop sequence, cancellation adapter, or reset invalidation.
- `rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5` exports only `contracts`; adjacent `stop.rs` and `shortcut.rs` remain orphan/dead code.
- The focused fleet58-to-fleet60 diff (`fleet58-to-fleet60-relevant-diff.txt`) contains changes only in `main.rs` and `browser_app.rs`; the focused diff for u121c, fixed-stop registration, shortcut configuration, and the cancellation session unit is empty. `native-relevant-file-comparison.json` mechanically proves every relevant non-main file is byte-identical to fleet58 and all anchored native/browser Escape/stop hunks are byte-identical apart from line shifts.

This is not a blind carryover. Post-fleet58 permission/runtime-context, Browser storage, provider/model, terminal ownership/settings, time-context, Account/Appearance/workspace, login-shell ordering, and docs claims were not treated as fixes. Exact mechanical comparison shows they did not wire cancellation. The standalone-Web row remains only adjacent evidence: `rust/crates/client/web/src/browser_app.rs:8967-8977` has a display row for `response.stop`/`Esc Esc` (now line 8972), but that is not the native GPUI fixed-command registry and does not install native cancellation behavior. The pre-existing standalone-Web document-level implementation at `rust/crates/client/web/src/browser_app.rs:6349-6376` is unchanged in the anchored hunk and remains outside this lane's native executable probe; it is a simplified hardcoded 700 ms selected-session branch without the oracle generation/region/reset identity (`browser-escape-comparison.json`).

## Runtime evidence

Binary freshness:

- Manifest copy: `build-manifest-copy.json`
- Verification: `binary-verification.json`
- `dsh-gpui` sha256: `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` (sha256/size/mtime match manifest)
- `dsh` sha256: `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` (sha256/size/mtime match manifest)
- Binary built at: `2026-11-29T15:20:18.665153+00:00`
- Binary verified at: `2026-11-29T15:23:45.504695Z`

Serialized runtime:

- Status: `completed`
- Lock acquired: `2026-11-29T15:24:52.208301Z`
- Launch: `2026-11-29T15:24:52.211532Z`
- Backend ready: `2026-11-29T15:25:22.909225Z`
- First screenshot: `2026-11-29T15:25:27.276487Z`
- Final screenshot: `2026-11-29T15:25:37.820329Z`
- Lock released: `2026-11-29T15:25:39.055331Z`
- Driver exit: `0`
- Isolated temp `/tmp/dsh60-double-escape-cancel-residual` was removed by the driver after the run. The runtime lock was released; another fleet lane may legitimately own `/tmp/dsh60-runtime-lock` afterward.

Runtime harness note: the isolated profile uses the artifact-recorded NVIDIA NIM `llm-pi-ai`/`agent-default-model` overlay because the live profile composes a provider-backed default model into desktop sessions. The overlay only supplies provider/model routing; no credential is persisted and it does not alter candidate cancellation code. No invalid unmodified-provider run is used as evidence in this lane.

Runtime agrees with static inspection: quick double-Escape, expiry/rearm, and reset probes produced no turn/end or interrupted assistant event.

Probe details from `runtime-actions.jsonl`, `session-analysis.json`, and `runtime-summary.json`:

1. Seeded the overlay and submitted `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ...`.
2. Before Escape, session events included `turn/start`, `step/start`, `request/header`, `request/context`, `user/message`, and the primary inbox splice. Turn 1 had no `turn/end`; this proves an active model turn/request. Visible assistant-stream glyph pixels were detected in the transcript before Escape (`streaming_visible_pixels` in `runtime-summary.json`); the post-submit visibility probe transitioned 0->1217 in the assistant text column, giving direct first-token evidence in addition to the active turn/request events. The screenshot `02-live-stream-before-escape.png` visibly contains assistant integers through the 30s before cancellation input.
3. Quick Escape presses were `266.459` ms apart before-to-before and `309.715` ms apart after-to-after, inside the default 500 ms oracle interval; first-before to second-after was `432.461` ms. Result: `quick_escape_turn_end_reasons=[]`, `quick_escape_assistant_interrupted=false`.
4. Expiry/rearm generation probe timestamps: `{"first_before": "2026-11-29T15:25:32.189933Z", "second_before": "2026-11-29T15:25:33.017057Z", "third_before": "2026-11-29T15:25:33.286464Z"}`. The first pair is `827.124` ms apart (outside 500 ms) and the rearmed second/third pair is `269.407` ms apart (inside 500 ms). Result: `expiry_probe_turn_end_reasons=[]`.
5. Pointer-reset probe: Escape, pointer click inside composer, Escape. Runtime cannot distinguish reset correctness because cancellation is entirely absent; exact static evidence shows no reset wiring.
6. Final state: `final_turn_end_reasons=[]`, `final_assistant_interrupted=false`, total session events `17` when the process tree was killed.

Screenshots: `01-initial.png` through `06-final.png`. Pixel similarity is corroboration only; the decisive negative evidence is the session event stream.

## Static oracle comparison

TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-commit.txt`). Exact excerpts are in `oracle-excerpts.txt`; candidate excerpts are in `candidate-excerpts.txt`; machine-readable checks are in `static-checks.json`. `native-relevant-file-comparison.json` proves every non-main native Escape/stop/cancellation file is byte-identical to fleet58 and that the relevant Escape close/stop/root-key hunks in changed `main.rs` are byte-identical apart from line shifts; `browser-escape-comparison.json` proves the adjacent standalone-Web Escape branch and catalog row are byte-identical apart from line shifts.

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
5. **Failure surface absent**: lower `session.rs:609-633` records `prompt_error`, but `main.rs` has no `prompt_error` reference, `rust/apps/dsh-gpui/src/main.rs:19166-19176` hardcodes `InputBarFacts.toast` to `None`, and `rust/apps/dsh-gpui/src/main.rs:13604-13618` writes cancellation failure only to `runtime.error`.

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

Also recorded in `commands.log`. The runtime command had `NVIDIA_NIM_API_KEY` bound only in its process environment by the executor; no secret value was written to artifacts.

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual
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
