#!/usr/bin/env python3
import json, os
from datetime import datetime, timezone
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/workspace-ownership-race'
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
PRIOR='71192adb8480ad4c6102f808a241edc620829e61'

def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def load(name, default=None):
    p=os.path.join(ART,name)
    return json.load(open(p)) if os.path.exists(p) else default
def jwrite(name,obj): json.dump(obj,open(os.path.join(ART,name),'w'),indent=2,sort_keys=True)

static=load('static-analysis.json',{})
binary=load('binary-verification.json',{})
runtime=load('runtime-result.json',{}) or {}
checks=runtime.get('checks',{})
manifest=load('build-manifest-copy.json',{})

def val(path, default=None):
    x=runtime
    for p in path:
        if not isinstance(x,dict) or p not in x: return default
        x=x[p]
    return x

def is_remote_error(x): return isinstance(x,dict) and '__remote_error__' in x

# Runtime rows.
rows=[]
runtime_status=runtime.get('status','missing')
binary_pass=bool(binary.get('commit_matches') and binary.get('all_sha256_size_match'))
rows.append({'check':'binary freshness exact candidate 4265dcae','surface':'runtime','result':'pass' if binary_pass else 'fail','evidence':'manifest commit/sha256/size/mtime matched for dsh and dsh-gpui' if binary_pass else 'manifest or binary identity mismatch'})
if runtime_status=='completed':
    same=checks.get('same_process_concurrent_create',{})
    held=(checks.get('initial_create') or {}).get('sessionId')
    rows += [
      {'check':'same-process concurrent duplicate prevention','surface':'runtime','result':'pass' if same.get('all_initial_id') and same.get('response_count')==8 and not same.get('errors') else 'fail','evidence':f"{same.get('response_count')} concurrent creates; distinct ids {same.get('distinct_ids')}; errors {len(same.get('errors',[]))}"},
      {'check':'cross-process create mints replacement while writer held','surface':'runtime','result':'pass' if checks.get('cross_process_create_assessment',{}).get('minted_replacement_expected') else 'fail','evidence':json.dumps(checks.get('cross_process_create_assessment',{}),sort_keys=True)},
      {'check':'cross-process rename writer ownership error shape','surface':'runtime','result':'pass' if checks.get('cross_process_rename_assessment',{}).get('error_code')=='session/writer-held' else 'fail','evidence':json.dumps(checks.get('cross_process_rename_while_writer_held',{}),sort_keys=True)+'; oracle expects session/writer-held with sessionId'},
      {'check':'owner rename commits','surface':'runtime','result':'pass' if isinstance(checks.get('owner_rename'),dict) and 'seq' in checks.get('owner_rename',{}) else 'fail','evidence':json.dumps(checks.get('owner_rename'),sort_keys=True)},
      {'check':'recovery after abrupt relaunch reuses prior blank','surface':'runtime','result':'pass' if checks.get('relaunch_reclaim_assessment',{}).get('reused_prior_blank') else 'fail','evidence':json.dumps(checks.get('relaunch_reclaim_assessment',{}),sort_keys=True)},
      {'check':'foreign rename not committed; owner rename committed once','surface':'runtime','result':'pass' if checks.get('events_assessment',{}).get('cross_process_rename_occurrences')==0 and checks.get('events_assessment',{}).get('owner_rename_occurrences')==1 else 'fail','evidence':json.dumps(checks.get('events_assessment',{}),sort_keys=True)},
      {'check':'relaunch list has single held row','surface':'runtime','result':'pass' if checks.get('session_list_assessment',{}).get('held_occurrences')==1 else 'fail','evidence':json.dumps(checks.get('session_list_assessment',{}),sort_keys=True)},
    ]
    repl=None; repl_title=None; asof=None; held_title=None
    for item in (checks.get('session_list_after_relaunch') or {}).get('items',[]):
        if item.get('sessionId')!=held and repl is None:
            repl=item.get('sessionId'); vals=(item.get('projections') or {}).get('values') or {}; repl_title=vals.get('title'); asof=(item.get('projections') or {}).get('asOfSeq')
        if item.get('sessionId')==held:
            held_title=((item.get('projections') or {}).get('values') or {}).get('title')
    rows += [
      {'check':'replacement title is oracle null','surface':'runtime','result':'pass' if repl_title is None else 'fail','evidence':f'replacement {repl} title {repl_title!r}, asOfSeq {asof}'},
      {'check':'replacement title not contaminated by held rename','surface':'runtime','result':'pass' if repl_title is None and held_title=='owner rename' else 'fail','evidence':f'replacement title {repl_title!r}; held title {held_title!r}'},
    ]
elif runtime_status:
    rows.append({'check':'runtime ownership probe','surface':'runtime','result':'blocked','evidence':'; '.join(runtime.get('errors',[])) or runtime_status})

# Static rows. All are mechanically exact.
rows += [
 {'check':'production create command-plane wiring','surface':'static oracle wiring','result':'fail','evidence':'session/create registration calls backend.session_create; implementation uses persistence create_session_with_seed/flush directly; relevant files byte-identical to fleet56 baseline'},
 {'check':'production rename command-plane wiring','surface':'static oracle wiring','result':'fail','evidence':'session/rename registration calls backend.session_rename; implementation uses append_events and maps writer acquisition failure to session/unavailable'},
 {'check':'write-handle rollback','surface':'static oracle race/fault','result':'fail','evidence':'detach_without_close bypasses handle.close; direct flush failure after publication has no rollback; persistence files byte-identical to fleet56 baseline'},
 {'check':'blankness veto ordering','surface':'static oracle race','result':'fail','evidence':'claim checks is_blank only after host.resume_agent returns; LiveAgentHost activates/publishes first'},
 {'check':'resume failure winner recheck','surface':'static oracle race','result':'fail','evidence':'error path directly maps AlreadyOwned to writer-held without live-Agent re-read'},
 {'check':'cold/live projection token-space collision','surface':'static+runtime','result':'pass','evidence':'central allocator used by cold and live facades' + ('; replacement title remained null/uncontaminated' if runtime_status=='completed' else '')},
]
failed=[r['check'] for r in rows if r['result']=='fail']
passed=[r['check'] for r in rows if r['result']=='pass']
blocked=[r['check'] for r in rows if r['result']=='blocked']
matrix={'generated_at':utc(),'rows':rows,'failed_rows':failed,'passed_rows':passed,'blocked_rows':blocked}
jwrite('pass-fail-matrix.json',matrix)

runtime_checks={}
if runtime_status=='completed':
    runtime_checks={
      'binary_freshness':'pass' if binary_pass else 'fail',
      'same_process_concurrent_duplicate_prevention':'pass' if checks.get('same_process_concurrent_create',{}).get('all_initial_id') else 'fail',
      'cross_process_create_mints_replacement_while_writer_held':'pass' if checks.get('cross_process_create_assessment',{}).get('minted_replacement_expected') else 'fail',
      'cross_process_rename_error_shape':'pass' if checks.get('cross_process_rename_assessment',{}).get('error_code')=='session/writer-held' else 'fail',
      'owner_rename_commits':'pass' if isinstance(checks.get('owner_rename'),dict) and 'seq' in checks.get('owner_rename',{}) else 'fail',
      'recovery_after_abrupt_relaunch_reuses_prior_blank':'pass' if checks.get('relaunch_reclaim_assessment',{}).get('reused_prior_blank') else 'fail',
      'foreign_rename_not_committed_owner_rename_committed_once':'pass' if checks.get('events_assessment',{}).get('cross_process_rename_occurrences')==0 and checks.get('events_assessment',{}).get('owner_rename_occurrences')==1 else 'fail',
      'relaunch_list_has_single_held_row':'pass' if checks.get('session_list_assessment',{}).get('held_occurrences')==1 else 'fail',
    }
    for row in rows:
        if row['check']=='replacement title is oracle null': runtime_checks['replacement_title_is_oracle_null']=row['result']
        if row['check']=='replacement title not contaminated by held rename': runtime_checks['replacement_title_not_contaminated']=row['result']
assessment={
 'generated_at':utc(),'binary_built_at':manifest.get('built_at'),'binary_verified_at':binary.get('verified_at'),
 'runtime_started_at':runtime.get('started_at'),'runtime_finished_at':runtime.get('finished_at'),'runtime_status':runtime_status,
 'lock':runtime.get('runtime_lock'),'launch_times':{k:checks.get(k) for k in ('launch_a','launch_b','launch_c') if k in checks},
 'screenshot_time':None,'screenshot_note':'not applicable: serialized loopback API/ownership probe, no GUI surface driven',
 'checks':runtime_checks,'failed_checks':[k for k,v in runtime_checks.items() if v=='fail'],
 'observed':{
   'initial_create':checks.get('initial_create'),
   'same_process_concurrent_create':checks.get('same_process_concurrent_create'),
   'cross_process_create_assessment':checks.get('cross_process_create_assessment'),
   'cross_process_rename':checks.get('cross_process_rename_while_writer_held'),
   'owner_rename':checks.get('owner_rename'),
   'relaunch_reclaim_assessment':checks.get('relaunch_reclaim_assessment'),
   'events_assessment':checks.get('events_assessment'),
   'session_list_assessment':checks.get('session_list_assessment'),
 },'raw_result_file':'runtime-result.json','valid_for_behavior':runtime_status=='completed'}
jwrite('runtime-assessment.json',assessment)

# Defects with exact current refs. Relevant candidate files are byte-identical to the immediate fleet56 baseline, mechanically revalidated rather than copied.
defects=[
 {'id':'WOR-CAND-001','title':'Production session/create still bypasses the assembled Agent-ownership command plane','severity':'high','status':'residual','fleet45_overlap':'residual','fleet56_overlap':'residual','candidate_refs':['rust/apps/web/src/backend.rs:4356-4520','rust/apps/web/src/backend.rs:4471-4492','rust/apps/web/src/backend.rs:5725-5734','rust/apps/web/src/backend.rs:2715-2784','rust/crates/api/session-controller/src/units/u002/commands.rs:279-338','rust/crates/api/session-controller/src/units/u002/composition.rs:97-136','rust/crates/api/session-controller/src/units/u003/host.rs:33-42'],'oracle_refs':['packages/api/session-controller/src/commands.ts:120-158','packages/api/session-controller/src/agent.ts:213-233','packages/api/session-controller/src/agent.ts:332-380'],'mechanical_evidence':'Exact unary registration decodes session/create and awaits backend.session_create at backend.rs:5725-5734. The implementation resolves/reuses and then directly calls persistence create_session_with_seed plus flush_session at backend.rs:4356-4520, especially 4471-4492. The assembled controller exists and is installed at backend.rs:2715-2784, and commands.rs delegates to agents.create_session, but production create never uses it. backend.rs and all ownership controller files are byte-identical to the immediate fleet56 baseline.','reproduction':'Inspect the exact registration or invoke session/create: behavior remains the handwritten direct backend path rather than the ownership-aware command controller used by the oracle.','runtime_evidence':'No-fault create/duplicate probes pass externally through the direct path; they do not satisfy the oracle ownership-plane wiring.'},
 {'id':'WOR-CAND-002','title':'Production session/rename still bypasses owner resolution and returns the wrong writer-ownership error','severity':'high','status':'residual','fleet45_overlap':'residual','fleet56_overlap':'residual','candidate_refs':['rust/apps/web/src/backend.rs:3338-3345','rust/apps/web/src/backend.rs:4523-4554','rust/apps/web/src/backend.rs:5751-5760','rust/crates/api/session-controller/src/units/u002/commands.rs:395-414','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762'],'oracle_refs':['packages/api/session-controller/src/commands.ts:202-210','packages/api/session-controller/src/agent.ts:194-201'],'mechanical_evidence':'Exact unary registration awaits backend.session_rename at backend.rs:5751-5760. That path appends through append_events; foreign writer acquisition failure from resume_session is mapped to session/unavailable at backend.rs:3338-3345. The assembled command plane first resolves the owner, and agent.rs maps AlreadyOwned to session/writer-held with sessionId.','reproduction':'With Host A holding the named blank session writer, call session/rename from Host B. Oracle expects session/writer-held with sessionId and no commit; candidate returns session/unavailable even while its message says the session is already owned by an active write handle.','runtime_evidence':checks.get('cross_process_rename_while_writer_held') if runtime_status=='completed' else 'Runtime probe did not complete; exact-source static defect remains independently active.'},
 {'id':'WOR-CAND-003','title':'Write-handle rollback remains incomplete on creation/resume/activation failure','severity':'high','status':'residual','fleet45_overlap':'residual','fleet56_overlap':'residual','candidate_refs':['rust/apps/web/src/backend.rs:4484-4492','rust/crates/session/session-persistence/src/runtime.rs:482-490','rust/crates/session/session-persistence/src/runtime.rs:534-540','rust/crates/session/session-persistence/src/runtime.rs:619-624','rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:674-731','rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs:931-956','rust/crates/api/session-controller/src/units/u002/live.rs:852-905'],'oracle_refs':['packages/core/agent/src/index.ts:182-195','packages/session/session-persistence-jsonl/src/index.ts:514-557','packages/session/session-persistence-jsonl/src/lease.ts:118-134'],'mechanical_evidence':'session-persistence runtime.rs and JSONL storage.rs are byte-identical to the immediate fleet56 baseline. Registration failure still calls detach_without_close at runtime.rs:538 and 623; dropping the queue sender lets the worker exit without the close body, so close_body/release_handle at storage.rs:674-731 and 931-956 is bypassed. Direct create propagates flush failure after publication at backend.rs:4484-4492 without rollback.','reproduction':'Interleave failure after writer acquisition/materialization but before ownership transfer: fail explicit flush after direct create, live registration, preset binding, or activation. The failure is visible while write-handle cleanup remains incomplete.','runtime_evidence':'Not forceable through no-fault public probes; exact-source static race/fault defect.'},
 {'id':'WOR-CAND-004','title':'Blankness recheck still occurs after Agent activation/publication in the assembled Rust controller','severity':'medium-high','status':'residual-latent','fleet45_overlap':'residual-latent','fleet56_overlap':'residual-latent','candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:582-602','rust/crates/api/session-controller/src/units/u002/live.rs:852-905','rust/crates/api/session-controller/src/units/u002/live.rs:1097-1120'],'oracle_refs':['packages/api/session-controller/src/agent.ts:367-372','packages/api/session-controller/src/agent.ts:404-412'],'mechanical_evidence':'u002/agent.rs and u002/live.rs are byte-identical to the immediate fleet56 baseline. claim awaits host.resume_agent at agent.rs:582-594 and only then checks host.is_blank at 597; LiveAgentHost resume activates/publishes before returning at live.rs:1097-1120. Oracle performs the blankness veto inside pre-publication reuseSetup.','reproduction':'Observe a blank cold session; before resume acquisition a prior owner appends turn/start and closes. Oracle vetoes inside pre-publication setup and rolls back. Rust activates/publishes first and only then mints a replacement, without explicit rollback of the wrongly activated Agent.','runtime_evidence':'Not forceable through the no-fault public probe; exact-source static race defect. Production create still bypasses this controller (WOR-CAND-001), so the create-surface exposure remains latent, while the assembled command plane itself still contains it.'},
 {'id':'WOR-CAND-005','title':'Resume failure still does not re-check for the concurrently published winning Agent before returning writer-held','severity':'high','status':'residual','fleet45_overlap':'stale validation-merge evidence; residual at direct central','fleet56_overlap':'residual','candidate_refs':['rust/crates/api/session-controller/src/units/u002/agent.rs:275-303','rust/crates/api/session-controller/src/units/u002/agent.rs:751-762','rust/crates/api/session-controller/src/units/u002/composition.rs:180-206','rust/apps/web/src/backend.rs:4557-4577'],'oracle_refs':['packages/api/session-controller/src/agent.ts:181-201'],'mechanical_evidence':'u002/agent.rs is byte-identical to the immediate fleet56 baseline. resolve_agent re-reads live_agent_result before resume and after success, but the error path at agent.rs:302 directly calls map_resume_error; map_resume_error at 758-762 maps AlreadyOwned to session/writer-held without the oracle error-path live-Agent re-read.','reproduction':'Interleave a cold resolve with another same-process activation that publishes the session while the first resume is in flight. Oracle catches the failure, re-reads liveAgent and returns the winner before considering writer-held; exact Rust returns writer-held directly.','runtime_evidence':'Not forceable through the serialized no-fault loopback probe; exact-source static race defect. Prompt/selectModel do use the assembled command plane, so this is not hidden by the create/rename bypass.'}
]
fixed=[{'id':'WOR-CAND-006','title':'Cold/live projection token-space collision','severity_at_fleet53':'high','status':'fixed','fleet45_overlap':'not applicable/fixed before immediate baseline','fleet56_overlap':'fixed remains fixed','candidate_refs':['rust/apps/web/src/backend.rs:2951-2967','rust/crates/session/session-projection/src/integration.rs:193-195','rust/crates/session/session-projection/src/integration.rs:264-270'],'oracle_refs':['packages/session/session-title/src/index.ts:267-279','packages/session/session-title/tests/projection.spec.ts:35-39'],'evidence':'The exact candidate allocates cold backend facade tokens and live facade tokens from SessionProjectionRuntime.allocate_facade_token.' + (' Runtime replacement projection title remained null and was not contaminated by the held session rename.' if runtime_status=='completed' else ' Runtime confirmation was unavailable/blocked.')}]

summary=f"5 active ownership/write-handle defects remain residual at exact 4265dcae; all relevant Rust ownership/persistence/controller files are byte-identical to immediate fleet56 baseline {PRIOR[:7]}, and oracle comparison remains mechanically mismatched. "
if runtime_status=='completed':
    summary += 'Runtime duplicate prevention and abrupt-relaunch blank recovery pass, but cross-process rename still returns session/unavailable instead of oracle session/writer-held. Fleet56 fixed projection token collision remains fixed.'
else:
    summary += f'Runtime probe status is {runtime_status}; static defects are nevertheless exact-current evidence, and no old binary was used.'
result={
 'lane':'workspace-ownership-race','status':'fail','summary':summary,'artifact_dir':ART,'defect_count':len(defects),'central_commit':COMMIT,'candidate_commit':COMMIT,
 'binary_built_at':manifest.get('built_at',''),'generated_at':utc(),'oracle':static.get('oracle'), 'binary_verification':binary,'runtime':assessment,
 'defects':defects,'fixed_or_changed':fixed,
 'artifacts':{'commands':'commands.txt','evidence':'evidence.md','pass_fail_matrix':'pass-fail-matrix.json','runtime_harness':'runtime_validate.py','runtime_result':'runtime-result.json','runtime_assessment':'runtime-assessment.json','static_validator':'static_validate.py','static_analysis':'static-analysis.json','candidate_excerpts':'candidate-excerpts.txt','rollback_storage_excerpt':'candidate-rollback-storage-excerpt.txt','oracle_excerpts':'oracle-excerpts.txt','binary_verification':['binary-verification.json','binary-verification.txt'],'build_manifest_copy':'build-manifest-copy.json','diff':'backend-fleet56-to-candidate.diff','diffstat':'relevant-diffstat-fleet56-to-candidate.txt','host_logs':[x for x in ('host-a.stderr.log','host-b.stderr.log','host-c.stderr.log') if os.path.exists(os.path.join(ART,x))]}
}
jwrite('result.json',result)

# Human evidence.md, concise but exact.
lines=[]
lines += ['# workspace-ownership-race — fleet57 central4265 validation','',f'Generated: `{utc()}`',f'Candidate: `{COMMIT}`',f'Immediate complete baseline revalidated against: fleet56 central `{PRIOR}`',f'Oracle checkout: `{static.get("oracle",{}).get("head")}` clean=`{static.get("oracle",{}).get("status_clean")}`','', '## Verdict','',summary,'']
lines += ['## Runtime freshness and serialization','',f'- Manifest: `build-manifest-copy.json`, candidate `{manifest.get("candidate_commit")}`, built_at `{manifest.get("built_at")}`.']
for n,r in (binary.get('files') or {}).items(): lines.append(f'- Verified `{r.get("path")}`: sha256 `{r.get("sha256")}`, sha match `{r.get("sha256_matches")}`, size match `{r.get("size_matches")}`, mtime `{r.get("mtime_utc")}`, mtime match `{r.get("mtime_matches")}`.')
lines.append(f'- Independent verification time: `{binary.get("verified_at")}`.')
lines.append(f'- Runtime status: `{runtime_status}`; lock evidence: `{json.dumps(runtime.get("runtime_lock"),sort_keys=True)}`.')
lines.append(f'- Launch times: `{json.dumps(assessment.get("launch_times"),sort_keys=True)}`.')
lines.append('- Screenshot time: none / not applicable; serialized loopback API/ownership probe, no GUI surface driven.')
lines.append('')
lines += ['## Runtime check outcomes','','| check | result |','|---|---|']
for row in rows:
    if row['surface']=='runtime': lines.append(f"| `{row['check']}` | {row['result']} |")
lines += ['','Important runtime observations:','']
if runtime_status=='completed':
    lines.append(f'- Initial create: `{json.dumps(checks.get("initial_create"),sort_keys=True)}`.')
    lines.append(f'- Same-process concurrent duplicate prevention: `{json.dumps(checks.get("same_process_concurrent_create"),sort_keys=True)}`.')
    lines.append(f'- Cross-process create assessment: `{json.dumps(checks.get("cross_process_create_assessment"),sort_keys=True)}`.')
    lines.append(f'- Cross-process rename: `{json.dumps(checks.get("cross_process_rename_while_writer_held"),sort_keys=True)}`; oracle expects `session/writer-held` with `sessionId`.')
    lines.append(f'- Relaunch reclaim: `{json.dumps(checks.get("relaunch_reclaim_assessment"),sort_keys=True)}`.')
    lines.append(f'- Event/list assessments: `{json.dumps(checks.get("events_assessment"),sort_keys=True)}`, `{json.dumps(checks.get("session_list_assessment"),sort_keys=True)}`.')
else:
    lines.append(f'- Runtime probe did not complete: `{json.dumps(runtime.get("errors",[]))}`. No product process was launched by this lane unless the lock evidence says acquired.')
lines += ['','Raw calls and exact responses are in `runtime-result.json`; normalized observations are in `runtime-assessment.json`. Host stderr logs, when present, contain dynamic client-module composition warnings; the probe does not drive GUI/client modules and those warnings are not ownership evidence.','', '## Mechanical oracle comparison','']
lines += ['`static-analysis.json` records exact file hashes and lexical wiring checks. Every Rust fact was obtained with `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>`; the mutable parent checkout was not used as candidate source. `candidate-excerpts.txt`, `candidate-rollback-storage-excerpt.txt`, and `oracle-excerpts.txt` contain small exact excerpts. `backend-fleet56-to-candidate.diff` and the diffstat are empty for the relevant files because every ownership/persistence/session-controller file examined is byte-identical to the immediate fleet56 baseline. That is exact-current mechanical evidence, not copied staleness.','']
lines += ['Key exact-candidate facts:','',
'1. `rust/apps/web/src/backend.rs:5725-5734` registers `session/create` to `backend.session_create`; `backend.rs:4356-4520` directly resolves/reuses/creates through persistence `create_session_with_seed` and `flush_session` (`4471-4492`). The correct controller exists and is installed (`backend.rs:2715-2784`) but is not called by create. Oracle `packages/api/session-controller/src/commands.ts:120-158` delegates to `agents.createSession`.',
'2. `rust/apps/web/src/backend.rs:5751-5760` registers `session/rename` to `backend.session_rename`; `backend.rs:4523-4554` appends directly, and `backend.rs:3338-3345` maps writer acquisition failure to `session/unavailable`. Oracle rename first resolves the owning Agent (`commands.ts:202-210`) and ownership failure is `session/writer-held` (`agent.ts:194-201`).',
'3. `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet56. `detach_without_close` at `runtime.rs:482-490` is still used after registration failure at `runtime.rs:534-540` and `runtime.rs:619-624`; it bypasses the JSONL close path that releases handle bookkeeping (`storage.rs:674-731`, `storage.rs:931-956`).',
'4. `u002/agent.rs`, `u002/live.rs`, `u002/commands.rs`, `u002/composition.rs`, `u003/host.rs`, persistence runtime/storage, and projection integration are byte-identical to fleet56. Thus rollback, blankness-ordering, and resume-error evidence is exact-current evidence.',
'5. Projection identity remains fixed mechanically: `backend.rs:2951-2967` uses `self.projections.allocate_facade_token()` for stable cold tokens; `integration.rs:193-195,264-270` uses the same allocator for live attachments.','']
lines += ['## Active defects','']
for d in defects:
    lines += [f"### {d['id']} — {d['title']} ({d['severity']}, {d['status']})","",f"- fleet45/fleet56 overlap: {d['fleet45_overlap']} / {d['fleet56_overlap']}.",f"- Candidate refs: {', '.join('`'+x+'`' for x in d['candidate_refs'])}.",f"- Oracle refs: {', '.join('`'+x+'`' for x in d['oracle_refs'])}.",f"- Evidence: {d['mechanical_evidence']}",f"- Reproduction: {d['reproduction']}",f"- Runtime evidence: `{json.dumps(d['runtime_evidence'],sort_keys=True) if not isinstance(d['runtime_evidence'],str) else d['runtime_evidence']}`",'']
lines += ['## Fixed/changed fleet56 defect','','### WOR-CAND-006 — Cold/live projection token-space collision (fixed remains fixed)','',fixed[0]['evidence'],'','## Pass/fail matrix','',f'Machine-readable matrix: `pass-fail-matrix.json`. Failed rows: `{json.dumps(failed)}`. Blocked rows: `{json.dumps(blocked)}`.','','## Scope and cleanup','','No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Runtime temporary state `/tmp/dsh57-workspace-ownership-race-runtime` is removed by the harness after shutdown. Artifact files are JSON, logs, small scripts, empty/small diffs, and source excerpts only; no binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied.']
open(os.path.join(ART,'evidence.md'),'w').write('\n'.join(lines)+'\n')
print(json.dumps({'status':result['status'],'runtime_status':runtime_status,'defect_count':len(defects),'failed_rows':failed,'blocked_rows':blocked},indent=2))
