# stats-pills-elapsed validation evidence

Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`.
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (2026-11-22T16:50:28+08:00).
No product source was edited; no commit/push/PR was made.

## Verdict

Static/mechanical oracle comparison is complete and counts **4 defects**. Runtime freshness and backend launch are verified, but interactive popover driving is **not claimed** because the serialized GUI lock remained contended by other lanes. The one launch screenshot is evidence only for startup freshness/layout, not popover parity.

## Runtime freshness

- Manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json`
- Binary: `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`
- `binary_built_at`: `2026-11-29T03:47:29Z`
- sha256: `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`
- size: 52,269,216 bytes; hash/size matched manifest (`logs/binary-verification.json`)
- Verified at `2026-11-29T03:59:50.370549Z`
- Final launch attempt: `2026-11-29T04:12:20.350444Z`; launch screenshot overwritten at `2026-11-29T04:12:58.352313Z`. Earlier successful backend-ready launch: launched `2026-11-29T04:07:30.801543Z`, backend ready `2026-11-29T04:07:35.094800Z`, screenshot `2026-11-29T04:07:36.875650Z`.
- Exact launch/action/screenshot timestamps and hashes: `logs/runtime-actions.jsonl`.

The seeded v4 session (`logs/seeded-session.v4.jsonl`) used two zstd frames, matching the physical format requirement that frame one be exactly one newline-terminated header. Workspace bootstrap indexed it (`logs/bootstrap-workspace-record.json`). Expected oracle fold for that seed is `seeded-session-expected.json`:

```json
{"sessionStats":{"turns":1,"steps":2,"llmMs":349,"toolMs":50,"ttftMs":189,"ttftSteps":2,"decodeMs":160,"decodeTokens":893},"tokenUsage":{"uncachedInputTokens":1075,"outputTokens":893,"cacheReadTokens":17024,"cacheWriteTokens":0}}
```

The final backend-ready flag was false because the driver's fixed 35s stderr wait raced backend startup under GUI-lock contention; the process did launch. This does not affect static defect evidence, but no interactive popover result is inferred from it.

## Mechanical pass evidence

See `mechanical_compare.json` and line-numbered extracts in `oracle-excerpts.txt` / `rust-central-excerpts.txt`.

Passed checks include:

1. Exact compared locale copy: 25 keys × 8 locales, zero mismatches.
2. Compact duration formatting acceptance matrix: `45.2s`, `2m42s`, `1m40s`, `1m2s`, `0.8s`.
3. Cache-hit exact rounding matrix, including `99.995`, `99.998`, and high-precision cases.
4. Normal context occupancy: projected-token preference, pressure fallback, clamp at 100%, and zero-used behavior.
5. Production wiring prefers durable `sessionStats`, `tokenUsage`, `contextPressure`, and `contextBreakdown` projections and feeds context facts into `InputBar`.

## Counted defects

### 1. Browser-row fallback drops decode timing/tokens when `stepStartTime` is absent

Oracle: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes `decodeMs` from `firstTokenTime` alone. Rust production browser-row fallback in `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode accumulation inside the `(step_start_time, first_token_time)` tuple.

Reproduction: without durable `sessionStats`, use a completed assistant row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Oracle: `decodeMs=3000`, `decodeTokens=60`; Rust fallback: `0`, `0`.

### 2. Fallback recursively counts nested subcall tool time

Oracle `packages/client/ui-chat/src/client/chat/StatsPills.tsx:53-84` iterates only direct conversation nodes; a direct `tool-result` node contributes its own `time-callTime`. Tool child calls are nested lifecycles, not independent top-level nodes. Rust `fold_conversation_tool_time` at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:128-140` recursively adds `sub_calls` and is used by fallback logic around lines 197-205.

Reproduction: root tool 4000→7000 with nested child 5000→5500. Oracle `toolMs=3000`; Rust `toolMs=3500`.

### 3. Open popover cannot be dismissed by pressing its own trigger again

Oracle outside-dismiss logic (`packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31`) treats the trigger as inside, so the trigger click toggles the dialog closed; `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` asserts this. In GPUI 0.2.2, `on_mouse_down_out` is capture-phase and hitbox-scoped (`gpui-0.2.2/src/elements/div.rs:226-235`). Rust attaches outside-close only to the panel (`stats_pills.rs:703`, `context_meter.rs:479`) and toggle to the trigger (`stats_pills.rs:786`, `context_meter.rs:324`). Capture outside-close runs before trigger click, then the click reopens the popover.

Reproduction: open activity/usage/context popover, press the same pill/meter trigger again. Oracle closes; Rust remains open.

### 4. Escape close is trigger-local rather than document-level

Oracle registers document-level keydown dismissal while open (`stat-dialog.ts:34-46`; `ContextMeter.tsx:73-80`). Rust attaches Escape handlers to the trigger elements (`stats_pills.rs:787-790`, `context_meter.rs:325-329`).

Reproduction: open a popover, move keyboard focus away from the trigger without an outside pointerdown, press Escape. Oracle closes; Rust does not necessarily receive the key.

## Non-counted warnings

- Zero-capacity context input diverges (`NaN` oracle arithmetic versus Rust 100%) but valid oracle projections require positive integer `contextWindow`.
- Fractional output token accounting diverges, but released session-format token counts are non-negative safe integers.
- Shell-owned open state can survive a narrow static-to-interactive pill transition within one session/mode; normal session and performance-mode switches reset it.

## Runtime blocker / residual

The lane honored `/tmp/dsh40-ui-lock`. It acquired the lock for launch and one attempted seed-selection click, but sustained ownership by other lanes prevented completion of the popover interaction sequence within the validation window. No same-trigger/outside/Escape runtime screenshot is claimed. The static event-order evidence above is mechanical and sufficient for defects 3-4; a follow-up runtime lane can use the prepared scripts in `driver/` and the seeded session format documented in `logs/seeded-session.v4.jsonl`.

## Artifact hygiene

Large runtime payload `legacy-plugin-payload` was deleted during validation. Full copied product source files were removed from `src/`; retained evidence is screenshots, logs, JSON, scripts, and line-numbered excerpts only. Temporary `/tmp/dsh40-stats-pills-runtime` was removed after evidence copying.
