# fleet54 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T11:45:17Z

## Verdict

**FAIL — 6 counted defects.** Exact-commit mechanical comparison plus the backend projection row is **12 pass / 6 fail / 4 warning**. All six fleet53 counted conclusions remain valid at candidate `4e9cc501`; none is fixed. Fleet45 overlap classification is unchanged: two fallback accounting defects and both ContextMeter popover defects are **residual**; the two StatsPill popover interaction defects remain **new regressions after the fleet45 fix**. There are no stale-only conclusions.

This is not a blind fleet53 copy: every relevant file was reread at exact commit `4e9cc501`. `fleet53-to-candidate-blob-comparison.json` proves `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `controls.rs`, `format.rs`, `generated.rs`, and the durable session-stats unit are byte-identical to fleet53. `main.rs` changed, but exact grep/source inspection shows the StatsPill Escape method is still unreferenced and root Escape still only closes drawer surfaces. Runtime at the new candidate now directly confirms both StatsPill and ContextMeter trigger/Escape behavior; fleet53 ContextMeter runtime was inconclusive.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json` is exact for `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, build exit 0, `built_at` **2026-11-29T11:33:17.537254+00:00**. The used GUI binary was `/tmp/dshcentralrel-target/release/dsh-gpui`:

- sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0` — matches manifest;
- size 59,442,784 bytes — matches manifest;
- binary verification `2026-11-29T11:40:58.014786Z` (`logs/binary-verification.json`);
- serialized lock acquired `2026-11-29T11:41:37.565641Z` and released `2026-11-29T11:42:11.958384Z` (`logs/runtime-actions.jsonl`); the current post-run lock belongs to another lane and was not touched;
- launch `2026-11-29T11:41:37.565902Z`, pid 47946;
- backend ready `2026-11-29T11:41:49.426252Z`;
- seeded session screenshot `2026-11-29T11:41:57.464554Z`;
- StatsPill screenshots `11:42:00.201595Z`, `11:42:01.259031Z`, `11:42:03.222795Z`;
- ContextMeter screenshots `11:42:04.317162Z`, `11:42:05.376067Z`, `11:42:07.721085Z`;
- process exit 0; `/tmp/dsh54-stats-pills-runtime` removed.

As in the fleet53 harness, `DSH_RUNTIME_DIR=/Users/devin/repos/deepseek-harness` supplies unrelated legacy product plugin support files because the release target contains only `dsh`/`dsh-gpui`. The GPUI executable, native shell, native stats/context code, and seeded session handling under test are exact candidate artifacts.

## Runtime evidence

The seeded exact-candidate session rendered the bottom accounting row. OCR detected:

- activity/usage text: `1 turns 2 steps · 5581 tok/s` and `19K tok · Cache hit 94%`;
- context text: `8%`.

`screenshots/02-activity-open.png` visibly shows the activity **Session statistics** dialog with `1 turns 2 steps`, `LLM time 0.3s`, `Tool time 0.1s`, `Avg time to first token (TTFT) 0.1s`, and `Tokens per second (TPS) 5581 tok/s`. `screenshots/05-context-open.png` visibly shows the ContextMeter popover (`8% of context used`, System prompt / Tool definitions / Messages rows), clipped only because the meter is at the window edge.

`runtime-popover-ocr-analysis.json` and exact screenshot hashes show:

1. StatsPill initial open is OCR-positive. `screenshots/02-activity-open.png` and `screenshots/03-activity-after-same-trigger.png` are byte-identical sha256 `ad96f5a8239029df9b9370213a6c80f48c469203d111af41edd834a0198f3e56`; the popover remains visible after clicking its own trigger.
2. `screenshots/04-activity-after-tab-escape.png` is the same byte-identical image; the popover remains visible after Tab then Escape.
3. ContextMeter initial open is OCR-positive. `screenshots/05-context-open.png` and `screenshots/06-context-after-same-trigger.png` are byte-identical sha256 `a37c0483acc2699df710e6b4033fffda40fab5498fdd6c98024e3ed801b11955`; the popover remains visible after clicking its own trigger.
4. `screenshots/07-context-after-tab-escape.png` is also byte-identical; the ContextMeter popover remains visible after Tab then Escape.

Byte identity means no visual close/reopen transient could be mistaken for closure in the final state. Even if the implementation closed on pointerdown and reopened during click, the oracle-required final state after one trigger activation is closed, so the behavior is a defect either way.

The first runtime attempt is preserved under `runtime-attempt1-selection-miss/`. It clicked before asynchronous workspace-row rendering and is harness evidence only, not product-defect evidence.

## Counted defects

### 1. Residual: browser-row fallback drops decode/TTFT accounting inputs when `stepStartTime` is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes decode from `firstTokenTime` alone; `packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81` merges that accounting. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode inside `(step_start_time, first_token_time)` and production fallback selects the browser-row implementation at `rust/apps/dsh-gpui/src/main.rs:18884`.

Mechanical reproduction: settled assistant row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60` yields executable oracle `decodeMs=3000, outputTokens=60` (`oracle-probe.json`); candidate fallback yields zero decode fields (`mechanical_compare.json`). Reproduce by making durable `sessionStats` unavailable, then opening a session whose browser assistant timing has no step-start timestamp.

Fleet45 overlap: **residual**.

### 2. Residual: browser-row fallback recursively counts nested tool time

Oracle refs: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts only direct compatibility tool-result nodes. Candidate refs: recursive `tool_wall_ms` at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205`, used for browser tool rows at `stats_pills.rs:231-233` and reached through `main.rs:18884`.

Mechanical reproduction: root tool 4000→7000 with child 5000→5500 yields oracle `toolMs=3000`; candidate yields `toolMs=3500` because it double-counts nested wall time. Reproduce with durable `sessionStats` absent and a browser-row tool call containing nested `subCalls`.

Fleet45 overlap: **residual**.

### 3. New regression: StatsPill cannot remain closed after clicking its own trigger

Oracle refs: outside-dismiss root contains both trigger and open surface at `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31`; the trigger toggles at `packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218`. Candidate refs: plain trigger toggle at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:564` and panel-only `.on_mouse_down_out` close at `stats_pills.rs:703`. `fleet45-to-candidate-regression-diff.txt` shows removal of `StatsPillToggleSuppression`, `ToggleAt`, `CloseOutside`, `suppressed_toggle`, click mouse-down positions, and root `begin_pointer_sequence` wiring.

Runtime confirmation: the activity popover is still visible after the same-trigger click; screenshots 02/03 are byte-identical and OCR-positive.

Reproduction: open the activity or usage pill popover, then click the same pill once. Oracle ends closed; candidate reopens/remains open.

Fleet45 overlap: **new regression after a fleet45 fix**.

### 4. Residual: ContextMeter cannot remain closed after clicking its own trigger

Oracle refs: same root containment rule `useDismissOnOutsidePointer.ts:24-31`; explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` asserts a second trigger click closes. Candidate refs: plain trigger toggle at `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324` and panel-only outside close at `context_meter.rs:479`; no suppression reducer exists.

Runtime confirmation: the ContextMeter popover is still visible after the same-trigger click; screenshots 05/06 are byte-identical and OCR-positive.

Reproduction: open context meter, click its trigger once. Oracle closes; candidate close-on-pointerdown is followed by click toggle/reopen.

Fleet45 overlap: **residual**.

### 5. New regression: StatsPill Escape close is trigger-local/dead rather than document-level

Oracle ref: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51` installs document-level keydown and capture pointer listeners while open. Candidate refs: trigger-local Escape at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:787-789`; `rust/apps/dsh-gpui/src/main.rs:7690-7697` defines `close_stats_popover_on_escape` but exact grep finds no invocation; root Escape at `main.rs:9610-9618` only closes drawer surfaces and stops propagation.

Runtime confirmation: after opening the activity popover, pressing Tab then Escape leaves the popover visible; screenshots 02/03/04 are byte-identical and OCR-positive.

Reproduction: open a stats/usage popover, move focus away without an outside pointerdown (Tab), press Escape. Oracle closes through the document listener; candidate does not.

Fleet45 overlap: **new regression after a fleet45 fix**.

### 6. Residual: ContextMeter Escape close is trigger-local rather than document-level

Oracle refs: document keydown listener in `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`. Candidate refs: trigger-local Escape at `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:325-329`; InputBar dispatch has no global close path at `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1198`, and shell `close_stats_popover_on_escape` neither handles `context_meter` nor is invoked.

Runtime confirmation: after opening the ContextMeter popover, pressing Tab then Escape leaves it visible; screenshots 05/06/07 are byte-identical and OCR-positive.

Reproduction: open context meter, move focus away without pointer dismissal, press Escape. Oracle closes; candidate has no guaranteed receiver/document listener.

Fleet45 overlap: **residual**.

## Passes and non-counted warnings

Passing exact comparisons (`pass-fail-matrix.json`, `mechanical_compare.json`):

- stats/context/number locale copy keys across all eight compared locales: 0 mismatches;
- compact duration acceptance rows: 45,230ms; 162,000ms; 100,000ms; 62,000ms; 800ms;
- cache-hit exact rounding matrix including 98.6/99.5/99.95/near-full/full cases;
- compact/exact token formatting, including `12,240 -> 12.2K / 12,240`;
- StatsPill label/model shape matrix;
- production fallback selection at `main.rs:18884`;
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
- `candidate-blob-comparison.json`, `fleet53-to-candidate-blob-comparison.json`, `fleet45-to-candidate-regression-diff.txt` — exact drift/regression evidence.
- `pass-fail-matrix.json`, `defects.json`, `result.json` — machine-readable conclusions.
- `runtime-summary.json`, `runtime-popover-ocr-analysis.json`, `logs/runtime-actions.jsonl`, `screenshots/*.png` — final runtime proof.
- `runtime-attempt1-selection-miss/` — preserved harness iteration, not product-defect evidence.
- `commands.log` — timestamped exact command narrative.
