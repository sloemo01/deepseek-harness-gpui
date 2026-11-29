# sync-session-multiclient validation evidence

Status: **fail**; central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`; oracle checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Binary freshness: manifest `central_commit` matched exactly; `dsh` sha256 `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0` matched; `binary_built_at=2026-11-29T03:47:29Z`. See `binary-verification.json`.
Runtime launch: `2026-11-29T04:03:33Z`, ready `2026-11-29T04:03:39Z`, url `http://127.0.0.1:65042`. The isolated desktop Host was driven through the same unary `/api/<endpoint>` and websocket `/api/remote.mux` carriers used by the native shell. No GPUI window was driven because `/tmp/dsh40-ui-lock` was owned by another lane when checked.
Disk guard: the large legacy payload was symlinked, never copied. The isolated `/tmp/sync-session-multiclient-runtime` tree was removed after shutdown; artifacts are small JSON/logs/scripts only.

## Runtime pass/fail evidence

| Probe | Result | Evidence |
|---|---|---|
| two control clients open | pass | `runtime-result.json control_baselines.both_baseline=true` |
| two follow clients open same session | pass | `follow_snapshots.both_snapshot=true` |
| one rename produces exactly one live event per client | **fail** | `rename_follow_events`: client seqs `[0,0]` on client 1 and `[0,0]` on client 2; expected exactly one seq 0 each |
| concurrent duplicate prompt requestId | pass | both unary responses `accepted=true`; both clients saw the same single user message id `e4ccc12f-8120-44f0-95e3-d79720d5f774` |
| control projection frame ownership | **fail** | prompt was sent to session A (`smc-a-1795925019`), but both control clients received projection frames labeled `smc-b-1795925019` at seqs 2,4,5,6,7,9 |
| desktop `session/events` paging | **fail** | unary probe returned HTTP 404 (`duplicate_prompt_durable.error`) |

## Defects

### SMC-001 — Rust Host session/follow can duplicate committed events and cannot detect sequence gaps (critical, confirmed-static-and-runtime)
Oracle: packages/api/session-controller/src/history/listener.ts:64-78 and 106-115 maintain nextExpectedSeq, drop already-covered events, and throw on skipped seq; packages/api/session-controller/src/web/controller.ts:47-76 opens a snapshot then consumes one listener queue.

Rust: rust/apps/web/src/backend.rs:2294-2310 installs a LiveSession observer that forwards every committed event; append_events first calls forward_live_session_events at line 2352, appends at 2364-2366 (observer fires synchronously per rust/crates/core/session/src/units/u023a/mod.rs:759-763), then manually sends the same events again at 2386-2389. In addition the follow stream captures cursor once at backend.rs:3642-3645 and never advances it; the live emit at 3722-3727 only tests event.seq <= cursor, so duplicate seqs pass and skipped seqs are not rejected.

Runtime: runtime-result.json checks.rename_follow_events: after one session/rename of session A at seq 0, both independent session/follow clients received exactly two identical session/title frames with seqs [0,0]; exactly_once_each=false. control_baselines and follow_snapshots were otherwise true.

Reproduction: Open session/follow for a session, rename that session (or otherwise use append_events), and count live frames: the observer and the manual broadcast both emit the same session/title seq. Because cursor is never advanced, both are yielded. A skipped seq likewise yields no error.

Impact: Desktop and web clients can render duplicate rows or apply duplicate projection/event side effects; missed events are silent, so clients diverge.

### SMC-002 — Projection cell tokens are allocated independently by live attachments and Backend facades, causing cross-session aliasing and wrong/missing control frames (critical, confirmed-static-and-runtime)
Oracle: TypeScript projection state is keyed by the exact Session object; control publication resolves the exact Session for each projection event (packages/api/session-controller/src/control.ts:22-29,55-79).

Rust: Live attachments allocate tokens from SessionProjectionRuntime.next_token (rust/crates/session/session-projection/src/integration.rs:156-165,235-253); tokens become registry session keys through token().to_string() (rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1304). BrowserBackend independently allocates tokens from its own next_projection_token, also starting at 1 (rust/apps/web/src/backend.rs:2139-2141,2181-2192), and supplies those tokens in BackendProjectionSession (backend.rs:1397-1404,2195-2207). Control-frame publication maps only the backend token-to-session map (backend.rs:2030-2053).

Runtime: runtime-result.json checks.control_projection_after_prompt: session A was prompted, but both independent session/control clients reported projection frames labeled sessionId smc-b-1795925019 (session B) for seqs 2,4,5,6,7,9; correct_session_frames_client1=0 and wrong_session_frames_client1>0. The test intentionally allocated the backend projection facade token for B before A after runtime attachment order A then B.

Reproduction: Attach live sessions A then B, but make the first backend projection/control facade read for B. Live A token 1 and backend B token 1 alias the same registry cell. Subsequent control events either carry no session id or the wrong session id, and projection watermarks/values fold the wrong log.

Impact: session/control baselines and deltas are not trustworthy with multiple sessions/clients; one client can receive another session's projection state or no update at all.

### SMC-003 — Native GPUI session/follow has no carrier reconnect supervision, and restart permanently poisons the replacement generation (critical, confirmed-static)
Oracle: RemoteStream.restart increments a revision and aborts only the current physical generation (packages/api/gateway/src/client/remote-stream.ts:64-69); RemoteJournalStream.restart delegates to that supervisor (packages/api/gateway/src/client/journal-stream.ts:222-225). The oracle Session calls restart when paging is invalidated or assistant output needs rebaseline (packages/api/session-controller/src/client/sessions/session.ts:475,853).

Rust: NativeSessionEventStream.open spawns exactly one follow task (rust/apps/dsh-gpui/src/remote.rs:859-877); follow terminates with gateway/internal on carrier disconnect (remote.rs:846-848) with no outer reconnect loop. restart() sends true to the single shared stop watch channel and then starts the replacement using a subscription to that same already-true channel (remote.rs:889-909), so the replacement exits immediately; the local comment admits full reconnect generation replacement is not implemented.

Reproduction: Open a session in native desktop, drop or restart the Host websocket for session/follow, then send another prompt/event from web. The native follow task ends and no supervisor reopens it. Alternatively trigger an assistant-stream gap/rebaseline: Session calls restart, but the new generation observes stop=true immediately.

Impact: The desktop client stops receiving durable prompt and assistant events while other clients continue, producing persistent multi-client divergence.

### SMC-004 — Native GPUI control reconnect can deadlock while clearing projection stores (critical, confirmed-static)
Oracle: ClientSessions.handleConnected clears stores, resets list pull state, aborts projection reads, refreshes list/projections without holding a non-reentrant lock across user callbacks (packages/api/session-controller/src/client/sessions/manager.ts:731-751).

Rust: Every control generation invokes sessions.handle_connected before the baseline (rust/apps/dsh-gpui/src/remote.rs:1722-1725). ClientSessions.handle_connected holds the manager std::sync::Mutex while calling store.clear (rust/crates/api/session-controller/src/units/u003/manager.rs:880-885). ProjectionValueStore.clear synchronously invokes listeners (u003/projections.rs:221-230,234-244). Every manager-owned store has an any-listener that calls manager.lock (u003/manager.rs:396-412). std::sync::Mutex is non-reentrant, so a non-empty store on reconnect deadlocks the control task.

Reproduction: Open a populated session/control connection in native desktop, allow at least one projection key to arrive, then drop the control websocket. The reconnect loop calls handle_connected; clear() re-enters manager.lock through the registered listener and the task never reaches the new baseline.

Impact: Session list/running/ownership projection state freezes in desktop after reconnect while web clients continue to update.

### SMC-005 — Native shell fragments one logical Host connection into independent per-stream websockets and does not repair Session state when the $events carrier is replaced (major, confirmed-static)
Oracle: The client subscribes to the shared connection generation; on a ready generation it calls sessions.handleConnected(), restarts control, and starts it (packages/api/session-controller/src/client/index.ts:137-149). handleConnected explicitly repairs a re-established Host-event generation with queryable baselines (packages/api/session-controller/src/client/sessions/manager.ts:731-750).

Rust: spawn_events_stream opens its own /api/remote.mux websocket only for $events (rust/apps/dsh-gpui/src/main.rs:2041-2074); session/control opens a separate websocket (rust/apps/dsh-gpui/src/remote.rs:1704-1717); every session/follow opens another (remote.rs:754-778). When the events socket is replaced, the shell itself comments that missed notifications cannot be replayed, but emits only a synthetic plugin-manager/changed (main.rs:2081-2089), not sessions.handle_connected or a Session-list repair.

Reproduction: Drop or corrupt only the $events websocket while leaving control/follow healthy, then create/remove/rename/start a session from another client. The native client misses api-session added/removed/status/activity/error frames and does not run the oracle repair path.

Impact: Desktop session roster and running/ownership state can remain stale indefinitely even though unrelated streams still work.

### SMC-006 — Desktop Host does not expose unary session/events, so native history paging and rebaseline reads fail with HTTP 404 (major, confirmed-static-and-runtime)
Oracle: packages/api/session-controller/src/types.ts:461-481 defines the Session events page request; the oracle Remote service exposes session/events as a bounded passive history read used before follow/rebaseline.

Rust: rust/apps/dsh-gpui/src/remote.rs:95-101 calls session/events for SessionEventStream paging, but rust/apps/dsh/src/desktop_remote.rs:707-749 omits session/events from ENDPOINTS even though neighboring prompt/rename/fork/projections endpoints are registered.

Runtime: runtime-result.json checks.duplicate_prompt_durable: POST /api/session/events on the freshly launched desktop Host returned HTTP 404 not found.

Reproduction: Launch desktop-host, authenticate as the desktop owner, create a session, then POST the canonical client-request envelope to /api/session/events with address/maxMessages. The response is HTTP 404.

Impact: Native desktop cannot read bounded durable event pages outside the opening follow snapshot; older-history paging and recovery after invalidation/rebaseline are broken even before the restart defect.

## Oracle/static anchors

- `packages/api/session-controller/src/history/listener.ts:64-78,106-115`: oracle advances `nextExpectedSeq`, suppresses covered events, and throws on skipped seqs.
- `packages/api/gateway/src/client/remote-stream.ts:64-69` and `journal-stream.ts:222-225`: oracle stream restart creates a replacement generation.
- `packages/api/session-controller/src/client/sessions/manager.ts:737-750`: oracle connected-generation repair clears/reloads list and projections.
- `packages/api/session-controller/tests/commands-upload-file.host.spec.ts:586-609`: concurrent duplicate queue/steer retries are admitted once.

Machine-readable details: `result.json`, `runtime-result.json`, `binary-verification.json`. Runtime driver: `runtime_validate.py`. Control/unary frames are embedded in `runtime-result.json.control_log`; websocket frames are embedded in `websocket_frames`.
