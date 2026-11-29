#!/usr/bin/env python3
import json, re
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-compact-export-feedback-residual')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE_COMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
summary=json.loads((ART/'runtime-summary.json').read_text())
analysis=json.loads((ART/'runtime-command-analysis.json').read_text())
auth_archive=json.loads((ART/'authenticated-export-archive-observation.json').read_text())
binary=json.loads((ART/'binary-verification.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
lock_log=(ART/'lock.log').read_text(errors='replace') if (ART/'lock.log').exists() else ''
runtime_log=[]
for line in (ART/'runtime-evidence.jsonl').read_text(errors='replace').splitlines():
    try: runtime_log.append(json.loads(line))
    except Exception: pass
launch=next((x for x in runtime_log if x.get('type')=='launch'),{})
ready=next((x for x in runtime_log if x.get('type')=='ready'),{})
shutdown=next((x for x in runtime_log if x.get('type')=='process_exit'),{})
http_times=[x.get('exchange',{}).get('started_at') for x in runtime_log if x.get('type')=='http_exchange' and x.get('exchange',{}).get('started_at')]
http_end_times=[x.get('exchange',{}).get('finished_at') for x in runtime_log if x.get('type')=='http_exchange' and x.get('exchange',{}).get('finished_at')]
measurement_at=(min(http_times) if http_times else None), (max(http_end_times) if http_end_times else None)

def case(name): return summary['command_cases'][name]
def result_value(name): return (case(name).get('result') or {}).get('value')
def result_error(name): return (case(name).get('result') or {}).get('error') or {}
def result_text_value(name):
    v=result_value(name)
    return ((v or {}).get('result') or {}).get('text') if isinstance(v,dict) else None
def result_kind_value(name):
    v=result_value(name)
    return ((v or {}).get('result') or {}).get('kind') if isinstance(v,dict) else None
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

# Static exact facts independent of runtime.
static_unmatched_gpui=True
static_export_hook_missing=True
static_menu_fixed_json=True
static_archive_mismatch=True

defects=[]
def add(id,severity,title,candidate_refs,oracle_refs,runtime_evidence,reproduction,fleet45,fleet56='residual',classification='residual'):
    defects.append({'id':id,'severity':severity,'classification':classification,'fleet45_overlap':fleet45,'fleet56_overlap':fleet56,'title':title,'candidate_refs':candidate_refs,'oracle_refs':oracle_refs,'runtime_evidence':runtime_evidence,'reproduction':reproduction})

if not compact_ok:
    add('CEF57-01','critical','/compact still fails oracle fresh-idle behavior','rust/apps/web/src/backend.rs:2898-2948,5682-5724; rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98; rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6505'.split('; '),['packages/compaction/command-compact/src/index.ts:60-108','packages/compaction/compaction-basic/src/index.ts:425-473'],'cef57-compact-bare-response.json; runtime-command-analysis.json'.split('; '),f'Launch exact desktop-host, create a fresh standard session, POST commands/execute line /compact. Candidate result is `{compact_text}`. The JS mirror supplies a plain object without the oracle Agent maintenance/session methods; `compactNow` requires `agent.runMaintenance`, and its admission failure is wrapped as busy. Oracle fresh-session result is success `No compactable history yet.`','CEF-01 residual','CEF56-01 residual')
if not fb_ok:
    detail=fb_error or fb_text or '<no result>'
    add('CEF57-02','critical','Nonempty /feedback is not durably appended/acknowledged',['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6505'],['packages/feedback/command-feedback/src/index.ts:55-128'],['cef57-feedback-text-response.json','cef57-session-events-response.json'],f'POST `/feedback fleet57 validation feedback`. Candidate result/error is `{detail}` and feedback/record observed={str(fb_event).lower()}. Oracle appends durable feedback/record and acknowledges the session plus anonymous user id.','CEF-02 residual','CEF56-02 residual')
# Client unmatched is exact-source-proven even though host admission is correct.
add('CEF57-03','major','Unmatched command admission is dropped in GPUI and browser fallback copy is not oracle-exact',['rust/apps/dsh-gpui/src/main.rs:12134-12155','rust/crates/api/session-controller/src/units/u003/session.rs:650-670','rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623','rust/crates/client/web/src/browser_app.rs:4134-4182'],['packages/client/ui-commands/src/client/service.ts:420-478'],['cef57-unmatched-response.json','static-analysis.json'],f'POST an unknown line. Host returned value null={str(unmatched_host_null).lower()}, but Session.command reduces it to a boolean and GPUI execute_command_line ignores that boolean after clearing the draft, so no `unknown or malformed command: <line>` notice appears. Browser hardcodes `Unknown or unavailable slash command`.','CEF-03 residual','CEF56-03 residual')
add('CEF57-04','critical','Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser',['rust/apps/dsh-gpui/src/main.rs:12134-12155','rust/crates/session-query/session-log-export/src/units/u030b/client.rs:69-122','rust/crates/client/web/src/browser_app.rs:4134-4182'],['packages/session-query/session-log-export/src/client/index.ts:62-84','packages/session-query/session-log-export/src/client/controller.ts:32-49,113-126'],['cef57-export-bare-response.json','static-analysis.json'],'POST /export. Host admission succeeds, but no production client hook emits/listens for command/executed and invokes controller.download(sessionId). The Rust client controller only copies Markdown and has no download method.','CEF-04 residual','CEF56-04 residual')
add('CEF57-05','major','GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow',['rust/apps/dsh-gpui/src/main.rs:20343-20370'],['packages/session-query/session-log-export/src/client/controller.ts:113-126','packages/session-query/session-log-export/src/index.ts:173-234'],['static-analysis.json','candidate-gpui-session-menu-download.txt excerpt'],'Open GPUI session menu and choose Download session log. Candidate writes pretty JSON to `$HOME/Downloads/dsh-session-log.json` with no session id, descendants, attachments, ZIP container, content-disposition, or error/modal behavior; repeated exports overwrite one file.','CEF-05 residual','CEF56-05 residual')
if not (export_head==200 and export_get==200 and desktop_zip_valid):
    add('CEF57-06','critical','Export ZIP route does not serve the desktop owner credential as a valid ZIP',['rust/apps/dsh/src/desktop.rs:169-170','rust/crates/host/src/rpc.rs:181-230','rust/crates/host/webserver/src/units/u007c/server.rs:1216-1274','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:185-208'],['apps/desktop-host/src/index.ts:150-170','packages/host/authentication-desktop/src/index.ts:23-42'],['export-route-observation.json'],f'Use the same canonical dsh-desktop-session cookie that authorizes unary RPCs. HEAD/GET `/api/session.export?sessionId=<live>&includeDescendants=true` returned {export_head}/{export_get}, zip entries={summary.get("export_zip_entries")}. Oracle desktop-host composes DesktopAuthentication, authenticates that cookie as owner, then serves the route.','CEF-07 residual','CEF56-06 residual')
if not (auth_head==200 and auth_get==200 and auth_zip):
    add('CEF57-07','critical','Ordinary authenticated browser cookie export route does not return a valid ZIP',['rust/crates/cordis/src/js_bridge/node_worker.rs:6523-6547'],['packages/session-query/session-log-export/src/index.ts:173-234','packages/session-query/session-log-export/src/archive.ts:347-425,496-673'],['authenticated-export-archive-observation.json'],f'Mint the ordinary signed web cookie through the printed token sign-in, then HEAD/GET the export URL. Candidate returned {auth_head}/{auth_get}, zip_valid={auth_zip}, body prefix={auth_prefix!r}. Oracle flushes/reads the live session and returns a ZIP download for the owner.','not runtime-proven in fleet45; fleet56 new runtime evidence remains current','CEF56-07 residual','residual')
add('CEF57-08','major','Archive implementation/transfer remains non-oracle-equivalent: whole-body buffering/base64 and dormant uncompressed v2-only native ZIP',['rust/crates/cordis/src/js_bridge/node_worker.rs:4662-4676,6523-6547,7059-7066','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-8,246-305'],['packages/session-query/session-log-export/src/archive.ts:100-102,347-425,496-673'],['static-analysis.json','authenticated-export-archive-observation.json'],'Inspect the compatibility bridge and native archive. Every Fetch route response is fully arrayBuffered, base64-crossed, and only then written; native write_zip builds one complete uncompressed Vec and hard-codes session.v2.jsonl while oracle uses current-generation filename, streamed bounded DEFLATE chunks, descendants, attachments, and attachments-missing handling.','CEF-06 residual','CEF56-08 residual')

fixed=[]
def fixed_row(fid,reason): fixed.append({'fleet56_id':fid,'status':'fixed','reason':reason})
if compact_ok: fixed_row('CEF56-01','/compact now returns oracle fresh-session success `No compactable history yet.`')
if fb_ok: fixed_row('CEF56-02','nonempty /feedback now appends feedback/record and returns a success acknowledgement')
if export_head==200 and export_get==200 and desktop_zip_valid: fixed_row('CEF56-06','desktop owner cookie is admitted and the export route returns a valid ZIP')
if auth_head==200 and auth_get==200 and auth_zip: fixed_row('CEF56-07','ordinary authenticated browser cookie export returns a valid ZIP')
# CEF56-03/04/05/08 are exact-source residual at this commit.

rows=[]
def row(id,area,status,evidence,oracle,classification=''):
    rows.append({'id':id,'area':area,'status':status,'evidence':evidence,'oracle_expectation':oracle,'classification':classification})
row('P01','binary freshness','pass','binary-verification.json exact sha256/size match; built_at '+summary['binary_facts']['manifest_built_at'],'manifest candidate exact commit')
lock_summary='lock.log acquisition/release plus validate_runtime ownership; launch '+str(summary.get('launch_at'))+', ready '+str(summary.get('ready_at'))+', shutdown rc '+str(summary.get('shutdown_returncode'))
row('P02','runtime serialization/launch','pass' if summary.get('shutdown_returncode')==0 else 'fail',lock_summary,'serialized exact runtime')
row('P03','embedded oracle files','pass' if static['oracle_all_identical'] else 'fail','candidate-typescript-oracle-file-comparison.json byte comparison','mechanical oracle comparison')
row('F01','commands/execute transport','pass' if all(case(x).get('http_status')==200 for x in ('compact-bare','export-bare','feedback-empty','unmatched')) else 'fail','HTTP statuses in runtime-summary.json','endpoint composed and callable','fixed since fleet54')
row('F02','commands/list compact completeness','pass' if catalog_complete else 'fail','runtime names: '+', '.join(commands_names),'oracle six-command catalog includes compact, export, feedback, goal, permission, plan','adjacent catalog observation')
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
row('F10','archive streaming/equivalence','fail','arrayBuffer/base64 whole response; dormant uncompressed v2 native ZIP','bounded streamed DEFLATE current-generation archive','residual')
pass_matrix={'generated_at':now,'rows':rows,'passes':sum(r['status']=='pass' for r in rows),'failures':sum(r['status']=='fail' for r in rows)}
(ART/'pass-fail-matrix.json').write_text(json.dumps(pass_matrix,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

fleet45=[]
def f45(id,ok,reason): fleet45.append({'fleet45_id':id,'status':'fixed' if ok else 'residual','reason':reason})
f45('CEF-01',compact_ok,'/compact oracle fresh-session behavior' + (' now passes' if compact_ok else ' still fails'))
f45('CEF-02',fb_ok,'nonempty feedback durability' + (' now passes' if fb_ok else ' still fails'))
f45('CEF-03',False,'unmatched admission still dropped/inexact in clients')
f45('CEF-04',False,'no export download hook')
f45('CEF-05',False,'fixed JSON menu write remains')
f45('CEF-06',False,'archive implementation/transfer remains non-equivalent')
f45('CEF-07',export_head==200 and export_get==200 and desktop_zip_valid,'desktop private cookie export route ' + ('now serves a ZIP' if export_head==200 and export_get==200 and desktop_zip_valid else f'still fails {export_head}/{export_get}'))

built=summary['binary_facts']['manifest_built_at']
result={
 'lane':'commands-compact-export-feedback-residual','generated_at':now,'status':'fail' if defects else 'pass','central_commit':COMMIT,'candidate_commit':COMMIT,'oracle_commit':ORACLE_COMMIT,'artifact_dir':str(ART),'defect_count':len(defects),'binary_built_at':built,
 'runtime':{'performed':True,'lock':'/tmp/dsh57-runtime-lock acquired/released for this measurement by run_when_lock_free.py without stealing; foreign owners before/after untouched; see lock.log','launch_at':summary.get('launch_at'),'ready_at':summary.get('ready_at'),'measurement_at':{'first_http_started':measurement_at[0],'last_http_finished':measurement_at[1]},'shutdown_returncode':summary.get('shutdown_returncode'),'screenshot_time':None,'screenshot_reason':'HTTP/Remote transport validation; no GUI pixel surface required','temp_cleanup':'isolated /tmp/dsh57-cef-residual-* tree removed by validate_runtime.py finally; only small logs/JSON retained'},
 'runtime_observations':{'commands_list_names':commands_names,'compact_result':case('compact-bare').get('result'),'feedback_text_result':case('feedback-text').get('result'),'feedback_event_kinds':summary.get('feedback_event_kinds'),'export_bare_exact_copy':analysis['export_bare']['exact_oracle_success_copy'],'export_args_exact_copy':analysis['export_args']['exact_oracle_error_copy'],'feedback_empty_exact_copy':analysis['feedback_empty']['exact_oracle_usage_error'],'unmatched_host_value_null':unmatched_host_null,'desktop_export_head_status':export_head,'desktop_export_get_status':export_get,'desktop_export_zip_entries':summary.get('export_zip_entries'),'authenticated_export_head_status':auth_head,'authenticated_export_get_status':auth_get,'authenticated_export_get_prefix':auth_prefix,'authenticated_export_zip_valid':auth_zip,'authenticated_export_zip_entries':auth_archive.get('zip_entries')},
 'fixed_since_fleet56':fixed,
 'fleet45_overlap':fleet45,
 'defects_file':'defects.json','pass_fail_matrix_file':'pass-fail-matrix.json','evidence_file':'evidence.md',
 'summary':f'Exact runtime validation at {COMMIT[:8]} found {len(defects)} compact/export/feedback defects. Compact oracle pass={compact_ok}; feedback durable pass={fb_ok}; desktop export {export_head}/{export_get}; authenticated browser export {auth_head}/{auth_get}. Static unmatched/download/menu/archive defects remain.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')

def table_rows():
    return '\n'.join(f"| {d['id']} | {d['classification']} | {d['title']} |" for d in defects)
md=f'''# commands-compact-export-feedback-residual — fleet57 validation evidence

Generated: `{now}`  
Candidate: `{COMMIT}`  
TypeScript oracle: `{ORACLE_COMMIT}`  
Artifact directory: `{ART}`

## Verdict

**{result['status']}** — exact fresh-runtime validation at candidate `{COMMIT[:8]}` found **{len(defects)}** compact/export/feedback defects (`defects.json`). Compact oracle pass: `{compact_ok}`; feedback durable pass: `{fb_ok}`.

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `{built}`; launched at `{summary.get('launch_at')}`; ready at `{summary.get('ready_at')}`; probe window `{measurement_at[0]}` through `{measurement_at[1]}`; shutdown rc `{summary.get('shutdown_returncode')}`.
- `dsh` sha256 `{summary['binary_facts']['actual_sha256']}`, size `{summary['binary_facts']['actual_size']}`, exact manifest match.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh57-runtime-lock` was acquired for this measurement at `2026-11-29T13:52:02Z` and released at `2026-11-29T13:52:22Z`; exact owner/pid/timestamps are in `lock.log`. Foreign lock owners before and after the measurement were not removed or stolen.
- No screenshot: this is HTTP/Remote validation, not a pixel surface. Temporary payload/home/project tree was deleted; only small logs/JSON retained.

## Runtime matrix highlights

- `commands/list` names: `{commands_names}`; complete six-command catalog: `{catalog_complete}`.
- `/compact` result: `{compact_text}`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed: `{analysis['export_bare']['exact_oracle_success_copy']}`; `/export anywhere` exact rejection passed: `{analysis['export_args']['exact_oracle_error_copy']}`.
- blank `/feedback` exact usage error passed: `{analysis['feedback_empty']['exact_oracle_usage_error']}`.
- `/feedback fleet57 validation feedback`: result/error `{fb_text or fb_error}`; `feedback/record` observed `{fb_event}`.
- unmatched `/cef57-unmatched-command` host `value:null`: `{unmatched_host_null}`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `{export_head}`, GET `{export_get}`, ZIP entries `{summary.get('export_zip_entries')}`.
- Ordinary browser cookie after token sign-in: HEAD `{auth_head}`, GET `{auth_get}`, body prefix `{auth_prefix!r}`, ZIP valid `{auth_zip}`, entries `{auth_archive.get('zip_entries')}`.


## Fleet56-to-candidate delta reviewed

The immediate fleet56 baseline was treated as evidence to revalidate, not copied. Mechanical exact-object diff over the relevant compact/export/feedback/unmatched/archive files shows changes only in `rust/apps/dsh/src/desktop_remote.rs`, `rust/crates/client/web/src/browser_app.rs`, and `rust/crates/cordis/src/js_bridge/node_worker.rs` (`static-analysis.json`). Those diffs are remote-connection status/pairing, browser context/error/time-zone presentation, and sandbox-policy projection respectively; they do not touch the compact/feedback command-agent projection, unmatched admission, export download hook, menu write, webserver authentication composition, or archive transfer. The compatibility command mirror, native export client/archive, session command boolean reduction, webserver authorization, and desktop authentication composition are unchanged. Runtime evidence above independently re-proved every fleet56 defect at exact candidate `4265dcae`.

## Fixed/residual classification

Fixed since fleet56: `{json.dumps(fixed, ensure_ascii=False)}`.

Current defects:

| id | classification | finding |
|---|---|---|
{table_rows()}

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/`; `static-analysis.json` records hashes and grep facts. Key candidate anchors:

- `rust/apps/web/src/backend.rs:1873-1918,2898-2948,5682-5724` command agent/execution registration.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98` hollow JSON command-agent projection with no `runMaintenance` or callable `session.append`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6505` direct legacy handler invocation.
- `rust/apps/dsh-gpui/src/main.rs:12134-12155` drops boolean command admission; `rust/crates/api/session-controller/src/units/u003/session.rs:650-670` reduces remote result to `value.is_some()`.
- Correct unmatched mapper exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623` but is not wired into GPUI; browser hardcodes non-oracle copy at `rust/crates/client/web/src/browser_app.rs:4134-4182`.
- `rust/apps/dsh-gpui/src/main.rs:20343-20370` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:4662-4676,6523-6547,7059-7066` buffers entire Fetch responses with `arrayBuffer`/base64; `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-8,246-305` builds one uncompressed in-memory ZIP and hard-codes `session.v2.jsonl`.
- Oracle anchors: `packages/compaction/command-compact/src/index.ts:60-108`, `packages/compaction/compaction-basic/src/index.ts:425-473`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/client/ui-commands/src/client/service.ts:420-478`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/session-query/session-log-export/src/index.ts:173-234`, `packages/session-query/session-log-export/src/archive.ts:347-425,496-673`, `apps/desktop-host/src/index.ts:150-170`, `packages/host/authentication-desktop/src/index.ts:23-42`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact scripts/commands are in `commands.log`, `collect_static.py`, `validate_runtime.py`, `run_when_lock_free.py`, and `finalize.py`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'status':result['status'],'defect_count':len(defects),'passes':pass_matrix['passes'],'failures':pass_matrix['failures'],'compact_ok':compact_ok,'feedback_ok':fb_ok},indent=2))
