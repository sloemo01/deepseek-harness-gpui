# workspace-ownership-race — fleet60 centrald6e2 validation

Generated: `2026-11-29T15:48:36Z`
Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
Immediate complete baseline revalidated against: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b` (fleet59 was incomplete and not used as proof)
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` clean=`True`

## Verdict

5 active ownership/write-handle defects remain residual at exact d6e23593. Exact mechanical comparison against complete fleet58 baseline 725e33f shows all production ownership/write-handle regions unchanged: the only backend.rs diff is settings-test copy below the production regions, the one session-controller composer diff only adds scope_key to the pre-step invocation, and the ownership controller/persistence/projection files are byte-identical. Runtime duplicate prevention and abrupt-relaunch blank recovery pass, but cross-process rename still returns session/unavailable instead of oracle session/writer-held. The previously fixed projection token collision remains fixed.

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, built_at `2026-11-29T15:20:18.665153+00:00`.
- Verified `/Users/devin/dsh-fleet60-runtime/dsh`: sha256 match `True`, size match `True`, actual mtime `2026-11-29T15:20:18.515532Z`, manifest mtime `2026-11-29T15:20:18.515532+00:00`, mtime match `True`. SHA-256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`.
- Verified `/Users/devin/dsh-fleet60-runtime/dsh-gpui`: sha256 match `True`, size match `True`, actual mtime `2026-11-29T15:20:18.576134Z`, manifest mtime `2026-11-29T15:20:18.576134+00:00`, mtime match `True`. SHA-256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`.
- Binary verification time before launch: `2026-11-29T15:35:04Z`; harness pre-launch `dsh` verification `2026-11-29T15:44:38Z`.
- Runtime status: `completed`; lock evidence: `{"acquired": true, "checked_at": "2026-11-29T15:45:21Z", "owner_observed_or_written": "lane=workspace-ownership-race\npid=59173\nacquired=2026-11-29T15:45:21Z\n", "path": "/tmp/dsh60-runtime-lock", "waited_seconds": 42.96435499191284}`.
- Launch times: `{"launch_a": {"launched_at": "2026-11-29T15:45:21Z", "ready_at": "2026-11-29T15:46:51Z", "url": "http://127.0.0.1:54029"}, "launch_b": {"launched_at": "2026-11-29T15:46:51Z", "ready_at": "2026-11-29T15:46:52Z", "url": "http://127.0.0.1:54039"}, "launch_c": {"launched_at": "2026-11-29T15:46:53Z", "ready_at": "2026-11-29T15:46:54Z", "url": "http://127.0.0.1:54043"}}`.
- Harness correction note: the first successful-run Host initially waited on a harness-created `.materialize.lock` cache-shadow symlink; the lane removed only that isolated symlink before any session/API measurement. Final `runtime_validate.py` excludes it. The measured interaction began only after Host readiness; see `commands.txt`.
- Screenshot time: none / not applicable; serialized loopback API/ownership probe, no GUI surface driven.

## Runtime check outcomes

| check | result | evidence |
|---|---|---|
| `binary freshness exact candidate d6e23593` | pass | manifest commit plus sha256/size/fractional-mtime matched for dsh and dsh-gpui |
| `same-process concurrent duplicate prevention` | pass | 8 concurrent creates; distinct ids ['wo-held-1795967121']; errors 0 |
| `cross-process create mints replacement while writer held` | pass | {"error_code": null, "is_error": false, "minted_replacement_expected": true, "returned_session_id": "session-c5ff83f3-44a2-4c63-9ded-0a431ddde54a", "reused_held_session": false} |
| `cross-process rename writer ownership error shape` | fail | {"__remote_error__": {"code": "session/unavailable", "details": {}, "message": "session \"wo-held-1795967121\" is already owned by an active write handle"}}; oracle expects session/writer-held with sessionId |
| `owner rename commits` | pass | {"seq": 3, "title": "owner rename"} |
| `recovery after abrupt relaunch reuses prior blank` | pass | {"error_code": null, "is_error": false, "returned_session_id": "wo-held-1795967121", "reused_prior_blank": true} |
| `foreign rename not committed; owner rename committed once` | pass | {"cross_process_rename_occurrences": 0, "owner_rename_occurrences": 1, "turn_start_occurrences": 0} |
| `relaunch list has single held row` | pass | {"held_occurrences": 1, "ids_containing_suffix": ["wo-held-1795967121"]} |
| `replacement title is oracle null` | pass | replacement session-c5ff83f3-44a2-4c63-9ded-0a431ddde54a title None, asOfSeq 2 |
| `replacement title not contaminated by held rename` | pass | replacement title None; held title 'owner rename' |

Important runtime observations:

- Initial create: `{"agentPreset": "standard", "sessionId": "wo-held-1795967121"}`.
- Same-process concurrent duplicate prevention: `{"all_initial_id": true, "distinct_ids": ["wo-held-1795967121"], "errors": [], "ids": ["wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121", "wo-held-1795967121"], "response_count": 8}`.
- Cross-process create assessment: `{"error_code": null, "is_error": false, "minted_replacement_expected": true, "returned_session_id": "session-c5ff83f3-44a2-4c63-9ded-0a431ddde54a", "reused_held_session": false}`.
- Cross-process rename: `{"__remote_error__": {"code": "session/unavailable", "details": {}, "message": "session \"wo-held-1795967121\" is already owned by an active write handle"}}`.
- Relaunch reclaim: `{"error_code": null, "is_error": false, "returned_session_id": "wo-held-1795967121", "reused_prior_blank": true}`.
- Events assessment: `{"cross_process_rename_occurrences": 0, "owner_rename_occurrences": 1, "turn_start_occurrences": 0}`.
- Session list assessment: `{"held_occurrences": 1, "ids_containing_suffix": ["wo-held-1795967121"]}`.

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`. Host stderr logs, when present, contain dynamic client-module composition warnings; the probe does not drive GUI/client modules and those warnings are not ownership evidence.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. Every Rust fact was obtained with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>`; the mutable parent checkout was not used as candidate source. `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, and `oracle-excerpts.txt` contain small exact excerpts. `backend-ownership-region-overlap.json` parses the zero-context backend diff and proves the exact production ownership/create/rename/registration/projection regions have no overlapping changed lines and unchanged same-line byte content. `full-diffstat-fleet58-to-candidate.txt` shows the broad post-fleet58 runtime/UI/docs changes; `ownership-related-diff-names.txt` shows only `backend.rs` and `u002/composer.rs` under the ownership-adjacent paths. The backend zero-context hunks are confined to test-only settings-copy lines 6882-6946, below every production ownership region, and `composer-fleet58-to-candidate.diff` only adds `scope_key` to the JS pre-step invocation. Every ownership controller/persistence/projection file in the comparison set is byte-identical to fleet58. This is exact-current mechanical evidence, not copied staleness.

Key exact-candidate facts:

1. `rust/apps/web/src/backend.rs:5852-5861` registers `session/create` to `backend.session_create` (direct call at 5858); `backend.rs:4309-4568` directly resolves/reuses/creates through persistence `create_session_with_seed` and `flush_session` (`4531-4539`). The correct controller exists and is installed (`backend.rs:2741-2812`) but is not called by create. Oracle `packages/api/session-controller/src/commands.ts:120-158` delegates to `agents.createSession`.
2. `rust/apps/web/src/backend.rs:5878-5887` registers `session/rename` to `backend.session_rename` (direct call at 5884); `backend.rs:4570-4601` appends directly, and `backend.rs:3384-3417` maps writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
3. `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet58. `detach_without_close` at `runtime.rs:482-490` is still used after registration failure at `runtime.rs:534-540`, `runtime.rs:580-584`, and `runtime.rs:619-624`; it bypasses the JSONL close path that releases handle bookkeeping (`storage.rs:674-731`, `storage.rs:931-956`).
4. `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, `u003/host.rs`, persistence runtime/storage, projection integration, and core agent live activation are byte-identical to fleet58. Thus rollback, blankness-ordering, and resume-error evidence is exact-current evidence.
5. Projection identity remains fixed mechanically: `backend.rs:3001-3012` uses `self.projections.allocate_facade_token()` for stable cold tokens; `integration.rs:193-195,264-270` uses the same allocator for live attachments.

## Active defects

### WOR-CAND-001 — Production session/create still bypasses the assembled Agent-ownership command plane (high, residual)

- fleet45/fleet58 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4309-4568`, `rust/apps/web/src/backend.rs:4531-4539`, `rust/apps/web/src/backend.rs:5852-5861`, `rust/apps/web/src/backend.rs:2741-2812`, `rust/crates/api/session-controller/src/units/u002/commands.rs:300-338`, `rust/crates/api/session-controller/src/units/u002/composition.rs:97-136`, `rust/crates/api/session-controller/src/units/u003/host.rs:33-42`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:120-158`, `packages/api/session-controller/src/agent.ts:213-233`, `packages/api/session-controller/src/agent.ts:332-380`.
- Evidence: Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5852-5861 (call at 5858). The implementation resolves/reuses and then directly calls persistence create_session_with_seed plus flush_session at backend.rs:4531-4539. The assembled controller exists and is installed at backend.rs:2741-2812, and commands.rs delegates to agents.create_session at commands.rs:313-322, but production create never uses it. The exact backend ownership regions have no overlap with post-fleet58 diff hunks and their same-line byte content is unchanged; the remaining controller/persistence files are byte-identical to fleet58.
- Reproduction: Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.
- Runtime evidence: `No-fault create/duplicate probes pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.`

### WOR-CAND-002 — Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error (high, residual)

- fleet45/fleet58 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:3384-3417`, `rust/apps/web/src/backend.rs:4570-4601`, `rust/apps/web/src/backend.rs:5878-5887`, `rust/crates/api/session-controller/src/units/u002/commands.rs:395-414`, `rust/crates/api/session-controller/src/units/u002/agent.rs:751-762`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:202-210`, `packages/api/session-controller/src/agent.ts:194-201`.
- Evidence: Exact unary registration awaits backend.session_rename at backend.rs:5878-5887 (call at 5884). That path appends through append_events at backend.rs:4592-4594; foreign writer acquisition failure from resume_session is mapped to session/unavailable at backend.rs:3386-3392. The assembled command plane first resolves the owner at commands.rs:397, and agent.rs maps AlreadyOwned to session/writer-held with sessionId at agent.rs:758-762.
- Reproduction: With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects session/writer-held with sessionId and no commit; candidate returns session/unavailable even while its message says the session is already owned by an active write handle.
- Runtime evidence: `{"__remote_error__": {"code": "session/unavailable", "details": {}, "message": "session \"wo-held-1795967121\" is already owned by an active write handle"}}`

### WOR-CAND-003 — Write-handle rollback remains incomplete on creation/fork/resume registration failure and direct-create flush failure (high, residual)

- fleet45/fleet58 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4531-4539`, `rust/crates/session/session-persistence/src/runtime.rs:482-490`, `rust/crates/session/session-persistence/src/runtime.rs:534-540`, `rust/crates/session/session-persistence/src/runtime.rs:580-584`, `rust/crates/session/session-persistence/src/runtime.rs:619-624`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:931-956`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`.
- Oracle refs: `packages/core/agent/src/index.ts:182-195`, `packages/session/session-persistence-jsonl/src/index.ts:514-557`, `packages/session/session-persistence-jsonl/src/lease.ts:118-134`.
- Evidence: session-persistence runtime.rs and JSONL storage.rs are byte-identical to the fleet58 baseline. Registration failure still calls detach_without_close at runtime.rs:538, 582, and 623; dropping the queue sender lets the worker exit without the close body, so close_body/release_handle at storage.rs:674-731 and 931-956 is bypassed. Direct create propagates flush failure after publication at backend.rs:4531-4539 without rollback.
- Reproduction: Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.
- Runtime evidence: `Not forceable through no-fault public probes; exact-source static race/fault defect.`

### WOR-CAND-004 — Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller (medium-high, residual-latent)

- fleet45/fleet58 overlap: residual-latent / residual-latent.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:582-602`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`, `rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120`, `rust/crates/core/agent/src/live.rs:1239-1254`, `rust/crates/core/agent/src/live.rs:1273-1282`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:367-372`, `packages/api/session-controller/src/agent.ts:404-412`.
- Evidence: u002/agent.rs, u002/live.rs, and core/agent live.rs are byte-identical to the fleet58 baseline. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates through live.rs:1097-1120, and core live.rs:1273-1282 registers before returning (live.rs:1239-1254 publishes Created after insertion). Oracle performs the blankness veto inside pre-publication reuseSetup.
- Reproduction: Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.
- Runtime evidence: `Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.`

### WOR-CAND-005 — Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held (high, residual)

- fleet45/fleet58 overlap: stale validation-merge evidence; residual at direct central / residual.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:275-303`, `rust/crates/api/session-controller/src/units/u002/agent.rs:751-762`, `rust/crates/api/session-controller/src/units/u002/composition.rs:180-206`, `rust/apps/web/src/backend.rs:4604-4621`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:181-201`.
- Evidence: u002/agent.rs is byte-identical to the fleet58 baseline. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.
- Reproduction: Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.
- Runtime evidence: `Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.`

## Fixed/changed defect

### WOR-CAND-006 — Cold/live projection token-space collision (fixed remains fixed)

The exact candidate allocates cold backend facade tokens and live facade tokens from SessionProjectionRuntime.allocate_facade_token. Runtime replacement projection title remained null and was not contaminated by the held session rename.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: `["cross-process rename writer ownership error shape", "production create command-plane wiring", "production rename command-plane wiring", "write-handle rollback", "blankness veto ordering", "resume failure winner recheck"]`. Blocked rows: `[]`.

## Scope and cleanup

No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Runtime temporary state `/tmp/dsh60-workspace-ownership-race-runtime` is removed by the harness after shutdown. Artifact files are JSON, logs, small scripts, source excerpts, and small source diffs only; no binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied.
