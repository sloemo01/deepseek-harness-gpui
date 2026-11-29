# fleet56 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T13:17:00Z

## Verdict

**FAIL — 6 counted defects.** The lane matrix is **14 pass / 6 fail / 4 warning**. All six fleet55 counted conclusions remain current at exact candidate `71192adb`: the two browser-row fallback accounting defects and both ContextMeter popover defects are **residual**; the two StatsPill popover interaction defects remain **new regressions after the fleet45 fix**. No counted fleet45/fleet55 conclusion became stale.

This is not a blind fleet55 copy. `fleet55-to-candidate-blob-comparison.json` proves `stats_pills.rs`, `context_meter.rs`, `controls.rs`, `format.rs`, `generated.rs`, and the durable session-stats unit are byte-identical to fleet55. `input_bar.rs` gained only one `debug_selector` line, and `main.rs` changed for non-lane central work; `main-relevant-snippet-comparison.json` proves the three lane-relevant snippets are byte-identical apart from line shifts: `close_stats_popover_on_escape` 7635→7638, `escape_key_down` 9561→9564, and the browser-row fallback 18839→18844. `static-symbol-scan.json` confirms the fleet45 suppression symbols remain absent and `close_stats_popover_on_escape` still has only its definition, no call site.

The post-fleet55 native model accounting work is real and is credited as changed/passing, but it does not repair the six counted UI/fallback defects. `native-context-cache-accounting.json` records exact evidence that provider cache buckets now survive into usage chunks (`composer.rs:2023-2034`, pi-ai `plugin.rs:249-258`) and that prepared model capacity is now written as `request/context` (`driver.rs:347-350`, `composer.rs:1404-1422`). Those input-path improvements make the already-correct cache-hit/context projection surfaces more useful; they do not alter `stats_pills.rs` or `context_meter.rs`.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json` is exact for `71192adb8480ad4c6102f808a241edc620829e61`, build exit 0, `built_at` **2026-11-29T13:05:31.842708+00:00**. The validated GUI binary was `/tmp/dshcentralrel-target/release/dsh-gpui`:

- sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461` — matches manifest;
- size 60,595,824 bytes — matches manifest;
- binary verification time **2026-11-29T13:09:13.562135Z** (`logs/binary-verification.json`);
- file mtime observed as 2026-11-29T13:03:45.230437+00:00, while the manifest file-entry mtime is `2026-11-29T13:05:31.715468+00:00` and sha/size both match exactly.

Runtime interaction is **blocked, not negative product evidence**. The lane attempted to acquire `/tmp/dsh56-runtime-lock` from 13:09:13 through **2026-11-29T13:16:13.618611Z** (420 s; `logs/runtime-actions.jsonl`). Other fleet56 lanes owned the lock continuously. Because the lock was never acquired, this lane launched **no** dsh/dsh-gpui process, captured no screenshots, and did not contaminate concurrent measurements. `/tmp/dsh56-stats-pills-runtime` is absent after the attempt; this lane never acquired and never removed another lane's lock. No stale binary was used.

The counted verdict does not depend on runtime: the interaction defects are exact structural violations of the React oracle, and the accounting defects are executable-oracle/mechanical mismatches. Runtime would have been confirmation only.

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle comparison, strict JSON;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing, cache-hit rounding, token formatting, and context occupancy;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable projection rows compared with the Rust fold transcription;
- `native-context-cache-accounting.json` — exact post-fleet55 cache/context input-path comparison;
- `fleet55-to-candidate-blob-comparison.json` and `main-relevant-snippet-comparison.json` — exact drift control versus fleet55;
- `static-symbol-scan.json` — exact suppression/call-site scan;
- `rust-candidate-excerpts.txt` and `oracle-excerpts.txt` — line-numbered exact source excerpts;
- `pass-fail-matrix.json` — complete matrix;
- `defects.json` — counted defect records with reproduction steps;
- `fleet45-to-candidate-regression-diff.txt` — exact diff hunk showing removal of the fleet45 same-pointer suppression fix.

Passing rows include exact localized stats/context/number copy across 8 locales, compact duration rows, the 12-case cache-hit rounding matrix, compact/exact token formatting, stats-pill label/model shape, normal context occupancy (`projectedTokens` preference, `pressureTokens` fallback, clamp, zero percent), all normal durable `sessionStats` projection scenarios, and the changed native cache/context input paths. The fractional-output-token mismatch remains a non-counted warning because normal provider usage is integral.

## Counted defects

### 1. Residual: browser-row fallback drops decode accounting inputs when `stepStartTime` is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes decode from `firstTokenTime` alone; `packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81` merges that accounting. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode inside `(step_start_time, first_token_time)` and production fallback selects the browser-row implementation at `rust/apps/dsh-gpui/src/main.rs:18841-18844`.

Reproduction: make durable `sessionStats` unavailable; use a settled assistant browser row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Expected oracle result is `decodeMs=3000, outputTokens=60` (`oracle-probe.json`); candidate fallback yields `decodeMs=0, decodeTokens=0` (`mechanical_compare.json`).

### 2. Residual: browser-row fallback recursively counts nested tool time

Oracle ref: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts only direct compatibility `tool-result` nodes. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205` recursively walks `sub_calls`, and line 232 adds that recursive total for every browser tool row.

Reproduction: force the browser-row fallback; use root call 4000→7000 with nested child 5000→5500. Expected oracle tool time is 3000 ms; candidate computes 3500 ms (`mechanical_compare.json`).

### 3. New regression after fleet45 fix: StatsPill popover does not stay closed after its own trigger is pressed

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31` treats the trigger as inside the root, while `packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218` toggles the open state on the trigger. Candidate refs: `stats_pills.rs:564-575` plain-toggle reducer, `stats_pills.rs:703` panel-only outside close, and `stats_pills.rs:786` plain trigger toggle.

Exact candidate scan finds zero occurrences of `ToggleAt`, `CloseOutside`, `suppressed_toggle`, `click_mouse_down_position`, and `begin_pointer_sequence` (`static-symbol-scan.json`). Thus pointerdown on the trigger is outside the panel, closes the popover, and the following click toggles it open again. Reproduction: open the activity or usage statistics popover, then press the same pill once more. Expected final state: closed. Candidate final state by event ordering: open.

### 4. Residual: ContextMeter popover does not stay closed after its own trigger is pressed

Oracle refs: `useDismissOnOutsidePointer.ts:24-31` and explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` (“Clicking the trigger again toggles the panel shut”). Candidate refs: `context_meter.rs:324` plain trigger Toggle and `context_meter.rs:479` panel-only `on_mouse_down_out` Close.

The same capture-close/click-reopen ordering applies. Reproduction: open the ContextMeter popover, then press the same context trigger once more. Expected final state: closed. Candidate final state by event ordering: open.

### 5. New regression after fleet45 fix: StatsPill Escape close is trigger-local only after focus leaves the pill

Oracle ref: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51` installs a document-level `keydown` listener while open and closes on every Escape. Candidate refs: dead method `rust/apps/dsh-gpui/src/main.rs:7638-7645`, root Escape handler `main.rs:9564-9574` closing only drawer surfaces, trigger-local handler `stats_pills.rs:787-790`, root registration not referencing the dead method.

Exact grep evidence: `close_stats_popover_on_escape` occurs only at its definition, while `escape_key_down` occurs at its definition and the root registration. Reproduction: open an interactive stats dialog, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: no document-level close path exists, so it remains open.

### 6. Residual: ContextMeter Escape close is trigger-local only

Oracle ref: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80` installs a document-level Escape listener while open. Candidate refs: trigger-local `context_meter.rs:325-328` and InputBar reducer `input_bar.rs:1199`, with no global ContextMeter Escape path; the dead shell stats method does not handle `context_meter` and is never invoked.

Reproduction: open the ContextMeter popover, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: remains open.

## Non-counted warnings retained

- Context occupancy zero-capacity edge: oracle propagates NaN for 0/0; Rust returns 100%. Valid projections require positive capacity.
- Escape modifier/IME exactness: subsumed by the counted dead document-level close path, not double-counted.
- Static-to-interactive pill identity transition: performance/session switches reset, but projection/stat availability changes within a session remain an edge residual.
- Durable `sessionStats` fractional `outputTokens`: TypeScript preserves fractional finite numbers; Rust truncates to integer. Normal provider usage is integral.
- Out-of-lane informational note in `native-context-cache-accounting.json`: `request/context` currently drops `systemPromptUpdate`; this does not affect ContextMeter occupancy, which consumes only provider/model/contextWindow.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or runtime state were copied into artifacts. `/tmp/dsh56-stats-pills-runtime` was removed by the driver and verified absent at 2026-11-29T13:16:20Z. The lane never acquired `/tmp/dsh56-runtime-lock`, so it did not remove or alter another lane's lock.
