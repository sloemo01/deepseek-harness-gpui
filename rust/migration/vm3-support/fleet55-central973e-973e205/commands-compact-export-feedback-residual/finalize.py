#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-compact-export-feedback-residual')
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
summary=json.loads((ART/'runtime-summary.json').read_text())
analysis=json.loads((ART/'runtime-command-analysis.json').read_text())
auth_archive=json.loads((ART/'authenticated-export-archive-observation.json').read_text())
binary=json.loads((ART/'binary-verification.json').read_text())
oracle=json.loads((ART/'candidate-typescript-oracle-file-comparison.json').read_text())
compact=summary['command_cases']['compact-bare']['result']
fb=summary['command_cases']['feedback-text']['result']
unmatched=summary['command_cases']['unmatched']['result']
# defect records: exact source refs are candidate paths at COMMIT; oracle refs are oracle checkout paths.
defects=[
 {'id':'CEF55-01','severity':'critical','classification':'residual','fleet45_overlap':'CEF-01 residual, changed mechanism/copy','fleet54_overlap':'CEF54-02 residual','title':'/compact executes but returns a false busy/not-idle error on a fresh idle session','candidate_refs':['rust/apps/web/src/backend.rs:2896-2939','rust/apps/web/src/backend.rs:5663-5705','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6474'],'oracle_refs':['packages/compaction/command-compact/src/index.ts:60-108'],'runtime_evidence':['cef55-compact-bare-response.json','runtime-command-analysis.json'],'reproduction':'Launch exact desktop-host, create a fresh standard session, POST commands/execute line /compact. Candidate returns kind error `Compaction is unavailable because this process has an active compaction, or the agent is not idle.` Oracle fresh-session result is success `No compactable history yet.` The command lifecycle incorrectly records that error at seq 4.'},
 {'id':'CEF55-02','severity':'critical','classification':'residual','fleet45_overlap':'CEF-02 residual, changed failure mode','fleet54_overlap':'CEF54-03 residual','title':'Nonempty /feedback cannot append feedback/record because the JS command invocation receives a hollow session object','candidate_refs':['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98','rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6474'],'oracle_refs':['packages/feedback/command-feedback/src/index.ts:55-128'],'runtime_evidence':['cef55-feedback-text-response.json','cef55-session-events-response.json'],'reproduction':'POST commands/execute line `/feedback fleet55 validation feedback`. Candidate HTTP result is commands/execute-failed: `JS bridge transport error: command invocation failed: session.append is not a function`; session/events contains command/run and command/done but zero feedback/record events. Oracle appends durable feedback/record and acknowledges the anonymous user id. Blank /feedback does match the oracle usage error.'},
 {'id':'CEF55-03','severity':'major','classification':'residual','fleet45_overlap':'CEF-03 residual','fleet54_overlap':'CEF54-04 residual','title':'Unmatched command admission is still dropped in GPUI and browser fallback copy is not oracle-exact','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:12129-12150','rust/crates/api/session-controller/src/units/u003/session.rs:650-670','rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623','rust/crates/client/web/src/browser_app.rs:4098-4145'],'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-478'],'runtime_evidence':['cef55-unmatched-response.json'],'reproduction':'POST an unknown line. Host correctly returns ok value null, but Session.command reduces it to a boolean and GPUI execute_command_line ignores the boolean after clearing the draft, so no `unknown or malformed command: <line>` notice appears. The native browser path instead hardcodes `Unknown or unavailable slash command`, also not oracle copy.'},
 {'id':'CEF55-04','severity':'critical','classification':'residual','fleet45_overlap':'CEF-04 residual','fleet54_overlap':'CEF54-05 residual','title':'Successful /export acknowledgement has no oracle command/executed download hook in GPUI or native browser','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:12129-12150','rust/crates/session-query/session-log-export/src/units/u030b/client.rs:73-122','rust/crates/client/web/src/browser_app.rs:4098-4145'],'oracle_refs':['packages/session-query/session-log-export/src/client/index.ts:62-84','packages/session-query/session-log-export/src/client/controller.ts:32-49,113-126'],'runtime_evidence':['cef55-export-bare-response.json'],'reproduction':'POST /export. Host returns exact success text `Session log download requested.`, but no production client hook emits/listens for command/executed and invokes controller.download(sessionId). The Rust client controller only copies Markdown and has no download method.'},
 {'id':'CEF55-05','severity':'major','classification':'residual','fleet45_overlap':'CEF-05 residual','fleet54_overlap':'CEF54-06 residual','title':'GPUI session-menu download writes a fixed overwritten JSON file rather than the oracle ZIP flow','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:20297-20323'],'oracle_refs':['packages/session-query/session-log-export/src/client/controller.ts:113-126','packages/session-query/session-log-export/src/index.ts:173-234'],'runtime_evidence':['static exact source; menu path not needed for HTTP measurement'],'reproduction':'Open GPUI session menu and choose Download session log. Candidate writes pretty JSON to `$HOME/Downloads/dsh-session-log.json` with no session id, descendants, attachments, ZIP container, content-disposition, or error/modal behavior; repeated exports overwrite one file.'},
 {'id':'CEF55-06','severity':'critical','classification':'residual','fleet45_overlap':'CEF-07 residual','fleet54_overlap':'CEF54-08 partially fixed; route authorization hook exists but desktop provider remains absent','title':'Export ZIP route rejects the desktop owner credential with 401','candidate_refs':['rust/apps/dsh/src/desktop.rs:167-170','rust/crates/boot/app-boot/src/units/u093a/factories.rs:629-645','rust/crates/host/webserver/src/units/u007c/server.rs:1223-1268','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs:192-204'],'oracle_refs':['apps/desktop-host/src/index.ts:150-170','packages/host/authentication-desktop/src/index.ts:23-42'],'runtime_evidence':['export-route-observation.json'],'reproduction':'Use the same canonical dsh-desktop-session cookie that authorizes unary RPCs. HEAD and GET `/api/session.export?sessionId=<live>&includeDescendants=true` both return 401 unauthorized at 12:32:09Z. Oracle desktop-host composes DesktopAuthentication, authenticates that cookie as owner, then serves the route.'},
 {'id':'CEF55-07','severity':'critical','classification':'new','fleet45_overlap':'not runtime-proven in fleet45; fleet45 browser-cookie archive path was not probed','fleet54_overlap':'new runtime evidence at 973e2052','title':'Even with an ordinary authenticated browser cookie, export route returns 500 instead of a ZIP','candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:6489-6514'],'oracle_refs':['packages/session-query/session-log-export/src/index.ts:173-234','packages/session-query/session-log-export/src/archive.ts:496-673'],'runtime_evidence':['authenticated-export-archive-observation.json'],'reproduction':'Mint the ordinary signed web cookie through the printed token sign-in (303 and one auth cookie), then HEAD/GET the same export URL. At 12:32:09Z HEAD is 500 and GET is 500 with body `session log export failed to read the stored log`; no ZIP magic or entries. Oracle flushes/reads the live session and returns a ZIP download for the owner.'},
 {'id':'CEF55-08','severity':'major','classification':'residual','fleet45_overlap':'CEF-06 residual','fleet54_overlap':'CEF54-07 residual','title':'Archive implementation/transfer remains non-oracle-equivalent: whole-body buffering/base64 and dormant uncompressed v2-only native ZIP','candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:4638-4667','rust/crates/cordis/src/js_bridge/node_worker.rs:6489-6514','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-8,246-305'],'oracle_refs':['packages/session-query/session-log-export/src/archive.ts:100-102,347-425,496-673'],'runtime_evidence':['authenticated-export-archive-observation.json shows route never reaches ZIP bytes; static source proves transfer/architecture mismatch'],'reproduction':'Inspect the compatibility bridge and native archive. Every Fetch route response is fully arrayBuffered, base64-crossed, and only then written; native write_zip builds one complete uncompressed Vec and hard-codes session.v2.jsonl while oracle uses current-generation filename, streamed bounded DEFLATE chunks, descendants, attachments, and attachments-missing handling.'},
]
rows=[]
def row(id,area,status,evidence,oracle,classification=''):
 rows.append({'id':id,'area':area,'status':status,'evidence':evidence,'oracle_expectation':oracle,'classification':classification})
row('P01','binary freshness','pass','binary-verification.json exact sha256/size match; built_at '+summary['binary_facts']['manifest_built_at'],'manifest candidate exact commit')
row('P02','runtime serialization/launch','pass','lock acquired 2026-11-29T12:32:07Z, launched exact binary 12:32:07.284675Z, ready 12:32:09.350551Z, shutdown rc 0, lock released','serialized exact runtime')
row('P03','embedded oracle files','pass','candidate-typescript-oracle-file-comparison.json: all compared oracle files byte-identical','mechanical oracle comparison')
row('F01','commands/execute transport','pass','HTTP 200 for compact/export/feedback/unmatched; fleet54 missing endpoint fixed','endpoint composed and callable','fixed since fleet54')
row('F02','commands/list compact completeness','fail','runtime names: export, feedback, permission; compact/goal/plan absent even though /compact resolves in preset scope','oracle six-command catalog includes compact, export, feedback, goal, permission, plan','adjacent catalog defect observed')
row('F03','/compact fresh session','fail',compact['value']['result']['text'],'success `No compactable history yet.`','residual')
row('P04','/export bare text','pass','Session log download requested.','exact oracle success copy')
row('P05','/export path rejection','pass','The Web /export command does not accept a path.','exact oracle error copy')
row('P06','blank /feedback usage','pass','Feedback text is required. Usage: /feedback <text>','exact oracle usage error')
row('F04','nonempty /feedback durability','fail',fb['error']['message']+'; feedback/record count 0','append feedback/record and acknowledge','residual')
row('P07','host unmatched admission','pass','commands/execute unknown returns ok value null','admission miss represented as None/null')
row('F05','client unmatched admission','fail','GPUI drops bool/result; browser copy `Unknown or unavailable slash command`','`unknown or malformed command: <line>`','residual')
row('F06','export download hook','fail','no command/executed download controller path in GPUI/native browser','successful export triggers download','residual')
row('F07','session menu archive behavior','fail','fixed overwritten Downloads/dsh-session-log.json JSON','ZIP export flow','residual')
row('F08','desktop-private export route','fail','HEAD 401, GET 401','owner desktop credential admitted and ZIP served','residual')
row('F09','authenticated browser export route','fail','HEAD 500, GET 500 `session log export failed to read the stored log`','ZIP magic and entries','new runtime-proven')
row('F10','archive streaming/equivalence','fail','arrayBuffer/base64 whole response; dormant uncompressed v2 native ZIP','bounded streamed DEFLATE current-generation archive','residual')
pass_matrix={'generated_at':now,'rows':rows,'passes':sum(r['status']=='pass' for r in rows),'failures':sum(r['status']=='fail' for r in rows)}
(ART/'pass-fail-matrix.json').write_text(json.dumps(pass_matrix,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')
result={
 'lane':'commands-compact-export-feedback-residual','generated_at':now,'status':'fail','central_commit':COMMIT,'candidate_commit':COMMIT,'oracle_commit':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96','artifact_dir':str(ART),'defect_count':len(defects),'binary_built_at':summary['binary_facts']['manifest_built_at'],
 'runtime':{'performed':True,'lock':'/tmp/dsh55-runtime-lock acquired 2026-11-29T12:32:07Z and released 2026-11-29T12:32:09Z without stealing','launch_at':summary['launch_at'],'ready_at':summary['ready_at'],'measurement_at':'2026-11-29T12:32:09.357Z/2026-11-29T12:32:09.373Z','shutdown_returncode':summary['shutdown_returncode'],'screenshot_time':None,'screenshot_reason':'HTTP/Remote transport validation; no GUI pixel surface required','temp_cleanup':'isolated /tmp/dsh55-cef-residual-* tree removed by validate_runtime.py finally; host process exited rc 0'},
 'runtime_observations':{'commands_list_names':summary['commands_list_names'],'compact_result':compact,'feedback_text_result':fb,'feedback_event_kinds':summary['feedback_event_kinds'],'export_bare_exact_copy':analysis['export_bare']['exact_oracle_success_copy'],'export_args_exact_copy':analysis['export_args']['exact_oracle_error_copy'],'feedback_empty_exact_copy':analysis['feedback_empty']['exact_oracle_usage_error'],'unmatched_host_value_null':analysis['unmatched']['host_admission_none_or_null'],'desktop_export_head_status':summary['export_head_status'],'desktop_export_get_status':summary['export_get_status'],'authenticated_export_head_status':auth_archive['head']['http_status'],'authenticated_export_get_status':auth_archive['get']['http_status'],'authenticated_export_get_prefix':auth_archive.get('get_body_prefix_text'),'authenticated_export_zip_valid':auth_archive['zip_valid']},
 'fixed_since_fleet54':[{'fleet54_id':'CEF54-01','status':'fixed','reason':'commands/execute is registered in backend dispatcher and exposed through dispatcher-derived desktop routes; all runtime command probes reached execution/admission rather than 404/not-composed'}],
 'fleet45_overlap':[{'fleet45_id':'CEF-01','status':'residual','reason':'/compact still fails oracle fresh-session behavior, now false busy/not-idle rather than unsupported fallback'},{'fleet45_id':'CEF-02','status':'residual','reason':'nonempty feedback still not durable; now hollow session append failure'},{'fleet45_id':'CEF-03','status':'residual','reason':'unmatched admission still dropped/inexact in clients'},{'fleet45_id':'CEF-04','status':'residual','reason':'no export download hook'},{'fleet45_id':'CEF-05','status':'residual','reason':'fixed JSON menu write remains'},{'fleet45_id':'CEF-06','status':'residual','reason':'archive implementation/transfer remains non-equivalent; browser-cookie route now runtime-proven 500'},{'fleet45_id':'CEF-07','status':'residual','reason':'desktop private cookie still receives 401 from export route'}],
 'defects_file':'defects.json','pass_fail_matrix_file':'pass-fail-matrix.json','evidence_file':'evidence.md',
 'summary':'Exact runtime validation at 973e2052 confirms commands/execute transport is fixed, but 8 residual/new compact/export/feedback defects remain: false compact busy error, hollow-session feedback failure, lossy unmatched admission, missing export download hook/ZIP menu behavior, desktop-cookie 401, browser-cookie export 500, and non-oracle archive buffering/format.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
md=f'''# commands-compact-export-feedback-residual — fleet55 validation evidence

Generated: `{now}`  
Candidate: `{COMMIT}`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `{ART}`

## Verdict

**fail** — exact fresh-runtime validation at candidate `973e2052` confirms the fleet54 missing `commands/execute` transport defect is fixed, but **8** compact/export/feedback defects remain or are newly proven (`defects.json`).

## Runtime freshness and serialization

- Manifest copy: `build-manifest-copy.json`; verification: `binary-verification.json`, `binary-sha256.txt`.
- Binary built at: `{summary['binary_facts']['manifest_built_at']}`.
- `dsh` sha256 `{summary['binary_facts']['actual_sha256']}`, size `{summary['binary_facts']['actual_size']}`, exact manifest match.
- Runtime source `/Users/devin/dsh-central-baea` was exact commit before launch (`runtime-evidence.jsonl`).
- Lock `/tmp/dsh55-runtime-lock` acquired `2026-11-29T12:32:07Z`, never stolen, released `2026-11-29T12:32:09Z`; owner/pid evidence in `runner.nohup.log`.
- Launched `/Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-project>` at `{summary['launch_at']}`; ready `{summary['ready_at']}`; probes `12:32:09.357–12:32:09.373Z`; shutdown rc `{summary['shutdown_returncode']}`.
- No screenshot: this is HTTP/Remote validation, not a pixel surface. Temporary payload/home/project tree was deleted; only small logs/JSON retained.

## Runtime matrix highlights

- `commands/list` HTTP 200 but returned only `export`, `feedback`, `permission`; compact/goal/plan absence is recorded as an adjacent catalog observation.
- `/compact` HTTP 200 and logged command lifecycle, but result was error: `{compact['value']['result']['text']}`. Oracle fresh idle session: success `No compactable history yet.`
- `/export` exact success text passed; `/export anywhere` exact rejection passed.
- blank `/feedback` exact usage error passed.
- `/feedback fleet55 validation feedback` failed as `{fb['error']['message']}`; zero `feedback/record` events.
- unmatched `/cef55-unmatched-command` correctly returned host `value:null`; client handling remains wrong by exact source.
- Desktop private cookie export: HEAD `{summary['export_head_status']}`, GET `{summary['export_get_status']}`.
- Ordinary browser cookie after token sign-in: HEAD `{auth_archive['head']['http_status']}`, GET `{auth_archive['get']['http_status']}`, body prefix `{auth_archive.get('get_body_prefix_text')!r}`, ZIP valid `{auth_archive['zip_valid']}`.

## Fixed since fleet54

`CEF54-01` is fixed: `rust/apps/web/src/backend.rs:5663-5705` registers cancellable `commands/execute`; `rust/apps/dsh/src/desktop_remote.rs:871-889` derives external unary routes from dispatcher inventory; runtime command probes reached execution/admission. The migration contract file still says the endpoint is not composed (`rust/migration/validation/gpui-desktop-backend-contract.md:35,65`), a stale validation-document observation rather than a counted product defect.

## Residual/new defects

See `defects.json` for full reproduction metadata and `pass-fail-matrix.json` for the machine matrix. Compact IDs:

| id | classification | finding |
|---|---|---|
| CEF55-01 | residual | `/compact` false busy/not-idle error on fresh idle session |
| CEF55-02 | residual | nonempty `/feedback` hollow session append failure; no `feedback/record` |
| CEF55-03 | residual | unmatched admission dropped in GPUI; browser copy not oracle exact |
| CEF55-04 | residual | successful `/export` has no `command/executed` download hook |
| CEF55-05 | residual | session menu writes fixed overwritten JSON, not ZIP flow |
| CEF55-06 | residual | desktop owner cookie rejected 401 by export route |
| CEF55-07 | new | ordinary authenticated browser cookie gets 500, no ZIP |
| CEF55-08 | residual | archive transfer/format remains buffered/base64 plus dormant uncompressed v2 native implementation |

## Exact source/oracle anchors

Small exact excerpts are in `excerpts/`; `static-analysis.json` records hashes and grep facts. Key anchors:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98` projects only `id`, `sessionId`, and `session.id` for command agents; `node_worker.rs:6449-6474` passes that object directly to legacy handlers.
- `rust/apps/dsh-gpui/src/main.rs:12129-12150` ignores the boolean admission result; `session.rs:650-670` reduces the remote result to `value.is_some()`.
- Correct unmatched mapper exists at `ui-commands/.../surface.rs:601-623` but is not wired into GPUI.
- `browser_app.rs:4098-4145` uses `Unknown or unavailable slash command`, not `unknown or malformed command: <line>`.
- `main.rs:20297-20323` writes `$HOME/Downloads/dsh-session-log.json` with `std::fs::write`.
- `node_worker.rs:4638-4667,6489-6514` buffers entire Fetch responses with `arrayBuffer`/base64; `archive.rs:246-305` builds one uncompressed in-memory ZIP and `archive.rs:5-8` hard-codes `session.v2.jsonl`.
- Oracle anchors are in `oracle-*.txt`, including `packages/compaction/command-compact/src/index.ts:60-108`, `packages/feedback/command-feedback/src/index.ts:55-128`, `packages/session-query/session-log-export/src/client/index.ts:62-84`, `packages/host/authentication-desktop/src/index.ts:23-42`, and `apps/desktop-host/src/index.ts:150-170`.

All compared embedded TypeScript oracle files were byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`), so these are migration/composition defects rather than oracle drift.

## Commands and cleanup

Exact commands and artifact-local scripts are in `commands.log`, `collect_static.py`, `validate_runtime.py`, and `run_when_lock_free.sh`. No product source edit, commit, push, PR, branch switch, cargo build, dependency install, or broad test suite occurred. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'status':result['status'],'defect_count':len(defects),'result':str(ART/'result.json')},indent=2))
