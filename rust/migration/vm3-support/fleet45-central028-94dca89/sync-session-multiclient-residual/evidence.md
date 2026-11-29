# fleet45 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 6 residual defects, no new defects**

## Freshness and runtime serialization

- Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` names candidate `94dca89161d346718661593dcac0d0b06be36273`, built at `2026-11-29T06:01:22.763363+00:00`.
- Verified before launch (`binary-verification.json`):
  - `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59586688, manifest match.
  - `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58362464, manifest match.
- Runtime checkout/payload anchor `/Users/devin/dsh41-integrated-build` has git head exactly `94dca89161d346718661593dcac0d0b06be36273` (`runtime-checkout-head.txt`).
- Desktop Host launch: `2026-11-29T06:10:02Z`; ready `2026-11-29T06:10:05Z`; finished `2026-11-29T06:10:30Z` (`runtime-result.json`).
- Runtime mode: authenticated unary `/api/<endpoint>` plus websocket `/api/remote.mux` carriers used by desktop/web clients. No GPUI window was driven; native GPUI reconnect behavior is exact-source static validation, so there is no screenshot timestamp.
- Lock: `/tmp/dsh45-runtime-lock` was owned by `lane=sync-session-multiclient-residual pid=4795` at launch. The next lane acquired it at `2026-11-29T06:11:03Z`, after this probe finished. See `runtime-lock-status.txt` for the complete reconstruction and contention history.
- Cleanup confirmed: no lane runtime process remains and `/tmp/sync-session-multiclient-residual-runtime` is absent. No binary, payload cache, node_modules, target directory, or extraction tree was copied into artifacts.

## Why fleet44 was not blindly copied

Mechanical exact-commit comparison (`static-results.json`) shows the fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` have byte-identical blobs for every Host/client file implicated in fleet44 SMC-001/002/003/004/008:

- `rust/apps/web/src/backend.rs`
- `rust/apps/dsh-gpui/src/remote.rs`
- `rust/crates/api/session-controller/src/units/u003/manager.rs`
- `rust/crates/api/session-controller/src/units/u003/projections.rs`
- `rust/crates/session/session-projection/src/integration.rs`
- `rust/crates/session/session-projection/src/units/u038a/mod.rs`
- `rust/crates/core/session/src/units/u023a/mod.rs`

Central028 did add `rust/crates/client/ui-workspace/src/units/u163a/title_projection.rs` and changed `controller.rs`; these were inspected rather than assumed irrelevant. Exact `git grep` at the candidate shows `session_title_projection_definitions` has zero non-test/non-definition uses, so the new units are not registered and do not fix SMC-007.

## Runtime pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | `binary-verification.json`: sha256, size, mtime and manifest commit exact |
| serialized runtime lock | pass | lane owned lock at 06:10:02 launch; next owner only at 06:11:03 (`runtime-lock-status.txt`) |
| two simultaneous `session/control` subscribers | pass | both opening frames `baseline` (`control_baselines.both_baseline=true`) |
| two simultaneous `session/follow` subscribers | pass | both opening frames `snapshot` (`follow_snapshots.both_snapshot=true`) |
| one rename produces exactly one live title event per follow client | **fail** | both clients received duplicate seqs `[0,0]`; `exactly_once_each=false` |
| projection frames identify the prompted session | **fail** | prompt went to `smc-a-1795932605`; both control clients received frames labeled `smc-b-1795932605` for seqs 2,4,5,6,7,9; correct=0 wrong=6 |
| concurrent duplicate prompt requestId admits one logical prompt | pass | one durable `user/message`, id `0cf36be0-6514-4fb2-b53e-7c1323af22a9`; rpcId appears once in `agent/inbox/spliced` and once in that user message (`runtime-interpretation.json`) |
| unary durable `session/events` paging | pass | HTTP/Remote call returned 11 records; no 404 |
| title projection frame on rename | **fail** | `control_projection_after_rename.client1=[]`, `client2=[]` |
| `session/rename` normalizes through owner | **fail** | raw ANSI/newline/bidi input returned unmodified instead of oracle `evil title` |
| native follow reconnect supervision | **fail** | exact static source: one task, carrier loss ends it, stored failure listener never invoked |
| native control reconnect projection clear | **fail** | exact static source: non-reentrant mutex reentry chain remains |

## Confirmed defects

### SMC-001 — `session/follow` duplicates committed events and cannot detect sequence gaps (critical; fleet44 residual; static + runtime)

Oracle: `packages/api/session-controller/src/history/listener.ts:64-78,106-115` advances `nextExpectedSeq`, suppresses covered events, and throws on skipped seqs; `web/controller.ts:47-76` sets the snapshot cursor and consumes one queue.

Candidate Rust exact source:

- `rust/apps/web/src/backend.rs:3426-3441` installs a Session observer forwarding every committed event.
- `rust/crates/core/session/src/units/u023a/mod.rs:759-763` invokes observers synchronously for every committed event.
- `backend.rs:3484` installs forwarding before `append_many` at `3496-3498`; `backend.rs:3518-3522` manually rebroadcasts the same input events.
- `backend.rs:4876-4879` captures an immutable cursor; `4956-4960` only drops `event.seq <= cursor`, never advances it, and has no skipped-seq error.

Runtime reproduction: opened two `session/follow` clients for A and renamed A once. Both received two identical `session/title` frames with seqs `[0,0]` (`runtime-result.json checks.rename_follow_events`).

### SMC-002 — Projection cell tokens alias across live attachments and Backend facades (critical; fleet44 residual; static + runtime)

Oracle: `packages/api/session-controller/src/control.ts:22-29,55-79` publishes projection changes with the exact Session object/id.

Candidate Rust exact source:

- Live attachments allocate tokens from `SessionProjectionRuntime.next_token`, initialized at 1 (`rust/crates/session/session-projection/src/integration.rs:146-165,235-253`); production retains them through `attach_retained` (`integration.rs:261-274`, `rust/crates/session/session-persistence/src/runtime.rs:372-389,404-413`).
- BrowserBackend independently allocates tokens from its own counter, also initialized at 1 (`rust/apps/web/src/backend.rs:3173-3175,3309-3324`).
- Registry session keys are still `token().to_string()` (`rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1304`).
- Control publication resolves only the backend token map (`backend.rs:3040-3066`), so live tokens are unknown or alias another backend token.

Runtime reproduction: created sessions A/B, forced backend token allocation for B, opened two control clients, then prompted A. Both control clients received projection frames labeled B at seqs 2,4,5,6,7,9; correct A frames=0, wrong B frames=6 (`runtime-interpretation.json`).

### SMC-003 — Native GPUI follow has no carrier-loss supervision or failure callback (major; fleet44 residual; static)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:37-105` is a reconnecting logical stream across physical carrier generations; `journal-stream.ts:222-225` exposes restart; the oracle Session wires the failure callback at `client/sessions/session.ts:748-765`.

Candidate Rust exact source:

- `rust/apps/dsh-gpui/src/remote.rs:866-884` spawns exactly one follow task.
- Carrier disconnect returns `gateway/internal` at `remote.rs:853-855`; there is no outer reconnect loop.
- The stored `failed` listener (`remote.rs:676,687-695`) is never invoked after construction.
- The fleet40 restart-generation poisoning part remains fixed: `remote.rs:896-925` aborts the old task and rotates in a fresh watch channel.

Reproduction: open a native session, drop/restart the Host websocket for `session/follow`, then commit events from web. The follow task ends; no supervisor reopens it or calls the failure listener.

### SMC-004 — Native control reconnect can deadlock while clearing projection stores (critical; fleet44 residual; static)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears/reloads state without holding a non-reentrant lock across user callbacks.

Candidate Rust exact source:

- Reconnect generations exist (`rust/apps/dsh-gpui/src/remote.rs:1783-1793`) and call `sessions.handle_connected()` before baseline (`remote.rs:1897-1900`).
- `ClientSessions.handle_connected` holds the manager `std::sync::Mutex` guard while calling `store.clear()` (`rust/crates/api/session-controller/src/units/u003/manager.rs:898-926`, especially 900-904).
- Every manager-created store has an any-listener that synchronously calls `manager.lock()` (`manager.rs:398-437`, especially 406-428).
- `ProjectionValueStore.clear` synchronously invokes listeners (`u003/projections.rs:235-258`).
- The manager state lock is a plain non-reentrant `std::sync::Mutex` (`manager.rs:136-147`).

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop run. `handle_connected` -> `clear` -> listener -> `manager.lock` deadlocks before the new baseline.

### SMC-007 — Shipped projection registry omits title/titleInput (major; fleet44 residual; static + runtime)

Oracle: `packages/session/session-title/src/index.ts:266-279` defines the client-visible wire projection key `title`; `index.ts:369-380` registers `title` and `titleInput`. Oracle list rows read `title` (`packages/api/session-controller/src/client/sessions/manager.ts:753-766`).

Candidate Rust exact source:

- Host registration is only `register_ready_units` plus continuation (`rust/apps/web/src/backend.rs:3033-3039`); ready units end at todos, turnOutline, sessionStats, timeline, token measurement/usage/pressure/breakdown, and sessionListMetadata (`rust/crates/session/session-projection/src/integration.rs:203-224`).
- App boot does the same (`rust/crates/boot/app-boot/src/units/u093a/factories.rs:1008-1016`).
- Central028 added exact-looking fold units at `rust/crates/client/ui-workspace/src/units/u163a/title_projection.rs:47-109`, and `controller.rs:105-111` reads a projected fallback, but exact `git grep` finds no non-test use/registration of `session_title_projection_definitions`.
- The session-title service itself still documents the missing integration: `rust/crates/session/session-title/src/units/u037c/mod.rs:745-754` says the integration layer maintains `titleInput`; until then the service scans events.

Runtime evidence: after rename committed `session/title` seq 0, neither control client received any projection frame (`control_projection_after_rename.client1=[]`, `client2=[]`). Because the rename path drives a mapped backend facade, a registered title fold should have emitted a frame even before considering SMC-002.

### SMC-008 — `session/rename` bypasses the session-title service owner (major; fleet44 residual; static + runtime)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle.rename`. The service normalizes with a byte budget, rejects invisible titles with `session/title-invalid`, supersedes automatic generation, verifies exact live-session ownership, and appends through `Session.append` (`packages/session/session-title/src/index.ts:410-429`; `normalize.ts:21-31,53-61`).

Candidate Rust exact source:

- Dispatcher binds `session/rename` directly to the backend method (`rust/apps/web/src/backend.rs:5429-5437`).
- `backend.rs:4561-4578` merely checks `.trim().is_empty()`, constructs a raw `session/title` payload using the unmodified request string, and directly calls `append_events`; it never uses the session-title service.
- An oracle-shaped controller method exists at `rust/crates/api/session-controller/src/units/u002/commands.rs:416-435`, but the shipped Host endpoint does not use it.

Runtime evidence: input `ESC[31m + "  evil\n\t" + U+202E + "title"` returned and committed exactly raw. Oracle normalization is `evil title`; `returned_raw_input=true`, `returned_oracle_normalized=false` (`runtime-result.json checks.rename_malformed`).

## fleet44 overlap verdicts

| fleet44 defect | verdict at 94dca89 | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **residual, runtime-confirmed** | duplicate seq `[0,0]` persisted |
| SMC-002 projection token aliasing / wrong ownership | **residual, runtime-confirmed** | session A prompt produced session B labels |
| SMC-003 native follow reconnect/restart poisoned | **residual** | restart generation rotation remains fixed; carrier-loss supervision/failure callback remains absent |
| SMC-004 native control reconnect deadlock | **residual, static-confirmed** | same non-reentrant mutex reentry path remains |
| SMC-005 fragmented `$events` ownership/no session repair | **fixed for session synchronization scope** | `$events` and `session/control` share the mux generation; `handle_connected` precedes baseline (`remote.rs:1871-1900,1938-1951`) |
| SMC-006 unary `session/events` missing | **fixed, runtime-confirmed** | dynamic dispatcher inventory exposes it; runtime returned 11 records |
| SMC-007 title projections unregistered | **residual, runtime-confirmed** | central028 added fold units but never registers them |
| SMC-008 rename bypasses owner | **residual, runtime-confirmed** | raw control/invisible text accepted |

No new defects were identified in this lane.

## Artifact index

- `result.json` — machine-readable verdict, defects, overlap classifications, pass/fail matrix.
- `runtime-result.json` — full unary/websocket evidence frames.
- `runtime-interpretation.json` — corrected duplicate-prompt interpretation and key counts.
- `static-results.json` — mechanical exact-candidate facts, blob comparisons, line anchors.
- `candidate-static-excerpts.txt` — exact `git show 94dca89:path` excerpts.
- `oracle-excerpts.txt` — oracle comparison excerpts.
- `binary-verification.json`, `binary-sha256.txt`, `binary-stat.txt`, `build-manifest.json` — freshness proof.
- `runtime_validate.py`, `run-runtime-with-lock.sh`, `run_runtime_locked.py`, `interpret_runtime.py`, `commands.txt`, `runtime-lock-status.txt` — exact runtime procedure and serialization evidence.
- `desktop-host.stderr.log` — host boot/runtime log.
