# fleet58 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Immediate prior fleet57 baseline candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (evidence baseline only, not blindly copied)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui` (mutable HEAD was not used)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T14:43:50.048012Z

## Verdict

**FAIL — 6 counted defects.** Matrix: **14 pass / 6 fail / 4 warning**. Four defects remain **residual**: fallback decode accounting with missing `stepStartTime`, fallback recursive nested tool time, ContextMeter own-trigger dismissal, and ContextMeter Escape dismissal. Two StatsPills interaction defects remain **new regressions after the fleet45 fix** (still unfixed, not newly introduced by fleet58): StatsPills own-trigger dismissal and StatsPills Escape dismissal. No relevant fleet45/fleet57 defect became fixed or stale at exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`.

This is not a blind fleet57 copy. `fleet57-to-candidate-overall-diffstat.txt` proves the candidate differs globally. Unlike fleet57, four lane-closure files changed (`main.rs`, `browser.rs`, `transcript.rs`, `composer.rs`), so this lane revalidated impact explicitly. `post-fleet57-change-impact.json` shows: (1) every Browser row schema block consumed by the stats fallback is byte-identical; (2) added/removed diff lines in those changed files contain **zero** hits for lane semantic tokens (`step_start_time`, `first_token_time`, `completed_time`, `call_time`, `result_time`, `sub_calls`, cache/context keys, stats fallback, or Escape handlers); (3) `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, formatting, controls, locales, and durable session-stats remain byte-identical to fleet57; and (4) `main-relevant-snippet-comparison.json` dynamically relocated the dead Escape method, root Escape handler, and production browser-row fallback expression and proved all three byte-identical at candidate lines 7677-7684, 9603-9613, and 19042. The post-fleet57 incremental streaming/browser/workspace/tool-ordering work therefore does not repair or mask the lane defects.

## Runtime freshness and serialization

Runtime binary verification was exact before any launch attempt:
- manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json`: candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, build exit 0, built_at **2026-11-29T14:26:27.184922+00:00**;
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda` (matches), size 60798768 (matches), manifest mtime `2026-11-29T14:26:27.045220+00:00`; verified at `2026-11-29T14:29:12.029101Z`.

Runtime GUI interaction was **blocked by serialized fleet58 lock contention**, not negative product evidence. The driver verified the exact binary and seeded only `/tmp` state before waiting; it did not launch dsh-gpui while another lane owned `/tmp/dsh58-runtime-lock`. Observed lock owners/transitions are in `logs/runtime-lock-observations.jsonl`; no lock was stolen or removed by this lane. Exact candidate static/mechanical evidence is sufficient for the counted verdict.

Runtime screenshots:
- none (runtime did not reach GUI interaction)

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle comparison, strict JSON;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing, cache-hit rounding, token formatting, and context occupancy;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable projection rows compared with the Rust fold transcription; normal rows equal, fractional usage remains a warning;
- `label-model-structure-compare.json` — exact structural feature/row-order/icon/dock-id comparison for the ActivityPill and UsagePill label models;
- `native-context-cache-accounting.json` — exact native cache/context input-path comparison with corrected candidate line refs;
- `fleet57-to-candidate-blob-comparison.json`, `main-relevant-snippet-comparison.json`, `post-fleet57-change-impact.json` — drift and impact controls;
- `static-symbol-scan.json` — exact suppression/call-site scan;
- `rust-candidate-excerpts.txt` and `oracle-excerpts.txt` — line-numbered exact source excerpts;
- `pass-fail-matrix.json` — complete matrix;
- `defects.json` — counted defect records with reproduction steps;
- `fleet45-to-candidate-regression-diff.txt` — exact diff context for the fleet45 suppression regression;
- `logs/binary-verification.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-observations.jsonl` — freshness/serialization evidence.

Passing rows include: exact locale copy keys, compact duration 45230ms, compact duration 162000ms, compact duration 100000ms, compact duration 62000ms, compact duration 800ms, cache-hit exact rounding matrix, token compact/exact formatting matrix, stats pill label/model shape matrix, production fallback selection, context occupancy normal cases, backend durable sessionStats projection normal rows, provider cache buckets reach durable usage chunks, request context capacity reaches context occupancy denominator.

## Counted defects

### 1. residual: windowed stats fallback decode accounting when stepStartTime is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81`. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228; rust/apps/dsh-gpui/src/main.rs:19042`.

Reproduction:
   1. Ensure durable sessionStats projection is absent so the composer falls back at rust/apps/dsh-gpui/src/main.rs:19042.
   2. Use a settled assistant browser row with stepStartTime=null, firstTokenTime=1800, completedTime=4800, outputTokens=60.
   3. Observe activity decode speed / statistics accounting.

Expected: Oracle assistantStepReading computes decodeMs=3000 and outputTokens=60 from firstTokenTime alone (executable oracle probe).

Actual: Candidate nests decode accumulation inside the stepStartTime+firstTokenTime tuple, so decodeMs=0 and decodeTokens=0.

### 2. residual: windowed stats fallback recursive nested tool time

Oracle refs: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65`. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205,232`.

Reproduction:
   1. Ensure durable sessionStats projection is absent.
   2. Use one root browser tool row with callTime=4000/resultTime=7000 and a nested subcall with callTime=5000/resultTime=5500.
   3. Observe tool time in the activity statistics popover.

Expected: Oracle counts only direct compatibility tool-result nodes: 3000 ms.

Actual: Candidate recursively adds nested subcalls through tool_wall_ms: 3500 ms.

### 3. new-regression-after-fleet45-fix: StatsPills popover dismissal by its own trigger

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218`. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:564-578,703,786`.

Reproduction:
   1. Open the activity or usage statistics popover by pressing its pill.
   2. Press the same pill again without moving the pointer.

Expected: Oracle treats the trigger as inside the root and toggles the popover closed.

Actual: Candidate combines panel-only outside Close plus plain trigger Toggle. The outside pointerdown closes the popover, then the click toggles it open again; the fleet45 same-position suppression reducer is absent.

### 4. residual: ContextMeter popover dismissal by its own trigger

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67`. Candidate refs: `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324,479`.

Reproduction:
   1. Open the ContextMeter popover by pressing the context trigger.
   2. Press the same context trigger again.

Expected: Oracle treats the trigger as inside the root, so the second trigger activation toggles the popover closed; this is explicitly tested.

Actual: Candidate uses plain Toggle on the trigger and panel-only on_mouse_down_out Close. The capture-phase outside close is followed by the trigger click toggle, reopening the popover.

### 5. new-regression-after-fleet45-fix: StatsPills popover Escape dismissal scope

Oracle refs: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51`. Candidate refs: `rust/apps/dsh-gpui/src/main.rs:7677-7684,9603-9613,20901; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:788`.

Reproduction:
   1. Open an interactive StatsPills dialog.
   2. Move keyboard focus away from the pill without causing outside pointer dismissal (for example Tab).
   3. Press Escape.

Expected: Oracle document-level keydown listener closes the dialog regardless of focus while open.

Actual: Candidate close_stats_popover_on_escape is a dead, unreferenced method. Root Escape handling only closes drawer surfaces, so once focus leaves the pill there is no document-level StatsPills close path.

### 6. residual: ContextMeter popover Escape dismissal scope

Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`. Candidate refs: `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:326; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1199`.

Reproduction:
   1. Open the ContextMeter popover.
   2. Move keyboard focus away from the context trigger without pointer dismissal.
   3. Press Escape.

Expected: Oracle document-level keydown listener closes the popover regardless of focus while open.

Actual: Candidate Escape handler remains trigger-local; InputBar has no global close path, and the dead shell stats Escape method neither handles context_meter nor is invoked.

## Non-counted warnings retained

context occupancy zero-capacity edge: Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so non-counted.; Escape modifier/IME exactness edge: Subsumed by counted Escape regression; retained as exactness context, not double-counted.; static-to-interactive pill state transition: Performance-mode and session switches reset, but projection/stat availability changes within a session remain an edge residual.; sessionStats fractional output-token accounting: Unreachable for normal integer provider usage but not exact oracle parity.

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. Runtime temp cleanup state is recorded in `artifact-validation.json` and `runtime-summary.json` when the driver exited. The lane never stole or removed another lane's `/tmp/dsh58-runtime-lock`.
