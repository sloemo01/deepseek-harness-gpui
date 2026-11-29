#!/usr/bin/env python3
import json, hashlib, os, shutil, subprocess
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/upload-gates-retry-residual')
CAND='71192adb8480ad4c6102f808a241edc620829e61'
PREV='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
LANE='upload-gates-retry-residual'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=json.loads((ART/'static-mechanical-checks.json').read_text())
binver=json.loads((ART/'binary-verification.json').read_text())
# Copy exact manifest for audit.
shutil.copyfile('/Users/devin/dsh-fleet56-runtime/build-manifest.json', ART/'build-manifest-copy.json')

def defect(id, surface, status, severity, rust_reference, oracle_reference, reproduction_steps, fleet45_overlap, evidence, notes=None):
    return {
      'id':id,'surface':surface,'status':status,'severity':severity,
      'rust_reference':rust_reference,'oracle_reference':oracle_reference,
      'reproduction_steps':reproduction_steps,'fleet45_overlap':fleet45_overlap,
      'revalidation_basis':'At exact candidate 71192adb every decisive upload/composer function body and both outer drop/progress/settled segments are byte-identical to immediate fleet55 candidate 973e2052; the fleet55→71192adb main.rs diff has zero changed lines matching upload/intake/retry/progress/picker/cancellation/echo/reconcile/concurrency tokens. Supporting service/apply/host/http/hub/view/session-controller/remote-access/launch files are byte-identical except input_bar.rs (only an added debug_selector at render line 912) and desktop_remote.rs (only added profile_llm plumbing at install time); neither touches upload gates, owner principal construction, retry identity, cancellation, or prompt acceptance.',
      'evidence':evidence, **({'notes':notes} if notes else {})}

defects=[
 defect('UPG56-01','outer drop intake gates for locked composer and machine-busy composer','residual','major',
 ['rust/apps/dsh-gpui/src/main.rs:13052-13176','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-248','rust/apps/dsh-gpui/src/main.rs:19733-19743','rust/apps/dsh-gpui/src/main.rs:20292-20302'],
 ['packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:248-249','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:277'],
 ['Make the composer locked or machineBusy (for example while admission/input-machine state freezes attachment mutation).','Drop a file onto either GPUI composer surface.','Oracle intakeFiles/canAcceptDrop returns before insertion for locked or machineBusy. GPUI outer ExternalPaths handlers always call intake_composer_paths; intake checks only session/backend/non-continuable-subagent and image batch limits, never locked or machineBusy, so the attachment enters and starts uploading.'],
 'D7 residual/changed; non-continuable-subagent half remains fixed. The upload-access half of older reports remains stale for owner-local GPUI; locked/machineBusy remains residual.',
 ['excerpts/rust-main-native-upload-intake-13052-13176.txt','excerpts/rust-inputbar-derived-drop-gate-152-248.txt','excerpts/rust-main-hero-external-drop-19733-19743.txt','excerpts/rust-main-session-external-drop-20292-20302.txt','excerpts/oracle-inputbar-intake-gates-240-305.tsx','static-mechanical-checks.json']),
 defect('UPG56-02','/file picker action and picker intake lifecycle','residual-new-native-shell-regression','major',
 ['rust/apps/dsh-gpui/src/main.rs:12134-12155','rust/apps/dsh-gpui/src/main.rs:12227-12248'],
 ['packages/client/ui-conversation/src/client/apply.ts:302-310','packages/client/ui-conversation/src/client/input/facade.ts:738-760','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:279-301'],
 ['Open slash commands and choose /file in the oracle: the client contribution runs inputHub.pickFiles, whose availability is the live canAcceptDrop gate, then a native file input supplies intakeFiles.','In GPUI, command rows come from commands/list. Selecting an inputless command executes session.command(line); an input-taking command only rewrites the draft. There is still no prompt_for_paths or bindFilePicker equivalent and no local file-dialog action wired to intake_composer_paths.'],
 'D7 changed/new native regression; fleet45 picker existed but was under-gated',
 ['excerpts/rust-main-command-catalog-execution-12129-12157.txt','excerpts/rust-main-command-pick-candidate-12227-12248.txt','excerpts/oracle-apply-file-action-296-315.ts','excerpts/oracle-input-facade-picker-730-765.ts','excerpts/oracle-inputbar-intake-gates-240-305.tsx','logs/file-picker-search.txt'],
 'The reusable u119b/u121b Rust input facade still contains FilePickerFace/pick_files seams, but exact-commit git grep shows no apps/dsh-gpui/src hit for those seams; the active native shell neither binds nor invokes them. The scoped @ file-reference menu remains a mention/reference surface, not the oracle /file upload picker.'),
 defect('UPG56-03','FIFO upload queue and Host-projected maxConcurrentFileUploads','residual-native-shell-bypass','major',
 ['rust/apps/dsh-gpui/src/main.rs:13052-13176','rust/apps/dsh-gpui/src/main.rs:13178-13218','rust/crates/client/ui-conversation/src/units/u119a/service.rs:704-798'],
 ['packages/client/ui-conversation/src/client/service.ts:448-460','packages/client/ui-conversation/src/client/service.ts:186-193'],
 ['Set or project maxConcurrentFileUploads=1, then add several non-image files to one composer.','Oracle and the reusable Rust controller enqueue FIFO upload tasks and keep only the configured number active.','Native GPUI calls start_composer_attachment_upload for every accepted path immediately and spawns one unbounded task per path; main.rs contains no maxConcurrentFileUploads marker.'],
 'fixed surface regression introduced by native shell',
 ['excerpts/rust-main-native-upload-intake-13052-13176.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13178-13306.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts','static-mechanical-checks.json']),
 defect('UPG56-04','retry supersession and stale upload progress/settlement identity','residual-expanded','major',
 ['rust/apps/dsh-gpui/src/main.rs:7158-7201','rust/apps/dsh-gpui/src/main.rs:13227-13265','rust/apps/dsh-gpui/src/main.rs:1423-1483','rust/crates/client/ui-conversation/src/units/u119a/service.rs:827-839'],
 ['packages/client/ui-conversation/src/client/service.ts:382-396','packages/client/ui-conversation/src/client/service.ts:405-441'],
 ['Start an upload and let it fail so the attachment rail exposes retry.','Activate retry twice in rapid succession or otherwise invoke retry_composer_attachment while earlier work is active. The function has no uploading/error-state guard and starts another uncancelable task for the same id.','Oracle aborts the old controller and ignores progress/settlement unless the current operation controller identity matches. Native GPUI progress/settled events are matched only by attachment id, so either duplicate task can overwrite retry percentage or incorrectly mark the retry failed/ready. The reusable Rust service still has the id-only progress hole even though final settlement is token-guarded.'],
 'D3 residual and expanded in native shell',
 ['excerpts/rust-main-progress-settled-id-only-7153-7203.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13178-13306.txt','excerpts/rust-main-upload-cancellation-none-1423-1483.txt','excerpts/rust-service-upload-progress-settlement-800-905.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts']),
 defect('UPG56-05','upload cancellation/removal/session-switch/disposal quiescence','residual-expanded','major',
 ['rust/apps/dsh-gpui/src/main.rs:1423-1483','rust/apps/dsh-gpui/src/main.rs:12970-12985','rust/apps/dsh-gpui/src/main.rs:13220-13225','rust/crates/client/ui-conversation/src/units/u119a/service.rs:687-702'],
 ['packages/client/ui-conversation/src/client/service.ts:194-205','packages/client/ui-conversation/src/client/service.ts:517-541'],
 ['Drop a large file, then remove its row, retry it, switch Session, or dispose the controller while upload is active.','Oracle removing/dropping a draft aborts its controller and disposal awaits pending uploads before clearing state.','GPUI remove/reconcile only drops rows; upload_composer_path passes None instead of a cancellation token, retry does not cancel old work, and no abort/join exists. The reusable Rust controller aborts but never awaits spawned tasks during dispose.'],
 'D5 residual in reusable service and expanded by native shell',
 ['excerpts/rust-main-upload-cancellation-none-1423-1483.txt','excerpts/rust-main-reconcile-session-clears-attachments-12970-12985.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13178-13306.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-dispose-185-205.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts']),
 defect('UPG56-06','echo-retirement attachment ownership after prompt acceptance','residual','major',
 ['rust/apps/dsh-gpui/src/main.rs:1659-1686','rust/apps/dsh-gpui/src/main.rs:13393-13528','rust/crates/api/session-controller/src/units/u003/session.rs:410-455','rust/crates/api/session-controller/src/units/u003/session.rs:1660-1685'],
 ['packages/client/ui-conversation/src/client/service.ts:285-319'],
 ['Submit a prompt with attachments and let the Host accept it.','Oracle keeps draft ownership until the pending echo retires, using onRetire to distinguish observed and unobserved retirement before release.','GPUI passes on_retire: None and clear_ready_composer_attachments immediately after admission, so no observed/unobserved retirement transaction exists.'],
 'D4 residual',
 ['excerpts/rust-main-submission-registration-serialization-1655-1756.txt','excerpts/rust-main-submit-acceptance-13385-13548.txt','excerpts/rust-session-begin-submission-410-455.txt','excerpts/rust-session-on-retire-callback-1660-1685.txt','excerpts/oracle-service-upload-acceptance-245-320.ts']),
 defect('UPG56-07','prompt acceptance lifecycle when inline-image serialization fails','residual-new-native-shell','major',
 ['rust/apps/dsh-gpui/src/main.rs:1659-1686','rust/apps/dsh-gpui/src/main.rs:1712-1754','rust/crates/api/session-controller/src/units/u003/session.rs:148-163'],
 ['packages/client/ui-conversation/src/client/service.ts:303-310'],
 ['In a continuable subagent session, drop an image, then move/delete the source file before pressing Send.','begin_text_submission registers a local echo; submit_composer_prompt later fails tokio::fs::read(path) before session.prompt is invoked.','Oracle catches serialization failure and calls submission.abandon(), retiring the echo. GPUI has no submission.abandon() call on this failure path, so the pending echo can remain phantom state even though the composer reports failure.'],
 'not observed in fleet45',
 ['excerpts/rust-main-submission-registration-serialization-1655-1756.txt','excerpts/rust-session-submission-handle-abandon-140-180.txt','excerpts/oracle-service-upload-acceptance-245-320.ts','static-mechanical-checks.json']),
 defect('UPG56-08','prompt acceptance attachment capture/supersession','residual-new-native-shell','major',
 ['rust/apps/dsh-gpui/src/main.rs:13393-13528','rust/apps/dsh-gpui/src/main.rs:13267-13274','rust/apps/dsh-gpui/src/main.rs:13285-13306'],
 ['packages/client/ui-conversation/src/client/service.ts:240-319','packages/client/ui-conversation/src/client/service.ts:536-538'],
 ['Upload attachment A, type a prompt, and press Send.','While Host admission is still pending, drop small attachment B (possible because outer drop bypasses locked/busy gates) and let B become ready before the original prompt is accepted.','Oracle captures submitted attachment ids/content and releases only those attachments after acceptance. GPUI stores no submitted attachment id set; on acceptance clear_ready_composer_attachments deletes every ready row, including B, even though B was never part of the accepted prompt.'],
 'not observed in fleet45',
 ['excerpts/rust-main-submit-acceptance-13385-13548.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13178-13306.txt','excerpts/oracle-service-upload-acceptance-245-320.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts']),
 defect('UPG56-09','cross-session draft attachment movement/rebind','residual-new-native-shell-regression','major',
 ['rust/apps/dsh-gpui/src/main.rs:12970-12985','rust/crates/client/ui-conversation/src/units/u121a/apply.rs:464-510'],
 ['packages/client/ui-conversation/src/client/apply.ts:367-389','packages/client/ui-conversation/src/client/service.ts:326-329','packages/client/ui-conversation/src/client/service.ts:373-379'],
 ['In Session A, attach a file or image without starting submission.','Navigate to Session B.','Oracle moveDraft transfers idle draft attachment ids to the next input shell and rebinds upload ownership to the destination Session. GPUI reconcile_composer_attachment_session compares the active Session id and simply clears composer_attachments, losing the attachment and upload state rather than moving/rebinding it.'],
 'fixed surface regression introduced by native shell',
 ['excerpts/rust-main-reconcile-session-clears-attachments-12970-12985.txt','excerpts/rust-apply-cross-session-move-rebind-464-510.txt','excerpts/oracle-apply-move-draft-365-392.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts']),
 defect('UPG56-10','image draft failure/uploading state must reject service submission, not inline','residual-in-library-mitigated-in-native-shell','major',
 ['rust/crates/client/ui-conversation/src/units/u119a/service.rs:483-494','rust/crates/client/ui-conversation/src/units/u121b/hub.rs:496-520','rust/apps/dsh-gpui/src/main.rs:13285-13306'],
 ['packages/client/ui-conversation/src/client/service.ts:252-264','packages/client/ui-conversation/src/client/service.ts:276-283'],
 ['Call ConversationController send_session directly or through the reusable u121b hub with an ordinary-session image draft whose upload row exists and is Uploading or Error.','Oracle uploadFor throws whenever an existing image upload row is absent from the ready set; only an image with no upload row may inline.','Rust service treats missing or non-ready identically and falls through to encode_image, sending bytes inline. The native GPUI shell separately filters only ready attachments, so the GPUI click path is mitigated, but the public/reusable controller path remains divergent.'],
 'D2 residual',
 ['excerpts/rust-service-send-nonready-image-483-520.txt','excerpts/rust-hub-picker-and-send-session-controller-468-520.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13178-13306.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'])
]
owner_reclassification={
 'fleet45_D1':'stale/invalid for owner-local GPUI at exact candidate 71192adb',
 'reason':'dsh-gpui still launches a local sibling dsh desktop-host (launch.rs byte-identical; desktop-host line 201); desktop_remote wraps gateway invocation in PrincipalKind::Owner at exact candidate lines 114-122 with PrincipalKind::Owner at line 117; remote-access owner bypass allows owner at lines 269 and 309. Although desktop_remote.rs changed by one line for profile_llm plumbing, the exact owner PeerScope construction segment is byte-identical to fleet55. Hardcoded denied:false composer facts are therefore semantically correct for this owner-local product path even though browser oracle must read useAccess for potentially non-owner peers. The Remote connection settings composition does not create a non-owner GPUI backend peer.',
 'evidence':['excerpts/rust-dsh-desktop-remote-owner-principal-110-124.txt','excerpts/rust-gpui-launch-local-desktop-host-180-210.txt','excerpts/rust-remote-access-owner-bypass-264-314.txt','excerpts/oracle-remote-access-owner-allow-195-205.ts','desktop-remote-fleet55-to-candidate.diff','static-mechanical-checks.json']}
defout={'generated_at':utc(),'candidate_commit':CAND,'immediate_baseline_commit':PREV,'defect_count':len(defects),'defects':defects,'owner_permission_reclassification':owner_reclassification,'exact_candidate_revalidation':'Exact candidate static comparison used git show at 71192adb and immediate fleet55 baseline 973e2052. All thirteen decisive functions and all four decisive segments are byte-identical; zero upload lifecycle token lines changed in main.rs. The 101-insertion main.rs diff and wider post-fleet55 surfaces were mechanically scanned and do not touch upload/prompt lifecycle behavior.'}
(ART/'defects.json').write_text(json.dumps(defout,indent=2,sort_keys=True)+'\n')

matrix=[]
def row(surface, candidate, evidence, fleet45): matrix.append({'surface':surface,'candidate_71192adb':candidate,'evidence':evidence,'fleet45':fleet45})
row('owner/principal access: session/prompt + session/cancel + fileUploads/upload','pass-owner-semantics; fleet45 defect classification remains stale','launch.rs byte-identical and line 201 still launches local sibling dsh desktop-host; desktop_remote.rs exact owner PeerScope segment 114-122 is byte-identical to fleet55 with PrincipalKind::Owner at line 117; remote-access u009a/mod.rs:269/309 allows owner. The only desktop_remote.rs delta is profile_llm plumbing and does not alter invocation principal.','fail-residual D1 / upload access pass')
row('composer drop intake, image limits, non-continuable subagent refusal','pass-static-for-noncontinuable/image-limit half; fail-residual UPG56-01 for locked/machineBusy','main.rs intake 13052-13176 refuses non-continuable child and applies oracle batch rules, but outer drops at 19733-19743/20292-20302 always intake and never consult locked/machineBusy. input_bar.rs derives the correct can_accept_drop gate, but the outer native drop path never consults it.','fail-residual D7')
row('continuable subagent image inline semantics','pass-fixed in native drop path','main.rs intake computes ordinary_session and inline=image&&!ordinary in the byte-identical intake body; oracle apply.ts:527-528.','fail-residual D6')
row('/file picker action and picker intake gates','fail-residual-new-native-regression UPG56-02','execute_command_line 12134-12155 still sends session.command(line); command selection either rewrites input or sends command; zero prompt_for_paths/bindFilePicker/pick_files hits in apps/dsh-gpui; oracle apply.ts:309 and facade.ts:738-760.','fail-residual D7 (picker existed but bypassed gates)')
row('maxConcurrentFileUploads/FIFO queue','fail-residual-native-bypass UPG56-03','main.rs intake 13052-13176 starts every upload immediately and start_composer_attachment_upload 13178-13218 spawns one task per path; zero concurrency markers in main.rs; reusable service.rs:771-798 and oracle service.ts:448-460 pump a bounded FIFO queue.','pass-static-through-controller')
row('non-ready image upload service rejection','fail-residual-library UPG56-10; native shell click path remains mitigated','service.rs:483-494 ready_receipt else encode_image, consumed through u121b hub 496-520; oracle service.ts:252-264 throws; native composer_prompt_attachment_parts 13285-13306 filters ready only.','fail-residual D2')
row('retry/stale progress isolation and supersession','fail-residual-expanded UPG56-04','native progress/settled id-only main.rs:7158-7201; retry same id without cancellation/error-state guard 13227-13265; cancellation None in upload_composer_path 1423-1483; oracle controller identity service.ts:395/408/414/430.','fail-residual D3')
row('upload removal/session-switch cancellation and disposal quiescence','fail-residual-expanded UPG56-05','remove only retain 13220-13225; session switch clears 12970-12985; upload calls pass cancellation None in 1423-1483; reusable dispose service.rs:687-702 no await vs oracle service.ts:197.','fail-residual D5')
row('prompt acceptance race','pass-static-still-present','submit_composer_admission 13393-13528 is byte-identical to fleet55 and still races on_accept channel against prompt completion with generation guard.','pass-static-still-fixed')
row('echo-retirement attachment ownership','fail-residual UPG56-06','main.rs:1676 on_retire None and admission path 13393-13528 clears ready rows after admission; oracle service.ts:297-318; u003 session.rs unchanged.','fail-residual D4')
row('inline-image serialization failure echo abandonment','fail-residual-new-native UPG56-07','submit_composer_prompt 1712-1754 serialization/read error returns before prompt; no .abandon()/submission.abandon marker in main.rs; oracle service.ts:303-310 calls submission.abandon().','not observed')
row('prompt acceptance attachment capture/supersession','fail-residual-new-native UPG56-08','clear_ready_composer_attachments 13267-13274 clears every ready attachment and admission invokes it after acceptance, not only captured submitted ids; oracle service.ts:285-319/536-538 releases only submitted attachments.','pass/fixed in controller path')
row('cross-session draft movement/rebind','fail-residual-new-native-regression UPG56-09','active native shell reconcile 12970-12985 clears attachments on session switch; oracle apply.ts:367-389 moves ids and rebinds; reusable apply.rs:464-510 remains correct but unused here.','pass-static in reusable apply')
row('upload-held send gate','pass-static-still-present','composer_uploads_pending 13276-13283 and submit_composer_admission 13393-13528 remain byte-identical and block admission with file.stillUploading.','pass-static-still-fixed')
row('file-upload host exact-Session/rollback/subagent/byte-limit gates','pass-static-unchanged','host.rs byte-identical to fleet55; SessionKey/exact-key tables/rollback, byte limit, and subagent refusal excerpts match oracle mechanical needles in packages/client/file-upload/src/index.ts.','pass-static')
row('raw upload HTTP POST/content-type/sessionId/no-store gates','pass-static-unchanged','http.rs byte-identical; gates 75-110 and no-store 160-170 match oracle http-route.ts needles POST/405, content-type/415, sessionId/400, cache-control no-store.','pass-static')
row('runtime GUI probe','blocked-lock-contention','Binary sha256/size/mtime matched exact fleet56 manifest before launch. Atomic mkdir probe of /tmp/dsh56-runtime-lock at 2026-11-29T13:07:33Z failed because another fleet56 lane owned it; no product process was launched, no screenshots exist for this lane, and no lock was stolen or removed. Static exact-candidate control-flow evidence is decisive for all defect determinations.','blocked-lock-contention')
mat={'generated_at':utc(),'candidate_commit':CAND,'matrix':matrix}
(ART/'pass-fail-matrix.json').write_text(json.dumps(mat,indent=2,sort_keys=True)+'\n')
# Runtime summary.
lockprobe=json.loads((ART/'lock-probe.json').read_text())
runtime={'lane':LANE,'candidate_commit':CAND,'manifest_built_at':binver['manifest']['built_at'],'binary_verified_at':binver['verified_at'],'binary_sha256':binver['files']['dsh-gpui']['sha256'],'binary_sha256_matches':binver['files']['dsh-gpui']['sha256_matches'],'lock':'/tmp/dsh56-runtime-lock','lock_probe':lockprobe,'lock_acquired':False,'lock_stolen':False,'product_process_launched':False,'launched_at':None,'screenshot_times':[],'screenshots':[],'status':'blocked-lock-contention','finished_at':utc(),'note':'Runtime GUI probe not attempted because the shared runtime lock was externally owned at probe time. All reported defects are exact-candidate static control-flow mismatches byte-identical to the immediate fleet55 baseline.'}
(ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2,sort_keys=True)+'\n')
# Commands log.
commands='''# Commands/evidence chronology (all validation-only; no source edits, commits, pushes, or branch switches)
# Times UTC.

2026-11-29T13:05-ish  mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/upload-gates-retry-residual
2026-11-29T13:05-ish  cat /Users/devin/dsh-fleet56-runtime/build-manifest.json
2026-11-29T13:06:28  python3 collect_static.py
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui show 71192adb8480ad4c6102f808a241edc620829e61:<path>
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui diff 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- rust/apps/dsh-gpui/src/main.rs
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E 'prompt_for_paths|pick_files|bind_file_picker|bindFilePicker|FilePickerFace' 71192adb8480ad4c6102f808a241edc620829e61 -- rust/apps/dsh-gpui/src rust/crates/client/ui-conversation/src
  - internally verified sha256/size/mtime of /Users/devin/dsh-fleet56-runtime/dsh and dsh-gpui against build-manifest.json
2026-11-29T13:06-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs > inputbar-fleet55-to-candidate.diff
2026-11-29T13:06-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- rust/apps/dsh/src/desktop_remote.rs > desktop-remote-fleet55-to-candidate.diff
2026-11-29T13:06-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff --stat 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 > diffstat-fleet55-to-candidate.txt
2026-11-29T13:07:33  python3 atomic os.mkdir('/tmp/dsh56-runtime-lock') probe; failed with FileExistsError; owner memory-base-light pid 77480; no launch/no removal
2026-11-29T13:11:09  python3 atomic os.mkdir('/tmp/dsh56-runtime-lock') probe; failed with FileExistsError; owner right-sidebar-panels-residual pid 80112; no launch/no removal
2026-11-29T13:08-ish  python3 generate_report.py
'''
(ART/'commands.log').write_text(commands)
# Evidence markdown.
evidence=f'''# fleet56 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `{CAND}` (`git show` objects, never mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet55 exact candidate `{PREV}`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `{static['oracle_head']}`
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `71192adb`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen

## Independent exact-candidate revalidation, not copied fleet55 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from `git show {CAND}:<path>` blobs. Mechanical facts:

1. All thirteen decisive upload/composer function bodies in `rust/apps/dsh-gpui/src/main.rs` are byte-identical to fleet55 after brace-delimited extraction: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation.
2. Both outer `ExternalPaths` drop segments and both composer progress/settled event arms are byte-identical to fleet55.
3. The fleet55→candidate `main.rs` diff (`main-diff-fleet55-to-candidate.patch`) contains **zero** changed lines matching upload/intake/retry/attachment-progress/picker/cancellation/echo-abandonment/concurrency tokens. The diff is 101 insertions/5 deletions but affects unrelated settings/actions/presentation/test surfaces.
4. Supporting `service.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet55.
5. `input_bar.rs` differs by exactly one render-only `.debug_selector(|| "composer-card".into())` line (`inputbar-fleet55-to-candidate.diff`), which does not alter derived drop gates.
6. `desktop_remote.rs` differs by exactly one `profile_llm: llm_runtime.clone()` line (`desktop-remote-fleet55-to-candidate.diff`); the exact owner `PeerScope` invocation segment at 114-122 remains byte-identical and still constructs `PrincipalKind::Owner` at line 117.
7. The post-fleet55 live Models/profile-settings/provider/Think/Plugins/transcript/shortcut/system-prompt surfaces visible in `diffstat-fleet55-to-candidate.txt` do not touch any decisive upload/composer function or segment.
8. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `{CAND}`
- manifest built at: `{binver['manifest']['built_at']}`
- `dsh` sha256 `{binver['files']['dsh']['sha256']}`, size {binver['files']['dsh']['size']}, mtime `{binver['files']['dsh']['mtime']}`: matched
- `dsh-gpui` sha256 `{binver['files']['dsh-gpui']['sha256']}`, size {binver['files']['dsh-gpui']['size']}, mtime `{binver['files']['dsh-gpui']['mtime']}`: matched
- verification time: `{binver['verified_at']}`

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh56-runtime-lock` was probed at `{lockprobe['probe_at']}` and again at `{lockprobe.get('additional_observations',[{}])[-1].get('probe_at','none')}`; both failed because the lock was externally owned, most recently by `{lockprobe.get('owner_after','').splitlines()[0] if lockprobe.get('owner_after') else 'another lane'}`. Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and the decisive code is byte-identical to the immediate fleet55 candidate except for line shifts or irrelevant additions.

## Defect summary at exact candidate 71192adb

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
'''
for d in defects:
    evidence+=f"| `{d['id']}` | {d['surface']} | {d['status']} | {d['fleet45_overlap']} |\n"
evidence+='''
Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 71192adb

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet55 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet55 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:114-122` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 117. This segment is byte-identical to fleet55 even though the file gained one unrelated `profile_llm` install argument.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:18919-18921`) and is not a missing owner permission check.

This does not excuse independent locked/machineBusy drop bypass `UPG56-01` or missing `/file` picker `UPG56-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13074-13088`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13131-13172`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13276-13283`, `13399-13408`).
- Prompt acceptance racing remains present (`main.rs:13393-13528` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG56-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG56-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet55-to-candidate.patch` — complete focused `main.rs` diff proving no upload-lifecycle edits
- `inputbar-fleet55-to-candidate.diff` / `desktop-remote-fleet55-to-candidate.diff` — complete deltas for the only nonidentical support files relevant to this lane
- `diffstat-fleet55-to-candidate.txt` — whole-commit diffstat tail showing post-fleet55 surfaces accounted for
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-probe.json` — runtime lock outcome
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `commands.log` — command/evidence chronology
'''
(ART/'evidence.md').write_text(evidence)
# Artifact hashes excluding itself.
hashes={}
for p in sorted(ART.rglob('*')):
    if p.is_file() and p.name!='artifact-hashes.json':
        if p.stat().st_size < 20_000_000:
            hashes[str(p.relative_to(ART))]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'size':p.stat().st_size}
(ART/'artifact-hashes.json').write_text(json.dumps({'generated_at':utc(),'hashes':hashes},indent=2,sort_keys=True)+'\n')
# Final result.
result={'lane':LANE,'status':'fail','artifact_dir':str(ART),'central_commit':CAND,'candidate_commit':CAND,'binary_built_at':binver['manifest']['built_at'],'binary_sha256':binver['files']['dsh-gpui']['sha256'],'binary_sha256_matches':binver['files']['dsh-gpui']['sha256_matches'],'binary_verified_at':binver['verified_at'],'oracle_head':static['oracle_head'],'defect_count':len(defects),'runtime':runtime,'key_files':{'evidence':'evidence.md','defects':'defects.json','matrix':'pass-fail-matrix.json','static':'static-mechanical-checks.json','oracle':'oracle-mechanical-checks.json','binary':'binary-verification.json','commands':'commands.log','lock':'lock-probe.json'},'summary':'Fail: exact-candidate static oracle comparison revalidates 10 residual upload gate, picker, concurrency, retry/stale-progress, cancellation, echo-retirement, prompt-acceptance supersession, cross-session rebind, and reusable-service image-submission defects. Owner-local prompt/cancel/upload permission hardcoding remains semantically valid because the GPUI sibling desktop-host invokes as PrincipalKind::Owner; fleet45 D1 remains stale after the one-line profile_llm desktop_remote change. Runtime GUI probe blocked because /tmp/dsh56-runtime-lock was externally owned at the atomic probe; no product process launched and no lock stolen.','generated_at':utc()}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
hashes={}
for p in sorted(ART.rglob('*')):
    if p.is_file() and p.name!='artifact-hashes.json' and p.stat().st_size < 20_000_000:
        hashes[str(p.relative_to(ART))]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'size':p.stat().st_size}
(ART/'artifact-hashes.json').write_text(json.dumps({'generated_at':utc(),'hashes':hashes},indent=2,sort_keys=True)+'\n')
print(json.dumps({'written':True,'defects':len(defects),'result':str(ART/'result.json')},indent=2))
