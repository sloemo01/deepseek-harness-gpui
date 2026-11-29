# fleet53 workspace-ownership-race evidence

Lane: `workspace-ownership-race`  
Exact candidate validated: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Verdict: **FAIL — 6 ownership/lifecycle defects** (4 fleet45 residual overlaps, 1 newly exposed direct-central resume race, 1 new projection-identity collision). Narrow duplicate-ID and relaunch probes pass, but writer-held rename remains contractually wrong, static write-handle/activation races persist, and the minted replacement session visibly inherits another session's title projection.

This is a fresh exact-candidate validation, not a copy of fleet45. Candidate source was read only through `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>`. The TypeScript oracle was read at HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. No branch was switched and no product source was edited.

## Artifact map

- Machine-readable final result: `result.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Runtime raw output: `runtime-result.json`
- Runtime harness actually executed: `runtime_validate.py`
- Exact command classes: `commands.txt`
- Binary verification: `binary-verification.json`, `build-manifest-copy.json`
- Static/ancestry analysis: `static-analysis.json`
- Exact candidate excerpts: `candidate-excerpts.txt`, `candidate-backend-tests-excerpts.txt`
- TypeScript oracle excerpts: `oracle-excerpts.txt`
- Host stderr logs: `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log`
- No screenshots: this lane exercises loopback endpoint/process ownership, not visual UI.

## Runtime freshness, serialization, timing, cleanup

Binary freshness (`binary-verification.json`, mirrored in `runtime-result.json`):

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`
- Manifest candidate commit: exact `6839679c8d6163bd9a392e397c242a1b385b661f`
- Measured binary: `/Users/devin/dsh-fleet53-runtime/dsh`
- Manifest `built_at`: `2026-11-29T10:56:56.692688+00:00`
- sha256 observed/manifest: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` / same
- size observed/manifest: `59119360` / same
- hash verification time: `2026-11-29T10:58:20Z`

Serialization and measurement timing:

- Runtime lock: `/tmp/dsh53-runtime-lock`
- Lock acquired legitimately by mkdir owner `lane=workspace-ownership-race`, pid `91372`, at `2026-11-29T11:06:36Z` after `495.11s` waiting; no other lane's lock was removed or stolen.
- Host A launch/ready: `11:06:36Z` / `11:06:37Z`
- Host B launch/ready: `11:06:37Z` / `11:06:38Z`
- Host A SIGKILL measurement point: `11:06:38Z`
- Host C launch/ready: `11:06:38Z` / `11:06:40Z`
- Runtime finished/cleanup recorded: `11:06:40Z`
- `/tmp/dsh53-workspace-ownership-race-runtime` is absent after cleanup.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness`; the measured native binary was the exact fleet53 manifest binary.
- Environment caveat: host logs contain stale shared legacy-plugin-payload warnings referencing a deleted fleet50 temporary root plus missing optional typert services. The measured native `session/create`/`session/rename`/`session/events`/`session/list` endpoints completed; runtime passes are therefore limited no-fault endpoint evidence, not full-profile agent execution evidence.

## Runtime matrix

| Probe | Oracle expectation | Observed at exact candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795950396`; no errors | **PASS** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-f1b57a8d-700f-4ea1-ba83-65c206868e4c`, not the held id | **PASS limited** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, details `{}`, message “already owned by an active write handle” | **FAIL** |
| Owner rename | Owning process can append title | Host A rename returned `seq: 0`, `title: "owner rename"` | **PASS** |
| Foreign write durability | Foreign rename must not enter durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795950396` | **PASS** |
| Session-list id duplication | Held id appears once | `held_occurrences: 1` | **PASS** |
| Session-list projection isolation | Eventless replacement has no prior title; oracle title projection is null before first title event | Replacement row had `asOfSeq: -1` but `title: "owner rename"` | **FAIL** |

These passes are narrow: they cover no-fault externally visible session-id duplication/recovery. They do not clear the static rollback/publication defects, the production wiring/error-contract failures, or projection isolation.

## Important staleness/ancestry finding

fleet45, fleet47, and fleet48 evidence came from validation-merge snapshots, not this exact direct central snapshot. Mechanical ancestry evidence is in `static-analysis.json`:

- fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` is **not** an ancestor of exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f`.
- Merge base: `028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d`.
- fleet45-family validation merges contain `c090dac21` / `3a4fc0a79` (workspace restore/resume race remediation); exact direct central candidate does **not**.
- `2d8bde316` (concurrent writer commit ordering) and `87d8f390b` (JSONL ownership parity) are ancestors of exact candidate.
- `rust/crates/session/session-persistence/src/runtime.rs` is still byte-identical to fleet45, so the rollback defect is genuinely residual.
- Direct `resolve_session_create`/`session_create` function bodies are byte-identical to the fleet45 validation merge; rename/append changed for ordering/title handling, but their ownership bypass remains.

This is why older fleet45/47/48 conclusions are not blindly reused: they missed the direct-central absence of the resume-winner recheck and did not show the new projection-token collision.

## Oracle references

### Create/duplicate/ownership contract

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:332-380`: observe/claim flow; resume uses `reuseSetup`; `ApiSessionStartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: blankness is rechecked **pre-publication** under the acquired writer.
- `packages/api/session-controller/src/commands.ts:120-158`: command-controller create delegates to `agents.createSession`.

### Rename/writer-held and resume-race contract

- `packages/api/session-controller/src/commands.ts:202-210`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:181-201`: after resume failure, the oracle re-reads `liveAgent`; a concurrently published winner is returned before `SessionAlreadyOwnedError` is mapped to `session/writer-held` with `{ sessionId }`.

### Write lease/lifecycle contract

- `packages/core/agent/src/index.ts:182-195`: creation/resume is rollback-covered; failures reject after scope and acquired write-handle cleanup finish.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: write-open failure releases lease and in-process claim before propagating failure.
- `packages/session/session-persistence-jsonl/src/lease.ts:90-134`: nonblocking exclusive kernel lock plus inode/dev verification; release closes descriptor/handle.

### Title projection isolation contract

- `packages/session/session-title/src/index.ts:267-279`: title projection initial state is `null`; only `session/title` changes it.
- `packages/session/session-title/tests/projection.spec.ts:35-39`: oracle test explicitly expects null before the first title event.

## Exact-candidate static evidence

Exact excerpts are in `candidate-excerpts.txt`; line references below are exact candidate lines.

### Correct command plane exists, but production create/rename bypass it

- `rust/apps/web/src/backend.rs:2631-2644` composes `NativeSessionComposition` and captures `composition.command_port`.
- `backend.rs:2691-2709` installs `SessionCommandServing`; its comment says the full command plane owns oracle command semantics.
- `rust/crates/api/session-controller/src/units/u002/composition.rs:97-136` adapts the port and delegates create/rename to `SessionCommandController`.
- `u002/commands.rs:281-337` delegates create to `agents.create_session`; `u002/commands.rs:396-414` resolves an Agent before rename.
- `u002/agent.rs:751-762` maps `AlreadyOwned` to `session/writer-held` with `sessionId`.
- Production unary registration instead sends `session/create` directly to `backend.session_create` at `backend.rs:5419-5428` and `session/rename` directly to `backend.session_rename` at `backend.rs:5445-5454`.
- Direct create uses `runtime.create_session`/`flush_session` at `backend.rs:4286-4294`; direct rename uses `append_events` at `backend.rs:4325-4357`.
- `append_events` cold-resumes direct writes and maps every resume error to `session/unavailable` at `backend.rs:3164-3171`.

### Write-handle rollback gaps

- `rust/crates/session/session-persistence/src/runtime.rs:190-240`: the worker closes the handle only for `QueueItem::Close`; when senders are dropped, `receiver.recv()` returns `None` and the worker breaks without close.
- `runtime.rs:482-490`: `detach_without_close` only unobserves/removes the attachment.
- `runtime.rs:534-540` and `619-624`: create/resume registration failure uses `detach_without_close` and returns.
- `backend.rs:4286-4294`: production direct create publishes/materializes first; explicit flush failure is returned without rollback.
- `u002/live.rs:852-905`: activation failure removes host-side/projection state and drops preset binding, but does not complete persistence writer close/lease/claim rollback before failure visibility.

### Blankness recheck timing

- `u002/agent.rs:582-602` awaits `host.resume_agent(...)`; only after an Agent returns does it call `host.is_blank(&agent)` and decide whether to mint.
- `u002/live.rs:1097-1120` resumes persistence then calls `activate_session`.
- `u002/live.rs:852-905` attaches projection/session state and activates in the live registry before returning the facade.
- The oracle instead checks blankness inside pre-publication `reuseSetup` (`agent.ts:404-412`).

### Missing resume-winner error-path recheck

- `u002/agent.rs:275-303`: on success the controller re-reads live state, but on resume error it immediately calls `map_resume_error` at line 302.
- `u002/agent.rs:751-762`: `AlreadyOwned` therefore becomes `session/writer-held` without first returning a concurrently published live winner.
- Exact candidate contains no `raced_agent_result` implementation/test; that fix exists in fleet45-family validation merge `3a4fc0a79`/`c090dac21`, which is not an ancestor of direct central `6839679c`.
- Production prompt/selectModel do use the assembled command plane (`backend.rs:4362-4407`), so this is not solely an unused implementation detail.

### Projection token collision

- `backend.rs:2665-2668` initializes backend cold projection tokens at 1; `backend.rs:2780-2791` allocates stable cold facade tokens from that counter.
- `rust/crates/session/session-projection/src/integration.rs:168-182` initializes live runtime tokens independently at 1; `integration.rs:259-270` allocates live attachment facade tokens from that counter.
- `rust/crates/session/session-projection/src/units/u038a/mod.rs:1278-1304` converts only `session.token()` to the registry session key; `u038a/mod.rs:1479-1489` snapshots through that key.
- Therefore token `1` can simultaneously mean one live session and one backend cold session in the same process. Runtime output demonstrates exactly this class of contamination: the eventless replacement row reports the held session's title.

### Kernel lease primitive is close to oracle

- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1089-1163` opens `session.lock`, performs nonblocking exclusive `flock`, verifies inode/device identity, and unlocks on `Drop`. This explains the passing SIGKILL/relaunch probe.

## Defect classification and reproduction

1. **WOR-CAND-001 — production `session/create` bypasses the Agent-ownership command plane**  
   Fleet45 overlap: **residual**. Severity high. Exact direct registration/implementation refs above; correct command plane exists and is installed but unused by this endpoint.

2. **WOR-CAND-002 — production `session/rename` bypasses owner resolution and returns the wrong writer-held error**  
   Fleet45 overlap: **residual**, dynamically reconfirmed at exact fleet53 binary. Host B observed `session/unavailable` with `{}` rather than `session/writer-held` with `sessionId`. Foreign write was still correctly rejected, narrowing this to routing/error-contract ownership behavior.

3. **WOR-CAND-003 — write-handle rollback is incomplete on creation/resume/activation failure**  
   Fleet45 overlap: **residual**. Static race/fault defect; not forceable through no-fault public probes. `runtime.rs` is byte-identical to fleet45.

4. **WOR-CAND-004 — blankness recheck occurs after Agent activation/publication**  
   Fleet45 overlap: **residual-latent**. Production create bypasses this controller, but the assembled production plane retains the wrong ordering.

5. **WOR-CAND-005 — resume failure does not re-check for a concurrently published winning Agent**  
   Fleet45 overlap: **new at direct central / older evidence stale**. The validation-merge evidence contained a fix absent here. Oracle re-reads live ownership on resume error; exact candidate maps directly to writer-held.

6. **WOR-CAND-006 — cold/live projection token collision contaminates replacement session metadata**  
   Fleet45 overlap: **new**. Runtime reproduction is exact: minted eventless `session-f1b57a8d-700f-4ea1-ba83-65c206868e4c` reports `asOfSeq -1` and title `owner rename` after only held `wo-held-1795950396` was renamed. Static token-space evidence explains the collision.

## What is fixed/working at exact candidate

- Same-process concurrent create duplication by session id: runtime pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: runtime pass.
- Foreign rename is not committed: runtime pass.
- Owner rename persists exactly once: runtime pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: runtime pass.
- Kernel lease primitive mechanically matches the oracle closely (`flock` + inode/dev verification).
- Rename sequencing/title normalization changed since fleet45; those adjacent improvements do not fix the ownership-resolution defect.

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no branch switches. No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied. Artifacts are small text/JSON logs and source excerpts only. Temporary runtime state was removed.
