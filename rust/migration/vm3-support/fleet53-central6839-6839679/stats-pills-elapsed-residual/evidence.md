# fleet53 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Rust clone inspected read-only: `/Users/devin/repos/deepseek-harness-gpui`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T11:17Z

## Verdict

**FAIL — 6 counted defects.** Exact-commit mechanical comparison is 12 pass / 6 fail / 4 warning after adding the backend-projection comparison row. Runtime validation additionally confirms the two StatsPill popover interaction defects with screenshots/OCR. Fleet45 overlap: two fallback defects and the two ContextMeter popover defects are residual; StatsPills own-trigger close and StatsPills document-level Escape were fixed in fleet45 but are regressions at this candidate because the fleet45 suppression/global-Escape wiring was removed.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` was present and exact: `candidate_commit` = `6839679c8d6163bd9a392e397c242a1b385b661f`, `built_at` = `2026-11-29T10:56:56.692688+00:00`, build exit 0. The final used GUI binary was `/Users/devin/dsh-fleet53-runtime/dsh-gpui`, sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59,335,328 bytes; verification is in `logs/binary-verification.json` and `runtime-summary.json`.

Final serialized measurement:

- lock `/tmp/dsh53-runtime-lock` acquired by this lane at `2026-11-29T11:15:18.608225Z` and released at `2026-11-29T11:15:46.785471Z` (`logs/runtime-actions.jsonl`);
- launch `2026-11-29T11:15:18.608405Z`, pid 87697;
- backend ready `2026-11-29T11:15:29.753362Z`;
- seeded-session screenshot `2026-11-29T11:15:37.552652Z`;
- popover screenshots `11:15:40.060795Z`, `11:15:41.114065Z`, `11:15:43.063967Z`;
- process exit 0; lane temp `/tmp/dsh53-stats-pills-runtime` removed. The lock existing after completion belongs to another lane (`hero-session-list-visual`) and was not touched.

The runtime harness used the exact candidate binaries but set `DSH_RUNTIME_DIR=/Users/devin/repos/deepseek-harness` so unrelated legacy product plugin packages could resolve. That support payload is recorded because the release binary directory contains only `dsh`/`dsh-gpui`; StatsPills/GPUI and the relevant native session-stats implementation remain the exact candidate artifacts under test.

## Runtime evidence

Final OCR detected the usage pill as `19K tok • Cache hit 94%` at screen coordinates approximately `(942,995)` (`runtime-summary.json`). The activity pill and context meter were not OCR-detected, and the seeded transcript viewport was blank in this isolated mixed-runtime harness. That absence is treated as a runtime-harness limitation/inconclusive ContextMeter runtime condition, **not** as a counted product defect. The visible usage pill uses the same `StatDialog`/StatsPill trigger and Escape wiring, so it is a valid runtime target for shared StatsPill dismissal behavior.

`runtime-popover-ocr-analysis.json` and screenshots show:

1. `screenshots/02-activity-open.png` (despite the historical filename, this is the usage-pill interaction target) visibly contains `Token usage`, `18,992 tok`, `Cache hit 94%`, `Uncached input 1,075 tok`, `Cached input 17,024 tok`, and `Output 893 tok`.
2. `screenshots/03-activity-after-same-trigger.png` has the same sha256 as screenshot 02 (`7e5d1853977061dab80758f3aaa242fb30213c1859c2e14b124c77259da176bc`) and OCR still finds the popover. Runtime therefore confirms the own-trigger click does not leave the StatsPill closed.
3. `screenshots/04-activity-after-tab-escape.png` also has the same sha256 and OCR still finds the popover after Tab then Escape. Runtime therefore confirms there is no document-level StatsPill Escape close after focus moves away.
4. ContextMeter runtime interactions are inconclusive because no context meter was visible/OCR-detected; counted ContextMeter conclusions below are exact static wiring comparisons.

Earlier harness iterations are preserved under `runtime-attempt1-seed-validation`, `runtime-attempt2-tools-string`, `runtime-attempt3-missing-payload`, `runtime-attempt4-valid-session-no-activity`, and `runtime-attempt5-selection-load-race`. They document harness fixes (empty tools omission, string placeholder, support payload path, projection wait) and are not product-defect evidence.

## Counted defects

### 1. Residual: browser-row fallback drops decode/TTFT when `stepStartTime` is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:39-42` computes decode from `firstTokenTime` alone; `packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81` merges that accounting. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode inside `(step_start_time, first_token_time)` and production fallback selects it at `rust/apps/dsh-gpui/src/main.rs:18998-19001`.

Mechanical reproduction (`mechanical_compare.json`, row `window fallback decode with missing step start`): settled assistant row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60` yields oracle `decodeMs=3000, decodeTokens=60`; candidate fallback yields zero for all TTFT/decode fields. Reproduce in product by making durable `sessionStats` unavailable so `main.rs:19001` falls back, then opening a session whose browser assistant timing has no step-start timestamp.

Fleet45 overlap: **residual**.

### 2. Residual: browser-row fallback recursively counts nested tool time

Oracle refs: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts only direct compatibility tool-result nodes. Candidate refs: recursive `tool_wall_ms` at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205`, used for browser tool rows at `stats_pills.rs:231-233` and reached through `main.rs:18998-19001`.

Mechanical reproduction: root tool 4000→7000 with child 5000→5500 yields oracle `toolMs=3000`; candidate yields `toolMs=3500` because it double-counts nested wall time. Reproduce with durable `sessionStats` absent and a browser-row tool call containing nested `subCalls`.

Fleet45 overlap: **residual**.

### 3. New regression: StatsPill cannot remain closed after clicking its own trigger

Oracle refs: outside-dismiss root contains both trigger and open surface at `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31`; trigger therefore toggles closed rather than being treated as outside. Candidate refs: panel-only `.on_mouse_down_out` close at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:703` and plain trigger toggle at `stats_pills.rs:786`. GPUI ordering closes on outside pointer down and the following trigger click toggles open again.

Focused fleet45-to-candidate diff (`fleet45-to-candidate-regression-diff.txt`) shows removal of `StatsPillToggleSuppression`, `StatsPillGesture::ToggleAt`, `CloseOutside`, `suppressed_toggle`, click mouse-down positions, and root `begin_pointer_sequence` wiring. Runtime confirmation: the usage-pill popover is still visible after the same-trigger click; screenshots 02/03 are byte-identical and OCR-positive.

Reproduction: open either stats/usage pill popover, then click the same pill once. Oracle ends closed; candidate reopens/remains open.

Fleet45 overlap: **new regression after a fleet45 fix**.

### 4. Residual: ContextMeter cannot remain closed after clicking its own trigger

Oracle refs: same root containment rule `useDismissOnOutsidePointer.ts:24-31`; explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` asserts a second trigger click closes. Candidate refs: plain trigger toggle at `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324` and panel-only outside close at `context_meter.rs:479`; no suppression reducer exists.

Reproduction: open context meter, click its trigger once. Oracle closes; candidate close-on-pointerdown is followed by click toggle/reopen. Runtime context interaction was inconclusive because the isolated session did not render/OCR a context meter, so this is an exact static wiring defect.

Fleet45 overlap: **residual**.

### 5. New regression: StatsPill Escape close is trigger-local/dead rather than document-level

Oracle ref: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51` installs document-level keydown and capture pointer listeners while open. Candidate refs: trigger-local Escape at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:787-789`; `rust/apps/dsh-gpui/src/main.rs:7807-7814` defines `close_stats_popover_on_escape` but that is its only occurrence, so it is unreferenced/dead; root Escape at `main.rs:9727-9735` only closes drawer surfaces and stops propagation.

Runtime confirmation: after opening the usage-pill popover, pressing Tab then Escape leaves the popover visible; screenshots 02/03/04 are byte-identical and OCR-positive.

Reproduction: open a stats/usage popover, move focus away without an outside pointerdown (Tab), press Escape. Oracle closes through the document listener; candidate does not.

Fleet45 overlap: **new regression after a fleet45 fix**.

### 6. Residual: ContextMeter Escape close is trigger-local rather than document-level

Oracle refs: document keydown listener in `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`. Candidate refs: trigger-local Escape at `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:325-329`; InputBar dispatch has no global close path, and shell `close_stats_popover_on_escape` neither handles `context_meter` nor is invoked.

Reproduction: open context meter, move focus away without pointer dismissal, press Escape. Oracle closes; candidate has no guaranteed receiver/document listener. Runtime was inconclusive for the reason above; exact static wiring is sufficient.

Fleet45 overlap: **residual**.

## Passes and non-counted warnings

Passing exact comparisons (`pass-fail-matrix.json`, `mechanical_compare.json`):

- stats/context/number locale copy keys across all eight compared locales: 0 mismatches;
- compact duration acceptance rows: 45,230ms; 162,000ms; 100,000ms; 62,000ms; 800ms;
- cache-hit exact rounding matrix including 98.6/99.5/99.95/near-full/full cases;
- compact/exact token formatting, including `12,240 -> 12.2K / 12,240`;
- StatsPill label/model shape matrix;
- production fallback selection at `main.rs:18998-19001`;
- context occupancy normal cases: projected preference 5%, pressure fallback 25%, clamp 100%, zero percent;
- backend durable `sessionStats` projection normal rows: `basic`, `messageOnlyNoUsage`, and `toolsAndCancellation` exactly match oracle output in `projection_compare.json` (oracle `packages/session/session-stats/src/projection.ts:124-207`; Rust `rust/crates/session/session-stats/src/units/u028c/mod.rs:167-307`).

Warnings, deliberately not counted:

1. Context occupancy `0/0`: oracle propagates NaN, Rust hard-codes 100%; valid projections require positive capacity.
2. Escape modifier/IME exactness is broader than the counted plain-Escape defect and is not double-counted.
3. Static-to-interactive pill state transition can preserve dialog state across projection availability changes; edge residual.
4. Durable `sessionStats` fractional `outputTokens`: TypeScript preserves finite fractional numbers; Rust truncates through integer conversion. Normal provider usage is integral, so warning only (`projection_compare.json` `fractionalUsage`: oracle 60.75 vs Rust 60).

## Artifact index

- `mechanical_compare.py`, `mechanical_compare.json`, `mechanical_compare.stdout.json` — exact static/oracle comparator.
- `projection_compare.py`, `projection_compare.json`, `oracle_projection_probe.ts`, `oracle-projection-probe.json` — durable backend projection comparison.
- `oracle_probe.ts`, `oracle-probe.json` — executable pure-oracle accounting/format probes.
- `oracle-excerpts.txt`, `rust-candidate-excerpts.txt` — line-numbered exact source excerpts.
- `candidate-blob-comparison.json`, `fleet45-to-candidate-regression-diff.txt` — proof that context meter/format/generated files are unchanged while StatsPills/input/shell wiring regressed.
- `pass-fail-matrix.json`, `defects.json`, `result.json` — machine-readable conclusions.
- `runtime-summary.json`, `runtime-popover-ocr-analysis.json`, `logs/runtime-actions.jsonl`, `screenshots/*.png` — final runtime proof.
- `commands.log` — timestamped exact command narrative.
