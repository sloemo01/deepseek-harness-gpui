# fleet44 `workspace-ownership-race` evidence

Candidate under validation: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`central26c6` integrated candidate). Validation was evidence-only; no product source, branch, commit, or PR was changed.

## Verdict

**FAIL — 4 defects.** The simple externally visible duplicate/relaunch cases now pass at runtime, but writer ownership is not oracle-correct:

1. production `session/create` bypasses the assembled Agent-ownership command plane;
2. production `session/rename` bypasses owner resolution and returns the wrong cross-process ownership error (`session/unavailable`, dynamically confirmed; oracle requires `session/writer-held`);
3. write-handle rollback is incomplete when creation/resume/activation/flush fails;
4. even the correct Rust controller checks blankness only after Agent activation/publication, while the oracle rechecks blankness pre-publication under the acquired writer.

Fleet40 overlap: **no direct fleet40 defect artifact covered this lane's create/rename ownership routing.** `fleet40-b94d86436/sync-session-multiclient/result.json` had a `pass-static` note for writer-conflict mapping because the `u002` mapping exists. That conclusion is stale/incomplete at this candidate: the mapping does exist, but the production rename endpoint does not reach it. The defects here are therefore classified as **newly identified at candidate** rather than copied fleet40 conclusions.

## Runtime evidence

Artifacts:

- raw machine-readable runtime output: `runtime-result.json`
- runtime harness: `runtime_validate.py`
- host logs: `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log`
- binary manifest copy: `build-manifest-copy.json`
- exact commands: `commands.txt`

Freshness and serialization:

- Manifest/binary candidate commit: exact match, `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
- Binary: `/Users/devin/dsh-fleet44-runtime/dsh`.
- Manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`.
- Verified sha256: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`; size `59587392`; both exact manifest matches.
- Hash verification time: `2026-11-29T05:43:22Z`.
- Runtime lock `/tmp/dsh44-runtime-lock` acquired legitimately by validator pid `94494` at `2026-11-29T05:44:05Z` after 43.0s in the final attempt; it was released before another lane acquired it at `2026-11-29T05:44:12Z`.
- Host A launch/ready: `05:44:05Z`/`05:44:07Z`; Host B `05:44:07Z`/`05:44:10Z`; Host C `05:44:10Z`/`05:44:12Z`.
- Mutable runtime state `/tmp/dsh44-workspace-ownership-race-runtime` was removed. No lane process matching that root remained after cleanup.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness` (the TypeScript oracle runtime repository); the measured native binary itself was the exact manifest-described candidate binary.

Operational note: an earlier first lock acquisition by this same lane was interrupted while the harness was being corrected before measurement. Its host process tree was killed, no calls/results from it were used, and the final clean run above is the only runtime evidence reported.

### Runtime pass/fail matrix

| Probe | Oracle expectation | Observed at candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795931045`; no errors | **PASS runtime** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-c0d6d26c-2ea3-40d5-b5a0-0ffa4b874576`, not the held id | **PASS runtime** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, message “already owned by an active write handle”, details `{}` | **FAIL runtime** |
| Owner rename | Owning process can append title | Host A rename returned `seq:0`, `title:"owner rename"` | **PASS runtime** |
| Cross-process write does not commit | Foreign rename must not appear in durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS runtime** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795931045` | **PASS runtime** |
| Session list duplication | Held id appears once | `held_occurrences: 1`; minted contender appeared as a separate id as expected | **PASS runtime** |

These runtime passes do not clear the static lifecycle defects below: the tested path is the simple no-fault path, while the oracle contract also covers ownership-aware Agent publication and rollback under races/failures.

## Oracle references

### Create/duplicate/ownership contract

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, and minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:333-380`: observe/claim flow; resume uses `reuseSetup`; `ApiSessionStartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: **pre-publication** setup rechecks blankness and records preset selection before publication.
- `packages/api/session-controller/src/commands.ts:120-158`: `SessionCommandController.create` delegates to `agents.createSession`.

### Rename/writer-held contract

- `packages/api/session-controller/src/commands.ts:202-218`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:187-209`, especially `200-202`: `SessionAlreadyOwnedError` maps to `RemoteError('session/writer-held', ..., { sessionId })`.

### Write lease/lifecycle contract

- `packages/session/session-persistence-jsonl/src/lease.ts:90-115`: nonblocking exclusive kernel lock plus inode/dev verification.
- `packages/session/session-persistence-jsonl/src/lease.ts:118-134`: release by closing the descriptor; lock file is not removed.
- `packages/core/agent/src/index.ts:182-195`: agent creation/resume is rollback-covered; acquired write handle cleanup completes before failure is visible.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: existing-session write open claims in-process ownership, acquires the kernel lease, and releases the claim/lease on open failure.

## Candidate exact-commit static evidence

All Rust references below were read with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>`, not from the mutable parent checkout. Small exact excerpts are in `excerpts/`.

### Correct assembled plane exists but is bypassed

The correct Rust production command plane exists:

- `rust/crates/api/session-controller/src/units/u002/composition.rs:1-10` explicitly says the desktop Host and web backend instantiate this production command root.
- `composition.rs:95-120` exposes `CommandPortAdapter.create`, delegating to `SessionCommandController.create`.
- `commands.rs:302-343` delegates create to `agents.create_session`.
- `commands.rs:417-425` resolves an Agent before rename.
- `agent.rs:794-818` maps `AlreadyOwned` to `session/writer-held`.

But generated production endpoints bypass that plane:

- `rust/apps/web/src/backend.rs:5419-5428` registers `session/create` directly to `backend.session_create`.
- `backend.rs:5429-5438` registers `session/rename` directly to `backend.session_rename`.
- `backend.rs:4418-4559` implements create directly with `runtime.create_session` plus `flush_session`; it never activates/publishes an Agent or runs oracle setup.
- `backend.rs:4561-4578` implements rename directly through `append_events`; it never resolves an owning Agent.
- `backend.rs:3467-3502` cold-resumes and flushes direct writes; resume failure is mapped to `session/unavailable` at `3476-3482`.

### POSIX lease primitive itself is close to oracle

- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1075-1144` opens `session.lock`, calls nonblocking exclusive `flock`, and verifies inode/device identity. This matches the oracle's essential kernel ownership mechanism and explains the successful relaunch result.

### Blankness is checked after activation/publication

- `rust/crates/api/session-controller/src/units/u002/agent.rs:620-640` awaits `host.resume_agent(...)`; only after it returns an Agent does it call `host.is_blank(&agent)` and decide to mint a replacement.
- `rust/crates/api/session-controller/src/units/u002/live.rs:1121-1144` resumes persistence then activates the session.
- `live.rs:880-920` `activate_session` attaches/publishes in the live registries.

By contrast, the oracle checks blankness inside pre-publication setup (`agent.ts:404-412`). A writer that became nonblank after observation but before acquisition can therefore be activated/published in Rust even though the response subsequently mints a replacement.

### Write-handle rollback gaps

- `backend.rs:4522-4531`: production create registers/materializes a live session through `runtime.create_session`, then explicit `flush_session` can fail; there is no rollback close/detach of the writer attachment.
- `rust/crates/session/session-persistence/src/runtime.rs:534-540` and `619-624`: registration failure uses `detach_without_close` and returns, leaving the attachment worker/write handle alive rather than closing it.
- `u002/live.rs:898-927`: activation failure removes host-side session/projection state and drops preset binding, but does not close the persistence attachment/write lease.

The oracle lifecycle explicitly requires rollback-covered cleanup of the acquired write handle (`packages/core/agent/src/index.ts:182-195`).

## Defects

### D1 — production `session/create` bypasses the Agent-ownership command plane

- **Classification:** new/no direct fleet40 overlap; integration defect at exact candidate.
- **Severity:** high.
- **Evidence:** `backend.rs:5419-5428` direct registration; `backend.rs:4418-4559` direct runtime create/flush; correct plane exists at `u002/composition.rs:95-120` and `u002/commands.rs:302-343`.
- **Oracle mismatch:** oracle `session.create` must go through `agents.createSession` and its ordered claim/setup/publication lifecycle (`agent.ts:213-233`, `commands.ts:120-158`).
- **Reproduction:** inspect the exact endpoint registration and call path, or invoke `session/create` as in `runtime-result.json`: the operation is completed by the backend's direct `runtime.create_session` path without Agent activation. The simple no-fault external duplicate behavior passes, which makes this an ownership/lifecycle integration defect rather than a simple duplicate regression.

### D2 — production `session/rename` does not resolve the owner and returns the wrong writer-held error

- **Classification:** new/no direct fleet40 overlap; dynamically confirmed residual behavior at candidate.
- **Severity:** high.
- **Evidence:** `backend.rs:5429-5438` direct registration; `backend.rs:4561-4578` direct append; `backend.rs:3476-3482` maps cold write-resume failure to `session/unavailable`.
- **Runtime reproduction:** with Host A holding writer ownership for `wo-held-1795931045`, Host B called `session/rename` for that id. Observed error: `session/unavailable`, details `{}`. Oracle expected: `session/writer-held` with `{ sessionId }`.
- **Positive evidence:** the write itself was correctly rejected; the foreign title did not enter the durable log. This is an error-contract/ownership-routing defect, not a successful foreign write.

### D3 — write-handle rollback is incomplete on creation/resume/activation failure

- **Classification:** new/no direct fleet40 overlap; static race/fault defect at candidate.
- **Severity:** high.
- **Evidence:** `backend.rs:4522-4531`, `session-persistence/src/runtime.rs:534-540` and `619-624`, `u002/live.rs:898-927`.
- **Oracle mismatch:** creation/resume setup failure must close the acquired write handle before the failure becomes visible.
- **Reproduction interleaving:** begin creation/resume and acquire or materialize the write attachment, then fail explicit flush, live registration, preset binding, or agent activation before ownership is transferred. The candidate removes/detaches local maps in some paths but does not close the persistence writer; the attachment worker and kernel lease can survive until process teardown. This race is not forceable through the public no-fault runtime probes used here, so it is static rather than dynamically reproduced.

### D4 — blankness recheck occurs after Agent activation/publication

- **Classification:** new/no direct fleet40 overlap; static race defect in the correct Rust controller as well as the bypassed production path.
- **Severity:** medium-high.
- **Evidence:** `u002/agent.rs:620-640` checks `host.is_blank` only after `resume_agent`; `u002/live.rs:880-920` activates/publishes inside `activate_session`.
- **Oracle mismatch:** `reuseSetup` rechecks blankness pre-publication and throws `ApiSessionStartedSinceObserved` before the Agent is visible (`agent.ts:404-412`).
- **Reproduction interleaving:** observe a blank cold session; before this process acquires its writer, a prior owner appends `turn/start` and closes. Resume then acquires the now-nonblank session. Oracle vetoes inside pre-publication setup and rolls back; Rust activates/publishes first and only then decides to mint a replacement, leaving a transiently/incorrectly live nonblank Agent.

## What is fixed/working at candidate

- Same-process concurrent create duplication: runtime pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: runtime pass.
- Foreign rename is not committed: runtime pass.
- Owner rename persists exactly once: runtime pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: runtime pass.
- Kernel lease primitive mechanically matches the oracle closely (`flock` + inode/dev verification).

## Cleanup/artifact discipline

- No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied into the artifact directory.
- `host-*.stderr.log` files are small text logs; `runtime-result.json` contains only JSON metadata and endpoint responses.
- `/tmp/dsh44-workspace-ownership-race-runtime` is absent after cleanup.
- The runtime lock was released; a different lane legitimately owns it now.
