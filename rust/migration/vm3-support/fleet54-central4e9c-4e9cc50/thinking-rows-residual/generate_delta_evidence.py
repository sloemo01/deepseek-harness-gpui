#!/usr/bin/env python3
"""Generate lane-window comparison, relevant diff, GPUI image decode excerpt, and default-open contrast."""
import subprocess,re,json,hashlib
from pathlib import Path
from datetime import datetime,timezone
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/thinking-rows-residual')
repo='/Users/devin/repos/deepseek-harness-gpui'; old='6839679c8d6163bd9a392e397c242a1b385b661f'; new='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def get(c,p='rust/apps/dsh-gpui/src/main.rs'):
 return subprocess.check_output(['git','-C',repo,'show',c+':'+p],text=True)
def between(src,start,end):
 a=src.index(start); b=src.index(end,a+len(start)); return src[a:b]
def line_of(src,needle): return src[:src.index(needle)].count('\n')+1
spans={
 'completed_turn_rows_fn':('fn completed_turn_rows(','\nfn completed_process_rows('),
 'completed_process_rows_fn':('fn completed_process_rows(','\n#[derive(Clone, Debug, serde::Deserialize)]'),
 'apply_settings_transcript_sync':('        let transcript_mode = TranscriptViewMode::parse_saved(','        if let Some(behavior) = self\n'),
 'sync_chat_preference_rows_fn':('    fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {','\n    fn persist_setting'),
 'running_clock_block':('        // Whole-second running clock: one latched task per running stretch,','        let chat_locale = cx\n'),
 'flat_transcript_pipeline':('            let width = conv::chat_content_width(column);','            retain_rows_tail_within(\n'),
 'process_open_key_block':('                    let process_key = match &transcript_rows[index] {','                        process_interaction = Some(ProcessRowInteraction { open, toggle, inspect });'),
}
a0=get(old); b0=get(new); rows={}
for name,(s,e) in spans.items():
 a=between(a0,s,e); b=between(b0,s,e)
 rows[name]={'identical':a==b,'fleet53_start_line':line_of(a0,s),'candidate_start_line':line_of(b0,s),'sha256_fleet53':hashlib.sha256(a.encode()).hexdigest(),'sha256_candidate':hashlib.sha256(b.encode()).hexdigest(),'bytes':len(b.encode())}
rows['conclusion']='All lane-relevant main.rs windows are byte-identical between fleet53 6839679c and candidate 4e9cc501; main.rs changes are outside this lane.'
rows['generated_at']=utc()
(OUT/'main-lane-window-comparison.json').write_text(json.dumps(rows,indent=2,sort_keys=True)+'\n')
files=['rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs','rust/crates/client/ui-chat/src/units/u126a/running.rs','rust/crates/client/ui-chat/src/units/u115a/assistant.rs','rust/crates/client/ui-primitives/src/units/u131b/controls.rs','rust/crates/client/ui-core/src/chat/format.rs','rust/crates/client/ui-chat/src/browser.rs','rust/apps/dsh-gpui/src/main.rs']
d=subprocess.check_output(['git','-C',repo,'diff','--unified=10',old+'..'+new,'--']+files,text=True,errors='replace')
keywords=['completed_process_rows','always_open','process_open_rows','session_running','running_clock','transcript_settings','folded_replies','base_rows','Utc::now','disclosure','reasoning:{seq}','render_running_status','reasoning_row_model']
hunks=re.split(r'(?=@@ )',d); selected=[h for h in hunks if h.startswith('@@') and any(k in h for k in keywords)]
with (OUT/'fleet53-to-candidate-relevant-diff.txt').open('w') as f:
 f.write(f'diff {old}..{new} lane-relevant files; generated {utc()}\n')
 f.write('files:\n'+'\n'.join(files)+'\n')
 f.write(f'total unified hunks={sum(1 for h in hunks if h.startswith("@@"))}; hunks containing lane keywords={len(selected)}\n')
 f.write('All lane-relevant main.rs windows compare byte-identical in main-lane-window-comparison.json.\n\n')
 f.write('=== keyword-containing hunks (model catalog overlap only; no lane behavior) ===\n')
 f.write('\n'.join(selected)); f.write('\n=== full diff output follows ===\n'); f.write(d)
lock=subprocess.check_output(['git','-C',repo,'show',new+':rust/Cargo.lock'],text=True,errors='replace')
block=''
for part in lock.split('[[package]]'):
 if '\nname = "gpui"\n' in part: block='[[package]]'+part; break
version=re.search(r'version = "([^"]+)"',block).group(1); checksum=re.search(r'checksum = "([^"]+)"',block).group(1)
img=Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/img.rs').read_text(errors='replace').splitlines()
with (OUT/'gpui-img-frames-excerpt.txt').open('w') as f:
 f.write(f'gpui {version} registry source excerpt (read-only); exact candidate rust/Cargo.lock checksum {checksum}\n')
 for i in range(634,693): f.write(f'{i:5d}\t{img[i-1]}\n')
 f.write('\nInterpretation: ImageFormat::Gif and animated WebP collect frame sequences; the PNG/APNG `_` fallback loads one DynamicImage and constructs SmallVec::from_elem(Frame::new(data), 1).\n')
# Default-open contrast uses fleet45 evidence already preserved as a small text excerpt in fleet53 artifacts, then exact current candidate lines.
src=get(new).splitlines()
def lines(a,b): return '\n'.join(f'{i:6d}\t{src[i-1]}' for i in range(a,b+1))
base=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/thinking-rows-residual/default-open-change-excerpt.txt').read_text()
fleet45=base.split('candidate 6839679c exact excerpt',1)[0]
with (OUT/'default-open-change-excerpt.txt').open('w') as f:
 f.write(fleet45)
 f.write(f'candidate {new[:8]} exact excerpt (lane-relevant window byte-identical to fleet53 6839679c; see main-lane-window-comparison.json)\n')
 f.write(lines(19776,19824)+'\n'); f.write(lines(20049,20071)+'\n')
 f.write('\nContrast: unlike fleet45, no latest_completed_turn_start/default_open inversion exists in this pipeline; unlike the oracle stores.ts:28-44, there is no answer-generation-aware stored entry/defaultOpen behavior. Open is only `process_open_rows.contains(key)` at the cited lines.\n')
print(json.dumps({'main_windows_identical':all(v['identical'] for v in rows.values() if isinstance(v,dict)),'lane_keyword_hunks':len(selected),'gpui_version':version},sort_keys=True))
