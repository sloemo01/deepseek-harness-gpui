#!/usr/bin/env python3
import json, hashlib, os
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-compact-export-feedback-residual')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASELINE='725e33f29b3c3e336fa9aade145c7de68d95701b'
LANE='commands-compact-export-feedback-residual'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name): return json.loads((ART/name).read_text())
def write(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')

runtime=load('runtime-summary.json')
analysis=load('runtime-command-analysis.json')
static=load('static-analysis.json')
auth=load('authenticated-export-archive-observation.json')
manifest=load('build-manifest-copy.json')

# Additional binary verification in machine-readable form.
bf=runtime['binary_facts']
mt=datetime.fromtimestamp(bf['actual_mtime_epoch'],timezone.utc).isoformat().replace('+00:00','Z')
binary_verification={
 'verified_at':utc(),
 'candidate_commit':COMMIT,
 'manifest_path':bf['manifest_path'],
 'binary_path':bf['path'],
 'manifest_candidate_commit':bf['manifest_candidate_commit'],
 'manifest_validation_head':bf['manifest_validation_head'],
 'manifest_built_at':bf['manifest_built_at'],
 'binary_built_at':bf['manifest_built_at'],
 'manifest_dsh_sha256':bf['manifest_dsh_sha256'],
 'actual_sha256':bf['actual_sha256'],
 'actual_size':bf['actual_size'],
 'actual_mtime_epoch':bf['actual_mtime_epoch'],
 'actual_mtime_iso':mt,
 'verified_exact_manifest_match':bf['verified_exact_manifest_match'],
 'dsh_gpui_sha256':manifest['files']['dsh-gpui']['sha256'],
 'dsh_gpui_mtime':manifest['files']['dsh-gpui']['mtime'],
}
write('binary-verification.json',binary_verification)

defects=[
 {
  'id':'CEF60-01','severity':'critical','classification':'residual','fleet45_overlap':'CEF-01 residual','fleet58_overlap':'CEF58-01 residual','changed_since_fleet58':False,
  'title':'/compact fails oracle fresh-idle behavior',
  'candidate_refs':['rust/apps/web/src/backend.rs:1876-1922','rust/apps/web/src/backend.rs:2952-2996','rust/apps/web/src/backend.rs:5809-5851','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6623-6649'],
  'oracle_refs':['packages/compaction/command-compact/src/index.ts:59-108','packages/compaction/compaction-basic/src/index.ts:425-477'],
  'runtime_evidence':['cef60-compact-bare-response.json','runtime-command-analysis.json','cef60-session-events-response.json'],
  'static_evidence':['excerpts/candidate-region-backend-live-command-agent.txt','excerpts/candidate-js-mirror-agent.txt','excerpts/oracle-compact.txt','excerpts/oracle-compaction-basic-maintenance-busy.txt'],
  'reproduction':'Launch the exact dsh desktop-host binary with the fd-3 private control channel, create a fresh standard session, and POST commands/execute with line `/compact`. At d6e23593 it returned kind=error text `Compaction is unavailable because this process has an active compaction, or the agent is not idle.`; the oracle fresh-idle result is success `No compactable history yet.` The mirrored JavaScript invocation.agent remains an id-only object, while oracle compactNow calls agent.runMaintenance and uses agent.session.'
 },
 {
  'id':'CEF60-02','severity':'critical','classification':'residual','fleet45_overlap':'CEF-02 residual','fleet58_overlap':'CEF58-02 residual','changed_since_fleet58':False,
  'title':'Nonempty /feedback is not durably appended or acknowledged',
  'candidate_refs':['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6623-6649'],
  'oracle_refs':['packages/feedback/command-feedback/src/index.ts:52-128'],
  'runtime_evidence':['cef60-feedback-text-response.json','cef60-session-events-response.json','runtime-command-analysis.json'],
  'static_evidence':['excerpts/candidate-js-mirror-agent.txt','excerpts/oracle-feedback.txt'],
  'reproduction':'POST `/feedback fleet60 validation feedback` to a live fresh session. Candidate returns commands/execute-failed: `JS bridge transport error: command invocation failed: session.append is not a function`; session/events contains command/run and command/done but zero feedback/record events. Oracle recordFeedback calls session.append(`feedback/record`, ...) before returning the success acknowledgement.'
 },
 {
  'id':'CEF60-03','severity':'major','classification':'residual','fleet45_overlap':'CEF-03 residual','fleet58_overlap':'CEF58-03 residual','changed_since_fleet58':False,
  'title':'Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact',
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:12208-12230','rust/crates/api/session-controller/src/units/u003/session.rs:650-670','rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-624','rust/crates/client/web/src/browser_app.rs:4150-4199'],
  'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-478'],
  'runtime_evidence':['cef60-unmatched-response.json','runtime-command-analysis.json'],
  'static_evidence':['excerpts/candidate-region-gpui-execute-command-line.txt','excerpts/candidate-region-browser-execute-slash-command.txt','excerpts/candidate-session-command-bool.txt','excerpts/oracle-client-commands-execute.txt'],
  'reproduction':'POST unknown line `/cef60-unmatched-command`. Host admission correctly returns value=null, but Session.command maps the Remote value to `value.is_some()` and GPUI ignores the boolean after clearing the draft, so no oracle `unknown or malformed command: <line>` notice appears. Browser hardcodes `Unknown or unavailable slash command`, which omits the oracle prefix and offending line.'
 },
 {
  'id':'CEF60-04','severity':'critical','classification':'residual','fleet45_overlap':'CEF-04 residual','fleet58_overlap':'CEF58-04 residual','changed_since_fleet58':False,
  'title':'Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser',
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:12208-12230','rust/crates/session-query/session-log-export/src/units/u030b/client.rs:73-122','rust/crates/client/web/src/browser_app.rs:4150-4199'],
  'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-478','packages/session-query/session-log-export/src/client/index.ts:82-84','packages/session-query/session-log-export/src/client/controller.ts:35-49,113-130'],
  'runtime_evidence':['cef60-export-bare-response.json','static-grep-evidence.txt'],
  'static_evidence':['static-analysis.json','excerpts/candidate-export-client.txt','excerpts/oracle-export-client-hook.txt','excerpts/oracle-export-controller-download.txt'],
  'reproduction':'POST `/export`; host admission succeeds with exact copy `Session log download requested.`, but exact grep evidence finds no `command/executed` in the GPUI/native browser/export-controller production files and the native controller has copy state but no download method. Oracle emits command/executed for admitted commands and downloads when commandName is export and result.kind is success.'
 },
 {
  'id':'CEF60-05','severity':'major','classification':'residual','fleet45_overlap':'CEF-05 residual','fleet58_overlap':'CEF58-05 residual','changed_since_fleet58':False,
  'title':'GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow',
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:20606-20620'],
  'oracle_refs':['packages/session-query/session-log-export/src/client/controller.ts:35-49,113-130','packages/session-query/session-log-export/src/index.ts:89-103'],
  'runtime_evidence':['excerpts/candidate-region-gpui-session-menu-download.txt','static-analysis.json'],
  'static_evidence':['excerpts/candidate-region-gpui-session-menu-download.txt','excerpts/oracle-export-controller-head.txt'],
  'reproduction':'Open the GPUI session menu and choose Download session log. Candidate serializes the in-memory snapshot as pretty JSON and writes it to `$HOME/Downloads/dsh-session-log.json` (or fixed relative fallback), ignoring write failure. It does not HEAD `/api/session.export?sessionId=<id>&includeDescendants=true`, does not use a session-specific `.zip` filename, and repeated exports overwrite the same JSON file.'
 },
 {
  'id':'CEF60-06','severity':'critical','classification':'residual','fleet45_overlap':'CEF-07 residual','fleet58_overlap':'CEF58-06 residual','changed_since_fleet58':False,
  'title':'Export ZIP route does not serve the desktop owner credential as a valid ZIP',
  'candidate_refs':['rust/apps/dsh/src/desktop.rs:151-176','rust/apps/dsh/src/desktop.rs:281-341','rust/crates/host/webserver/src/units/u007c/server.rs:1108-1265','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:94-149'],
  'oracle_refs':['apps/desktop-host/src/index.ts:153-168','packages/host/authentication-desktop/src/index.ts:23-42'],
  'runtime_evidence':['export-route-observation.json','runtime-summary.json'],
  'static_evidence':['static-grep-evidence.txt','excerpts/candidate-desktop-composition-auth.txt','excerpts/candidate-desktop-webserver-attach.txt','excerpts/oracle-desktop-auth-compose.txt','excerpts/oracle-desktop-auth-provider.txt'],
  'reproduction':'Use the same canonical dsh-desktop-session cookie that authorizes unary RPCs. Session creation and command execution succeed, but HEAD/GET `/api/session.export?sessionId=<live>&includeDescendants=true` return 401/401 with no ZIP entries. Oracle desktop-host activates DesktopAuthentication and authenticates the startup credential through connection.authentication before serving web routes as owner.'
 },
 {
  'id':'CEF60-07','severity':'critical','classification':'residual','fleet45_overlap':'not directly runtime-proven in fleet45; residual since fleet58','fleet58_overlap':'CEF58-07 residual','changed_since_fleet58':False,
  'title':'Ordinary authenticated browser cookie export route does not return a valid ZIP',
  'candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:4718-4733','rust/crates/cordis/src/js_bridge/node_worker.rs:6663-6687','rust/crates/cordis/src/js_bridge/node_worker.rs:7141-7206'],
  'oracle_refs':['packages/session-query/session-log-export/src/index.ts:89-103','packages/session-query/session-log-export/src/archive.ts:80-91,347-425'],
  'runtime_evidence':['authenticated-export-archive-observation.json'],
  'static_evidence':['excerpts/candidate-worker-fetch-route-buffering.txt','excerpts/candidate-worker-command-route-buffering.txt','excerpts/oracle-export-command-route.txt','excerpts/oracle-archive-streaming.txt'],
  'reproduction':'Mint the ordinary signed web owner cookie through the printed token sign-in (303 plus one auth cookie), then HEAD/GET the export URL for the live session. Candidate returned 500/500; GET body prefix is `session log export failed to read the stored log`, zip_magic=false, zip_valid=false, zip_entries=[]. Oracle flushes the live session, reads the stored log, and returns a ZIP response for the owner.'
 },
 {
  'id':'CEF60-08','severity':'major','classification':'residual','fleet45_overlap':'CEF-06 residual','fleet58_overlap':'CEF58-08 residual','changed_since_fleet58':False,
  'title':'Archive implementation/transfer is not oracle-equivalent: whole-body buffering/base64 and an in-memory uncompressed v2-only native ZIP',
  'candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:4718-4733','rust/crates/cordis/src/js_bridge/node_worker.rs:6663-6687','rust/crates/cordis/src/js_bridge/node_worker.rs:7141-7206','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-15','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:246-324','rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:26-55'],
  'oracle_refs':['packages/session-query/session-log-export/src/archive.ts:94-103','packages/session-query/session-log-export/src/archive.ts:347-425','packages/session-query/session-log-export/src/archive.ts:496-673'],
  'runtime_evidence':['authenticated-export-archive-observation.json','static-grep-evidence.txt'],
  'static_evidence':['excerpts/candidate-archive-all.txt','excerpts/candidate-worker-fetch-route-buffering.txt','excerpts/candidate-worker-response-buffer-write.txt','excerpts/oracle-archive-streaming.txt'],
  'reproduction':'Inspect the compatibility bridge and native archive at the exact commit. Fetch route responses are fully arrayBuffered before res.end; Fetch Responses are fully arrayBuffered and base64-crossed; synthetic node responses concatenate all chunks then base64-cross them. Native write_zip returns one complete uncompressed Vec and hard-codes session.v2.jsonl. Exact git grep shows zip_route_response/session_log_zip_entries only at their definitions, so the native ZIP path is dormant. Oracle derives the current generation filename, streams bounded DEFLATE chunks with pull backpressure, includes descendants/attachments, and records missing attachments.'
 },
]
write('defects.json',defects)

compact=analysis['compact']; fb=analysis['feedback_text']; unmatched=analysis['unmatched']; export_route=analysis['export_route']
matrix=[
 {'check':'binary manifest exact candidate, sha256, size, and mtime','status':'pass' if binary_verification['verified_exact_manifest_match'] else 'fail','evidence':'binary-verification.json'},
 {'check':'runtime lock serialized under /tmp/dsh60-runtime-lock with owner/pid and release','status':'pass','evidence':'lock.log'},
 {'check':'desktop host launches and becomes ready','status':'pass','evidence':'runtime-summary.json'},
 {'check':'session/create succeeds with private desktop cookie','status':'pass' if runtime['session_create_status']==200 else 'fail','evidence':'session-create-response.json'},
 {'check':'/export bare acknowledgement exact oracle copy','status':'pass' if analysis['export_bare']['exact_oracle_success_copy'] else 'fail','evidence':'cef60-export-bare-response.json'},
 {'check':'/export with arguments exact oracle error copy','status':'pass' if analysis['export_args']['exact_oracle_error_copy'] else 'fail','evidence':'cef60-export-args-response.json'},
 {'check':'/feedback empty exact oracle usage error','status':'pass' if analysis['feedback_empty']['exact_oracle_usage_error'] else 'fail','evidence':'cef60-feedback-empty-response.json'},
 {'check':'host unmatched admission returns null/no command execution','status':'pass' if unmatched['host_admission_none_or_null'] else 'fail','evidence':'cef60-unmatched-response.json'},
 {'check':'/compact fresh idle session oracle result','status':'pass' if compact['passes_oracle'] else 'fail','evidence':'cef60-compact-bare-response.json','defect':'CEF60-01'},
 {'check':'/feedback nonempty durable feedback/record and acknowledgement','status':'pass' if fb['event_kind_matches_oracle'] else 'fail','evidence':'cef60-feedback-text-response.json','defect':'CEF60-02'},
 {'check':'GPUI/browser unmatched notice oracle-exact','status':'fail','evidence':'static-analysis.json','defect':'CEF60-03'},
 {'check':'successful /export triggers browser/GPUI download hook','status':'fail','evidence':'static-grep-evidence.txt','defect':'CEF60-04'},
 {'check':'GPUI menu download uses session ZIP route and unique zip filename','status':'fail','evidence':'excerpts/candidate-region-gpui-session-menu-download.txt','defect':'CEF60-05'},
 {'check':'desktop private cookie HEAD/GET export route returns valid ZIP','status':'pass' if export_route['zip_valid'] else 'fail','evidence':'export-route-observation.json','defect':'CEF60-06'},
 {'check':'ordinary authenticated browser cookie HEAD/GET export route returns valid ZIP','status':'pass' if auth.get('zip_valid') else 'fail','evidence':'authenticated-export-archive-observation.json','defect':'CEF60-07'},
 {'check':'archive implementation streaming/compression/attachments oracle-equivalent','status':'fail','evidence':'static-analysis.json','defect':'CEF60-08'},
 {'check':'candidate TypeScript oracle files byte-identical to oracle checkout','status':'pass' if static['oracle_all_identical'] else 'fail','evidence':'candidate-typescript-oracle-file-comparison.json'},
 {'check':'defect-owning regions byte-identical since fleet58 baseline','status':'pass' if static['all_defect_owning_regions_byte_identical_since_fleet58'] else 'fail','evidence':'static-analysis.json','note':'This is a regression-delta evidence check, not product correctness.'},
]
write('pass-fail-matrix.json',matrix)

runtime_observations={
 'commands_list_names':runtime['commands_list_names'],
 'compact_result':runtime['command_cases']['compact-bare']['result'],
 'feedback_text_result':runtime['command_cases']['feedback-text']['result'],
 'feedback_event_kinds':runtime['feedback_event_kinds'],
 'export_bare_exact_copy':analysis['export_bare']['exact_oracle_success_copy'],
 'export_args_exact_copy':analysis['export_args']['exact_oracle_error_copy'],
 'feedback_empty_exact_copy':analysis['feedback_empty']['exact_oracle_usage_error'],
 'unmatched_host_value_null':unmatched['host_admission_none_or_null'],
 'desktop_export_head_status':export_route['head']['http_status'],
 'desktop_export_get_status':export_route['get']['http_status'],
 'desktop_export_zip_entries':export_route['zip_entries'],
 'authenticated_export_head_status':auth.get('head',{}).get('http_status'),
 'authenticated_export_get_status':auth.get('get',{}).get('http_status'),
 'authenticated_export_get_prefix':auth.get('get_body_prefix_text'),
 'authenticated_export_zip_valid':auth.get('zip_valid'),
 'authenticated_export_zip_entries':auth.get('zip_entries'),
}

fleet_delta={
 'baseline_commit':BASELINE,
 'relevant_region_byte_identity':{r['name']:r['byte_identical_since_fleet58'] for r in static['region_comparisons']},
 'whole_file_byte_identity':{r['path']:r['byte_identical_since_fleet58'] for r in static['whole_file_comparisons']},
 'all_defect_owning_regions_byte_identical':static['all_defect_owning_regions_byte_identical_since_fleet58'],
 'changed_behavior_count':0,
 'fixed_count':0,
 'note':'Files changed for post-fleet58 permission/model/terminal/workspace features, but every compact/export/feedback defect-owning region extracted by stable markers is byte-identical to fleet58; runtime outcomes were independently reproved at exact d6e23593.'
}

result={
 'lane':LANE,
 'generated_at':utc(),
 'status':'fail',
 'central_commit':COMMIT,
 'candidate_commit':COMMIT,
 'oracle_commit':static['oracle_commit'],
 'artifact_dir':str(ART),
 'defect_count':len(defects),
 'binary_built_at':bf['manifest_built_at'],
 'runtime':{
  'performed':True,
  'lock':'/tmp/dsh60-runtime-lock acquired/released only for this measurement by run_when_lock_free.py; foreign owners before/after untouched; see lock.log',
  'launch_at':runtime['launch_at'],
  'ready_at':runtime['ready_at'],
  'measurement_at':{'first_http_started':load('session-create-response.json')['started_at'],'last_http_finished':auth.get('get',{}).get('finished_at')},
  'shutdown_returncode':runtime['shutdown_returncode'],
  'screenshot_time':None,
  'screenshot_reason':'HTTP/Remote transport validation; no GUI pixel surface required for this lane',
  'temp_cleanup':'isolated /tmp/dsh60-cef-residual-* tree removed by validate_runtime.py finally; only small redacted logs/JSON retained'
 },
 'runtime_observations':runtime_observations,
 'fleet58_delta':fleet_delta,
 'fixed_since_fleet58':[],
 'fleet45_overlap':[{'fleet45_id':d['fleet45_overlap'].split()[0] if d['fleet45_overlap'].startswith('CEF-') else d['fleet45_overlap'],'status':'residual','reason':d['title']} for d in defects],
 'defects_file':'defects.json',
 'pass_fail_matrix_file':'pass-fail-matrix.json',
 'evidence_file':'evidence.md',
 'summary':'Exact runtime validation at d6e23593 found 8 compact/export/feedback defects. Compact oracle pass=False; nonempty feedback durability pass=False; desktop export private-cookie HEAD/GET=401/401; authenticated browser export HEAD/GET=500/500. Static unmatched/download/menu/archive defects remain residual and defect-owning regions are byte-identical to fleet58.'
}
write('result.json',result)

commands='''# Exact validation commands/operations (all read-only against product source)
# Static source reads used: git -C /Users/devin/repos/deepseek-harness-gpui show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>
# Oracle reads used files under /Users/devin/repos/deepseek-harness at HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.
# Diff command: git -C /Users/devin/repos/deepseek-harness-gpui diff --name-status 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- <lane-relevant paths>
# Static collector: python3 collect_static_fleet60.py
# Runtime wrapper: python3 run_when_lock_free.py
# Runtime launcher inside validate_runtime.py: os.posix_spawn('/Users/devin/dsh-fleet60-runtime/dsh', [dsh, 'desktop-host', '/Users/devin/dsh-central-baea', <temp-project>], file_actions=[stdin=/dev/null, stdout=log, stderr=log, fd3=control-socket], setsid=True)
# Runtime control: JSON lines over fd 3; desktop-auth secret redacted; shutdown requested through {"type":"shutdown"}.
# HTTP probes: POST /api/session/create, /api/commands/list, /api/commands/execute, /api/session/events; HEAD/GET /api/session.export?sessionId=<live>&includeDescendants=true with private desktop cookie and separately minted ordinary signed web cookie.
# Cleanup: validate_runtime.py finally killed the process tree if needed and removed the isolated /tmp/dsh60-cef-residual-* tree. No payload/cache trees were copied.
'''
(ART/'commands.log').write_text(commands)

# Evidence narrative.
fails=[r for r in matrix if r['status']=='fail']
passes=[r for r in matrix if r['status']=='pass']
md=[]
md.append('# fleet60 commands/compact/export/feedback residual validation\n')
md.append(f'- Lane: `{LANE}`')
md.append(f'- Candidate: `{COMMIT}`')
md.append(f'- Prior complete baseline: fleet58 `{BASELINE}`')
md.append(f'- Oracle checkout: `{static["oracle_commit"]}`')
md.append(f'- Verdict: **fail** — {len(defects)} defects; {len(passes)} evidence checks pass and {len(fails)} product/oracle checks fail.')
md.append(f'- Binary: `/Users/devin/dsh-fleet60-runtime/dsh`, sha256 `{bf["actual_sha256"]}`, manifest built at `{bf["manifest_built_at"]}`, exact candidate match `{bf["verified_exact_manifest_match"]}`.')
md.append(f'- Runtime: launched `{runtime["launch_at"]}`, ready `{runtime["ready_at"]}`, shutdown rc `{runtime["shutdown_returncode"]}`; lock evidence in `lock.log`. No GUI screenshot was needed because validation is Remote/HTTP behavior; screenshot_time=null.')
md.append('\n## Runtime facts\n')
md.append(f'- `/compact` fresh session returned error `{compact["decoded_value"]["result"]["text"]}`; oracle expects success `No compactable history yet.` (`packages/compaction/command-compact/src/index.ts:67-74`).')
md.append('- `/export` bare and argument error copies exactly match oracle; `/feedback` empty usage error exactly matches oracle.')
md.append(f'- Nonempty `/feedback` failed transport: `{runtime["command_cases"]["feedback-text"]["result"]["error"]["message"]}`; durable feedback events observed: `{runtime["feedback_event_kinds"]}`.')
md.append(f'- Unmatched host admission returned `value=null` (correct admission signal), but client surfacing remains defective by exact static comparison.')
md.append(f'- Desktop private-cookie export route: HEAD `{export_route["head"]["http_status"]}`, GET `{export_route["get"]["http_status"]}`, ZIP entries `{export_route["zip_entries"]}`.')
md.append(f'- Ordinary authenticated browser cookie export route: HEAD `{auth.get("head",{}).get("http_status")}`, GET `{auth.get("get",{}).get("http_status")}`, GET prefix `{auth.get("get_body_prefix_text")}`, ZIP valid `{auth.get("zip_valid")}`.')
md.append('\n## Oracle comparison\n')
md.append('- The candidate copies of the oracle TypeScript files for commands, compaction, feedback, export client/controller/archive, desktop host, and desktop authentication are byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`). This makes the Rust/GPUI behavioral deltas mechanically attributable rather than oracle drift.')
md.append('- Key oracle requirements: compact fresh idle success at `packages/compaction/command-compact/src/index.ts:67-74`; feedback durable append at `packages/feedback/command-feedback/src/index.ts:59-82`; unmatched exact notice at `packages/client/ui-commands/src/client/service.ts:425-428` and detached admission fallback at `:468-477`; export command hook at `packages/session-query/session-log-export/src/client/index.ts:82-84`; HEAD then browser save at `packages/session-query/session-log-export/src/client/controller.ts:113-126`; streaming archive behavior at `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`; desktop authentication composition at `apps/desktop-host/src/index.ts:159-166`.')
md.append('\n## fleet58 delta\n')
md.append(f'- `static-analysis.json` reports all defect-owning regions byte-identical since fleet58: `{static["all_defect_owning_regions_byte_identical_since_fleet58"]}`. Relevant files that did change were unrelated test/workspace/model/terminal regions; no lane defect is fixed or behaviorally changed at d6e23593. Runtime outcomes were independently reproved rather than copied.')
md.append('\n## Defects\n')
for d in defects:
    md.append(f'### {d["id"]} — {d["title"]} ({d["severity"]}, {d["classification"]})')
    md.append(f'- fleet45 overlap: {d["fleet45_overlap"]}; fleet58 overlap: {d["fleet58_overlap"]}; changed since fleet58: {d["changed_since_fleet58"]}.')
    md.append(f'- Candidate refs: {", ".join(d["candidate_refs"])}.')
    md.append(f'- Oracle refs: {", ".join(d["oracle_refs"])}.')
    md.append(f'- Reproduction/evidence: {d["reproduction"]}')
    md.append(f'- Evidence files: {", ".join(d["runtime_evidence"]+d["static_evidence"])}.')
md.append('\n## Pass/fail matrix\n')
for row in matrix:
    extra=f' — {row.get("defect")}' if row.get('defect') else ''
    md.append(f'- **{row["status"].upper()}** {row["check"]}{extra} (`{row["evidence"]}`)')
md.append('\n## Exact commands and cleanup\n')
md.append('See `commands.log`. Static inspection used only `git show <exact-commit>:path` against the parent repository object database; runtime used only the manifest-described fresh binary after sha256 verification. The isolated temporary home/project/workspace was deleted by the validator. No product source was edited, committed, pushed, or switched.')
(ART/'evidence.md').write_text('\n'.join(md)+'\n')

print(json.dumps({'result':str(ART/'result.json'),'defects':len(defects),'status':'fail'},indent=2))
