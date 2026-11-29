# fleet58 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`2026-11-29T06:16:54-08:00`, `Embed WebKit in the native Browser sidebar`)  
Immediate baseline: fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 3 residual defects**

## Method and freshness

- Static inspection used exact `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` content, never the mutable parent checkout. `static-results.json` carries mechanical facts, hashes, line anchors, oracle anchors, and verdicts; `candidate-static-excerpts.txt` and `supplementary-exact-excerpts.txt` carry line-numbered exact source including production reachability.

- fleet57 evidence was not copied blindly. `fleet57-to-candidate-name-status.txt` and `implicated-changed-paths.txt` list exact changed paths. `function-body-comparison.json` proves the lane's core backend methods (`session_prompt`, `session_events`, `session_follow`, `session_control_stream`, `session_rename`, projection facade/baseline methods) are byte-identical even though `backend.rs` changed around them. `remote.rs`, `manager.rs`, `projections.rs`, `service.rs`, `title_plane.rs`, session-title, projection integration, and command-plane files are byte-identical complete files. The lane-visible post-fleet57 change is the incremental native event-window path in `u003/events.rs` and `main.rs`; it was reviewed mechanically and is described in `fleet57-diff-analysis.txt`.

- Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` names the exact candidate and build `2026-11-29T14:26:27.184922+00:00`. At `2026-11-29T14:28:52Z`, both runtime binaries matched sha256/size (`binary-verification.json`).

- `/tmp/dsh58-runtime-lock` was owned by other fleet58 lanes during six atomic mkdir probes from `2026-11-29T14:37:03Z` through `14:43:56Z`. At `2026-11-29T14:47:32Z` this lane acquired the lock cleanly, wrote owner/pid inside it, launched only the manifest-exact `dsh desktop-host`, completed the measurement, shut the process down, removed its temporary tree, and released only its own lock at `14:48:09Z`. There is no GUI screenshot because the measurement drove the Host Remote websocket/unary plane directly rather than a browser.

## Pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | manifest candidate exact; sha256/size match for dsh and dsh-gpui in binary-verification.json |
| serialized runtime lock | pass | initially busy under other lanes, then acquired cleanly at 14:47:32Z; owner/pid written; released after process shutdown at 14:48:09Z; runtime-lock-observations.json |
| runtime multi-client prompt/event/title/projection probes | pass with corrected analysis | runtime-result.json plus runtime-analysis.json: control/follow duplication, rename exactly-once, projection ownership, normalization, and logical prompt idempotency passed |
| follow exactly-once publication | pass statically | single authoritative object-guarded observer publication and lag failure in exact candidate source |
| ordinary same-process projection labels and cold/live ownership | pass statically | live reverse lookup plus shared token allocation; regression test present |
| native control reconnect generation ordering | pass statically for ordering; overall reconnect fails by SMC-004 | handle_connected precedes baseline but deadlocks in projection clear chain |
| session/events page access | pass statically | Host endpoint and native pager both present |
| title/titleInput registration | pass statically | install_title_plane registers both definitions; backend composes/passes owner |
| rename normalization and invalid-title shape | pass statically | normalize_session_title plus oracle-shaped invalid-title failure |
| rename owner supersession | fail | SMC-008 direct endpoint bypasses SessionTitleService.rename/supersede despite composed owner |
| native follow reconnect supervision/restart | fail | SMC-003 single terminal task, no failure callback, poisoned restart stop channel |
| native control reconnect projection clear | fail | SMC-004 non-reentrant mutex reentry chain through synchronous listeners |
| post-fleet57 incremental native streaming transcript synchronization | pass statically/no new defect found | transient suffix is revisioned and non-transient mutations force full snapshot; regression tests present |
| runtime duplicate prompt request-id idempotency | pass after lifecycle correction | two concurrent calls returned accepted; durable log contains one distinct user message id; raw seq/string counts double-count the same inbox-to-user-message lifecycle |
| runtime rename multi-client exactly-once | pass | both follow clients received exactly one session/title event at seq 3; control projection frames had correct session and no wrong-session frames |
| runtime cold/live projection ownership after Host restart | pass | cold session B retained title=null and canonical /private/tmp work-b cwd; it did not inherit live session A title/cwd |
| runtime rename normalization | pass | malformed control/bidi/whitespace input returned oracle-normalized title `evil title` |

## Runtime measurement

- Binary/launch freshness: manifest build `2026-11-29T14:26:27.184922+00:00`; binary verification `14:28:52Z`; lock acquired `14:47:32Z`; first Host launched `14:47:32Z` and ready `14:47:43Z`; second Host launched `14:48:07Z` and ready/finished `14:48:09Z`; lock released `14:48:09Z`. No screenshot exists because no GUI/browser was driven.
- Passing measurements: two `session/control` clients both received `baseline`; two `session/follow` clients both received `snapshot`; rename `sync probe title` committed at seq 3 and each follow client received exactly one title event at seq 3; control projection frames after rename/prompt were for the correct session with zero wrong-session frames; malformed rename input returned oracle-normalized `evil title`; after Host restart cold session B did not inherit live session A's title or cwd.
- Prompt idempotency correction: two concurrent duplicate `requestId` calls both returned `{accepted:true}`, and the durable log contains one distinct logical user message id (`7ad57577-533d-4133-948e-56eabbde9a52`). The raw probe's `exactly_one_*` false values are lifecycle double-counts: that same message first appears inside `agent/inbox/spliced` at seq 4 and then as materialized `user/message` at seq 9. `runtime-analysis.json` is authoritative for this correction.
- Path correction: the raw probe expected literal `/tmp/...`; macOS canonicalizes to `/private/tmp/...`, so cold cwd ownership is correct. `runtime-analysis.json` is authoritative for this correction.
- The copied profile's model turn ended with `INVALID_RETRY_POLICY` (`retryPolicy: unknown key "initialDelayMs"`), so assistant model streaming was not meaningful. This does not affect the completed admission/event/title/projection measurements above and is outside the three counted synchronization defects.

## Residual defects

### SMC-003 — Native follow has no carrier-loss supervision/failure callback, and explicit restart is poisoned

- Severity/status: **major**, confirmed-static; classification: fleet45/fleet57 residual. `remote.rs` and the reachability session-controller files are byte-identical to fleet57; production reachability was rechecked in changed `main.rs`.
- Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-69` reopens logical streams across physical carrier generations and lines 64-69 restart only the current generation; `packages/api/gateway/src/client/journal-stream.ts:222-225` exposes restart; `packages/api/session-controller/src/client/sessions/session.ts:755-763` wires the failure callback.
- Exact candidate evidence:
  - `rust/apps/dsh-gpui/src/main.rs:21580-21585` production startup constructs `ClientSessions` from `native_session_remotes` and starts `NativeSessionControl`; `main.rs:21685` retains the control object; `remote.rs:1816` installs `NativeSessionEventStreamFactory`.
  - `rust/apps/dsh-gpui/src/remote.rs:875-888` open spawns one follow task; `remote.rs:857-864` treats carrier disconnect as terminal.
  - `remote.rs:687,698,953` stores `StreamFailureListener`, but exact-candidate search finds no `(self.failed)` invocation (`failed_invocations: []` in `static-results.json`).
  - `remote.rs:900-927` restart sends true on the immutable shared stop channel at line 903, creates then discards a fresh channel at lines 904-909, and passes `self.stop.subscribe()` to the replacement at line 916; the replacement inherits stop=true.
  - Restart is reachable from `rust/crates/api/session-controller/src/units/u003/session.rs:824` and `1313`.
- Reproduction: Open a native desktop session follow, drop/restart the Host websocket for session/follow, then commit events from web. No supervisor reopens the logical stream or invokes the failure callback. Triggering journal restart (older-page invalidation or assistant rebaseline) starts a replacement whose first incoming snapshot is discarded because the inherited stop token is already true.
- Impact: Native desktop silently stops receiving durable/session events while web clients continue; explicit recovery cannot consume a fresh opening snapshot.

### SMC-004 — Control reconnect still holds the non-reentrant manager mutex across synchronous projection-clear listeners

- Severity/status: **critical**, confirmed-static; classification: fleet45/fleet57 residual. Implicated manager/projections/service/remote blobs are byte-identical to fleet57 and exact-candidate reachability was rechecked.
- Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:737-751` clears/reloads state in JavaScript without a non-reentrant mutex held across callbacks.
- Exact candidate evidence:
  - `rust/crates/api/session-controller/src/units/u003/manager.rs:880-900` `handle_connected` holds the state `MutexGuard` while calling `store.clear` at line 884.
  - `u003/projections.rs:222-243` `clear` synchronously invokes listeners after rows are removed.
  - `manager.rs:396-412` the projection-store listener calls `manager.mark_dirty`; `manager.rs:150-162` `mark_dirty` synchronously invokes manager listeners.
  - `u003/service.rs:310-313` shipped `ClientSessions` subscribes `project_list`; `service.rs:768-770` `project_list` calls `manager.list_snapshot`.
  - `manager.rs:717-731` `list_snapshot` rebuilds through `build_list_snapshot` after `mark_dirty` clears the cache; `manager.rs:909-910` reenters the same non-reentrant state mutex.
  - `rust/apps/dsh-gpui/src/main.rs:21582-21585` starts this `NativeSessionControl` in production startup.
- Reproduction: Populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call `handle_connected`. The first `store.clear` publishes synchronously; the shipped `ClientSessions` listener chain attempts manager-state reentry before the new baseline and deadlocks the control task.
- Impact: Desktop session control/projection synchronization can freeze permanently on reconnect while web clients continue.

### SMC-008 — session/rename is normalized but still bypasses the composed session-title service owner

- Severity/status: **major**, confirmed-static; classification: fleet45/fleet57 residual. Normalization and invalid-title failure shape remain fixed, but owner/supersession bypass remains at exact candidate. `backend.rs` changed after fleet57, yet the extracted `session_rename` body is byte-identical and the active owner is still bypassed.
- Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`; `packages/session/session-title/src/index.ts:398-429` verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner; `normalize.ts:21-31,53-61` defines normalization.
- Exact candidate evidence:
  - `rust/apps/web/src/backend.rs:5878-5885` binds the shipped Remote endpoint directly to `backend.session_rename`.
  - `backend.rs:4570-4601` normalizes and directly `append_events` at lines 4592-4594; mechanical body inspection finds no `ServiceTitleFacade`/`SessionTitleService`/`titles.rename` use.
  - The composed owner is active: `backend.rs:2665-2673` constructs `ServiceTitleFacade` and `backend.rs:2724-2738` passes `Some(titles)` into `command_plane_services`; `title_plane.rs:498-557` registers the first-prompt provider and attaches title drivers to live agents.
  - `rust/crates/api/session-controller/src/units/u002/commands.rs:397-413` delegates through `titles.rename`; `title_plane.rs:572-594` implements that facade using `SessionTitleService.rename`.
  - `SessionTitleService.rename` at `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458` checks live ownership and calls supersede; supersede aborts active provider work at `mod.rs:582-600`. The direct Host path performs neither.
- Reproduction: Start automatic provider title generation for a first prompt, then rename the session while generation is in flight through `session/rename`. Because the shipped endpoint appends directly instead of calling `SessionTitleService.rename`, the active provider revision is not aborted or made stale and may append its generated title after the user-pinned rename.
- Impact: A user-pinned title can be overwritten by stale automatic generation; rename ownership semantics differ between web/desktop Host and the oracle command plane.

## Fixed/passing scope rechecked at 725e33f2

- **SMC-001**: fixed-static — `backend.rs:3142-3165` object-guarded live observer; `3438-3442` no manual echo of provisional inputs; `4794-4809` subscription/binding before opening read; `4947-4965` lagged broadcast fails stream.
- **SMC-002**: fixed-static — `integration.rs:194-195` shared `allocate_facade_token`; live attach line 265; backend cold facade line 3006; no independent backend `AtomicU64` counter; regression test `backend.rs:8662-8705`.
- **SMC-005**: fixed-static — `remote.rs:1689-1704` reconnecting control generation; `handle_connected` before baseline at 1736.
- **SMC-006**: fixed-static — `backend.rs:5898` registers unary `session/events`; `remote.rs:100` and `735` native pager consumes it.
- **SMC-007**: fixed-static — `integration.rs:248` ready title unit; `title_plane.rs:503-508` registers title and titleInput; `backend.rs:2665/2737` composes/passes owner.
- **SMC-008 normalization subcheck**: fixed-static — `backend.rs:4570-4581` calls `normalize_session_title` with shipped 80-byte budget and returns oracle invalid-title failure shape.
- **Incremental native streaming change**: changed/no new static defect — `events.rs:126-190` returns `Unchanged`, a revisioned transient suffix, or a full `Snapshot`; `events.rs:242-282` advances `last_non_transient_revision` for every non-transient mutation, so settlement/history/durable append invalidates suffix reuse. `main.rs:1662-1682` applies only the transient tail incrementally and `main.rs:1880-1980` rereads through `update_since`; regression tests at `events.rs:312-342` and `main.rs:22016-22055` cover suffix/settlement behavior.

## Artifact index

- `result.json` — machine-readable verdict, defects, pass/fail matrix, runtime state, artifact index
- `static-results.json` — machine-readable exact-candidate facts, fleet57 blob comparison, oracle anchors, derived booleans, verdicts
- `function-body-comparison.json` — byte-level extracted body comparison for sync/title/prompt/follow/projection methods whose enclosing files changed
- `candidate-static-excerpts.txt` — line-numbered git-show excerpts at exact candidate
- `supplementary-exact-excerpts.txt` — fuller exact line ranges for restart, rename, mutex chain, owner composition, projection ownership, and incremental event consumption
- `oracle-excerpts.txt` — line-numbered TypeScript oracle excerpts at oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- `oracle-file-hashes.json` — oracle file hashes used for mechanical comparison
- `fleet57-to-candidate-name-status.txt` — exact changed-path list
- `implicated-changed-paths.txt` — changed paths in the synchronization/session-controller surface
- `fleet57-diff-analysis.txt` — mechanical proof of byte-identical lane surfaces and review of the changed incremental streaming path
- `binary-verification.json` / `binary-verification.txt` — sha256/size/mtime comparison against build-manifest.json
- `runtime-lock-observations.json` — serialization evidence and non-acquisition timeline
- `runtime-result.json` — raw executed desktop-host websocket/unary measurement; raw exactly-one/path booleans are superseded by lifecycle/canonicalization analysis
- `runtime-analysis.json` — machine-readable corrected interpretation of runtime-result: one logical prompt id and canonical /tmp path handling
- `runtime_validate.py` — exact runtime probe adapted to fleet58 binary/lock and executed under the serialization lock
- `runtime-launch-invocation.txt` — lock wrapper timestamps and runtime_validate exit code
- `desktop-host.stderr.log` — desktop-host stderr log from the completed measurement
- `runtime-validate.stdout` / `runtime-validate.stderr` — runtime probe stdout/stderr (both empty)
- `commands.txt` — commands used
- `candidate-commit.txt` — exact commit object id/date/subject used for all git show static reads
- `runtime-lock-status.txt` — explicit lock acquisition/release note
