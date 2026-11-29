import json, os, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-rwe-tools-residual')

def load(name,default=None):
    p=ART/name
    if not p.exists(): return default
    try: return json.loads(p.read_text())
    except Exception: return default

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=load('static-analysis.json',{})
post=load('runtime-postprocess.json',{})
summary=load('runtime-summary.json',{})
analysis=load('runtime-event-analysis.json',{})
wire=load('runtime-wire-schemas.json',{})
binfacts=load('binary-verification.json',{})
now=utc()
rwe_calls=(post.get('rwe_call_counts') or {})
rwe_results=post.get('rwe_result_count') or 0
success_pairs=post.get('successful_rwe_pairs') or 0
meta_valid=post.get('all_success_meta_valid')
missing_meta=post.get('missing_or_invalid_success_meta') or []
first_system=post.get('first_system') or {}
astral=post.get('astral_read_result') or {}
capped=post.get('capped_read_result') or {}
big=post.get('big_read_result') or {}
outside=post.get('outside_write_result') or {}
inv=post.get('invalid_escalation_errors') or []
ordered=post.get('ordered_tool_names') or []
# Mechanical oracle facts from exact source comparisons.
rows=[]
def row(id,area,oracle,candidate,status,classification,evidence,repro):
    rows.append({'id':id,'area':area,'oracle_expectation':oracle,'candidate_observation':candidate,'status':status,'fleet45_fleet58_classification':classification,'evidence':evidence,'reproduction':repro})
row('WIRE-01','read/write/edit registration and parameters',
 'Oracle read/write/edit tools are active, concurrency-safe where declared, use file_path/content/old_string/new_string, and write/edit expose sandbox_permissions plus justification when sandboxed.',
 'Exact runtime request/header exposes read/write/edit with oracle-shaped properties and descriptions; wire evidence also exposes apply_patch because the embedded Rust preset is stale (adjacent composition drift, not counted here).',
 'pass' if all((post.get('wire_schema_properties') or {}).get(t) for t in ('read','write','edit')) else 'inconclusive',
 'not-a-defect', ['runtime-wire-schemas.json','runtime-rwe-durable-events.json','apply-patch-preset-drift.txt'],
 'Inspect the first request/header durable event in runtime-rwe-durable-events.json and compare runtime-wire-schemas.json with oracle read.ts/write.ts/edit.ts.')
row('META-01','presentation metadata projection',
 'Successful read/write/edit results project presentationMeta into durable tool/result meta: read path/offset/lines/totalLines/lang; write/edit path plus operation/diffs as applicable.',
 ('Runtime success meta valid for all successful RWE pairs.' if meta_valid and success_pairs else ('Runtime success metadata missing/invalid: '+json.dumps(missing_meta[:4],ensure_ascii=False) if success_pairs else 'No successful dynamic RWE result was collected, so the statically added mirror projection remains dynamically unproven.')),
 'pass' if meta_valid and success_pairs else ('fail' if success_pairs and not meta_valid else 'inconclusive'),
 'changed/likely-fixed static; runtime-confirmed fixed' if meta_valid and success_pairs else ('residual-new-evidence' if success_pairs and not meta_valid else 'changed-static-dynamic-unproven'),
 ['rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335','rust/crates/core/tools/src/units/u022b/pipeline.rs:899-919','runtime-postprocess.json'],
 'Run runtime_probe.py, inspect tool/result.meta for successful read/write/edit pairs, and compare with oracle presentationMeta implementations.')
row('DEF-RWE-03P','presenter capture',
 'defineTool captures presentCall and presentResult; read/write/edit return Read/diff cards.',
 'Exact candidate activation capture omits both presenter callbacks entirely; JsToolCapture and Js mirror ToolDefinition hard-code present_call/present_result to None.',
 'fail','residual-static-exact-candidate',
 ['candidate-rwe-excerpts.txt','oracle-rwe-excerpts.txt','source-excerpt/candidate-node-worker-tool-capture.txt','source-excerpt/candidate-js-mirror-meta.txt'],
 'Compare `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/crates/cordis/src/js_bridge/node_worker.rs` capture block with oracle schema.ts defineTool capture.')
row('DEF-RWE-NEW-02','concurrency capture',
 'read isConcurrencySafe returns true and defineTool preserves the callback.',
 'Exact candidate activation capture and JsToolCapture omit isConcurrencySafe; mirrored read/write/edit ToolDefinitions all have is_concurrency_safe None, losing read parallelism.',
 'fail','residual-static-exact-candidate',
 ['candidate-rwe-excerpts.txt','oracle-rwe-excerpts.txt','source-excerpt/candidate-js-mirror-meta.txt'],
 'Inspect activation.toolCaptures in node_worker.rs and ToolDefinition construction in js_mirror.rs; compare oracle read.ts and schema.ts.')
row('DEF-RWE-NEW-03','JS bridge Unicode framing',
 'A tool result containing valid astral text must round-trip intact; no substring operation may split a UTF-16 surrogate pair before JSON transport.',
 'Exact candidate host uses strict serde_json::from_str and silently drops undecodable frames, while JavaScript JSON.stringify can emit lone surrogates after substring surgery. Static defect remains. Dynamic astral observation: '+json.dumps(astral,ensure_ascii=False),
 'fail','residual-static-exact-candidate' + ('; runtime-observed' if astral.get('pair_count') else '; runtime-unproven'),
 ['node-json-surrogate-proof.json','serde-json-surrogate-excerpt.txt','candidate-rwe-excerpts.txt','runtime-postprocess.json'],
 'Create a high surrogate at UTF-16 unit 2000, read offset 2000 limit 20, and inspect whether the bridge stalls/drops the frame or emits replacement characters.')
row('DEF-RWE-NEW-05','HarnessError identity propagation',
 'Expected HarnessError failures preserve name/code in tool error info; sandbox denial and invalid escalation are model-visible structured tool errors, not transport failures.',
 'Exact candidate JS error wire contains only kind/message/stack/specifier and Rust wraps invocation errors as RuntimeTransport. Dynamic invalid escalation observations: '+json.dumps(inv[:4],ensure_ascii=False),
 'fail','residual-static-exact-candidate' + ('; runtime-confirmed' if inv else '; runtime-unproven'),
 ['candidate-rwe-excerpts.txt','oracle-rwe-excerpts.txt','runtime-rwe-durable-events.json','runtime-postprocess.json'],
 'Call write/edit with justification but no sandbox_permissions; compare tool/result text and absence/presence of structured HarnessError code/name with oracle pipeline.ts.')
row('DEF-RWE-04','worker/system prompt composition',
 'The worker prompt includes read/write/edit guidance such as the read-before-overwrite and read-before-edit instructions.',
 'Runtime first durable system/message is empty (sections=[], length=0) in the exact candidate runtime.',
 'fail' if first_system.get('text_length')==0 else 'inconclusive','residual-runtime-confirmed' if first_system.get('text_length')==0 else 'residual-static-runtime-unproven',
 ['runtime-rwe-durable-events.json','runtime-deepseek-failure-durable-events.json','runtime-postprocess.json','source-excerpt/candidate-composer-system-prompt.txt'],
 'Inspect the first system/message durable event. The exact runtime has zero content sections even before model admission.')
# Dynamic behavior rows.
row('DYN-01','durable write/edit file effects',
 'Approved/non-escalated writes and edits in the workspace durably change probe.py to omega\\nbeta\\ndelta\\n; denied or invalid calls do not modify it.',
 'Observed final content: '+repr(post.get('probe_file_content')),
 'pass' if post.get('filesystem_effect_matches') else ('inconclusive' if not rwe_results else 'fail'),
 'oracle-conformance-check', ['runtime-postprocess.json','runtime-rwe-durable-events.json'],
 'Inspect final probe.py snapshot collected before temp cleanup and compare event ordering in durable events.')
row('DYN-02','read cap projection',
 'A 2000-line read from a 2599-line file reports output capped with an explicit footer and correct visible window.',
 'Observed capped read analysis: '+json.dumps(capped,ensure_ascii=False),
 'pass' if capped.get('has_output_capped_footer') and capped.get('has_showing_lines') else ('inconclusive' if not capped.get('pair_count') else 'fail'),
 'oracle-conformance-check', ['runtime-postprocess.json','runtime-rwe-durable-events.json'],
 'Call read capped.txt offset 0 limit 2000 and inspect model-facing content.')
row('DYN-03','large read expected tool failure',
 'Reading a file above the 10 MiB cap returns the oracle FS_TOO_LARGE tool error rather than crashing or silently truncating.',
 'Observed big read analysis: '+json.dumps(big,ensure_ascii=False),
 'pass' if big.get('has_fs_too_large') else ('inconclusive' if not big.get('pair_count') else 'fail'),
 'oracle-conformance-check; structured error identity separately fails as DEF-RWE-NEW-05', ['runtime-postprocess.json','runtime-rwe-durable-events.json'],
 'Call read big.txt and inspect tool/result.')
row('DYN-04','sandbox outside-write denial durable effect',
 'A workspace-write sandbox denies a write outside the workspace with oracle sandbox guidance and creates no outside file.',
 'Observed outside write analysis: '+json.dumps(outside,ensure_ascii=False),
 'pass' if outside.get('has_sandbox_denial') and outside.get('outside_file_exists') is False else ('inconclusive' if not outside.get('pair_count') else 'fail'),
 'oracle-conformance-check; structured error identity separately fails as DEF-RWE-NEW-05', ['runtime-postprocess.json','outside-workspace-probe.txt'],
 'Call write for the artifact outside path from the isolated workspace and inspect tool/result plus filesystem existence.')
# Result
static_defect_ids=['DEF-RWE-03P','DEF-RWE-NEW-02','DEF-RWE-NEW-03','DEF-RWE-NEW-05','DEF-RWE-04']
defects=[]
for r in rows:
    if r['id'] in static_defect_ids:
        defects.append({'id':r['id'],'status':'residual','severity':'correctness' if r['id']!='DEF-RWE-NEW-02' else 'performance/correctness','summary':r['candidate_observation'],'evidence':r['evidence'],'reproduction':r['reproduction'],'oracle_reference':r['oracle_expectation']})
if success_pairs and not meta_valid:
    defects.insert(0,{'id':'DEF-RWE-03M','status':'residual-new-runtime-evidence','severity':'presentation/durable metadata','summary':'successful read/write/edit tool results lack valid oracle-shaped presentation metadata','evidence':['runtime-postprocess.json','runtime-rwe-durable-events.json'],'reproduction':'inspect missing_or_invalid_success_meta in runtime-postprocess.json','oracle_reference':'oracle presentationMeta must be snapshotted in tool result meta'})
defect_count=len(defects)
verdict='pass' if defect_count==0 and all(r['status']=='pass' for r in rows if r['id'].startswith('DYN')) else 'fail'
if not rwe_results:
    verdict='fail-static-confirmed-runtime-blocked'
matrix={'generated_at':now,'candidate_commit':'d6e23593aa48c69ef4e823a842eaddb61d2ad200','oracle_commit':static.get('oracle_commit'),'binary':{'path':'/Users/devin/dsh-fleet60-runtime/dsh','built_at':(binfacts.get('manifest') or {}).get('built_at') or '2026-11-29T15:20:18.665153+00:00','sha256':(binfacts.get('dsh') or {}).get('sha256') or '39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a'},'runtime':{'summary_status':summary.get('status'),'lock_acquired_at':summary.get('lock_acquired_at'),'launch_at':summary.get('launch_at'),'ready_at':summary.get('ready_at'),'screenshot_at':summary.get('screenshot_at'),'model_setup':'recorded runtime evidence is the first unmodified desktop-profile pass; the nvidia-nim overlay retry was stopped before lock acquisition','rwe_call_counts':rwe_calls,'rwe_result_count':rwe_results,'event_analysis':analysis},'rows':rows,'defect_count':defect_count,'defects':defects,'verdict':verdict}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
(ART/'final-defects.json').write_text(json.dumps(defects,indent=2,ensure_ascii=False)+'\n')
# Evidence markdown concise but complete.
lines=[]
lines += ['# fleet60 file read/write/edit tools residual validation','',
f'- Lane: `file-rwe-tools-residual`','- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`','- Oracle HEAD used for mechanical comparison: `{}`'.format(static.get('oracle_commit')),'- Runtime binary: `/Users/devin/dsh-fleet60-runtime/dsh`','- Binary built at: `2026-11-29T15:20:18.665153+00:00`','- Binary sha256 verified: `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`',f'- Final verdict: `{verdict}`','- Defect count: `{}`'.format(defect_count),'',
'## Method','',
'Static inspection used `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>` and a verified clean exact source worktree, never the mutable parent branch. Oracle comparison used `/Users/devin/repos/deepseek-harness` at the recorded HEAD. Runtime used only the manifest-matching binary after sha256 verification. Runtime processes were serialized under `/tmp/dsh60-runtime-lock`; owner/pid metadata was written while held and removed by the probe. No product source was edited and no cargo/build/test suite was run.','',
'The unmodified-profile runtime reached request composition but no tools because of the unrelated `INVALID_RETRY_POLICY` admission failure. A second run was prepared with only an isolated `agent-default-model` override to `nvidia-nim` as documented in `runtime-model-setup.md`, but the shared runtime lock remained continuously owned by other fleet60 lanes; the queued probe was stopped before lock acquisition and no lock was stolen. Therefore dynamic read/write/edit effects remain inconclusive rather than falsely claimed.','',
'## Pass/fail matrix','']
for r in rows:
    lines.append(f"### {r['id']} — {r['status']}")
    lines += ['',f"Area: {r['area']}",'',f"Oracle expectation: {r['oracle_expectation']}",'',f"Candidate observation: {r['candidate_observation']}",'',f"Classification: {r['fleet45_fleet58_classification']}",'',f"Evidence: {', '.join('`'+x+'`' for x in r['evidence'])}",'',f"Reproduction: {r['reproduction']}",'']
lines += ['## Runtime measurements','',json.dumps(matrix['runtime'],indent=2,ensure_ascii=False),'','## Durable filesystem effects','',f"Final probe.py content observed by probe: `{post.get('probe_file_content')!r}`",'',f"Outside artifact exists after outside-write attempt: `{outside.get('outside_file_exists')}`",'', '## Defect inventory','']
for d in defects:
    lines.append(f"- **{d['id']}** ({d['status']}): {d['summary']}")
lines += ['','## Artifact hygiene and cleanup','','Artifacts are scripts, JSON, logs, small source excerpts, and text reports only. No binaries, node_modules, target directories, payload caches, or extraction trees were copied. Temporary runtime roots were removed by the probe; the runtime lock was released by this lane before report finalization when acquired.','']
(ART/'evidence.md').write_text('\n'.join(lines))
result={'lane':'file-rwe-tools-residual','candidate_commit':'d6e23593aa48c69ef4e823a842eaddb61d2ad200','oracle_commit':static.get('oracle_commit'),'binary_built_at':'2026-11-29T15:20:18.665153+00:00','status':verdict,'defect_count':defect_count,'defects':[d['id'] for d in defects],'runtime':matrix['runtime'],'artifact_dir':str(ART),'generated_at':now,'matrix_path':str(ART/'pass-fail-matrix.json'),'evidence_path':str(ART/'evidence.md'),'no_product_source_edits':True,'no_commits_or_pushes':True}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'status':verdict,'defect_count':defect_count,'rwe_results':rwe_results,'success_pairs':success_pairs,'meta_valid':meta_valid,'first_system_len':first_system.get('text_length')},indent=2))
