# fleet51 `sync-session-multiclient-residual` evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 4 residual/changed defects, no new defects**

This is a revalidation at the exact candidate, not a copy of fleet45/fleet50 conclusions. Candidate facts were extracted with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>`. `static-results.json` additionally compares the implicated blobs with fleet50 candidate `2af33fae601a4cfcadca2582fa313f4737286564`: most implicated files are byte-identical; `rust/apps/web/src/backend.rs` changed, but the defect-bearing lines below remain present at the exact candidate.

## Runtime freshness and serialization

Manifest/binary facts are in `binary-verification.json` and `build-manifest.json`:

- manifest `candidate_commit`: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- manifest `built_at`: `2026-11-29T09:24:01.185045+00:00`
- binary verification time: `2026-11-29T09:25:32.286267+00:00`
- `/Users/devin/dsh-fleet51-runtime/dsh`
  - sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`
  - size `58126752`
  - mtime `2026-11-29T09:24:01.009701+00:00`
- `/Users/devin/dsh-fleet51-runtime/dsh-gpui`
  - sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`
  - size `59335840`
  - mtime `2026-11-29T09:24:01.073174+00:00`
- runtime checkout `/Users/devin/dsh-central-baea` HEAD: exact candidate (`runtime-checkout-head.txt`)

Runtime serialization and timing:

- lock path: `/tmp/dsh51-runtime-lock`
- acquired by this lane: `2026-11-29T09:26:50Z`, pid `72178`
- first Host launch: `2026-11-29T09:26:50Z`; ready `2026-11-29T09:26:51Z`
- second Host launch after restart probe: `2026-11-29T09:27:16Z`; ready `2026-11-29T09:27:17Z`
- runtime probe finished and lock released: `2026-11-29T09:27:17Z`
- no GUI screenshot was taken because this lane is a Host API/websocket synchronization probe; native GPUI reconnect behavior is exact-source static validation, so screenshot time is not applicable
- temporary runtime root `/tmp/sync-session-multiclient-residual-f51-runtime` is absent (`cleanup-check.txt`)
- `cleanup-check.txt` later observed `/tmp/dsh51-runtime-lock` owned by a different lane (`memory-payload-node-attribution`); this lane did not steal or remove that lock

## Exact commands / scripts

`commands.txt` records the command sequence. Substantive commands/scripts:

```sh
cat /Users/devin/dsh-fleet51-runtime/build-manifest.json
python3 verify_binary.py
python3 run_runtime_locked.py   # mkdir lock owner; ran runtime_validate.py only while owned
python3 interpret_runtime.py
python3 static_validate.py      # exact git-show extractor/comparator
```

No product source was edited, no commit/push/PR was made, no cargo build/test/install was run, no dependency was installed, no branch was switched, and no worktree was created.

## Runtime pass evidence

Machine-readable runtime output: `runtime-result.json`; derived summary: `runtime-interpretation.json`.

Runtime probe shape:

1. launched isolated `dsh desktop-host` against `/Users/devin/dsh-central-baea` under the lane lock;
2. created sessions `smc-a-1795944411`, `smc-b-1795944411`, `smc-c-1795944411`;
3. opened two websocket `session/control` clients and two websocket `session/follow` clients;
4. renamed A, concurrently submitted the same prompt request id twice, read durable `session/events`, tested malformed rename normalization on C;
5. restarted the Host on the same profile/persistence root and tested cold projection ownership.

Passing runtime facts:

- both control clients opened with `baseline`; both follow clients opened with `snapshot`;
- rename of A returned `{title:"sync probe title",seq:0}`;
- each follow client received exactly one `session/title` event and both had seq `[0]` (`rename_exactly_once_each=true`);
- rename emitted a `key="title"` projection frame for A on both control clients;
- after prompt, control client 1 had `correct_session_frames=6`, `wrong_session_frames=0`;
- two concurrent prompt calls both returned accepted, but durable history had one distinct user-message id `1d688a4b-8785-4cc5-a6ff-c4e2efa114e5`; the request id appears once in `agent/inbox/spliced` and once in `user/message`, which is expected because those are two durable event types for one logical admitted prompt;
- unary `session/events` returned 11 durable records;
- malformed rename input containing ANSI escape/control, whitespace, newline/tab, and invisible bidi text returned oracle-normalized `"evil title"`, not raw input;
- websocket error lists for all four streams were empty.

## Runtime-confirmed defect: SMC-002 cold/live projection alias

Initial B projection before restart was empty and owned by B:

- `title: null`
- `sessionStats.turns: 0`
- `turnOutline: []`
- canonical working directory `/private/tmp/sync-session-multiclient-residual-f51-runtime/work-b`

After Host restart, A was renamed to `"collision owner title"` and became the first live projection attachment. A subsequent `session/projections` read for non-activated B returned A state:

- `title: "collision owner title"`
- canonical working directory `/private/tmp/sync-session-multiclient-residual-f51-runtime/work-a`
- `sessionStats.turns: 1`
- `turnOutline[0].prompt: "sync duplicate probe"`
- A model/token/session-list metadata

`runtime-interpretation.json` records `canonical_working_directory_inherits_live_a=true` and `canonical_working_directory_matches_b=false`. macOS resolves `/tmp` to `/private/tmp`; the canonical comparison is therefore the correct interpretation.

Static exact-candidate mechanism:

- live allocator: `rust/crates/session/session-projection/src/integration.rs:181` initializes `next_token` at 1; `:260` fetch-adds it on attach;
- backend cold allocator: `rust/apps/web/src/backend.rs:2542` initializes `next_projection_token` at 1; `:2649` fetch-adds it;
- backend token stability at `backend.rs:2640-2655` is only inside its own session-id map; it does not make tokens disjoint from the live allocator;
- registry key: `rust/crates/session/session-projection/src/units/u038a/mod.rs:1302` uses only `session.token().to_string()`;
- backend live preference: `backend.rs:2684-2688` uses a live facade if one exists; otherwise cold backend facades are created.

Oracle projection ownership references:

- `packages/api/session-controller/src/control.ts:22-29` publishes with the exact Session object/id;
- `packages/api/session-controller/src/control.ts:55-79` snapshots per Session object/id.

Classification: **residual-changed**. Ordinary same-process live projection wrong-label behavior from fleet45 is fixed (runtime correct=6 wrong=0 after prompt), but independent numeric token spaces still collide after restart and produce directly observed cold-session inheritance of live-session state.

## Static residual defects

### SMC-003 — native follow carrier-loss supervision

Exact candidate facts:

- `rust/apps/dsh-gpui/src/remote.rs:683-705` defines/stores `failed: StreamFailureListener`;
- `remote.rs:870-887` `open()` spawns one follow task;
- `remote.rs:857-859` returns `gateway/internal` when the carrier disconnects;
- exact-source extraction found zero invocations of `self.failed` (`static-results.json facts.native_follow.self_failed_invocation_count=0`);
- `remote.rs:900-916` `restart()` sends `true` to `self.stop`, creates a fresh channel and drops it, then passes `self.stop.subscribe()`—a subscription to the already-true channel—to the replacement generation.

Oracle refs:

- `packages/api/gateway/src/client/remote-stream.ts:64-69` restart generation invalidation;
- `remote-stream.ts:98-151` reconnecting carrier supervision;
- `packages/api/gateway/src/client/journal-stream.ts:222-225` restart delegation;
- `packages/api/session-controller/src/client/sessions/session.ts:755-762` failure callback wiring.

Classification: **residual**. Native follow can stop receiving cross-client events after carrier loss rather than replacing its logical generation or surfacing failure oracle-style.

### SMC-004 — native control reconnect mutex reentry/deadlock

Exact candidate facts:

- `rust/crates/api/session-controller/src/units/u003/manager.rs:147` uses a plain non-reentrant `std::sync::Mutex` state lock;
- `manager.rs:880-885` `handle_connected` holds that lock while iterating stores and calling `store.clear()`;
- `rust/crates/api/session-controller/src/units/u003/projections.rs:222-230` clears keys and `:242-243` synchronously invokes listeners;
- `manager.rs:396-412` store listener synchronously calls `manager.mark_dirty()`;
- `manager.rs:150-162` `mark_dirty` invalidates the snapshot cache and synchronously invokes manager listeners;
- `rust/crates/api/session-controller/src/units/u003/service.rs:310-313` subscribes `project_list`; `service.rs:768-769` calls `manager.list_snapshot()`;
- `manager.rs:717-726` rebuilds the invalidated snapshot; `manager.rs:910` reacquires the already-held state lock in `build_list_snapshot`.

Oracle ref: `packages/api/session-controller/src/client/sessions/manager.ts:737-750` performs reconnect clear/reload without a non-reentrant manager mutex reentry cycle.

Classification: **residual**. The chain is static because a runtime reproduction would intentionally hang the native client, but every edge is present in exact candidate source.

### SMC-008 — rename owner bypass despite fixed normalization

Runtime normalization now passes: malformed control/invisible/multiline input returns `"evil title"`.

Exact candidate ownership defect:

- `rust/apps/web/src/backend.rs:4060-4083` normalizes and then directly `append_events()` a `session/title` item;
- `rust/apps/web/src/backend.rs:5119-5125` registers that direct endpoint;
- the correct owner path exists at `rust/crates/api/session-controller/src/units/u002/commands.rs:396-403`, where command-plane rename delegates to `titles.rename(...)`;
- `rust/crates/session/session-title/src/units/u037c/mod.rs:444-454` service rename normalizes, calls `supersede()` for automatic generation, then appends the user title.

Oracle refs:

- `packages/api/session-controller/src/commands.ts:202-210` delegates rename to `sessionTitle.rename`;
- `packages/session/session-title/src/index.ts:409-424` verifies live ownership, normalizes, supersedes, then appends;
- `packages/session/session-title/src/normalize.ts:21-31`, `:59-61` define oracle normalization.

Classification: **residual-changed**. Raw unnormalized titles are fixed, but service-owner supersession is still bypassed, so racing automatic title generation can overwrite a user rename.

## Fleet45 overlap matrix

| ID / check | candidate result | classification | evidence |
|---|---:|---|---|
| SMC-001 duplicate live follow events / gap handling | pass | fixed | one `session/title` seq 0 on each follow client |
| duplicate prompt requestId | pass | pass | one distinct durable logical user-message id |
| multi-client control/follow open | pass | pass | two baselines, two snapshots |
| SMC-002 same-process projection labels | pass | fixed/changed | rename correct frame; prompt correct=6 wrong=0 |
| SMC-002 cold/live token ownership after restart | fail | residual-changed | B projection inherits A title/workdir/turn state |
| SMC-003 native follow supervision | fail | residual | static exact-source comparison |
| SMC-004 native control reconnect deadlock | fail | residual | static exact-source lock reentry chain |
| SMC-005 native event/control reconnect repair | pass | fixed | generation loop and `handle_connected` before baseline at `remote.rs:1678-1736` |
| SMC-006 unary `session/events` | pass | fixed | runtime endpoint returned 11 durable records |
| SMC-007 title projections registered/published | pass | fixed | rename produced `key=title` projection on each control client; `integration.rs:243` registers `title_definition()` |
| SMC-008 rename normalization | pass | fixed portion | malformed input normalized to oracle text |
| SMC-008 rename owner/supersession | fail | residual-changed | direct endpoint bypasses `SessionTitleService.rename`/`supersede` |

No fleet45 overlap is classified merely stale, and no new independent defect is counted.

## Artifact inventory

- `result.json` — final machine-readable verdict and defect list
- `pass-fail-matrix.json` — concise machine-readable matrix
- `static-results.json` — exact blob comparison, extracted source facts, oracle refs
- `candidate-static-excerpts.txt` — exact candidate excerpts
- `oracle-excerpts.txt` — oracle excerpts
- `runtime-result.json` — raw runtime API/websocket evidence
- `runtime-interpretation.json` — derived runtime facts including canonical path correction
- `binary-verification.json`, `build-manifest.json`, `binary-sha256.txt`, `binary-stat.txt` — freshness evidence
- `runtime-lock-status.txt` — lock acquisition/release timestamps
- `desktop-host.stderr.log` — small Host log copied before temp cleanup
- `commands.txt`, `cleanup-check.txt` — command/cleanup evidence
- `verify_binary.py`, `run_runtime_locked.py`, `runtime_validate.py`, `interpret_runtime.py`, `static_validate.py` — exact validation scripts

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state are in this artifact directory.
