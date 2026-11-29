#!/usr/bin/env python3
import hashlib,json,os,re,subprocess
from datetime import datetime,timezone
from pathlib import Path

LANE='upload-gates-retry-residual'
NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/upload-gates-retry-residual')
EXC=ART/'excerpts'; LOGS=ART/'logs'
EXC.mkdir(parents=True,exist_ok=True); LOGS.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(repo,args,check=True):
    r=subprocess.run(['git','-C',repo]+args,capture_output=True)
    if check and r.returncode: raise RuntimeError((repo,args,r.stderr.decode(errors='replace')))
    return r.stdout
def blob(commit,path,repo=RUST):
    r=subprocess.run(['git','-C',repo,'show',f'{commit}:{path}'],capture_output=True)
    if r.returncode: return None
    return r.stdout.decode('utf-8')
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def shabytes(b): return hashlib.sha256(b).hexdigest()
def lines_of(s): return s.splitlines()
def needle_lines(lines,needle): return [i+1 for i,l in enumerate(lines) if needle in l]
def extract_fn(text,name):
    lines=text.splitlines()
    start=None
    for i,l in enumerate(lines):
        if re.search(r'\bfn\s+'+re.escape(name)+r'\s*\(',l): start=i; break
    if start is None: return None
    depth=0; started=False
    for j in range(start,len(lines)):
        # Mechanical brace delimiting is adequate for these functions; all format braces in them are balanced.
        depth += lines[j].count('{') - lines[j].count('}')
        if '{' in lines[j]: started=True
        if started and depth==0:
            return {'name':name,'start_line':start+1,'end_line':j+1,'lines':j-start+1,'text':'\n'.join(lines[start:j+1])+'\n'}
    raise RuntimeError('unclosed '+name)
def extract_between(text,start_pred,end_pred,label):
    lines=text.splitlines(); start=None
    for i,l in enumerate(lines):
        if start_pred(l): start=i; break
    if start is None: return None
    end=len(lines)-1
    for j in range(start+1,len(lines)):
        if end_pred(lines[j]): end=j-1; break
    body='\n'.join(lines[start:end+1])+'\n'
    return {'name':label,'start_line':start+1,'end_line':end+1,'lines':end-start+1,'text':body}
def extract_drop(text,occurrence):
    lines=text.splitlines(); hits=[i for i,l in enumerate(lines) if '.on_drop::<gpui::ExternalPaths>' in l]
    if len(hits)<occurrence: return None
    center=hits[occurrence-1]
    start=center-3; end=center+7
    body='\n'.join(lines[start:end+1])+'\n'
    return {'name':f'external_drop_{occurrence}','start_line':start+1,'end_line':end+1,'lines':end-start+1,'text':body}
def compare_seg(a,b):
    if a is None or b is None: return {'old_present':a is not None,'new_present':b is not None,'identical_to_fleet57':False}
    return {'old_present':True,'new_present':True,'identical_to_fleet57':a['text']==b['text'],'start_line':b['start_line'],'end_line':b['end_line'],'lines':b['lines'],'sha256':sha(b['text']),'fleet57_start_line':a['start_line'],'fleet57_end_line':a['end_line']}
def write_excerpt(path,content,start,end,name):
    ls=content.splitlines()
    out=''.join(f'{i}:{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))
    fn=EXC/name; fn.write_text(out)
    return 'excerpts/'+name

main_new=blob(NEW,'rust/apps/dsh-gpui/src/main.rs'); main_old=blob(OLD,'rust/apps/dsh-gpui/src/main.rs')
assert main_new and main_old
new_lines=main_new.splitlines(); old_lines=main_old.splitlines()
fnames=['intake_composer_paths','start_composer_attachment_upload','remove_composer_attachment','retry_composer_attachment','clear_ready_composer_attachments','composer_uploads_pending','composer_prompt_attachment_parts','submit_composer_admission','begin_text_submission','submit_composer_prompt','upload_composer_path','execute_command_line','reconcile_composer_attachment_session']
functions={}
for n in fnames:
    functions[n]=compare_seg(extract_fn(main_old,n),extract_fn(main_new,n))
progress_new=extract_between(main_new,lambda l:'"composer-attachment/progress" => {' in l,lambda l:'"composer-attachment/settled" => {' in l,'progress_event_arm')
progress_old=extract_between(main_old,lambda l:'"composer-attachment/progress" => {' in l,lambda l:'"composer-attachment/settled" => {' in l,'progress_event_arm')
settled_new=extract_between(main_new,lambda l:'"composer-attachment/settled" => {' in l,lambda l:'"settings/describe" =>' in l,'settled_event_arm')
settled_old=extract_between(main_old,lambda l:'"composer-attachment/settled" => {' in l,lambda l:'"settings/describe" =>' in l,'settled_event_arm')
segments={
 'progress_event_arm':compare_seg(progress_old,progress_new),
 'settled_event_arm':compare_seg(settled_old,settled_new),
 'hero_external_drop':compare_seg(extract_drop(main_old,1),extract_drop(main_new,1)),
 'session_external_drop':compare_seg(extract_drop(main_old,2),extract_drop(main_new,2)),
}
# Peer scope exact segment in desktop_remote.
dr_new=blob(NEW,'rust/apps/dsh/src/desktop_remote.rs'); dr_old=blob(OLD,'rust/apps/dsh/src/desktop_remote.rs')
def peerseg(text):
    return extract_between(text,lambda l:'let peer = PeerScope::with_id(' in l,lambda l:'let result = self' in l,'owner_peer_scope')
owner_peer=compare_seg(peerseg(dr_old),peerseg(dr_new))
# Diff token scan.
patch=subprocess.check_output(['git','-C',RUST,'diff',OLD,NEW,'--','rust/apps/dsh-gpui/src/main.rs']).decode()
(ART/'main-diff-fleet57-to-candidate.patch').write_text(patch)
tok=re.compile(r'upload|intake|retry|attachment.progress|composer-attachment|picker|pick_files|prompt_for_paths|bindFilePicker|abandon|on_retire|ExternalPaths|clear_ready|reconcile_composer|composer_prompt_attachment|maxConcurrent|locked|machine_busy',re.I)
changed_token_lines=[f'{i+1}:{l}' for i,l in enumerate(patch.splitlines()) if (l.startswith('+') or l.startswith('-')) and not l.startswith(('+++','---')) and tok.search(l)]
# File inventory.
paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-conversation/src/units/u119a/service.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/crates/client/file-upload/src/units/u167a/host.rs','rust/crates/client/file-upload/src/units/u167a/http.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh-gpui/src/launch.rs','rust/crates/api/remote-access/src/units/u009a/mod.rs','rust/crates/client/ui-conversation/src/units/u121b/hub.rs','rust/crates/client/ui-attachment/src/units/u146a/view.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/api/session-controller/src/units/u003/mod.rs','rust/crates/api/session-controller/src/units/u003/wire.rs']
files=[]
for p in paths:
    a=blob(OLD,p); b=blob(NEW,p)
    files.append({'path':p,'fleet57_lines':None if a is None else len(a.splitlines()),'candidate_lines':None if b is None else len(b.splitlines()),'fleet57_sha256':None if a is None else sha(a),'candidate_sha256':None if b is None else sha(b),'byte_identical_to_fleet57':a==b,'candidate_object':git(RUST,['rev-parse',f'{NEW}:{p}']).decode().strip()})
# Needles.
needles=['bindFilePicker','prompt_for_paths','pick_files','maxConcurrentFileUploads','max_concurrent_file_uploads','on_retire: None,','.abandon()','submission.abandon','prompt_denied: false','cancel_denied: false','upload_denied:','composer-attachment/progress','composer-attachment/settled','commands/list','session.command(line','outer ExternalPaths on_drop']
main_needles={}
for n in needles:
    if n=='outer ExternalPaths on_drop': hits=[i+1 for i,l in enumerate(new_lines) if '.on_drop::<gpui::ExternalPaths>' in l]
    else: hits=needle_lines(new_lines,n)
    main_needles[n]=hits
# service needles.
service=blob(NEW,'rust/crates/client/ui-conversation/src/units/u119a/service.rs'); service_lines=service.splitlines()
dispose_line=needle_lines(service_lines,'pub fn dispose')
dispose_body=''
if dispose_line:
    start=dispose_line[0]-1
    end=min(len(service_lines),start+18)
    dispose_body='\n'.join(service_lines[start:end])
service_needles={
 'abort calls':needle_lines(service_lines,'.abort()'),
 'dispose_method_lines':dispose_line,
 'dispose_body_contains_await':'await' in dispose_body,
 'encode_image fallback':needle_lines(service_lines,'encode_image(&image.file)?'),
 'progress_callback_lines':needle_lines(service_lines,'let progress: UploadProgress'),
 'progress_uploading_insert_lines':needle_lines(service_lines,'DraftFileUpload::Uploading { loaded, total }'),
 'still_current same_token settlement':needle_lines(service_lines,'still_current'),
 'pump_file_uploads':needle_lines(service_lines,'pump_file_uploads'),
 'ready_receipt image branch':needle_lines(service_lines,'DraftFileUpload::ready_receipt'),
}
# owner evidence.
launch=blob(NEW,'rust/apps/dsh-gpui/src/launch.rs').splitlines(); remote=blob(NEW,'rust/crates/api/remote-access/src/units/u009a/mod.rs').splitlines(); dr_lines=dr_new.splitlines()
owner={
 'desktop_remote_owner_peer_scope':owner_peer,
 'desktop_remote_principal_kind_owner_lines':needle_lines(dr_lines,'PrincipalKind::Owner'),
 'launch_desktop_host_arg_lines':needle_lines(launch,'"desktop-host".into()'),
 'remote_access_owner_decide_lines':needle_lines(remote,'request.principal.kind == "owner"'),
 'remote_access_owner_allows_lines':needle_lines(remote,'principal.kind == "owner"'),
}
# oracle mechanical checks.
oracle_head=git(ORACLE,['rev-parse','HEAD']).decode().strip()
oracle_files={
'packages/api/remote-access/src/index.ts':["if (principal.kind === 'owner' || action === FOLLOW_ACTION) return ALLOW"],
'packages/client/file-upload/src/http-route.ts':["if (request.method !== 'POST')","mediaType !== 'application/octet-stream'","sessionId === null || sessionId === ''","'cache-control': 'no-store'"],
'packages/client/file-upload/src/index.ts':['private readonly stagedFiles = new WeakMap<Session','previous: upload.requestId','if (this.ctx.agents.get(agent.id) !== agent)','subagent conversations do not accept file uploads','if (length > limit)'],
'packages/client/ui-conversation/src/client/apply.ts':['inputHub.pickFiles','const ordinary = sessions.binding(sessionId)?.session.getSnapshot().subagent === null','const drafts = conversation.createDrafts(sessionId, uploads, ordinary)'],
'packages/client/ui-conversation/src/client/input/facade.ts':['bindFilePicker','pickFiles'],
'packages/client/ui-conversation/src/client/service.ts':['maxConcurrentFileUploads','await Promise.allSettled([...this.pendingFileUploads])','onRetire: (settlement) => {','fileUploadOperations.get(attachment.id)?.controller !== controller','one or more files have not finished uploading'],
'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx':["useAccess('session/prompt')","useAccess('session/cancel')","useAccess('fileUploads/upload')",'if (uploadDenied || locked || machineBusy || (subagent !== null && !continuable)'],
}
oracle_out={'oracle_repo':ORACLE,'oracle_head':oracle_head,'files':{},'generated_at':utc()}
for p,nds in oracle_files.items():
    txt=blob(oracle_head,p,ORACLE); ls=txt.splitlines()
    oracle_out['files'][p]={'lines':len(ls),'sha256':sha(txt),'needle_lines':{n:needle_lines(ls,n) for n in nds}}
(ART/'oracle-mechanical-checks.json').write_text(json.dumps(oracle_out,indent=2,sort_keys=True))
# Binary verification.
manifest_path=Path('/Users/devin/dsh-fleet58-runtime/build-manifest.json')
binver={'verified_at':utc(),'manifest_path':str(manifest_path)}
if manifest_path.exists():
    man=json.loads(manifest_path.read_text()); binver['manifest']=man; binver['files']={}
    for name in ['dsh','dsh-gpui']:
        p=Path('/Users/devin/dsh-fleet58-runtime')/name
        if p.exists():
            data=p.read_bytes(); ent=man.get('files',{}).get(name,{})
            binver['files'][name]={'path':str(p),'sha256':shabytes(data),'size':len(data),'mtime':datetime.fromtimestamp(p.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'expected_sha256':ent.get('sha256'),'expected_size':ent.get('size'),'expected_mtime':ent.get('mtime'),'sha256_matches':shabytes(data)==ent.get('sha256'),'size_matches':len(data)==ent.get('size')}
    binver['candidate_matches']=man.get('candidate_commit')==NEW
else: binver['manifest_missing']=True
(ART/'binary-verification.json').write_text(json.dumps(binver,indent=2,sort_keys=True))
# Excerpts.
excerpts={}
def ex_line(path,needle,occurrence=1): return needle_lines(path.splitlines(),needle)[occurrence-1]
try:
    fi=functions['intake_composer_paths']; fs=functions['start_composer_attachment_upload']; fr=functions['retry_composer_attachment']; fc=functions['clear_ready_composer_attachments']; fcp=functions['composer_prompt_attachment_parts']; fa=functions['submit_composer_admission']; fb=functions['begin_text_submission']; fp=functions['submit_composer_prompt']; fu=functions['upload_composer_path']; fe=functions['execute_command_line']; fre=functions['reconcile_composer_attachment_session']
    excerpts['rust-main-native-upload-intake']=write_excerpt('',main_new,fi['start_line'],fi['end_line'],f"rust-main-native-upload-intake-{fi['start_line']}-{fi['end_line']}.txt")
    excerpts['rust-main-native-upload-start-remove-retry-clear']=write_excerpt('',main_new,fs['start_line'],fcp['end_line'],f"rust-main-native-upload-start-remove-retry-clear-{fs['start_line']}-{fcp['end_line']}.txt")
    excerpts['rust-main-progress-settled-id-only']=write_excerpt('',main_new,segments['progress_event_arm']['start_line']-5,segments['settled_event_arm']['end_line']+2,f"rust-main-progress-settled-id-only-{segments['progress_event_arm']['start_line']-5}-{segments['settled_event_arm']['end_line']+2}.txt")
    excerpts['rust-main-upload-cancellation-none']=write_excerpt('',main_new,fu['start_line'],fu['end_line'],f"rust-main-upload-cancellation-none-{fu['start_line']}-{fu['end_line']}.txt")
    excerpts['rust-main-reconcile-session-clears-attachments']=write_excerpt('',main_new,fre['start_line'],fre['end_line'],f"rust-main-reconcile-session-clears-attachments-{fre['start_line']}-{fre['end_line']}.txt")
    excerpts['rust-main-submission-registration-serialization']=write_excerpt('',main_new,fb['start_line']-4,fp['end_line']+2,f"rust-main-submission-registration-serialization-{fb['start_line']-4}-{fp['end_line']+2}.txt")
    excerpts['rust-main-submit-acceptance']=write_excerpt('',main_new,fa['start_line']-8,fa['end_line']+20,f"rust-main-submit-acceptance-{fa['start_line']-8}-{fa['end_line']+20}.txt")
    excerpts['rust-main-command-catalog-execution']=write_excerpt('',main_new,fe['start_line']-5,fe['end_line']+2,f"rust-main-command-catalog-execution-{fe['start_line']-5}-{fe['end_line']+2}.txt")
    pc=extract_fn(main_new,'pick_command_candidate'); excerpts['rust-main-command-pick-candidate']=write_excerpt('',main_new,pc['start_line'],pc['end_line'],f"rust-main-command-pick-candidate-{pc['start_line']}-{pc['end_line']}.txt")
    excerpts['rust-main-hero-external-drop']=write_excerpt('',main_new,segments['hero_external_drop']['start_line'],segments['hero_external_drop']['end_line'],f"rust-main-hero-external-drop-{segments['hero_external_drop']['start_line']}-{segments['hero_external_drop']['end_line']}.txt")
    excerpts['rust-main-session-external-drop']=write_excerpt('',main_new,segments['session_external_drop']['start_line'],segments['session_external_drop']['end_line'],f"rust-main-session-external-drop-{segments['session_external_drop']['start_line']}-{segments['session_external_drop']['end_line']}.txt")
    access=needle_lines(new_lines,'prompt_denied: false')[0]; excerpts['rust-main-access-facts']=write_excerpt('',main_new,access-8,access+8,f'rust-main-access-facts-{access-8}-{access+8}.txt')
except Exception as e:
    (LOGS/'excerpt-error.txt').write_text(repr(e))
# Fixed-line auxiliary excerpts.
aux=[
 ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',152,248,'rust-inputbar-derived-drop-gate-152-248.txt'),
 ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',320,385,'rust-inputbar-intake-limits-320-385.txt'),
 ('rust/crates/client/ui-conversation/src/units/u119a/service.rs',483,520,'rust-service-send-nonready-image-483-520.txt'),
 ('rust/crates/client/ui-conversation/src/units/u119a/service.rs',680,798,'rust-service-create-dispose-queue-680-798.txt'),
 ('rust/crates/client/ui-conversation/src/units/u119a/service.rs',800,905,'rust-service-upload-progress-settlement-800-905.txt'),
 ('rust/crates/client/ui-conversation/src/units/u121a/apply.rs',464,510,'rust-apply-cross-session-move-rebind-464-510.txt'),
 ('rust/crates/client/ui-conversation/src/units/u121b/hub.rs',468,520,'rust-hub-picker-and-send-session-controller-468-520.txt'),
 ('rust/crates/client/ui-attachment/src/units/u146a/view.rs',342,370,'rust-attachment-retry-control-342-370.txt'),
 ('rust/crates/client/ui-attachment/src/units/u146a/view.rs',632,702,'rust-attachment-retry-events-632-702.txt'),
 ('rust/apps/dsh/src/desktop_remote.rs',110,124,'rust-dsh-desktop-remote-owner-principal-110-124.txt'),
 ('rust/apps/dsh-gpui/src/launch.rs',180,210,'rust-gpui-launch-local-desktop-host-180-210.txt'),
 ('rust/crates/api/remote-access/src/units/u009a/mod.rs',264,314,'rust-remote-access-owner-bypass-264-314.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/host.rs',31,75,'rust-upload-host-session-binding-31-75.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/host.rs',160,225,'rust-upload-host-rollback-160-225.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/host.rs',350,362,'rust-upload-host-byte-limit-350-362.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/host.rs',570,585,'rust-upload-host-subagent-refusal-570-585.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/http.rs',75,110,'rust-upload-http-gates-75-110.txt'),
 ('rust/crates/client/file-upload/src/units/u167a/http.rs',160,170,'rust-upload-http-no-store-160-170.txt'),
 ('rust/crates/api/session-controller/src/units/u003/session.rs',140,180,'rust-session-submission-handle-abandon-140-180.txt'),
 ('rust/crates/api/session-controller/src/units/u003/session.rs',410,455,'rust-session-begin-submission-410-455.txt'),
 ('rust/crates/api/session-controller/src/units/u003/session.rs',1660,1685,'rust-session-on-retire-callback-1660-1685.txt'),
]
for p,st,en,name in aux:
    txt=blob(NEW,p); write_excerpt(p,txt,st,en,name)
# Oracle excerpts exact ranges from fleet57, regenerated from oracle HEAD.
oracle_ex=[
 ('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',55,70,'oracle-inputbar-access-55-70.tsx'),
 ('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',240,305,'oracle-inputbar-intake-gates-240-305.tsx'),
 ('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',515,532,'oracle-inputbar-picker-button-515-532.tsx'),
 ('packages/client/ui-conversation/src/client/apply.ts',296,315,'oracle-apply-file-action-296-315.ts'),
 ('packages/client/ui-conversation/src/client/apply.ts',365,392,'oracle-apply-move-draft-365-392.ts'),
 ('packages/client/ui-conversation/src/client/apply.ts',520,532,'oracle-apply-subagent-image-upload-520-532.ts'),
 ('packages/client/ui-conversation/src/client/input/facade.ts',730,765,'oracle-input-facade-picker-730-765.ts'),
 ('packages/client/ui-conversation/src/client/service.ts',185,205,'oracle-service-dispose-185-205.ts'),
 ('packages/client/ui-conversation/src/client/service.ts',245,320,'oracle-service-upload-acceptance-245-320.ts'),
 ('packages/client/ui-conversation/src/client/service.ts',382,460,'oracle-service-upload-progress-queue-382-460.ts'),
 ('packages/client/ui-conversation/src/client/service.ts',512,545,'oracle-service-release-drop-rebind-512-545.ts'),
 ('packages/client/file-upload/src/index.ts',198,224,'oracle-file-upload-prompt-binding-rollback-198-224.ts'),
 ('packages/client/file-upload/src/index.ts',254,291,'oracle-file-upload-host-staging-subagent-254-291.ts'),
 ('packages/client/file-upload/src/index.ts',309,340,'oracle-file-upload-byte-limit-309-340.ts'),
 ('packages/client/file-upload/src/http-route.ts',23,72,'oracle-file-upload-http-gates-23-72.ts'),
 ('packages/api/remote-access/src/index.ts',195,205,'oracle-remote-access-owner-allow-195-205.ts'),
]
for p,st,en,name in oracle_ex:
    txt=blob(oracle_head,p,ORACLE); write_excerpt(p,txt,st,en,name)
# Picker search exact commit tree.
grep=subprocess.run(['git','-C',RUST,'grep','-n','-E','prompt_for_paths|pick_files|bind_file_picker|bindFilePicker|FilePickerFace',NEW,'--','rust/apps/dsh-gpui/src','rust/crates/client/ui-conversation/src'],capture_output=True,text=True)
(LOGS/'file-picker-search.txt').write_text('command: git grep -n -E prompt_for_paths\\|pick_files\\|bind_file_picker\\|bindFilePicker\\|FilePickerFace <candidate> -- rust/apps/dsh-gpui/src rust/crates/client/ui-conversation/src\nexit: '+str(grep.returncode)+'\n'+grep.stdout+grep.stderr)
# Session controller needles.
u003=blob(NEW,'rust/crates/api/session-controller/src/units/u003/session.rs').splitlines()
session_lifecycle={'begin_submission_lines':needle_lines(u003,'pub async fn begin_submission'),'submission_handle_abandon_lines':needle_lines(u003,'pub fn abandon'),'on_retire_invocation_lines':needle_lines(u003,'on_retire'),'session_rs_byte_identical_to_fleet57':next(x['byte_identical_to_fleet57'] for x in files if x['path'].endswith('u003/session.rs'))}
static={
 'generated_at':utc(),'lane':LANE,'candidate_commit':NEW,'immediate_baseline_commit':OLD,'comparison_basis':'exact git show blobs at candidate 725e33f2 and immediate fleet57 candidate 4265dcae; oracle pinned to clean HEAD',
 'oracle_head':oracle_head,'files':files,'main_functions':functions,'main_segments':segments,'main_needles':main_needles,'service_needles':service_needles,'owner_principal_evidence':owner,'session_controller_prompt_lifecycle':session_lifecycle,
 'focused_diff_stat_fleet57_to_candidate':subprocess.check_output(['git','-C',RUST,'diff','--stat',OLD,NEW,'--','rust/apps/dsh-gpui/src/main.rs']).decode(),
 'upload_lifecycle_token_lines_changed_in_main_diff':changed_token_lines,
 'excerpts':excerpts,
 'interpretation':'rust/apps/dsh-gpui/src/main.rs is not byte-identical to fleet57: the candidate adds incremental streaming-window/trajectory handling, macOS WebKit Browser-sidebar integration, guide rendering, and tests. Nevertheless every extracted decisive upload/composer function body and both drop/progress/settled segments are byte-identical after line shifts, and the fleet57-to-candidate main.rs diff contains zero changed lines matching upload lifecycle tokens. Supporting reusable upload/service/host/http/input/permission/session-controller files are byte-identical except desktop_remote.rs, whose delta changes LLM dispatcher composition while preserving the exact PrincipalKind::Owner invocation peer segment, and u003/mod.rs, which only re-exports SessionEventWindowUpdate.'
}
(ART/'static-mechanical-checks.json').write_text(json.dumps(static,indent=2,sort_keys=True))
print(json.dumps({'static':'written','oracle_head':oracle_head,'changed_token_lines':len(changed_token_lines),'all_functions_identical':all(v['identical_to_fleet57'] for v in functions.values()),'all_segments_identical':all(v['identical_to_fleet57'] for v in segments.values()),'binary_candidate_matches':binver.get('candidate_matches')},indent=2))
