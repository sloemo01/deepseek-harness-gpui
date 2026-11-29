#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/upload-gates-retry-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/upload-gates-retry-residual/defects.json')
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=json.loads((ART/'static-mechanical-checks.json').read_text())
base=json.loads(BASE.read_text())
F=static['main_functions']; S=static['main_segments']
def rng(x): return f"rust/apps/dsh-gpui/src/main.rs:{x['start_line']}-{x['end_line']}"
common_basis=(
 'At exact candidate d6e23593, rust/apps/dsh-gpui/src/main.rs changed relative to immediate complete fleet58 candidate 725e33f2, '
 'but the complete fleet58→d6e main.rs diff is confined to Browser workspace/session storage ownership, macOS WebKit workspace-key plumbing, Appearance-card tests, Browser occurrence tests, and imports. '
 'The focused diff contains zero added/removed lines matching upload/intake/retry/attachment-progress/picker/abandon/retire/ExternalPaths/clear_ready/reconcile/composer_prompt_attachment/maxConcurrent/locked/machine_busy tokens; a scan of the whole fleet58→d6e product patch finds only two README prose token matches and no product-code upload-lifecycle edit. '
 'All thirteen decisive upload/composer function bodies and both outer ExternalPaths drop handlers plus both composer progress/settled arms extract byte-identically from fleet58 and candidate exact git objects, with only line shifts. '
 'service.rs, input_bar.rs, apply.rs, file-upload host.rs/http.rs, launch.rs, remote-access u009a, hub.rs, attachment view.rs, session-controller u003/session.rs/u003/mod.rs/u003/wire.rs are byte-identical. '
 'desktop_remote.rs changes tests/model-catalog assertions only; the exact owner PeerScope segment remains byte-identical with PrincipalKind::Owner at line 118. '
 'The post-fleet58 permission runtime-context bridge, Browser storage, provider models, terminal ownership/settings tests, time-context, Account indicator, Appearance cards, workspace review controls/preview sizing, login-shell ordering, and docs claims were inspected in full-fleet58-to-candidate.patch, permission-runtime-context-fleet58-to-candidate.diff, desktop-remote-fleet58-to-candidate.diff, web-permission-backend-fleet58-to-candidate.diff, u002-composer-fleet58-to-candidate.diff, and diffstat-fleet58-to-candidate.txt; none edits the decisive native upload/composer control flow or u003 echo-retirement/session-submission code. '
 'TypeScript oracle HEAD is clean 4b399c39a6d1479cd84ca591b4d7c88e24d38a96; oracle needle lines/excerpts are mechanically regenerated in oracle-mechanical-checks.json and excerpts/oracle-*.'
)
refs={
1:[rng(F['intake_composer_paths']),'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-248',rng(S['hero_external_drop']),rng(S['session_external_drop'])],
2:[rng(F['execute_command_line']),'rust/apps/dsh-gpui/src/main.rs:12301-12322'],
3:[rng(F['intake_composer_paths']),rng(F['start_composer_attachment_upload']),'rust/crates/client/ui-conversation/src/units/u119a/service.rs:704-798'],
4:['rust/apps/dsh-gpui/src/main.rs:7217-7260',rng(F['retry_composer_attachment']),rng(F['upload_composer_path']),'rust/crates/client/ui-conversation/src/units/u119a/service.rs:827-839'],
5:[rng(F['upload_composer_path']),rng(F['reconcile_composer_attachment_session']),rng(F['remove_composer_attachment']),'rust/crates/client/ui-conversation/src/units/u119a/service.rs:687-702'],
6:[rng(F['begin_text_submission']),rng(F['submit_composer_admission']),'rust/crates/api/session-controller/src/units/u003/session.rs:410-455','rust/crates/api/session-controller/src/units/u003/session.rs:1660-1685'],
7:[rng(F['begin_text_submission']),rng(F['submit_composer_prompt']),'rust/crates/api/session-controller/src/units/u003/session.rs:148-163'],
8:[rng(F['submit_composer_admission']),rng(F['clear_ready_composer_attachments']),rng(F['composer_prompt_attachment_parts'])],
9:[rng(F['reconcile_composer_attachment_session']),'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:464-510'],
10:['rust/crates/client/ui-conversation/src/units/u119a/service.rs:483-494','rust/crates/client/ui-conversation/src/units/u121b/hub.rs:496-520',rng(F['composer_prompt_attachment_parts'])],
}
ev={
1:['excerpts/rust-main-native-upload-intake-13126-13250.txt','excerpts/rust-inputbar-derived-drop-gate-152-248.txt','excerpts/rust-main-hero-external-drop-19983-19993.txt','excerpts/rust-main-session-external-drop-20542-20552.txt','excerpts/oracle-inputbar-intake-gates-240-305.tsx','static-mechanical-checks.json'],
2:['excerpts/rust-main-command-catalog-execution-12203-12231.txt','excerpts/rust-main-command-pick-candidate-12301-12322.txt','excerpts/oracle-apply-file-action-296-315.ts','excerpts/oracle-input-facade-picker-730-765.ts','excerpts/oracle-inputbar-intake-gates-240-305.tsx','logs/file-picker-search.txt'],
3:['excerpts/rust-main-native-upload-intake-13126-13250.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13252-13380.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts','static-mechanical-checks.json'],
4:['excerpts/rust-main-progress-settled-id-only-7212-7262.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13252-13380.txt','excerpts/rust-main-upload-cancellation-none-1424-1484.txt','excerpts/rust-service-upload-progress-settlement-800-905.txt','excerpts/oracle-service-upload-progress-queue-382-460.ts'],
5:['excerpts/rust-main-upload-cancellation-none-1424-1484.txt','excerpts/rust-main-reconcile-session-clears-attachments-13044-13059.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13252-13380.txt','excerpts/rust-service-create-dispose-queue-680-798.txt','excerpts/oracle-service-dispose-185-205.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
6:['excerpts/rust-main-submission-registration-serialization-1680-1781.txt','excerpts/rust-main-submit-acceptance-13459-13622.txt','excerpts/rust-session-begin-submission-410-455.txt','excerpts/rust-session-on-retire-callback-1660-1685.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
7:['excerpts/rust-main-submission-registration-serialization-1680-1781.txt','excerpts/rust-session-submission-handle-abandon-140-180.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
8:['excerpts/rust-main-submit-acceptance-13459-13622.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13252-13380.txt','excerpts/oracle-service-upload-acceptance-245-320.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
9:['excerpts/rust-main-reconcile-session-clears-attachments-13044-13059.txt','excerpts/rust-apply-cross-session-move-rebind-464-510.txt','excerpts/oracle-apply-move-draft-365-392.ts','excerpts/oracle-service-release-drop-rebind-512-545.ts'],
10:['excerpts/rust-service-send-nonready-image-483-520.txt','excerpts/rust-hub-picker-and-send-session-controller-468-520.txt','excerpts/rust-main-native-upload-start-remove-retry-clear-13252-13380.txt','excerpts/oracle-service-upload-acceptance-245-320.ts'],
}
common_extra=['main-diff-fleet58-to-candidate.patch','full-fleet58-to-candidate.patch','logs/full-diff-upload-token-scan.txt','diffstat-fleet58-to-candidate.txt','permission-runtime-context-fleet58-to-candidate.diff']
out=[]
for d in base['defects']:
    n=int(d['id'].split('-')[1]); x=dict(d)
    x['id']=f'UPG60-{n:02d}'
    x['fleet58_overlap']='residual at exact candidate d6e23593; decisive implementation body byte-identical to fleet58 after line shifts unless otherwise noted in rust_reference'
    x['rust_reference']=refs[n]
    x['evidence']=ev[n]+common_extra
    x['revalidation_basis']=common_basis
    out.append(x)
defects={'candidate_commit':NEW,'immediate_baseline_commit':OLD,'oracle_head':ORACLE,'defect_count':len(out),'evidence_missing':[], 'defects':out}
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True))
print(json.dumps({'defect_count':len(out),'wrote':'defects.json'}))
