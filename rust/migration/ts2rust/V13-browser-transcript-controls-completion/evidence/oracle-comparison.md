# V13 browser transcript controls oracle comparison

## Implemented in this lane

- **remote.mux lifecycle defect**: `crates/client/web/src/webclient/transport/websocket.rs` now detaches `onopen/onmessage/onerror/onclose` before dropping/replacing a socket registration in `reconnect()` and `close()`. This targets the browser exception `closure invoked recursively or after being dropped`: the old async CloseEvent can no longer call a wasm closure whose registration was already dropped.
- **remote-events retry classification**: `spawn_remote_event_listener` in `crates/client/web/src/browser_app.rs` distinguishes `MuxError::is_carrier_loss()` from logical Host Remote failures. Only carrier loss replaces the physical websocket. Logical `$events` failures retry the logical stream with bounded exponential backoff (500ms doubling to 5s) while leaving `connection_error` visible. This follows the oracle Connection principle that Host Remote failures are not websocket carrier replacement.
- **Host userQuestions projection**: `crates/client/ui-core/src/interaction.rs` implements the exact projection fold for timed `ask_user_question` schemas, `tool/call`, `tool/result` (`TOOL_OUTCOME_UNKNOWN` continuation), `tool/ptc-dispatch`, and `user-question-reply`; snapshot parsing and baseline folding are also implemented.
- **Foreground timed waits**: browser waterfall acceptance opens `userQuestions/attachWait` with `{args:{agentId,callId}}`, uses the first `{remainingMs}` frame as `Date.now()+remainingMs`, and keeps the logical stream open as the foreground claim. `LogicalRemoteStream` drop/cancel releases the claim.
- **Countdown state**: focus freeze/release, first-edit engagement, take-time hold, continued status, paused/running countdown copy (`wait.countdown`, `wait.paused`, `wait.held`, `wait.continued`) use oracle keys. Timeout rejection keeps a timed call-backed card available for projection continuation rather than deleting it unconditionally.
- **Continued answers**: non-waterfall continued cards submit through unary `userQuestions/answer` (`agentId`, `callId`, `answer`) rather than `$events/result`.
- **Projection reconciliation**: the browser folds the `userQuestions` snapshot baseline plus session events, creates answerable continued cards, deduplicates them by oracle identity (`question:<session>:<callId>`), and upgrades a projection card when the waterfall arrives.
- **Reopen affordance**: ask-user-question transcript rows now expose a localized reopen action for hidden call-backed cards (`conversation:ask.reopen`); activating it unhides and expands the card.
- **IME composition**: browser approval and question custom-input handlers use the shared Leptos `CompositionGuard` document adapter, matching `keyboard-composition.ts` compositionstart/end/keyup/blur plus `isComposing`/keyCode 229 behavior. Composition Enter/Escape is consumed rather than answering.
- **Locale copy fallback**: browser `copy_value` now falls back to generated `MessageCatalog` instead of displaying raw keys when the shell overlay lacks feature copy.
- **Bottom-left account launcher**: the direct Settings row is replaced by the signed-out oracle account launcher: ellipsis + `settings.account:more`, opening a menu with Settings, Contact us, Sign in. CSS mirrors `AccountMenu.module.css` signed-out dimensions (32px wide row, 36x36 collapsed button, signed-out menu rows). The separate duplicated footer `sidebar:panels.more` row was removed; panel-list More remains in the navigation.
- **Question controls**: minimize/maximize controls, close-vs-cancel aria keys, and Take time are wired using generated locale copy.

## Oracle references

- `packages/client/ui-settings-account/src/client/AccountMenu.tsx`: signed-out trigger is `IconEllipsisOutlineMedium` + `t('more')`; menu rows Settings/Contact us/Sign in.
- `packages/client/ui-settings-account/src/client/AccountMenu.module.css`: signed-out wide trigger 32px, collapsed 36x36; signed-out menu rows min-height 40px.
- `packages/client/ui-sidebar/src/client/SidebarRoot.tsx`: panel-list More is separate from footer slots; footer holds `sidebar.footer.action` and `sidebar.settings` (the settings shell composes the account launcher).
- `packages/client/ui-user-questions/src/client/index.ts`: `answerQuestion` opens `attachWait`, uses the first frame as `Date.now()+remainingMs`, and holds the stream as the foreground claim.
- `packages/interaction/user-questions/src/projection.ts`: host active/settled fold; continued state for `TOOL_OUTCOME_UNKNOWN`/pending dispatch.
- `packages/client/ui-primitives/src/keyboard-composition.ts`: sticky compositionstart/end state released by keyup/blur and keyCode 229 guard.
- `packages/interaction/user-questions/lib/typert.remote-client.js`: `userQuestions/attachWait` scoped wire parameter `agentId`, JSON `callId`; `userQuestions/answer` scoped `agentId`, JSON `callId` and `answer`.

## Runtime boundary evidence

The externally supplied runtime recording `/Users/devin/screencasts/rec-bb9eb3d9-e002-407c-8721-85e6c33deaea/rec-bb9eb3d9-e002-407c-8721-85e6c33deaea-edited.mp4`, console `/Users/devin/dsh-web-v12-console.log`, and screenshot `/Users/devin/screenshots/ss_zoom_407f4f32.png` show two separable defects:

1. client-owned dropped CloseEvent callbacks (fixed here); and
2. backend composition returning `typert gateway: $events: forwarded Remote event source is unavailable`.

The second is outside this lane: `rust/apps/web` does not mount/register the API remotes remote-event source, while `rust/apps/dsh/src/desktop.rs` does. No forbidden backend file was edited. Because the host still lacks a `$events` source, a clean end-to-end interactive question runtime cannot be produced from this lane alone; the client now treats that logical failure as non-carrier failure instead of reconnecting the physical websocket in a 500ms loop.

## Remaining parity gaps

- The question composer DOM/CSS is functionally closer but still not pixel-complete: exact expansion/collapse of long detail text, badges/recommended tooltip, pager geometry, copy/tooltip icons, and all oracle CSS measurements remain incomplete.
- Plan cards remain simplified browser cards; exact PlanCard transcript rows and right-sidebar document preview are not implemented.
- Typed `turn/error` display and retry eligibility do not yet include the complete oracle taxonomy and continuation/queue/history/subagent/input-phase facts.
- Account sign-in/contact behavior is a signed-out shell approximation because the browser account backend stream/state is not wired in this lane; Settings opens through the oracle menu path.
- Runtime browser evidence after the lifecycle fix is blocked by the backend `$events` composition boundary above.
