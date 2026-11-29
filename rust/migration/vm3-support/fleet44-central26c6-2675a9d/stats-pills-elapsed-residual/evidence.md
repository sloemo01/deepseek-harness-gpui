# stats-pills-elapsed-residual validation evidence

Candidate under validation: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation`, central26c6 integration; manifest central commit `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`).
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
No product source was edited; no commit, push, branch switch, or PR was made.

## Verdict

**Fail: 4 counted defects remain.** Labels/copy, compact-duration formatting, cache-hit rounding, normal context occupancy, StatsPills own-trigger close, and plain-Escape StatsPills dismissal pass static/mechanical oracle comparison at the exact candidate. The fleet40 trigger/Escape defect is now split: StatsPills is fixed structurally, while ContextMeter remains defective. Both windowed fallback accounting defects remain because the live GPUI composer still uses `derive_stats_from_browser_rows`.

## Runtime freshness

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`
- Binary: `/Users/devin/dsh-fleet44-runtime/dsh-gpui`
- Manifest candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (matches required candidate)
- `binary_built_at`: `2026-11-29T05:19:43.209565+00:00`
- Binary sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`
- Size: 57,649,424 bytes; hash and size matched the manifest at `2026-11-29T05:36:43.183477Z` (`logs/binary-verification.json`).
- Runtime GUI validation was **blocked by mandatory-lock contention**: `/tmp/dsh44-runtime-lock` remained owned by other lanes (at abandonment, `streaming-autoscroll-residual` pid 71944). This lane never acquired the lock, never launched `dsh-gpui`, and therefore captured no screenshots of its own. It abandoned runtime waiting at `2026-11-29T05:40:47Z` rather than violating serialization. Details are in `runtime-summary.json` and `logs/runtime-actions.jsonl`; the seeded 24 KiB temporary directory was removed. Static exact-commit evidence below is fresh for the exact candidate and does not depend on stale fleet40 runtime screenshots.

## Mechanical pass evidence

Machine-readable detail: `mechanical_compare.json`; matrix: `pass-fail-matrix.json`; exact source extracts: `oracle-excerpts.txt` and `rust-candidate-excerpts.txt`.

Passed checks:

1. Exact compared locale copy: 25 keys × 8 locales, zero mismatches. Representative English strings are in `locale-en-samples.json`.
2. Compact duration acceptance rows: `45.2s`, `2m42s`, `1m40s`, `1m2s`, `0.8s` (`rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:280`).
3. Cache-hit rounding acceptance rows, including partial hits that must not round to 100 (`rust/crates/client/ui-core/src/chat/format.rs:46-123`; usage denominator at `stats_pills.rs:266-277` matches oracle `StatsPills.tsx:108-120`).
4. Context occupancy normal cases: projected-token preference, pressure fallback, clamp at 100%, and zero-percent behavior (`rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:33-47` versus oracle `context-occupancy.ts:15-25`).
5. StatsPills same-trigger dismissal: candidate adds pointer-position suppression (`stats_pills.rs:548-655`), uses click pointer-down positions (`stats_pills.rs:877-886`), and clears suppression at each root pointer sequence (`rust/apps/dsh-gpui/src/main.rs:20449-20451`).
6. StatsPills plain-Escape dismissal is now global for ordinary page/editable focus: root capture routes Escape through `shortcut_key_down` (`main.rs:20447`) and open stats close at `main.rs:9219-9224` / `main.rs:7216-7231`.

## Counted defects

### 1. Residual: browser-row fallback drops decode timing/tokens when `stepStartTime` is absent

Oracle `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes `decodeMs` from `firstTokenTime` alone, and `StatsPills.tsx:73-81` adds it whenever output tokens exist. The live GPUI composer selects `derive_stats_from_browser_rows(&transcript.rows)` when the durable projection is absent (`rust/apps/dsh-gpui/src/main.rs:18796-18799`). That implementation keeps decode accumulation inside the `(step_start_time, first_token_time)` tuple at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:220-229`.

Reproduction: without durable `sessionStats`, use a completed assistant row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Oracle: `decodeMs=3000`, `decodeTokens=60`; Rust browser-row fallback: `0`, `0`. The separate conversation-node fallback was improved, but production does not use it.

Fleet40 classification: **residual**.

### 2. Residual: browser-row fallback recursively counts nested subcall tool time

Oracle `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` iterates compatibility nodes; the root tool-result node contributes only its own `time-callTime`. Nested calls remain attached as `subCalls` and are not independent compatibility nodes. Rust `tool_wall_ms` recursively adds every child at `stats_pills.rs:198-205` and the production row fallback uses it at `stats_pills.rs:232-233`.

Reproduction: root tool 4000→7000 with nested child 5000→5500. Oracle `toolMs=3000`; Rust `toolMs=3500`.

Fleet40 classification: **residual**.

### 3. Residual for ContextMeter, fixed for StatsPills: open popover cannot be dismissed by its own trigger

Oracle outside-dismiss logic (`packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31`) treats the trigger as inside the root, so the trigger click toggles closed; `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` asserts that behavior. GPUI `on_mouse_down_out` is capture-phase and hitbox-scoped (`gpui-0.2.2/src/elements/div.rs:221-235`). ContextMeter still combines plain trigger `Toggle` (`rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324`) with panel-only outside `Close` (`context_meter.rs:479`): capture close runs first, then the click toggles the meter open again.

Reproduction: open the context popover, then press the same context trigger again. Oracle closes; candidate ContextMeter remains open.

Fleet40 classification: **residual** for ContextMeter; **fixed** for StatsPills through the new suppression reducer.

### 4. Residual for ContextMeter: Escape close is trigger-local rather than document-level

Oracle ContextMeter registers a document keydown listener while open (`packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`). Candidate ContextMeter still attaches Escape only to its trigger (`context_meter.rs:325-329`). The InputBar dispatch merely toggles/closes the local state (`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1301-1308`) and the GPUI root stats Escape path does not close ContextMeter.

Reproduction: open the context popover, move focus away from its trigger without an outside pointerdown (for example keyboard focus navigation), then press Escape. Oracle closes; candidate ContextMeter does not necessarily receive the key.

Fleet40 classification: **residual** for ContextMeter; plain-focus StatsPills behavior is **fixed**, with narrower modifier/terminal caveats below.

## Non-counted warnings

- `contextWindow=0`: oracle arithmetic propagates NaN, while Rust hard-codes 100%; valid projections require positive capacity (`context_meter.rs:37-43`).
- Plain StatsPills Escape is fixed, but root shortcut logic filters held/composing/modified Escape before the popover branch (`main.rs:9195-9204`) and returns early for terminal focus (`main.rs:9189-9194`), so it is not an exact document-listener equivalent in those edge paths.
- Shell-owned open state has no interactive-identity reconciliation in `apps/dsh-gpui`; if a static detailed pill becomes interactive while pinned open, a dialog can appear without a fresh gesture. Performance-mode changes do reset state.
- Fractional output-token values are truncated/rejected by Rust `u64` conversion (`stats_pills.rs:80-83`) although the TypeScript projection accepts finite non-negative fractional numbers. Normal provider/session data uses integers.

## Artifact hygiene

Artifacts are limited to screenshots, logs, JSON, small scripts, and line-numbered excerpts. No binary, `node_modules`, payload cache, target directory, or large runtime state is copied here. Lane temporary state is `/tmp/dsh44-stats-pills-runtime` and is removed by the runtime driver after measurement.
