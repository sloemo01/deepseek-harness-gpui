# Lane stop-click-cancel — evidence

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite)
- Static analysis started: 2026-11-29T03:38Z
- TypeScript oracle checkout: /Users/devin/repos/deepseek-harness @ 4b399c39a6d1479cd84ca591b4d7c88e24d38a96
- Rust source extracted read-only via `git show <commit>:<path>` into this directory (no branch switch, no edits).

## Scope

During live streaming, click the square Stop button in the composer; verify (1) cancel operation
reaches the host, (2) UI state transitions, (3) promptError behavior on cancel failure.

## Oracle references (TypeScript/React)

| Behavior | Oracle file:line |
|---|---|
| primaryStops derivation (square stop as primary button) | packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376 |
| primaryDisabled / interruptible independent stop | InputBar.tsx:381-384 |
| click on primary stop calls stopAction | InputBar.tsx:396-398 |
| independent circular stop button (interruptible) | InputBar.tsx:548-556 |
| promptError read from session snapshot | InputBar.tsx:71 |
| promptError -> hold-then-fade composer Toast (writer-held / attachment-invalid / `message (code)`) | InputBar.tsx:124-141, render 439-447 |
| stop() -> scopedConversation.cancel(); failure published through Session promptError only | packages/client/ui-conversation/src/client/apply.ts:262-266 |
| cancel preserves Queue; failures land in promptError | packages/client/ui-conversation/src/client/service.ts:553-557 |
| object-layer cancel(): subagent interruptByUser routing; failure -> `promptError = { op: 'stop', error }` + markDirty | packages/api/session-controller/src/client/sessions/session.ts:373-389 |

## Rust implementation at b94d86436 (verified parity)

| Behavior | Rust file:line | Parity |
|---|---|---|
| primary_stops derivation identical to TSX | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175 | MATCH (static) |
| primary click emits InputBarEvent::Stop | input_bar.rs:604-611 | MATCH |
| independent circular stop button, same interruptible rule | input_bar.rs:911-921 | MATCH |
| stop-fill square icon on primary/independent stop | input_bar.rs:919,925-926 | MATCH (icon name) |
| object-layer cancel(): subagent interrupt routing + prompt_error op=Stop + mark_dirty | rust/crates/api/session-controller/src/units/u003/session.rs:609-633 | MATCH |
| double-Escape StopSequence parity (timer ownership, target identity, re-read interval) | rust/crates/client/ui-conversation/src/units/u121c/stop.rs (whole file, tests incl.) vs oracle stop-shortcut.ts/stop-sequence.ts | MATCH (static) |
| InputBarEvent::Stop wired to stop_composer -> session.cancel() | rust/apps/dsh-gpui/src/main.rs:3696, 11166-11180 | WIRED |
| InputBar toast fact rendering exists (error-styled strip) | input_bar.rs:82, 744-763 | EXISTS but UNUSED (see defect) |

## DEFECT 1 — promptError is never rendered in the GPUI composer; stop/send failures surface in the wrong place

Evidence:
1. `rust/apps/dsh-gpui/src/main.rs:16466` — the live composer facts are rebuilt every render with `toast: None` hardcoded.
2. `git grep prompt_error` over `rust/apps/` at b94d86436 returns ZERO hits: nothing in the shell ever reads
   `session.snapshot().prompt_error` (verified: only `prompt_attempted` is consumed, main.rs:16673).
3. `prompt_error_text` / `PromptErrorSurface` (rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs) —
   the exact oracle-copy port — is dead code: no caller outside its own module/tests.
4. Instead, `stop_composer` (main.rs:11166-11180) catches the cancel error and stores it in `runtime.error`,
   which renders as a **transcript `Row::Error`** (main.rs:17122-17127).

Oracle behavior: a failed Stop publishes `promptError { op: 'stop' }` which the composer announces as a
hold-then-fade **Toast above the composer** with text `<message> (<code>)` (or product copy for
writer-held/attachment-invalid). The transcript receives nothing. The rejected promise is deliberately swallowed
in apply.ts:262-266 because promptError is the only surface.

User-visible consequence: on a cancel failure (e.g. `session/not-running`, transport failure),
the Rust GPUI shell shows a permanent transcript error row instead of the composer's transient toast,
and — worse for the common case — send/stop promptError toasts never appear at all (`toast: None` even when
the object layer did record prompt_error). Reproduction: connect a session, start streaming, click square Stop
under any failure injection (or kill host connection before clicking); oracle shows composer toast, Rust shows
transcript error row (or nothing, since prompt_error is never read).

## RESIDUAL (not counted as defect): cancel_denied hardcoded

main.rs:16459-16460 hardcode `prompt_denied: false, cancel_denied: false` — the oracle's access-snapshot
denial (`useAccess('session/cancel') === false` removes the Stop control entirely, InputBar.tsx:64-66) has no
counterpart. If the native shell never composes access control this is out of scope; flagged for the
permission-system lane.

## Runtime validation

PENDING/BLOCKED: /Users/devin/dsh-fleet40-runtime/build-manifest.json absent at 2026-11-29T03:38Z;
polling once per minute for up to 25 minutes (until ~04:03Z). No cargo build performed (builder lane owns builds).

## Runtime evidence round 1 (first instance, 2026-11-29T03:56-04:04Z, binary sha256 verified c6f6ed43…509a)

Note: this instance launched WITHOUT DSH_DESKTOP_PROJECT_DIR, so the profile-level cordis.patch.yml did not
route the model to the mock (the project-level patch is the working mechanism per the streaming-autoscroll lane).
The turn failed with `turn/end reason {kind: error, error: {code: AUTH, message: "missing, invalid or rejected
provider credential"}}` (first-instance-session-events.txt). Despite the failed experiment it produced two pieces
of mechanical UI evidence:

1. `12-first-instance-auth-failure.png` (screenshot 04:00Z): the transcript shows the user bubble,
   a `Failed` turn-status row, and a red **transcript** error row
   `gateway/internal: Host unary commands/list failed with HTTP 404 Not Found`.
   This is runtime proof of the shell's `runtime.error -> transcript Row::Error` pattern
   (main.rs:17122-17127): the commands/list client-side catalog failure (main.rs:10071-10087,
   `runtime.error = Some(error.to_string())`) renders as a permanent transcript row. In the oracle,
   control-plane failures never enter the transcript; composer-surface failures show as composer toasts.
2. The same screenshot shows the composer returned to editable/empty state after the failed turn —
   the draft-clearing and send-button restore path works.

Queue preservation (static): rust/crates/api/session-controller/src/units/u002/commands.rs:838-855
`cancel()` -> `agent.cancel_user_keep_inbox()`; rust/crates/core/agent/src/live.rs:983 `cancel(cause, keep_inbox)`
plus test `cancel_with_keep_inbox_preserves_pending_work` (live.rs:1550) — matches oracle "preserving Queue"
(packages/client/ui-conversation/src/client/service.ts:553).

## Runtime evidence round 2 (04:09-04:14Z, fresh binary sha256 c6f6ed43…509a, DSH_DESKTOP_PROJECT_DIR composition)

- Instance booted with project-dir composition (`project/cordis.yml`, `desktop-backend`, `package.json`
  materialize INTO the project dir — proving DSH_DESKTOP_PROJECT_DIR is the desktop backend composition root).
- Workspace still resolved to the REAL user-home path `/Users/devin/Documents/deepseek-harness/default-workspace`
  (session record cwd, first-instance-session-events.txt) even with full home isolation — cross-lane interference
  vector, noted for the fleet but not a stop-lane defect.
- `20-preview-notice-modal.png`: Preview Notice modal appears despite seeded `welcomeNoticeVersion: 2026-09-28.1`
  in the profile settings — onboarding re-mount noise (belongs to settings lanes).
- `24-second-instance-post-submit.png`: after a prompt submission the transcript again shows the red transcript
  error row `gateway/internal: Host unary commands/list failed with HTTP 404 Not Found` plus `Failed` turn chip,
  and the composer restored to editable empty state. Runtime-confirms the error-row rendering pattern.
- The mock OpenAI provider never received a request in either round (mock-server.log empty of requests):
  no lane in this fleet had a working model route at this commit during the window (streaming-autoscroll's
  mock log likewise shows zero requests), and `commands/list` 404 (owned by lane commands-catalog) plus turn-level
  AUTH failure blocked live streaming infrastructure-wide.

## Fleet interference note (process, not product)

The shared UI lock was overtaken multiple times by other lanes while this lane actively drove
(lock ownership history: settings-permission-popovers 03:52 (died holding it), stop-click-cancel 03:56,
streaming-autoscroll 04:01, stats-pills-elapsed 04:05/04:12, settings-general-copy 04:13). Foreign keystrokes
(`echo RSP_SHELL_OK`) landed in this lane's composer and were even submitted as a prompt in this lane's session
by a foreign Enter — visible in 24-second-instance-post-submit.png. Live stop-click validation was therefore
not completable in the available window.

## Final verification matrix

| Check | Oracle reference | Result | Evidence |
|---|---|---|---|
| Square stop is primary button while running+empty draft (same derivation) | InputBar.tsx:376 vs input_bar.rs:175 | PASS (static, mechanical) | input_bar.rs extract |
| Click on primary stop routes to cancel | InputBar.tsx:396-398, apply.ts:262-266 vs input_bar.rs:604-611, main.rs:3696,11166-11180 | PASS (static, wired end-to-end) | extracts |
| Object-layer cancel: subagent interruptByUser routing, promptError op=stop, markDirty | session.ts:373-389 vs session.rs:609-633 | PASS (static, near-verbatim port) | session.rs extract |
| Queue preserved across cancel | service.ts:553 vs commands.rs:838-855, live.rs:983,1550 | PASS (static + rust unit test) | grep evidence |
| Double-Escape sequence module | stop-shortcut.ts vs u121c/stop.rs | PASS for module; shell binding ABSENT (owned by double-escape-cancel lane) | stop.rs extract |
| promptError surfaced as composer toast (`message (code)` / product copy) | InputBar.tsx:71,124-141,439-447 | **FAIL — DEFECT 1** | main.rs:16466 `toast: None` hardcoded; zero `prompt_error` consumers in rust/apps; dead prompt_error.rs port |
| Cancel failure lands in composer surface, not transcript | apply.ts:262-266 (rejection swallowed; promptError is the only surface) | **FAIL — same defect**: stop_composer writes `runtime.error` → transcript Row::Error (main.rs:11166-11180, 17122-17127); runtime-confirmed pattern in screenshots 12/24 | screenshots |
| Live streaming click-stop end-to-end (stream halts, turn/end interrupted, partial output retained) | core/session/src/types.ts:237 | UNVERIFIED — blocked: no working model route fleet-wide + commands/list 404 + UI-lock theft/foreign input | runtime-actions.jsonl |
| cancel_denied access-denied parity | InputBar.tsx:64-66 vs main.rs:16460 hardcoded false | RESIDUAL (permission system lane) | static |

## Reproduction steps for DEFECT 1

1. Boot dsh-gpui (fresh binary, any workspace) and open a session.
2. Induce any prompt/stop failure whose oracle surface is the composer toast — e.g. kill the host mid-turn and
   click the square Stop, or hold the session writer from a second client and submit (writer-held).
3. Oracle (React/web): transient Toast above composer reading `<message> (<code>)` (or the localized
   writer-held/attachment copy), hold-then-fade, transcript unchanged.
4. Rust GPUI at b94d86436: no composer toast can ever render (facts.toast is hardcoded `None`;
   `session.snapshot().prompt_error` has no consumer in rust/apps). Stop failures additionally produce a
   permanent red transcript error row, a surface the oracle never uses for control-plane failures.
5. Fix direction: wire `session.snapshot().prompt_error` through `InputBarFacts.toast` (seq-keyed) using the
   already-ported `prompt_error_text` (u119c/prompt_error.rs), and stop writing cancel/send failures into
   `runtime.error` transcript rows.
