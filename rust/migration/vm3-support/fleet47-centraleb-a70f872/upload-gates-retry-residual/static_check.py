#!/usr/bin/env python3
"""Exact-commit mechanical validation for fleet47 upload-gates-retry-residual."""
import hashlib,json,re,subprocess
from datetime import datetime,timezone
from pathlib import Path

RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/upload-gates-retry-residual')
OLD='94dca89161d346718661593dcac0d0b06be36273'
NEW='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
FILES={
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'service':'rust/crates/client/ui-conversation/src/units/u119a/service.rs',
 'input_bar':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'apply':'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
 'upload_host':'rust/crates/client/file-upload/src/units/u167a/host.rs',
 'upload_http':'rust/crates/client/file-upload/src/units/u167a/http.rs',
}
ORACLE_FILES={
 'InputBar':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',
 'service':'packages/client/ui-conversation/src/client/service.ts',
 'apply':'packages/client/ui-conversation/src/client/apply.ts',
 'upload_index':'packages/client/file-upload/src/index.ts',
 'http_route':'packages/client/file-upload/src/http-route.ts',
}
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def gitshow(commit,path): return subprocess.check_output(['git','-C',str(RUST),'show',f'{commit}:{path}'],text=True)
def shas(text): return hashlib.sha256(text.encode()).hexdigest()
def lines(text): return text.splitlines()
def hits(lines,needle): return [{'line':i+1,'text':l.strip()} for i,l in enumerate(lines) if needle in l]
def excerpt(key,path,start,end):
    path=FILES.get(path,path)
    txt=gitshow(NEW,path); ls=lines(txt)
    body='\n'.join(f'{i+1}: {ls[i]}' for i in range(start-1,min(end,len(ls))))+'\n'
    name=f'excerpts/rust-{key}-{start}-{end}.txt'
    (ART/name).parent.mkdir(parents=True,exist_ok=True)
    (ART/name).write_text(body)
    return name

def oracle_excerpt(key,path,start,end):
    ls=(ORACLE/path).read_text().splitlines()
    body='\n'.join(f'{i+1}: {ls[i]}' for i in range(start-1,min(end,len(ls))))+'\n'
    name=f'excerpts/oracle-{key}-{start}-{end}.txt'
    (ART/name).parent.mkdir(parents=True,exist_ok=True)
    (ART/name).write_text(body)
    return name

def extract_fn(txt,name):
    m=re.search(r'^\s*(?:pub\s+)?fn\s+'+re.escape(name)+r'\b',txt,re.M)
    if not m: return None
    depth=0; started=False
    for j in range(m.start(),len(txt)):
        ch=txt[j]
        if ch=='{': depth+=1; started=True
        elif ch=='}':
            depth-=1
            if started and depth==0: return txt[m.start():j+1]
    return txt[m.start():]

newtxt={k:gitshow(NEW,p) for k,p in FILES.items()}
oldtxt={k:gitshow(OLD,p) for k,p in FILES.items()}
newlines={k:lines(v) for k,v in newtxt.items()}
focused_functions=['begin_text_submission','composer_prompt_parts','refresh_composer_access','ensure_composer_file_lifecycle','pump_composer_uploads','composer_attachments','composer_is_continuable_subagent','add_composer_draft_files','pick_composer_files','remove_composer_attachment','retry_composer_upload','submit_composer','submit_composer_admission']
fcomp={}
for fn in focused_functions:
    a=extract_fn(oldtxt['main'],fn); b=extract_fn(newtxt['main'],fn)
    fcomp[fn]={'present_old':a is not None,'present_candidate':b is not None,'identical':a==b,'sha256_old':hashlib.sha256((a or '').encode()).hexdigest(),'sha256_candidate':hashlib.sha256((b or '').encode()).hexdigest()}
filecomp={k:{'path':FILES[k],'sha256_fleet45':shas(oldtxt[k]),'sha256_candidate':shas(newtxt[k]),'identical_to_fleet45':oldtxt[k]==newtxt[k],'line_count_candidate':len(newlines[k])} for k in FILES}
needles={
 'main':{n:hits(newlines['main'],n) for n in ['prompt_denied: false','cancel_denied: false','fileUploads/upload','create_drafts(&session_id, &files, true)','on_retire: None','release_composer_attachment_ids(&submitted_attachment_ids)','composer_upload_denied || self.composer_controller.is_none','self.composer_is_continuable_subagent(cx)']},
 'service':{n:hits(newlines['service'],n) for n in ['.and_then(DraftFileUpload::ready_receipt)','let encoded = encode_image(&image.file)?;','uploads.contains_key(&progress_id)','pub fn dispose(&self)','pub fn create_drafts','ComposerAttachment::Image(_) => upload_images','current.same_token(&task.cancellation)']},
 'input_bar':{n:hits(newlines['input_bar'],n) for n in ['facts.cancel_denied','facts.prompt_denied','can_accept_drop: !facts.upload_denied','continuable_child: bool','if continuable_child','upload.is_some_and(|upload| !matches!(upload, DraftFileUpload::Ready { .. }))','EnterSubmissionEffect::UploadsHeld']},
 'upload_host':{n:hits(newlines['upload_host'],n) for n in ['pub struct SessionKey','fn rollback(&mut self)','subagent/attachment-invalid','read_at_most(request.data, limit']},
 'upload_http':{n:hits(newlines['upload_http'],n) for n in ['if request.method != "POST"','"allow".to_owned(), "POST"','application/octet-stream','query_value("sessionId")','"cache-control".to_owned(), "no-store"']}
}
static={
 'generated_at':utc(),'candidate_commit':NEW,'fleet45_commit':OLD,
 'source_method':'git show exact commit; no mutable checkout source used',
 'oracle_checkout':str(ORACLE),'oracle_head':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),
 'file_comparison':filecomp,'focused_main_function_comparison':fcomp,'needle_hits':needles,
 'focused_conclusion':all(x['identical'] for x in fcomp.values()) and all(filecomp[k]['identical_to_fleet45'] for k in ['service','input_bar','apply','upload_host','upload_http'])
}
(ART/'static-mechanical-checks.json').write_text(json.dumps(static,indent=2,sort_keys=True))
# Oracle mechanical facts.
oracle={}
oracle_needles={
 'InputBar':["const promptDenied = useAccess('session/prompt') === false","const cancelDenied = useAccess('session/cancel') === false","const uploadDenied = useAccess('fileUploads/upload') === false",'if (uploadDenied || locked || machineBusy || (subagent !== null && !continuable)','const canAcceptDrop ='],
 'service':["throw new Error('conversation.sendSession: one or more files have not finished uploading')","An image draft without an upload, such as a subagent continuation's, sends its bytes inline",'await Promise.allSettled([...this.pendingFileUploads])','onRetire: (settlement) =>','if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return','createDrafts(sessionId: SessionId'],
 'apply':['const ordinary = sessions.binding(sessionId)?.session.getSnapshot().subagent === null','conversation.createDrafts(sessionId, uploads, ordinary)'],
 'upload_index':['subagent/attachment-invalid','private stage(agent: Agent','private assertOrdinaryAgent'],
 'http_route':["if (request.method !== 'POST')","application/octet-stream","url.searchParams.get('sessionId')","'cache-control': 'no-store'"]
}
for key,path in ORACLE_FILES.items():
    txt=(ORACLE/path).read_text(); ls=txt.splitlines()
    oracle[key]={'path':path,'sha256':hashlib.sha256(txt.encode()).hexdigest(),'line_count':len(ls),'needles':{n:hits(ls,n) for n in oracle_needles[key]}}
oracle['checkout_head']=static['oracle_head']; oracle['generated_at']=utc()
(ART/'oracle-mechanical-checks.json').write_text(json.dumps(oracle,indent=2,sort_keys=True))
# Focused excerpts, using exact candidate line positions found above.
excerpts=[]
for args in [
 ('main-begin-submission','main',1885,1904),('main-composer-image-inline','main',2016,2040),
 ('main-access-composer-facts','main',19185,19204),('main-intake-create-uploads','main',12278,12337),
 ('main-release-after-admission','main',12669,12681),('main-acceptance-race','main',13678,13720),
 ('service-uploadfor','service',470,505),('service-createdrafts','service',511,544),('service-dispose','service',686,702),
 ('service-stale-progress','service',800,839),('service-current-settlement','service',877,890),
 ('inputbar-denial-decision','input_bar',235,251),('inputbar-intake-rejection','input_bar',334,349),('inputbar-upload-gate','input_bar',425,505),
 ('upload-host-sessionkey-rollback','upload_host',31,46),('upload-host-subagent','upload_host',574,586),('upload-http-gates','upload_http',80,108)]:
    excerpts.append(excerpt(*args))
for label,filekey,start,end in [
 ('inputbar-access','InputBar',58,66),('inputbar-intake','InputBar',247,278),('inputbar-submit-gate','InputBar',376,407),
 ('service-send-ownership','service',248,320),('service-dispose','service',194,205),('service-progress-identity','service',384,396),
 ('apply-ordinary','apply',526,529),('upload-index-subagent','upload_index',283,290),('http-route-gates','http_route',23,35),('http-route-no-store','http_route',65,70)]:
    excerpts.append(oracle_excerpt(label,ORACLE_FILES[filekey],start,end))
# Focused diff summary: write diff of main and record that focused functions are unchanged.
diff=subprocess.check_output(['git','-C',str(RUST),'diff','--unified=3',OLD,NEW,'--',FILES['main']],text=True)
(ART/'excerpts/fleet45-to-fleet47-main.diff').write_text(diff)
summary={
 'static':static,'oracle':oracle,'excerpts':excerpts,
 'defect_revalidation':{
  'D1': newlines['main'][19197].strip()=='prompt_denied: false,' and newlines['main'][19198].strip()=='cancel_denied: false,',
  'D2': '.and_then(DraftFileUpload::ready_receipt)' in newtxt['main'] and 'encode_image(&image.file)?' in newtxt['main'],
  'D3': 'uploads.contains_key(&progress_id)' in newtxt['service'] and 'controller !== controller' in (ORACLE/ORACLE_FILES['service']).read_text(),
  'D4': 'on_retire: None' in newtxt['main'] and 'release_composer_attachment_ids(&submitted_attachment_ids)' in newtxt['main'],
  'D5': 'pub fn dispose(&self)' in newtxt['service'] and 'await' not in extract_fn(newtxt['service'],'dispose'),
  'D6': 'create_drafts(&session_id, &files, true)' in newtxt['main'],
  'D7': 'composer_upload_denied || self.composer_controller.is_none()' in newtxt['main'] and 'locked' not in extract_fn(newtxt['main'],'pick_composer_files'),
 }}
(ART/'static-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True))
print(json.dumps({'focused_conclusion':static['focused_conclusion'],'excerpt_count':len(excerpts),'static':'static-mechanical-checks.json','oracle':'oracle-mechanical-checks.json'},indent=2))
