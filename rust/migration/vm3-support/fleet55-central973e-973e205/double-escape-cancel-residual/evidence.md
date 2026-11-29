# fleet55 lane `double-escape-cancel-residual`

Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (direct central `gpui-rust-rewrite` snapshot)  
Lane result: **fail — residual critical regression**  
Artifacts: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/double-escape-cancel-residual`

## Verdict

The fleet54 critical regression is still present at exact central `973e2052`. The production GPUI shell has no wired double-Escape cancellation path. Exact-source inspection and a fresh runtime probe agree:

- `rust/apps/dsh-gpui/src/main.rs:9561-9570` handles bubble-phase Escape only by calling `close_drawer_surface` and stopping propagation.
- `rust/apps/dsh-gpui/src/main.rs:10662-10686` closes terminal menu/settings/more/drawer surfaces only; it never resolves a session/turn or calls cancellation.
- `rust/apps/dsh-gpui/src/main.rs:20647-20654` registers configurable shortcut capture plus this Escape handler, but no fixed stop input, fixed-input observer, stop sequence, cancellation adapter, or reset invalidation.
- `rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5` exports only `contracts`; the adjacent `stop.rs` and `shortcut.rs` files remain orphan/dead code.
- The fresh runtime left turn 1 with no `turn/end` and no interrupted assistant message after a quick double-Escape, an expiry/rearm triple-press probe, and a pointer-reset probe.

This is not a blind carryover: the focused fleet54-to-fleet55 diff (`fleet54-to-fleet55-relevant-diff.txt`) shows no changes in the u121c stop/shortcut files, fixed-stop registration files, shortcut configuration, or cancellation session unit; `main.rs` changed elsewhere for post-fleet54 host-event/question work, not cancellation wiring. I nevertheless reinspected exact candidate source and reran the runtime probe against the fresh fleet55 binary.

## Runtime evidence

Binary freshness:

- Manifest copy: `build-manifest-copy.json`
- Verification: `binary-verification.json`
- `dsh-gpui` sha256: `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a` (matches manifest)
- `dsh` sha256: `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b` (matches manifest)
- Binary built at: `2026-11-29T12:16:25.255056+00:00`
- Binary verified at: `2026-11-29T12:18:40.394039Z`

Serialized runtime:

- Lock acquired: `2026-11-29T12:21:56.468440Z`
- Launch: `2026-11-29T12:21:56.469500Z`
- Backend ready: `2026-11-29T12:22:17.621483Z`
- First screenshot: `2026-11-29T12:22:21.275781Z`
- Final screenshot: `2026-11-29T12:22:29.942228Z`
- Lock released: `2026-11-29T12:22:31.180380Z`
- Driver exit: `0`
- Isolated temp `/tmp/dsh55-double-escape-cancel-residual` was removed afterward.

Probe details from `runtime-actions.jsonl`, `session-analysis.json`, and `runtime-summary.json`:

1. Submitted `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ...`.
2. Before Escape, session events included `turn/start`, `step/start`, `request/header`, `user/message`, and the primary inbox splice. Turn 1 had no `turn/end`; this proves an active model turn/request. Durable partial assistant chunks are not written before completion/interruption in this session format, so first-token visibility is not independently claimed.
3. Quick Escape presses:
   - first before `2026-11-29T12:22:22.530156Z`
   - second before `2026-11-29T12:22:22.760585Z`
   - interval `230.429 ms` before-to-before, `228.056 ms` after-to-after, inside the default 500 ms oracle interval.
   - Result: `quick_escape_turn_end_reasons=[]`, `quick_escape_assistant_interrupted=false`.
4. Expiry/rearm generation probe:
   - first `2026-11-29T12:22:24.512826Z`
   - second after default expiry `2026-11-29T12:22:25.331171Z`
   - third within the second press's fresh interval `2026-11-29T12:22:25.576791Z`
   - Result: `expiry_probe_turn_end_reasons=[]`.
5. Pointer-reset probe:
   - Escape, pointer click inside composer, Escape.
   - Result: no cancellation. This is **inconclusive** for reset correctness because cancellation is entirely absent; the static evidence shows no reset wiring.
6. Final state: `final_turn_end_reasons=[]`, `final_assistant_interrupted=false`, total session events `17` when the process tree was killed.

Screenshots:

- `01-initial.png`
- `02-live-stream-before-escape.png`
- `03-after-quick-double-escape.png`
- `04-after-expiry-generation-probe.png`
- `05-after-pointer-reset-probe.png`
- `06-final.png`

`03` through `06` are pixel-identical, corroborating no visible cancellation state transition. The important negative evidence is the session event stream, not pixels alone.

## Static oracle comparison

TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-commit.txt`). Exact excerpts are in `oracle-excerpts.txt`; candidate excerpts are in `candidate-excerpts.txt`; machine-readable checks are in `static-checks.json`.

Key oracle behavior:

- `packages/client/ui-conversation/src/client/apply.ts:286-288` installs `installStopShortcut` as a scoped effect.
- `packages/client/ui-conversation/src/client/apply.ts:289-296` registers fixed `response.stop` with keys `['Esc', 'Esc']`.
- `packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64` receives fixed input, rejects repeat/composition/defaultPrevented/modifiers/modal/terminal/non-Conversation/approval/iframe/xterm/inert targets, resolves the current binding and turn, consumes valid Escape input, passes the live binding object as generation identity, and establishes watchers whose invalidation resets the pending press.
- `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52` clears prior state, compares session/turn/generation/region identity, uses an inclusive deadline, rereads the configured interval for each first press, and schedules expiry at interval+1.
- `packages/client/shortcuts/src/index.ts:9-12` declares `stopSequenceMs` volatile with default 500; `packages/client/shortcuts/src/client/index.ts:84-86` reads current synced config.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388` stores stop failure in `promptError`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141` surfaces that failure in the composer toast.

Candidate mismatches:

1. **No production path**: no `StopSequence`, `EscapeShortcut`, `observe_fixed_input`, `cancel_active_session`, or `stop_sequence_ms` reference in the production GPUI shell. Binary negative corroboration: no `response.stop` or double-Escape implementation strings.
2. **Dead implementation**: u121c `stop.rs` and `shortcut.rs` are present but not exported/compiled.
3. **Even if wired, incomplete outer semantics**:
   - `shortcut.rs:81-85` freezes `interval.as_millis()` at construction instead of reading volatile `stopSequenceMs` on every first press.
   - `shortcut.rs:84` passes an empty release closure, so no watcher release/establishment semantics exist.
   - `shortcut.rs:116-121` hardcodes `generation: 0` rather than using live binding identity, so binding replacement cannot invalidate a pending first press through generation mismatch.
   - No production adapter invalidates the sequence on non-Escape input, pointer, focus/blur/composition/modal/lifecycle changes.
   - Positive narrow parity: `stop.rs:83-127` itself now mechanically resembles sequence-local oracle timing (inclusive deadline, clear-before-cancel/rearm, callback interval read, interval+1 expiry), but it is dead code and the outer shortcut negates important parts.
4. **`response.stop` metadata absent**: `apply.rs:395-406` is dead; production registration at `shortcuts.rs:249-267` loops only `ui::fixed_commands`; `fixed.rs:28-52` still has only move/select/dismiss. The `u142c/mod.rs:59-62` response.stop mention is ordering logic only.
5. **Failure surface absent**: lower `session.rs:625-630` records `prompt_error`, but `main.rs` has no `prompt_error` reference, hardcodes `InputBarFacts.toast` to `None` at `main.rs:18921`, and `stop_composer` writes cancellation failure only to `runtime.error` at `main.rs:13531-13534`.

## Defects and overlap classification

Defect count: **4**. See `defects.json` for full reproduction evidence.

- D1 residual critical: production double-Escape cancellation absent/unwired.
- D2 residual high: orphan implementation remains uncompiled and outer timing/reset/generation semantics mismatch oracle even if wired.
- D3 residual fleet45 R4: fixed `response.stop` registration/reference absent.
- D4 residual fleet45 R5: cancellation failure not surfaced in composer promptError toast slot.

Fleet45 overlap:

- R1/R2/R3/R6: **stale-subsumed-by-regression** — their over-cancellation/reset/eligibility reproductions cannot occur because no cancellation path exists; the missing semantics are subsumed by D1/D2.
- R4: **residual**.
- R5: **residual**.

## Exact commands run

Also recorded in `commands.log`.

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/double-escape-cancel-residual
cat /Users/devin/dsh-fleet55-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet55-runtime/dsh /Users/devin/dsh-fleet55-runtime/dsh-gpui
stat -f '%N %m %Sm %z' /Users/devin/dsh-fleet55-runtime/dsh /Users/devin/dsh-fleet55-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui grep -nE 'StopSequence|EscapeShortcut|stop_sequence|cancel_active_session|fixed_stop_shortcut|observeFixedInput|observe_fixed_input|response\.stop|prompt_error|escape_key_down|close_drawer_surface' 973e20525b92dc7cd03d9f693c4dac30531dc9eb -- rust/apps rust/crates/client rust/crates/api
python3 static_validate.py
python3 run-runtime.py    # NVIDIA_NIM_API_KEY bound as a secret in the process environment; no secret written to artifacts
python3 analyze_runtime.py
```

No product source was edited, no branch was switched, no commit/push/PR occurred, and no binaries or large runtime state were copied into artifacts.
