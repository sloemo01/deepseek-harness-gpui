# fleet60 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Fleet58 prior-evidence candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (used as prior evidence only, not copied as current proof)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`; no branch switch/edit/commit/push/PR  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T15:42:53.606947Z

## Verdict

**FAIL — 10 counted defects.** Matrix: **23 pass / 10 fail / 4 warning**. The counted set is:

1. StatsPills fallback decode accounting misses decode time/tokens when `stepStartTime` is absent.
2. StatsPills fallback recursively double-counts nested tool time.
3. StatsPills activity popover cannot be dismissed by pressing its own trigger.
4. ContextMeter popover cannot be dismissed by pressing its own trigger.
5. StatsPills popover does not close on Escape after focus leaves the trigger.
6. ContextMeter popover does not close on Escape after focus leaves the trigger.
7. TurnUsagePanel does not close on outside pointer/click.
8. TurnUsagePanel does not close on plain Escape.
9. Sibling TurnUsagePanel triggers can leave multiple panels open.
10. TurnUsagePanel has no viewport clamp/flip/overflow-scroll fallback.

No counted lane defect was fixed or became stale at exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`. Labels, exact locale copy, compact durations, token formatting, cache-hit rounding, normal context occupancy/fallback input paths, durable sessionStats normal rows, TurnUsagePanel content/timing gates, completed-click activation, and TurnUsagePanel same-trigger toggle pass.

## Not a blind fleet58 copy: exact drift control

`fleet58-to-candidate-blob-comparison.json` compares 17 lane-relevant files at `725e33f29b3c3e336fa9aade145c7de68d95701b` and `d6e23593aa48c69ef4e823a842eaddb61d2ad200` by blob hash. Only these changed:

- `rust/crates/api/session-controller/src/units/u002/composer.rs`
- `rust/apps/dsh-gpui/src/main.rs`

All lane component/implementation files for `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `usage.rs`, `turn_tail.rs`, `controls.rs`, formatting, generated locales, durable sessionStats, browser rows, transcript projection, LLM stream/pi-ai mapping, agent driver, and session types are byte-identical to fleet58. The one `composer.rs` diff is the unrelated `scope_key` addition. `fleet58-main-relevant-snippet-comparison.json` dynamically relocated the exact `main.rs` blocks and proves the dead stats-Escape method, root Escape handler, drawer close method, browser-row fallback expression, usage-toggle insertion, and usage state type are byte-identical after line movement. Its added/removed-line scan found **0 semantic token hits** across the post-fleet58 `main.rs`/`composer.rs` diff. Therefore the post-fleet58 permission/runtime-context, Browser storage, provider model, terminal, time-context, Account/Appearance/workspace/login-shell/docs changes neither repair nor mask these defects.

## Runtime freshness, serialization, and timings

Two independently seeded isolated GUI runs used only `/tmp/dshcentralrel-target/release/dsh-gpui` described by `/Users/devin/dsh-fleet60-runtime/build-manifest.json`:

- manifest candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, build exit 0, manifest built_at **2026-11-29T15:20:18.665153+00:00**;
- binary sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` (exact manifest match), size 60899936 (exact match), actual artifact mtime `2026-11-29T15:10:09.536865Z`, manifest mtime `2026-11-29T15:20:18.576134+00:00`, first verified at `2026-11-29T15:24:58.579220Z`;
- StatsPills/Context run: lock acquired immediately before launch, launched at **2026-11-29T15:29:58.253470Z** (pid 40080), backend ready at `2026-11-29T15:30:17.099613Z`, interactions/screenshots through `2026-11-29T15:30:36.187636Z`, process exit `0`, temp removed `True`;
- TurnUsagePanel run: lock acquired immediately before launch, launched at **2026-11-29T15:36:12.480250Z** (pid 34506), backend ready at `2026-11-29T15:36:27.055546Z`, interactions/screenshots through `2026-11-29T15:36:43.578987Z`, process exit `0`, temp removed `True`.

The lane held `/tmp/dsh60-runtime-lock` for each complete measurement and released it only after process-tree cleanup. It never stole or removed another lane's lock; current later lock ownership by other lanes is irrelevant to these completed measurements.

### Runtime-confirmed StatsPills/ContextMeter behavior

Seeded bottom OCR saw `1 turns 2 steps · 5581 tok/s`, `19K tok · Cache hit 94%`, and `8%` (`runtime-summary.json`). Opening the activity statistics popover showed OCR-visible rows `Session statistics`, `LLM time`, `Tool time`, `Avg time to first token (TTFT)`, and `Tokens per second (TPS)`. Opening ContextMeter showed `8% of context used`, `System prompt`, `Tool definitions`, and `Messages`.

Pixel/hash evidence in `runtime-interaction-analysis.json`:

- StatsPills open `1136fa620b57d23d7b572632c40735de960b22c5070e39496510ce346d415663`; after same-trigger `1136fa620b57d23d7b572632c40735de960b22c5070e39496510ce346d415663`; after Tab+Escape `1136fa620b57d23d7b572632c40735de960b22c5070e39496510ce346d415663`. All three are identical, so the dialog remained open after both dismissal gestures.
- ContextMeter open `b87f0fbac4ad4bacf82cab4b0432d58e0894127f4395535055a285d34a47b5af`; after same-trigger `b87f0fbac4ad4bacf82cab4b0432d58e0894127f4395535055a285d34a47b5af`; after Tab+Escape `b87f0fbac4ad4bacf82cab4b0432d58e0894127f4395535055a285d34a47b5af`. All three are identical, so the popover remained open after both dismissal gestures.
- The later click on the distant ContextMeter trigger did close the already-open StatsPills panel, confirming ordinary outside-pointer dismissal for StatsPills even though own-trigger and focus-independent Escape fail.

### Runtime-confirmed TurnUsagePanel behavior

`runtime-usage-interaction-analysis.json` OCR confirms the open panel content: title `Turn usage`, total `18,992 tok`, provider/model `deepseek-official/deepseek-v4-flash`, `Cache hit 94.1%`, `Uncached input 1,075 tok`, `Cached input 17,024 tok`, and `Output 893 tok (450 tok reasoning)`. The turn tail also showed trigger `Usage 19K tok` and completion clock `11/8 19:53`.

Pixel/hash evidence:

- Open `7092ae855198030f817e8bcf2626ad349f84049c014396ef85f4ccbfe6975b28` versus after same-trigger `23669140b2cd5d06d92d7a982b408483feea89acf0140047f3299da35585b51b`: different, and OCR no longer sees the dialog title — same-trigger click correctly closes.
- After reopening, plain Escape capture equals the open capture exactly (`7092ae855198030f817e8bcf2626ad349f84049c014396ef85f4ccbfe6975b28`), so Escape fails.
- After clicking blank transcript space outside the trigger/panel, capture again equals the open capture exactly (`7092ae855198030f817e8bcf2626ad349f84049c014396ef85f4ccbfe6975b28`), so outside dismissal fails.
- Clicking inside the panel region leaves it open, as expected.

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle mechanical comparison for labels, locale copy, durations, cache-hit/token formatting, fallback accounting, context occupancy, trigger/Escape wiring;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing/cache/token/context cases;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable sessionStats projection rows compared with Rust fold transcription;
- `label-model-structure-compare.json` — 17 structural StatsPills label/model features all equal: `True`;
- `usage-content-structure-compare.json` + `usage-mechanical_compare.json` — exact TurnUsagePanel content/timing/activation/dismissal wiring comparison; content/timing/activation structural equality `True`;
- `native-context-cache-accounting.json` — provider cache-bucket and request-context input paths pass;
- `runtime-interaction-analysis.json`, `runtime-usage-interaction-analysis.json` — pixel/hash/OCR runtime verdicts;
- `fleet58-to-candidate-blob-comparison.json`, `fleet58-main-relevant-snippet-comparison.json`, `post-fleet57-change-impact.json` — drift/impact controls;
- `static-symbol-scan.json` — absence of same-position suppression reducer and dead Escape call-site evidence;
- `rust-candidate-excerpts.txt`, `usage-excerpts/`, `oracle-excerpts.txt` — exact line-numbered source excerpts;
- `pass-fail-matrix.json`, `defects.json`, `fleet45-dispositions.json` — machine verdicts and classification;
- `logs/binary-verification*.json`, `logs/runtime-actions.jsonl`, `logs/runtime-usage-actions.jsonl` — freshness, serialization, actions, timestamps.

Runtime screenshots:
- `screenshots/00-backend-ready.png` (83711 bytes)
- `screenshots/01-seeded-session.png` (180123 bytes)
- `screenshots/02-activity-open.png` (190941 bytes)
- `screenshots/03-activity-after-same-trigger.png` (190941 bytes)
- `screenshots/04-activity-after-tab-escape.png` (190941 bytes)
- `screenshots/05-context-open.png` (183105 bytes)
- `screenshots/06-context-after-same-trigger.png` (183105 bytes)
- `screenshots/07-context-after-tab-escape.png` (183105 bytes)
- `screenshots/10-usage-backend-ready.png` (79965 bytes)
- `screenshots/11-usage-seeded-session.png` (180784 bytes)
- `screenshots/12-turn-usage-open.png` (196440 bytes)
- `screenshots/13-turn-usage-after-same-trigger.png` (173507 bytes)
- `screenshots/14-turn-usage-after-escape.png` (196440 bytes)
- `screenshots/15-turn-usage-after-outside-click.png` (196440 bytes)
- `screenshots/16-turn-usage-after-inside-click.png` (196440 bytes)

Passing rows include: exact locale copy keys, compact duration 45230ms, compact duration 162000ms, compact duration 100000ms, compact duration 62000ms, compact duration 800ms, cache-hit exact rounding matrix, token compact/exact formatting matrix, stats pill label/model shape matrix, production fallback selection, context occupancy normal cases, backend durable sessionStats projection normal rows, provider cache buckets reach durable usage chunks, request context capacity reaches context occupancy denominator, TurnUsagePanel detail row set/order/content: routes, cache hit, input, cache read/write, output/reasoning suffix, TurnUsagePanel timing: hidden until turn closing data and shown only when token usage exists, TurnUsagePanel detailed-mode gate, TurnUsagePanel trigger activates on completed click and non-held Enter/Space, not mouse-down/held repeat, TurnUsagePanel same-trigger click toggles open panel closed, Clicking inside an open TurnUsagePanel does not itself dismiss it, Session selection/replacement clears stale TurnUsagePanel state, StatsPills popover outside pointer dismissal, ContextMeter popover outside pointer dismissal.

## Counted defects

### 1. residual: windowed stats fallback decode accounting when stepStartTime is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81`. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228; rust/apps/dsh-gpui/src/main.rs:19091`.

Reproduction:
   1. Ensure durable sessionStats projection is absent so the composer falls back at rust/apps/dsh-gpui/src/main.rs:19091.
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

### 3. residual-reintroduced-after-fleet45-fix: StatsPills popover dismissal by its own trigger

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218`. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:564-578,703,786`.

Reproduction:
   1. Open the activity or usage statistics popover by pressing its pill.
   2. Press the same pill again without moving the pointer.

Expected: Oracle treats the trigger as inside the root and toggles the popover closed.

Actual: Candidate combines panel-only outside Close plus plain trigger Toggle. The outside pointerdown closes the popover, then the click toggles it open again; the fleet45 same-position suppression reducer is absent.

Runtime confirmation: `runtime-interaction-analysis.json`; verdict: see pixel-identical screenshot evidence.

### 4. residual: ContextMeter popover dismissal by its own trigger

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67`. Candidate refs: `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324,479`.

Reproduction:
   1. Open the ContextMeter popover by pressing the context trigger.
   2. Press the same context trigger again.

Expected: Oracle treats the trigger as inside the root, so the second trigger activation toggles the popover closed; this is explicitly tested.

Actual: Candidate uses plain Toggle on the trigger and panel-only on_mouse_down_out Close. The capture-phase outside close is followed by the trigger click toggle, reopening the popover.

Runtime confirmation: `runtime-interaction-analysis.json`; verdict: see pixel-identical screenshot evidence.

### 5. residual-reintroduced-after-fleet45-fix: StatsPills popover Escape dismissal scope

Oracle refs: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51`. Candidate refs: `rust/apps/dsh-gpui/src/main.rs:7697-7704,9623-9633,20950; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:788`.

Reproduction:
   1. Open an interactive StatsPills dialog.
   2. Move keyboard focus away from the pill without causing outside pointer dismissal (for example Tab).
   3. Press Escape.

Expected: Oracle document-level keydown listener closes the dialog regardless of focus while open.

Actual: Candidate close_stats_popover_on_escape is a dead, unreferenced method. Root Escape handling only closes drawer surfaces, so once focus leaves the pill there is no document-level StatsPills close path.

Runtime confirmation: `runtime-interaction-analysis.json`; verdict: see pixel-identical screenshot evidence.

### 6. residual: ContextMeter popover Escape dismissal scope

Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`. Candidate refs: `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:326; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1199`.

Reproduction:
   1. Open the ContextMeter popover.
   2. Move keyboard focus away from the context trigger without pointer dismissal.
   3. Press Escape.

Expected: Oracle document-level keydown listener closes the popover regardless of focus while open.

Actual: Candidate Escape handler remains trigger-local; InputBar has no global close path, and the dead shell stats Escape method neither handles context_meter nor is invoked.

Runtime confirmation: `runtime-interaction-analysis.json`; verdict: see pixel-identical screenshot evidence.

### 7. residual-reintroduced-after-fleet45-fix: TurnUsagePanel outside pointer/click dismissal

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-32; packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47`. Candidate refs: `rust/crates/client/ui-chat/src/units/u116b/usage.rs:195-252; rust/apps/dsh-gpui/src/main.rs:20952-20967`.

Reproduction:
   1. Open a completed detailed-mode turn usage panel.
   2. Click blank transcript space, composer, or another control outside the trigger/panel.

Expected: Oracle closes on outside pointerdown/capture click.

Actual: Candidate has neither a usage panel outside handler nor any usage_open_turns mutation in shell mouse handling, so the panel remains open.

Runtime confirmation: `runtime-usage-interaction-analysis.json`; verdict: confirmed fail: clicking outside at blank transcript space leaves the panel pixel-identical to the open capture.

### 8. residual-reintroduced-after-fleet45-fix: TurnUsagePanel Escape dismissal

Oracle refs: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47`. Candidate refs: `rust/apps/dsh-gpui/src/main.rs:9623-9633,10739-10763,7697-7704`.

Reproduction:
   1. Open a completed detailed-mode turn usage panel.
   2. Press plain unmodified Escape while the shell has focus.

Expected: Oracle document keydown closes the dialog.

Actual: Candidate Escape path delegates only to close_drawer_surface; neither close_drawer_surface nor close_stats_popover_on_escape clears usage_open_turns, so the panel remains open.

Runtime confirmation: `runtime-usage-interaction-analysis.json`; verdict: confirmed fail: after reopening, plain Escape leaves the panel pixel-identical to the open capture.

### 9. residual-broadened-by-missing-outside-close: TurnUsagePanel sibling trigger activation leaves multiple panels open

Oracle refs: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47`. Candidate refs: `rust/apps/dsh-gpui/src/main.rs:4650,20367-20384`.

Reproduction:
   1. Open usage for turn 1.
   2. Activate usage for turn 2 with a mouse click or keyboard Enter/Space.

Expected: Oracle capture-click closure closes the first dialog before the sibling opens.

Actual: Candidate stores open IDs in a multi-member BTreeSet and toggles only the activated turn; both panels can remain open.

### 10. residual: TurnUsagePanel placement lacks viewport clamping, flip fallbacks, and scrolling

Oracle refs: `packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34,106-149`. Candidate refs: `rust/crates/client/ui-chat/src/units/u116b/usage.rs:243-252`.

Reproduction:
   1. Open the usage panel near a viewport edge or in a short viewport.
   2. Use enough rows/content to exceed available height.

Expected: Oracle clamps within viewport insets, uses position fallbacks, and scrolls overflow.

Actual: Candidate is always absolute bottom 36px/left 0 relative to the trigger with no max height, overflow scrolling, clamping, or flip fallback.

## Fleet45/fleet58 fixed-stale-residual dispositions

See `fleet45-dispositions.json`. In brief: fallback decode/tool-time, ContextMeter trigger/Escape, TurnUsagePanel sibling/placement are residual. StatsPills trigger/Escape and TurnUsagePanel outside/Escape are residual reintroduced regressions relative to fleet45 fixed behavior. TurnUsagePanel completed-click activation remains fixed and runtime-passing. The fleet45 filtered-Escape edge report is stale/superseded because even plain Escape fails. No lane defect is newly introduced specifically by d6e23593; all are still present at that exact commit.

## Non-counted warnings retained

context occupancy zero-capacity edge: Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so non-counted.; Escape modifier/IME exactness edge: Subsumed by counted Escape regression; retained as exactness context, not double-counted.; static-to-interactive pill state transition: Performance-mode and session switches reset, but projection/stat availability changes within a session remain an edge residual.; sessionStats fractional output-token accounting: Unreachable for normal integer provider usage but not exact oracle parity.

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. `/tmp/dsh60-stats-pills-runtime` and `/tmp/dsh60-stats-pills-usage-runtime` were removed by their drivers. Artifact size is small screenshots/logs/JSON/source excerpts only.
