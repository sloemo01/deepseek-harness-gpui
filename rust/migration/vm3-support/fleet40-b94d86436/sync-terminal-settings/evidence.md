# sync-terminal-settings validation evidence
- Lane: `sync-terminal-settings`
- Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- Result: **fail** (7 defects)
- Validated at: `2026-11-29T03:47:09Z`
- Runtime/binary evidence: none; build manifest was absent. Static evidence is nevertheless decisive.
## Freshness and scope
- Rust evidence was read with `git show` at exactly `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`; the parent checkout HEAD `57a22bc1c9747bb065bf72aa8a7435697f503641` is behind and was not treated as evidence.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `/Users/devin/dsh-fleet40-runtime/build-manifest.json`: absent at polls recorded in `manifest-poll.log` (2026-11-29T03:42:02Z and 03:43:02Z). Polling stopped at 03:43:25Z because static parity failures already determine the lane. No binary was launched; no screenshots exist.
- No source edits, commits, pushes, PRs, cargo builds, dependency installs, broad tests, worktrees, UI lock, or leftover temporary processes.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| terminal broadcast/input-control core | pass-static | Rust BrowserTerminal mirrors snapshot, exclusive controller, state broadcast, follower detachment structure (u004b/terminal.rs:225-257,393-420); oracle terminal.ts:86-118. Defects STS-005..007 concern lifecycle edges. |
| terminal roster sharing/reconnect | pass-static | Rust TerminalRosters reference-counts watchers, replays latest roster, reopens failed watched streams (u004c/roster.rs:1-220); oracle client/roster.ts:1-132. No runtime confirmation. |
| settings revision fencing/conflict vocabulary | pass-static | Rust SettingsController carries expectedRevision and classifies settings/conflict with expected/actual details (u006b/settings.rs:574-600 test, 619-632 classifier); oracle settings-controller/src/index.ts:108-158 and types.ts:16-21. |
| settings describe mirror freshness | pass-static | Rust mirror coalesces rerun, generation-fences stale reads, and folds write answers (ui-settings/u155a/settings_mirror.rs:130-215); oracle settings-mirror.ts:114-190. GPUI main request_settings_describe also has rerun generation logic at main.rs:4948-4978. |
| settings event invalidation | partial-static | settings/document-updated is forwarded and triggers describe (main.rs:2261-2398,5374-5458), but it uses one of several independent $events streams affected by STS-004; no runtime multi-client confirmation. |
| session event reconnect/stale-client behavior | fail | STS-001..003 |
| forwarded event waterfall multi-client behavior | fail | STS-004 |
| terminal stale lifecycle behavior | fail | STS-005..007 |
| runtime fresh-binary validation | not-run | /Users/devin/dsh-fleet40-runtime/build-manifest.json absent on polls at 03:42:02Z and 03:43:02Z; polling stopped at 03:43:25Z because static defects are decisive. No binary was launched. |

## Defects

### STS-001 — session event synchronization / stale client (critical)
**Defect.** NativeSessionEventStream opens exactly one session/follow websocket generation. When the carrier disconnects or the Host ends the stream, follow() returns an error but the object never reconnects, never invokes the stored StreamFailureListener, and never marks a retryable carrier loss. dispose() also aborts without awaiting quiescence. A client therefore silently stops receiving session events and remains stale.

**Rust evidence:** `rust/apps/dsh-gpui/src/remote.rs:846-857,859-877,918-924`

**Oracle reference:** `packages/api/gateway/src/client/journal-stream.ts:223-241; packages/api/gateway/src/client/remote-stream.ts (reconnecting logical stream owner)`

**Reproduction / mechanical comparison steps:**
- Launch the native shell against a Host and open a session.
- Restart the Host or close the websocket carrying session/follow after the opening snapshot.
- Append a session event from another client.
- The native client receives no append and no failure/reconnection; the oracle logical stream would classify carrier loss, reconnect, and republish a snapshot.

### STS-002 — session event stream restart (critical)
**Defect.** restart() is functionally dead after first use/dispose. It sends true on the permanent self.stop watch channel, creates a fresh local stop channel and immediately discards it, then passes self.stop.subscribe() to the replacement task. Since self.stop remains true, the replacement follow loop exits at its first stop check. Errors from startup are explicitly discarded.

**Rust evidence:** `rust/apps/dsh-gpui/src/remote.rs:889-916`

**Oracle reference:** `packages/api/gateway/src/client/journal-stream.ts:223-225`

**Reproduction / mechanical comparison steps:**
- Open a native session event stream.
- Invoke restart() through the object layer after connection replacement or a suspected gap.
- Observe the new follow task receives stop.borrow()==true and exits without consuming a snapshot.
- Oracle restart() calls the live logical stream supervisor and does not reuse an already-fired permanent stop token.

### STS-003 — session journal ordering, repair, assistant stream (critical)
**Defect.** The native adapter appends SessionFollowFrame::Event directly and forwards AssistantStream directly. It does not validate assistant-stream revision contiguity, detect duplicate/overlapping durable events, detect sequence gaps, repair through a bounded Host page, reject a resumed snapshot behind the last applied cursor, or buffer older entries. bufferOlder is an explicit no-op.

**Rust evidence:** `rust/apps/dsh-gpui/src/remote.rs:803-824,883-887`

**Oracle reference:** `packages/api/session-controller/src/client/transport.ts:199-206,235-249; packages/api/gateway/src/client/journal-stream.ts:270-320`

**Reproduction / mechanical comparison steps:**
- Drop or reorder one websocket item (or reconnect after missing events).
- The native client appends the next event as if contiguous and forwards assistant frames with skipped revisions.
- Scroll upward after the window trims older entries: the no-op bufferOlder has no records, forcing behavior different from the oracle.
- Oracle transport.ts:245-249 throws a carrier error for a skipped assistant revision; transport.ts:199-206 buffers older entries; journal-stream.ts:270-320 detects overlap/gaps and repairs through a page.

### STS-004 — forwarded remote events / multi-client waterfall behavior (critical)
**Defect.** One GPUI process opens at least three independent owner $events streams (general shell, permission/settings listener, and Models invalidation listener). All three filter for emit frames and provide no waterfall dispatch, cancellation handling, or $events/result call. The Host deliberately delivers each scoped waterfall to every owner event client; these duplicate native deliveries remain unanswered, so scoped remote events can hang until disconnect, and first-result/delegation semantics are not the oracle semantics.

**Rust evidence:** `rust/apps/dsh-gpui/src/main.rs:2041-2118,2261-2398; rust/apps/dsh-gpui/src/models_host.rs:252-331`

**Oracle reference:** `packages/api/gateway/src/client/remote-events.ts:147-167,186-228; packages/api/gateway/src/index.ts:460-484`

**Reproduction / mechanical comparison steps:**
- Start the native shell and let the shell, permission listener, and Models invalidation bridge connect.
- Trigger any scoped forwarded waterfall event (for example an interaction/ask-style owner event).
- Inspect Host pending remote events or client traffic: waterfall frames arrive on each owner stream but no $events/result is sent by the native shell.
- Oracle ClientRemoteEvents starts tasks for waterfall frames and posts a result/next/rejected outcome through $events/result (remote-events.ts:156-167 and 211-224).

### STS-005 — terminal close/create race (high)
**Defect.** TerminalView::close in Rust detaches and immediately calls remote.close. Unlike the oracle it does not wait for an in-flight creation attempt. If close is pressed while create is still unresolved, close can reach the Host before allocation commits and report missing terminal; creation can then complete afterward, leaving a live orphaned terminal that this client removed from inventory.

**Rust evidence:** `rust/crates/api/terminal-controller/src/units/u004c/model.rs:693-721`

**Oracle reference:** `packages/api/terminal-controller/src/client/model.ts:308-320`

**Reproduction / mechanical comparison steps:**
- Start terminal creation on a slow Host/shell.
- Close the tab before the create RPC settles.
- The Rust client sends terminal/create and terminal/close concurrently rather than awaiting creation; depending on ordering close is a no-op and create commits afterward.
- Oracle model.ts:313-315 explicitly awaits this.creation because even a refused or lost creation response may leave an allocation to close.

### STS-006 — terminal stale-client cleanup (high)
**Defect.** Rust dispose() only aborts tokens/tasks and returns; it does not await detached stream iterator/input-task quiescence. detach() aborts the connector JoinHandle and attachment token without tracking or joining the asynchronous cleanup. Consumers can therefore observe late frames or input completion after plugin unload, contrary to the oracle guarantee that dispose returns after active and previously detached stream iterators have closed.

**Rust evidence:** `rust/crates/api/terminal-controller/src/units/u004c/model.rs:723-760`

**Oracle reference:** `packages/api/terminal-controller/src/client/model.ts:327-331,334-347`

**Reproduction / mechanical comparison steps:**
- Mount a terminal, produce a slow input/render or detach during output, then dispose the view/plugin.
- Rust dispose returns immediately after task.abort/cancellation; the aborted consume/input tasks are not awaited.
- Oracle model.ts:327-331 awaits Promise.all(this.detaching), populated by detach() at model.ts:334-347.

### STS-007 — terminal input-control broadcast on drop (medium)
**Defect.** TerminalAttachment::detach broadcasts state when the controlling attachment detaches, but Drop removes the follower/controller without that broadcast. The Rust public contract says dropping the attachment detaches it; other clients can therefore retain a stale writable/controller state if the owning integration drops rather than explicitly awaits detach.

**Rust evidence:** `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:780-825,827-844`

**Oracle reference:** `packages/api/terminal-controller/src/terminal.ts:110-118`

**Reproduction / mechanical comparison steps:**
- Attach two clients to one terminal so the newer attachment owns input.
- Drop the controlling TerminalAttachment without calling detach().await.
- The controller is cleared in Drop but no state frame is broadcast, unlike the oracle finally path at terminal.ts:110-118 which clears controller and broadcastState().

## Exact command classes used

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path> | nl -ba | sed -n <ranges>
nl -ba /Users/devin/repos/deepseek-harness/packages/api/terminal-controller/src/client/model.ts | sed -n 304,335p
nl -ba /Users/devin/repos/deepseek-harness/packages/api/settings-controller/src/index.ts | sed -n 108,190p
nl -ba /Users/devin/repos/deepseek-harness/packages/client/ui-settings/src/client/settings-mirror.ts | sed -n 114,190p
ls -l /Users/devin/dsh-fleet40-runtime/build-manifest.json
```

Full machine-readable details are in `result.json`; polling timestamps are in `manifest-poll.log`.
