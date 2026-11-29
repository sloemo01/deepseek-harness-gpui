# fleet53 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 4 residual/changed defects**

## Method and freshness

- Static inspection used exact `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` content, never the mutable parent checkout. `static_validate.py` mechanically extracted line anchors into `static-results.json`; `candidate-static-excerpts.txt` carries the line-numbered exact source.
- Oracle comparison source is `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; excerpts are in `oracle-excerpts.txt`.
- The fleet52 comparison was not copied blindly. `fleet52-blob-comparison.json` shows every implicated native/client/projection/title file is byte-identical to fleet52 except `rust/apps/web/src/backend.rs`; `backend-fleet52-to-candidate.diff` shows that backend diff is composition/profile-tooling wiring and does not edit the implicated follow, projection-token, follow-stream, or rename logic. Each verdict below was nevertheless rechecked at exact candidate line anchors.
- Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names the exact candidate and build `2026-11-29T10:56:56.692688+00:00`. At `2026-11-29T11:02:02Z`, `dsh` sha256 was `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` and `dsh-gpui` sha256 was `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, matching the manifest (`binary-verification.txt`).
- No product process was launched. `/tmp/dsh53-runtime-lock` remained contended by other lanes during the measurement window; this lane's queued probe was stopped before it acquired the mutex. See `runtime-lock-observations.json`. `/tmp/dsh53-sync-session-multiclient-residual-runtime` does not exist, and no process tree or runtime state remains. There is therefore no launch or screenshot timestamp. This does not weaken the four deterministic exact-source defect confirmations, but ordinary same-process runtime improvements are reported as static/change evidence rather than runtime-reconfirmed.

## Pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | manifest commit exact; sha256/size/mtime match in `binary-verification.txt` |
| serialized runtime lock | blocked/not acquired | `runtime-lock-observations.json`; no other lane's lock was removed or stolen |
| runtime multi-client probes | not run | lock contention; no stale binary used |
| follow exactly-once publication | pass statically | `backend.rs:2921-2947`, `3156-3221`, `4549-4579`, `4719-4722` |
| ordinary same-process projection labels | changed/likely fixed statically | live reverse lookup `backend.rs:2476-2502`; live-facade baselines `backend.rs:2809-2824` |
| cold/live projection ownership after restart | **fail** | independent token allocators `integration.rs:181,260` and `backend.rs:2668,2780-2791`; registry key `u038a/mod.rs:1298-1304` |
| title/titleInput registration | pass statically | `title_plane.rs:498-509` |
| rename normalization | pass statically | `backend.rs:4325-4356` |
| rename owner supersession | **fail** | direct endpoint `backend.rs:5445-5454` and direct append `backend.rs:4325-4356` bypass `SessionTitleService.rename` |
| native follow reconnect supervision/restart | **fail** | `remote.rs:749-865`, `870-888`, `900-927`; no `(self.failed)` invocation |
| native control reconnect projection clear | **fail** | mutex reentry chain `manager.rs:880-900` -> `projections.rs:222-243` -> `manager.rs:150-162` -> `service.rs:310-313,768-770` -> `manager.rs:909-910` |

## Confirmed defects

### SMC-002 — cold backend and live attachment projection tokens still alias (critical; fleet45 residual-changed; static)

Oracle: `packages/api/session-controller/src/control.ts:22-29,55-79` publishes projection changes with the exact Session object/id; projection state is object-owned, not keyed by reusable integers.

Exact candidate evidence:

- Live attachment tokens start at 1: `rust/crates/session/session-projection/src/integration.rs:181`, allocated at `integration.rs:260`.
- BrowserBackend cold-facade tokens independently start at 1: `rust/apps/web/src/backend.rs:2668`, allocated/stable only within the backend map at `backend.rs:2780-2791`.
- Registry identity is only the decimal token string: `rust/crates/session/session-projection/src/units/u038a/mod.rs:1298-1304`.
- Non-activating `session/projections` reads use the backend facade when no live facade exists: `backend.rs:3244-3258`.
- Resuming/activating a session allocates a live token through `attach_projections`: `rust/crates/session/session-persistence/src/runtime.rs:593-624` (especially 619).
- Live-first reverse label lookup at `backend.rs:2476-2502` fixes ordinary control labels but does not partition the cell key space.

Reproduction: create sessions A/B; restart the Host against the same persistence root; activate or rename A first so it receives live token 1; then read `session/projections` for non-activated B so it receives backend token 1. Both facades key every projection cell as `"1"`, so B can read/share A projection state.

### SMC-003 — native follow has no supervised reconnect/failure notification; restart is poisoned (major; fleet45 residual-and-changed; static)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-69,98-115` reopens logical streams over carrier generations; `journal-stream.ts:222-225` exposes restart; `client/sessions/session.ts:755-763` wires the failure callback.

Exact candidate evidence:

- `rust/apps/dsh-gpui/src/remote.rs:870-888` spawns exactly one follow task.
- Carrier disconnect is terminal at `remote.rs:857-864`.
- `StreamFailureListener` is stored (`remote.rs:687,698,705`) but exact grep finds no `(self.failed)` invocation.
- `restart` at `remote.rs:900-927` sets the immutable shared stop channel true, discards the fresh watch channel it creates, does not abort/take the old task, and passes `self.stop.subscribe()` to the replacement. The replacement inherits `stop=true`.

Reproduction: open a native desktop session follow, drop/restart the Host websocket for `session/follow`, then commit events from web. No supervisor reopens the stream or reports failure. Explicit journal restart cannot consume a fresh opening snapshot because its stop token is already true.

### SMC-004 — native control reconnect can deadlock while clearing projections (critical; fleet45 residual; static)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears/reloads without holding a non-reentrant lock across callbacks.

Exact candidate chain:

1. `rust/crates/api/session-controller/src/units/u003/manager.rs:880-900` — `handle_connected` holds the state `MutexGuard` while calling `store.clear()` at line 884.
2. `u003/projections.rs:222-243` — `clear()` synchronously invokes listeners.
3. `manager.rs:396-412` — the projection-store listener calls `manager.mark_dirty()`.
4. `manager.rs:150-162` — `mark_dirty` synchronously invokes manager listeners.
5. `u003/service.rs:310-313` — shipped `ClientSessions` subscribes `project_list`.
6. `service.rs:768-770` — `project_list` calls `manager.list_snapshot()`.
7. `manager.rs:717-731` and `909-910` — snapshot rebuild reenters the same non-reentrant state mutex.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call `handle_connected`. The first `store.clear()` synchronously reenters the manager mutex before the new baseline and deadlocks the control task.

### SMC-008 — rename normalization fixed, but rename still bypasses the session-title owner (major; fleet45 residual-but-partially-fixed; static)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`; `packages/session/session-title/src/index.ts:410-429` verifies exact live ownership, normalizes, supersedes automatic generation, and appends through the owner; `normalize.ts:21-31,53-61` defines normalization.

Exact candidate evidence:

- Shipped endpoint binding is direct: `rust/apps/web/src/backend.rs:5445-5454` -> `backend.session_rename`.
- `backend.rs:4325-4356` normalizes then directly calls `append_events`; it never uses `ServiceTitleFacade` or `SessionTitleService`.
- The owner exists but is not used by this endpoint: `rust/apps/web/src/title_plane.rs:559-595`; oracle-shaped command-plane delegation at `rust/crates/api/session-controller/src/units/u002/commands.rs:397-415`.
- `SessionTitleService.rename` checks live ownership and calls `supersede` at `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458`; `supersede` aborts active provider work at `mod.rs:582-600`.

Reproduction: start automatic provider title generation for a first prompt, then rename while generation is in flight. The direct endpoint does not abort or stale the active provider revision, so a generated title can append after the user-pinned rename.

## fleet45 overlap verdicts

| fleet45 defect | verdict at 6839679c | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **fixed statically** | object-guarded observer, no provisional echo, lagged broadcast fails |
| SMC-002 projection token aliasing / wrong ownership | **residual-changed** | ordinary same-process labels appear repaired; cold/live numeric key collision remains |
| SMC-003 native follow reconnect | **residual-and-changed** | no supervision/failure callback; restart is poisoned again |
| SMC-004 native control reconnect deadlock | **residual** | exact mutex reentry chain remains |
| SMC-005 fragmented event ownership/no repair | **fixed statically** | reconnecting control generation and `handle_connected` before baseline remain present |
| SMC-006 unary `session/events` missing | **fixed statically** | endpoint and native pager exist |
| SMC-007 title projections unregistered | **fixed statically** | Host composition registers `title` and `titleInput` |
| SMC-008 rename bypasses owner | **residual-but-partially-fixed** | normalization fixed; owner/supersession bypass remains |

No additional independent defect was counted. The poisoned explicit restart is tracked inside SMC-003 rather than as a fifth defect.

## Cleanup/artifact discipline

No binaries, node_modules, payload caches, target directories, extraction trees, or runtime state were copied. Temporary runtime state was never created because no product process launched. Artifact files are scripts, JSON, text excerpts/logs, and one small source diff only.
