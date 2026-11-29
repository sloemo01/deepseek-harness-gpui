# double-escape-cancel-residual validation evidence

- Lane: `double-escape-cancel-residual`
- Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Integrated central commit named by the manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- Rust clone: `/Users/devin/repos/deepseek-harness-gpui` (read through `git show <candidate>:...` only)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured: `2026-11-29T05:23:54Z`
- Verdict: **fail**. The fleet40 blocking absence of a production double-Escape path is fixed, but reset/target/menu gating and the cancellation-failure surface remain non-paritous. Exact-source evidence is sufficient; no runtime claim is needed to prove these defects.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet44-runtime/build-manifest.json` is present, names candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`, and both binary hashes/sizes match the manifest exactly:

- `dsh`: sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, size `59587392`, mtime `Nov 28 21:19:42 2026`
- `dsh-gpui`: sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size `57649424`, mtime `Nov 28 21:19:43 2026`
- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`

No app process was launched. This lane attempted `mkdir /tmp/dsh44-runtime-lock` at about `2026-11-29T05:20:50Z`; the lock was already owned by another fleet lane and remained owned by a different lane at `2026-11-29T05:23:54Z` (`right-sidebar-panels-residual`, pid `25858`). Per instructions the lock was never stolen or removed. Therefore there is no launch time, screenshot time, screenshot, or live-stream runtime measurement. This does not weaken the negative findings below because they are direct missing/wrong code paths at the exact candidate.

## What changed since fleet40

### Fleet40 D1 is fixed for the basic path

The candidate now has a real production path:

1. Startup deliberately does not bind Escape as a GPUI action because action dispatch would preempt capture routing (`rust/apps/dsh-gpui/src/main.rs:20961-20964`).
2. The shell capture key listener routes Escape before configurable shortcut handling (`main.rs:8969-8975`, installed at `main.rs:20447`).
3. `escape_key_down` resolves a live running session, `running_turn_id`, and `runtime.session_generation`; filters terminal/modal/repeat/composition/modifiers; and presses a `StopSequence` (`main.rs:9159-9302`).
4. On a match it enqueues an internal `session/cancel-request` (`main.rs:9272-9283`), which the host-event listener turns into `cancel_active_session` (`main.rs:6726-6732`), ultimately calling `session.cancel().await` (`main.rs:13346-13383`).
5. `stop_sequence.rs` implements first-press expiry, inclusive endpoint (`now <= first.deadline`), session/turn/generation/region comparisons, and dynamic interval reads (`rust/apps/dsh-gpui/src/stop_sequence.rs:83-128`).
6. The configurable interval is synchronized from Host settings namespace `shortcuts.stopSequenceMs` with the oracle's 1..2,147,483,646 validation/default 500 behavior (`main.rs:1816-1823`, `main.rs:7209-7214`, construction at `main.rs:5795-5796` and `main.rs:5950-5954`).

This is a material fix; fleet40's blanket statement “no production double-Escape cancellation path” is now stale.

### Fleet40 D2 is partially fixed but reset semantics are still residual/changed

The deployment-configurable interval and generation identity are now wired. However the oracle does not reset only on filtered Escape presses. In the TypeScript keyboard adapter, fixed sequences are reset on composition start/end, `focusin`, `pointerdown`, window blur, modal mutations, and native-input arbitration (`packages/client/shortcuts/src/client/dom.ts:37-62`, especially reset listeners at `dom.ts:95-101`; modal invalidation at `dom.ts:43-51`). The Rust shell's capture mouse handler at `main.rs:20449-20455` updates input modality/popover state but does **not** call `self.stop_sequence.reset()`. No analogous focus/blur/composition/pointer reset path was found. The `release` callback passed to `StopSequence` is an empty closure (`main.rs:5950-5953`), so there are no turn/session/pending-interaction watches to invalidate an armed press independent of a second Escape.

The identity comparison on the second press prevents some cross-turn combinations, but it does not implement the oracle's reset semantics. Example reproduction:

1. Start a live streaming turn and keep composer focus.
2. Press Escape once.
3. Within 500 ms, click inside the composer (oracle: `pointerdown` resets the pending first press).
4. Press Escape again within the original 500 ms window.
5. Oracle: this second key is a new first press; no cancellation. Rust/GPUI: no pointer reset exists, region/session/turn/generation still match, so the second key requests cancellation.

### Fleet40 D3 is residual

The lower-level Rust Session correctly mirrors the oracle: cancel failure writes `prompt_error` with `PromptOperation::Stop` and marks dirty (`rust/crates/api/session-controller/src/units/u003/session.rs:608-633`; oracle `packages/api/session-controller/src/client/sessions/session.ts:371-388`). A faithful toast-text/toast-machine port even exists at `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:1-126`, but exact-commit grep shows no production caller outside its own tests/exports. The shell still does not project that error into the composer toast. `InputBarFacts` hardcodes `toast: None` (`main.rs:18888`), while cancel failure writes `runtime.error` (`main.rs:13366-13369`). The oracle announces `${error.message} (${error.code})` in the composer toast (`packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`). Thus the failure surface remains wrong for both Stop and double-Escape cancellation.

## Additional residual gating/target defects at the candidate

### R1 — Pointer/focus/blur/composition reset is missing

See “Fleet40 D2” above. Classification: **residual/changed** from fleet40 D2. Severity: major.

### R2 — Escape is accepted outside the Conversation target/region

Oracle fixed input requires the event target to be inside both `[data-conversation-session]` and `[data-conversation-region]`, with the region contained in that conversation occurrence; approval/iframes/xterm/inert descendants reject (`packages/client/ui-conversation/src/client/stop-shortcut.ts:37-44`). The Rust shell computes only `ShortcutRegion::{Terminal,Editable,Page}` from terminal/composer/operation focus, defaulting everything else to `Page` (`main.rs:8928-8939`). `escape_key_down` rejects only `Terminal` (`main.rs:9189-9194`) and then treats composer focus as region `1` and every other accepted focus as region `2` (`main.rs:9284-9298`). There is no test that the actual focused element belongs to the Conversation at all.

Reproduction: during a live streaming turn, focus a sidebar/session-list or other non-Conversation shell control that does not open a modal or terminal, then press Escape twice quickly. Oracle: no cancellation because the target is outside the Conversation occurrence/region. Rust/GPUI: the target resolves solely from the active runtime session, so the pair can cancel. Classification: **residual/changed** (fleet40 had no gating at all; candidate now has wrong gating). Severity: major.

### R3 — Capture routing preempts local menu/defaultPrevented arbitration

The oracle keyboard adapter delivers fixed input from the window bubble listener after local controls have run (`packages/client/shortcuts/src/client/dom.ts:90-100`), and the stop shortcut rejects `gesture.defaultPrevented` (`packages/client/ui-conversation/src/client/stop-shortcut.ts:34-36`). This is how an open command/menu or control-local Escape handler retains ownership.

The GPUI shell instead installs root `.capture_key_down(Self::shortcut_key_down)` (`main.rs:20447`) and immediately sends every Escape to `escape_key_down` (`main.rs:8969-8975`). The composer menu's own key handler is a normal bubble `on_key_down` that handles `escape` when the menu is open (`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:843-851`), but the parent capture path runs first and `escape_key_down` stops propagation (`main.rs:9302`). There is no `defaultPrevented`/local-consumption equivalent in the Rust fixed-input decision.

Reproduction: start a live stream, open the composer slash/reference menu, press Escape. Oracle: the menu/local control consumes or closes first and fixed cancellation does not arm. Rust/GPUI: capture routing can arm the stop sequence before the menu handler; a second quick Escape can cancel. Classification: **residual/changed** from fleet40's missing modal/menu gating. Severity: major.

### R4 — Fixed `response.stop` registration/reference remains absent

The oracle registers fixed command `response.stop` with visible keys `Esc`, `Esc` (`packages/client/ui-conversation/src/client/apply.ts:289-296`). Rust still has only the dead helper `fixed_stop_shortcut()` (`rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406`). The GPUI registry iterates `ui::fixed_commands(locale)` (`rust/apps/dsh-gpui/src/shortcuts.rs:249-266`), and that list contains only `fixed.move`, `fixed.select`, and `fixed.dismiss` (`rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52`). No production use of `fixed_stop_shortcut` or `response.stop` exists outside that helper/reference sorting comment. Consequently the Stop control cannot receive the oracle `Esc Esc` shortcut reference and the shortcut reference/settings conflict metadata remains incomplete. Classification: **residual**. Severity: minor/major depending on whether grading includes reference UI; it does not by itself prevent cancellation.

### R5 — Cancellation failure surface remains wrong

See fleet40 D3 above. Classification: **residual**. Severity: major.

Reproduction: force `session/cancel` or subagent interruption to fail while a turn is running, then click Stop or use double-Escape. Oracle: composer toast shows diagnostic `message (code)`. Rust/GPUI: lower-level state records prompt error, but shell facts keep `toast: None` and the failure goes to `runtime.error` instead.

## Pass/fail matrix

| Check | Status | Evidence |
|---|---:|---|
| Production first/second Escape path exists | pass | `main.rs:8969-8975`, `main.rs:9159-9302`, `main.rs:6726-6732`, `main.rs:13346-13383` |
| First press arms without cancelling; second matching press cancels | pass (static) | `stop_sequence.rs:83-128` |
| Default interval is 500 ms | pass | `main.rs:5795`, `main.rs:1818-1823`; oracle `shortcuts/src/index.ts:9-12` |
| Inclusive endpoint and expiry | pass (static) | `stop_sequence.rs:101`, `stop_sequence.rs:117-126`; oracle `stop-sequence.ts:41-50` |
| Volatile `stopSequenceMs` is reread for each newly installed first press | pass | atomic setting sync `main.rs:7209-7214`, closure `main.rs:5950-5954`, read in `stop_sequence.rs:84` |
| Session/turn/generation/region identity compared freshly | pass (partial) | `stop_sequence.rs:96-104`, target resolution `main.rs:9226-9302` |
| Turn/session/pending-interaction watches invalidate an armed press independently | fail | release callback is empty `main.rs:5950-5953`; oracle `stop-shortcut.ts:58-62` |
| Pointer/focus/blur/composition/modal-mutation reset | fail | no reset in `main.rs:20449-20455`; oracle `dom.ts:95-101` |
| Target must be inside Conversation occurrence/region | fail | `main.rs:8928-8939`, `main.rs:9189-9194`, `main.rs:9284-9298`; oracle `stop-shortcut.ts:37-44` |
| Modal/menu/defaultPrevented/local-control gating | fail | capture preemption `main.rs:20447`, `main.rs:8969-8975`; oracle `dom.ts:90-100`, `stop-shortcut.ts:34-36` |
| Repeat/composition/modifier/terminal gating | pass (partial static) | `main.rs:9173-9218` |
| Keyboard cancellation reaches same scoped session cancellation as Stop | pass | double Escape `main.rs:9272-9283` → `main.rs:6726-6732` → `main.rs:13346-13383`; Stop button `main.rs:4898`, `main.rs:13378-13383` |
| `response.stop` fixed registration and `Esc Esc` reference | fail | helper dead `u121a/apply.rs:394-406`; registry lacks it `shortcuts.rs:249-266`, `fixed.rs:27-52` |
| Lower-level cancellation failure records promptError op stop | pass | `session.rs:625-630` |
| Cancellation failure visible in composer toast with message/code | fail | `main.rs:18888`, `main.rs:13366-13369`; oracle `InputBar.tsx:131-141` |

## Fleet40 overlap classification

| Fleet40 item | Candidate classification | Notes |
|---|---|---|
| D1 no production double-Escape cancellation path | fixed for basic path | Production wiring exists. Target/menu/reset defects are tracked separately rather than reclassifying the entire path as absent. |
| D2 timing/config/generation absent or dead | partially fixed; reset defect residual/changed | Config/default/endpoint/expiry/identity comparison now exist. Independent invalidation/reset watches are absent, and pointer/focus/reset routing is missing. |
| D3 cancellation failure not surfaced in composer error slot | residual | Lower-level state still correct; shell still hardcodes toast absent. |
| Fixed `response.stop` registration/reference missing | residual | Still absent from production registry. |

## Artifact index

- `result.json` — machine-readable verdict and defect matrix
- `commands.log` — exact commands and lock observations
- `grep-evidence.txt` — mechanical exact-commit grep output
- `source-excerpts.txt` — numbered exact-candidate Rust excerpts
- `oracle-excerpts.txt` — numbered TypeScript oracle excerpts
- `fixed-commands-excerpt.txt` — exact candidate fixed-command registry excerpt
- `binary-verification.txt` — manifest, sha256, stat, and lock evidence

No binaries, `node_modules`, payload caches, target directories, or large runtime state were copied. No product source was edited; no commits/pushes/branch switches occurred.
