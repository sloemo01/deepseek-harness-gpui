# double-escape-cancel validation evidence

- Lane: `double-escape-cancel`
- Overall status: **fail** (static oracle comparison is decisive; runtime validation could not start because the fleet build manifest was absent)
- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (committer timestamp `2026-11-28T19:33:28-08:00`)
- Rust repository: `/Users/devin/repos/deepseek-harness-gpui`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured: `2026-11-29T03:44:07Z`
- Runtime/binary evidence: none. `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at poll timestamps `2026-11-29T03:36:37Z`, `2026-11-29T03:41:41Z`, `2026-11-29T03:43:10Z`, and `2026-11-29T03:43:29Z`, and `2026-11-29T03:46:58Z`. No binary was launched, no UI lock was acquired, and no screenshots were taken. `binary_built_at` is therefore empty in `result.json`.
- Exact source excerpts: [`source-excerpts.txt`](source-excerpts.txt)

## Oracle contract mechanically extracted

The TypeScript oracle requires:

1. Two independent, unmodified Escape presses in a focused Chat or Composer. The first valid press is consumed and arms a sequence; only the second press requests cancellation.
2. The maximum interval is the shortcuts plugin volatile `stopSequenceMs`, default `500` ms, validated to `1..2_147_483_646`; each first press rereads the current value (`packages/client/shortcuts/src/index.ts:9-12`, `packages/client/ui-conversation/src/client/stop-sequence.ts:48-50`). The endpoint is inclusive (`stop-sequence.ts:41`, test lines `31-36`).
3. The sequence never combines across Session, turn, Session-binding generation, or input-region identity (`stop-sequence.ts:41-44`, tests lines `60-72`).
4. Repeat/composition/default-prevented/modified keys, modals, terminal ownership, approvals/iframes/xterm/inert descendants, missing binding, non-running/removed session, non-continuable child, or a pending interaction reset or refuse the sequence (`stop-shortcut.ts:34-56`). Turn/session/pending-interaction watches invalidate an armed first press (`stop-shortcut.ts:58-62`).
5. The second press uses the same scoped cancellation as the Stop button (`apply.ts:262-265`, `apply.ts:286-288`); the fixed command `response.stop` is registered with visible keys `Esc`, `Esc` (`apply.ts:289-296`).
6. Cancellation failures are stored as `promptError` with `op: 'stop'` (`packages/api/session-controller/src/client/sessions/session.ts:371-388`) and surfaced in the composer toast as diagnostic message plus code (`packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`).

## Rust/GPUI findings at the exact central commit

### Partial implementation exists but is dead code

`rust/crates/client/ui-conversation/src/units/u121c/stop.rs` contains a close port of the oracle timer and identity comparison: it checks `now <= first.deadline` at lines 101-103 and installs a deadline of `now + interval_ms` at line 117. However `u121c/mod.rs` contains only `pub mod contracts` and `pub use contracts::*` (lines 1-5); it does not declare `pub mod stop` or `pub mod shortcut`. Repository search found no production use of `EscapeShortcut`, `EscapeKeyEvent`, `EscapeTargetFacts`, or `fixed_stop_shortcut` outside their own files/tests. The port therefore cannot affect the GPUI product.

### Production Escape routing does not stop a turn

The GPUI shell binds plain Escape globally to `CloseDrawer` (`rust/apps/dsh-gpui/src/main.rs:18146-18156`). Its `escape_key_down` handler closes drawer surfaces and unconditionally stops propagation for every Escape (`main.rs:7759-7769`). The only cancellation entry point found is the composer Stop button event: `InputBarEvent::Stop => this.stop_composer(cx)` (`main.rs:3696`), whose `stop_composer` calls `session.cancel().await` (`main.rs:11166-11180`). No keyboard path calls `stop_composer` or `session.cancel`.

Consequence: during live streaming, pressing Escape twice in the focused Chat or Composer cannot send `session/cancel`; at most it closes a drawer/menu/settings surface or is consumed as a no-op. This is a direct parity failure, independent of runtime availability.

### Timing/config parity is absent, and the dead adapter is still not oracle-complete

The Rust shortcuts crate defines `ShortcutsConfig { stop_sequence_ms }` with default `500` (`rust/crates/client/shortcuts/src/units/u144a/mod.rs:21-34`), but no use of `ShortcutsConfig` or `stop_sequence_ms` exists under `rust/apps/dsh-gpui` at the central commit. Therefore no volatile host configuration reaches a stop sequence.

Even the dead `EscapeShortcut` adapter freezes its interval when constructed (`shortcut.rs:81-84`) instead of rereading a volatile config at each first press, and hardcodes `generation: 0` (`shortcut.rs:116-120`), so binding-generation replacement cannot invalidate a pending first press. It exposes a manual `invalidate()` method, but no production watches are wired to call it.

### Fixed stop registration/reference is missing

The oracle registers `response.stop` with keys `Esc Esc`. Rust has an unused `fixed_stop_shortcut()` helper (`rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406`), but the GPUI registry construction iterates only `ui::fixed_commands(locale)` (`rust/apps/dsh-gpui/src/shortcuts.rs:249-265`). Those fixed commands are menu move/select/dismiss only (`rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52`). No `response.stop` fixed command is registered, so the Stop button cannot receive the oracle `Esc Esc` shortcut reference and plain Escape is not reserved as the fixed stop input.

### Failure surfacing is only partially ported and the shell uses the wrong surface

The lower-level Rust Session implementation does mirror the oracle's failure state: on cancellation failure it writes `prompt_error` with `PromptOperation::Stop` and marks the session dirty (`rust/crates/api/session-controller/src/units/u003/session.rs:608-633`). That is a partial pass.

The GPUI shell does not project that failure into the composer error strip/toast. It hardcodes `toast: None` in `InputBarFacts` (`main.rs:16425-16474`, specifically line 16466). Instead `stop_composer` writes `runtime.error = Some(error.to_string())` (`main.rs:11171-11177`), and runtime errors are appended as transcript `Row::Error` rows (`main.rs:17122-17128`). This differs from the oracle's composer toast containing `${error.message} (${error.code})` and means cancellation failure surfacing is not paritous even if cancellation is invoked through the Stop button.

## Pass/fail matrix

| Surface | Oracle expectation | Rust/GPUI result | Status |
|---|---|---|---|
| First Escape arms and is consumed | yes, no cancel | no product implementation; Escape routed to drawer close/no-op | fail |
| Second independent Escape within inclusive configured interval cancels | yes | no keyboard cancellation path | fail |
| 500 ms default timing | volatile host config, default 500 | constant exists but unused in GPUI | fail |
| Inclusive endpoint and expiry | endpoint accepted; first press expires | dead `StopSequence` approximates this, but not compiled/wired into product | fail |
| Dynamic rereading of `stopSequenceMs` | every first press | absent; dead adapter freezes interval at construction | fail |
| Session/turn/binding/region identity isolation | reset/do not combine | dead adapter hardcodes generation `0`; no production watches | fail |
| Modal/menu/approval/terminal/composition/repeat gating | reset/refuse appropriately | no fixed-input routing; plain Escape globally bound to drawer close | fail |
| Keyboard cancellation uses same scoped cancel as Stop button | yes | only button event calls `stop_composer`; keyboard never does | fail |
| `response.stop` fixed registration and `Esc Esc` reference | yes | helper exists but unused; registry contains only menu fixed rows | fail |
| Cancellation failure state | `promptError` op `stop` | lower-level Rust Session does this | pass (partial) |
| Cancellation failure user surface | composer toast with message and code | shell hardcodes composer toast to `None` and appends transcript error row instead | fail |

## Defects for follow-up lanes

### D1 — GPUI has no production double-Escape cancellation path

**Evidence:** `main.rs:18151`, `main.rs:7759-7769`, `main.rs:17569-17570`, `main.rs:3696`, `main.rs:11166-11180`; dead module evidence `u121c/mod.rs:1-5`.

**Reproduction:** launch the GPUI app, open a session with a live streaming turn, focus Chat or Composer with no modal/menu open, press Escape twice 100-400 ms apart. Expected: first press is consumed, second sends the same scoped cancellation as Stop and streaming settles as interrupted/stopped. Actual by code inspection: both presses go to drawer close/no-op; no `session/cancel` request can be emitted.

### D2 — Stop-sequence timing/configuration is not deployed-configurable and the dead adapter loses binding-generation identity

**Evidence:** oracle `shortcuts/src/index.ts:9-12` and `stop-sequence.ts:48-50`; Rust `shortcuts/u144a/mod.rs:21-34`; no uses in `rust/apps/dsh-gpui`; dead adapter `shortcut.rs:81-84` and `shortcut.rs:116-120`.

**Reproduction:** configure a non-default `stopSequenceMs` (for example 100 ms), start streaming, press Escape twice 300 ms apart. Oracle: because the first press reads the current interval, no cancellation; two presses within 100 ms then cancel. Rust/GPUI: no sequence exists; if the dead adapter were merely wired in, it would still use the constructor-frozen interval and generation `0` rather than live config/binding identity.

### D3 — Stop/cancel failure is not surfaced in the oracle composer error slot

**Evidence:** oracle `session.ts:371-388` and `InputBar.tsx:123-141`; Rust partial `session.rs:608-633`; GPUI `main.rs:16466`, `main.rs:11171-11177`, `main.rs:17122-17128`.

**Reproduction:** force `session/cancel` to return a failure (for example `session/not-running`) and click Stop or, after D1 is fixed, double-Escape during a live turn. Oracle: composer toast shows the diagnostic as `message (code)`. Rust/GPUI: composer `toast` remains `None`; the shell instead appends a transcript error row populated from `runtime.error`.

## Cleanup / isolation

No temporary runtime directories, ports, UI locks, screenshots, or processes were created. The artifact scope contains only `commands.log`, `evidence.md`, `result.json`, `source-excerpts.txt`, and `grep-evidence.txt`.
