#!/usr/bin/env python3
"""Assemble fleet58 compact/export/feedback validation artifacts."""
import json
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-compact-export-feedback-residual')
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
FLEET57='4265dcaee0524760e053106a80a1dab890e3831f'
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
summary=json.loads((ART/'runtime-summary.json').read_text())
analysis=json.loads((ART/'runtime-command-analysis.json').read_text())
auth_archive=json.loads((ART/'authenticated-export-archive-observation.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
region_cmp=json.loads((ART/'relevant-region-comparison-fleet57-candidate.json').read_text())
oracle_commit=static['oracle_commit']

def case(name): return summary['command_cases'][name]
def result_value(name): return (case(name).get('result') or {}).get('value')
def result_error(name): return (case(name).get('result') or {}).get('error') or {}
def value_result(name):
    value=result_value(name)
    return ((value or {}).get('result') or {}) if isinstance(value,dict) else {}
def result_text_value(name): return value_result(name).get('text')
def result_kind_value(name): return value_result(name).get('kind')
compact_text=result_text_value('compact-bare') or result_error('compact-bare').get('message') or '<no result>'
compact_ok=analysis['compact']['passes_oracle']
fb_error=result_error('feedback-text').get('message')
fb_text=result_text_value('feedback-text')
fb_event=bool(analysis['feedback_text']['event_kind_matches_oracle'])
fb_ok=fb_event and result_kind_value('feedback-text')=='success' and isinstance(fb_text,str) and fb_text.startswith('Feedback recorded for session ')
unmatched_host_null=bool(analysis['unmatched']['host_admission_none_or_null'])
export_head=summary['export_head_status']; export_get=summary['export_get_status']
desktop_zip_valid=bool(summary.get('export_zip_entries'))
auth_head=(auth_archive.get('head') or {}).get('http_status')
auth_get=(auth_archive.get('get') or {}).get('http_status')
auth_zip=bool(auth_archive.get('zip_valid'))
auth_prefix=auth_archive.get('get_body_prefix_text')
commands_names=summary.get('commands_list_names') or []
expected_catalog={'compact','export','feedback','goal','permission','plan'}
catalog_complete=all(name in commands_names for name in expected_catalog)
built=summary['binary_facts']['manifest_built_at']

def defect(id,severity,title,candidate_refs,oracle_refs,runtime_evidence,reproduction,fleet45,fleet57='residual'):
    return {
        'id':id,'severity':severity,'classification':'residual',
        'fleet45_overlap':fleet45,'fleet57_overlap':fleet57,
        'title':title,'candidate_refs':candidate_refs,'oracle_refs':oracle_refs,
        'runtime_evidence':runtime_evidence,'reproduction':reproduction,
    }

defects=[]
if not compact_ok:
    defects.append(defect(
        'CEF58-01','critical','/compact fails oracle fresh-idle behavior',
        ['rust/apps/web/src/backend.rs:1876-1921','rust/apps/web/src/backend.rs:2952-2995','rust/apps/web/src/backend.rs:5812-5858','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:64-113','rust/crates/cordis/src/js_bridge/node_worker.rs:6611-6643'],
        ['packages/compaction/command-compact/src/index.ts:60-108','packages/compaction/compaction-basic/src/index.ts:425-473'],
        ['cef58-compact-bare-response.json','runtime-command-analysis.json'],
        f'Launch the exact desktop-host binary, create a fresh standard session, and POST commands/execute with line `/compact`. Candidate returned `{compact_text}`. The mirrored JavaScript agent is a plain object with ids only; oracle compactNow enters `agent.runMaintenance`, so the missing method is classified as busy. Oracle fresh-idle result is success `No compactable history yet.`',
        'CEF-01 residual','CEF57-01 residual'))
if not fb_ok:
    detail=fb_error or fb_text or '<no result>'
    defects.append(defect(
        'CEF58-02','critical','Nonempty /feedback is not durably appended or acknowledged',
        ['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6611-6643'],
        ['packages/feedback/command-feedback/src/index.ts:55-128'],
        ['cef58-feedback-text-response.json','cef58-session-events-response.json','runtime-command-analysis.json'],
        f'POST `/feedback fleet58 validation feedback`. Candidate result/error is `{detail}` and durable feedback/record observed={str(fb_event).lower()}. Oracle `recordFeedback` calls `session.append("feedback/record", ...)` and then returns a success acknowledgement containing the session and anonymous user id.',
        'CEF-02 residual','CEF57-02 residual'))
defects.append(defect(
    'CEF58-03','major','Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact',
    ['rust/apps/dsh-gpui/src/main.rs:12188-12209','rust/crates/api/session-controller/src/units/u003/session.rs:648-671','rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-624','rust/crates/client/web/src/browser_app.rs:4147-4194'],
    ['packages/client/ui-commands/src/client/service.ts:420-478'],
    ['cef58-unmatched-response.json','static-analysis.json','static-grep-evidence.txt'],
    f'POST unknown line `/cef58-unmatched-command`. Host value-null admission is correct ({str(unmatched_host_null).lower()}), but Session.command reduces the remote value to boolean and GPUI ignores the false outcome after clearing the draft, so no oracle `unknown or malformed command: <line>` notice appears. Browser hardcodes `Unknown or unavailable slash command` instead.',
    'CEF-03 residual','CEF57-03 residual'))
defects.append(defect(
    'CEF58-04','critical','Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser',
    ['rust/apps/dsh-gpui/src/main.rs:12188-12209','rust/crates/session-query/session-log-export/src/units/u030b/client.rs:65-122','rust/crates/client/web/src/browser_app.rs:4147-4194'],
    ['packages/session-query/session-log-export/src/client/index.ts:62-84','packages/session-query/session-log-export/src/client/controller.ts:32-49,113-126'],
    ['cef58-export-bare-response.json','static-grep-evidence.txt','static-analysis.json'],
    'POST `/export`. Host admission succeeds with exact copy, but exact grep evidence finds no `command/executed` listener/emission in the GPUI or native browser production files and no download method in the native export controller. Oracle client commands emit command/executed and the export client downloads on a successful export command.',
    'CEF-04 residual','CEF57-04 residual'))
defects.append(defect(
    'CEF58-05','major','GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow',
    ['rust/apps/dsh-gpui/src/main.rs:20545-20578'],
    ['packages/session-query/session-log-export/src/client/controller.ts:113-126','packages/session-query/session-log-export/src/index.ts:173-234'],
    ['candidate-gpui-menu-fixed-json.txt excerpt','static-analysis.json'],
    'Open the GPUI session menu and choose Download session log. Candidate writes pretty JSON to `$HOME/Downloads/dsh-session-log.json` with no session id in the filename, no descendants/attachments, no ZIP container or content-disposition flow, no error surface, and repeated exports overwrite the same file.',
    'CEF-05 residual','CEF57-05 residual'))
if not (export_head==200 and export_get==200 and desktop_zip_valid):
    defects.append(defect(
        'CEF58-06','critical','Export ZIP route does not serve the desktop owner credential as a valid ZIP',
        ['rust/apps/dsh/src/desktop.rs:160-176','rust/apps/dsh/src/desktop.rs:282-301','rust/crates/host/src/rpc.rs:181-230','rust/crates/host/webserver/src/units/u007c/server.rs:1108-1168','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:189-209'],
        ['apps/desktop-host/src/index.ts:150-170','packages/host/authentication-desktop/src/index.ts:23-42'],
        ['export-route-observation.json','runtime-summary.json'],
        f'Use the same canonical dsh-desktop-session cookie that authorizes unary RPCs. Session creation and command execution succeed with it, but HEAD/GET `/api/session.export?sessionId=<live>&includeDescendants=true` returned {export_head}/{export_get}, zip entries={summary.get("export_zip_entries")}. Oracle desktop-host activates DesktopAuthentication and verifies the startup credential through connection.authentication before serving the web route as owner.',
        'CEF-07 residual','CEF57-06 residual'))
if not (auth_head==200 and auth_get==200 and auth_zip):
    defects.append(defect(
        'CEF58-07','critical','Ordinary authenticated browser cookie export route does not return a valid ZIP',
        ['rust/crates/cordis/src/js_bridge/node_worker.rs:6651-6679','rust/crates/cordis/src/js_bridge/node_worker.rs:7118-7148'],
        ['packages/session-query/session-log-export/src/index.ts:173-234','packages/session-query/session-log-export/src/archive.ts:347-425,496-673'],
        ['authenticated-export-archive-observation.json'],
        f'Mint the ordinary signed web cookie through the printed token sign-in, then HEAD/GET the export URL. Candidate returned {auth_head}/{auth_get}, zip_valid={auth_zip}, body prefix={auth_prefix!r}. Oracle flushes/reads the live session and returns a ZIP download for the owner.',
        'not directly runtime-proven in fleet45; residual since fleet57','CEF57-07 residual'))
defects.append(defect(
    'CEF58-08','major','Archive implementation/transfer is not oracle-equivalent: whole-body buffering/base64 and an in-memory uncompressed v2-only native ZIP',
    ['rust/crates/cordis/src/js_bridge/node_worker.rs:6651-6679','rust/crates/cordis/src/js_bridge/node_worker.rs:7118-7148','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:1-12','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:246-307','rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:1-55'],
    ['packages/session-query/session-log-export/src/archive.ts:90-115','packages/session-query/session-log-export/src/archive.ts:347-425','packages/session-query/session-log-export/src/archive.ts:496-673'],
    ['static-analysis.json','static-grep-evidence.txt','authenticated-export-archive-observation.json'],
    'Inspect the compatibility bridge and native archive. Every Fetch route response is fully arrayBuffered, base64-crossed, and only then written. Native write_zip builds one complete uncompressed Vec and hard-codes session.v2.jsonl; its zip_route_response is referenced only inside the dormant native unit. Oracle derives the current generation filename, streams bounded DEFLATE chunks with backpressure, includes descendants/attachments, and handles missing attachments.',
    'CEF-06 residual','CEF57-08 residual'))

fixed=[]
if compact_ok: fixed.append({'fleet57_id':'CEF57-01','status':'fixed','reason':'/compact now returns oracle fresh-session success'})
if fb_ok: fixed.append({'fleet57_id':'CEF57-02','status':'fixed','reason':'/feedback now appends feedback/record and succeeds'})
if export_head==200 and export_get==200 and desktop_zip_valid: fixed.append({'fleet57_id':'CEF57-06','status':'fixed','reason':'desktop private cookie export now returns a ZIP'})
if auth_head==200 and auth_get==200 and auth_zip: fixed.append({'fleet57_id':'CEF57-07','status':'fixed','reason':'ordinary authenticated browser export now returns a ZIP'})

rows=[]
def row(id,area,status,evidence,oracle,classification=''):
    rows.append({'id':id,'area':area,'status':status,'evidence':evidence,'oracle_expectation':oracle,'classification':classification})
row('P01','binary freshness','pass','binary-verification.json exact sha256/size match; built_at '+built,'manifest candidate exact commit')
row('P02','runtime serialization/launch','pass' if summary.get('shutdown_returncode')==0 else 'fail',f"lock.log acquisition/release; launch {summary.get('launch_at')}, ready {summary.get('ready_at')}, shutdown rc {summary.get('shutdown_returncode')}",'serialized exact runtime')
row('P03','embedded oracle files','pass' if static['oracle_all_identical'] else 'fail','candidate-typescript-oracle-file-comparison.json byte comparison','mechanical oracle comparison')
row('F01','commands/execute transport','pass' if all(case(x).get('http_status')==200 for x in ('compact-bare','export-bare','feedback-empty','unmatched')) else 'fail','HTTP statuses in runtime-summary.json','endpoint composed and callable','fixed since fleet54')
row('F02','commands/list compact completeness','pass' if catalog_complete else 'fail','runtime names: '+', '.join(commands_names),'oracle six-command catalog includes compact, export, feedback, goal, permission, plan','adjacent catalog observation; not counted in this lane defect total')
row('F03','/compact fresh session','pass' if compact_ok else 'fail',compact_text,'success `No compactable history yet.`','fixed' if compact_ok else 'residual')
row('P04','/export bare text','pass' if analysis['export_bare']['exact_oracle_success_copy'] else 'fail',str(result_value('export-bare')),'exact oracle success copy')
row('P05','/export path rejection','pass' if analysis['export_args']['exact_oracle_error_copy'] else 'fail',str(result_value('export-args')),'exact oracle error copy')
row('P06','blank /feedback usage','pass' if analysis['feedback_empty']['exact_oracle_usage_error'] else 'fail',str(result_value('feedback-empty')),'exact oracle usage error')
row('F04','nonempty /feedback durability','pass' if fb_ok else 'fail',(fb_text or fb_error or '<none>')+f'; feedback/record observed={str(fb_event).lower()}','append feedback/record and acknowledge','fixed' if fb_ok else 'residual')
row('P07','host unmatched admission','pass' if unmatched_host_null else 'fail','commands/execute unknown value null='+str(unmatched_host_null),'admission miss represented as None/null')
row('F05','client unmatched admission','fail','GPUI drops bool/result; browser copy `Unknown or unavailable slash command`','`unknown or malformed command: <line>`','residual')
row('F06','export download hook','fail','no command/executed download controller path in GPUI/native browser','successful export triggers download','residual')
row('F07','session menu archive behavior','fail','fixed overwritten Downloads/dsh-session-log.json JSON','ZIP export flow','residual')
row('F08','desktop-private export route','pass' if export_head==200 and export_get==200 and desktop_zip_valid else 'fail',f'HEAD {export_head}, GET {export_get}, zip entries {summary.get("export_zip_entries")}','owner desktop credential admitted and ZIP served','fixed' if export_head==200 and export_get==200 and desktop_zip_valid else 'residual')
row('F09','authenticated browser export route','pass' if auth_head==200 and auth_get==200 and auth_zip else 'fail',f'HEAD {auth_head}, GET {auth_get}, prefix {auth_prefix!r}, zip_valid {auth_zip}','ZIP magic and entries','fixed' if auth_head==200 and auth_get==200 and auth_zip else 'residual')
row('F10','archive streaming/equivalence','fail','arrayBuffer/base64 whole response; dormant uncompressed in-memory v2 native ZIP','bounded streamed DEFLATE current-generation archive','residual')
pass_matrix={'generated_at':now,'rows':rows,'passes':sum(r['status']=='pass' for r in rows),'failures':sum(r['status']=='fail' for r in rows)}
(ART/'pass-fail-matrix.json').write_text(json.dumps(pass_matrix,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

fleet45=[
 {'fleet45_id':'CEF-01','status':'fixed' if compact_ok else 'residual','reason':'/compact oracle fresh-session behavior '+('now passes' if compact_ok else 'still fails')},
 {'fleet45_id':'CEF-02','status':'fixed' if fb_ok else 'residual','reason':'nonempty feedback durability '+('now passes' if fb_ok else 'still fails')},
 {'fleet45_id':'CEF-03','status':'residual','reason':'unmatched admission remains dropped/inexact in clients'},
 {'fleet45_id':'CEF-04','status':'residual','reason':'no export download hook'},
 {'fleet45_id':'CEF-05','status':'residual','reason':'fixed JSON menu write remains'},
 {'fleet45_id':'CEF-06','status':'residual','reason':'archive implementation/transfer remains non-equivalent'},
 {'fleet45_id':'CEF-07','status':'fixed' if export_head==200 and export_get==200 and desktop_zip_valid else 'residual','reason':'desktop private cookie export route '+('now serves a ZIP' if export_head==200 and export_get==200 and desktop_zip_valid else f'still fails {export_head}/{export_get}')},
]

runtime_log=[]
for line in (ART/'runtime-evidence.jsonl').read_text(errors='replace').splitlines():
    try: runtime_log.append(json.loads(line))
    except Exception: pass
launch=next((x for x in runtime_log if x.get('type')=='launch'),{})
http_times=[x.get('exchange',{}).get('started_at') for x in runtime_log if x.get('type') in ('http_exchange','raw_http_exchange') and x.get('exchange',{}).get('started_at')]
http_end_times=[x.get('exchange',{}).get('finished_at') for x in runtime_log if x.get('type') in ('http_exchange','raw_http_exchange') and x.get('exchange',{}).get('finished_at')]
measurement=(min(http_times) if http_times else None,max(http_end_times) if http_end_times else None)
region_summary={row['name']:row['byte_identical_region'] for row in region_cmp['rows']}
result={
 'lane':'commands-compact-export-feedback-residual','generated_at':now,'status':'fail' if defects else 'pass','central_commit':COMMIT,'candidate_commit':COMMIT,'oracle_commit':oracle_commit,'artifact_dir':str(ART),'defect_count':len(defects),'binary_built_at':built,
 'runtime':{'performed':True,'lock':'/tmp/dsh58-runtime-lock acquired/released only for this measurement by run_when_lock_free.py; foreign owners before/after untouched; see lock.log','launch_at':summary.get('launch_at'),'ready_at':summary.get('ready_at'),'measurement_at':{'first_http_started':measurement[0],'last_http_finished':measurement[1]},'shutdown_returncode':summary.get('shutdown_returncode'),'screenshot_time':None,'screenshot_reason':'HTTP/Remote transport validation; no GUI pixel surface required','temp_cleanup':'isolated /tmp/dsh58-cef-residual-* tree removed by validate_runtime.py finally; only small redacted logs/JSON retained'},
 'runtime_observations':{'commands_list_names':commands_names,'compact_result':case('compact-bare').get('result'),'feedback_text_result':case('feedback-text').get('result'),'feedback_event_kinds':summary.get('feedback_event_kinds'),'export_bare_exact_copy':analysis['export_bare']['exact_oracle_success_copy'],'export_args_exact_copy':analysis['export_args']['exact_oracle_error_copy'],'feedback_empty_exact_copy':analysis['feedback_empty']['exact_oracle_usage_error'],'unmatched_host_value_null':unmatched_host_null,'desktop_export_head_status':export_head,'desktop_export_get_status':export_get,'desktop_export_zip_entries':summary.get('export_zip_entries'),'authenticated_export_head_status':auth_head,'authenticated_export_get_status':auth_get,'authenticated_export_get_prefix':auth_prefix,'authenticated_export_zip_valid':auth_zip,'authenticated_export_zip_entries':auth_archive.get('zip_entries')},
 'fleet57_delta':{'baseline_commit':FLEET57,'relevant_region_byte_identity':region_summary,'all_relevant_regions_byte_identical':all(region_summary.values()),'changed_behavior_count':0,'fixed_count':len(fixed),'note':'Parent files changed for post-fleet57 model/session/workspace/worker features, but every compact/export/feedback defect region extracted by stable markers is byte-identical to fleet57; runtime outcomes were independently reproved at the exact candidate.'},
 'fixed_since_fleet57':fixed,
 'fleet45_overlap':fleet45,
 'defects_file':'defects.json','pass_fail_matrix_file':'pass-fail-matrix.json','evidence_file':'evidence.md',
 'summary':f'Exact runtime validation at {COMMIT[:8]} found {len(defects)} compact/export/feedback defects. Compact oracle pass={compact_ok}; feedback durable pass={fb_ok}; desktop export {export_head}/{export_get}; authenticated browser export {auth_head}/{auth_get}. Static unmatched/download/menu/archive defects remain residual.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')

defect_table='\n'.join(f"| {d['id']} | {d['classification']} | {d['title']} |" for d in defects)
md=f'''# commands-compact-export-feedback-residual — fleet58 validation evidence

Generated: `{now}`  
Candidate: `{COMMIT}`  
Immediate baseline: fleet57 `{FLEET57}`  
TypeScript oracle: `{oracle_commit}`  
Artifact directory: `{ART}`

## Verdict

**{result['status']}** — exact fresh-runtime validation at candidate `{COMMIT[:8]}` found **{len(defects)}** compact/export/feedback defects (`defects.json`). Compact oracle pass: `{compact_ok}`; feedback durable pass: `{fb_ok}`. No fleet57 defect in this lane was fixed; no lane outcome changed.

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `{built}`; launched at `{summary.get('launch_at')}`; ready at `{summary.get('ready_at')}`; probe window `{measurement[0]}` through `{measurement[1]}`; shutdown rc `{summary.get('shutdown_returncode')}`.
- `dsh` sha256 `{summary['binary_facts']['actual_sha256']}`, size `{summary['binary_facts']['actual_size']}`, exact manifest match. `dsh-gpui` was also hash-verified in `binary-verification.json` but this lane's serialized runtime measurement used `dsh` desktop-host HTTP/Remote surfaces.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit `{COMMIT}` before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh58-runtime-lock` was acquired at `2026-11-29T14:33:55Z` and released at `2026-11-29T14:34:14Z` by lane pid `51904`; exact owner/pid/timestamps are in `lock.log`. Foreign lock owners before and after the measurement were not removed or stolen.
- Screenshot time: none; this is HTTP/Remote transport validation rather than a pixel surface. Temporary payload/home/project state was deleted; only small redacted logs/JSON remain.

## Runtime matrix highlights

- `commands/list` names: `{commands_names}`; complete six-command catalog: `{catalog_complete}`. This remains an adjacent catalog observation and is not counted in the eight lane defects because `/compact` execution itself was probed and failed for the oracle-incompatible reason below.
- `/compact` result: `{compact_text}`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed: `{analysis['export_bare']['exact_oracle_success_copy']}`; `/export anywhere` exact rejection passed: `{analysis['export_args']['exact_oracle_error_copy']}`.
- blank `/feedback` exact usage error passed: `{analysis['feedback_empty']['exact_oracle_usage_error']}`.
- `/feedback fleet58 validation feedback`: result/error `{fb_text or fb_error}`; `feedback/record` observed `{fb_event}`.
- unmatched `/cef58-unmatched-command` host `value:null`: `{unmatched_host_null}`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `{export_head}`, GET `{export_get}`, ZIP entries `{summary.get('export_zip_entries')}`.
- Ordinary browser cookie after token sign-in: HEAD `{auth_head}`, GET `{auth_get}`, body prefix `{auth_prefix!r}`, ZIP valid `{auth_zip}`, entries `{auth_archive.get('zip_entries')}`.

## Fleet57-to-candidate delta reviewed

The fleet57 baseline was treated as evidence to revalidate, not copied. Exact object comparison is in `relevant-file-object-comparison-fleet57-candidate.json`; stable-marker region comparison is in `relevant-region-comparison-fleet57-candidate.json`. Parent files changed for post-fleet57 live model/session turns, workspace-change/permission work, browser UI work, worker auth/tool metadata, and sandbox rejection handling, but every region that owns this lane's defects is byte-identical to fleet57:

`{json.dumps(region_summary, indent=2)}`

Runtime evidence above independently re-proved the compact, feedback, unmatched-host, and both export-route outcomes at exact candidate `{COMMIT}`. Therefore fixed since fleet57: `[]`; changed outcomes: `[]`; all eight current defects are residual.

## Fixed/residual classification

Current defects:

| id | classification | finding |
|---|---|---|
{defect_table}

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/` and indexed by `exact-excerpt-index.json`; mechanical grep facts are in `static-analysis.json` and `static-grep-evidence.txt`. Key candidate anchors:

- `rust/apps/web/src/backend.rs:1876-1921,2952-2995,5812-5858` live command agent/session-log sink, execution, and registration.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:64-113` hollow JSON command-agent projection with no `runMaintenance` or callable `session.append`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6611-6643` direct legacy handler invocation.
- `rust/apps/dsh-gpui/src/main.rs:12188-12209` drops boolean command admission; `rust/crates/api/session-controller/src/units/u003/session.rs:648-671` reduces remote result to `value.is_some()`.
- Correct unmatched mapper exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:607-624` but is not wired into GPUI; browser hardcodes non-oracle copy at `rust/crates/client/web/src/browser_app.rs:4147-4194`.
- `rust/apps/dsh-gpui/src/main.rs:20545-20578` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6651-6679,7118-7148` buffers entire Fetch responses with `arrayBuffer`/base64; `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:1-12,246-307` builds one uncompressed in-memory ZIP and hard-codes `session.v2.jsonl`; `rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:1-55` is the dormant native route wrapper.
- Oracle anchors: `packages/compaction/command-compact/src/index.ts:60-108`, `packages/compaction/compaction-basic/src/index.ts:425-473`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/client/ui-commands/src/client/service.ts:420-478`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/session-query/session-log-export/src/index.ts:173-234`, `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`, `apps/desktop-host/src/index.ts:150-170`, `packages/host/authentication-desktop/src/index.ts:23-42`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact scripts/commands are in `commands.log`, `collect_static.py`, `collect_exact_excerpts.py`, `validate_runtime.py`, `run_when_lock_free.py`, and `finalize_fleet58.py`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'status':result['status'],'defect_count':len(defects),'passes':pass_matrix['passes'],'failures':pass_matrix['failures'],'compact_ok':compact_ok,'feedback_ok':fb_ok,'fixed_since_fleet57':len(fixed)},indent=2))
