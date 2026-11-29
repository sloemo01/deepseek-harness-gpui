#!/usr/bin/env python3
"""Generate fleet56 workspace-ownership-race machine-readable report artifacts."""
import json
import os
from datetime import datetime, timezone

ART = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/workspace-ownership-race'
COMMIT = '71192adb8480ad4c6102f808a241edc620829e61'
FLEET55 = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'


def utc():
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00', 'Z')


def load(name):
    with open(os.path.join(ART, name)) as f:
        return json.load(f)


static = load('static-analysis.json')
runtime = load('runtime-assessment.json')
raw = load('runtime-result.json')
binary = load('binary-verification.json')
generated = utc()
obs = runtime['observed']
checks = runtime['checks']

matrix_rows = [
    {'surface': 'runtime', 'check': 'binary freshness exact candidate 71192adb', 'result': checks['binary_freshness'], 'evidence': 'manifest commit/sha256/size all matched for dsh; dsh-gpui independently matched in binary-verification.json'},
    {'surface': 'runtime', 'check': 'same-process concurrent duplicate prevention', 'result': checks['same_process_concurrent_duplicate_prevention'], 'evidence': '8 concurrent session/create calls all returned ' + obs['held_session_id'] + ' with no errors'},
    {'surface': 'runtime', 'check': 'cross-process create mints replacement while writer held', 'result': checks['cross_process_create_mints_replacement_while_writer_held'], 'evidence': 'Host B returned replacement ' + obs['replacement_session_id'] + ' rather than the held id'},
    {'surface': 'runtime', 'check': 'cross-process rename writer ownership error shape', 'result': checks['cross_process_rename_error_shape'], 'evidence': 'observed session/unavailable with empty details; oracle expects session/writer-held with sessionId'},
    {'surface': 'runtime', 'check': 'owner rename commits', 'result': checks['owner_rename_commits'], 'evidence': 'owner rename returned seq 3'},
    {'surface': 'runtime', 'check': 'recovery after abrupt relaunch reuses prior blank', 'result': checks['recovery_after_abrupt_relaunch_reuses_prior_blank'], 'evidence': 'Host C create returned ' + obs['held_session_id']},
    {'surface': 'runtime', 'check': 'foreign rename not committed; owner rename committed once', 'result': checks['foreign_rename_not_committed_owner_rename_committed_once'], 'evidence': 'foreign title count 0; owner title count 1'},
    {'surface': 'runtime', 'check': 'relaunch list has single held row', 'result': checks['relaunch_list_has_single_held_row'], 'evidence': 'held row count 1'},
    {'surface': 'runtime', 'check': 'replacement title is oracle null', 'result': checks['replacement_title_is_oracle_null'], 'evidence': 'replacement title null'},
    {'surface': 'runtime', 'check': 'replacement title not contaminated by held rename', 'result': checks['replacement_title_not_contaminated'], 'evidence': 'replacement title is null, not owner rename'},
    {'surface': 'static oracle wiring', 'check': 'production create command-plane wiring', 'result': 'fail', 'evidence': 'session/create registration calls backend.session_create; implementation uses persistence create_session_with_seed/flush directly'},
    {'surface': 'static oracle wiring', 'check': 'production rename command-plane wiring', 'result': 'fail', 'evidence': 'session/rename registration calls backend.session_rename; implementation uses append_events and maps acquisition failure to session/unavailable'},
    {'surface': 'static oracle race/fault', 'check': 'write-handle rollback', 'result': 'fail', 'evidence': 'detach_without_close bypasses handle.close; direct flush failure after publication has no rollback'},
    {'surface': 'static oracle race', 'check': 'blankness veto ordering', 'result': 'fail', 'evidence': 'claim checks is_blank only after host.resume_agent returns; LiveAgentHost activates/publishes first'},
    {'surface': 'static oracle race', 'check': 'resume failure winner recheck', 'result': 'fail', 'evidence': 'error path directly maps AlreadyOwned to writer-held without live-Agent re-read'},
    {'surface': 'static+runtime', 'check': 'cold/live projection token-space collision', 'result': 'pass', 'evidence': 'central allocator used by cold and live facades; replacement title remained null/uncontaminated'},
]
passfail = {
    'generated_at': generated,
    'rows': matrix_rows,
    'failed_rows': [r['check'] for r in matrix_rows if r['result'] == 'fail'],
    'passed_rows': [r['check'] for r in matrix_rows if r['result'] == 'pass'],
}

defects = [
    {
        'id': 'WOR-CAND-001',
        'title': 'Production session/create still bypasses the assembled Agent-ownership command plane',
        'status': 'residual',
        'severity': 'high',
        'fleet45_overlap': 'residual',
        'fleet55_overlap': 'residual',
        'candidate_refs': [
            'rust/apps/web/src/backend.rs:4356-4520',
            'rust/apps/web/src/backend.rs:4471-4492',
            'rust/apps/web/src/backend.rs:5725-5734',
            'rust/apps/web/src/backend.rs:2715-2784',
            'rust/crates/api/session-controller/src/units/u002/commands.rs:279-338',
            'rust/crates/api/session-controller/src/units/u002/composition.rs:97-136',
            'rust/crates/api/session-controller/src/units/u003/host.rs:33-42',
        ],
        'oracle_refs': [
            'packages/api/session-controller/src/commands.ts:120-158',
            'packages/api/session-controller/src/agent.ts:213-233',
            'packages/api/session-controller/src/agent.ts:332-380',
        ],
        'mechanical_evidence': 'Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5725-5734. The implementation resolves/reuses and then directly calls persistence create_session_with_seed plus flush_session at backend.rs:4356-4520, especially 4471-4492. The assembled controller exists and is installed at backend.rs:2715-2784, and commands.rs:313-322 delegates to agents.create_session, but production create never uses it. Exact diff filtering from fleet55 found no production ownership-line edit; only two test assertions mention session_create.',
        'runtime_evidence': 'No-fault create/duplicate probes pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.',
        'reproduction': 'Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.',
    },
    {
        'id': 'WOR-CAND-002',
        'title': 'Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error',
        'status': 'residual',
        'severity': 'high',
        'fleet45_overlap': 'residual',
        'fleet55_overlap': 'residual',
        'candidate_refs': [
            'rust/apps/web/src/backend.rs:3330-3345',
            'rust/apps/web/src/backend.rs:4523-4554',
            'rust/apps/web/src/backend.rs:5751-5760',
            'rust/crates/api/session-controller/src/units/u002/commands.rs:395-414',
            'rust/crates/api/session-controller/src/units/u002/agent.rs:751-762',
        ],
        'oracle_refs': [
            'packages/api/session-controller/src/commands.ts:202-210',
            'packages/api/session-controller/src/agent.ts:194-201',
        ],
        'mechanical_evidence': 'Exact unary registration awaits backend.session_rename at backend.rs:5751-5760. That path appends through append_events; foreign writer acquisition failure from resume_session is mapped to session/unavailable at backend.rs:3330-3345. The assembled command plane first resolves the owner at commands.rs:396-397, and agent.rs:758-762 maps AlreadyOwned to session/writer-held with sessionId.',
        'runtime_evidence': {
            'check': 'fail',
            'error_code': obs['cross_process_rename_error_code'],
            'error_details': obs['cross_process_rename_error_details'],
            'error_message': obs['cross_process_rename_error_message'],
            'oracle_expected_error_code': 'session/writer-held',
        },
        'reproduction': 'With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects session/writer-held with sessionId and no commit; exact candidate returns session/unavailable even while its message says the session is already owned by an active write handle.',
    },
    {
        'id': 'WOR-CAND-003',
        'title': 'Write-handle rollback remains incomplete on creation/resume/activation failure',
        'status': 'residual',
        'severity': 'high',
        'fleet45_overlap': 'residual',
        'fleet55_overlap': 'residual',
        'candidate_refs': [
            'rust/apps/web/src/backend.rs:4484-4492',
            'rust/crates/session/session-persistence/src/runtime.rs:482-490',
            'rust/crates/session/session-persistence/src/runtime.rs:534-540',
            'rust/crates/session/session-persistence/src/runtime.rs:619-624',
            'rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731',
            'rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:931-956',
            'rust/crates/api/session-controller/src/units/u002/live.rs:852-905',
        ],
        'oracle_refs': [
            'packages/core/agent/src/index.ts:182-195',
            'packages/session/session-persistence-jsonl/src/index.ts:514-557',
            'packages/session/session-persistence-jsonl/src/lease.ts:118-134',
        ],
        'mechanical_evidence': 'session-persistence runtime.rs and JSONL storage.rs are byte-identical to fleet55. Registration failure still calls detach_without_close at runtime.rs:538 and 623; dropping the queue sender lets the worker exit without the close body, so close_body/release_handle at storage.rs:674-731 and 931-956 is bypassed. Direct create propagates flush failure after publication at backend.rs:4484-4492 without rollback.',
        'runtime_evidence': 'Not forceable through no-fault public probes; exact-source static race/fault defect.',
        'reproduction': 'Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.',
    },
    {
        'id': 'WOR-CAND-004',
        'title': 'Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller',
        'status': 'residual-latent',
        'severity': 'medium-high',
        'fleet45_overlap': 'residual-latent',
        'fleet55_overlap': 'residual-latent',
        'candidate_refs': [
            'rust/crates/api/session-controller/src/units/u002/agent.rs:582-602',
            'rust/crates/api/session-controller/src/units/u002/live.rs:852-905',
            'rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120',
        ],
        'oracle_refs': [
            'packages/api/session-controller/src/agent.ts:367-372',
            'packages/api/session-controller/src/agent.ts:404-412',
        ],
        'mechanical_evidence': 'u002/agent.rs and u002/live.rs are byte-identical to fleet55. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.',
        'runtime_evidence': 'Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.',
        'reproduction': 'Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.',
    },
    {
        'id': 'WOR-CAND-005',
        'title': 'Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held',
        'status': 'residual',
        'severity': 'high',
        'fleet45_overlap': 'stale validation-merge evidence; residual at direct central',
        'fleet55_overlap': 'residual',
        'candidate_refs': [
            'rust/crates/api/session-controller/src/units/u002/agent.rs:275-303',
            'rust/crates/api/session-controller/src/units/u002/agent.rs:751-762',
            'rust/crates/api/session-controller/src/units/u002/composition.rs:180-206',
            'rust/apps/web/src/backend.rs:4557-4577',
        ],
        'oracle_refs': ['packages/api/session-controller/src/agent.ts:181-201'],
        'mechanical_evidence': 'u002/agent.rs is byte-identical to fleet55. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.',
        'runtime_evidence': 'Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.',
        'reproduction': 'Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.',
    },
]

fixed = [
    {
        'id': 'WOR-CAND-006',
        'title': 'Cold/live projection token-space collision',
        'status': 'fixed',
        'severity_at_fleet53': 'high',
        'fleet45_overlap': 'not applicable/fixed before immediate baseline',
        'fleet55_overlap': 'fixed remains fixed',
        'candidate_refs': [
            'rust/apps/web/src/backend.rs:2951-2967',
            'rust/crates/session/session-projection/src/integration.rs:193-195',
            'rust/crates/session/session-projection/src/integration.rs:264-270',
        ],
        'oracle_refs': [
            'packages/session/session-title/src/index.ts:267-279',
            'packages/session/session-title/tests/projection.spec.ts:35-39',
        ],
        'evidence': 'The exact candidate still allocates cold backend facade tokens and live facade tokens from SessionProjectionRuntime.allocate_facade_token. Runtime replacement projection title remained null and was not contaminated by the held session rename.',
        'runtime_evidence': {
            'observed_as_of_seq': obs.get('replacement_as_of_seq'),
            'observed_replacement_title': obs.get('replacement_title'),
            'replacement_title_is_oracle_null': checks['replacement_title_is_oracle_null'],
            'replacement_title_not_contaminated': checks['replacement_title_not_contaminated'],
        },
    }
]

result = {
    'lane': 'workspace-ownership-race',
    'status': 'fail',
    'central_commit': COMMIT,
    'candidate_commit': COMMIT,
    'artifact_dir': ART,
    'generated_at': generated,
    'defect_count': len(defects),
    'binary_built_at': binary['built_at'],
    'summary': '5 active ownership/write-handle defects remain residual at exact 71192adb; runtime duplicate prevention and abrupt-relaunch blank recovery pass, but cross-process rename still returns session/unavailable instead of oracle session/writer-held. Fleet55 fixed projection token collision remains fixed.',
    'binary_verification': binary,
    'oracle': static['oracle'],
    'runtime': {
        'status': runtime['runtime_status'],
        'valid_for_behavior': True,
        'result_file': 'runtime-result.json',
        'assessment_file': 'runtime-assessment.json',
        'failed_checks': runtime['failed_checks'],
        'passed_checks': runtime['passed_checks'],
        'launch_times': runtime['launch_times'],
        'lock': runtime['runtime_lock'],
        'screenshot_time': None,
        'screenshot_note': 'not applicable: serialized loopback API/ownership probe, no GUI surface driven',
    },
    'static_analysis_file': 'static-analysis.json',
    'defects': defects,
    'fixed_or_changed': fixed,
    'artifacts': {
        'evidence': 'evidence.md',
        'pass_fail_matrix': 'pass-fail-matrix.json',
        'runtime_harness': 'runtime_validate.py',
        'runtime_result': 'runtime-result.json',
        'runtime_assessment': 'runtime-assessment.json',
        'host_logs': ['host-a.stderr.log', 'host-b.stderr.log', 'host-c.stderr.log'],
        'static_validator': 'static_validate.py',
        'static_analysis': 'static-analysis.json',
        'candidate_excerpts': 'candidate-excerpts.txt',
        'oracle_excerpts': 'oracle-excerpts.txt',
        'rollback_storage_excerpt': 'candidate-rollback-storage-excerpt.txt',
        'backend_diff_from_fleet55': 'backend-fleet55-to-candidate.diff',
        'diffstat': 'relevant-diffstat-fleet55-to-candidate.txt',
        'binary_verification': ['binary-verification.json', 'binary-verification.txt'],
        'build_manifest_copy': 'build-manifest-copy.json',
        'commands': 'commands.txt',
    },
}

with open(os.path.join(ART, 'defects.json'), 'w') as f:
    json.dump({'generated_at': generated, 'defects': defects, 'fixed_or_changed': fixed}, f, indent=2, sort_keys=True)
with open(os.path.join(ART, 'pass-fail-matrix.json'), 'w') as f:
    json.dump(passfail, f, indent=2, sort_keys=True)
with open(os.path.join(ART, 'result.json'), 'w') as f:
    json.dump(result, f, indent=2, sort_keys=True)

rows_md = '\n'.join('| `{}` | {} |'.format(r['check'], r['result']) for r in matrix_rows)
launch_json = json.dumps(runtime['launch_times'], sort_keys=True)
lock = runtime['runtime_lock']
owner_text = lock['owner_observed_or_written'].replace('\n', ' | ')

evidence = f"""# fleet56 workspace-ownership-race validation

Candidate: `{COMMIT}` (exact `git show` inspection; no branch checkout or product-source edit). Immediate baseline comparator: fleet55 `{FLEET55}`, treated as prior evidence only. TypeScript oracle: clean `{static['oracle']['head']}`.

## Verdict

**FAIL — 5 active defects.** WOR-CAND-001 through WOR-CAND-005 remain residual at exact candidate 71192adb. WOR-CAND-006, the cold/live projection token-space collision fixed before fleet55, remains fixed.

The post-fleet55 candidate changed `backend.rs` for profile LLM/settings and tests, but exact diff filtering found no production ownership/write-handle line changes: the only ownership-term matches in added/removed lines were two test assertions. All session-controller, live-agent, persistence-runtime, JSONL-storage, and projection integration files relevant to the active race defects are byte-identical to fleet55 (`static-analysis.json`).

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `{binary['candidate_commit']}`, built at `{binary['built_at']}`.
- Verified `/Users/devin/dsh-fleet56-runtime/dsh`: sha256 `{binary['files']['dsh']['sha256']}`, manifest sha256 match `{binary['files']['dsh']['sha256_matches']}`, size match `{binary['files']['dsh']['size_matches']}`, mtime match `{binary['files']['dsh']['mtime_matches']}`.
- Also verified `/Users/devin/dsh-fleet56-runtime/dsh-gpui`: sha256 `{binary['files']['dsh-gpui']['sha256']}`, manifest sha256 match `{binary['files']['dsh-gpui']['sha256_matches']}`, size match `{binary['files']['dsh-gpui']['size_matches']}`, mtime match `{binary['files']['dsh-gpui']['mtime_matches']}`.
- Independent binary verification time: `{binary['verified_at']}`; transcript/files: `binary-verification.json`, `binary-verification.txt`.
- Runtime harness binary verification time: `{raw['binary_verification']['verified_at']}` (`runtime_validate.py` independently re-hashed `/Users/devin/dsh-fleet56-runtime/dsh`; see `runtime-result.json`).
- Runtime lock `/tmp/dsh56-runtime-lock` acquired at `{lock['checked_at']}` after `{lock['waited_seconds']}` seconds; owner text: `{owner_text}`. The harness held it for all three host processes and released it only after shutdown.
- Launch times: `{launch_json}`.
- Screenshot time: none / not applicable. This is a loopback API/ownership probe; evidence is JSON plus small host stderr logs.
- Runtime status: `{runtime['runtime_status']}`, valid_for_behavior `True`. Temporary runtime state `/tmp/dsh56-workspace-ownership-race-runtime` was removed; no payload caches, node_modules, binaries, target dirs, or large state were copied.

## Runtime check outcomes

| check | result |
|---|---|
{rows_md}

Important exact runtime observations:

- Initial create returned `{obs['held_session_id']}` with agentPreset `standard`.
- Same-process duplicate prevention: 8 concurrent creates all returned `{obs['held_session_id']}` with no errors.
- Cross-process create while Host A held the writer minted replacement `{obs['replacement_session_id']}` rather than reusing the held session.
- Cross-process rename while held failed as `{obs['cross_process_rename_error_code']}` with details `{json.dumps(obs['cross_process_rename_error_details'], sort_keys=True)}` and message `{obs['cross_process_rename_error_message']}`. Oracle expects `session/writer-held` with `sessionId`.
- Owner rename committed once (`owner rename`, seq 3); foreign rename committed zero times.
- After abrupt Host A termination, Host C `session/create` reused the still-blank `{obs['held_session_id']}`; relaunch list contained one held row.
- Replacement projection title remained `null` and was not contaminated by the held-session rename. Its `asOfSeq` was `{obs.get('replacement_as_of_seq')}` because this candidate seeds permission events; the title value itself remains oracle-correct.

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`. Host stderr logs contain dynamic client-module composition warnings; the probe never drives GUI/client modules, all requested backend API calls completed, and those warnings are not counted as ownership evidence or defects.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, and `oracle-excerpts.txt` contain small exact excerpts. `backend-fleet55-to-candidate.diff` is included because backend.rs changed after fleet55; its ownership-term diff lines are only the two test assertions recorded in `static-analysis.json`.

Key exact-candidate facts:

1. `rust/apps/web/src/backend.rs:5725-5734` registers `session/create` to `backend.session_create`; `backend.rs:4356-4520` directly resolves/reuses/creates through persistence `create_session_with_seed` and `flush_session` (`4471-4492`). The correct controller exists (`commands.rs:279-338`) and is installed (`backend.rs:2715-2784`) but is not called by create. Oracle `packages/api/session-controller/src/commands.ts:120-158` delegates to `agents.createSession`.
2. `rust/apps/web/src/backend.rs:5751-5760` registers `session/rename` to `backend.session_rename`; `backend.rs:4523-4554` appends directly, and `backend.rs:3330-3345` maps writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
3. `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet55 (sha256 `{static['file_hashes']['rust/crates/session/session-persistence/src/runtime.rs']['candidate_sha256']}`). `detach_without_close` at `runtime.rs:482-490` is still used after registration failure at `runtime.rs:534-540` and `runtime.rs:619-624`; it bypasses the JSONL close path that releases handle bookkeeping (`storage.rs:674-731`, `storage.rs:931-956`).
4. `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, `u003/host.rs`, `session-persistence/runtime.rs`, `session-persistence-jsonl/storage.rs`, and `session-projection/integration.rs` are byte-identical to fleet55. Thus the rollback, blankness-ordering, and resume-error evidence is exact-current evidence, not copied staleness.
5. Projection identity remains fixed mechanically: `backend.rs:2951-2967` uses `self.projections.allocate_facade_token()` for stable cold tokens; `integration.rs:193-195,264-270` uses the same allocator for live attachments. Runtime title observations remained oracle-correct.

## Active defects

### WOR-CAND-001 — Production session/create still bypasses the assembled Agent-ownership command plane (high, residual)

- fleet45/fleet55 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4356-4520`, `backend.rs:4471-4492`, `backend.rs:5725-5734`, `backend.rs:2715-2784`, `rust/crates/api/session-controller/src/units/u002/commands.rs:279-338`, `composition.rs:97-136`, `u003/host.rs:33-42`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:120-158`, `packages/api/session-controller/src/agent.ts:213-233`, `agent.ts:332-380`.
- Evidence: exact unary registration calls `backend.session_create`; implementation directly uses persistence creation/flush. The assembled command controller delegates to `agents.create_session` but is bypassed.
- Reproduction: inspect the exact registration or invoke `session/create`; behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.

### WOR-CAND-002 — Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error (high, residual)

- fleet45/fleet55 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:3330-3345`, `backend.rs:4523-4554`, `backend.rs:5751-5760`, `rust/crates/api/session-controller/src/units/u002/commands.rs:395-414`, `u002/agent.rs:751-762`.
- Oracle refs: `packages/api/session-controller/src/commands.ts:202-210`, `packages/api/session-controller/src/agent.ts:194-201`.
- Runtime evidence: `{{"check": "fail", "error_code": "{obs['cross_process_rename_error_code']}", "error_details": {json.dumps(obs['cross_process_rename_error_details'], sort_keys=True)}, "error_message": {json.dumps(obs['cross_process_rename_error_message'])}, "oracle_expected_error_code": "session/writer-held"}}`.
- Reproduction: with Host A holding the named blank-session writer, call `session/rename` from Host B. Oracle expects rejection as `session/writer-held` with `sessionId` and no commit; candidate returns `session/unavailable` even while its message says the session is already owned by an active write handle.

### WOR-CAND-003 — Write-handle rollback remains incomplete on creation/resume/activation failure (high, residual)

- fleet45/fleet55 overlap: residual / residual.
- Candidate refs: `rust/apps/web/src/backend.rs:4484-4492`, `rust/crates/session/session-persistence/src/runtime.rs:482-490`, `runtime.rs:534-540`, `runtime.rs:619-624`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731`, `storage.rs:931-956`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`.
- Oracle refs: `packages/core/agent/src/index.ts:182-195`, `packages/session/session-persistence-jsonl/src/index.ts:514-557`, `packages/session/session-persistence-jsonl/src/lease.ts:118-134`.
- Evidence: registration failure still calls `detach_without_close`; dropping the queue sender lets the worker break without the close body, so `handle.close`/`release_handle` rollback is not completed. Direct create likewise propagates flush failure after publication without rollback.
- Reproduction: interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete. This is a static race/fault defect, not forceable through the no-fault public probe.

### WOR-CAND-004 — Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller (medium-high, residual-latent)

- fleet45/fleet55 overlap: residual-latent / residual-latent.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:582-602`, `rust/crates/api/session-controller/src/units/u002/live.rs:852-905`, `live.rs:1097-1120`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:367-372`, `packages/api/session-controller/src/agent.ts:404-412`.
- Evidence: `claim` awaits `host.resume_agent` and only then checks `host.is_blank`; `LiveAgentHost` activates/publishes before returning. Oracle performs the blankness veto inside pre-publication `reuseSetup`.
- Reproduction: observe a blank cold session; before resume acquisition a prior owner appends `turn/start` and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.

### WOR-CAND-005 — Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held (high, residual)

- fleet45/fleet55 overlap: stale validation-merge evidence at fleet45 / residual at fleet55 and exact 71192adb.
- Candidate refs: `rust/crates/api/session-controller/src/units/u002/agent.rs:275-303`, `agent.rs:751-762`, `rust/crates/api/session-controller/src/units/u002/composition.rs:180-206`, `rust/apps/web/src/backend.rs:4557-4577`.
- Oracle refs: `packages/api/session-controller/src/agent.ts:181-201`.
- Evidence: `resolve_agent` re-reads live state before resume and after success, but the error path directly calls `map_resume_error`; `AlreadyOwned` maps to `session/writer-held` without the oracle error-path live-Agent re-read.
- Reproduction: interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.

## Fixed/changed fleet55 defect

### WOR-CAND-006 — Cold/live projection token-space collision (fixed remains fixed)

- Candidate refs: `rust/apps/web/src/backend.rs:2951-2967`, `rust/crates/session/session-projection/src/integration.rs:193-195`, `integration.rs:264-270`.
- Oracle refs: `packages/session/session-title/src/index.ts:267-279`, `packages/session/session-title/tests/projection.spec.ts:35-39`.
- Evidence: cold backend facades and live attachments allocate from the same registry-wide facade-token allocator. Runtime replacement title stayed `null` and uncontaminated.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: `{json.dumps(passfail['failed_rows'])}`. No rows were blocked.

## Exact command/evidence index

- `commands.txt` — exact command shapes used.
- `runtime_validate.py` — runtime probe harness.
- `runtime-result.json` / `runtime-assessment.json` — raw and normalized runtime evidence.
- `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log` — small host logs.
- `static_validate.py` / `static-analysis.json` — exact-commit static oracle comparison.
- `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, `oracle-excerpts.txt` — source excerpts only.
- `backend-fleet55-to-candidate.diff`, `relevant-diffstat-fleet55-to-candidate.txt` — exact delta from fleet55 for changed backend source.
- `binary-verification.json`, `binary-verification.txt`, `build-manifest-copy.json` — freshness proof.

## Scope and cleanup

No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Runtime temp `/tmp/dsh56-workspace-ownership-race-runtime` is removed. Artifact files are JSON, logs, small scripts, diffs, and source excerpts only.
"""

with open(os.path.join(ART, 'evidence.md'), 'w') as f:
    f.write(evidence)

print(json.dumps({'result': 'written', 'defect_count': len(defects), 'generated_at': generated}, indent=2))
