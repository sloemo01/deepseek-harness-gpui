# fleet54 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`2026-11-29T03:21:25-08:00`, `Render the native model catalog in browser settings`)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 3 residual defects**

## Method and freshness

- Static inspection used exact `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` content, never the mutable parent checkout. `static-results.json` carries mechanical facts, hashes, line anchors, oracle anchors, and corrected verdicts; `candidate-static-excerpts.txt` carries line-numbered exact source including production reachability.
- Oracle comparison source is `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; excerpts are in `oracle-excerpts.txt`.
- fleet53 evidence was not copied blindly. `static-results.json` compares exact blobs to fleet53. `remote.rs`, manager/projections/service, title service, and title plane are byte-identical, while `backend.rs` and projection `integration.rs` changed. `fleet53-to-candidate-implicated.diff` shows the material synchronization change: the independent backend projection-token counter was removed and cold facades now allocate through the shared projection runtime. Every residual verdict was rechecked at exact candidate line anchors, including whether post-fleet53 native agent-plane sharing changed reachability.
- Manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json` names the exact candidate and build `2026-11-29T11:33:17.537254+00:00`. At `2026-11-29T11:35:02Z`, `dsh` sha256 was `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58` and `dsh-gpui` sha256 was `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, matching the manifest (`binary-verification.json`).
- No product process was launched. `/tmp/dsh54-runtime-lock` was already owned at `2026-11-29T11:33:59Z` and remained contended by a rapid succession of other fleet54 lanes through the measurement window. This lane queued an atomic `mkdir` probe, never acquired the lock, and stopped probe pid `97886` before acquisition at about `2026-11-29T11:41:41Z`. See `runtime-lock-observations.json`. `/tmp/dsh54-sync-session-multiclient-residual-runtime` does not exist. There is therefore no launch or screenshot timestamp. This does not weaken the deterministic exact-source confirmations below, but runtime-only prompt/event probes are explicitly marked not run.

## Pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | manifest commit exact; sha256/size/mtime match in `binary-verification.json` |
| serialized runtime lock | blocked/not acquired | `runtime-lock-observations.json`; no other lane's lock was removed or stolen |
| runtime multi-client probes | not run | lock contention; no stale binary used |
| follow exactly-once publication | pass statically | `backend.rs:2928-2988`, `3163-3228`, `4566-4598`, `4670-4745` |
| ordinary same-process projection labels | pass statically | live reverse lookup `backend.rs:2476-2503`; shared token allocation below |
| cold/live projection ownership after restart | pass statically | shared allocator `integration.rs:194-195`; live attach `integration.rs:265`; cold facade `backend.rs:2792`; regression test `backend.rs:8102-8148` |
| title/titleInput registration | pass statically | `title_plane.rs:498-509` |
| rename normalization | pass statically | `backend.rs:4343-4374` |
| rename owner supersession | **fail** | direct endpoint `backend.rs:5463-5470` and direct append `backend.rs:4343-4374` bypass `SessionTitleService.rename` |
| native follow reconnect supervision/restart | **fail** | `remote.rs:749-765`, `845-932`; no `(self.failed)` invocation |
| native control reconnect projection clear | **fail** | mutex reentry chain `manager.rs:880-900` -> `projections.rs:222-243` -> `manager.rs:150-162` -> `service.rs:310-313,768-770` -> `manager.rs:717-731,909-910` |

## Fixed/changed since fleet53

### SMC-002 — cold/live projection token aliasing is fixed at 4e9cc501 (fleet45 residual now fixed)

fleet53 had two independent numeric token allocators starting at 1. Exact candidate evidence:

- `rust/crates/session/session-projection/src/integration.rs:194-195` now exposes one registry-wide `allocate_facade_token` over the runtime's monotonic `next_token`.
- Live attachments allocate through that owner at `integration.rs:265`.
- BrowserBackend cold facades allocate through the same owner at `rust/apps/web/src/backend.rs:2792`; the fleet53 `next_projection_token: AtomicU64::new(1)` field is removed.
- Registry keys are still decimal token strings (`u038a/mod.rs:1302`), but tokens are unique within the registry lifetime, so decimal representation no longer aliases cold and live facades.
- `backend.rs:2816-2859` still prefers the live facade for exact baselines and hints.
- The candidate contains regression coverage at `backend.rs:8102-8148` (`cold_catalog_projection_does_not_shadow_live_title_updates`).

This was not runtime-reconfirmed because the serialization lock was not acquired, but the old collision mechanism is mechanically removed.

## Confirmed defects

### SMC-003 — native follow has no supervised reconnect/failure notification; restart is poisoned (major; fleet45 residual-and-changed)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-69,98-115` reopens logical streams across carrier generations; `journal-stream.ts:222-225` exposes restart; `client/sessions/session.ts:755-763` wires the failure callback.

Exact candidate evidence:

- The path remains reachable after native agent-plane sharing: `rust/apps/dsh-gpui/src/main.rs:21368-21482` builds `ClientSessions` from `native_session_remotes` and starts `NativeSessionControl`; `remote.rs:1816` installs `NativeSessionEventStreamFactory`.
- `rust/apps/dsh-gpui/src/remote.rs:870-888` spawns exactly one follow task.
- Carrier disconnect is terminal at `remote.rs:857-864`.
- `StreamFailureListener` is stored (`remote.rs:687,698,705`) but exact `git grep -F '(self.failed)'` at the candidate returns no invocation.
- `restart` at `remote.rs:900-927` sets the immutable shared stop channel true, creates and discards a fresh watch channel, does not abort/take the old task, and passes `self.stop.subscribe()` to the replacement. The replacement inherits `stop=true`; the follow loop checks that token before processing the next frame.

Reproduction: open a native desktop session follow, drop/restart the Host websocket for `session/follow`, then commit events from web. No supervisor reopens the stream or reports failure. Explicit journal restart starts a replacement whose first incoming snapshot is discarded because the inherited stop token is already true.

### SMC-004 — native control reconnect can deadlock while clearing projections (critical; fleet45 residual)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears/reloads without holding a non-reentrant lock across callbacks.

Exact candidate chain:

1. `rust/crates/api/session-controller/src/units/u003/manager.rs:880-900` — `handle_connected` holds the state `MutexGuard` while calling `store.clear()` at line 884.
2. `u003/projections.rs:222-243` — `clear()` synchronously invokes listeners.
3. `manager.rs:396-412` — the projection-store listener calls `manager.mark_dirty()`.
4. `manager.rs:150-162` — `mark_dirty` synchronously invokes manager listeners after invalidating the snapshot cache.
5. `u003/service.rs:310-313` — shipped `ClientSessions` subscribes `project_list`.
6. `service.rs:768-770` — `project_list` calls `manager.list_snapshot()`.
7. `manager.rs:717-731` and `909-910` — snapshot rebuild reenters the same non-reentrant state mutex.
8. Production reachability: `rust/apps/dsh-gpui/src/main.rs:21374-21377` starts this control loop and `main.rs:21477` retains it.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call `handle_connected`. The first `store.clear()` synchronously reenters the manager mutex before the new baseline and deadlocks the control task.

### SMC-008 — rename normalization fixed, but rename still bypasses the session-title owner (major; fleet45 residual-but-partially-fixed)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`; `packages/session/session-title/src/index.ts:410-429` verifies exact live ownership, normalizes, supersedes automatic generation, and appends through the owner; `normalize.ts:21-31,53-61` defines normalization.

Exact candidate evidence:

- Shipped endpoint binding is direct: `rust/apps/web/src/backend.rs:5463-5470` -> `backend.session_rename`.
- `backend.rs:4343-4374` normalizes then directly calls `append_events`; it never uses `ServiceTitleFacade` or `SessionTitleService`.
- The owner is composed and active: `backend.rs:2592-2600` constructs `ServiceTitleFacade`, `backend.rs:2621-2635` passes `Some(titles)` into command-plane services, and `title_plane.rs:510-557` registers the first-prompt provider/attaches drivers.
- Oracle-shaped command-plane delegation exists at `rust/crates/api/session-controller/src/units/u002/commands.rs:397-415`; `title_plane.rs:559-595` implements the facade through `SessionTitleService.rename`.
- `SessionTitleService.rename` checks live ownership and calls `supersede` at `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458`; `supersede` aborts active provider work at `mod.rs:582-600`. The direct Host path performs neither.

Reproduction: start automatic provider title generation for a first prompt, then rename through `session/rename` while generation is in flight. The direct endpoint does not abort or stale the active provider revision, so a generated title can append after the user-pinned rename.

## fleet45 overlap verdicts

| fleet45 defect | verdict at 4e9cc501 | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **fixed statically** | object-guarded observer, no provisional echo, lagged broadcast fails |
| SMC-002 projection token aliasing / wrong ownership | **fixed at this candidate** | fleet53 independent backend counter removed; live/cold allocate through one monotonic owner |
| SMC-003 native follow reconnect | **residual-and-changed** | no supervision/failure callback; restart remains poisoned |
| SMC-004 native control reconnect deadlock | **residual** | exact mutex reentry chain remains and is production-reachable |
| SMC-005 fragmented event ownership/no repair | **fixed statically** | reconnecting control generation and `handle_connected` before baseline remain present |
| SMC-006 unary `session/events` missing | **fixed statically** | `backend.rs:5483-5490`; native pager `remote.rs:725-746` |
| SMC-007 title projections unregistered | **fixed statically** | Host composition registers `title` and `titleInput` |
| SMC-008 rename bypasses owner | **residual-but-partially-fixed** | normalization fixed; owner/supersession bypass remains |

No additional independent defect was counted. The poisoned explicit restart is tracked inside SMC-003 rather than as a separate defect.

## Cleanup/artifact discipline

No product source was edited, no branch was switched, nothing was committed or pushed, and no PR was opened. No binaries, node_modules, payload caches, target directories, extraction trees, or large runtime state were copied. Temporary runtime state was never created because no product process launched. Artifact files are scripts, JSON, text excerpts/logs, and one small source diff only.
