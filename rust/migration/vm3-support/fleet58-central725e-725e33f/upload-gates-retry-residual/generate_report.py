#!/usr/bin/env python3
import json,hashlib,os,subprocess
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/upload-gates-retry-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/upload-gates-retry-residual/defects.json')
NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=json.loads((ART/'static-mechanical-checks.json').read_text())
base=json.loads(BASE.read_text())
common_basis=(
 'At exact candidate 725e33f2, rust/apps/dsh-gpui/src/main.rs changed relative to immediate fleet57 candidate 4265dcae, '
 'but the complete fleet57→725e diff is confined to streaming-window incremental updates, trajectory synchronization, macOS WebKit Browser-sidebar integration, guide copy/rendering, and tests. '
 'The focused diff contains zero changed lines matching upload/intake/retry/attachment-progress/picker/abandon/retire/ExternalPaths/clear_ready/reconcile/composer_prompt_attachment/maxConcurrent/locked/machine_busy tokens. '
 'All thirteen decisive upload/composer function bodies and both outer ExternalPaths drop handlers plus both composer progress/settled arms extract byte-identically from fleet57 and candidate exact git objects, with only line shifts. '
 'service.rs, input_bar.rs, apply.rs, file-upload host.rs/http.rs, launch.rs, remote-access u009a, hub.rs, attachment view.rs, session-controller u003/session.rs and u003/wire.rs are byte-identical. '
 'desktop_remote.rs changes LLM dispatcher composition only while the owner PeerScope segment remains byte-identical with PrincipalKind::Owner at line 118. u003/mod.rs only re-exports SessionEventWindowUpdate. '
 'The post-fleet57 u002 composer/profile-model, workspace-change, tool-ordering, Web permission/backend, and WebKit deltas were inspected in u002-composer-fleet57-to-candidate.diff, web-permission-backend-fleet57-to-candidate.diff, and diffstat-fleet57-to-candidate.txt; they do not edit the decisive native upload/composer control flow or u003 echo-retirement/session-submission code. '
 'TypeScript oracle HEAD is clean 4b399c39a6d1479cd84ca591b4d7c88e24d38a96; oracle needle lines/excerpts are mechanically regenerated in oracle-mechanical-checks.json and excerpts/oracle-*.'
)
# Exact updated line references and evidence names.
refs={
1:['rust/apps/dsh-gpui/src/main.rs:13106-13230','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-248','rust/apps/dsh-gpui/src/main.rs:19934-19944','rust/apps/dsh-gpui/src/main.rs:20493-20503'],
2:['rust/apps/dsh-gpui/src/main.rs:12188-12209','rust/apps/dsh-gpui/src/main.rs:12281-12302'],
3:['rust/apps/dsh-gpui/src/main.rs:13106-13230','rust/apps/dsh-gpui/src/main.rs:13232-13272','rust/crates/client/ui-conversation/src/units/u119a/service.rs:704-798'],
4:['rust/apps/dsh-gpui/src/main.rs:7197-7240','rust/apps/dsh-gpui/src/main.rs:13281-13319','rust/apps/dsh-gpui/src/main.rs:1424-1484','rust/crates/client/ui-conversation/src/units/u119a/service.rs:827-839'],
5:['rust/apps/dsh-gpui/src/main.rs:1424-1484','rust/apps/dsh-gpui/src/main.rs:13024-13039','rust/apps/dsh-gpui/src/main.rs:13274-13279','rust/crates/client/ui-conversation/src/units/u119a/service.rs:687-702'],
6:['rust/apps/dsh-gpui/src/main.rs:1684-1711','rust/apps/dsh-gpui/src/main.rs:13447-13582','rust/crates/api/session-controller/src/units/u003/session.rs:410-455','rust/crates/api/session-controller/src/units/u003/session.rs:1660-1685'],
7:['rust/apps/dsh-gpui/src/main.rs:1684-1711','rust/apps/dsh-gpui/src/main.rs:1737-1779','rust/crates/api/session-controller/src/units/u003/session.rs:148-163'],
8:['rust/apps/dsh-gpui/src/main.rs:13447-13582','rust/apps/dsh-gpui/src/main.rs:13321-13328','rust/apps/dsh-gpui/src/main.rs:13339-13360'],
9:['rust/apps/dsh-gpui/src/main.rs:13024-13039','rust/crates/client/ui-conversation/src/units/u121a/apply.rs:464-510'],
10:['rust/crates/client/ui-conversation/src/units/u119a/service.rs:483-494','rust/crates/client/ui-conversation/src/units/u121b/hub.rs:496-520','rust/apps/dsh-gpui/src/main.rs:13339-13360'],
}
ev={
1:['excerpts/rust-main-native-upload-intake-13106-13230.txt','excerpts/rust-inputbar-derived-drop-gate-152-248.txt','excerpts/rust-main-hero-external-drop-19934-19944.txt','excerpts/rust-main-session-external-drop-20493-20503.txt','excerpts/oracle-inputbar-intake-gates-240-305.tsx','static-mechanical-checks.json'],
2:['excerpts/rust-main-command-catalog-execution-12183-12211.txt','excerpts/rust-main-command-pick-candidate-12281-12302.txt','excerpts/oracle-apply-file-action-296-315.ts','excerpts/oracle-input-facade-picker-730-765.ts','excerpts/oracle-inputbar-intake-gates-240-305.tsx','logs/file-picker-search.txt'],
3:['excerpts/rust-main-native-upload-intake-13106-13230.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13232-13360.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts','static-mechanical-checks.json'],
4:['excerpts/rust-main-progress-settled-id-only-7192-7242.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13232-13360.txt','excerpts/rust-main-upload-cancellation-none-1424-1484.txt','excerpts/rust-service-upload-progress-settlement-800-905.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts'],
5:['excerpts/rust-main-upload-cancellation-none-1424-1484.txt','excerpts/rust-main-reconcile-session-clears-attachments-13024-13039.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13232-13360.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-dispose-185-205.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
6:['excerpts/rust-main-submission-registration-serialization-1680-1781.txt','excerpts/rust-main-submit-acceptance-13439-13602.txt','excerpts/rust-session-begin-submission-410-455.txt','excerpts/rust-session-on-retire-callback-1660-1685.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
7:['excerpts/rust-main-submission-registration-serialization-1680-1781.txt','excerpts/rust-session-submission-handle-abandon-140-180.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
8:['excerpts/rust-main-submit-acceptance-13439-13602.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13232-13360.txt','excerpts/oracle-service-upload-acceptance-245-320.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
9:['excerpts/rust-main-reconcile-session-clears-attachments-13024-13039.txt','excerpts/rust-apply-cross-session-move-rebind-464-510.txt','excerpts/oracle-apply-move-draft-365-392.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
10:['excerpts/rust-service-send-nonready-image-483-520.txt','excerpts/rust-hub-picker-and-send-session-controller-468-520.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13232-13360.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
}
out=[]
for d in base['defects']:
    n=int(d['id'].split('-')[1]); x=dict(d)
    x['id']=f'UPG58-{n:02d}'
    x['rust_reference']=refs[n]
    x['evidence']=ev[n]+['main-diff-fleet57-to-candidate.patch','diffstat-fleet57-to-candidate.txt','u002-composer-fleet57-to-candidate.diff']
    x['revalidation_basis']=common_basis
    x['status']=x['status'].replace('residual','residual',1)
    out.append(x)
defects={'candidate_commit':NEW,'immediate_baseline_commit':OLD,'oracle_head':ORACLE,'defect_count':len(out),'evidence_missing':['runtime GUI probe blocked by fleet runtime lock contention; no screenshots for this lane'],'defects':out}
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True))
# Matrix, concise but exact.
C='candidate_725e33f2'
matrix=[
 {'surface':'owner/principal access: session/prompt + session/cancel + fileUploads/upload','fleet45':'fail-residual D1 / upload access pass','candidate_725e33f2':'pass-owner-semantics; fleet45 defect classification remains stale','evidence':'launch.rs byte-identical and line 201 still launches local sibling dsh desktop-host; desktop_remote.rs exact owner PeerScope segment 115-123 is byte-identical with PrincipalKind::Owner at line 118; remote-access u009a/mod.rs:269/309 allows owner. The desktop_remote.rs delta is LLM dispatcher composition only. New standalone-Web permission-plane wiring does not alter this owner-local GPUI invocation path.'},
 {'surface':'composer drop intake, image limits, non-continuable subagent refusal','fleet45':'fail-residual D7','candidate_725e33f2':'pass-static-for-noncontinuable/image-limit half; fail-residual UPG58-01 for locked/machineBusy','evidence':'main.rs intake 13106-13230 refuses non-continuable child and applies oracle batch rules, but outer drops at 19934-19944/20493-20503 always intake and never consult locked/machineBusy. input_bar.rs derives the correct can_accept_drop gate, but the outer native drop path never consults it.'},
 {'surface':'continuable subagent image inline semantics','fleet45':'fail-residual D6','candidate_725e33f2':'pass-fixed in native drop path','evidence':'main.rs intake computes ordinary_session and inline=image&&!ordinary in the byte-identical intake body; oracle apply.ts:527-528.'},
 {'surface':'/file picker action and picker intake gates','fleet45':'fail-residual D7 (picker existed but bypassed gates)','candidate_725e33f2':'fail-residual-new-native-regression UPG58-02','evidence':'execute_command_line 12188-12209 still sends session.command(line); command selection either rewrites input or sends command; zero prompt_for_paths/bindFilePicker/pick_files hits in apps/dsh-gpui; oracle apply.ts:309 and facade.ts:738-760.'},
 {'surface':'maxConcurrentFileUploads/FIFO queue','fleet45':'pass-static-through-controller','candidate_725e33f2':'fail-residual-native-bypass UPG58-03','evidence':'main.rs intake 13106-13230 starts every upload immediately and start_composer_attachment_upload 13232-13272 spawns one task per path; zero concurrency markers in main.rs; reusable service.rs:771-798 and oracle service.ts:448-460 pump a bounded FIFO queue.'},
 {'surface':'non-ready image upload service rejection','fleet45':'fail-residual D2','candidate_725e33f2':'fail-residual-library UPG58-10; native shell click path remains mitigated','evidence':'service.rs:483-494 ready_receipt else encode_image, consumed through u121b hub 496-520; oracle service.ts:252-264 throws; native composer_prompt_attachment_parts 13339-13360 filters ready only.'},
 {'surface':'retry/stale progress isolation and supersession','fleet45':'fail-residual D3','candidate_725e33f2':'fail-residual-expanded UPG58-04','evidence':'native progress/settled id-only main.rs:7197-7240; retry same id without cancellation/error-state guard 13281-13319; cancellation None in upload_composer_path 1424-1484; oracle controller identity service.ts:395/408/414/430.'},
 {'surface':'upload removal/session-switch cancellation and disposal quiescence','fleet45':'fail-residual D5','candidate_725e33f2':'fail-residual-expanded UPG58-05','evidence':'remove only retain 13274-13279; session switch clears 13024-13039; upload calls pass cancellation None in 1424-1484; reusable dispose service.rs:687-702 no await vs oracle service.ts:197.'},
 {'surface':'prompt acceptance race','fleet45':'pass-static-still-fixed','candidate_725e33f2':'pass-static-still-present','evidence':'submit_composer_admission 13447-13582 is byte-identical to fleet57 and still races on_accept channel against prompt completion with generation guard.'},
 {'surface':'echo-retirement attachment ownership','fleet45':'fail-residual D4','candidate_725e33f2':'fail-residual UPG58-06','evidence':'main.rs:1701 on_retire None and admission path 13447-13582 clears ready rows after admission; oracle service.ts:297-318; u003 session.rs byte-identical.'},
 {'surface':'inline-image serialization failure echo abandonment','fleet45':'not observed','candidate_725e33f2':'fail-residual-new-native UPG58-07','evidence':'submit_composer_prompt 1737-1779 serialization/read error returns before prompt; no .abandon()/submission.abandon marker in main.rs; oracle service.ts:303-310 calls submission.abandon().'},
 {'surface':'prompt acceptance attachment capture/supersession','fleet45':'pass/fixed in controller path','candidate_725e33f2':'fail-residual-new-native UPG58-08','evidence':'clear_ready_composer_attachments 13321-13328 clears every ready attachment and admission invokes it after acceptance, not only captured submitted ids; oracle service.ts:285-319/536-538 releases only submitted attachments.'},
 {'surface':'cross-session draft movement/rebind','fleet45':'pass-static in reusable apply','candidate_725e33f2':'fail-residual-new-native-regression UPG58-09','evidence':'active native shell reconcile 13024-13039 clears attachments on session switch; oracle apply.ts:367-389 moves ids and rebinds; reusable apply.rs:464-510 remains correct but unused here.'},
 {'surface':'upload-held send gate','fleet45':'pass-static-still-fixed','candidate_725e33f2':'pass-static-still-present','evidence':'composer_uploads_pending 13330-13337 and submit_composer_admission 13447-13582 remain byte-identical and block admission with file.stillUploading.'},
 {'surface':'file-upload host exact-Session/rollback/subagent/byte-limit gates','fleet45':'pass-static','candidate_725e33f2':'pass-static-unchanged','evidence':'host.rs byte-identical to fleet57; SessionKey/exact-key tables/rollback, byte limit, and subagent refusal excerpts match oracle mechanical needles in packages/client/file-upload/src/index.ts.'},
 {'surface':'raw upload HTTP POST/content-type/sessionId/no-store gates','fleet45':'pass-static','candidate_725e33f2':'pass-static-unchanged','evidence':'http.rs byte-identical; gates 75-110 and no-store 160-170 match oracle http-route.ts needles POST/405, content-type/415, sessionId/400, cache-control no-store.'},
 {'surface':'runtime GUI probe','fleet45':'blocked-lock-contention','candidate_725e33f2':'blocked-lock-contention at initial probe','evidence':'Binary sha256/size/mtime matched exact fleet58 manifest before launch. Atomic mkdir probe of /tmp/dsh58-runtime-lock at 2026-11-29T14:30:55Z failed because lane=runtime-smoke-version-preview pid=54053 owned the lock; no product process was launched by this lane and no lock was stolen or removed. Static exact-candidate control-flow evidence is decisive for all defect determinations.'},
]
mat={'candidate_commit':NEW,'immediate_baseline_commit':OLD,'generated_at':utc(),'matrix':matrix}
(ART/'pass-fail-matrix.json').write_text(json.dumps(mat,indent=2,sort_keys=True))
# Runtime summary initial; final evidence may amend if another probe occurs.
runtime={'candidate_commit':NEW,'runtime_outcome':'blocked-lock-contention','launch_time':None,'screenshot_time':None,'lock_probe':json.loads((ART/'lock-probe.json').read_text()) if (ART/'lock-probe.json').exists() else None,'binary_built_at':'2026-11-29T14:26:27.184922+00:00','note':'No dsh/dsh-gpui/app process launched by this lane; runtime lock externally owned. Static exact-candidate evidence remains decisive.'}
(ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2,sort_keys=True))
result={'lane':'upload-gates-retry-residual','status':'fail','summary':'10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate 725e33f2; owner-local GPUI permission classification remains stale/pass. Runtime GUI probe blocked by externally owned fleet lock; no process launched.','artifact_dir':str(ART),'defect_count':len(out),'central_commit':NEW,'binary_built_at':'2026-11-29T14:26:27.184922+00:00','generated_at':utc()}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
print(json.dumps({'wrote':['defects.json','pass-fail-matrix.json','runtime-summary.json','result.json'],'defect_count':len(out)},indent=2))
