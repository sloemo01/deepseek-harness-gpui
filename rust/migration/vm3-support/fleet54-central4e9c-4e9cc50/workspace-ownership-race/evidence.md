# fleet54 workspace-ownership-race validation

Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (exact `git show` inspection; no branch checkout). Baseline comparator: fleet53 `6839679c8d6163bd9a392e397c242a1b385b661f` artifacts, treated only as prior evidence. TypeScript oracle: clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**FAIL — 5 active defects.** WOR-CAND-001 through WOR-CAND-005 remain residual at exact candidate 4e9cc501. WOR-CAND-006 (the fleet53 cold/live projection token collision) is fixed by the candidate's centralized facade-token allocator, stable backend cold tokens, live-facade preference, and exact regression coverage.

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, built at `2026-11-29T11:33:17.537254+00:00`.
- Verified binary: `/Users/devin/dsh-fleet54-runtime/dsh`; sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, manifest match `True`, size match `True`.
- Binary verification time: `2026-11-29T11:52:17Z`; independent verification transcript is `binary-verification.txt`.
- First runtime launch: `runtime-result-first-stale-payload-cache.json` launched at 2026-11-29T11:42:11Z after acquiring `/tmp/dsh54-runtime-lock` (wait 492.1128430366516s). That run is invalid as behavioral evidence because the shared legacy payload cache metadata was rooted in deleted `/tmp/dsh50-workspace-ownership-race-runtime`; every create failed before any session existed. This is harness/cache contamination, not counted as a candidate defect.
- Repaired lane-local harness setup uses symlinks plus a small rewritten cache metadata file under the lane temp dir, with no payload/node_modules copying. Final behavioral runtime status: `completed`; valid_for_behavior=`True`.
- Final launch times: `{"launch_a": {"launched_at": "2026-11-29T11:52:48Z", "ready_at": "2026-11-29T11:52:50Z", "url": "http://127.0.0.1:64299"}, "launch_b": {"launched_at": "2026-11-29T11:52:50Z", "ready_at": "2026-11-29T11:52:52Z", "url": "http://127.0.0.1:64326"}, "launch_c": {"launched_at": "2026-11-29T11:52:52Z", "ready_at": "2026-11-29T11:52:53Z", "url": "http://127.0.0.1:64330"}}`.
- No GUI screenshots were applicable: this is a loopback API/ownership probe. Runtime evidence is JSON plus host stderr logs.
- Lock owner/pid and wait are recorded in `runtime-result.json`; the harness removes `/tmp/dsh54-runtime-lock` only after killing its host process tree.

## Runtime check outcomes

| check | result |
|---|---|
| same_process_concurrent_duplicate_prevention | pass |
| cross_process_create_mints_replacement_while_writer_held | pass |
| cross_process_rename_error_shape | fail |
| owner_rename_commits | pass |
| recovery_after_abrupt_relaunch_reuses_prior_blank | pass |
| foreign_rename_not_committed_owner_rename_committed_once | pass |
| relaunch_list_has_single_held_row | pass |
| replacement_title_is_oracle_null | pass |
| replacement_title_not_contaminated | pass |

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. Key exact-candidate facts:

- `rust/apps/web/src/backend.rs:5437-5445` registers `session/create` to `backend.session_create`; `backend.rs:4189-4340` directly uses persistence `runtime.create_session`/`flush_session` instead of the assembled command controller. The correct controller exists (`commands.rs:281-337`) and is installed (`backend.rs:2698`) but is not called by create.
- `rust/apps/web/src/backend.rs:5463-5471` registers `session/rename` to `backend.session_rename`; `backend.rs:3163-3179` maps foreign writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
- `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, and `session-persistence/runtime.rs` are byte-identical to fleet53; rollback, blankness-ordering, and resume-error evidence is therefore current exact-candidate evidence, not copied staleness.
- Projection identity changed mechanically: `backend.rs:2783-2831` uses `self.projections.allocate_facade_token()` for stable cold tokens and prefers live facades; `integration.rs:193-195,264-270` uses the same allocator for live attachments. `backend.rs:8101-8146` is an exact regression test named `cold_catalog_projection_does_not_shadow_live_title_updates`.

## Active defects

### WOR-CAND-001 — Production session/create still bypasses the assembled Agent-ownership command plane (high, residual)

- Classification: fleet45/fleet53 overlap: residual / residual.
- Candidate refs: rust/apps/web/src/backend.rs:4189-4340, rust/apps/web/src/backend.rs:5437-5445, rust/apps/web/src/backend.rs:2698, rust/crates/api/session-controller/src/units/u002/commands.rs:281-337, rust/crates/api/session-controller/src/units/u002/composition.rs:97-136, rust/crates/api/session-controller/src/units/u003/host.rs:33-42.
- Oracle refs: packages/api/session-controller/src/commands.ts:120-158, packages/api/session-controller/src/agent.ts:213-233, packages/api/session-controller/src/agent.ts:332-380.
- Mechanical evidence: Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5437-5445. That implementation directly resolves/reuses or creates through persistence runtime.create_session plus flush_session at backend.rs:4189-4340. The correct controller is assembled at backend.rs:2698 and commands.rs:313-322 delegates to agents.create_session, but the production create registration never calls it.
- Runtime evidence: "No-fault create/duplicate probes can pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring."
- Reproduction: Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.

### WOR-CAND-002 — Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error (high, residual)

- Classification: fleet45/fleet53 overlap: residual / residual.
- Candidate refs: rust/apps/web/src/backend.rs:3163-3179, rust/apps/web/src/backend.rs:4343-4374, rust/apps/web/src/backend.rs:5463-5471, rust/crates/api/session-controller/src/units/u002/commands.rs:396-414, rust/crates/api/session-controller/src/units/u002/agent.rs:751-762.
- Oracle refs: packages/api/session-controller/src/commands.ts:202-210, packages/api/session-controller/src/agent.ts:194-201.
- Mechanical evidence: Exact unary registration still awaits backend.session_rename at backend.rs:5463-5471. That path appends through append_events; a foreign writer failure from resume_session is mapped to session/unavailable at backend.rs:3174-3178. The assembled command plane instead resolves the owner first and agent.rs:758-762 maps AlreadyOwned to session/writer-held with sessionId.
- Runtime evidence: {"check": "fail", "error_code": "session/unavailable", "error_details": {}, "error_message": "session \"wo-held-1795953168\" is already owned by an active write handle", "oracle_expected_error_code": "session/writer-held"}
- Reproduction: With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects rejection as session/writer-held with sessionId and no commit; the direct production path returns session/unavailable even while its message says the session is already owned by an active write handle.

### WOR-CAND-003 — Write-handle rollback remains incomplete on creation/resume/activation failure (high, residual)

- Classification: fleet45/fleet53 overlap: residual / residual.
- Candidate refs: rust/apps/web/src/backend.rs:4304-4312, rust/crates/session/session-persistence/src/runtime.rs:190-240, rust/crates/session/session-persistence/src/runtime.rs:482-490, rust/crates/session/session-persistence/src/runtime.rs:534-540, rust/crates/session/session-persistence/src/runtime.rs:619-624, rust/crates/api/session-controller/src/units/u002/live.rs:852-905.
- Oracle refs: packages/core/agent/src/index.ts:182-195, packages/session/session-persistence-jsonl/src/index.ts:514-557, packages/session/session-persistence-jsonl/src/lease.ts:118-134.
- Mechanical evidence: rust/crates/session/session-persistence/src/runtime.rs is byte-identical to fleet53 (sha256 360e2d58913ddd84e8fd42efc18551e4a710e9116b8247a5ffa54df8261e0913). Registration failure still calls detach_without_close; dropping the queue sender lets the worker break without QueueItem::Close, so handle.close/lease/claim rollback is not completed. Direct create likewise propagates flush failure after publication without rollback.
- Runtime evidence: "Not forceable through no-fault public probes; exact-source static race/fault defect."
- Reproduction: Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.

### WOR-CAND-004 — Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller (medium-high, residual-latent)

- Classification: fleet45/fleet53 overlap: residual-latent / residual-latent.
- Candidate refs: rust/crates/api/session-controller/src/units/u002/agent.rs:582-602, rust/crates/api/session-controller/src/units/u002/live.rs:852-905, rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120.
- Oracle refs: packages/api/session-controller/src/agent.ts:367-372, packages/api/session-controller/src/agent.ts:404-412.
- Mechanical evidence: u002/agent.rs and u002/live.rs are byte-identical to fleet53. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.
- Runtime evidence: "Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it."
- Reproduction: Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.

### WOR-CAND-005 — Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held (high, residual)

- Classification: fleet45/fleet53 overlap: new-at-direct-central; fleet45 validation-merge evidence stale / residual at direct central.
- Candidate refs: rust/crates/api/session-controller/src/units/u002/agent.rs:275-303, rust/crates/api/session-controller/src/units/u002/agent.rs:751-762, rust/crates/api/session-controller/src/units/u002/composition.rs:180-206, rust/apps/web/src/backend.rs:4381-4398.
- Oracle refs: packages/api/session-controller/src/agent.ts:181-201.
- Mechanical evidence: u002/agent.rs is byte-identical to fleet53. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.
- Runtime evidence: "Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass."
- Reproduction: Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.

## Fixed/changed fleet53 defect

### WOR-CAND-006 — Cold/live projection token-space collision (fixed)

- Candidate refs: rust/apps/web/src/backend.rs:2783-2831, rust/crates/session/session-projection/src/integration.rs:193-195, rust/crates/session/session-projection/src/integration.rs:264-270, rust/apps/web/src/backend.rs:8101-8146.
- Oracle refs: packages/session/session-title/src/index.ts:267-279, packages/session/session-title/tests/projection.spec.ts:35-39.
- Evidence: The candidate removed the independent backend token counter: live attachments and backend cold facades both allocate from SessionProjectionRuntime.allocate_facade_token, while projection_baseline_for_session/projection_hints_for_session prefer an attached live facade. Exact regression test cold_catalog_projection_does_not_shadow_live_title_updates covers the fleet53 shape.
- Runtime evidence: {"observed_as_of_seq": -1, "observed_replacement_title": null, "replacement_title_is_oracle_null": "pass", "replacement_title_not_contaminated": "pass"}

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: ["cross-process rename writer ownership error", "production create command-plane wiring", "production rename command-plane wiring", "write-handle rollback", "blankness veto ordering", "resume failure winner recheck"]. Blocked/invalid rows, if any: [].

## Notes on scope and cleanup

No product source was edited; no commits/pushes/PRs; no branch switching. Runtime temp `/tmp/dsh54-workspace-ownership-race-runtime` is removed by the harness. Artifact files are JSON, logs, small scripts, and source excerpts only; no binaries, node_modules, payload caches, target dirs, or large runtime state were copied.
