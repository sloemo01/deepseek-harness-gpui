# workspace-ownership-race — fleet57 central4265 validation

Generated: `2026-11-29T14:02:58Z`
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`
Immediate complete baseline revalidated against: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` clean=`True`

## Verdict

5 active ownership/write-handle defects remain residual at exact 4265dcae; all relevant Rust ownership/persistence/controller files are byte-identical to immediate fleet56 baseline 71192ad, and oracle comparison remains mechanically mismatched. Runtime duplicate prevention and abrupt-relaunch blank recovery pass, but cross-process rename still returns session/unavailable instead of oracle session/writer-held. Fleet56 fixed projection token collision remains fixed.

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built_at `2026-11-29T13:44:49.602918+00:00`.
- Verified `/Users/devin/dsh-fleet57-runtime/dsh`: sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, sha match `True`, size match `True`, mtime `2026-11-29T13:44:49.457772+00:00`, mtime match `True`.
- Verified `/Users/devin/dsh-fleet57-runtime/dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, sha match `True`, size match `True`, mtime `2026-11-29T13:44:49.500071+00:00`, mtime match `True`.
- Independent verification time: `2026-11-29T13:49:44Z`.
- Runtime status: `completed`; lock evidence: `{"acquired": true, "checked_at": "2026-11-29T14:02:00Z", "owner_observed_or_written": "lane=workspace-ownership-race\npid=31374\nacquired=2026-11-29T14:02:00Z\n", "path": "/tmp/dsh57-runtime-lock", "waited_seconds": 57.044655084609985}`.
- Launch times: `{"launch_a": {"launched_at": "2026-11-29T14:02:00Z", "ready_at": "2026-11-29T14:02:14Z", "url": "http://127.0.0.1:60297"}, "launch_b": {"launched_at": "2026-11-29T14:02:14Z", "ready_at": "2026-11-29T14:02:16Z", "url": "http://127.0.0.1:60307"}, "launch_c": {"launched_at": "2026-11-29T14:02:16Z", "ready_at": "2026-11-29T14:02:18Z", "url": "http://127.0.0.1:60311"}}`.
- Screenshot time: none / not applicable; serialized loopback API/ownership probe, no GUI surface driven.

## Runtime check outcomes

| check | result |
|---|---|
| `binary freshness exact candidate 4265dcae` | pass |
| `same-process concurrent duplicate prevention` | pass |
| `cross-process create mints replacement while writer held` | pass |
| `cross-process rename writer ownership error shape` | fail |
| `owner rename commits` | pass |
| `recovery after abrupt relaunch reuses prior blank` | pass |
| `foreign rename not committed; owner rename committed once` | pass |
| `relaunch list has single held row` | pass |
| `replacement title is oracle null` | pass |
| `replacement title not contaminated by held rename` | pass |

Important runtime observations:

- Initial create: `{"agentPreset": "standard", "sessionId": "wo-held-1795960920"}`.
- Same-process concurrent duplicate prevention: `{"all_initial_id": true, "distinct_ids": ["wo-held-1795960920"], "errors": [], "ids": ["wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920", "wo-held-1795960920"], "response_count": 8}`.
- Cross-process create assessment: `{"error_code": null, "is_error": false, "minted_replacement_expected": true, "returned_session_id": "session-9d2e6d97-b638-4880-b432-28715f303b52", "reused_held_session": false}`.
- Cross-process rename: `{"__remote_error__": {"code": "session/unavailable", "details": {}, "message": "session \"wo-held-1795960920\" is already owned by an active write handle"}}`; oracle expects `session/writer-held` with `sessionId`.
- Relaunch reclaim: `{"error_code": null, "is_error": false, "returned_session_id": "wo-held-1795960920", "reused_prior_blank": true}`.
- Event/list assessments: `{"cross_process_rename_occurrences": 0, "owner_rename_occurrences": 1, "turn_start_occurrences": 0}`, `{"held_occurrences": 1, "ids_containing_suffix": ["wo-held-1795960920"]}`.

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`. Host stderr logs, when present, contain dynamic client-module composition warnings; the probe does not drive GUI/client modules and those warnings are not ownership evidence.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. Every Rust fact was obtained with `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>`; the mutable parent checkout was not used as candidate source. `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, and `oracle-excerpts.txt` contain small exact excerpts. `backend-fleet56-to-candidate.diff` and the diffstat are empty for the relevant files because every ownership/persistence/session-controller file examined is byte-identical to the immediate fleet56 baseline. That is exact-current mechanical evidence, not copied staleness.

Key exact-candidate facts:

1. `rust/apps/web/src/backend.rs:5725-5734` registers `session/create` to `backend.session_create`; `backend.rs:4356-4520` directly resolves/reuses/creates through persistence `create_session_with_seed` and `flush_session` (`4471-4492`). The correct controller exists and is installed (`backend.rs:2715-2784`) but is not called by create. Oracle `packages/api/session-controller/src/commands.ts:120-158` delegates to `agents.createSession`.
2. `rust/apps/web/src/backend.rs:5751-5760` registers `session/rename` to `backend.session_rename`; `backend.rs:4523-4554` appends directly, and `backend.rs:3338-3345` maps writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
3. `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet56. `detach_without_close` at `runtime.rs:482-490` is still used after registration failure at `runtime.rs:534-540` and `runtime.rs:619-624`; it bypasses the JSONL close path that releases handle bookkeeping (`storage.rs:674-731`, `storage.rs:931-956`).
4. `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, `u003/host.rs`, persistence runtime/storage, and projection integration are byte-identical to fleet56. Thus rollback, blankness-ordering, and resume-error evidence is exact-current evidence.
5. Projection identity remains fixed mechanically: `backend.rs:2951-2967` uses `self.projections.allocate_facade_token()` for stable cold tokens; `integration.rs:193-195,264-270` uses the same allocator for live attachments.

## Active defects

### WOR-CAND-001 — Production session/create still bypasses the assembled Agent-ownership command plane (high, residual)

- fleet45/fleet56 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4356-4520`, `rust/apps/web/src/backend.rs:4471-4492`, `rust/apps/web/src/backend.rs:5725-5734`, `rust/apps/web/src/backend.rs:2715-2784`, `rust/crates/api/session-controller/src/units/u002/commands.rs:279-338`, `rust/crates/api/session-controller/src/units/u002/composition.rs:97-136`, `rust/crates/api/session-controller/src/units/u003/host.rs:33-42`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:120-158`, `packages/api/session-controller/src/agent.ts:213-233`, `packages/api/session-controller/src/agent.ts:332-380`.
- Evidence: Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5725-5734. The implementation resolves/reuses and then directly calls persistence create_session_with_seed plus flush_session at backend.rs:4356-4520, especially 4471-4492. The assembled controller exists and is installed at backend.rs:2715-2784, and commands.rs delegates to agents.create_session, but production create never uses it. backend.rs and all ownership controller files are byte-identical to the immediate fleet56 baseline.
- Reproduction: Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.
- Runtime evidence: `No-fault create/duplicate probes pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.`

### WOR-CAND-002 — Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error (high, residual)

- fleet45/fleet56 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:3338-3345`, `rust/apps/web/src/backend.rs:4523-4554`, `rust/apps/web/src/backend.rs:5751-5760`, `rust/crates/api/session-controller/src/units/u002/commands.rs:395-414`, `rust/crates/api/session-controller/src/units/u002/agent.rs:751-762`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:202-210`, `packages/api/session-controller/src/agent.ts:194-201`.
- Evidence: Exact unary registration awaits backend.session_rename at backend.rs:5751-5760. That path appends through append_events; foreign writer acquisition failure from resume_session is mapped to session/unavailable at backend.rs:3338-3345. The assembled command plane first resolves the owner, and agent.rs maps AlreadyOwned to session/writer-held with sessionId.
- Reproduction: With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects session/writer-held with sessionId and no commit; candidate returns session/unavailable even while its message says the session is already owned by an active write handle.
- Runtime evidence: `{"__remote_error__": {"code": "session/unavailable", "details": {}, "message": "session \"wo-held-1795960920\" is already owned by an active write handle"}}`

### WOR-CAND-003 — Write-handle rollback remains incomplete on creation/resume/activation failure (high, residual)

- fleet45/fleet56 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4484-4492`, `rust/crates/session/session-persistence/src/runtime.rs:482-490`, `rust/crates/session/session-persistence/src/runtime.rs:534-540`, `rust/crates/session/session-persistence/src/runtime.rs:619-624`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:931-956`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`.
- Oracle refs: `packages/core/agent/src/index.ts:182-195`, `packages/session/session-persistence-jsonl/src/index.ts:514-557`, `packages/session/session-persistence-jsonl/src/lease.ts:118-134`.
- Evidence: session-persistence runtime.rs and JSONL storage.rs are byte-identical to the immediate fleet56 baseline. Registration failure still calls detach_without_close at runtime.rs:538 and 623; dropping the queue sender lets the worker exit without the close body, so close_body/release_handle at storage.rs:674-731 and 931-956 is bypassed. Direct create propagates flush failure after publication at backend.rs:4484-4492 without rollback.
- Reproduction: Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.
- Runtime evidence: `Not forceable through no-fault public probes; exact-source static race/fault defect.`

### WOR-CAND-004 — Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller (medium-high, residual-latent)

- fleet45/fleet56 overlap: residual-latent / residual-latent.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:582-602`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`, `rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:367-372`, `packages/api/session-controller/src/agent.ts:404-412`.
- Evidence: u002/agent.rs and u002/live.rs are byte-identical to the immediate fleet56 baseline. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.
- Reproduction: Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.
- Runtime evidence: `Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.`

### WOR-CAND-005 — Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held (high, residual)

- fleet45/fleet56 overlap: stale validation-merge evidence; residual at direct central / residual.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:275-303`, `rust/crates/api/session-controller/src/units/u002/agent.rs:751-762`, `rust/crates/api/session-controller/src/units/u002/composition.rs:180-206`, `rust/apps/web/src/backend.rs:4557-4577`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:181-201`.
- Evidence: u002/agent.rs is byte-identical to the immediate fleet56 baseline. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.
- Reproduction: Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.
- Runtime evidence: `Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.`

## Fixed/changed fleet56 defect

### WOR-CAND-006 — Cold/live projection token-space collision (fixed remains fixed)

The exact candidate allocates cold backend facade tokens and live facade tokens from SessionProjectionRuntime.allocate_facade_token. Runtime replacement projection title remained null and was not contaminated by the held session rename.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: `["cross-process rename writer ownership error shape", "production create command-plane wiring", "production rename command-plane wiring", "write-handle rollback", "blankness veto ordering", "resume failure winner recheck"]`. Blocked rows: `[]`.

## Scope and cleanup

No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Runtime temporary state `/tmp/dsh57-workspace-ownership-race-runtime` is removed by the harness after shutdown. Artifact files are JSON, logs, small scripts, empty/small diffs, and source excerpts only; no binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied.
