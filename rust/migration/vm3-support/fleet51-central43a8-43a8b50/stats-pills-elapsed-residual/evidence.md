# fleet51 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 6 counted defects** (4 residual from fleet45-era evidence, 2 regressions that make fleet45 fixed evidence stale).

## Scope and method

Validated StatsPills label/copy parity, duration and cache-hit formatting, browser-row fallback accounting, normal context-occupancy fallback/clamping, StatsPills popover trigger/Escape dismissal, and ContextMeter trigger/Escape dismissal.

All Rust source evidence was read from the exact commit with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>`; the mutable parent checkout was not used as source evidence. Oracle excerpts are in `oracle-excerpts.txt`; exact-candidate excerpts are in `rust-candidate-excerpts.txt`; mechanical outputs are in `mechanical_compare.json`, `pass-fail-matrix.json`, and `defects.json`.

Relevant-source delta since fleet50 candidate `2af33fae601a4cfcadca2582fa313f4737286564`: only `rust/apps/dsh-gpui/src/main.rs` changed among the StatsPills/ContextMeter files. `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `controls.rs`, and `Cargo.toml` are unchanged. See `candidate-delta-and-grep.txt`.

## Runtime freshness and serialization

The fleet51 manifest is present, exact, and fresh:

- binary: `/Users/devin/dsh-fleet51-runtime/dsh-gpui`
- manifest `candidate_commit`: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- manifest `built_at`: `2026-11-29T09:24:01.185045+00:00`
- sha256 verified: `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`
- size verified: `59335840`
- mtime verified against manifest: `2026-11-29T09:24:01.073174+00:00`
- verification time: `2026-11-29T09:29:13.834454Z`

Runtime GUI validation is **blocked**, not negative evidence: `/tmp/dsh51-runtime-lock` stayed continuously owned by other fleet51 lanes while this lane waited (observed owners included `memory-payload-node-attribution`, `workspace-relaunch-autoselect`, `workspace-rows-icons-visual`, and `stop-click-cancel-residual`). This lane never stole the lock, never launched `dsh`/`dsh-gpui`, captured no screenshots, and removed `/tmp/dsh51-stats-pills-runtime`. Details: `runtime-summary.json`, `runtime-lock-status.json`, `logs/binary-verification.json`, `logs/runtime-actions.jsonl`.

## Passing oracle comparisons

| Surface | Result | Evidence |
|---|---:|---|
| Locale/label copy for StatsPills and ContextMeter | pass | 25 compared keys x 8 locales, zero mismatches; `mechanical_compare.json` row `exact locale copy keys` |
| Compact durations | pass | 45230 ms -> `45.2s`; 162000 ms -> `2m42s`; 100000 ms -> `1m40s`; 62000 ms -> `1m2s`; 800 ms -> `0.8s`; oracle `StatsPills.tsx:91-99`, Rust `stats_pills.rs:279` |
| Cache-hit rounding | pass | Oracle acceptance matrix including 986/14 -> `99`, 995/5 -> `99.5`, 9995/5 -> `99.95`, full hit -> `100`; oracle `token-format.ts:67-98`, Rust `format.rs:46-123` |
| Production fallback selection | pass | Live composer uses `derive_stats_from_browser_rows(&transcript.rows)` when durable `sessionStats` is absent at exact candidate `main.rs:19001` |
| Normal context occupancy fallback/clamping | pass | `projectedTokens` preference, `pressureTokens` fallback, clamp, and zero-percent cases match oracle `context-occupancy.ts:15-25`, Rust `context_meter.rs:33` |

Non-counted warnings remain in `pass-fail-matrix.json`: zero-capacity context NaN vs Rust 100%, Escape modifier/IME exactness subsumed by the counted Escape defect, static-to-interactive identity reconciliation, and fractional output-token truncation.

## Counted defects

### 1. `defect.fallback-decode-missing-start` — residual

Surface: windowed fallback decode accounting when `stepStartTime` is absent.

Oracle: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes `decodeMs` from `firstTokenTime` alone; `StatsPills.tsx:73-81` accumulates it independently of TTFT.

Candidate: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode accumulation inside `if let (Some(start), Some(first))`; production fallback is live at `rust/apps/dsh-gpui/src/main.rs:19001`.

Mechanical reproduction: `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`.

- expected: `decode_ms=3000`, `decode_tokens=60`
- actual: `decode_ms=0`, `decode_tokens=0`

### 2. `defect.fallback-recursive-tool-time` — residual

Surface: browser-row fallback counts nested tool subcalls recursively.

Oracle: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts direct `tool-result` nodes only.

Candidate: `stats_pills.rs:197-205` recursively walks `call.sub_calls`; `stats_pills.rs:231-233` adds that recursive total for every browser tool row. Its own candidate unit expectation at `stats_pills.rs:990` is `3500`.

Mechanical reproduction: root tool `4000..7000` and nested subcall `5000..5500`.

- expected: `tool_ms=3000`
- actual: `tool_ms=3500`

### 3. `defect.stats-popover-trigger-toggle` — regression; fleet45 fixed evidence is stale

Surface: StatsPills popover dismissal by its own trigger.

Oracle: the trigger is inside the root (`StatsPills.tsx:206-218`), outside dismissal ignores inside-root events (`useDismissOnOutsidePointer.ts:24-31`), so a second press toggles closed. `stat-dialog.ts:28-47` owns the document/capture dismissal behavior.

Candidate: `stats_pills.rs:562-578` implements plain `Toggle`; `stats_pills.rs:703` attaches panel-only `on_mouse_down_out`; no `ToggleAt`, `CloseOutside`, or `suppressed_toggle` exists at exact candidate (`candidate-delta-and-grep.txt`). GPUI 0.2.2 defines `on_mouse_down_out` as capture-phase outside the panel (`gpui-mouse-down-out-excerpt.txt`, `div.rs:221-235`), before bubble click dispatch (`window.rs:3691-3714`).

Consequence: pressing the same pill while open first capture-closes because the trigger is outside the panel, then the trigger click toggles the state open again. Expected final state closed; mechanical final state open.

### 4. `defect.stats-popover-escape-scope` — regression; fleet45 fixed evidence is stale

Surface: StatsPills popover Escape dismissal after focus leaves the trigger.

Oracle: `stat-dialog.ts:34-47` installs a document-level `keydown` listener while open and closes for `Escape` independent of focus.

Candidate: `main.rs:7807-7814` defines `close_stats_popover_on_escape`, but exact-candidate grep finds no invocation. Root `escape_key_down` at `main.rs:9727-9736` only calls `close_drawer_surface`; the root registration at `main.rs:20695` therefore does not close composer stats. The only stats Escape close is trigger-local at `stats_pills.rs:786-791`.

Reproduction: open a stats popover, press Tab to move focus away without pointer dismissal, then press Escape. Expected closed; candidate remains open.

### 5. `defect.context-popover-trigger-toggle` — residual

Surface: ContextMeter popover dismissal by its own trigger.

Oracle: shared outside-dismissal primitive treats the trigger as inside the root; explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` covers trigger toggle closure.

Candidate: `context_meter.rs:324` uses plain `Toggle`; `context_meter.rs:479` uses panel-only capture-phase `on_mouse_down_out`; no suppression exists. The same GPUI capture-before-click ordering makes the second trigger press reopen rather than close.

### 6. `defect.context-popover-escape-scope` — residual

Surface: ContextMeter Escape dismissal after focus leaves the trigger.

Oracle: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80` uses document-level keydown dismissal while open.

Candidate: Escape handling is trigger-local at `context_meter.rs:325-329`. `input_bar.rs:1194-1200` only dispatches explicit Toggle/Close gestures. Shell `escape_key_down` and the dead `close_stats_popover_on_escape` do not close `context_meter`.

Reproduction: open ContextMeter, press Tab to move focus away without pointer dismissal, then press Escape. Expected closed; candidate remains open.

## Pass/fail matrix summary

- pass: 9
- fail: 6
- warning: 4
- counted defects: 6

The machine-readable matrix is `pass-fail-matrix.json`; exact defect reproduction metadata is `defects.json`.
