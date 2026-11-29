# fleet51 stop-click-cancel-residual evidence

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — two defects.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet51-runtime/build-manifest.json` named exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and `built_at` `2026-11-29T09:24:01.185045+00:00`. Before launch, both binary sha256 values and sizes matched the manifest (`binary-verification.json`):

- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size 58126752
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size 59335840

No app process was launched before the mkdir lock `/tmp/dsh51-runtime-lock` was acquired. Queue run lock: `2026-11-29T09:27:17.289343Z`; launch `2026-11-29T09:27:17.290151Z`; pid 78802. No-queue run lock: `2026-11-29T09:32:25.355845Z`; launch `2026-11-29T09:32:25.356572Z`; pid 50050. Both process trees were killed, locks released, and the lane-owned `/tmp` payload dirs were removed (`runtime-actions*.jsonl`).

## SCC-2 — new central43a cancellation regression

The isolated no-queue run submitted the long integer-generation prompt. Durable `turn/start` seq1 is at `2026-11-29T09:32:45.553000Z`. At `09:32:48.407868Z`, `nq-02-streaming-before-stop.png` shows active streamed output (visible numerals through the forties) but the composer circular control is still a pale upward send arrow. The saturated-active-stop detector found zero circular components. The driver clicked the actual primary-control location at screen `(1258,960)` at `09:32:48.801829Z`. Screenshots through `nq-06-final-ui-reset.png` and the session analysis show no `turn/end`, no interrupted assistant message, and no cancellation effect.

The queue variant independently reproduced the same blocker. `turn/start` seq1 was `09:27:37.663Z`; the queued prompt was inserted at seq10 `09:27:38.464Z`; `03-after-queue-submit-streaming.png` again shows streaming output plus a pale upward arrow. The click at `09:27:39.104880Z` did not cancel. Consequently queue-preservation-after-Stop and post-cancel UI reset could not execute: the queue was never consumed because Stop itself was unreachable. This is a cascade of SCC-2, not evidence of a backend keep-inbox regression.

Exact source makes the runtime result mechanically explainable:

- `main.rs:18914-18934` derives composer `running` only from `session.snapshot().running`.
- `session.rs:389-393` projects `state.running`; `session.rs:1008-1028` mutates it only in `handle_running`.
- `manager.rs:846-861` has the live `handle_session_status` entry point, but exact production grep at `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` finds only that definition/wrapper and event-catalog/forwarding declarations for `api-session/status`, but no Session Controller emission of `agent/status` as `api-session/status`, no production caller of `ClientSessions.handle_session_status`, and no GPUI subscription that mirrors the oracle. The GPUI `session/control` consumer applies projection frames only and never calls `handle_running`.
- The fleet45-to-candidate diff in `static/running-status-wiring.txt` shows the removal of `observe_agent_running_status`; fleet45 `remote.rs` consumed `api-session/status` and called `sessions.handle_session_status`, while current `remote.rs` has no such handling.

The oracle status chain is explicit: Host `index.ts:210-212` emits `api-session/status` on `agent/status`; Client `client/index.ts:125-129` subscribes and calls `handleSessionStatus`; `manager.ts:707-710` records the mutation and invokes `session.handleRunning`. The oracle then requires an ordinary running empty composer to make Stop primary: `InputBar.tsx:376-397` (`primaryStops = running && subagent === null && !sending && (empty || blocked !== undefined)`, then `stopAction?.()`). The Rust branch itself still mirrors that shape (`input_bar.rs:175-190`, event emission at 635-642), so the break is the live running fact/input surface rather than the pure button branch.

## Queue preservation static comparison

The backend cancel path still matches the oracle mechanically:

- Oracle `packages/api/session-controller/src/commands.ts:524-541` calls `agent.cancel(..., { keepInbox: true })`.
- Candidate `commands.rs:837-860` delegates `cancel_user_keep_inbox`; `u002/live.rs:268-271` passes `CancelCause::User, true`; `core/agent/src/live.rs:995-1023` skips `clear_inbox` when `keep_inbox` is true.

Live queue insertion also worked: seq10 inserted `STOPTEST QUEUED` during unfinished turn1. End-to-end preservation after cancellation is blocked by SCC-2.

## SCC-1 — residual failure-surface defect

The fleet45 failure-routing defect remains present at exact candidate. `session.rs:625-631` correctly writes `PromptOperation::Stop` into `snapshot.prompt_error`, and `input_bar.rs:787-805` can render `facts.toast`. The shell never supplies it: `main.rs:19082-19083` hardcodes `notice: None, toast: None`. Instead `main.rs:13697-13700` writes cancellation failure text into `runtime.error`, and `main.rs:19956-19960` appends that as transcript `Row::Error`. Exact grep found no `prompt_error` consumer under `rust/apps`.

Oracle refs: `InputBar.tsx:71` reads `session.promptError`; `InputBar.tsx:131-141` derives toast copy; `InputBar.tsx:439-447` renders the keyed toast; `apply.ts:262-266` deliberately swallows the cancellation rejection because `promptError` is the surface; `service.ts:553-558` documents cancellation preserving queue and surfacing failure through `promptError`.

## Pass/fail matrix

See `pass-fail-matrix.json`. Normal queue admission and static cancel/branch comparisons pass; live Stop presentation/cancellation and failure-surface routing fail.

## Artifact notes

Small exact-source excerpts are under `static/`; full source files and runtime payload caches were not copied. The runtime scripts retained here are validation harnesses, not product edits. No product source, branches, commits, or PRs were changed.
