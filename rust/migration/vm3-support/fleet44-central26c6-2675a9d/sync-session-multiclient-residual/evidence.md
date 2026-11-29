# sync-session-multiclient-residual validation evidence

Status: **fail**. Candidate / validation head: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (central26c6 integration). TypeScript oracle checkout read locally at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Freshness, serialization, and runtime scope

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`; `candidate_commit` and `validation_head` are exactly `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; manifest `built_at=2026-11-29T05:19:43.209565+00:00`.
- Binary hashes matched the manifest exactly: `dsh` sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, `dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` (`binary-verification.json`).
- Runtime lock `/tmp/dsh44-runtime-lock`: acquired `2026-11-29T05:26:08Z`, released `2026-11-29T05:26:37Z`; owner/pid recorded in `runtime-lock-status.txt`. No other lane's lock was removed or overridden.
- Desktop Host launch: `2026-11-29T05:26:08Z`; ready `2026-11-29T05:26:12Z`; finished `2026-11-29T05:26:37Z`; URL `http://127.0.0.1:58490`.
- Runtime mode: the same authenticated unary `/api/<endpoint>` and websocket `/api/remote.mux` carriers used by clients. No GPUI window screenshot was needed for these carrier ownership probes; screenshot timestamp intentionally empty.
- Runtime checkout/payload anchor: `/Users/devin/dsh41-integrated-build`, whose git head is exactly the candidate. The large legacy payload was symlinked by the inherited probe, not copied. `/tmp/sync-session-multiclient-residual-runtime` was removed after shutdown.
- Exact commands are in `commands.txt`; driver is `runtime_validate.py`; full frames are in `runtime-result.json`; host log is `desktop-host.stderr.log`.

## Runtime pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | `binary-verification.json`: sha256 and manifest commit exact |
| two simultaneous `session/control` subscribers | pass | both opening frames `baseline` (`control_baselines.both_baseline=true`) |
| two simultaneous `session/follow` subscribers | pass | both opening frames `snapshot` (`follow_snapshots.both_snapshot=true`) |
| one rename produces exactly one live title event per follow client | **fail** | both clients received duplicate seqs `[0,0]`; `exactly_once_each=false` |
| projection frames identify the prompted session | **fail** | prompt was sent to `smc-a-1795929972`; both control clients received frames labeled `smc-b-1795929972` at seqs 2,4,5,6,7,9; client1 correct=0 wrong=6 (`runtime-interpretation.json`) |
| concurrent duplicate prompt requestId admits one logical prompt | pass | one durable `user/message`, id `81e1d80c-ed02-4b9d-b2ea-97b3a40c54c5`; rpcId appears once in `agent/inbox/spliced` and once in that single user message. The inherited probe's raw `exactly_one_request_id` field is not a valid invariant because both event types legitimately carry the same rpcId. |
| unary durable `session/events` paging | pass | HTTP/Remote call returned 11 records; no 404 (`events_page_after_prompt`) |
| title projection frame on rename | **fail** | no control projection frame after rename; static inspection shows the shipped Rust projection registry never registers `title`/`titleInput` |

## fleet40 overlap verdicts

| fleet40 defect | verdict at 2675a9d | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **residual, runtime-confirmed** | duplicate seq `[0,0]` persisted |
| SMC-002 projection token aliasing / wrong ownership | **residual, runtime-confirmed** | session A prompt produced session B labels |
| SMC-003 native follow reconnect/restart poisoned | **residual but changed** | restart generation rotation is fixed; carrier-loss supervision and failure callback remain absent |
| SMC-004 native control reconnect deadlock | **residual, static-confirmed** | same non-reentrant mutex reentry path remains |
| SMC-005 fragmented `$events` ownership/no session repair | **fixed for session synchronization scope** | `$events` is now multiplexed with `session/control`, and every control generation invokes `sessions.handle_connected()` before baseline. An independent plugin `$events` socket remains, but session lifecycle events are consumed on the control mux and no longer depend on that plugin socket. |
| SMC-006 unary `session/events` missing | **fixed, runtime-confirmed** | dynamic dispatcher inventory exposes it; runtime returned records |

## Confirmed defects

### SMC-001 — Rust Host `session/follow` still duplicates committed events and cannot detect sequence gaps (critical; fleet40 residual; static + runtime)

Oracle: `packages/api/session-controller/src/history/listener.ts:64-78,106-115` advances `nextExpectedSeq`, suppresses covered events, and throws on skipped seqs; `web/controller.ts:47-76` sets the snapshot cursor and consumes one queue.

Candidate Rust:
- `rust/apps/web/src/backend.rs:3426-3441` installs a Session observer that sends every committed event to `session_events`.
- `rust/crates/core/session/src/units/u023a/mod.rs:759-763` invokes observers synchronously for every committed event.
- `backend.rs:3484` installs forwarding before `append_many` at `3496-3498`; then `backend.rs:3518-3522` manually broadcasts the same input events again.
- `backend.rs:4876-4879` captures an immutable cursor; `4956-4960` drops only `event.seq <= cursor` but never advances the cursor and has no skipped-seq error.

Runtime reproduction: open two `session/follow` clients for A, rename A once. Both clients received two identical `session/title` frames with seqs `[0,0]` (`runtime-result.json checks.rename_follow_events`).

Impact: desktop/web clients can apply duplicate prompt/title/projection side effects; skipped events remain silent divergence.

### SMC-002 — Projection cell tokens still alias across live attachments and Backend facades; control frames have wrong ownership (critical; fleet40 residual; static + runtime)

Oracle: `packages/api/session-controller/src/control.ts:22-29,55-79` publishes projection changes with the exact Session object/id.

Candidate Rust:
- Live attachments allocate tokens from `SessionProjectionRuntime.next_token`, initialized at 1 (`rust/crates/session/session-projection/src/integration.rs:146-165,235-253`).
- BrowserBackend independently allocates tokens from its own counter, also initialized at 1 (`rust/apps/web/src/backend.rs:3173-3175,3313-3324`). The candidate makes backend tokens stable per session id, but does not coordinate them with live attachment tokens.
- Registry session keys are still `token().to_string()` (`rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1304`).
- Control publication resolves only the backend token map (`backend.rs:3040-3066`), so live tokens are either unknown or alias a different backend token.

Runtime reproduction: create sessions A and B, force the first backend projection facade read for B, open two control clients, then prompt A. Both control clients received projection frames labeled B for seqs 2,4,5,6,7,9; correct A frames=0, wrong B frames=6 (`runtime-interpretation.json`).

Impact: multi-client projection/title/list state is not trustworthy; one session can receive another session's projection state or no update.

### SMC-003 — Native GPUI follow still has no carrier-loss supervision or failure callback, though restart generation poisoning is fixed (major; fleet40 residual/changed; static)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:64-105` supervises replacement generations; `journal-stream.ts:222-225` delegates restart; the oracle Session invokes restart for rebaseline/recovery.

Candidate Rust improvement: `rust/apps/dsh-gpui/src/remote.rs:896-925` now aborts the old task and rotates in a fresh `watch::channel(false)`, so the exact fleet40 replacement-generation immediate-stop bug is fixed.

Residual defect: `open` still spawns exactly one follow task (`remote.rs:866-884`); carrier disconnect returns `gateway/internal` at `remote.rs:853-855` with no outer reconnect loop. The stored `failed` listener is never invoked anywhere in `remote.rs` (construction/storage only), so the Session object layer is not notified after a post-ready disconnect.

Reproduction: open a native session, drop/restart the Host websocket for `session/follow`, then send events from web. The follow task ends; no supervisor reopens it or calls the failure listener.

Impact: native desktop silently stops receiving durable events while web clients continue.

### SMC-004 — Native control reconnect can still deadlock while clearing projection stores (critical; fleet40 residual; static)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears and reloads projection/list state without holding a non-reentrant lock across user callbacks.

Candidate Rust:
- Every control generation calls `sessions.handle_connected()` before baseline (`rust/apps/dsh-gpui/src/remote.rs:1871-1900`).
- `ClientSessions.handle_connected` holds the manager `std::sync::Mutex` guard while iterating `state.projection_stores.values()` and calling `store.clear()` (`rust/crates/api/session-controller/src/units/u003/manager.rs:898-926`, especially 900-904).
- Every manager-created store has an any-listener that synchronously calls `manager.lock()` (`manager.rs:398-437`, especially 406-428).
- `ProjectionValueStore.clear` synchronously invokes listeners through `self.changed(&key)` (`u003/projections.rs:235-245,248-258`).
- The manager state lock is a plain `std::sync::Mutex` (`manager.rs:136-147`), not reentrant.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop run. `handle_connected` -> `clear` -> listener -> `manager.lock` deadlocks the control task before the new baseline.

Impact: session list/running/ownership projection state freezes in desktop after reconnect while web clients continue.

### SMC-007 — Shipped projection registry omits the title projection units, so cross-client title synchronization cannot work (major; newly identified residual; static + runtime)

Oracle: `packages/session/session-title/src/index.ts:266-279` defines the wire projection key `title`; `index.ts:369-380` registers `title` and `titleInput` into `ctx.sessionProjections`. Oracle list rows read `title` (`packages/api/session-controller/src/client/sessions/manager.ts:755-758`).

Candidate Rust: `rust/crates/session/session-title/src/units/u037c/mod.rs:147-165` contains pure title folds, but no shipped integration uses them. `rust/crates/session/session-projection/src/integration.rs:203-224` registers only todos, turnOutline, sessionStats, timeline, token measurement/usage/pressure/breakdown, and sessionListMetadata. BrowserBackend performs no additional title registration (`rust/apps/web/src/backend.rs:3033-3039`).

Runtime evidence: after a rename committed `session/title` at seq 0, neither control client received any projection frame (`control_projection_after_rename.client1=[]`, `client2=[]`). This absence is significant because the token path for A was mapped after the control baseline; a registered title fold should have emitted a frame even before considering SMC-002.

Reproduction: open control on client B, rename session A from client A, and watch for a `title` projection frame. None exists because no title fold is registered.

Impact: non-initiating desktop/web clients cannot converge list-row or `useProjection('title')` state through the control projection plane.

### SMC-008 — `session/rename` bypasses the session-title service owner (major; newly identified residual; static)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle.rename`. The service normalizes with a byte budget, rejects invisible titles with `session/title-invalid`, supersedes automatic generation, verifies exact live-session ownership, and appends through `Session.append` (`packages/session/session-title/src/index.ts:410-429`; `normalize.ts:21-31,53-61`).

Candidate Rust: `rust/apps/web/src/backend.rs:4561-4578` merely checks `.trim().is_empty()`, constructs a raw `session/title` payload using the unmodified request string, and directly calls `append_events`. It never uses the session-title service, never normalizes control/directive characters or whitespace, never truncates to the configured byte budget, never supersedes automatic generation, and returns the oracle-incompatible `bad_request` category for empty input.

Reproduction: rename a session to text containing ANSI/OSC/control or bidi-invisible characters, embedded whitespace/newlines, or an over-budget UTF-8 string. Rust accepts and broadcasts the raw spelling instead of the oracle-normalized title; empty-after-sanitization inputs are not classified as `session/title-invalid`.

Impact: desktop/web clients can diverge from oracle title semantics, and an in-flight automatic title generation is not authoritatively superseded by the user rename.

## Fixed fleet40 defects

### SMC-005 — fixed for session synchronization scope

`rust/apps/dsh-gpui/src/remote.rs:1878-1900` now opens `$events` and `session/control` as two logical streams on the same mux generation and calls `sessions.handle_connected()` before the opening baseline. `remote.rs:1938-1951` applies `api-session/*` host events from that mux. Therefore the fleet40 session-roster staleness path is repaired when the control/events carrier is replaced.

Residual architectural note, not counted as a session-sync defect here: `rust/apps/dsh-gpui/src/main.rs:3221-3295` still opens a separate `$events` socket for plugin/settings events and emits only synthetic `plugin-manager/changed` on replacement. `apply_host_event` ignores `api-session/*` there, so session synchronization no longer depends on it.

### SMC-006 — fixed and runtime-confirmed

`rust/apps/web/src/backend.rs:5449-5458` implements/registers dispatcher unary `session/events`; `rust/apps/dsh/src/desktop_remote.rs:709-724` dynamically registers every dispatcher unary endpoint, and `desktop_remote.rs:2032-2044` pins `session/events` in coverage. Runtime POST returned an 11-record events page rather than fleet40's HTTP 404.

## Artifact index

- `result.json` — machine-readable verdicts and defect matrix.
- `runtime-result.json` — full unary/websocket evidence frames.
- `runtime-interpretation.json` — corrected duplicate-prompt interpretation and key counts.
- `static-results.json` — mechanical exact-candidate facts/line anchors.
- `candidate-static-excerpts.txt` — exact `git show 2675a9d:path` excerpts.
- `oracle-excerpts.txt` — oracle comparison excerpts.
- `binary-verification.json`, `binary-sha256.txt`, `binary-stat.txt`, `build-manifest.json` — freshness proof.
- `runtime_validate.py`, `run-runtime-with-lock.sh`, `commands.txt`, `runtime-lock-status.txt` — exact runtime procedure.
- `desktop-host.stderr.log` — host boot/runtime log.
