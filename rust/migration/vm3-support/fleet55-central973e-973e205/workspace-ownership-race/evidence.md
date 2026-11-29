# fleet55 workspace-ownership-race validation

Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (exact `git show` inspection; no branch checkout or product-source edit). Immediate baseline comparator: fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, treated as prior evidence only. TypeScript oracle: clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**FAIL — 5 active defects.** WOR-CAND-001 through WOR-CAND-005 remain residual at exact candidate 973e2052. WOR-CAND-006, the cold/live projection token-space collision fixed in fleet54, remains fixed.

The post-fleet54 permission preset work changed the direct create implementation from `create_session` to `create_session_with_seed` for permission seeding. That is a behavioral implementation change but not a fix: production `session/create` still bypasses the assembled ownership-aware command plane.

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, built at `2026-11-29T12:16:25.255056+00:00`.
- Verified `/Users/devin/dsh-fleet55-runtime/dsh`: sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, manifest match `True`, size match `True`.
- Also verified `/Users/devin/dsh-fleet55-runtime/dsh-gpui`: sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, manifest match `True`.
- Independent binary verification time: `2026-11-29T12:21:30Z`; transcript/files: `binary-verification.json`, `binary-verification.txt`.
- Runtime harness binary verification time: `2026-11-29T12:18:25Z` (`runtime_validate.py` independently re-hashed `/Users/devin/dsh-fleet55-runtime/dsh`; see `runtime-result.json`).
- Runtime lock `/tmp/dsh55-runtime-lock` acquired at `2026-11-29T12:22:31Z` after `245.38304901123047` seconds; owner text: `lane=workspace-ownership-race | pid=47716 | acquired=2026-11-29T12:22:31Z | `. The harness held it for all three host processes and released it only after shutdown.
- Launch times: `{"launch_a": {"launched_at": "2026-11-29T12:22:31Z", "ready_at": "2026-11-29T12:22:34Z", "url": "http://127.0.0.1:49990"}, "launch_b": {"launched_at": "2026-11-29T12:22:34Z", "ready_at": "2026-11-29T12:22:36Z", "url": "http://127.0.0.1:50000"}, "launch_c": {"launched_at": "2026-11-29T12:22:36Z", "ready_at": "2026-11-29T12:22:38Z", "url": "http://127.0.0.1:50004"}}`.
- No GUI screenshots were applicable: this is a loopback API/ownership probe. Evidence is JSON plus small host stderr logs.
- Runtime status: `completed`, valid_for_behavior `True`. Temporary runtime state `/tmp/dsh55-workspace-ownership-race-runtime` was removed; no payload caches, node_modules, binaries, target dirs, or large state were copied.

## Runtime check outcomes

| check | result |
|---|---|
| `binary_freshness` | pass |
| `cross_process_create_mints_replacement_while_writer_held` | pass |
| `cross_process_rename_error_shape` | fail |
| `foreign_rename_not_committed_owner_rename_committed_once` | pass |
| `owner_rename_commits` | pass |
| `recovery_after_abrupt_relaunch_reuses_prior_blank` | pass |
| `relaunch_list_has_single_held_row` | pass |
| `replacement_title_is_oracle_null` | pass |
| `replacement_title_not_contaminated` | pass |
| `same_process_concurrent_duplicate_prevention` | pass |

Important exact runtime observations:

- Same-process duplicate prevention: 8 concurrent creates all returned `wo-held-1795954951` with no errors.
- Cross-process create while Host A held the writer minted replacement `session-2ef631c6-3279-49c0-b34a-58d4ad445a08` rather than reusing the held session.
- Cross-process rename while held failed as `session/unavailable` with details `{}` and message `session "wo-held-1795954951" is already owned by an active write handle`. Oracle expects `session/writer-held` with `sessionId`.
- Owner rename committed once (`owner rename`, seq 3); foreign rename committed zero times.
- After abrupt Host A termination, Host C `session/create` reused the still-blank `wo-held-1795954951`; relaunch list contained one held row.
- Replacement projection title remained `null` and was not contaminated by the held-session rename. Its `asOfSeq` was `2` because this post-fleet54 candidate seeds permission events; the title value itself remains oracle-correct.

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`. Host stderr logs contain dynamic client-module composition warnings; the probe never drives GUI/client modules, all requested backend API calls completed, and those warnings are not counted as ownership evidence or defects.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, and `oracle-excerpts.txt` contain small exact excerpts. `backend-fleet54-to-candidate.diff` is included because backend.rs changed after fleet54; all session-controller, live-agent, persistence-runtime, JSONL-storage, and projection integration files relevant to the active race defects are byte-identical to fleet54.

Key exact-candidate facts:

1. `rust/apps/web/src/backend.rs:5706-5715` registers `session/create` to `backend.session_create`; `backend.rs:4392-4486` directly resolves/reuses/creates through persistence `create_session_with_seed` and `flush_session`. The correct controller exists (`commands.rs:281-337`) and is installed (`backend.rs:2706-2775`) but is not called by create. Oracle `packages/api/session-controller/src/commands.ts:120-158` delegates to `agents.createSession`.
2. `rust/apps/web/src/backend.rs:5732-5741` registers `session/rename` to `backend.session_rename`; `backend.rs:4514-4546` appends directly, and `backend.rs:3321-3337` maps writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
3. `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet54 (sha256 `360e2d58913ddd84e8fd42efc18551e4a710e9116b8247a5ffa54df8261e0913`). `detach_without_close` at `runtime.rs:482-490` is still used after registration failure at `runtime.rs:534-540` and `runtime.rs:619-624`; it bypasses `QueueItem::Close` and therefore the JSONL close path that releases handle bookkeeping (`storage.rs:674-731`, `storage.rs:931-956`).
4. `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, `session-persistence/runtime.rs`, `session-persistence-jsonl/storage.rs`, and `session-projection/integration.rs` are byte-identical to fleet54. Thus the rollback, blankness-ordering, and resume-error evidence is exact-current evidence, not copied staleness.
5. Projection identity remains fixed mechanically: `backend.rs:2941-2957` uses `self.projections.allocate_facade_token()` for stable cold tokens; `integration.rs:193-195,264-270` uses the same allocator for live attachments. Runtime title observations remained oracle-correct.

## Active defects

### WOR-CAND-001 — Production session/create still bypasses the assembled Agent-ownership command plane (high, residual)

- fleet45/fleet54 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4392-4486`, `rust/apps/web/src/backend.rs:4475-4483`, `rust/apps/web/src/backend.rs:5706-5715`, `rust/apps/web/src/backend.rs:2706-2775`, `rust/crates/api/session-controller/src/units/u002/commands.rs:281-337`, `rust/crates/api/session-controller/src/units/u002/composition.rs:97-136`, `rust/crates/api/session-controller/src/units/u003/host.rs:33-42`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:120-158`, `packages/api/session-controller/src/agent.ts:213-233`, `packages/api/session-controller/src/agent.ts:332-380`.
- Evidence: exact unary registration calls `backend.session_create`; implementation directly uses persistence creation/flush. The assembled command controller delegates to `agents.create_session` but is bypassed.
- Reproduction: inspect the exact registration or invoke `session/create`; behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.

### WOR-CAND-002 — Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error (high, residual)

- fleet45/fleet54 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:3321-3337`, `rust/apps/web/src/backend.rs:4514-4546`, `rust/apps/web/src/backend.rs:5732-5741`, `rust/crates/api/session-controller/src/units/u002/commands.rs:396-414`, `rust/crates/api/session-controller/src/units/u002/agent.rs:751-762`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:202-210`, `packages/api/session-controller/src/agent.ts:194-201`.
- Runtime evidence: `{"check": "fail", "error_code": "session/unavailable", "error_details": {}, "error_message": "session \"wo-held-1795954951\" is already owned by an active write handle", "oracle_expected_error_code": "session/writer-held"}`.
- Reproduction: with Host A holding the named blank-session writer, call `session/rename` from Host B. Oracle expects rejection as `session/writer-held` with `sessionId` and no commit; candidate returns `session/unavailable` even while its message says the session is already owned by an active write handle.

### WOR-CAND-003 — Write-handle rollback remains incomplete on creation/resume/activation failure (high, residual)

- fleet45/fleet54 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4475-4483`, `rust/crates/session/session-persistence/src/runtime.rs:190-240`, `runtime.rs:482-490`, `runtime.rs:534-540`, `runtime.rs:619-624`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731`, `storage.rs:931-956`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`.
- Oracle refs: `packages/core/agent/src/index.ts:182-195`, `packages/session/session-persistence-jsonl/src/index.ts:514-557`, `packages/session/session-persistence-jsonl/src/lease.ts:118-134`.
- Evidence: registration failure still calls `detach_without_close`; dropping the queue sender lets the worker break without `QueueItem::Close`, so `handle.close`/`release_handle` rollback is not completed. Direct create likewise propagates flush failure after publication without rollback.
- Reproduction: interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete. This is a static race/fault defect, not forceable through the no-fault public probe.

### WOR-CAND-004 — Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller (medium-high, residual-latent)

- fleet45/fleet54 overlap: residual-latent / residual-latent.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:582-602`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`, `rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:367-372`, `packages/api/session-controller/src/agent.ts:404-412`.
- Evidence: `claim` awaits `host.resume_agent` and only then checks `host.is_blank`; `LiveAgentHost` activates/publishes before returning. Oracle performs the blankness veto inside pre-publication `reuseSetup`.
- Reproduction: observe a blank cold session; before resume acquisition a prior owner appends `turn/start` and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.

### WOR-CAND-005 — Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held (high, residual)

- fleet45/fleet54 overlap: stale validation-merge evidence at fleet45 / residual at fleet54 and exact 973e2052.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:275-303`, `agent.rs:751-762`, `rust/crates/api/session-controller/src/units/u002/composition.rs:180-206`, `rust/apps/web/src/backend.rs:4552-4568`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:181-201`.
- Evidence: `resolve_agent` re-reads live state before resume and after success, but the error path directly calls `map_resume_error`; `AlreadyOwned` maps to `session/writer-held` without the oracle error-path live-Agent re-read.
- Reproduction: interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.

## Fixed/changed fleet54 defect

### WOR-CAND-006 — Cold/live projection token-space collision (fixed remains fixed)

- Candidate refs: `rust/apps/web/src/backend.rs:2941-2957`, `rust/crates/session/session-projection/src/integration.rs:193-195`, `integration.rs:264-270`.
- Oracle refs: `packages/session/session-title/src/index.ts:267-279`, `packages/session/session-title/tests/projection.spec.ts:35-39`.
- Evidence: cold backend facades and live attachments allocate from the same registry-wide facade-token allocator. Runtime replacement title stayed `null` and uncontaminated.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: `["cross-process rename writer ownership error shape", "production create command-plane wiring", "production rename command-plane wiring", "write-handle rollback", "blankness veto ordering", "resume failure winner recheck"]`. No rows were blocked.

## Exact command/evidence index

- `commands.txt` — exact command shapes used.
- `runtime_validate.py` — runtime probe harness.
- `runtime-result.json` / `runtime-assessment.json` — raw and normalized runtime evidence.
- `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log` — small host logs.
- `static_validate.py` / `static-analysis.json` — exact-commit static oracle comparison.
- `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, `oracle-excerpts.txt` — source excerpts only.
- `backend-fleet54-to-candidate.diff`, `relevant-diffstat-fleet54-to-candidate.txt` — exact delta from fleet54 for changed backend source.
- `binary-verification.json`, `binary-verification.txt`, `build-manifest-copy.json` — freshness proof.

## Scope and cleanup

No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Runtime temp `/tmp/dsh55-workspace-ownership-race-runtime` is removed. Artifact files are JSON, logs, small scripts, diffs, and source excerpts only.
