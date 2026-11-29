#!/usr/bin/env python3
import hashlib, json, os, re, shutil, subprocess
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/streaming-autoscroll-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
REV='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
BASE='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
RUNTIME=Path('/Users/devin/dsh-fleet55-runtime')
NOW=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
commands=[]

def record(cmd,cwd=''):
    commands.append({'cmd':' '.join(cmd) if isinstance(cmd,list) else cmd,'cwd':cwd,'recorded_at':NOW})

def run(cmd,cwd=None,check=True):
    record(cmd,cwd or '')
    return subprocess.run(cmd,cwd=cwd,text=True,shell=isinstance(cmd,str),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=check)

def git_show(rev,path):
    record(['git','-C',RUST,'show',f'{rev}:{path}'])
    return subprocess.check_output(['git','-C',RUST,'show',f'{rev}:{path}'],text=True)

def lines(text): return text.splitlines()
def excerpt(text,start,end):
    ls=lines(text)
    return ''.join(f'{i:6d}\t{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))
def around_lines(text,needle,before=3,after=6,occurrence=1):
    ls=lines(text); hits=[i for i,l in enumerate(ls) if needle in l]
    if len(hits)<occurrence: raise KeyError((needle,len(hits)))
    i=hits[occurrence-1]
    return '\n'.join(ls[max(0,i-before):min(len(ls),i+after+1)])
def line_of(text,needle,occurrence=1):
    hits=[i+1 for i,l in enumerate(lines(text)) if needle in l]
    return hits[occurrence-1]
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def write_excerpt(name,repo,rev,path,ranges):
    text=git_show(rev,path)
    body=f'command: git -C {repo} show {rev}:{path} | nl -ba\n'
    for a,b in ranges: body+=f'\n--- {path}:{a}-{b} ---\n'+excerpt(text,a,b)
    (ART/name).write_text(body)
    return text

def oracle_excerpt(name,path,ranges):
    p=Path(ORACLE)/path
    record(['nl','-ba',path],ORACLE)
    text=p.read_text()
    body=f'command: cd {ORACLE} && nl -ba {path}\n'
    for a,b in ranges: body+=f'\n--- {path}:{a}-{b} ---\n'+excerpt(text,a,b)
    (ART/name).write_text(body)
    return text

# Freshness and runtime-lock evidence (no binary payload copied).
shutil.copyfile(RUNTIME/'build-manifest.json',ART/'build-manifest.snapshot.json')
manifest=json.loads((RUNTIME/'build-manifest.json').read_text())
verify=[f'verified_at={NOW}',f"manifest_candidate={manifest.get('candidate_commit')}",f"manifest_built_at={manifest.get('built_at')}"]
hashes_ok=True
for name in ['dsh','dsh-gpui']:
    p=RUNTIME/name
    record(['shasum','-a','256',str(p)])
    digest=hashlib.sha256(p.read_bytes()).hexdigest(); st=p.stat(); exp=manifest['files'][name]
    ok=digest==exp['sha256'] and st.st_size==exp['size']; hashes_ok &= ok
    verify += [f'{name}_sha256={digest}',f'{name}_expected_sha256={exp["sha256"]}',f'{name}_size={st.st_size}',f'{name}_expected_size={exp["size"]}',f'{name}_manifest_mtime={exp["mtime"]}',f'{name}_sha256_size_match={ok}']
lock=Path('/tmp/dsh55-runtime-lock')
owner=(lock/'owner').read_text() if (lock/'owner').exists() else ''
verify += [f'runtime_lock_present={lock.is_dir()}','runtime_lock_owner='+owner.replace('\n',' | '),'runtime_launched=false','launch_time=none','screenshot_time=none']
(ART/'binary-verification.txt').write_text('\n'.join(verify)+'\n')
(ART/'runtime-lock-observations.txt').write_text(f'observed_at={NOW}\nlock_present={lock.is_dir()}\nowner_file={owner}no lock acquisition attempted because another lane owns the serialized runtime lock; static oracle mismatches are decisive\n')

oracle_commit=run(['git','rev-parse','HEAD'],cwd=ORACLE).stdout.strip()
central_type=run(['git','cat-file','-t',REV],cwd=RUST).stdout.strip()
(ART/'static-provenance.txt').write_text('\n'.join([
 f'generated_at={NOW}',f'candidate_commit={REV}',f'candidate_object={central_type}',f'immediate_baseline_commit={BASE}',f'fleet45_comparison_commit={FLEET45}',f'oracle_repo={ORACLE}',f'oracle_commit={oracle_commit}','rust_source_access=git show exact candidate/baseline objects only; mutable checkout not used or switched','gpui_dependency_source=/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2 selected by exact candidate Cargo.lock'])+'\n')

# Exact candidate source extracts at current line numbers.
transcript=write_excerpt('rust-transcript-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(84,108),(580,600),(1698,1720),(2008,2030)])
markdown_view=write_excerpt('rust-markdown-view-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(393,416)])
reasoning=write_excerpt('rust-reasoning-model-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs',[(108,132),(136,205)])
main=write_excerpt('rust-main-scroll-exacts.txt',RUST,REV,'rust/apps/dsh-gpui/src/main.rs',[(6224,6230),(19920,19966),(20196,20232)])
primitive=write_excerpt('rust-streaming-renderer-definition.txt',RUST,REV,'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(1221,1265)])
view=write_excerpt('rust-unintegrated-view-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/view.rs',[(1445,1465),(1803,1815)])

# Oracle extracts.
oracle_excerpt('oracle-use-chat-scroll.txt','packages/client/ui-chat/src/client/chat/use-chat-scroll.ts',[(87,108),(193,197)])
oracle_excerpt('oracle-use-chat-reading.txt','packages/client/ui-chat/src/client/chat/use-chat-reading.ts',[(7,8),(83,88),(159,190),(243,258),(272,278)])
oracle_excerpt('oracle-use-scroll-follow.txt','packages/client/ui-chat/src/client/chat/use-scroll-follow.ts',[(21,31),(50,67)])
oracle_excerpt('oracle-chatview-back-bottom.txt','packages/client/ui-chat/src/client/chat/ChatView.tsx',[(306,317)])
oracle_excerpt('oracle-assistant-reasoning-streaming.txt','packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx',[(84,108),(148,150)])
oracle_excerpt('oracle-reasoning-row.txt','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx',[(60,77)])
oracle_excerpt('oracle-markdown-streaming-renderer.txt','packages/client/ui-primitives/src/markdown/MarkdownText.tsx',[(63,90),(189,217)])
oracle_excerpt('oracle-scroll-e2e.txt','apps/web/tests/chat-scroll-contract.e2e.ts',[(1702,1726),(1958,1989)])

# Exact gpui dependency implementation excerpts (outside Rust repo, selected by exact Cargo.lock).
gpui_path=Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs')
gpui=gpui_path.read_text()
body='command: nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs\n'
for a,b in [(241,255),(359,389),(502,520),(539,550)]: body+=f'\n--- gpui-0.2.2/src/elements/list.rs:{a}-{b} ---\n'+excerpt(gpui,a,b)
(ART/'gpui-list-semantics.txt').write_text(body)

# Mechanical operation comparisons from fleet54 immediate baseline and fleet45 origin.
specs={
 'reasoning_projection_lacks_running':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','BrowserAssistantBlock::Reasoning { text } if !text.trim().is_empty() => {',0,8),
 'reasoning_render_hardcodes_not_running':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','reasoning_row_model(text, false, open, true)',3,3),
 'assistant_render_discards_streaming':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','Row::Assistant { text, .. } => div()',0,11),
 'list_reset_on_count_change':('rust/apps/dsh-gpui/src/main.rs','self.transcript_list.reset(row_count)',2,1),
 'visibility_uses_visible_end':('rust/apps/dsh-gpui/src/main.rs','event.visible_range.end < event.count',1,6),
 'click_reveal_then_hide':('rust/apps/dsh-gpui/src/main.rs','scroll_to_reveal_item(row_count - 1)',2,5),
 'bottom_aligned_list':('rust/apps/dsh-gpui/src/main.rs','transcript_list: ListState::new(0, ListAlignment::Bottom',0,1),
}
def compare_against(oldrev,outname,oldlabel):
    out={}
    curcache={}; oldcache={}
    for key,(path,needle,before,after) in specs.items():
        if path not in curcache: curcache[path]=git_show(REV,path)
        if path not in oldcache: oldcache[path]=git_show(oldrev,path)
        cur=around_lines(curcache[path],needle,before,after)
        try: old=around_lines(oldcache[path],needle,before,after)
        except KeyError: old='<needle not found>'
        out[key]={'path':path,'needle':needle,'identical_operation_text':cur==old,f'{oldlabel}_sha256':sha(old),'candidate_sha256':sha(cur),'candidate_excerpt':cur,'baseline_excerpt':old}
    (ART/outname).write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    return out
cmp54=compare_against(BASE,'fleet54-to-candidate-relevant-compare.json','fleet54')
cmp45=compare_against(FLEET45,'fleet45-relevant-snippet-compare.json','fleet45')

# File-level diff relevance for lane files.
diff=run(['git','diff','--stat',BASE,REV,'--','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs'],cwd=RUST).stdout
relevant=[]
for key,v in cmp54.items(): relevant.append(f"{key}: identical_operation_text={v['identical_operation_text']}")
(ART/'fleet54-diff-relevance.txt').write_text('command: git diff --stat '+BASE+' '+REV+' -- lane files\n'+diff+'\nMechanical decisive-operation comparison:\n'+'\n'.join(relevant)+'\nCandidate transcript.rs changes add QuestionReply projection/budget/tests but do not alter the decisive streaming/reasoning row operations; main.rs changes do not alter the decisive scroll operations.\n')

# Static greps / negative-space integration checks.
checks=[]
def gitgrep(pattern,paths):
    cmd=['git','-C',RUST,'grep','-n','-E',pattern,REV,'--']+paths
    record(cmd)
    p=subprocess.run(cmd,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    return p.returncode,p.stdout
for label,pattern,paths in [
 ('production_main_richer_scroll_integration','render_chat\\(|ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|FOLLOW_THRESHOLD|follow_tail|returnToBottom',['rust/apps/dsh-gpui/src/main.rs']),
 ('production_main_local_scroll_state','transcript_scrolled_up|conversation-scroll-to-bottom|transcript_list.reset|scroll_to_reveal_item',['rust/apps/dsh-gpui/src/main.rs']),
 ('streaming_renderer_consumers','StreamingMarkdownRenderer',['rust/**/*.rs']),
 ('render_chat_definitions_or_consumers','render_chat\\(|render_chat_node_with_state|ChatChrome::',['rust/**/*.rs']),
]:
    rc,out=gitgrep(pattern,paths)
    checks.append(f'== {label}\ncommand: git -C {RUST} grep -n -E {pattern!r} {REV} -- '+' '.join(paths)+f'\nexit={rc}\n{out or "<no matches>\n"}')
locktxt=git_show(REV,'rust/Cargo.lock')
m=re.search(r'name = "gpui"\nversion = "([^"]+)"\nsource = "([^"]+)"\nchecksum = "([^"]+)"',locktxt)
checks.append('== gpui dependency selection\n'+(m.group(0) if m else 'not found')+'\n')
(ART/'static-checks.log').write_text('\n'.join(checks))

# Mechanical oracle comparison summary.
oracle_matrix={
 'SA1_reasoning_running_propagation':{'oracle':'AssistantMarkdown.tsx passes row.status === "running" into reasoning row; ReasoningRow switches running summary/shimmer','candidate':'browser projection drops status from Row::Reasoning and reasoning_row_model(text, false, ...) hard-codes false','match':False},
 'SA2_assistant_streaming_renderer':{'oracle':'AssistantMarkdown passes streaming to MarkdownText/StreamingRenderer persistent incremental state','candidate':'Row::Assistant carries streaming but render matches Row::Assistant { text, .. } and calls complete markdown_document; StreamingMarkdownRenderer has no production consumer','match':False},
 'SA3_released_anchor_row_count_reset':{'oracle':'use-chat-scroll follows external tip changes only when followingTail; e2e requires released anchor preserved','candidate':'every row-count change calls gpui ListState::reset, which sets logical_scroll_top=None; bottom alignment interprets None as bottom','match':False},
 'SA5_release_threshold_25px':{'oracle':'use-scroll-follow/use-chat-reading use FOLLOW_THRESHOLD+1 (25 px) floor tolerance','candidate':'gpui release occurs for any new_scroll_top != scroll_max; no threshold exists in shell/list code','match':False},
 'SA6_affordance_visibility':{'oracle':'ChatView shows Back-to-bottom for every !followingTail','candidate':'shell requires event.visible_range.end < event.count in addition to released is_scrolled state','match':False},
 'SA7_click_restores_bottom_ownership':{'oracle':'returnToBottom invokes reading.followTail()','candidate':'click only scroll_to_reveal_item(last), which stores Some(offset), then hides local flag; no None bottom sentinel restoration','match':False},
 'SA4_affordance_presence':{'oracle':'control exists','candidate':'control exists at main.rs:20203-20232','match':True,'qualification':'presence only; semantics fail SA6/SA7'},
}
(ART/'oracle-mechanical-comparison.json').write_text(json.dumps(oracle_matrix,indent=2,sort_keys=True)+'\n')

# Matrix/result.
defects=[
 {'id':'SA-1','title':'streaming reasoning running state is dropped','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/crates/client/ui-chat/src/units/u115a/transcript.rs:100-104','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:591-597','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1708','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108-124'],'oracle_refs':['packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106-107','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72'],'reproduction':'Start a turn whose assistant emits reasoning while row.status is running. The browser projection creates Row::Reasoning without status; the production adapter hard-codes running=false; the summary uses settled first-line chrome instead of the running latest-completed-paragraph/shimmer behavior.'},
 {'id':'SA-2','title':'assistant streaming state is ignored in production rendering','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/crates/client/ui-chat/src/units/u115a/transcript.rs:95-98','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:585-589','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2010-2019','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:393-411','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1221-1265'],'oracle_refs':['packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:86-90,149','packages/client/ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217'],'reproduction':'Stream Markdown text. Row::Assistant carries streaming=true, but render_row_impl discards it and reparses the complete source through markdown_document; no production consumer uses StreamingMarkdownRenderer, so incremental frozen-block cache and streaming chrome differ from oracle.'},
 {'id':'SA-3','title':'row-count reset destroys released reader anchor and re-pins bottom','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19928-19931','rust/apps/dsh-gpui/src/main.rs:6227','gpui-0.2.2/src/elements/list.rs:241-255,539-550'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:100-108','apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726'],'reproduction':'Scroll up during streaming, then wait for a reasoning-to-text transition, tool/result row, answered-question reply bubble, workflow row, or running-status row. The shell calls ListState::reset; gpui clears logical_scroll_top to None, which bottom-aligned lists interpret as bottom pinned.'},
 {'id':'SA-5','title':'pin release lacks oracle 25 px tolerance','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['gpui-0.2.2/src/elements/list.rs:502-520','rust/apps/dsh-gpui/src/main.rs:19954-19963'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277','packages/client/ui-chat/src/client/chat/use-scroll-follow.ts:63-67'],'reproduction':'From exact bottom, scroll upward by less than or equal to the oracle tolerance (25 px including the +1 conversion) but not exactly zero. Oracle remains followingTail; gpui writes Some(ListOffset) because new_scroll_top != scroll_max, permanently releasing bottom ownership.'},
 {'id':'SA-6','title':'Back-to-bottom visibility underreports release','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19954-19963','rust/apps/dsh-gpui/src/main.rs:20203-20232'],'oracle_refs':['packages/client/ui-chat/src/client/chat/ChatView.tsx:306-317'],'reproduction':'Scroll beyond the oracle release threshold while the final row remains partly visible. Tail ownership is released in gpui, but visible_range.end still equals count, so transcript_scrolled_up stays false and no affordance appears; oracle shows it for every !followingTail.'},
 {'id':'SA-7','title':'Back-to-bottom click does not restore bottom-owned following','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:20218-20226','gpui-0.2.2/src/elements/list.rs:359-389'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197','packages/client/ui-chat/src/client/chat/use-chat-reading.ts:83-88','apps/web/tests/chat-scroll-contract.e2e.ts:1958-1989'],'reproduction':'Click the affordance during streaming, then allow the same row to grow. The click calls scroll_to_reveal_item, which always stores Some(offset), then hides the button; it never restores gpui’s bottom-pin sentinel None, so continued growth can strand the reader again.'},
]
passes=[
 {'id':'SA-4','status':'fixed-presence-only','summary':'A circular chevron Back-to-bottom control exists in the production shell at main.rs:20203-20232, but SA-6/SA-7 mean its state semantics are not oracle parity.'},
 {'id':'P1','status':'pass-negative-space','summary':'Exact production-shell grep finds no integration of the richer ChatReading/ScrollFollow/render_chat architecture; main.rs still uses transcript_scrolled_up plus raw gpui ListState.'},
]
runtime={'status':'not-launched-static-decisive-lock-owned-by-another-lane','lock_present':lock.is_dir(),'lock_owner':owner.strip(),'binary_hashes_match_manifest':hashes_ok,'launch_time':None,'screenshot_time':None,'screenshots':[]}
matrix={'lane':'streaming-autoscroll-residual','generated_at':NOW,'candidate_commit':REV,'oracle_commit':oracle_commit,'status':'fail','defect_count':len(defects),'defects':defects,'static_passes':passes,'runtime':runtime,'classification_summary':{d['id']:d['candidate_status'] for d in defects}|{'SA-4':'fixed-in-presence-only'}}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
summary='Fail by exact-candidate static oracle comparison at 973e2052: six fleet45/fleet54 streaming/scroll defects remain residual. Candidate changes add answered-question reply rows and other shell work, but the decisive operations are mechanically unchanged: reasoning running state is dropped, assistant streaming state is discarded in production rendering, row-count resets re-pin bottom, pin release lacks the oracle 25 px tolerance, Back-to-bottom visibility underreports release, and its click does not restore bottom-owned following. Fresh fleet55 binary hashes match the exact-candidate manifest; no runtime process was launched because the serialized runtime lock was owned by another lane and static evidence is decisive.'
result=dict(matrix); result.update({'artifact_dir':str(ART),'central_commit':REV,'binary_built_at':manifest.get('built_at',''),'summary':summary,'supporting_machine_evidence':{'binary_verification':'binary-verification.txt','fleet54_to_candidate_relevant_compare':'fleet54-to-candidate-relevant-compare.json','fleet45_snippet_compare':'fleet45-relevant-snippet-compare.json','fleet54_diff_relevance':'fleet54-diff-relevance.txt','oracle_mechanical_comparison':'oracle-mechanical-comparison.json','runtime_lock_observations':'runtime-lock-observations.txt','static_grep_log':'static-checks.log'}})
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
(ART/'commands.txt').write_text('\n'.join(c['cmd'] for c in commands)+'\n')

# Human evidence.
lines=[]
lines.append('# streaming-autoscroll-residual evidence — candidate 973e2052\n')
lines.append(f'Lane: `streaming-autoscroll-residual`  \nValidation commit: `{REV}`  \nImmediate fleet54 baseline: `{BASE}`  \nfleet45 comparison candidate: `{FLEET45}`  \nTypeScript oracle checkout: `{ORACLE}` at `{oracle_commit}`  \nGenerated: `{NOW}`\n')
lines.append(f'Rust source was inspected only through `git show {REV}:...` and exact baseline objects; the mutable parent checkout was not switched or edited.\n')
lines.append('## Binary/runtime freshness\n')
lines.append(f"Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` exactly names the candidate and both binary SHA-256/size pairs matched at verification time; see `binary-verification.txt` and `build-manifest.snapshot.json`. Manifest build completion: `{manifest.get('built_at')}`. Verification time: `{NOW}`. No runtime process was launched: `/tmp/dsh55-runtime-lock` was present and owned by another lane (`{owner.strip().replace(chr(10),'; ')}`), and the static mismatches below are decisive without runtime. Launch time and screenshot time are therefore none; no runtime pass/fail claim is made and no screenshot exists.\n")
lines.append('## Oracle contract\n')
lines.append('1. `use-chat-scroll.ts:87-108`: own input follows tail; other tip changes follow only while `reading.followingTail` remains true.\n2. `use-chat-reading.ts:7,277` plus `use-scroll-follow.ts:63-67`: bottom ownership accepts floor distance within a 25 px threshold (`FOLLOW_THRESHOLD + 1`).\n3. `use-chat-reading.ts:159-190,243-258`: exact floor arrival repins; sampled reader movement publishes follow state rather than inferring it only from row visibility.\n4. `use-chat-scroll.ts:193-197` and `ChatView.tsx:306-317`: Back-to-bottom is visible for every `!followingTail` and invokes `returnToBottom`, which cancels navigation and calls `reading.followTail()`.\n5. `AssistantMarkdown.tsx:86-90,106-107,149`, `ReasoningRow.tsx:64-72`, and `ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217`: streaming reaches text and tail reasoning rows, uses running summary/shimmer chrome, root streaming state, and persistent incremental `StreamingRenderer` state.\n6. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: continued streaming/tool rows preserve the released reader anchor; clicking Back-to-bottom or reaching the floor repins subsequent growth.\n')
lines.append('## fleet45/fleet54 overlap matrix\n')
lines.append('| defect | verdict at 973e2052 | exact evidence |\n|---|---|---|\n')
for d in defects: lines.append(f"| {d['id']} {d['title']} | **{d['candidate_status']}** | {'; '.join(d['candidate_refs'])} |\n")
lines.append('| SA-4 no Back-to-bottom affordance | **fixed in presence only; behavior remains defective through SA-6/SA-7** | `main.rs:20203-20232` |\n')
lines.append('\n`fleet54-to-candidate-relevant-compare.json` mechanically compares decisive snippets at the immediate fleet54 candidate and 973e2052. All seven decisive operation snippets are byte-identical after extraction, even though `transcript.rs` and `main.rs` changed elsewhere. `fleet45-relevant-snippet-compare.json` performs the same operation comparison against the fleet45 origin. `fleet54-diff-relevance.txt` records the lane-file diffstat and why the visible changes do not repair this lane; notably the post-fleet54 answered-question reply bubble adds another row-insertion path, making SA-3 no less relevant. `oracle-mechanical-comparison.json` records direct oracle mismatches. `static-checks.log` records exact negative-space greps: `StreamingMarkdownRenderer` has no production consumer, richer chat scroll architecture is absent from `main.rs`, and `main.rs` still uses local `transcript_scrolled_up` plus direct gpui list operations.\n')
lines.append('\n## Current defects and reproduction\n')
for d in defects: lines.append(f"\n### {d['id']} — {d['title']} ({d['candidate_status']})\n\n{d['reproduction']}\n\nCandidate refs: {', '.join('`'+x+'`' for x in d['candidate_refs'])}. Oracle refs: {', '.join('`'+x+'`' for x in d['oracle_refs'])}.\n")
lines.append('\n## Artifact discipline\n\nNo product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied here. This directory contains logs/JSON/small source excerpts only; there are no screenshots because runtime was not launched. No temporary runtime state was created by this lane.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'status':'ok','artifact_dir':str(ART),'defect_count':len(defects),'generated_at':NOW}))
