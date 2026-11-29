# stats-pills-elapsed-residual validation evidence

Candidate under validation: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot). TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Validation artifacts were written only in this lane directory. No product source was edited; no commit, push, branch switch, or PR was made.

## Verdict

**Fail: 6 counted defects at the exact candidate.** Exact-commit mechanical oracle comparison passes labels/copy, compact-duration formatting, cache-hit rounding, normal context occupancy fallback/clamping, and identification of the production fallback path. It fails six user-visible parity checks:

1. browser-row fallback drops decode timing/tokens when `stepStartTime` is absent (**residual**);
2. browser-row fallback recursively counts nested subcall tool time (**residual**);
3. StatsPills dialogs cannot reliably be dismissed by their own trigger because the former pointer-position suppression is absent (**changed regression versus fleet45's fixed finding**);
4. StatsPills dialogs are no longer closed by document/root-level Escape because `close_stats_popover_on_escape` is dead code (**changed regression versus fleet45's fixed finding**);
5. ContextMeter cannot be closed by its own trigger (**residual**);
6. ContextMeter Escape remains trigger-local rather than document-level (**residual**).

This is not a blind fleet45 copy: the comparator was rerun against `git show c9ff5b7565c004d124b2c523119c712b01256938:...` exact blobs. In particular, fleet45's passing StatsPills trigger/Escape conclusions are stale at c9ff5b75: `StatsPillGesture` now has only `Toggle/Close/CloseAll` (`stats_pills.rs:555-558`), the trigger directly dispatches `Toggle` (`stats_pills.rs:786`), the panel closes on capture-phase outside mouse-down (`stats_pills.rs:703`), and `main.rs` defines but never invokes `close_stats_popover_on_escape` (`main.rs:7807`; only one occurrence in the file).

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`
- Manifest candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (exact match)
- Binary build time in manifest: `2026-11-29T09:59:45.796335+00:00`
- `dsh-gpui` sha256: `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746` (matches manifest)
- `dsh` sha256: `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` (matches manifest)
- Binary sizes match manifest (`dsh-gpui` 59,335,840; `dsh` 58,411,904)
- Verified at: `2026-11-29T10:05:04.248817Z` (`binary-verification.json`)
- Launch time: none; screenshot time: none.

A single mandatory `mkdir /tmp/dsh52-runtime-lock` attempt at about `2026-11-29T10:05Z` failed with `File exists`. The owner file then contained `lane=memory-payload-node-attribution`, pid `34099`, acquired `2026-11-29T10:04:17Z`. This lane did not remove or steal the lock, launched no `dsh`/`dsh-gpui` process, and captured no screenshots. Counted defects are exact static/mechanical source-semantics findings rather than screenshot claims. Runtime detail: `runtime-summary.json`.

## Mechanical pass evidence

Machine-readable detail: `mechanical_compare.json`; compact matrix: `pass-fail-matrix.json`; exact source extracts: `oracle-excerpts.txt` and `rust-candidate-excerpts.txt`.

Passed checks:

1. Exact compared locale copy: 25 keys × 8 locales, zero mismatches (`exact locale copy keys`). This covers StatsPills labels/dialog rows/cache-hit copy and ContextMeter copy.
2. Compact duration acceptance rows: `45.2s`, `2m42s`, `1m40s`, `1m2s`, `0.8s` (`rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:279`).
3. Cache-hit rounding matrix, including partial-hit non-100 cases (`rust/crates/client/ui-core/src/chat/format.rs:36-104`; denominator logic at `stats_pills.rs:266-277`).
4. Context occupancy normal cases: `projectedTokens` preference, `pressureTokens` fallback, clamp at 100%, and zero-percent behavior (`rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:33-47`).
5. Production fallback selection is exact and user-visible: `main.rs:19001` uses `derive_stats_from_browser_rows(&transcript.rows)` when durable `sessionStats` is absent.

## Counted defects

### 1. Residual: browser-row fallback drops decode timing/tokens when `stepStartTime` is absent

Oracle `packages/client/ui-chat/src/client/contract/turn-metrics.ts:36-42` computes `decodeMs` from `firstTokenTime` alone, and `StatsPills.tsx:78-80` adds it whenever output tokens exist. Production GPUI selects `derive_stats_from_browser_rows(&transcript.rows)` when durable `sessionStats` is absent (`rust/apps/dsh-gpui/src/main.rs:19001`). That implementation keeps decode accumulation inside the `(step_start_time, first_token_time)` tuple at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228`.

Reproduction: without durable `sessionStats`, use a settled assistant browser row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Oracle: `decodeMs=3000`, `decodeTokens=60`; candidate browser-row fallback: `0`, `0`.

Fleet45 overlap classification: **residual**.

### 2. Residual: browser-row fallback recursively counts nested subcall tool time

Oracle `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` iterates compatibility nodes; the root tool-result node contributes only its own `time-callTime`. Nested calls remain attached as `subCalls` and are not independent compatibility nodes. Candidate `tool_wall_ms` recursively adds every child at `stats_pills.rs:198-205`, and the production browser-row fallback uses it at `stats_pills.rs:232-233`.

Reproduction: without durable `sessionStats`, use root `callTime=4000/resultTime=7000` and child `callTime=5000/resultTime=5500`. Oracle tool time: `3000ms`; candidate: `3500ms`.

Fleet45 overlap classification: **residual**.

### 3. Changed regression: StatsPills dialog cannot reliably be dismissed by its own trigger

Oracle outside dismissal treats the trigger as inside the root (`useDismissOnOutsidePointer.ts:24-31`), so pressing the same trigger simply toggles closed (`StatsPills.tsx:217`). At c9ff5b75 the Rust trigger directly dispatches plain `Toggle` (`stats_pills.rs:786`) while the panel uses capture-phase `on_mouse_down_out` (`stats_pills.rs:703`). GPUI's `on_mouse_down_out` fires in capture phase when the pointer is outside the panel hitbox. The trigger is outside the panel and remains mounted, so the close can be followed by the same-trigger click dispatching `Toggle` again and reopening the dialog. The fleet45 workaround terms (`ToggleAt`, `CloseOutside`, `suppressed_toggle`, click pointer positions, root pointer sequence) are absent.

Reproduction: open a detailed activity or usage statistics dialog, then press the same pill again. Expected: closes. Actual structural behavior: outside-panel capture close followed by trigger click reopens.

Fleet45 overlap classification: **changed regression** (fleet45 fixed evidence is stale at this candidate).

### 4. Changed regression: StatsPills Escape is not document/root-level

Oracle `stat-dialog.ts:38-47` installs a document-level `keydown` listener while open. Candidate `main.rs:7807-7814` defines `close_stats_popover_on_escape`, but the name occurs only once in `main.rs`; there is no invocation. The only active candidate Escape handling is the trigger-local `.on_key_down` at `stats_pills.rs:787-790`.

Reproduction: open a detailed stats dialog, move focus away from the pill without outside-pointer dismissal (for example Tab), then press Escape. Expected: closes regardless of focus. Actual: no global listener/reducer path closes it.

Fleet45 overlap classification: **changed regression** (fleet45 fixed evidence is stale at this candidate).

### 5. Residual: ContextMeter popover cannot be closed by its own trigger

Oracle explicitly tests that clicking the ContextMeter trigger again closes the dialog (`context-meter.client.spec.tsx:65-67`) because the trigger is inside the outside-dismissal root. Candidate still uses plain `Toggle` on the trigger (`context_meter.rs:324`) and panel-only `on_mouse_down_out` (`context_meter.rs:479`), with InputBar dispatching plain toggle/close (`input_bar.rs:1194-1199`). No suppression or root-containment equivalent exists.

Fleet45 overlap classification: **residual**.

### 6. Residual: ContextMeter Escape remains trigger-local rather than document-level

Oracle `ContextMeter.tsx:73-80` installs a document-level keydown listener while open. Candidate's Escape handling is attached to the trigger (`context_meter.rs:325-329`) and InputBar only maps the local close gesture (`input_bar.rs:1194-1199`). The shell dead stats-popover helper does not close ContextMeter either.

Fleet45 overlap classification: **residual**.

## Non-counted warnings retained

- `contextWindow=0`: oracle arithmetic propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity.
- Stats/Context Escape is additionally inexact for composition/held forms; this is subsumed by the counted global-dismissal defects.
- Static-to-interactive pill state is not interactively reconciled; shell-owned open state can survive projection availability changes in an edge path.
- Fractional output tokens are truncated/rejected by Rust `u64` conversion (`stats_pills.rs:79-82`) although the TypeScript projection accepts finite non-negative fractional numbers. Normal provider/session data uses integers.

## Artifact hygiene

Artifacts are limited to JSON, logs, small scripts, and line-numbered source excerpts. No binary, `node_modules`, payload cache, target directory, or large runtime state was copied. No temporary runtime tree was created. Finalized at `2026-11-29T10:06Z`.
