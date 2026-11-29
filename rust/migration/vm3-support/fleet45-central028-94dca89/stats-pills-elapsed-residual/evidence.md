# stats-pills-elapsed-residual validation evidence

Candidate under validation: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration; runtime manifest central marker `028c2cb85`). TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Validation artifacts were written only in this lane directory. No product source was edited; no commit, push, branch switch, or PR was made.

## Verdict

**Fail: 4 counted defects remain residual at the exact candidate.** Exact-commit mechanical oracle comparison passes labels/copy, compact-duration formatting, cache-hit rounding, normal context occupancy fallback/clamping, StatsPills own-trigger dismissal, and ordinary StatsPills Escape dismissal. The four fleet44 defects remain: browser-row fallback drops decode when `stepStartTime` is absent, browser-row fallback recursively counts nested tool time, ContextMeter cannot be closed by its own trigger, and ContextMeter Escape is trigger-local rather than document-level.

This is not a blind fleet44 copy: the lane reran the mechanical comparator at `94dca89161d346718661593dcac0d0b06be36273`, extracted fresh line-numbered source with `git show`, and compared blob identities. `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `generated.rs`, `format.rs`, and `controls.rs` are byte-identical to fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`. `main.rs` changed only by the 166-line model-picker insertion; the zero-context diff contains none of the relevant behavior terms (`derive_stats_from_browser_rows`, `close_stats_popover_on_escape`, `context_meter`, `begin_pointer_sequence`, `capture_key_down`, `composer_stats_open`). See `candidate-blob-comparison.json`.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Binary: `/Users/devin/dsh-fleet45-runtime/dsh-gpui`
- Manifest candidate: `94dca89161d346718661593dcac0d0b06be36273` (exact match)
- Binary build time: `2026-11-29T06:01:22.763363+00:00`
- Binary mtime in manifest: `2026-11-29T06:01:22.634499+00:00`
- Binary sha256: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` (matches manifest)
- Binary size: `58,362,464` bytes (matches manifest)
- Verified at: `2026-11-29T06:03:47.551512Z`
- Launch time: none; screenshots: none.

The runtime driver seeded an isolated session and then attempted the mandatory mkdir lock for five seconds. `/tmp/dsh45-runtime-lock` was owned by another fleet45 lane, so no `dsh-gpui` process was launched. At the final recorded check (`2026-11-29T06:07:33.380200Z`) the lock owner was `memory-base-light`, pid `13468`, an active process. This lane did not remove or steal the lock. The temporary `/tmp/dsh45-stats-pills-runtime` tree was removed. Details: `runtime-summary.json`, `logs/binary-verification.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-state.json`.

Because runtime interaction was serialization-blocked, popover conclusions are exact static/mechanical findings rather than screenshot claims. The counted accounting defects are source-semantics defects independent of rendering; the ContextMeter trigger/Escape defects are explicit event-handler wiring mismatches against tested oracle behavior.

## Mechanical pass evidence

Machine-readable detail: `mechanical_compare.json`; compact matrix: `pass-fail-matrix.json`; exact source extracts: `oracle-excerpts.txt` and `rust-candidate-excerpts.txt`.

Passed checks:

1. Exact compared locale copy: 25 keys × 8 locales, zero mismatches (`exact locale copy keys`).
2. Compact duration acceptance rows: `45.2s`, `2m42s`, `1m40s`, `1m2s`, `0.8s` (`rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:280`).
3. Cache-hit rounding matrix, including partial-hit non-100 cases (`rust/crates/client/ui-core/src/chat/format.rs:36-104`; denominator logic at `stats_pills.rs:266-277`).
4. Context occupancy normal cases: `projectedTokens` preference, `pressureTokens` fallback, clamp at 100%, and zero-percent behavior (`rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:33-47`).
5. StatsPills same-trigger dismissal: candidate retains pointer-position suppression (`stats_pills.rs:641-648`), click pointer-down positions (`stats_pills.rs:877-886`), and root pointer-sequence clearing (`rust/apps/dsh-gpui/src/main.rs:20615-20620`).
6. StatsPills plain-Escape dismissal: root capture key handling reaches `close_stats_popover_on_escape` (`main.rs:7377-7385`, `main.rs:20613`).

## Counted defects

### 1. Residual: browser-row fallback drops decode timing/tokens when `stepStartTime` is absent

Oracle `packages/client/ui-chat/src/client/contract/turn-metrics.ts:39-42` computes `decodeMs` from `firstTokenTime` alone, and `StatsPills.tsx:78-80` adds it whenever output tokens exist. Production GPUI still selects `derive_stats_from_browser_rows(&transcript.rows)` when durable `sessionStats` is absent (`rust/apps/dsh-gpui/src/main.rs:18957-18960`). That implementation keeps decode accumulation inside the `(step_start_time, first_token_time)` tuple at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:220-228`.

Reproduction: without durable `sessionStats`, use a settled assistant browser row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Oracle: `decodeMs=3000`, `decodeTokens=60`; candidate browser-row fallback: `0`, `0`.

Fleet44 overlap classification: **residual**.

### 2. Residual: browser-row fallback recursively counts nested subcall tool time

Oracle `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` iterates compatibility nodes; the root tool-result node contributes only its own `time-callTime`. Nested calls remain attached as `subCalls` and are not independent compatibility nodes. Candidate `tool_wall_ms` recursively adds every child at `stats_pills.rs:198-205`, and the production row fallback uses it at `stats_pills.rs:232-233`.

Reproduction: root tool 4000→7000 with nested child 5000→5500. Oracle `toolMs=3000`; candidate `toolMs=3500`.

Fleet44 overlap classification: **residual**.

### 3. Residual: ContextMeter cannot be dismissed by its own trigger

Oracle outside-dismiss logic (`packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31`) treats the trigger as inside the root, so the trigger click toggles closed; `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` explicitly asserts that behavior. Candidate ContextMeter still combines plain trigger `Toggle` (`rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324`) with panel-only outside `Close` (`context_meter.rs:479`). GPUI capture ordering closes first, then the click toggles the meter open again. The StatsPills suppression reducer was not ported.

Reproduction: open the context popover, then press the same context trigger again. Oracle closes; candidate ContextMeter remains open.

Fleet44 overlap classification: **residual** for ContextMeter. StatsPills remains **fixed**.

### 4. Residual: ContextMeter Escape close is trigger-local rather than document-level

Oracle ContextMeter registers a document keydown listener while open (`packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80`). Candidate ContextMeter attaches Escape only to its trigger (`context_meter.rs:325-329`). The InputBar dispatch merely toggles/closes local state (`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1301-1308`), and the shell Escape path at `main.rs:7377-7385` closes composer stats/usage, not `context_meter`.

Reproduction: open the context popover, move focus away from its trigger without an outside pointerdown (for example with Tab), then press Escape. Oracle closes; candidate ContextMeter is not guaranteed to receive the key and has no document-level close path.

Fleet44 overlap classification: **residual** for ContextMeter. Ordinary StatsPills Escape remains **fixed**, subject to the narrower warning below.

## Non-counted warnings

- `contextWindow=0`: oracle arithmetic propagates NaN for 0/0, while Rust hard-codes 100%; valid projections require positive capacity (`context_meter.rs:37-43`).
- StatsPills Escape is not exact for held/composing/modified Escape or terminal-focus early-return paths: root shortcut logic filters these before the popover branch (`main.rs:9348-9363`).
- Static-to-interactive pill state is not interactively reconciled; a shell-owned open state can survive projection availability changes in an edge path.
- Fractional output tokens are truncated/rejected by Rust `u64` conversion (`stats_pills.rs:80-82`) although the TypeScript projection accepts finite non-negative fractional numbers. Normal provider/session data uses integers.

## Fleet44 overlap summary

- `fallback_decode_missing_start`: **residual**
- `fallback_recursive_tool_time`: **residual**
- `context_popover_trigger_toggle`: **residual**
- `context_popover_escape_scope`: **residual**
- StatsPills trigger toggle and plain-Escape dismissal: still **fixed**
- New counted defects at this candidate: **none**

## Artifact hygiene

Artifacts are limited to JSON, logs, small scripts, and line-numbered excerpts. No binary, `node_modules`, payload cache, target directory, or large runtime state was copied. `logs/seeded-session.v4.jsonl` is a small normalized session seed produced before lock acquisition. `/tmp/dsh45-stats-pills-runtime` was removed. Finalized at `2026-11-29T06:07:18.956988Z`.
