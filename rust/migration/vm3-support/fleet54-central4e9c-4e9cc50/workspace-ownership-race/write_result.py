#!/usr/bin/env python3
"""Assemble lane result/evidence from static analysis plus the best valid runtime probe."""
import json, os
from datetime import datetime, timezone
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/workspace-ownership-race'
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
PREV='6839679c8d6163bd9a392e397c242a1b385b661f'
def load(name,default=None):
    try:
        with open(os.path.join(ART,name)) as f: return json.load(f)
    except Exception: return default
static=load('static-analysis.json',{})
runtime=load('runtime-result.json',{})
assess=load('runtime-assessment.json',{})
manifest=load('build-manifest-copy.json',{})
built=(manifest.get('built_at') or (runtime.get('binary_verification') or {}).get('built_at') or '')
rv=runtime.get('binary_verification') or {}
checks=(assess.get('checks') or {})
obs=(assess.get('observed') or {})
valid_runtime = runtime.get('status')=='completed' and obs.get('held_session_id') and not str((checks or {}).get('same_process_concurrent_duplicate_prevention'))=='fail'
# The stale-cache first run is explicitly invalid; write_result is normally run after the shadowed second run.
if obs.get('held_session_id') is None:
    valid_runtime=False

def evidence_runtime(key, default='not exercised'):
    return checks.get(key,default)

defects=[
 {
  'id':'WOR-CAND-001','title':'Production session/create still bypasses the assembled Agent-ownership command plane','severity':'high','status':'residual','fleet45_classification':'residual','fleet53_classification':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:4189-4340','rust/apps/web/src/backend.rs:5437-5445','rust/apps/web/src/backend.rs:2698','rust/crates/api/session-controller/src/units/u002/commands.rs:281-337','rust/crates/api/session-controller/src/units/u002/composition.rs:97-136','rust/crates/api/session-controller/src/units/u003/host.rs:33-42'],
  'oracle_refs':['packages/api/session-controller/src/commands.ts:120-158','packages/api/session-controller/src/agent.ts:213-233','packages/api/session-controller/src/agent.ts:332-380'],
  'mechanical_evidence':'Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5437-5445. That implementation directly resolves/reuses or creates through persistence runtime.create_session plus flush_session at backend.rs:4189-4340. The correct controller is assembled at backend.rs:2698 and commands.rs:313-322 delegates to agents.create_session, but the production create registration never calls it.',
  'runtime_evidence':'No-fault create/duplicate probes can pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.',
  'reproduction':'Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.'
 },
 {
  'id':'WOR-CAND-002','title':'Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error','severity':'high','status':'residual','fleet45_classification':'residual','fleet53_classification':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:3163-3179','rust/apps/web/src/backend.rs:4343-4374','rust/apps/web/src/backend.rs:5463-5471','rust/crates/api/session-controller/src/units/u002/commands.rs:396-414','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762'],
  'oracle_refs':['packages/api/session-controller/src/commands.ts:202-210','packages/api/session-controller/src/agent.ts:194-201'],
  'mechanical_evidence':'Exact unary registration still awaits backend.session_rename at backend.rs:5463-5471. That path appends through append_events; a foreign writer failure from resume_session is mapped to session/unavailable at backend.rs:3174-3178. The assembled command plane instead resolves the owner first and agent.rs:758-762 maps AlreadyOwned to session/writer-held with sessionId.',
  'runtime_evidence':{'error_code':obs.get('cross_process_rename_error_code'),'error_message':obs.get('cross_process_rename_error_message'),'error_details':obs.get('cross_process_rename_error_details'),'oracle_expected_error_code':'session/writer-held','check':checks.get('cross_process_rename_error_shape','runtime invalid/blocked')},
  'reproduction':'With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects rejection as session/writer-held with sessionId and no commit; the direct production path returns session/unavailable even while its message says the session is already owned by an active write handle.'
 },
 {
  'id':'WOR-CAND-003','title':'Write-handle rollback remains incomplete on creation/resume/activation failure','severity':'high','status':'residual','fleet45_classification':'residual','fleet53_classification':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:4304-4312','rust/crates/session/session-persistence/src/runtime.rs:190-240','rust/crates/session/session-persistence/src/runtime.rs:482-490','rust/crates/session/session-persistence/src/runtime.rs:534-540','rust/crates/session/session-persistence/src/runtime.rs:619-624','rust/crates/api/session-controller/src/units/u002/live.rs:852-905'],
  'oracle_refs':['packages/core/agent/src/index.ts:182-195','packages/session/session-persistence-jsonl/src/index.ts:514-557','packages/session/session-persistence-jsonl/src/lease.ts:118-134'],
  'mechanical_evidence':'rust/crates/session/session-persistence/src/runtime.rs is byte-identical to fleet53 (sha256 360e2d58913ddd84e8fd42efc18551e4a710e9116b8247a5ffa54df8261e0913). Registration failure still calls detach_without_close; dropping the queue sender lets the worker break without QueueItem::Close, so handle.close/lease/claim rollback is not completed. Direct create likewise propagates flush failure after publication without rollback.',
  'runtime_evidence':'Not forceable through no-fault public probes; exact-source static race/fault defect.',
  'reproduction':'Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.'
 },
 {
  'id':'WOR-CAND-004','title':'Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller','severity':'medium-high','status':'residual-latent','fleet45_classification':'residual-latent','fleet53_classification':'residual-latent',
  'candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:582-602','rust/crates/api/session-controller/src/units/u002/live.rs:852-905','rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120'],
  'oracle_refs':['packages/api/session-controller/src/agent.ts:367-372','packages/api/session-controller/src/agent.ts:404-412'],
  'mechanical_evidence':'u002/agent.rs and u002/live.rs are byte-identical to fleet53. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.',
  'runtime_evidence':'Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.',
  'reproduction':'Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.'
 },
 {
  'id':'WOR-CAND-005','title':'Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held','severity':'high','status':'residual','fleet45_classification':'new-at-direct-central; fleet45 validation-merge evidence stale','fleet53_classification':'residual at direct central',
  'candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:275-303','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762','rust/crates/api/session-controller/src/units/u002/composition.rs:180-206','rust/apps/web/src/backend.rs:4381-4398'],
  'oracle_refs':['packages/api/session-controller/src/agent.ts:181-201'],
  'mechanical_evidence':'u002/agent.rs is byte-identical to fleet53. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.',
  'runtime_evidence':'Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.',
  'reproduction':'Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.'
 }
]
fixed=[
 {
  'id':'WOR-CAND-006','title':'Cold/live projection token-space collision','status':'fixed','fleet53_classification':'new/high at fleet53','severity_at_fleet53':'high',
  'candidate_refs':['rust/apps/web/src/backend.rs:2783-2831','rust/crates/session/session-projection/src/integration.rs:193-195','rust/crates/session/session-projection/src/integration.rs:264-270','rust/apps/web/src/backend.rs:8101-8146'],
  'oracle_refs':['packages/session/session-title/src/index.ts:267-279','packages/session/session-title/tests/projection.spec.ts:35-39'],
  'evidence':'The candidate removed the independent backend token counter: live attachments and backend cold facades both allocate from SessionProjectionRuntime.allocate_facade_token, while projection_baseline_for_session/projection_hints_for_session prefer an attached live facade. Exact regression test cold_catalog_projection_does_not_shadow_live_title_updates covers the fleet53 shape.',
  'runtime_evidence':{'replacement_title_is_oracle_null':checks.get('replacement_title_is_oracle_null','runtime invalid/blocked'),'replacement_title_not_contaminated':checks.get('replacement_title_not_contaminated','runtime invalid/blocked'),'observed_replacement_title':obs.get('replacement_title'),'observed_as_of_seq':obs.get('replacement_as_of_seq')}
 }
]
# Matrix rows: pass means candidate satisfied the specific oracle/validation expectation.
rows=[]
def row(name,expected,observed,result,evidence): rows.append({'check':name,'oracle_expected':expected,'candidate_observed':observed,'result':result,'evidence':evidence})
row('binary freshness','manifest candidate 4e9cc501 and sha256/size match',rv,'pass' if rv.get('commit_matches') and rv.get('sha256_matches') and rv.get('size_matches') else 'fail','binary-verification.txt; build-manifest-copy.json')
row('same-process concurrent duplicate prevention','8 concurrent same-name creates resolve to one reused identity without errors',obs.get('same_process_create'),checks.get('same_process_concurrent_duplicate_prevention','blocked'),'runtime-result.json')
row('cross-process create while writer held','foreign create leaves held session unchanged and mints a replacement',{'returned_session_id':obs.get('replacement_session_id')},checks.get('cross_process_create_mints_replacement_while_writer_held','blocked'),'runtime-result.json')
row('cross-process rename writer ownership error','session/writer-held with sessionId; no foreign commit',obs.get('cross_process_rename_error_code'),checks.get('cross_process_rename_error_shape','blocked'),'runtime-result.json; backend.rs:3163-3179')
row('owner rename commit','holding owner rename commits exactly once',None,checks.get('owner_rename_commits','blocked'),'runtime-result.json')
row('abrupt relaunch recovery','kernel lock release permits blank reclaim without a duplicate',None,checks.get('recovery_after_abrupt_relaunch_reuses_prior_blank','blocked'),'runtime-result.json')
row('event log recovery','owner rename present once; rejected foreign rename absent',obs.get('events_assessment'),checks.get('foreign_rename_not_committed_owner_rename_committed_once','blocked'),'runtime-result.json')
row('post-relaunch list duplicate prevention','held session occurs once',obs.get('held_row_count'),checks.get('relaunch_list_has_single_held_row','blocked'),'runtime-result.json')
row('projection identity isolation','eventless replacement title is null or absent, never the held session title',{'title':obs.get('replacement_title'),'asOfSeq':obs.get('replacement_as_of_seq')},checks.get('replacement_title_is_oracle_null','blocked'),'runtime-result.json; backend.rs:2783-2831')
row('production create command-plane wiring','session/create delegates to ownership-aware command controller','direct backend.session_create registration','fail','backend.rs:5437-5445 vs commands.ts:120-158')
row('production rename command-plane wiring','session/rename resolves through ownership-aware command controller','direct backend.session_rename/append_events registration','fail','backend.rs:5463-5471 and 3163-3179 vs commands.ts:202-210')
row('projection facade identity mechanism','cold and live facades use one collision-free token space and live facades are preferred','central allocate_facade_token plus stable cold tokens and live preference','pass','backend.rs:2783-2831; integration.rs:193-195,264-270')
row('write-handle rollback','all post-acquisition failures close/release/unregister before error visibility','detach_without_close and direct post-publication flush propagation remain','fail','runtime.rs:482-490,534-540,619-624; backend.rs:4304-4312')
row('blankness veto ordering','blankness rechecked inside pre-publication setup','post-publication is_blank check remains','fail','agent.rs:582-602; live.rs:1097-1120')
row('resume failure winner recheck','error path re-reads liveAgent before writer-held','direct map_resume_error','fail','agent.rs:275-303,751-762')
with open(os.path.join(ART,'pass-fail-matrix.json'),'w') as f: json.dump(rows,f,indent=2,sort_keys=True)
failed=[r['check'] for r in rows if r['result']=='fail']
blocked=[r['check'] for r in rows if r['result'] in ('blocked','runtime invalid/blocked')]
now=datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
result={
 'lane':'workspace-ownership-race','status':'fail','central_commit':COMMIT,'candidate_commit':COMMIT,'defect_count':len(defects),'binary_built_at':built,
 'generated_at':now,'artifact_dir':ART,
 'binary_verification':rv,
 'oracle':json.load(open(os.path.join(ART,'oracle-commit.txt'))) if False else {'head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96','status':'clean'},
 'runtime':{
   'result_file':'runtime-result.json','assessment_file':'runtime-assessment.json','status':runtime.get('status'),'valid_for_behavior':bool(valid_runtime),'lock':runtime.get('runtime_lock'),
   'launch_times':(assess.get('launch_times') or {}),'first_attempt':'runtime-result-first-stale-payload-cache.json documents invalid harness cache poisoning; not counted as a product defect',
   'failed_checks':assess.get('failed_checks'), 'passed_checks':assess.get('passed_checks')
 },
 'static_analysis_file':'static-analysis.json','defects':defects,'fixed_or_changed':fixed,
 'artifacts':{'commands':'commands.txt','evidence':'evidence.md','candidate_excerpts':'candidate-excerpts.txt','oracle_excerpts':'oracle-excerpts.txt','backend_test_excerpts':'candidate-backend-tests-excerpts.txt','pass_fail_matrix':'pass-fail-matrix.json','runtime_harness':'runtime_validate.py','runtime_result':'runtime-result.json','runtime_assessment':'runtime-assessment.json','binary_verification':'binary-verification.txt','build_manifest_copy':'build-manifest-copy.json','host_logs':['host-a.stderr.log','host-b.stderr.log','host-c.stderr.log']},
 'summary':'5 active ownership/write-handle defects remain residual at exact 4e9cc501; fleet53 projection token collision WOR-CAND-006 is fixed by centralized facade-token allocation and live-facade preference.'
}
with open(os.path.join(ART,'result.json'),'w') as f: json.dump(result,f,indent=2,sort_keys=True)
# Evidence markdown.
rtlines=[]
for k in ['same_process_concurrent_duplicate_prevention','cross_process_create_mints_replacement_while_writer_held','cross_process_rename_error_shape','owner_rename_commits','recovery_after_abrupt_relaunch_reuses_prior_blank','foreign_rename_not_committed_owner_rename_committed_once','relaunch_list_has_single_held_row','replacement_title_is_oracle_null','replacement_title_not_contaminated']:
    rtlines.append(f"| {k} | {checks.get(k,'blocked/invalid')} |")
md=f"""# fleet54 workspace-ownership-race validation

Candidate: `{COMMIT}` (exact `git show` inspection; no branch checkout). Baseline comparator: fleet53 `{PREV}` artifacts, treated only as prior evidence. TypeScript oracle: clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**FAIL — 5 active defects.** WOR-CAND-001 through WOR-CAND-005 remain residual at exact candidate 4e9cc501. WOR-CAND-006 (the fleet53 cold/live projection token collision) is fixed by the candidate's centralized facade-token allocator, stable backend cold tokens, live-facade preference, and exact regression coverage.

## Runtime freshness and serialization

- Manifest: `build-manifest-copy.json`, candidate `{COMMIT}`, built at `{built}`.
- Verified binary: `/Users/devin/dsh-fleet54-runtime/dsh`; sha256 `{rv.get('sha256')}`, manifest match `{rv.get('sha256_matches')}`, size match `{rv.get('size_matches')}`.
- Binary verification time: `{rv.get('verified_at')}`; independent verification transcript is `binary-verification.txt`.
- First runtime launch: `runtime-result-first-stale-payload-cache.json` launched at 2026-11-29T11:42:11Z after acquiring `/tmp/dsh54-runtime-lock` (wait 492.1128430366516s). That run is invalid as behavioral evidence because the shared legacy payload cache metadata was rooted in deleted `/tmp/dsh50-workspace-ownership-race-runtime`; every create failed before any session existed. This is harness/cache contamination, not counted as a candidate defect.
- Repaired lane-local harness setup uses symlinks plus a small rewritten cache metadata file under the lane temp dir, with no payload/node_modules copying. Final behavioral runtime status: `{runtime.get('status')}`; valid_for_behavior=`{bool(valid_runtime)}`.
- Final launch times: `{json.dumps((assess.get('launch_times') or {}),sort_keys=True)}`.
- No GUI screenshots were applicable: this is a loopback API/ownership probe. Runtime evidence is JSON plus host stderr logs.
- Lock owner/pid and wait are recorded in `runtime-result.json`; the harness removes `/tmp/dsh54-runtime-lock` only after killing its host process tree.

## Runtime check outcomes

| check | result |
|---|---|
""" + "\n".join(rtlines) + f"""

Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`.

## Mechanical oracle comparison

`static-analysis.json` records exact file hashes and lexical wiring checks. Key exact-candidate facts:

- `rust/apps/web/src/backend.rs:5437-5445` registers `session/create` to `backend.session_create`; `backend.rs:4189-4340` directly uses persistence `runtime.create_session`/`flush_session` instead of the assembled command controller. The correct controller exists (`commands.rs:281-337`) and is installed (`backend.rs:2698`) but is not called by create.
- `rust/apps/web/src/backend.rs:5463-5471` registers `session/rename` to `backend.session_rename`; `backend.rs:3163-3179` maps foreign writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).
- `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, and `session-persistence/runtime.rs` are byte-identical to fleet53; rollback, blankness-ordering, and resume-error evidence is therefore current exact-candidate evidence, not copied staleness.
- Projection identity changed mechanically: `backend.rs:2783-2831` uses `self.projections.allocate_facade_token()` for stable cold tokens and prefers live facades; `integration.rs:193-195,264-270` uses the same allocator for live attachments. `backend.rs:8101-8146` is an exact regression test named `cold_catalog_projection_does_not_shadow_live_title_updates`.

## Active defects

"""
for d in defects:
    md+=f"### {d['id']} — {d['title']} ({d['severity']}, {d['status']})\n\n"
    md+=f"- Classification: fleet45/fleet53 overlap: {d['fleet45_classification']} / {d['fleet53_classification']}.\n"
    md+=f"- Candidate refs: {', '.join(d['candidate_refs'])}.\n- Oracle refs: {', '.join(d['oracle_refs'])}.\n"
    md+=f"- Mechanical evidence: {d['mechanical_evidence']}\n- Runtime evidence: {json.dumps(d['runtime_evidence'],sort_keys=True)}\n- Reproduction: {d['reproduction']}\n\n"
md+="""## Fixed/changed fleet53 defect

"""
for d in fixed:
    md+=f"### {d['id']} — {d['title']} ({d['status']})\n\n- Candidate refs: {', '.join(d['candidate_refs'])}.\n- Oracle refs: {', '.join(d['oracle_refs'])}.\n- Evidence: {d['evidence']}\n- Runtime evidence: {json.dumps(d['runtime_evidence'],sort_keys=True)}\n\n"
md+=f"""## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: {json.dumps(failed)}. Blocked/invalid rows, if any: {json.dumps(blocked)}.

## Notes on scope and cleanup

No product source was edited; no commits/pushes/PRs; no branch switching. Runtime temp `/tmp/dsh54-workspace-ownership-race-runtime` is removed by the harness. Artifact files are JSON, logs, small scripts, and source excerpts only; no binaries, node_modules, payload caches, target dirs, or large runtime state were copied.
"""
with open(os.path.join(ART,'evidence.md'),'w') as f: f.write(md)
print(json.dumps({'result':'written','defect_count':len(defects),'valid_runtime':bool(valid_runtime),'failed_rows':failed,'blocked_rows':blocked},indent=2))
