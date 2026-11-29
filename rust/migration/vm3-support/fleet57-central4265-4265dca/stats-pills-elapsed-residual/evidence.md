# fleet57 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Prior fleet56 baseline candidate: `71192adb8480ad4c6102f808a241edc620829e61` (evidence baseline only, not blindly copied)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T13:56:43.183864Z

## Verdict

**FAIL — 6 counted defects.** Matrix: **14 pass / 6 fail / 4 warning**. Four defects remain **residual**: fallback decode accounting with missing `stepStartTime`, fallback recursive nested tool time, ContextMeter own-trigger dismissal, and ContextMeter Escape dismissal. Two StatsPills interaction defects remain **new regressions after the fleet45 fix** (still unfixed, not newly introduced by fleet57): StatsPills own-trigger dismissal and StatsPills Escape dismissal. No relevant fleet45/fleet56 defect became fixed or stale at exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`.

This is mechanically not a blind fleet56 copy. `fleet56-to-candidate-overall-diffstat.txt` proves the candidate differs from fleet56 in post-fleet56 central work. However `fleet56-to-candidate-blob-comparison.json` proves every file in this lane's native GPUI dependency closure is byte-identical: `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `main.rs`, `browser.rs`, `leptos.rs`, `transcript.rs`, `controls.rs`, `format.rs`, generated locales, durable `session-stats`, and native cache/context accounting files. `main-relevant-snippet-comparison.json` proves the dead Escape method, root Escape handler, and production browser-row fallback snippets are byte-identical at the same lines. `post-fleet56-change-impact.json` specifically checks the post-fleet56 Web failed-turn/context-error ordering change: it affects `ui-core` `BrowserChatRow` consumed by `rust/crates/client/web`, while native StatsPills consumes `crate::browser::BrowserTranscriptRow` (`stats_pills.rs:24`, defined in byte-identical `ui-chat/src/browser.rs:435`), so it does not alter this lane.

## Runtime freshness and serialization

Runtime binary verification was exact before any launch attempt:
- manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`: candidate `4265dcaee0524760e053106a80a1dab890e3831f`, build exit 0, built_at **2026-11-29T13:44:49.602918+00:00**;
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0` (matches), size 60,595,840 (matches), file mtime `2026-11-29T13:44:09.784785Z`, manifest mtime `2026-11-29T13:44:49.500071+00:00`; verified again at `2026-11-29T13:49:01.859501Z`.

Runtime status: **blocked-runtime-lock**. Runtime GUI interaction was **blocked by serialized fleet57 lock contention**, not negative product evidence. The driver verified the exact binary and seeded only `/tmp` state before waiting; it never launched dsh/dsh-gpui unless `runtime-summary.json` says otherwise. Observed owners included file-rwe-tools-residual, commands-compact-export-feedback-residual, and memory-payload-node-attribution (`logs/runtime-lock-observations.jsonl`). No lock was stolen or removed by this lane. Because the lane dependency closure is byte-identical to fleet56 and the oracle checkout is unchanged, the exact static/mechanical evidence is sufficient for the counted verdict; runtime would have been confirmation only.

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle comparison, strict JSON;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing, cache-hit rounding, token formatting, and context occupancy;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable projection rows compared with the Rust fold transcription; normal rows equal, fractional usage remains a warning;
- `native-context-cache-accounting.json` — exact native cache/context input-path comparison;
- `fleet56-to-candidate-blob-comparison.json`, `main-relevant-snippet-comparison.json`, `post-fleet56-change-impact.json` — drift and impact controls;
- `static-symbol-scan.json` — exact suppression/call-site scan;
- `rust-candidate-excerpts.txt` and `oracle-excerpts.txt` — line-numbered exact source excerpts;
- `pass-fail-matrix.json` — complete matrix;
- `defects.json` — counted defect records with reproduction steps;
- `fleet45-to-candidate-regression-diff.txt` — exact diff context for the fleet45 suppression regression;
- `logs/binary-verification*.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-observations.jsonl` — freshness/serialization evidence.

Passing rows include: exact locale copy keys, compact duration 45230ms, compact duration 162000ms, compact duration 100000ms, compact duration 62000ms, compact duration 800ms, cache-hit exact rounding matrix, token compact/exact formatting matrix, stats pill label/model shape matrix, production fallback selection, context occupancy normal cases, backend durable sessionStats projection normal rows, provider cache buckets reach durable usage chunks, request context capacity reaches context occupancy denominator.

## Counted defects

### 1. Residual: browser-row fallback drops decode accounting inputs when `stepStartTime` is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes decode from `firstTokenTime` alone; `packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81` merges that accounting. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode inside `(step_start_time, first_token_time)` and production fallback selects the browser-row implementation at `rust/apps/dsh-gpui/src/main.rs:18841-18844`.

Reproduction: make durable `sessionStats` unavailable; use a settled assistant browser row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Expected oracle result is `decodeMs=3000, outputTokens=60` (`oracle-probe.json`); candidate fallback yields `decodeMs=0, decodeTokens=0` (`mechanical_compare.json`).

### 2. Residual: browser-row fallback recursively counts nested tool time

Oracle ref: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts only direct compatibility `tool-result` nodes. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205` recursively walks `sub_calls`, and line 232 adds that recursive total for every browser tool row.

Reproduction: force the browser-row fallback; use root call 4000→7000 with nested child 5000→5500. Expected oracle tool time is 3000 ms; candidate computes 3500 ms (`mechanical_compare.json`).

### 3. New regression after fleet45 fix, still unfixed: StatsPill popover does not stay closed after its own trigger is pressed

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31` treats the trigger as inside the root, while `packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218` toggles the open state on the trigger. Candidate refs: `stats_pills.rs:564-575` plain-toggle reducer, `stats_pills.rs:703` panel-only outside close, and `stats_pills.rs:786` plain trigger toggle.

Exact candidate scan finds zero occurrences of `ToggleAt`, `CloseOutside`, `suppressed_toggle`, `click_mouse_down_position`, and `begin_pointer_sequence` (`static-symbol-scan.json`). Thus pointerdown on the trigger is outside the panel, closes the popover, and the following click toggles it open again. Reproduction: open the activity or usage statistics popover, then press the same pill once more. Expected final state: closed. Candidate final state by event ordering: open.

### 4. Residual: ContextMeter popover does not stay closed after its own trigger is pressed

Oracle refs: `useDismissOnOutsidePointer.ts:24-31` and explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` (“Clicking the trigger again toggles the panel shut”). Candidate refs: `context_meter.rs:324` plain trigger Toggle and `context_meter.rs:479` panel-only `on_mouse_down_out` Close.

The same capture-close/click-reopen ordering applies. Reproduction: open the ContextMeter popover, then press the same context trigger once more. Expected final state: closed. Candidate final state by event ordering: open.

### 5. New regression after fleet45 fix, still unfixed: StatsPill Escape close is trigger-local only after focus leaves the pill

Oracle ref: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51` installs a document-level `keydown` listener while open and closes on every Escape. Candidate refs: dead method `rust/apps/dsh-gpui/src/main.rs:7638-7645`, root Escape handler `main.rs:9564-9574` dispatching to drawer-only `close_drawer_surface` at `main.rs:10665-10689`, trigger-local handler `stats_pills.rs:787-790`, root registration not referencing the dead method.

Exact grep evidence: `close_stats_popover_on_escape` occurs only at its definition ([7638]), while `escape_key_down` occurs at its definition and root registration. Reproduction: open an interactive stats dialog, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: no document-level close path exists, so it remains open.

### 6. Residual: ContextMeter Escape close is trigger-local only

Oracle ref: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80` installs a document-level Escape listener while open. Candidate refs: trigger-local `context_meter.rs:325-328` and InputBar reducer `input_bar.rs:1195-1203`, with no global ContextMeter Escape path; the dead shell stats method does not handle `context_meter` and is never invoked.

Reproduction: open the ContextMeter popover, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: remains open.

## Non-counted warnings retained

context occupancy zero-capacity edge: Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so non-counted.; Escape modifier/IME exactness edge: Subsumed by counted Escape regression; retained as exactness context, not double-counted.; static-to-interactive pill state transition: Performance-mode and session switches reset, but projection/stat availability changes within a session remain an edge residual.; sessionStats fractional output-token accounting: Unreachable for normal integer provider usage but not exact oracle parity.

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. Runtime temp cleanup state is recorded in `artifact-validation.json` and `logs/runtime-cleanup.json` after the driver exited. The lane never stole or removed another lane's `/tmp/dsh57-runtime-lock`.
