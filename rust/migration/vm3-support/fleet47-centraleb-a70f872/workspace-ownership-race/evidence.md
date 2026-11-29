# fleet47 workspace-ownership-race evidence

Lane: `workspace-ownership-race`  
Candidate validated: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Verdict: **FAIL — 4 residual ownership/lifecycle defects**. Duplicate prevention, foreign-write rejection, and post-SIGKILL blank-session recovery pass their no-fault runtime probes at the exact candidate, but production create/rename still bypass the assembled ownership command plane, writer-held rename still returns the wrong public error, write-handle rollback remains incomplete, and the assembled controller still rechecks blankness only after activation/publication.

This is a fresh fleet47 revalidation, not a copy of fleet45. Exact candidate source was read with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>`. Mechanical comparison shows six of seven ownership files byte-identical to fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273`; `rust/apps/web/src/backend.rs` changed elsewhere, but all six exact ownership-relevant backend blocks compared (`read_session`, `append_events`, `resolve_session_create`, `session_create`, `session_rename`, create/rename registrations) are byte-identical. See `static-analysis.json`.

## Artifact map

- Machine-readable final result: `result.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Runtime raw output: `runtime-result.json`
- Runtime harness actually executed: `runtime_validate.py`
- Exact command classes: `commands.txt`
- Binary verification: `binary-verification.json`, `build-manifest-copy.json`
- Exact candidate excerpts: `candidate-excerpts.txt`, `candidate-backend-tests-excerpts.txt`
- TypeScript oracle excerpts: `oracle-excerpts.txt` (oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`)
- Static mechanical analysis: `static-analysis.json`
- Host stderr logs: `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log`
- No screenshots: this lane exercises loopback endpoint/process ownership, not visual UI.

## Runtime freshness, serialization, and cleanup

Binary freshness (`runtime-result.json:binary_verification`):

- Manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`
- Manifest candidate commit: exact `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- Binary measured: `/Users/devin/dsh-fleet47-runtime/dsh`
- Manifest `built_at`: `2026-11-29T06:54:46.166035+00:00`
- sha256 observed/manifest: `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0` / same
- size observed/manifest: `61322320` / same
- hash verification time: `2026-11-29T06:56:56Z`

Serialization and timing:

- Runtime lock: `/tmp/dsh47-runtime-lock`
- Lock acquired legitimately by mkdir owner `lane=workspace-ownership-race`, pid `22522`, at `2026-11-29T06:57:25Z` after `28.691805s` waiting.
- Host A launch/ready: `06:57:25Z` / `06:57:27Z`
- Host B launch/ready: `06:57:27Z` / `06:57:28Z`
- Host A SIGKILL measurement point: `06:57:28Z`
- Host C launch/ready: `06:57:28Z` / `06:57:29Z`
- Runtime finished/cleanup recorded: `06:57:29Z`; another lane legitimately owned the lock afterward.
- `/tmp/dsh47-workspace-ownership-race-runtime` is absent after cleanup.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness` (the TypeScript oracle runtime repository); the measured native binary was the exact fleet47 manifest binary.
- Environment caveat: host logs contain legacy agent-preset payload warnings because the shared `/Users/devin/.dsh/legacy-plugin-payload` cache metadata still references a deleted fleet44 temporary root. No cache files were modified or copied. The measured `session/create`/`session/rename`/persistence endpoints are native direct backend paths and remained reachable; therefore runtime passes are limited no-fault endpoint evidence, not full-profile agent execution evidence.

## Runtime matrix

| Probe | Oracle expectation | Observed at exact candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795935445`; no errors | **PASS** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-efbc63cf-7c38-4e73-ac87-6e1f7eaf37dc`, not the held id | **PASS limited** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, details `{}`, message “already owned by an active write handle” | **FAIL** |
| Owner rename | Owning process can append title | Host A rename returned `seq: 0`, `title: "owner rename"` | **PASS** |
| Foreign write durability | Foreign rename must not enter durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795935445` | **PASS** |
| Session-list duplication | Held id appears once | `held_occurrences: 1` | **PASS** |

The runtime passes are narrow but important: they cover no-fault externally visible duplication/recovery. They do not clear the production wiring/error-contract failure or the static rollback/publication defects below.

## Oracle references

### Create/duplicate/ownership contract

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:332-380`: observe/claim flow; resume uses `reuseSetup`; `ApiSessionStartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: blankness is rechecked **pre-publication** under the acquired writer.
- `packages/api/session-controller/src/commands.ts:120-158`: command-controller create delegates to `agents.createSession`.

### Rename/writer-held contract

- `packages/api/session-controller/src/commands.ts:202-218`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:200-202`: `SessionAlreadyOwnedError` maps to `session/writer-held` with `{ sessionId }`.

### Rollback/write-handle contract

- `packages/core/agent/src/index.ts:182-195`: creation/resume failures reject only after the scope and acquired write handle finish cleanup.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: failed write-open releases lease/claim while preserving the original diagnostic.

### Lease contract

- `packages/session/session-persistence-jsonl/src/lease.ts:90-115`: bounded nonblocking lock acquisition with inode/dev verification.
- `packages/session/session-persistence-jsonl/src/lease.ts:118-134`: release closes the lock handle; POSIX lock file is retained.

## Defects at exact candidate

### D1 — production `session/create` bypasses the assembled Agent-ownership command plane

- Fleet45 overlap: **residual**.
- Severity: high.
- Evidence: `rust/apps/web/src/backend.rs:5673-5682` registers `session/create` directly to `backend.session_create`; `backend.rs:4611-4752` implements it through direct runtime persistence (`runtime.create_session` + `flush_session`) after `resolve_session_create` (`backend.rs:4517-4609`). The production command serving adapter is installed (`backend.rs:3257-3266`, `3326-3338`), and the correct controller exists (`u002/composition.rs:95-134`, `u002/commands.rs:300-343`), but this endpoint does not use it.
- Reproduction: inspect the exact unary registration and call path, or invoke `session/create`: production behavior is completed by direct persistence logic; the composed command port is installed but not used for this endpoint.

### D2 — production `session/rename` does not resolve the owner and returns the wrong writer-held error

- Fleet45 overlap: **residual**, dynamically reconfirmed at exact fleet47 binary.
- Severity: high.
- Runtime reproduction: Host A held writer ownership for `wo-held-1795935445`; Host B called `session/rename`. Observed: `session/unavailable`, details `{}`. Oracle expected: `session/writer-held` with `{ sessionId }`.
- Evidence: registration `backend.rs:5683-5692`, direct rename `backend.rs:4754-4771`, direct cold-resume append path `backend.rs:3636-3693`; correct mapping exists but unused in `u002/agent.rs:794-805` and `u002/commands.rs:417-425`.
- Positive narrowing evidence: the foreign write was correctly rejected and did not enter the durable log. This is an ownership-routing/error-contract defect, not a successful foreign write.

### D3 — write-handle rollback is incomplete on creation/resume/activation failure

- Fleet45 overlap: **residual** static race/fault defect.
- Severity: high.
- Evidence: direct create flush failure at `backend.rs:4715-4723`; `session-persistence/src/runtime.rs:482-491`, `534-540`, `619-624`, `629-642`; `u002/live.rs:890-927`, `1121-1144`.
- Reproduction interleaving: acquire/materialize the write attachment, then fail explicit flush after direct create, live registration, preset binding, or activation before ownership transfer. Candidate paths remove/detach local state or allow worker channel teardown rather than completing write-handle close/lease/claim rollback before failure visibility. Not forceable through the public no-fault probes used here.

### D4 — blankness recheck occurs after Agent activation/publication

- Fleet45 overlap: **residual latent** static race defect in the assembled Rust controller. Because production create bypasses that controller (D1), this is latent for `session/create` but still present in the production composition.
- Severity: medium-high.
- Evidence: `u002/agent.rs:620-640` checks `is_blank` only after `host.resume_agent` returns; `u002/live.rs:1121-1144` resumes and activates; `u002/live.rs:880-927` attaches/publishes during activation.
- Reproduction interleaving: observe a blank cold session; before resume acquisition, a prior owner appends `turn/start` and closes. Oracle vetoes in pre-publication setup and rolls back. Rust activates/publishes first and only then checks blankness/mints a replacement, permitting transient incorrect publication.

## Fixed/working at exact candidate

- Same-process concurrent create duplication: runtime pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: runtime pass.
- Foreign rename is not committed: runtime pass.
- Owner rename persists exactly once: runtime pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: runtime pass.
- Kernel lease primitive mechanically matches the oracle closely (`flock` + inode/dev verification + Drop unlock).

## fleet45 overlap classification

| Fleet45 defect | fleet47 classification | Evidence basis |
|---|---|---|
| D1 create command-plane bypass | **residual** | exact relevant blocks byte-identical; registration unchanged |
| D2 rename ownership/error contract | **residual** | exact source unchanged and same wrong error reobserved at runtime |
| D3 write-handle rollback | **residual** | persistence runtime/controller files byte-identical |
| D4 blankness timing | **residual-latent** | u002 files byte-identical; production create still bypasses controller |
| Positive duplicate/recovery behavior | **still working** | fresh runtime probe at exact fleet47 binary |

No additional ownership-race defect was identified beyond these four residual defects in this lane.

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no branch switches. No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied. Artifacts are small text/JSON logs and source excerpts only. Temporary runtime state was removed.
