# fleet56 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (`2026-11-29T04:54:52-08:00`, `Align standalone system prompt and Plugins action presentation`)  
Immediate baseline: fleet55 candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 3 residual defects**

## Method and freshness

- Static inspection used exact `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` content, never the mutable parent checkout. `static-results.json` carries mechanical facts, hashes, line anchors, oracle anchors, and verdicts; `candidate-static-excerpts.txt` carries line-numbered exact source including production reachability.
- fleet55 evidence was not copied blindly. `fleet55-to-candidate-implicated.diff` and blob hashes show `remote.rs`, manager/projections/service/session, integration/registry, title plane/service, and command plane are byte-identical to fleet55. `backend.rs` and `main.rs` changed, but `fleet55-diff-analysis.txt` mechanically finds **no diff hunk** containing the implicated synchronization/title/follow/control anchors; visible hunks are the post-fleet55 profile/model/preset and Ask-copy/test edits. Relevant anchors were re-found at exact candidate after those changes.
- Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json` names the exact candidate and build `2026-11-29T13:05:31.842708+00:00`. At `2026-11-29T13:07:15Z`, both runtime binaries matched sha256/size (`binary-verification.json`).
- No product process was launched. `/tmp/dsh56-runtime-lock` was continuously owned by a rapid succession of other fleet56 lanes during the probe window. This lane queued an atomic `mkdir` probe, never acquired, stopped before acquisition, and left no temp runtime tree. There is no launch or screenshot timestamp. Runtime-only prompt/event probes are marked not run; deterministic exact-source confirmations below stand.

## Pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | manifest candidate exact; sha256/size match for dsh and dsh-gpui in binary-verification.json |
| serialized runtime lock | blocked/not acquired | runtime-lock-observations.json; atomic mkdir probe never acquired; stopped before acquisition; no owner stolen |
| runtime multi-client prompt/event/title/projection probes | not run | lock contention; no stale binary used; no launch/screenshot timestamps exist |
| follow exactly-once publication | pass statically | single authoritative observer publication and lag failure in exact candidate source |
| ordinary same-process projection labels | pass statically | live reverse lookup plus shared token allocation |
| cold/live projection ownership after restart | pass statically | backend cold facades and live attachments allocate through one monotonic owner; regression test present |
| native control reconnect generation ordering | pass statically for ordering; overall reconnect fails by SMC-004 | handle_connected precedes baseline but deadlocks in projection clear chain |
| session/events page access | pass statically | Host endpoint and native pager both present |
| title/titleInput registration | pass statically | install_title_plane registers both definitions |
| rename normalization and invalid-title shape | pass statically | normalize_session_title plus regression test |
| rename owner supersession | fail | SMC-008 direct endpoint bypasses SessionTitleService.rename/supersede despite composed owner |
| native follow reconnect supervision/restart | fail | SMC-003 single terminal task, no failure callback, poisoned restart stop channel |
| native control reconnect projection clear | fail | SMC-004 non-reentrant mutex reentry chain through synchronous listeners |

## Residual defects

### SMC-003 — Native follow has no carrier-loss supervision/failure callback, and explicit restart is poisoned

- Severity/status: **major**, confirmed-static; classification: fleet45/fleet55 residual. `remote.rs` is byte-identical to fleet55, while production reachability was rechecked at exact candidate after post-fleet55 `main.rs` changes.
- Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-69` reopens logical streams across physical carrier generations and lines 64-69 restart only the current generation; `packages/api/gateway/src/client/journal-stream.ts:222-225` exposes restart; `packages/api/session-controller/src/client/sessions/session.ts:755-763` wires the failure callback.
- Exact candidate evidence:
  - `rust/apps/dsh-gpui/src/main.rs:21375-21380` production startup constructs `ClientSessions` from `native_session_remotes` and starts `NativeSessionControl`; `main.rs:21480-21485` retains the control/runtime objects; `remote.rs:1816` installs `NativeSessionEventStreamFactory`, so the path is reachable.
  - `rust/apps/dsh-gpui/src/remote.rs:875-888` open spawns one follow task; `remote.rs:857-864` makes carrier disconnect terminal.
  - `remote.rs:687,698,953` stores `StreamFailureListener`, but exact-candidate search finds no `(self.failed)` invocation (`failed_invocations: []`).
  - `remote.rs:900-927` restart sends true on the immutable shared stop channel at line 903, creates then discards a fresh channel at lines 904-909, and passes `self.stop.subscribe()` to the replacement at line 916; the replacement inherits `stop=true`.
  - restart is reachable from `rust/crates/api/session-controller/src/units/u003/session.rs:824` and `1313`.
- Reproduction: open a native desktop session follow, drop/restart the Host websocket for `session/follow`, then commit events from web. No supervisor reopens the logical stream or invokes the failure callback. Triggering journal restart (older-page invalidation or assistant rebaseline) starts a replacement whose first incoming snapshot is discarded because the inherited stop token is already true.
- Impact: native desktop silently stops receiving durable/session events while web clients continue; explicit recovery cannot consume a fresh opening snapshot.

### SMC-004 — Control reconnect still holds the non-reentrant manager mutex across synchronous projection-clear listeners

- Severity/status: **critical**, confirmed-static; classification: fleet45/fleet55 residual. Implicated manager/projections/service/remote blobs are byte-identical to fleet55 and exact-candidate reachability was rechecked.
- Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:737-751` clears/reloads state in JavaScript without a non-reentrant mutex held across callbacks.
- Exact candidate evidence:
  - `rust/crates/api/session-controller/src/units/u003/manager.rs:880-900` `handle_connected` holds the state `MutexGuard` while calling `store.clear` at line 884.
  - `u003/projections.rs:222-243` `clear` synchronously invokes listeners after rows are removed.
  - `manager.rs:396-412` the projection-store listener calls `manager.mark_dirty`; `manager.rs:150-162` `mark_dirty` synchronously invokes manager listeners.
  - `u003/service.rs:310-313` shipped `ClientSessions` subscribes `project_list`; `service.rs:768-770` `project_list` calls `manager.list_snapshot`.
  - `manager.rs:717-731` `list_snapshot` rebuilds through `build_list_snapshot` after `mark_dirty` clears the cache; `manager.rs:909-910` reenters the same non-reentrant state mutex.
  - `rust/apps/dsh-gpui/src/main.rs:21377-21380` starts this `NativeSessionControl` in production startup and `main.rs:21480` retains it in the ready runtime.
- Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call `handle_connected`. The first `store.clear` publishes synchronously; the shipped `ClientSessions` listener chain attempts manager-state reentry before the new baseline and deadlocks the control task.
- Impact: desktop session control/projection synchronization can freeze permanently on reconnect while web clients continue.

### SMC-008 — session/rename is normalized but still bypasses the composed session-title service owner

- Severity/status: **major**, confirmed-static; classification: fleet45/fleet55 residual. Normalization and invalid-title failure shape remain fixed, but owner/supersession bypass remains at exact candidate despite unrelated post-fleet55 `backend.rs` edits.
- Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`; `packages/session/session-title/src/index.ts:398-429` verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner; `normalize.ts:21-31,53-61` defines normalization.
- Exact candidate evidence:
  - `rust/apps/web/src/backend.rs:5751-5757` binds the shipped Remote endpoint directly to `backend.session_rename`.
  - `backend.rs:4523-4547` normalizes and directly `append_events` at line 4546; mechanical body inspection finds no `ServiceTitleFacade`/`SessionTitleService`/`titles.rename` use.
  - The composed owner is active: `backend.rs:2660-2668` constructs `ServiceTitleFacade` and `backend.rs:2697-2711` passes `Some(titles)` into `command_plane_services`; `title_plane.rs:498-557` registers the first-prompt provider and attaches title drivers to live agents.
  - `rust/crates/api/session-controller/src/units/u002/commands.rs:396-415` delegates through `titles.rename`; `title_plane.rs:572-594` implements that facade using `SessionTitleService.rename`.
  - `SessionTitleService.rename` at `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458` checks live ownership and calls `supersede`; `supersede` aborts active provider work at `mod.rs:582-600`. The direct Host path performs neither.
- Reproduction: start automatic provider title generation for a first prompt, then rename the session while generation is in flight through `session/rename`. Because the shipped endpoint appends directly instead of calling `SessionTitleService.rename`, the active provider revision is not aborted or made stale and may append its generated title after the user-pinned rename.
- Impact: a user-pinned title can be overwritten by stale automatic generation; rename ownership semantics differ between web/desktop Host and the oracle command plane.

## Fixed/passing scope rechecked at 71192adb

- **SMC-001**: fixed-static — `backend.rs:3099-3125` object-guarded live observer; `3392-3405` no manual echo of provisional inputs; `4750-4765` subscription before opening read; `4901/4918` lagged broadcast fails stream.
- **SMC-002**: fixed-static — `integration.rs:194-195` shared `allocate_facade_token`; live attach line 265; backend cold facade line 2959; no independent backend `AtomicU64` counter; regression test `backend.rs:8550`.
- **SMC-005**: fixed-static — `remote.rs:1689-1704` reconnecting control generation; `handle_connected` before baseline at 1736.
- **SMC-006**: fixed-static — `backend.rs:5771` registers unary `session/events`; `remote.rs:100` and `735` native pager consumes it.
- **SMC-007**: fixed-static — `integration.rs:248` ready title unit; `title_plane.rs:504/507` registers title and titleInput; `backend.rs:2660/2711` composes/passes owner.
- **SMC-008 normalization subcheck**: fixed-static — `backend.rs:4523-4547` calls `normalize_session_title` with shipped 80-byte budget and returns oracle invalid-title failure shape; regression test `backend.rs:6727-6747`.

## Artifact index

- `static-results.json` — machine-readable exact-candidate facts, fleet55 blob comparison, oracle anchors, derived booleans, verdicts
- `candidate-static-excerpts.txt` — line-numbered git-show excerpts at exact candidate including production reachability and regression tests
- `oracle-excerpts.txt` — line-numbered TypeScript oracle excerpts at oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- `fleet55-to-candidate-implicated.diff` — exact diff over implicated files
- `fleet55-diff-analysis.txt` — mechanical proof no changed hunk contains the implicated synchronization/title/follow/control anchors
- `binary-verification.json` / `binary-verification.txt` — sha256/size/mtime comparison against `build-manifest.json`
- `runtime-lock-observations.json` — serialization evidence and non-acquisition timeline
- `runtime_validate.py` — prepared exact runtime probe adapted to fleet56 binary/lock; not executed because lock never acquired
- `run_runtime_locked.py` — atomic mkdir lock owner script; never removes another owner
- `commands.txt` — commands used
- `candidate-commit.txt` — exact commit object id/date/subject used for all git show static reads
- `runtime-lock-status.txt` — explicit non-acquisition note
