# fleet50 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 6 counted defects**  
Runtime: **blocked** (fresh fleet50 build manifest absent; no app process launched)

## Method

- Rust evidence came only from `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` against `/Users/devin/repos/deepseek-harness-gpui`; the mutable checkout was not used as source evidence and no branch was switched.
- Oracle evidence came from `/Users/devin/repos/deepseek-harness` at the commit above.
- `mechanical_compare.py` implements the oracle/candidate accounting cases mechanically and emits `mechanical_compare.json`.
- Line-numbered exact-source snippets are in `rust-candidate-excerpts.txt` and `oracle-excerpts.txt`.
- No product source files were edited, no commits/pushes/PRs were made, no cargo builds or dependency installs were run.

## Passes

- Exact locale/copy comparison: **0 mismatches** across 25 lane-relevant keys x 8 locales (`chat`, `conversation`, and common token magnitude keys). See `mechanical_compare.json` check `exact locale copy keys`.
- Compact duration formatting matches oracle acceptance examples: `45230ms -> 45.2s`, `162000ms -> 2m42s`, `100000ms -> 1m40s`, `62000ms -> 1m2s`, `800ms -> 0.8s` (`stats_pills.rs:279-299`, oracle `StatsPills.tsx:91-99`).
- Cache-hit rounding matrix passes all oracle acceptance rows, including high-precision partial-hit cases and exact 100% (`rust/crates/client/ui-core/src/chat/format.rs:46-123`, oracle `token-format.ts:67-98`).
- Context occupancy normal cases match: `projectedTokens` preference, `pressureTokens` fallback, 100% clamp, and zero-percent behavior (`context_meter.rs:33-47`, oracle `context-occupancy.ts:15-25`).
- Production fallback selection is confirmed: when durable `sessionStats` is absent, GPUI uses `derive_stats_from_browser_rows(&transcript.rows)` at `rust/apps/dsh-gpui/src/main.rs:18759-18762`, so browser-row fallback semantics are user-visible.

## Counted defects

### 1. `defect.fallback-decode-missing-start` — residual

Oracle: `turn-metrics.ts:34-42` computes `decodeMs` whenever `firstTokenTime` exists, independent of `stepStartTime`; `StatsPills.tsx:78-80` sums it when output tokens exist.  
Candidate: `stats_pills.rs:219-228` nests decode accumulation inside `if let (Some(start), Some(first))`, so a row with `stepStartTime=null, firstTokenTime=1800, completedTime=4800, outputTokens=60` yields decode `0/0` instead of `3000ms/60 tokens`. This is user-visible because production chooses this fallback at `main.rs:18759-18762` when `sessionStats` is absent.

Reproduction: remove/absent the durable `sessionStats` projection, seed the settled assistant row above, then open activity statistics.

### 2. `defect.fallback-recursive-tool-time` — residual

Oracle: `StatsPills.tsx:62-65` counts only direct compatibility `tool-result` nodes.  
Candidate: `stats_pills.rs:197-205` recursively sums `sub_calls` and `stats_pills.rs:231-233` adds that recursive total for every browser tool row. Root `4000→7000` plus child `5000→5500` yields oracle `3000ms` vs candidate `3500ms`. The candidate's own test at `stats_pills.rs:985-994` explicitly expects `3500`, confirming the behavior is intentional in the Rust implementation but not oracle-equivalent.

### 3. `defect.stats-popover-trigger-toggle` — new regression / fleet45 fixed evidence is stale

Oracle: the root contains both trigger and panel; `useDismissOnOutsidePointer.ts:24-31` does not close for a press on the trigger, so the second activation toggles closed.  
Candidate: fleet45/fleet48 had a `ToggleAt`/`CloseOutside`/`suppressed_toggle` workaround. At this candidate it is gone: `StatsPillGesture` is only `Toggle/Close/CloseAll` (`stats_pills.rs:555-578`), the panel uses plain capture outside-close (`stats_pills.rs:703`) and the trigger uses plain click toggle (`stats_pills.rs:786`). GPUI remains version `0.2.2`, whose `on_mouse_down_out` fires during capture when outside the panel (`gpui-0.2.2/src/elements/div.rs:221-235`); GPUI runs all frame mouse listeners in capture before bubble listeners (`gpui-0.2.2/src/window.rs:3691-3714`). Thus pressing the same open pill first capture-closes the panel and the following click toggles it open again.

Reproduction: open activity or usage stats, then press the same pill again. Expected closed; actual reopened/still open.

### 4. `defect.stats-popover-escape-scope` — new regression / fleet45 fixed evidence is stale

Oracle: `stat-dialog.ts:34-47` installs a document-level `keydown` listener while open; focus location does not matter.  
Candidate: `close_stats_popover_on_escape` still exists at `main.rs:7637-7644`, but exact-source grep finds no `self.close_stats_popover_on_escape(` invocation. The root Escape handler (`main.rs:9554-9564`, installed at `main.rs:20481`) only calls `close_drawer_surface`; that method (`main.rs:10649-10673`) closes terminal menu/settings/more/drawer surfaces, not composer stats. The only remaining stats Escape close is trigger-local (`stats_pills.rs:786-791`).

Reproduction: open stats, Tab focus away from the pill without an outside pointer dismissal, press Escape. Expected closed; actual remains open.

### 5. `defect.context-popover-trigger-toggle` — residual

Oracle: same root-contained trigger semantics; explicitly tested by `context-meter.client.spec.tsx:65-67`.  
Candidate: ContextMeter still uses plain trigger `Toggle` (`context_meter.rs:324`) and panel-only `on_mouse_down_out` close (`context_meter.rs:479`). With GPUI capture-phase outside-close ordering, the second press closes in capture and reopens on click.

### 6. `defect.context-popover-escape-scope` — residual

Oracle: `ContextMeter.tsx:73-80` uses a document-level Escape listener.  
Candidate: Escape handling remains on the trigger (`context_meter.rs:325-329`). InputBar dispatch (`input_bar.rs:1194-1200`) only applies explicit `Toggle`/`Close` gestures, and shell Escape handling (`main.rs:9554-9564`) never closes `context_meter`.

Reproduction: open ContextMeter, move focus away from its trigger (for example Tab) without pointer dismissal, press Escape. Expected closed; actual remains open.

## Non-counted warnings retained

- Zero-capacity context occupancy: oracle propagates `NaN` for `0/0`; Rust hard-codes 100%. Not counted because valid projections require positive capacity.
- Static-to-interactive pill state transition remains an edge warning: shell-owned `ComposerStatsOpen` has no interactive-identity reconciliation.
- Fractional `outputTokens` are truncated by Rust `as u64`, while TypeScript accepts finite non-negative fractional numbers. Not counted for normal integer provider usage.
- Escape modifier/IME exactness is subsumed by the counted stats-Escape regression rather than counted separately.

## Runtime freshness / serialization

- Required manifest path: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`.
- At checks near `2026-11-29T08:40:01Z`, `2026-11-29T08:46:44Z`, and `2026-11-29T08:48:41Z`, both the manifest and `/Users/devin/dsh-fleet50-runtime` were absent (`runtime-manifest-checks.log`).
- Because no manifest-described binary existed, no sha256/mtime could be verified and no runtime launch occurred. No `dsh`, `dsh-gui`, or app process was started; therefore no screenshots exist and the `/tmp/dsh50-runtime-lock` mkdir lock was not acquired.
- `binary_built_at` is intentionally empty in `result.json`.

## Artifact hygiene

Only JSON, markdown, plain-text excerpts/logs, and the small comparison script are present. No binaries, `node_modules`, payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied. No temp runtime state needed cleanup because no runtime was launched.
