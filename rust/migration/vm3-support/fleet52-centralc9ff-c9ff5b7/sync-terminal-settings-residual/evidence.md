# fleet52 sync-terminal-settings-residual evidence

- Lane: `sync-terminal-settings-residual`
- Candidate/central commit: `c9ff5b7565c004d124b2c523119c712b01256938`
- Validated at: `2026-11-29T10:10:24.615466Z` (result.json write time)
- Rust oracle repo: `/Users/devin/repos/deepseek-harness-gpui`, exact object reads only (`git show c9ff5b75...:path`); parent checkout was not switched.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Verdict: **fail**, 8 residual/regressed defects. No new positive runtime verdict is claimed.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` is exact for candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`, `build_exit=0`.

Before any launch decision, both binary hashes and sizes were recomputed and matched the manifest:

- `dsh`: sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58411904
- `dsh-gpui`: sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59335840

Mtime verification is caveated: the filesystem mtimes are `2026-11-29T09:59:05.929641Z` (`dsh`) and `2026-11-29T09:58:59.282871Z` (`dsh-gpui`), respectively 39.6 and 46.4 seconds earlier than the manifest's recorded mtimes. Because runtime evidence was unnecessary for the decisive static failures—and because the serialized lock was unavailable—no binary was launched despite the exact hash/size match.

No binary was launched. `/tmp/dsh52-runtime-lock` was owned by other fleet52 lanes at every acquisition observation:

- `2026-11-29T10:03:52Z`: `sync-session-multiclient-residual`
- `2026-11-29T10:06:24Z`: `stop-click-cancel-residual` (owner/pid concurrently rewritten)
- `2026-11-29T10:07:54Z`: `memory-base-light`, pid 61369
- `2026-11-29T10:09:18Z`: still `memory-base-light`, pid 61369

The lock was never stolen. Because exact-source oracle mismatches are decisive, the lane is statically failed without using stale or contended runtime evidence. `binary_built_at` in the structured result is therefore empty by the lane instructions for static-only/blocked evidence.

## Mechanical drift revalidation

This lane did not blindly copy fleet45/fleet51 conclusions. `source-object-hashes.json` compares exact git object IDs:

- All lane-critical GPUI, session-controller, terminal-controller, and ui-model-selection files are byte-identical between fleet51 `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and candidate `c9ff5b7565c004d124b2c523119c712b01256938`.
- `rust/apps/web/src/backend.rs` changed, but `logs/diff-43a8-to-c9ff-backend-hunks.txt` shows hunks only around session-status/feedback imports/state/dispatcher/tests. They do not overlap `terminal_attach_stream` (`backend.rs:3390-3446` at c9ff).
- The exact c9ff line ranges were re-read and are saved under `excerpts/`; oracle excerpts are saved beside them.

## Positive static checks (caveated: no runtime exercise)

1. **Ordinary settings invalidation pass-static-caveated.** `main.rs:3520-3657` runs a reconnecting `$events` listener; `main.rs:3598-3600` recognizes `settings/document-updated`; `main.rs:7423-7438` reruns `settings/describe` on ready/invalidation. This is still caveated by STS-004 because these owner streams do not implement forwarded waterfall semantics.
2. **Terminal physical carrier reconnect pass-static-caveated.** `u004c/model.rs:372-475` supervises replacement attachment generations, `u004c/reconnect.rs:8-21` paces carrier replacement, and `remote.rs:1077-1126` classifies websocket loss as `gateway/carrier-lost`. Dispose/drop residuals remain STS-006/STS-007.
3. **STS-005 fixed-remains-fixed.** `u004c/model.rs:692-725` now takes `close_lock`, detaches, then joins `operation_lock` at lines 706-710 before `remote.close`, matching the oracle `await this.creation` ordering at `packages/api/terminal-controller/src/client/model.ts:313-315`.

## Defect matrix

| ID | Classification at c9ff | Severity | Result |
|---|---|---:|---|
| STS-001 | residual | critical | session/follow has no automatic reconnect/failure publication; stale open sessions |
| STS-002R | regressed after fleet45, residual | critical | restart repair generation subscribes to an already-true stop channel |
| STS-003 | residual-changed | critical | no durable continuity/revision/bounded repair; older buffering still discarded |
| STS-004 | residual | critical | `$events` waterfall/cancel/result behavior absent in GPUI owner streams |
| STS-005 | fixed-remains-fixed | — | close/create ordering fixed |
| STS-006 | residual | high | terminal dispose/detach is not quiescent |
| STS-007 | residual | medium | attachment Drop clears controller without state broadcast |
| STS-101 | residual-changed | medium | model catalog invalidation/reconnect generation remains unfenced and incomplete |
| STS-102 | residual | high | `reasoningEffort:null` sent instead of omitted |

The machine-readable form is in `pass-fail-matrix.json` and `result.json`.

## Key defect evidence

### STS-001 — session/follow stale-client reconnect (critical, residual)

Exact Rust evidence:

- `rust/apps/dsh-gpui/src/remote.rs:681-705` stores `failed: StreamFailureListener`.
- `remote.rs:749-865` opens one websocket and exits when the carrier ends/disconnects.
- Exact negative grep finds no `(self.failed)` invocation or clone/invocation in `remote.rs`.
- `remote.rs:929-935` aborts the task without awaiting quiescence.
- `remote.rs:1678-1800` reconnects only `session/control`; `manager.rs:880-907` refreshes list/projection state but does not resynchronize open per-session event streams.

Oracle contrast: `packages/api/gateway/src/client/remote-stream.ts:34-160` owns reopening physical generations, while `journal-stream.ts:231-240` awaits disposal and `journal-stream.ts:264-266` publishes terminal failure.

### STS-002R — restart repair regression (critical, regressed after fleet45)

`remote.rs:900-918` sends `true` into the original stop watch, creates a fresh channel only to discard it, and then passes `self.stop.subscribe()`—already true—to the replacement. `remote.rs:790-799` checks that flag before parsing the first message. `session.rs:1308-1315` depends on `stream.restart()` for assistant Rebaseline. Therefore restart repair cannot install a replacement snapshot.

### STS-003 — journal/assistant transport continuity (critical, residual-changed)

- `remote.rs:803-835` appends decoded follow frames directly.
- `wire.rs:923-938` permits `assistant_stream` to be absent even though the request opts in.
- `assistant_stream.rs:143-200` ignores decoded `revision` fields through `..` patterns; exact grep finds no `assistantRevision`/skipped-revision validation.
- `remote.rs:894-898` implements `buffer_older` as a no-op.
- Oracle `packages/api/session-controller/src/client/transport.ts:219-249` requires the opening assistant baseline and contiguous revisions, and `journal-stream.ts:313-344` validates overlap/gap and performs bounded repair.

### STS-004 — forwarded remote waterfall/cancel/result (critical, residual)

- `main.rs:3357-3363` drops every non-`emit` frame in the shell `$events` stream.
- `main.rs:3577-3617` and `models_host.rs:290-310` handle only ready/emit in the other owner streams.
- Exact grep over `rust/apps/dsh-gpui/src` finds no `waterfall`, `RemoteEventDownlink`, `$events/result`, or parser integration.
- Oracle `remote-events.ts:147-168` handles cancel/emit/waterfall, and `remote-events.ts:186-228` answers waterfalls through `$events/result`.

### STS-006 — terminal stale-client cleanup (high, residual)

`u004c/model.rs:728-766` returns after abort/detach signals. `remote.rs:994-1011` fire-and-forget spawns the mux stream and discards the `JoinHandle`; `remote.rs:1054-1199` owns the actual websocket cancellation/close. Oracle `model.ts:327-343` awaits all detaching stream cleanup.

### STS-007 — terminal controller state broadcast on Drop (medium, residual)

`terminal.rs:787-824` explicit async detach broadcasts controller loss, but `terminal.rs:835-849` Drop clears controller without `broadcast_state()`. `backend.rs:3390-3446` reaches `attachment.detach().await` only as an async tail after natural stream termination; dropping/cancelling the Rust stream does not execute that tail. Oracle `terminal.ts:108-120` broadcasts in `finally`.

### STS-101 — model catalog/settings/reconnect generation (medium, residual-changed)

Improvement since fleet45 is real but incomplete: `main.rs:7258-7268` now recognizes `llm/adapters-updated`, `llm/models-updated`, settings, and credential events. However:

- it only clears fields and calls `ensure_model_catalog` for the composer catalog;
- it does not increment `model_catalog_generation`, reload/project an open picker, or reset picker status;
- a pre-invalidation picker request can pass the unchanged generation fence at `main.rs:7014-7029` and reinstall stale data;
- composer catalog loading at `main.rs:6520-6540` has no generation fence at all;
- `connection/reset` at `main.rs:7294-7295` only resets the goal bus;
- `models_host.rs:243-250` still omits `llm/models-updated` for the separate settings store.

Oracle `service.ts:50-58` resets on connection reset and refreshes on all model input events; `catalog.ts:47-106` generation-fences catalog completion; `directory.ts:92-143` generation-fences selection settlement.

### STS-102 — selectModel wire shape (high, residual)

`main.rs:7046-7055` hand-builds JSON with `"reasoningEffort": selection.reasoning_effort`; serde emits `null` for `None`. Rust's own wire contract `u142b/mod.rs:681-704` uses `skip_serializing_if = "Option::is_none"`, and `u142b/mod.rs:2112-2131` documents that `None` omits the field. Oracle `directory.ts:99-106` conditionally spreads the key only when defined. `llm/src/index.ts:901-915` treats any non-`undefined` value, including null, as an explicit effort and can reject it for non-reasoning models.

## Artifact index

- `result.json` — complete machine-readable verdict and defect details.
- `pass-fail-matrix.json` — matrix form.
- `freshness.json`, `build-manifest-copy.json` — binary/manifest freshness and lock evidence.
- `source-object-hashes.json` — exact git object comparison to fleet51.
- `negative-grep-evidence.json`, `logs/negative-literal.txt` — exact negative grep evidence.
- `logs/diff-43a8-to-c9ff-relevant.stat`, `logs/diff-43a8-to-c9ff-backend-hunks.txt`, `logs/diff-94dca-to-c9ff-relevant.stat` — drift checks.
- `commands.txt` — exact commands and acquisition observations.
- `excerpts/` — exact c9ff Rust source and oracle excerpts only.

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, screenshots of runtime state, or large runtime state were copied into this artifact directory.
