# fleet52 sync-session-multiclient-residual evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 4 residual/changed defects**.

This lane did not copy fleet45 conclusions. All candidate file evidence was extracted with `git show c9ff5b7565c004d124b2c523119c712b01256938:path` from the exact read-only central checkout (`candidate-static-excerpts.txt`), then compared mechanically with the TypeScript oracle (`oracle-excerpts.txt`). Runtime evidence is a fresh authenticated Host probe at the exact manifest binary.

## Runtime freshness, serialization, and cleanup

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built `2026-11-29T09:59:45.796335+00:00`.
- Verified at `2026-11-29T10:00:58.244635+00:00` (`binary-verification.json`):
  - `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58411904, manifest match.
  - `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59335840, manifest match.
- Runtime source worktree `/Users/devin/dsh-central-baea` head is exactly the candidate (`runtime-checkout-head.txt`).
- Runtime lock: `/tmp/dsh52-runtime-lock` acquired by this lane, pid 20994, at `2026-11-29T10:03:52Z`; released at `2026-11-29T10:04:17Z` (`runtime-lock-status.txt`).
- Host launch `2026-11-29T10:03:52Z`; ready `2026-11-29T10:03:53Z`; finished `2026-11-29T10:04:17Z` (`runtime-result.json`).
- Mode: authenticated unary `/api/<endpoint>` plus websocket `/api/remote.mux` carriers used by desktop/web clients. No GPUI window was driven; native desktop reconnect behavior is exact-source static validation, so screenshot time is intentionally empty.
- Cleanup: `/tmp/sync-session-multiclient-residual-runtime` is absent. A later restart-specific probe was stopped before it acquired the runtime lock or launched any process; `/tmp/sync-session-multiclient-residual-f52-runtime` was never created (`restart-probe-note.txt`). No lane runtime process remains. No binary, payload cache, node_modules, target directory, or extraction tree was copied into artifacts.

## Runtime pass/fail matrix

| Probe | Result | Evidence |
|---|---|---|
| binary freshness / exact candidate | pass | `binary-verification.json`: sha256, size, mtime and manifest commit exact |
| serialized runtime lock | pass | lane owned lock 10:03:52-10:04:17 (`runtime-lock-status.txt`) |
| two simultaneous `session/control` subscribers | pass | both opening frames `baseline` |
| two simultaneous `session/follow` subscribers | pass | both opening frames `snapshot` |
| one rename produces exactly one live title event per follow client | **pass** | both clients received exactly one seq-0 `session/title`; `exactly_once_each=true` |
| projection frames identify the prompted session | **pass for ordinary same-process control labels** | prompt to A produced 6 correct-A and 0 wrong-B frames; rename produced one correct-A frame |
| cold/live projection ownership remains disjoint after restart | **fail** | exact static source: independent cold and live allocators both start at numeric token 1; registry cells key only by decimal token |
| concurrent duplicate prompt requestId admits one logical prompt | pass | one durable `user/message` id; rpcId appears once in `agent/inbox/spliced` and once in that user message (`runtime-interpretation.json`) |
| unary durable `session/events` paging | pass | 11 records; no 404 |
| title projection frame on rename | **pass** | both control clients received `{key:"title", val:"sync probe title"}` for session A |
| `session/rename` normalization | **pass** | ANSI/newline/bidi input returned oracle-normalized `evil title` |
| `session/rename` owner supersession | **fail** | exact static source: endpoint still bypasses composed `SessionTitleService.rename`/`supersede` |
| native follow reconnect supervision and restart | **fail** | exact static source: no supervisor/failure callback; restart uses already-stopped channel |
| native control reconnect projection clear | **fail** | exact static source: non-reentrant mutex reentry chain remains |

## Fixed or passing fleet45 overlap

### SMC-001 — duplicate/gap-blind follow events: **fixed**

fleet45 runtime produced duplicate seq `[0,0]` on both follow clients. At c9ff5b75, one rename produced exactly one seq-0 event on each of two simultaneous follow clients.

Exact source changed materially:

- `rust/apps/web/src/backend.rs:2861-2875` installs one object-id-guarded live observer.
- `backend.rs:3146-3151` explicitly says observers are the single publication path and forbids echoing provisional caller inputs.
- `rust/crates/core/session/src/units/u023a/mod.rs:743-766` assigns committed seqs and publishes committed envelopes in order.
- `backend.rs:4647-4650` fails the follow stream with `gateway/internal` when the ordered broadcast receiver lags.

The oracle queue shape (`packages/api/session-controller/src/history/listener.ts:64-120`) is not copied literally, but the candidate mechanically closes the user-visible hole: one ordered committed publication path plus explicit transport-lag failure. No duplicate or skipped event was observed.

### SMC-002 — ordinary same-process control labels: **partially fixed, but ownership remains residual**

fleet45 prompt events for session A were labeled session B. At c9ff5b75 runtime, prompting A produced 6 correct-A and 0 wrong-B control projection frames; rename produced correct-A frames on both clients. That visible same-process label defect is fixed.

The underlying ownership defect is not fixed: backend cold facades and live attachments still allocate tokens in independent numeric spaces that both start at 1, while the registry keys cells only by `token().to_string()`. See SMC-002 under Confirmed defects.

### SMC-005 — fragmented control/event generation: remains fixed

Native control is explicitly reconnect-generational at `rust/apps/dsh-gpui/src/remote.rs:1678-1805`; `sessions.handle_connected()` runs before baseline at `remote.rs:1733-1736`. This overlap remains fixed, subject to the separate SMC-004 deadlock below.

### SMC-006 — unary `session/events` missing: remains fixed

Runtime `session/events` returned 11 durable records with no 404.

### SMC-007 — title projections unregistered: **fixed**

fleet45 found title fold units but no registration. At c9ff5b75:

- `rust/apps/web/src/backend.rs:2534-2538` installs the title plane.
- `rust/apps/web/src/title_plane.rs:503-508` registers both `title` and host-only `titleInput`.
- `rust/apps/web/src/title_plane.rs:105-160` contains oracle-shaped fold definitions.
- Runtime both control clients received a `title` projection frame for the renamed session.

The central ready-unit list also includes a compatible `title` unit (`rust/crates/session/session-projection/src/integration.rs:63-89,230-247`); registry sharing accepts identical key/version/summary declarations. This is redundant ownership but did not prevent correct runtime publication and is not counted as a separate user-visible defect in this lane.

### Concurrent duplicate prompt requestId: pass

Two concurrent duplicate-requestId calls both returned `accepted: true`, but the durable log contains one logical user message id. The request id appears once in `agent/inbox/spliced` and once in the resulting `user/message`, which is expected ownership evidence rather than duplicate prompt admission (`runtime-interpretation.json`).

## Confirmed defects

### SMC-002 — cold backend projection tokens alias live attachment tokens (critical; fleet45 residual-changed; static)

Oracle: `packages/api/session-controller/src/control.ts:22-29,55-79` publishes and baselines projection state with the exact Session object/id. Object identity cannot alias across sessions.

Candidate exact source:

- `rust/crates/session/session-projection/src/integration.rs:181` initializes the live attachment allocator at 1; `integration.rs:260` fetch-adds it.
- `rust/apps/web/src/backend.rs:2596` initializes the independent backend cold-facade allocator at 1; `backend.rs:2713` fetch-adds it.
- `rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1320` converts the facade token with `token().to_string()` and uses that decimal string as the only registry session key.
- `backend.rs:2705-2722` makes backend tokens stable only within the backend map; it does not reserve a disjoint range or namespace from live attachment tokens.
- `rust/crates/session/session-persistence/src/runtime.rs:593-619` resumes/materializes a session and calls `attach_projections`; `runtime.rs:404-412` invokes `projections.attach_retained`, so activation/rename after restart really does allocate a live token.
- `backend.rs:2459-2478` prefers live reverse lookup for control labels, which explains the ordinary same-process runtime fix, but reverse lookup does not disjoint the shared watermark cells.

Reproduction: create sessions A and B. Restart the Host against the same persistence root. Activate/rename A; resume materializes A and `attach_projections` gives it the first live projection token. Then read `session/projections` for non-activated B so it receives the first cold backend token. Both facades key the registry as decimal token 1, so B reads/shares A projection state (title, working directory, turn outline, token/model/session metadata). A restart-specific runtime probe was prepared but not launched because the fleet runtime lock remained owned by other lanes; it was stopped before lock acquisition (`restart-probe-note.txt`). The collision is mechanically certain from the exact candidate ownership/keying chain above.

### SMC-003 — native follow lacks reconnect supervision/failure notification; explicit restart is poisoned again (major; fleet45 residual and changed; static)

Oracle: `packages/api/gateway/src/client/remote-stream.ts:37-125` owns a reconnecting logical stream across physical carrier generations.

Candidate exact source:

- `rust/apps/dsh-gpui/src/remote.rs:870-889` `open` spawns exactly one follow task.
- `remote.rs:857-861` turns carrier disconnect into the terminal task error.
- The stored failure listener (`remote.rs:687,698,705`) is never invoked after construction; see `exact-grep-evidence.txt`.
- `remote.rs:900-928` `restart` now sends `true` on the immutable shared stop channel, never aborts/takes the old task, creates a fresh watch channel but discards it, and passes `self.stop.subscribe()` to the replacement. The replacement still observes `stop=true` and cannot consume its opening snapshot.

fleet45 had found the restart-generation poisoning portion fixed: 94dca89 aborted the old task and rotated in a fresh watch channel. That portion regressed at c9ff5b75 while the original missing carrier-loss supervision remains residual.

Reproduction: open a native desktop session follow, drop/restart the Host websocket, then commit events from web. The task ends without supervisor or failure callback. If the object layer invokes the exposed restart, the replacement generation is started with an already-true stop token.

### SMC-004 — native control reconnect can deadlock while clearing projection stores (critical; fleet45 residual; static)

Oracle: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` clears and reloads state without holding a non-reentrant lock across listeners.

Candidate exact chain:

1. `rust/crates/api/session-controller/src/units/u003/manager.rs:880-906` `handle_connected` holds the state `MutexGuard` while calling `store.clear()` at line 884.
2. `rust/crates/api/session-controller/src/units/u003/projections.rs:222-243` `clear` synchronously invokes listeners.
3. `manager.rs:396-417` the projection-store any-listener calls `manager.mark_dirty()`.
4. `manager.rs:150-162` `mark_dirty` synchronously invokes manager listeners.
5. `rust/crates/api/session-controller/src/units/u003/service.rs:310-315` `ClientSessions::new` always subscribes `project_list` as a manager listener.
6. `service.rs:768-770` `project_list` calls `manager.list_snapshot()`.
7. `manager.rs:717-731` rebuilds through `build_list_snapshot`, which reenters the same non-reentrant state mutex at `manager.rs:909-910`.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let the reconnect generation run. The first store clear publishes synchronously; the shipped `ClientSessions` listener chain attempts manager-state reentry before the new baseline, deadlocking the control task.

### SMC-008 — `session/rename` still bypasses the session-title owner (major; fleet45 residual but partially fixed; static + runtime)

Oracle: `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`. The service (`packages/session/session-title/src/index.ts:410-429`) verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner. Normalization is `packages/session/session-title/src/normalize.ts:21-61`.

What is fixed: runtime malformed input `ESC[31m + "  evil\n\t" + U+202E + "title"` returned `evil title`, exactly the oracle-normalized value; `returned_raw_input=false`, `returned_oracle_normalized=true`.

What remains residual:

- `rust/apps/web/src/backend.rs:5355-5366` binds shipped `session/rename` directly to `backend.session_rename`.
- `backend.rs:4253-4282` normalizes and directly calls `append_events`; it never uses the composed service facade.
- The correct owner path exists but is not wired to the endpoint: `rust/apps/web/src/title_plane.rs:560-596` implements `ServiceTitleFacade` through `SessionTitleService.rename`; `rust/crates/api/session-controller/src/units/u002/commands.rs:396-414` delegates through `titles.rename`.
- `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458` service rename calls `supersede`; `mod.rs:583-600` aborts active provider work. The direct Host path performs neither.

Reproduction: start automatic provider title generation for a first prompt, then rename the session while generation is in flight. The direct endpoint does not increment the revision or abort the provider signal, so the active provider revision can remain current and append a generated title after the user-pinned rename. This is an ownership violation even though text normalization now matches the oracle.

## fleet45 overlap verdicts

| fleet45 defect | verdict at c9ff5b75 | Notes |
|---|---|---|
| SMC-001 duplicate/gap-blind follow events | **fixed, runtime-confirmed** | exactly one seq-0 rename event per client |
| SMC-002 projection token aliasing / wrong ownership | **residual-changed** | ordinary same-process labels fixed runtime-confirmed; independent cold/live numeric token spaces still alias after restart |
| SMC-003 native follow reconnect/restart | **residual and changed** | supervision/failure callback still absent; restart poisoning regressed |
| SMC-004 native control reconnect deadlock | **residual, static-confirmed** | shipped listener chain still reenters the same mutex |
| SMC-005 fragmented control/event generation | **fixed** | reconnect generations and pre-baseline realignment remain |
| SMC-006 unary `session/events` missing | **fixed, runtime-confirmed** | 11 durable records returned |
| SMC-007 title projections unregistered | **fixed, runtime-confirmed** | title plane registers title/titleInput; runtime title frame received |
| SMC-008 rename bypasses owner | **residual but partially fixed** | normalization fixed; service ownership/supersession bypass remains |

No independent new defect outside these overlap surfaces was identified. The restart poisoning is classified inside SMC-003 because it is the same native follow ownership surface, but it is a regression relative to fleet45. SMC-002 remains the same underlying projection-ownership defect even though its same-process label symptom changed.

## Artifact index

- `result.json` — machine-readable verdict, defects, overlap classifications, pass/fail matrix.
- `runtime-result.json` — full unary/websocket evidence frames.
- `runtime-interpretation.json` — corrected duplicate-prompt interpretation and key counts.
- `static-results.json` — mechanical exact-candidate facts, blob comparisons, line anchors.
- `candidate-static-excerpts.txt` — exact `git show c9ff5b75:path` line-numbered excerpts.
- `oracle-excerpts.txt` — oracle comparison excerpts.
- `exact-grep-evidence.txt` — exact candidate grep evidence for failure callback, title registration, and rename wiring.
- `binary-verification.json`, `binary-sha256.txt`, `binary-stat.txt`, `build-manifest.json` — freshness proof.
- `runtime_validate.py`, `run-runtime-with-lock.sh`, `interpret_runtime.py`, `build_static_evidence.py`, `commands.txt`, `runtime-lock-status.txt` — exact procedure and serialization evidence.
- `desktop-host.stderr.log` — host boot/runtime log.
- `restart-probe-note.txt` — explanation of the prepared-but-unlaunched restart probe and why SMC-002 is static-mechanically classified rather than copied from fleet51.
