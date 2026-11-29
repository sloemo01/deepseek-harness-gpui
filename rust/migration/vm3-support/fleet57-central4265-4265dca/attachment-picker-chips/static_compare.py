#!/usr/bin/env python3
"""Exact-candidate static oracle comparison for attachment picker/chips lane.
Uses git show only; never reads the mutable checkout content as candidate proof."""
import hashlib, json, pathlib, re, subprocess, datetime
REPO=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/attachment-picker-chips')
OLD='71192adb8480ad4c6102f808a241edc620829e61'
NEW='4265dcaee0524760e053106a80a1dab890e3831f'
MAIN='rust/apps/dsh-gpui/src/main.rs'

def gitshow(commit,path):
    return subprocess.check_output(['git','-C',str(REPO),'show',f'{commit}:{path}'],text=True)

def lines_with_number(text, start, end):
    ls=text.splitlines()
    return '\n'.join(f'{i+1}: {ls[i]}' for i in range(start-1,min(end,len(ls))))+'\n'

def find_line(text, pattern):
    m=re.search(pattern,text,re.M)
    return text[:m.start()].count('\n')+1 if m else None

def extract_braced(text, pattern):
    m=re.search(pattern,text)
    if not m: return None
    start=m.start()
    brace=text.find('{',m.end()-1)
    if brace < 0: return None
    depth=0
    for i in range(brace,len(text)):
        if text[i]=='{': depth+=1
        elif text[i]=='}':
            depth-=1
            if depth==0:
                return text[start:i+1]
    return None

def extract_fn(text,name):
    return extract_braced(text,rf'(?m)^\s*(?:pub\s+)?(?:async\s+)?fn\s+{re.escape(name)}\b')

def h(s): return hashlib.sha256(s.encode()).hexdigest() if s is not None else None

def grep_exact(commit,pathspecs,regex):
    # exact committed tree grep; return matching lines as compact strings
    out=[]
    for path in pathspecs:
        try: text=gitshow(commit,path)
        except subprocess.CalledProcessError: continue
        for n,line in enumerate(text.splitlines(),1):
            if re.search(regex,line): out.append({'path':path,'line':n,'text':line.strip()})
    return out

def main():
    old=gitshow(OLD,MAIN); new=gitshow(NEW,MAIN)
    blocks={}
    specs={
      'NativeComposerAttachment_struct': rf'(?m)^struct NativeComposerAttachment\b',
      'NativeComposerAttachment_impl': rf'(?m)^impl NativeComposerAttachment\b',
      'upload_composer_path': 'fnupload',
    }
    for name in ['upload_composer_path','begin_text_submission','submit_composer_prompt','intake_composer_paths','start_composer_attachment_upload','remove_composer_attachment','retry_composer_attachment','sync_composer_attachment_view','composer_uploads_pending','submit_composer_admission']:
        for label,text in [('fleet56',old),('candidate',new)]:
            pass
    def add_block(name, extractor):
        a=extractor(old); b=extractor(new)
        blocks[name]={
          'fleet56_sha256':h(a),'candidate_sha256':h(b),'byte_identical':a==b,
          'fleet56_start_line':find_line(old,re.escape(a[:80])) if a else None,
          'candidate_start_line':find_line(new,re.escape(b[:80])) if b else None,
          'candidate_bytes':len(b.encode()) if b else 0,
        }
    for name in ['upload_composer_path','begin_text_submission','submit_composer_prompt','intake_composer_paths','start_composer_attachment_upload','remove_composer_attachment','retry_composer_attachment','sync_composer_attachment_view','composer_uploads_pending','submit_composer_admission']:
        add_block(name,lambda text,n=name: extract_fn(text,n))
    for name,pat in [('NativeComposerAttachment_struct',r'(?m)^struct NativeComposerAttachment\b'),('NativeComposerAttachment_impl',r'(?m)^impl NativeComposerAttachment\b'),('InputBarFacts_literal',r'(?m)^        let facts = InputBarFacts \{')]:
        add_block(name,lambda text,p=pat: extract_braced(text,p))
    files=[
      'rust/apps/dsh-gpui/src/main.rs',
      'rust/crates/client/file-upload/src/units/u167a/client.rs',
      'rust/crates/client/ui-attachment/src/units/u146a/view.rs',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
      'rust/crates/client/ui-conversation/src/units/u119a/service.rs',
      'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs',
      'rust/crates/client/ui-conversation/src/units/u121b/hub.rs',
      'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
      'rust/crates/api/session-controller/src/units/u002/commands.rs',
      'rust/crates/api/session-controller/src/units/u002/composer.rs',
      'rust/crates/api/session-controller/src/units/u003/session.rs',
      'rust/crates/client/file-upload/src/units/u167a/host.rs',
    ]
    fileids=[]
    for p in files:
        try:
            a=gitshow(OLD,p); b=gitshow(NEW,p)
            fileids.append({'path':p,'fleet56_sha256':h(a),'candidate_sha256':h(b),'byte_identical':a==b,'candidate_lines':len(b.splitlines())})
        except subprocess.CalledProcessError as e:
            fileids.append({'path':p,'error':str(e)})
    # Key exact-current line locations and negative indicators.
    loc={}
    for key,pat in {
      'prompt_denied_hardcoded':r'prompt_denied: false',
      'cancel_denied_hardcoded':r'cancel_denied: false',
      'upload_denied_expr':r'upload_denied: !session_present',
      'projection_refusal_none':r'projection\.refusal = None',
      'failed_always_retryable':r'ComposerUploadState::Failed \{ retryable: true \}',
      'on_retire_none':r'on_retire: None',
      'directory_silent_continue':r'if path\.is_dir\(\) \{\s*$',
      'external_drop_calls_intake':r'this\.intake_composer_paths\(&paths, cx\)',
      'immediate_start_upload':r'self\.start_composer_attachment_upload\(',
    }.items():
        matches=[i+1 for i,l in enumerate(new.splitlines()) if re.search(pat,l)]
        loc[key]=matches
    negative={
      'ReferenceInsert_in_main': grep_exact(NEW,[MAIN],r'ReferenceInsert'),
      'picker_use_in_main': grep_exact(NEW,[MAIN],r'bind_file_picker|pick_files\(|prompt_for_paths|FilePickerFace'),
      'fileUploads_upload_in_main': grep_exact(NEW,[MAIN],r'fileUploads/upload'),
      'useAccess_in_main': grep_exact(NEW,[MAIN],r'useAccess|remoteAccess'),
      'ConversationController_or_pump_in_main': grep_exact(NEW,[MAIN],r'ConversationController|pump_file_uploads'),
      'attachment_error_text_call_in_main': grep_exact(NEW,[MAIN],r'attachment_error_text\('),
    }
    oracle_head=subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()
    out={'generated_utc':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),'old_commit':OLD,'candidate_commit':NEW,'oracle_head':oracle_head,'file_identity':fileids,'block_identity':blocks,'candidate_locations':loc,'negative_grep':negative}
    (ART/'mechanical-comparison.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    # concise negative grep text artifact
    with (ART/'candidate-negative-grep.txt').open('w') as f:
        f.write(f'Exact committed-tree grep at {NEW}; empty arrays are positive absence evidence.\n')
        f.write(json.dumps(negative,indent=2,sort_keys=True)+'\n')
    print(json.dumps({'blocks_changed':[k for k,v in blocks.items() if not v['byte_identical']], 'files_changed':[x['path'] for x in fileids if not x.get('byte_identical')]},indent=2))
if __name__=='__main__': main()
