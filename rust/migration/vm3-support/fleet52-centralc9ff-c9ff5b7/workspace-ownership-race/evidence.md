# fleet52 workspace-ownership-race validation

Lane: `workspace-ownership-race`  
Central candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
Status: **FAIL** — 5 defects  
Generated: `2026-11-29T10:07:51.764888+00:00`  
Oracle checkout HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

This validation did not copy fleet45/fleet50/fleet51 conclusions. Static source was read with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; runtime behavior was measured with the exact fleet52 manifest binary. Older artifacts were used only as defect hypotheses and byte-comparison baselines.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`
- Binary launched: `/tmp/dshcentralrel-target/release/dsh`
- Manifest `candidate_commit`: `c9ff5b7565c004d124b2c523119c712b01256938` (exact match: `True`)
- Manifest `built_at`: `2026-11-29T09:59:45.796335+00:00`
- Runtime binary verified before launch at: `2026-11-29T10:02:02Z`
- sha256: `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` (match: `True`)
- size: `58411904` (match: `True`)
- Launched `/tmp` binary mtime: `2026-11-29T09:59:05.929641Z`; fleet52 copied `dsh` mtime: `2026-11-29T09:59:45.547286Z`; both have the exact manifest sha256/size. `dsh-gpui` was also hash/size verified in `binary-freshness.json` but not launched.
- Runtime lock: `/tmp/dsh52-runtime-lock`; measurement acquired after `75.209`s with owner text:
  ```
lane=workspace-ownership-race
pid=30882
acquired=2026-11-29T10:03:18Z

  ```
- Host A launch/ready: `2026-11-29T10:03:18Z` / `2026-11-29T10:03:19Z`
- Host B launch/ready: `2026-11-29T10:03:19Z` / `2026-11-29T10:03:20Z`
- Host A SIGKILL measurement point: `2026-11-29T10:03:20Z`
- Host C launch/ready: `2026-11-29T10:03:20Z` / `2026-11-29T10:03:22Z`
- Runtime finished/cleanup: `2026-11-29T10:03:22Z`; `/tmp/dsh52-workspace-ownership-race-runtime` was absent after cleanup.
- Screenshot time: not applicable. This lane used desktop-host HTTP unary endpoints; no GUI screenshot was part of the ownership/write-handle probe.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness` (the TypeScript oracle runtime repository); the measured native binary was the exact fleet52 manifest binary.
- Caveat: host logs contain legacy agent-preset payload warnings because the shared legacy payload cache metadata still references an older fleet50 temporary root. No cache files were modified or copied. The measured native direct endpoints remained reachable; treat runtime passes as endpoint/persistence evidence, not full-profile agent execution evidence.

## Runtime matrix

| Probe | Oracle expectation | Observed at exact candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795946598`; no errors | **PASS** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-b980a64f-d17e-49e9-9547-231a9ad2834d`, not the held id | **PASS limited** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, details `{}`, message “already owned by an active write handle” | **FAIL** |
| Owner rename | Owning process can append title | Host A rename returned `seq: 0`, `title: "owner rename"` | **PASS** |
| Foreign write durability | Foreign rename must not enter durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795946598` | **PASS** |
| Session-list duplication | Held id appears once | `held_occurrences: 1` | **PASS** |
| Cold/live projection identity | Distinct sessions never share projection cells | Minted blank title changed from `null` to `"owner rename"` after the held projection read; minted `asOfSeq` remained `-1`; the minted session-list row also displayed `"owner rename"` | **FAIL** |

Machine-readable matrix: `pass-fail-matrix.json`. Complete request/response evidence: `runtime-result.json`.

## Oracle references

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:321-380`: observation/claim/resume flow; `StartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: blankness is rechecked pre-publication under the acquired writer.
- `packages/api/session-controller/src/commands.ts:120-158`: create delegates to `agents.createSession`.
- `packages/api/session-controller/src/commands.ts:202-218`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:200-202`: `SessionAlreadyOwnedError` maps to `session/writer-held` with `sessionId`.
- `packages/core/agent/src/index.ts:182-205`: creation/resume is rollback-covered; failure rejects after scope and acquired write-handle cleanup finish.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: write-open failure releases lease and in-process claim before propagating failure.
- `packages/session/session-persistence-jsonl/src/lease.ts:90-134`: nonblocking exclusive kernel lock plus inode/dev verification; close releases the lock.
- `packages/session/session-projection/src/index.ts:238-253` and `838-854`: per-session projection cells are keyed by Session object identity (`WeakMap`), not a reusable numeric token.

## Exact-candidate static evidence

Full numbered excerpts are in `candidate-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`; mechanical hash comparisons are in `static-analysis.json`.

### Correct assembled plane exists and is installed

- `rust/apps/web/src/backend.rs:2563-2572` composes `NativeSessionComposition` and captures `composition.command_port`.
- `backend.rs:2619` installs `SessionCommandServing::new(command_port)`.
- `rust/crates/api/session-controller/src/units/u002/composition.rs:236-292` assembles host, agents, commands, and command port.
- `u002/commands.rs:281-337` delegates create to `agents.create_session`.
- `u002/commands.rs:396-418` resolves an Agent before rename.
- `u002/agent.rs:758-762` maps `AlreadyOwned` to `session/writer-held` with `sessionId`.

### Production unary create/rename bypass that plane

- `backend.rs:5328-5337` registers `session/create` directly to `backend.session_create`.
- `backend.rs:5354-5363` registers `session/rename` directly to `backend.session_rename`.
- `backend.rs:4110-4251` implements create directly. The writer is created at `backend.rs:4214-4218` and flushed at `backend.rs:4219-4222`; no Agent activation/pre-publication setup occurs.
- `backend.rs:4253-4285` implements rename through direct `append_events`.
- `backend.rs:3095-3099` cold-resumes direct writes and maps resume failure to `session/unavailable`.
- Hash comparison: `resolve_session_create`, `session_create`, `session_rename`, and `append_events` are byte-identical to fleet51. `resolve_session_create`/`session_create` remain byte-identical to fleet45; the rename/append difference from fleet45 is the earlier authoritative-seq/projection change, not ownership resolution.

### Write-handle rollback gaps

- `rust/crates/session/session-persistence/src/runtime.rs:482-490` `detach_without_close` unobserves/removes attachment state but does not close the writer.
- `runtime.rs:538`, `582`, and `623` use it on registration failure.
- `runtime.rs:503-542` and `593-626` byte-match fleet45/fleet51 for create/resume publication.
- `u002/live.rs:852-900` activation failure detaches projection/session state and drops preset binding, but no completed persistence writer close/lease rollback is awaited before failure visibility.
- `backend.rs:4219-4222` explicit post-publication flush failure propagates after `runtime.create_session` without rollback close/detach.

### Blankness recheck timing

- `backend.rs:4076-4097` resumes the cold session, rechecks `turn/start` only after write acquisition, and returns a minted replacement without closing the newly acquired writer.
- `u002/agent.rs:584-594` awaits `host.resume_agent(...)`; only after an Agent returns does `u002/agent.rs:597-603` call `host.is_blank`.
- `u002/live.rs:1093-1139` resumes persistence then activates through `activate_session`.
- `u002/live.rs:852-900` attaches projection/session state and activates/publishes before returning the facade.
- The oracle instead rechecks blankness inside pre-publication `reuseSetup` (`agent.ts:404-412`).

### Kernel lease primitive is close to oracle

- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1105-1164` opens `session.lock`, performs nonblocking exclusive `flock`, verifies inode/device identity, and unlocks on `Drop`.
- This explains the passing SIGKILL/relaunch probe.

### Projection token aliasing

- `backend.rs:2594-2596` initializes backend-owned cold projection tokens from an AtomicU64 initialized at 1; `backend.rs:2708-2719` allocates stable tokens per cold session id.
- `rust/crates/session/session-projection/src/integration.rs:170-181` and `260-264` independently allocate live attachment tokens from an AtomicU64 initialized at 1.
- `rust/crates/session/session-projection/src/units/u038a/mod.rs:1298-1304` converts the numeric token to the session key; `u038a/mod.rs:1184-1199` reuses/creates cells under that key.
- Therefore live token 1 and cold token 1 for different Session objects alias one projection cell. Oracle cells are object-identity keyed.

## Defect classification and reproduction

### D1 — production `session/create` bypasses the Agent-ownership command plane

- Fleet45 overlap: **residual**.
- Severity: high.
- Reproduction: inspect the unary registration/call path or invoke `session/create`; behavior is completed by direct backend persistence logic rather than the oracle command controller.
- Evidence refs: `backend.rs:5328-5337`, `4110-4251`, `4214-4222`; correct plane refs above.

### D2 — production `session/rename` does not resolve the owner and returns the wrong writer-held error

- Fleet45 overlap: **residual**; dynamically reconfirmed at exact fleet52 binary.
- Severity: high.
- Runtime reproduction: Host A held `wo-held-1795946598`; Host B called `session/rename`. Observed `session/unavailable`, details `{}`. Oracle expected `session/writer-held` with `{"sessionId":"wo-held-1795946598"}`.
- Positive narrowing evidence: the foreign write was correctly rejected and did not enter the durable log. This is an ownership-routing/error-contract defect, not a successful foreign write.

### D3 — write-handle rollback is incomplete on creation/resume/activation failure

- Fleet45 overlap: **residual** static race/fault defect.
- Severity: high.
- Reproduction interleaving: acquire/materialize the write attachment, then fail explicit flush, live registration, preset binding, or activation before ownership transfer. Candidate removes/detaches local state or propagates post-publication failure instead of completing write-handle close/lease/claim rollback before failure visibility.
- No fault injection was run; exact target blocks are byte-identical to fleet45/fleet51.

### D4 — blankness/turn-start recheck occurs after write acquisition or Agent activation

- Fleet45 overlap: **residual**.
- Severity: medium-high.
- Reproduction interleaving: a create contender passively observes a blank cold session; before write acquisition, another owner appends `turn/start` and closes. Oracle rechecks blankness pre-publication and rolls back the acquired writer before minting. Candidate direct `resolve_session_create` resumes/materializes the prior session at `backend.rs:4076-4078`, rechecks only afterward, and returns a minted id at `4084`/`4089`/`4096` without closing that writer. The assembled u002 controller also activates/publishes first and only then checks blankness.

### D5 — cold/live projection token namespaces alias across distinct sessions

- Fleet45 overlap: not a fleet45 defect; fleet50 newly observed this pre-existing latent issue. At this candidate it is **residual** and dynamically reconfirmed.
- Severity: medium-high.
- Runtime reproduction: after relaunch, Host C read minted blank `session-b980a64f-d17e-49e9-9547-231a9ad2834d` projections: title `null`, `asOfSeq` `-1`. It then read held `wo-held-1795946598` projections: title `"owner rename"`, `asOfSeq` `0`. A second minted read returned title `"owner rename"` while `asOfSeq` remained `-1`.
- The exact mutation is recorded in `runtime-result.json` under `projection_alias_assessment`; `session_list_after_relaunch` also shows the wrong title on the minted row.

## What is fixed/working at exact candidate

- Same-process concurrent create duplication: runtime pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: runtime pass.
- Foreign rename is not committed: runtime pass.
- Owner rename persists exactly once with authoritative seq: runtime pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: runtime pass.
- Kernel lease primitive mechanically matches the oracle closely (`flock` + inode/dev verification).

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no branch switches. No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied. Artifacts are small text/JSON logs and source excerpts only. Temporary runtime state was removed.
