# fleet45 workspace-ownership-race evidence

Lane: `workspace-ownership-race`  
Candidate validated: `94dca89161d346718661593dcac0d0b06be36273`  
Verdict: **FAIL — 4 residual ownership/lifecycle defects**. Duplicate prevention and post-SIGKILL blank-session recovery pass their no-fault runtime probes, but writer-held rename remains contractually wrong and exact-source ownership lifecycle defects persist.

This is a fresh revalidation, not a copy of fleet44. Exact candidate source was read with `git show 94dca89161d346718661593dcac0d0b06be36273:<path>`; runtime probes used the fresh fleet45 manifest binary. The seven ownership-relevant Rust files listed in `static-analysis.json` are byte-identical to fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (which is the merge-base), but each fleet44 conclusion was rechecked against exact candidate source and the runtime probe was rerun at fleet45.

## Artifact map

- Machine-readable final result: `result.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Runtime raw output: `runtime-result.json`
- Runtime harness actually executed: `runtime_validate.py`
- Exact command classes: `commands.txt`
- Binary verification: `binary-verification.json`, `build-manifest-copy.json`
- Exact candidate excerpts: `candidate-excerpts.txt`, `candidate-backend-tests-excerpts.txt`
- TypeScript oracle excerpts: `oracle-excerpts.txt` (oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`)
- Host stderr logs: `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log`
- No screenshots: this lane exercises loopback endpoint/process ownership, not visual UI.

## Runtime freshness, serialization, and cleanup

Binary freshness (`runtime-result.json:binary_verification`):

- Manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Manifest candidate commit: exact `94dca89161d346718661593dcac0d0b06be36273`
- Binary measured: `/Users/devin/dsh-fleet45-runtime/dsh`
- Manifest `built_at`: `2026-11-29T06:01:22.763363+00:00`
- sha256 observed/manifest: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e` / same
- size observed/manifest: `59586688` / same
- hash verification time: `2026-11-29T06:02:39Z`

Serialization and timing:

- Runtime lock: `/tmp/dsh45-runtime-lock`
- Lock acquired legitimately by mkdir owner `lane=workspace-ownership-race`, pid `13420`, at `2026-11-29T06:06:33Z` after `234.56s` waiting.
- Host A launch/ready: `06:06:33Z` / `06:06:36Z`
- Host B launch/ready: `06:06:36Z` / `06:06:37Z`
- Host A SIGKILL measurement point: `06:06:37Z`
- Host C launch/ready: `06:06:37Z` / `06:06:38Z`
- Runtime finished/cleanup recorded: `06:06:38Z`; the next lane legitimately owned the lock immediately afterward.
- `/tmp/dsh45-workspace-ownership-race-runtime` is absent after cleanup.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness` (the TypeScript oracle runtime repository); the measured native binary was the exact fleet45 manifest binary.
- Environment caveat: host logs contain legacy agent-preset payload warnings because the shared `/Users/devin/.dsh/legacy-plugin-payload` cache metadata still referenced the deleted fleet44 temporary root. No cache files were modified or copied. The measured `session/create`/`session/rename`/persistence endpoints are native direct backend paths and remained reachable; therefore the runtime passes are reported as limited no-fault endpoint evidence, not full-profile agent execution evidence.

## Runtime matrix

| Probe | Oracle expectation | Observed at exact candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795932393`; no errors | **PASS** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-dcca231c-37a1-4853-8240-b343e10c2b28`, not the held id | **PASS limited** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, details `{}`, message “already owned by an active write handle” | **FAIL** |
| Owner rename | Owning process can append title | Host A rename returned `seq: 0`, `title: "owner rename"` | **PASS** |
| Foreign write durability | Foreign rename must not enter durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795932393` | **PASS** |
| Session-list duplication | Held id appears once | `held_occurrences: 1` | **PASS** |

These passes are important but narrow: they cover no-fault externally visible duplication/recovery. They do not clear the static rollback/publication defects or the production wiring/error-contract failures below.

## Oracle references

### Create/duplicate/ownership contract

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:333-380`: observe/claim flow; resume uses `reuseSetup`; `ApiSessionStartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: blankness is rechecked **pre-publication** under the acquired writer.
- `packages/api/session-controller/src/commands.ts:120-158`: command-controller create delegates to `agents.createSession`.

### Rename/writer-held contract

- `packages/api/session-controller/src/commands.ts:202-218`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:200-202`: `SessionAlreadyOwnedError` maps to `RemoteError('session/writer-held', ..., { sessionId })`.

### Write lease/lifecycle contract

- `packages/session/session-persistence-jsonl/src/lease.ts:90-115`: nonblocking exclusive kernel lock plus inode/dev verification.
- `packages/session/session-persistence-jsonl/src/lease.ts:118-134`: release by closing descriptor/handle; lock file is not removed.
- `packages/core/agent/src/index.ts:182-195`: creation/resume is rollback-covered; failures reject after scope and acquired write-handle cleanup finish.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: write-open failure releases lease and in-process claim before propagating failure.

## Exact-candidate static evidence

All line references below are from `git show 94dca89161d346718661593dcac0d0b06be36273:<path>`; exact excerpts are in `candidate-excerpts.txt`.

### The correct assembled plane exists and is installed

- `rust/apps/web/src/backend.rs:3141-3149` composes `NativeSessionComposition` and captures `composition.command_port`.
- `backend.rs:3199-3202` stores `composition.agents` and installs `SessionCommandServing::new(command_port)`.
- `backend.rs:3207-3214` states that when a full command plane is present it owns oracle command semantics.
- `rust/crates/api/session-controller/src/units/u002/composition.rs:95-120` says the adapter serves the generated `session` Remote namespace and delegates create to the controller.
- `u002/commands.rs:302-343` delegates create to `agents.create_session`.
- `u002/commands.rs:417-425` resolves an Agent before rename.
- `u002/agent.rs:794-818` maps `AlreadyOwned` to `session/writer-held` with `sessionId`.

### Production unary create/rename bypass that plane

- `backend.rs:5419-5428` registers `session/create` directly to `backend.session_create`.
- `backend.rs:5429-5438` registers `session/rename` directly to `backend.session_rename`.
- `backend.rs:4418-4559` implements create directly through `runtime.create_session` plus `flush_session`; it does not activate/publish an Agent through oracle setup.
- `backend.rs:4561-4578` implements rename directly through `append_events`; it does not resolve an owning Agent.
- `backend.rs:3467-3502` cold-resumes direct writes and maps resume failure to `session/unavailable` at `3476-3482`.

### Kernel lease primitive is close to oracle

- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1075-1148` opens `session.lock`, performs nonblocking exclusive `flock`, verifies inode/device identity, and unlocks on `Drop`. This explains the passing SIGKILL/relaunch probe.

### Write-handle rollback gaps

- `backend.rs:4522-4531`: production create materializes/registers through `runtime.create_session`, then explicit `flush_session` can fail without rollback close/detach of the writer.
- `rust/crates/session/session-persistence/src/runtime.rs:482-491`: `detach_without_close` removes observer/map state but does not close the attachment worker/write handle.
- `runtime.rs:534-540` and `619-624`: registration failure uses `detach_without_close` and returns.
- `u002/live.rs:898-927`: activation failure removes host-side state and drops preset binding; at best close is detached/asynchronous through disposal listeners, not completed before failure becomes visible.

### Blankness recheck timing

- `u002/agent.rs:620-640` awaits `host.resume_agent(...)`; only after an Agent returns does it call `host.is_blank(&agent)` and decide whether to mint.
- `u002/live.rs:1121-1144` resumes persistence then calls `activate_session`.
- `u002/live.rs:880-920` `activate_session` attaches/publishes in live registries before returning the facade.
- The oracle instead checks blankness inside pre-publication `reuseSetup` (`agent.ts:404-412`).

## Defect classification and reproduction

### D1 — production `session/create` bypasses the Agent-ownership command plane

- Fleet44 overlap: **residual** (same integration defect; exact files byte-identical and re-inspected).
- Severity: high.
- Evidence: direct registration/implementation refs above; correct command plane exists and is installed but unused by this endpoint.
- Reproduction: inspect the exact unary registration and call path, or invoke `session/create`: production behavior is completed by direct backend persistence logic rather than the oracle command controller. Simple no-fault duplicate behavior passes, so this is a lifecycle/ownership integration defect rather than a simple duplicate regression.

### D2 — production `session/rename` does not resolve the owner and returns the wrong writer-held error

- Fleet44 overlap: **residual**, dynamically reconfirmed at exact fleet45 binary.
- Severity: high.
- Runtime reproduction: Host A held writer ownership for `wo-held-1795932393`; Host B called `session/rename`. Observed: `session/unavailable`, details `{}`. Oracle expected: `session/writer-held` with `{ sessionId }`.
- Positive narrowing evidence: the foreign write was correctly rejected and did not enter the durable log. This is an ownership-routing/error-contract defect, not a successful foreign write.

### D3 — write-handle rollback is incomplete on creation/resume/activation failure

- Fleet44 overlap: **residual** static race/fault defect.
- Severity: high.
- Evidence: `backend.rs:4522-4531`, `session-persistence/src/runtime.rs:482-491`, `534-540`, `619-624`, `u002/live.rs:898-927`.
- Reproduction interleaving: acquire/materialize the write attachment, then fail explicit flush, live registration, preset binding, or activation before ownership transfer. Candidate paths remove/detach local state or schedule detached cleanup instead of completing write-handle close/lease/claim rollback before failure visibility. Not forceable through the public no-fault probes used here.

### D4 — blankness recheck occurs after Agent activation/publication

- Fleet44 overlap: **residual latent** static race defect in the assembled Rust controller. Because production create currently bypasses that controller (D1), this is latent for `session/create` but still present in the production composition.
- Severity: medium-high.
- Reproduction interleaving: observe a blank cold session; before resume acquisition, a prior owner appends `turn/start` and closes. Oracle vetoes in pre-publication setup and rolls back. Rust activates/publishes first and only then checks blankness/mints a replacement, permitting transient incorrect publication.

## What is fixed/working at exact candidate

- Same-process concurrent create duplication: runtime pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: runtime pass.
- Foreign rename is not committed: runtime pass.
- Owner rename persists exactly once: runtime pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: runtime pass.
- Kernel lease primitive mechanically matches the oracle closely (`flock` + inode/dev verification).

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no branch switches. No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied. Artifacts are small text/JSON logs and source excerpts only. Temporary runtime state was removed.
