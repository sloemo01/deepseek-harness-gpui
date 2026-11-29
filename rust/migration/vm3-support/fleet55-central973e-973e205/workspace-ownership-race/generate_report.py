#!/usr/bin/env python3
import json,os
from datetime import datetime,timezone
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/workspace-ownership-race'
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def load(name): return json.load(open(os.path.join(ART,name)))
static=load('static-analysis.json')
runtime=load('runtime-assessment.json')
raw=load('runtime-result.json')
binary=load('binary-verification.json')
generated=utc()
obs=runtime['observed']
checks=runtime['checks']
matrix_rows=[
 {'surface':'runtime','check':'binary freshness exact candidate 973e2052','result':checks['binary_freshness'],'evidence':'runtime-assessment.json + binary-verification.json'},
 {'surface':'runtime','check':'same-process concurrent duplicate prevention','result':checks['same_process_concurrent_duplicate_prevention'],'evidence':'8 concurrent session/create calls all returned the held id'},
 {'surface':'runtime','check':'cross-process create mints replacement while writer held','result':checks['cross_process_create_mints_replacement_while_writer_held'],'evidence':'Host B returned replacement session-2ef631c6-3279-49c0-b34a-58d4ad445a08 rather than held id'},
 {'surface':'runtime','check':'cross-process rename writer ownership error shape','result':checks['cross_process_rename_error_shape'],'evidence':'observed session/unavailable; oracle expects session/writer-held'},
 {'surface':'runtime','check':'owner rename commits','result':checks['owner_rename_commits'],'evidence':'owner rename returned seq 3'},
 {'surface':'runtime','check':'recovery after abrupt relaunch reuses prior blank','result':checks['recovery_after_abrupt_relaunch_reuses_prior_blank'],'evidence':'Host C create returned wo-held-1795954951'},
 {'surface':'runtime','check':'foreign rename not committed; owner rename committed once','result':checks['foreign_rename_not_committed_owner_rename_committed_once'],'evidence':'foreign title count 0; owner title count 1'},
 {'surface':'runtime','check':'relaunch list has single held row','result':checks['relaunch_list_has_single_held_row'],'evidence':'held row count 1'},
 {'surface':'runtime','check':'replacement title is oracle null','result':checks['replacement_title_is_oracle_null'],'evidence':'replacement title null'},
 {'surface':'runtime','check':'replacement title not contaminated by held rename','result':checks['replacement_title_not_contaminated'],'evidence':'replacement title is null, not owner rename'},
 {'surface':'static oracle wiring','check':'production create command-plane wiring','result':'fail','evidence':'session/create registration calls backend.session_create; implementation uses persistence create_session_with_seed/flush directly'},
 {'surface':'static oracle wiring','check':'production rename command-plane wiring','result':'fail','evidence':'session/rename registration calls backend.session_rename; implementation uses append_events and maps acquisition failure to session/unavailable'},
 {'surface':'static oracle race/fault','check':'write-handle rollback','result':'fail','evidence':'detach_without_close bypasses handle.close; direct flush failure after publication has no rollback'},
 {'surface':'static oracle race','check':'blankness veto ordering','result':'fail','evidence':'claim checks is_blank only after host.resume_agent returns; LiveAgentHost activates/publishes first'},
 {'surface':'static oracle race','check':'resume failure winner recheck','result':'fail','evidence':'error path directly maps AlreadyOwned to writer-held without live-Agent re-read'},
 {'surface':'static+runtime','check':'cold/live projection token-space collision','result':'pass','evidence':'central allocator used by cold and live facades; replacement title remained null/uncontaminated'},
]
passfail={'generated_at':generated,'rows':matrix_rows,'failed_rows':[r['check'] for r in matrix_rows if r['result']=='fail'],'passed_rows':[r['check'] for r in matrix_rows if r['result']=='pass']}
defects=[
 {
  'id':'WOR-CAND-001','title':'Production session/create still bypasses the assembled Agent-ownership command plane','status':'residual','severity':'high','fleet45_overlap':'residual','fleet54_overlap':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:4392-4486','rust/apps/web/src/backend.rs:4475-4483','rust/apps/web/src/backend.rs:5706-5715','rust/apps/web/src/backend.rs:2706-2775','rust/crates/api/session-controller/src/units/u002/commands.rs:281-337','rust/crates/api/session-controller/src/units/u002/composition.rs:97-136','rust/crates/api/session-controller/src/units/u003/host.rs:33-42'],
  'oracle_refs':['packages/api/session-controller/src/commands.ts:120-158','packages/api/session-controller/src/agent.ts:213-233','packages/api/session-controller/src/agent.ts:332-380'],
  'mechanical_evidence':'Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5706-5715. The implementation resolves/reuses and then directly calls persistence create_session_with_seed plus flush_session at backend.rs:4392-4486. The assembled controller exists and is installed at backend.rs:2706-2775, and commands.rs:313-322 delegates to agents.create_session, but production create never uses it. The post-fleet54 permission seed changed create_session to create_session_with_seed; this is an implementation change, not a fix to the ownership-plane bypass.',
  'runtime_evidence':'No-fault create/duplicate probes pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.',
  'reproduction':'Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.'
 },
 {
  'id':'WOR-CAND-002','title':'Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error','status':'residual','severity':'high','fleet45_overlap':'residual','fleet54_overlap':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:3321-3337','rust/apps/web/src/backend.rs:4514-4546','rust/apps/web/src/backend.rs:5732-5741','rust/crates/api/session-controller/src/units/u002/commands.rs:396-414','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762'],
  'oracle_refs':['packages/api/session-controller/src/commands.ts:202-210','packages/api/session-controller/src/agent.ts:194-201'],
  'mechanical_evidence':'Exact unary registration awaits backend.session_rename at backend.rs:5732-5741. That path appends through append_events; foreign writer acquisition failure from resume_session is mapped to session/unavailable at backend.rs:3332-3337. The assembled command plane first resolves the owner at commands.rs:396-397, and agent.rs:758-762 maps AlreadyOwned to session/writer-held with sessionId.',
  'runtime_evidence':{'check':'fail','error_code':obs['cross_process_rename_error_code'],'error_details':obs['cross_process_rename_error_details'],'error_message':obs['cross_process_rename_error_message'],'oracle_expected_error_code':'session/writer-held'},
  'reproduction':'With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects session/writer-held with sessionId and no commit; exact candidate returns session/unavailable even while its message says the session is already owned by an active write handle.'
 },
 {
  'id':'WOR-CAND-003','title':'Write-handle rollback remains incomplete on creation/resume/activation failure','status':'residual','severity':'high','fleet45_overlap':'residual','fleet54_overlap':'residual',
  'candidate_refs':['rust/apps/web/src/backend.rs:4475-4483','rust/crates/session/session-persistence/src/runtime.rs:190-240','rust/crates/session/session-persistence/src/runtime.rs:482-490','rust/crates/session/session-persistence/src/runtime.rs:534-540','rust/crates/session/session-persistence/src/runtime.rs:619-624','rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731','rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:931-956','rust/crates/api/session-controller/src/units/u002/live.rs:852-905'],
  'oracle_refs':['packages/core/agent/src/index.ts:182-195','packages/session/session-persistence-jsonl/src/index.ts:514-557','packages/session/session-persistence-jsonl/src/lease.ts:118-134'],
  'mechanical_evidence':'session-persistence runtime.rs and JSONL storage.rs are byte-identical to fleet54. Registration failure still calls detach_without_close at runtime.rs:534-540 and 619-624; dropping the queue sender lets the worker exit without QueueItem::Close, so close_body/release_handle at storage.rs:674-731 and 945-956 is bypassed. Direct create propagates flush failure after publication at backend.rs:4480-4483 without rollback.',
  'runtime_evidence':'Not forceable through no-fault public probes; exact-source static race/fault defect.',
  'reproduction':'Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.'
 },
 {
  'id':'WOR-CAND-004','title':'Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller','status':'residual-latent','severity':'medium-high','fleet45_overlap':'residual-latent','fleet54_overlap':'residual-latent',
  'candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:582-602','rust/crates/api/session-controller/src/units/u002/live.rs:852-905','rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120'],
  'oracle_refs':['packages/api/session-controller/src/agent.ts:367-372','packages/api/session-controller/src/agent.ts:404-412'],
  'mechanical_evidence':'u002/agent.rs and u002/live.rs are byte-identical to fleet54. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.',
  'runtime_evidence':'Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.',
  'reproduction':'Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.'
 },
 {
  'id':'WOR-CAND-005','title':'Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held','status':'residual','severity':'high','fleet45_overlap':'stale validation-merge evidence; residual at direct central','fleet54_overlap':'residual',
  'candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:275-303','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762','rust/crates/api/session-controller/src/units/u002/composition.rs:180-206','rust/apps/web/src/backend.rs:4552-4568'],
  'oracle_refs':['packages/api/session-controller/src/agent.ts:181-201'],
  'mechanical_evidence':'u002/agent.rs is byte-identical to fleet54. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.',
  'runtime_evidence':'Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.',
  'reproduction':'Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.'
 }
]
fixed=[
 {'id':'WOR-CAND-006','title':'Cold/live projection token-space collision','status':'fixed','severity_at_fleet53':'high','fleet54_overlap':'fixed remains fixed',
  'candidate_refs':['rust/apps/web/src/backend.rs:2941-2957','rust/crates/session/session-projection/src/integration.rs:193-195','rust/crates/session/session-projection/src/integration.rs:264-270'],
  'oracle_refs':['packages/session/session-title/src/index.ts:267-279','packages/session/session-title/tests/projection.spec.ts:35-39'],
  'evidence':'The exact candidate still allocates cold backend facade tokens and live facade tokens from SessionProjectionRuntime.allocate_facade_token. Runtime replacement projection title remained null and was not contaminated by the held session rename.',
  'runtime_evidence':{'observed_as_of_seq':obs.get('replacement_as_of_seq'),'observed_replacement_title':obs.get('replacement_title'),'replacement_title_is_oracle_null':checks['replacement_title_is_oracle_null'],'replacement_title_not_contaminated':checks['replacement_title_not_contaminated']}
 }
]
result={
 'lane':'workspace-ownership-race','status':'fail','central_commit':'973e20525b92dc7cd03d9f693c4dac30531dc9eb','candidate_commit':'973e20525b92dc7cd03d9f693c4dac30531dc9eb','artifact_dir':ART,'generated_at':generated,'defect_count':len(defects),'binary_built_at':binary['built_at'],
 'summary':'5 active ownership/write-handle defects remain residual at exact 973e2052; runtime duplicate prevention and abrupt-relaunch blank recovery pass, but cross-process rename still returns session/unavailable instead of oracle session/writer-held. Fleet54 fixed projection token collision remains fixed.',
 'binary_verification':binary,
 'oracle':static['oracle'],
 'runtime':{'status':runtime['runtime_status'],'valid_for_behavior':True,'result_file':'runtime-result.json','assessment_file':'runtime-assessment.json','failed_checks':runtime['failed_checks'],'passed_checks':runtime['passed_checks'],'launch_times':runtime['launch_times'],'lock':runtime['runtime_lock']},
 'static_analysis_file':'static-analysis.json','defects':defects,'fixed_or_changed':fixed,
 'artifacts':{'evidence':'evidence.md','pass_fail_matrix':'pass-fail-matrix.json','runtime_harness':'runtime_validate.py','runtime_result':'runtime-result.json','runtime_assessment':'runtime-assessment.json','host_logs':['host-a.stderr.log','host-b.stderr.log','host-c.stderr.log'],'static_validator':'static_validate.py','static_analysis':'static-analysis.json','candidate_excerpts':'candidate-excerpts.txt','oracle_excerpts':'oracle-excerpts.txt','rollback_storage_excerpt':'candidate-rollback-storage-excerpt.txt','backend_diff_from_fleet54':'backend-fleet54-to-candidate.diff','diffstat':'relevant-diffstat-fleet54-to-candidate.txt','binary_verification':['binary-verification.json','binary-verification.txt'],'build_manifest_copy':'build-manifest-copy.json','commands':'commands.txt'}
}
with open(os.path.join(ART,'defects.json'),'w') as f: json.dump({'generated_at':generated,'defects':defects,'fixed_or_changed':fixed},f,indent=2,sort_keys=True)
with open(os.path.join(ART,'pass-fail-matrix.json'),'w') as f: json.dump(passfail,f,indent=2,sort_keys=True)
with open(os.path.join(ART,'result.json'),'w') as f: json.dump(result,f,indent=2,sort_keys=True)
print(json.dumps({'result':'written','defect_count':len(defects),'generated_at':generated},indent=2))
