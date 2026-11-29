# fleet47 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 5 residual defects, 1 fleet45 defect fixed, no new independent defects**

## Freshness and runtime serialization

- Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` names candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`, built at `2026-11-29T06:54:46.166035+00:00`.
- Verified before launch (`binary-verification.json`):
  - `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61322320, manifest match.
  - `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59187744, manifest match.
- Runtime checkout/payload anchor `/Users/devin/dsh41-integrated-build` has git head exactly `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`runtime-checkout-head.txt`).
- Desktop Host launch: `2026-11-29T07:00:12Z`; ready `2026-11-29T07:00:15Z`; finished `2026-11-29T07:00:40Z` (`runtime-result.json`).
- Runtime mode: authenticated unary `/api/<endpoint>` plus websocket `/api/remote.mux` carriers used by desktop/web clients. No GPUI window was driven; native GPUI reconnect behavior is exact-source static validation, so there is no screenshot timestamp.
- Lock: `/tmp/dsh47-runtime-lock` was acquired by `lane=sync-session-multiclient-residual pid=37273` at `2026-11-29T07:00:12Z` and released at `2026-11-29T07:00:40Z` with exit 0 (`runtime-lock-status.txt`). Other lanes owned the lock before/after and were not touched.
- Cleanup confirmed: `/tmp/sync-session-multiclient-residual-f47-runtime` is absent and no lane runtime process remains. No binary, payload cache, node_modules, target directory, or extraction tree was copied into artifacts.

## Why fleet45 was not blindly copied

Exact object comparison (`static-results.json`) shows these implicated native client files are byte-identical to fleet45:

- `rust/apps/dsh-gpui/src/remote.rs`
- `rust/crates/api/session-controller/src/units/u003/manager.rs`
- `rust/crates/api/session-controller/src/units/u003/projections.rs`
- `rust/crates/session/session-projection/src/units/u038a/mod.rs`
- `rust/crates/core/session/src/units/u023a/mod.rs`

But `rust/apps/web/src/backend.rs`, `rust/crates/session/session-projection/src/integration.rs`, `rust/crates/boot/app-boot/src/units/u093a/factories.rs`, and `rust/crates/session/session-title/src/units/u037c/mod.rs` changed. The key behavioral central eb495ec3-era change is new `rust/apps/web/src/title_plane.rs`: exact candidate source registers `title` and `titleInput` at `title_plane.rs:493-508`, and `backend.rs:3226-3237` installs that plane. Therefore SMC-007 required runtime revalidation rather than copying fleet45's “unregistered” conclusion.

## Runtime pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | `binary-verification.json`: sha256, size, mtime and manifest commit exact |
| serialized runtime lock | pass | lane owned lock only from 07:00:12 through 07:00:40 (`runtime-lock-status.txt`) |
| two simultaneous `session/control` subscribers | pass | both opening frames `baseline` (`control_baselines.both_baseline=true`) |
| two simultaneous `session/follow` subscribers | pass | both opening frames `snapshot` (`follow_snapshots.both_snapshot=true`) |
| one rename produces exactly one live title event per follow client | **fail** | both clients received duplicate seqs `[0,0]`; `exactly_once_each=false` |
| projection frames identify the prompted session | **fail** | prompt went to `smc-a-1795935615`; both control clients received frames labeled `smc-b-1795935615` for seqs 2,4,5,6,7,9; correct=0 wrong=6 |
| concurrent duplicate prompt requestId admits one logical prompt | pass | one durable `user/message`, id `3d064bca-19f2-4aad-968b-6dc9e8f37ab2`; rpcId appears once in `agent/inbox/spliced` and once in that user message (`runtime-interpretation.json`) |
| unary durable `session/events` paging | pass | returned 11 records; no 404 |
| title projection registration/frame on rename | **pass, contaminated by SMC-002** | both control clients now receive `title` frames, unlike fleet45; however each receives one wrong-B frame and one correct-A frame for the same commit |
| `session/rename` normalizes through owner | **fail** | raw ANSI/newline/bidi input returned unmodified instead of oracle `evil title` |
| native follow reconnect supervision | **fail** | exact static source: one task, carrier loss ends it, stored failure listener never invoked |
| native control reconnect projection clear | **fail** | exact static source: non-reentrant mutex reentry chain remains |

## Confirmed defects

### SMC-001 — `session/follow` duplicates committed events and cannot detect sequence gaps (critical; fleet45 residual; static + runtime)

Oracle: `packages/api/session-controller/src/history/listener.ts:64-78,106-115` advances `nextExpectedSeq`, suppresses covered events, and throws on skipped seqs; `web/controller.ts:47-76` sets the snapshot cursor and consumes one queue.

Candidate Rust exact source:

- `rust/apps/web/src/backend.rs:3591-3611` installs a Session observer forwarding every committed event.
- `rust/crates/core/session/src/units/u023a/mod.rs:759-763` invokes observers synchronously for every committed event.
- `backend.rs:3653-3667` calls `append_many`; `backend.rs:3687-3690` manually rebroadcasts the same input events after the observer-driven commit publication.
- `backend.rs:5063-5075` captures an immutable cursor; `5149-5153` only drops `event.seq <= cursor`, never advances it, and has no skipped-seq error. Broadcast lag errors at `5212-5214`, but sequence gaps arriving through the broadcast are not detected.

Runtime reproduction: opened two `session/follow` clients for A and renamed A once. Both received two identical `session/title` frames with seqs `[0,0]` (`runtime-result.json checks.rename_follow_events`).

### SMC-002 — Projection cell tokens alias across live attachments and Backend facades; rename is dual-driven (critical; fleet45 residual; static + runtime)

Oracle: `packages/api/session-controller/src/control.ts:22-29,55-79` publishes projection changes with the exact Session object/id.

Candidate Rust exact source:

- Live attachments allocate tokens from `SessionProjectionRuntime.next_token`, initialized at 1 (`rust/crates/session/session-projection/src/integration.rs:150-165,240-264`); production retains them through `attach_retained` (`integration.rs:266-279`).
- BrowserBackend independently allocates tokens from its own counter, also initialized at 1 (`rust/apps/web/src/backend.rs:3294-3296,3478-3494`).
- Registry session keys are still `token().to_string()` (`rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1304`).
- Control publication resolves only the backend token map (`backend.rs:3142-3168`), so live tokens are unknown or alias another backend token.
- Rename commits are driven once through the retained live attachment observer and again through `append_events`' cold/backend facade at `backend.rs:3672-3685`.

Runtime reproduction: created sessions A/B, forced backend token allocation for B, opened two control clients, then prompted A. Both control clients received projection frames labeled B at seqs 2,4,5,6,7,9; correct A frames=0, wrong B frames=6. After renaming A, each control client received two seq-0 `title` frames with the same value: first labeled B, then labeled A (`runtime-result.json checks.control_projection_after_rename`).

### SMC-003 — Native GPUI follow has no carrier-loss supervision or failure callback (major; fleet45 residual; static)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:37-105` is a reconnecting logical stream across physical carrier generations; `journal-stream.ts:222-225` exposes restart; the oracle Session wires the failure callback at `client/sessions/session.ts:748-765`.

Candidate Rust exact source:

- `rust/apps/dsh-gpui/src/remote.rs:866-884` spawns exactly one follow task.
- Carrier disconnect returns `gateway/internal` at `remote.rs:853-855`; there is no outer reconnect loop.
- The stored `failed` listener (`remote.rs:676,687-695`) is never invoked after construction.
- The restart-generation poisoning part remains fixed: `remote.rs:896-925` aborts the old task and rotates in a fresh watch channel.
- `remote.rs` is byte-identical to fleet45, so this is a direct residual rather than a copied stale conclusion.

Reproduction: open a native session, drop/restart the Host websocket for `session/follow`, then commit events from web. The follow task ends; no supervisor reopens it or calls the failure listener.

### SMC-004 — Native control reconnect can deadlock while clearing projection stores (critical; fleet45 residual; static)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears/reloads state without holding a non-reentrant lock across user callbacks.

Candidate Rust exact source:

- Reconnect generations exist (`rust/apps/dsh-gpui/src/remote.rs:1780-1793`) and call `sessions.handle_connected()` before baseline (`remote.rs:1897-1900`).
- `ClientSessions.handle_connected` holds the manager `std::sync::Mutex` guard while calling `store.clear()` (`rust/crates/api/session-controller/src/units/u003/manager.rs:898-926`, especially 900-904).
- Every manager-created store has an any-listener that synchronously calls `manager.lock()` (`manager.rs:398-438`, especially 406-428).
- `ProjectionValueStore.clear` synchronously invokes listeners (`u003/projections.rs:235-259`).
- The manager state lock is a plain non-reentrant `std::sync::Mutex` (`manager.rs:136-147`).
- All three implicated files are byte-identical to fleet45.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop run. `handle_connected` -> `clear` -> listener -> `manager.lock` deadlocks before the new baseline.

### SMC-008 — `session/rename` bypasses the session-title service owner (major; fleet45 residual; static + runtime)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle.rename`. The service normalizes with a byte budget, rejects invisible titles with `session/title-invalid`, supersedes automatic generation, verifies exact live-session ownership, and appends through `Session.append` (`packages/session/session-title/src/index.ts:409-429`; `normalize.ts:21-31,53-61`).

Candidate Rust exact source:

- Dispatcher binds `session/rename` directly to the backend method (`rust/apps/web/src/backend.rs:5683-5690`).
- `backend.rs:4754-4771` merely checks `.trim().is_empty()`, constructs a raw `session/title` payload using the unmodified request string, and directly calls `append_events`; it never uses the session-title service.
- An oracle-shaped controller method exists at `rust/crates/api/session-controller/src/units/u002/commands.rs:416-435`, and `rust/apps/web/src/title_plane.rs:559-595` now implements its service facade, but the shipped Host endpoint does not use either path.

Runtime evidence: input `ESC[31m + "  evil\n\t" + U+202E + "title"` returned and committed exactly raw. Oracle normalization is `evil title`; `returned_raw_input=true`, `returned_oracle_normalized=false` (`runtime-result.json checks.rename_malformed`).

## fleet45 overlap verdicts

| fleet45 defect | verdict at a70f872 | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **residual, runtime-confirmed** | duplicate seq `[0,0]` persisted |
| SMC-002 projection token aliasing / wrong ownership | **residual, runtime-confirmed** | prompt A still labeled B; rename now exposes one wrong-B plus one correct-A title frame |
| SMC-003 native follow reconnect/restart poisoned | **residual** | restart generation rotation remains fixed; carrier-loss supervision/failure callback remains absent |
| SMC-004 native control reconnect deadlock | **residual, static-confirmed** | same non-reentrant mutex reentry path remains; implicated files byte-identical |
| SMC-005 fragmented `$events` ownership/no session repair | **fixed for session synchronization scope** | `$events` and `session/control` share the mux generation; `handle_connected` precedes baseline (`remote.rs:1871-1900,1938-1951`) |
| SMC-006 unary `session/events` missing | **fixed, runtime-confirmed** | runtime returned 11 records |
| SMC-007 title projections unregistered | **fixed in measured desktop/web Host plane** | `title_plane.rs:493-508` registers `title`/`titleInput`; runtime produced title projection frames. Title synchronization remains wrong through residual SMC-002. |
| SMC-008 rename bypasses owner | **residual, runtime-confirmed** | raw control/invisible text accepted |

No new independent defects were identified in this lane. The duplicate/mislabeled title projection frame is treated as SMC-002 evidence rather than a new defect because it is the direct product of independent facade identities and token aliasing.

## Artifact index

- `result.json` — machine-readable verdict, defects, overlap classifications, pass/fail matrix.
- `runtime-result.json` — full unary/websocket evidence frames.
- `runtime-interpretation.json` — duplicate-prompt interpretation and key counts.
- `static-results.json` — mechanical exact-candidate facts, blob comparisons, line anchors.
- `candidate-static-excerpts.txt` — exact `git show a70f872:path` excerpts.
- `oracle-excerpts.txt` — oracle comparison excerpts from `4b399c39`.
- `binary-verification.json`, `binary-sha256.txt`, `binary-stat.txt`, `build-manifest.json` — freshness proof.
- `runtime_validate.py`, `run_runtime_locked.py`, `interpret_runtime.py`, `commands.txt`, `runtime-lock-status.txt` — exact runtime procedure and serialization evidence.
- `desktop-host.stderr.log` — host boot/runtime log.
