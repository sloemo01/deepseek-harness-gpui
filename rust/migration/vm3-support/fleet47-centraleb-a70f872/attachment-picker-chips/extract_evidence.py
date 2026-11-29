#!/usr/bin/env python3
"""Extract exact-candidate and oracle evidence for attachment-picker-chips. Read-only."""
import subprocess,json,hashlib
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/attachment-picker-chips')
RUST='/Users/devin/repos/deepseek-harness-gpui'; ORACLE='/Users/devin/repos/deepseek-harness'
CAND='a70f8725f89a66a9ba425bb05e98adaf4003fe28'; OLD='94dca89161d346718661593dcac0d0b06be36273'

def git_text(repo,spec): return subprocess.check_output(['git','-C',repo,'show',spec],text=True)
def write_ranges(out,repo,spec,path,ranges,label):
 lines=git_text(repo,spec).splitlines()
 with open(out,'a') as f:
  for a,b in ranges:
   f.write(f'--- {label}:{path}:{a}-{b} ---\n')
   for n in range(a,min(b,len(lines))+1): f.write(f'{n}: {lines[n-1]}\n')
   f.write('\n')
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
# Exact candidate excerpts.
for target in ['rust-excerpts.txt','oracle-excerpts.txt']:(OUT/target).write_text('')
rust_ranges={
'rust/apps/dsh-gpui/src/main.rs':[(1885,1911),(1924,2057),(5009,5027),(12191,12400),(12787,12812),(13314,13545),(13633,13770),(18795,18925),(19170,19214)],
'rust/crates/client/ui-conversation/src/units/u119a/service.rs':[(448,544),(546,584),(598,627),(704,768),(771,913),(948,952)],
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs':[(230,251),(334,437),(528,551),(659,661),(1032,1037)],
'rust/crates/client/ui-conversation/src/units/u121a/apply.rs':[(563,630)],
'rust/crates/client/ui-conversation/src/units/u121b/hub.rs':[(468,489)],
'rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs':[(1519,1550)],
'rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs':[(29,65)],
'rust/crates/client/ui-attachment/src/units/u146a/view.rs':[(313,336),(669,694),(713,760),(1216,1224),(1366,1445)],
'rust/crates/ui-prelude/src/composer_view.rs':[(294,314)],
'rust/crates/client/file-upload/src/units/u167a/client.rs':[(145,240),(267,337)],
}
for path,ranges in rust_ranges.items(): write_ranges(OUT/'rust-excerpts.txt',RUST,f'{CAND}:{path}',path,ranges,CAND)
# Oracle excerpts.
oracle_head=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip()
oracle_ranges={
'packages/client/ui-conversation/src/client/apply.ts':[(302,310),(496,538)],
'packages/client/ui-conversation/src/client/service.ts':[(240,320),(322,342),(382,430),(590,617)],
'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx':[(55,104),(241,285),(522,529)],
'packages/client/ui-conversation/src/client/input/editor/view-binding.ts':[(102,118)],
'packages/client/ui-attachment/src/client/ComposerAttachments.tsx':[(69,150)],
'packages/client/ui-primitives/src/ImageLightbox.tsx':[(40,72)],
'packages/client/ui-session/src/client/index.ts':[(620,638)],
'packages/client/file-upload/src/client/runtime.ts':[(85,122),(280,333)],
}
for path,ranges in oracle_ranges.items():
 lines=(Path(ORACLE)/path).read_text().splitlines()
 with open(OUT/'oracle-excerpts.txt','a') as f:
  for a,b in ranges:
   f.write(f'--- oracle@{oracle_head}:{path}:{a}-{b} ---\n')
   for n in range(a,min(b,len(lines))+1): f.write(f'{n}: {lines[n-1]}\n')
   f.write('\n')
# Mechanical fleet45/candidate comparison for lane-relevant Rust files and exact functions.
files=['rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/client/ui-conversation/src/units/u119a/service.rs','rust/crates/client/ui-attachment/src/units/u146a/view.rs','rust/apps/dsh-gpui/src/main.rs']
comparison={'candidate_commit':CAND,'fleet45_commit':OLD,'files':{},'focused_main_functions':{},'oracle_head':oracle_head}
for path in files:
 try:
  a=git_text(RUST,f'{OLD}:{path}'); b=git_text(RUST,f'{CAND}:{path}')
  comparison['files'][path]={'identical_to_fleet45':a==b,'sha256_fleet45':sha(a),'sha256_candidate':sha(b),'candidate_lines':len(b.splitlines())}
 except Exception as e: comparison['files'][path]={'error':str(e)}
# Simple function-body extraction by balanced braces from signature.
def funcs(text):
 out={}; lines=text.splitlines()
 for idx,line in enumerate(lines):
  if line.startswith('    fn ') or line.startswith('fn '):
   name=line.split('fn ',1)[1].split('(',1)[0].strip()
   start=idx; depth=0; seen=False
   for j in range(idx,len(lines)):
    depth+=lines[j].count('{')-lines[j].count('}')
    if '{' in lines[j]: seen=True
    if seen and depth==0:
     out[name]='\n'.join(lines[start:j+1]); break
 return out
oldf=funcs(git_text(RUST,f'{OLD}:rust/apps/dsh-gpui/src/main.rs')); newf=funcs(git_text(RUST,f'{CAND}:rust/apps/dsh-gpui/src/main.rs'))
for name in ['add_composer_draft_files','pick_composer_files','pump_composer_uploads','refresh_composer_access','begin_text_submission','submit_composer_admission','remove_composer_attachment','retry_composer_upload','composer_prompt_parts','command_menu_overlay']:
 a=oldf.get(name); b=newf.get(name)
 comparison['focused_main_functions'][name]={'present_fleet45':a is not None,'present_candidate':b is not None,'identical':a==b if a is not None and b is not None else False,'sha256_fleet45':sha(a) if a else None,'sha256_candidate':sha(b) if b else None}
(OUT/'candidate-fleet45-mechanical.json').write_text(json.dumps(comparison,indent=2,sort_keys=True))
# Availability/grep facts.
greps={}
for term in ['AttachmentPickerGate','classify_file_intake','can_pick_files','on_retire: None','prompt_denied: false','cancel_denied: false','remote_access_state.global("fileUploads/upload")','create_drafts(&session_id, &files, true)']:
 p=subprocess.run(['git','-C',RUST,'grep','-n','-F',term,CAND,'--','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-conversation','rust/crates/client/ui-attachment'],text=True,capture_output=True)
 greps[term]=p.stdout.splitlines()
(OUT/'usage-grep.json').write_text(json.dumps(greps,indent=2))
print(json.dumps({'oracle_head':oracle_head,'written':['rust-excerpts.txt','oracle-excerpts.txt','candidate-fleet45-mechanical.json','usage-grep.json']},sort_keys=True))
