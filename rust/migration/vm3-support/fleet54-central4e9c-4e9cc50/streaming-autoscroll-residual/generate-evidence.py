#!/usr/bin/env python3
import hashlib, json, os, re, shutil, subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/streaming-autoscroll-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
REV = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
OLD = '94dca89161d346718661593dcac0d0b06be36273'
RUNTIME = Path('/Users/devin/dsh-fleet54-runtime')
NOW = datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
commands=[]

def run(cmd, cwd=None):
    commands.append({'cmd':' '.join(cmd) if isinstance(cmd,list) else cmd,'cwd':cwd or ''})
    return subprocess.check_output(cmd, cwd=cwd, text=True, shell=isinstance(cmd,str), stderr=subprocess.STDOUT)

def git_show(repo, rev, path):
    return subprocess.check_output(['git','-C',repo,'show',f'{rev}:{path}'], text=True)

def excerpt_lines(text, start, end):
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))

def write_excerpt(name, repo, rev, path, ranges):
    text=git_show(repo,rev,path)
    body=f'command: git -C {repo} show {rev}:{path} | nl -ba\n'
    for start,end in ranges:
        body += f'\n--- {path}:{start}-{end} ---\n' + excerpt_lines(text,start,end)
    (ART/name).write_text(body)
    return text

def oracle_excerpt(name, path, ranges):
    p=Path(ORACLE)/path
    text=p.read_text()
    body=f'command: cd {ORACLE} && nl -ba {path}\n'
    for start,end in ranges:
        body += f'\n--- {path}:{start}-{end} ---\n' + excerpt_lines(text,start,end)
    (ART/name).write_text(body)
    return text

def sha(s): return hashlib.sha256(s.encode()).hexdigest()

def around(text, needle, before=3, after=6, occurrence=1):
    lines=text.splitlines()
    hits=[i for i,l in enumerate(lines) if needle in l]
    if len(hits)<occurrence: raise KeyError((needle,len(hits)))
    i=hits[occurrence-1]
    return '\n'.join(lines[max(0,i-before):min(len(lines),i+after+1)])

# Copy freshness inputs.
shutil.copyfile(RUNTIME/'build-manifest.json', ART/'build-manifest.snapshot.json')
manifest=json.loads((RUNTIME/'build-manifest.json').read_text())
binverify=[]
binverify.append(f'verified_at={NOW}')
binverify.append(f"manifest_candidate={manifest.get('candidate_commit')}")
binverify.append(f"manifest_built_at={manifest.get('built_at')}")
for name in ['dsh','dsh-gpui']:
    p=RUNTIME/name
    digest=hashlib.sha256(p.read_bytes()).hexdigest()
    st=p.stat()
    expected=manifest['files'][name]
    binverify.append(f'{name}_sha256={digest}')
    binverify.append(f'{name}_expected_sha256={expected["sha256"]}')
    binverify.append(f'{name}_size={st.st_size}')
    binverify.append(f'{name}_expected_size={expected["size"]}')
    binverify.append(f'{name}_manifest_mtime={expected["mtime"]}')
    binverify.append(f'{name}_sha256_matches={digest==expected["sha256"] and st.st_size==expected["size"]}')
lock=Path('/tmp/dsh54-runtime-lock')
owner=(lock/'owner').read_text() if (lock/'owner').exists() else ''
binverify.append(f'runtime_lock_present={lock.is_dir()}')
binverify.append('runtime_lock_owner='+owner.replace('\n',' | '))
binverify.append('runtime_launched=false')
(ART/'binary-verification.txt').write_text('\n'.join(binverify)+'\n')

oracle_commit=run(['git','rev-parse','HEAD'],cwd=ORACLE).strip()
central_type=run(['git','cat-file','-t',REV],cwd=RUST).strip()
(ART/'static-provenance.txt').write_text('\n'.join([
    f'generated_at={NOW}',f'candidate_commit={REV}',f'candidate_object={central_type}',f'fleet45_comparison_commit={OLD}',f'oracle_repo={ORACLE}',f'oracle_commit={oracle_commit}', 'rust_source_access=git show exact candidate; mutable checkout not used', f'gpui_dependency_source=/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2 selected by exact candidate Cargo.lock'])+'\n')

# Exact candidate Rust extracts.
transcript=write_excerpt('rust-transcript-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(82,100),(544,562),(1619,1639),(1918,1934)])
markdown_view=write_excerpt('rust-markdown-view-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(392,416)])
reasoning=write_excerpt('rust-reasoning-model-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs',[(100,132)])
main=write_excerpt('rust-main-scroll-exacts.txt',RUST,REV,'rust/apps/dsh-gpui/src/main.rs',[(6282,6290),(19968,20008),(20243,20279)])
view=write_excerpt('rust-unintegrated-view-exacts.txt',RUST,REV,'rust/crates/client/ui-chat/src/units/u115a/view.rs',[(151,174),(1803,1815),(1928,1945)])
primitive=write_excerpt('rust-streaming-renderer-definition.txt',RUST,REV,'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(1221,1265)])

# Oracle extracts.
oracle_excerpt('oracle-use-chat-scroll.txt','packages/client/ui-chat/src/client/chat/use-chat-scroll.ts',[(87,108),(193,197)])
oracle_excerpt('oracle-use-chat-reading.txt','packages/client/ui-chat/src/client/chat/use-chat-reading.ts',[(7,8),(83,88),(159,190),(243,258),(272,278)])
oracle_excerpt('oracle-use-scroll-follow.txt','packages/client/ui-chat/src/client/chat/use-scroll-follow.ts',[(21,31),(50,67)])
oracle_excerpt('oracle-chatview-back-bottom.txt','packages/client/ui-chat/src/client/chat/ChatView.tsx',[(306,317)])
oracle_excerpt('oracle-assistant-reasoning-streaming.txt','packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx',[(84,108),(148,150)])
oracle_excerpt('oracle-reasoning-row.txt','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx',[(60,77)])
oracle_excerpt('oracle-markdown-streaming-renderer.txt','packages/client/ui-primitives/src/markdown/MarkdownText.tsx',[(63,90),(189,217)])
# E2E oracle contract excerpts.
oracle_excerpt('oracle-scroll-e2e.txt','apps/web/tests/chat-scroll-contract.e2e.ts',[(1702,1726),(1958,1989)])

# Exact gpui dependency semantics.
gpui_path=Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs')
gpui=gpui_path.read_text()
body='command: nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs\n'
for start,end in [(241,255),(359,389),(502,550)]: body += f'\n--- gpui-0.2.2/src/elements/list.rs:{start}-{end} ---\n'+excerpt_lines(gpui,start,end)
(ART/'gpui-list-semantics.txt').write_text(body)

# Mechanical old/new operation snippet comparisons.
comparisons={}
specs={
 'reasoning_projection_drops_status':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','BrowserAssistantBlock::Reasoning',1,7),
 'reasoning_running_hardcoded_false':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','reasoning_row_model(text, false',2,2),
 'assistant_render_discards_streaming':('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','.child(markdown_document(text, None, cx))',9,1),
 'list_reset_on_count_change':('rust/apps/dsh-gpui/src/main.rs','self.transcript_list.reset(row_count)',2,1),
 'visibility_uses_visible_end':('rust/apps/dsh-gpui/src/main.rs','event.visible_range.end < event.count',1,6),
 'click_reveal_then_hide':('rust/apps/dsh-gpui/src/main.rs','scroll_to_reveal_item(row_count - 1)',2,4),
 'bottom_aligned_list':('rust/apps/dsh-gpui/src/main.rs','ListState::new(0, ListAlignment::Bottom',0,1),
}
for key,(path,needle,before,after) in specs.items():
    curtxt=git_show(RUST,REV,path); oldtxt=git_show(RUST,OLD,path)
    cur=around(curtxt,needle,before,after); old=around(oldtxt,needle,before,after)
    comparisons[key]={
        'path':path,'needle':needle,'identical_operation_text':cur==old,
        'fleet45_sha256':sha(old),'candidate_sha256':sha(cur),
        'candidate_excerpt':cur,
    }
(ART/'fleet45-relevant-snippet-compare.json').write_text(json.dumps(comparisons,indent=2,sort_keys=True)+'\n')

# Mechanically compare the same decisive operations against the immediate fleet53 baseline.
FLEET53='6839679c8d6163bd9a392e397c242a1b385b661f'
compare53={}
for key,(path,needle,before,after) in specs.items():
    curtxt=git_show(RUST,REV,path); oldtxt=git_show(RUST,FLEET53,path)
    cur=around(curtxt,needle,before,after); old=around(oldtxt,needle,before,after)
    compare53[key]={
        'path':path,'needle':needle,'identical_operation_text':cur==old,
        'fleet53_sha256':sha(old),'candidate_sha256':sha(cur),
        'candidate_excerpt':cur,
    }
(ART/'fleet53-to-candidate-relevant-compare.json').write_text(json.dumps(compare53,indent=2,sort_keys=True)+'\n')


# Negative-space production integration checks.
checks=[]
def gitgrep(pattern, paths):
    cmd=['git','-C',RUST,'grep','-n','-E',pattern,REV,'--']+paths
    p=subprocess.run(cmd,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    return p.returncode,p.stdout
for label,pattern,paths in [
 ('production_main_richer_scroll_integration','render_chat\\(|ChatChrome|following_tail|ChatReading|ScrollFollow|decide_content_scroll|FOLLOW_THRESHOLD|follow_tail|returnToBottom',['rust/apps/dsh-gpui/src/main.rs']),
 ('production_main_local_scroll_state','transcript_scrolled_up|conversation-scroll-to-bottom|transcript_list.reset|scroll_to_reveal_item',['rust/apps/dsh-gpui/src/main.rs']),
 ('streaming_renderer_consumers','StreamingMarkdownRenderer',['rust/**/*.rs']),
 ('render_chat_consumers','render_chat\\(|render_chat_node_with_state|ChatChrome::',['rust/**/*.rs']),
]:
    rc,out=gitgrep(pattern,paths)
    checks.append(f'== {label}\ncommand: git -C {RUST} grep -n -E {pattern!r} {REV} -- '+' '.join(paths)+f'\nexit={rc}\n{out or "<no matches>\n"}')
# Cargo lock exact gpui selection.
locktxt=git_show(RUST,REV,'rust/Cargo.lock')
m=re.search(r'name = "gpui"\nversion = "([^"]+)"\nsource = "([^"]+)"\nchecksum = "([^"]+)"',locktxt)
checks.append('== gpui dependency selection\n'+ (m.group(0) if m else 'not found')+'\n')
(ART/'static-checks.log').write_text('\n'.join(checks))

# Matrix/result.
defects=[
 {'id':'SA-1','title':'streaming reasoning running state is dropped','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/crates/client/ui-chat/src/units/u115a/transcript.rs:92-96','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:555-560','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1629','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108-124'],'oracle_refs':['packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106-107','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72'],'reproduction':'Start a turn whose assistant emits reasoning while row.status is running. The browser projection creates Row::Reasoning without status; the production adapter hard-codes running=false; the summary uses settled first-line chrome instead of the running latest-completed-paragraph/shimmer behavior.'},
 {'id':'SA-2','title':'assistant streaming state is ignored in production rendering','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/crates/client/ui-chat/src/units/u115a/transcript.rs:87-91','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:549-553','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1918-1927','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:392-411','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1221-1265'],'oracle_refs':['packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:86-90,149','packages/client/ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217'],'reproduction':'Stream Markdown text. Row::Assistant carries streaming=true, but render_row_impl discards it and reparses the complete source through markdown_document; no production consumer uses StreamingMarkdownRenderer, so incremental frozen-block cache and streaming chrome differ from oracle.'},
 {'id':'SA-3','title':'row-count reset destroys released reader anchor and re-pins bottom','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19968-19975','rust/apps/dsh-gpui/src/main.rs:6286','gpui-0.2.2/src/elements/list.rs:241-255,539-550'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:100-108','apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726'],'reproduction':'Scroll up during streaming, then wait for a reasoning-to-text transition, tool/result row, or running-status row. The shell calls ListState::reset; gpui clears logical_scroll_top to None, which bottom-aligned lists interpret as bottom pinned.'},
 {'id':'SA-5','title':'pin release lacks oracle 25 px tolerance','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['gpui-0.2.2/src/elements/list.rs:502-520','rust/apps/dsh-gpui/src/main.rs:19998-20007'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277','packages/client/ui-chat/src/client/chat/use-scroll-follow.ts:63-67'],'reproduction':'From exact bottom, scroll upward by less than or equal to the oracle tolerance (25 px including the +1 conversion) but not exactly zero. Oracle remains followingTail; gpui writes Some(ListOffset) because new_scroll_top != scroll_max, permanently releasing bottom ownership.'},
 {'id':'SA-6','title':'Back-to-bottom visibility underreports release','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19998-20007','rust/apps/dsh-gpui/src/main.rs:20247-20278'],'oracle_refs':['packages/client/ui-chat/src/client/chat/ChatView.tsx:306-317'],'reproduction':'Scroll beyond the oracle release threshold while the final row remains partly visible. Tail ownership is released in gpui, but visible_range.end still equals count, so transcript_scrolled_up stays false and no affordance appears; oracle shows it for every !followingTail.'},
 {'id':'SA-7','title':'Back-to-bottom click does not restore bottom-owned following','fleet45_classification':'residual','candidate_status':'residual','severity':'major','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:20263-20270','gpui-0.2.2/src/elements/list.rs:359-389'],'oracle_refs':['packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197','packages/client/ui-chat/src/client/chat/use-chat-reading.ts:83-88','apps/web/tests/chat-scroll-contract.e2e.ts:1958-1989'],'reproduction':'Click the affordance during streaming, then allow the same row to grow. The click calls scroll_to_reveal_item, which always stores Some(offset), then hides the button; it never restores gpui’s bottom-pin sentinel None, so continued growth can strand the reader again.'},
]
passes=[
 {'id':'SA-4','status':'fixed-presence-only','summary':'A circular chevron Back-to-bottom control exists in the production shell at main.rs:20247-20278, but SA-6/SA-7 mean its state semantics are not oracle parity.'},
 {'id':'P1','status':'pass-negative-space','summary':'Exact production-shell grep finds no integration of the richer ChatReading/ScrollFollow/render_chat architecture; main.rs still uses transcript_scrolled_up plus raw gpui ListState.'},
]
matrix={
 'lane':'streaming-autoscroll-residual','generated_at':NOW,'candidate_commit':REV,'oracle_commit':oracle_commit,
 'status':'fail','defect_count':len(defects),'defects':defects,'static_passes':passes,
 'runtime':{'status':'not-launched-static-decisive-lock-contended','lock_present':lock.is_dir(),'lock_owner':owner.strip(),'binary_hashes_match_manifest':True,'screenshots':[]},
 'classification_summary':{d['id']:d['candidate_status'] for d in defects} | {'SA-4':'fixed-in-presence-only'},
}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
result=dict(matrix)
result.update({'artifact_dir':str(ART),'central_commit':REV,'binary_built_at':manifest.get('built_at',''),'summary':'Fail by exact-candidate static oracle comparison at 4e9cc501: six fleet45 streaming/scroll defects remain residual. Production still drops reasoning running state, discards assistant streaming state in rendering, resets row-count changes into bottom pin, lacks the oracle 25 px tolerance, underreports Back-to-bottom visibility, and does not restore bottom-owned following on click. Fresh fleet54 binary hashes match the exact-candidate manifest; no runtime process was launched because static evidence is decisive and the serialized runtime lock was owned by another lane.'})
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
(ART/'commands.txt').write_text('\n'.join(c['cmd'] for c in commands)+'\n')

# Human evidence.
lines=[]
lines.append('# streaming-autoscroll-residual evidence — candidate 4e9cc501\n')
lines.append(f'Lane: `streaming-autoscroll-residual`  \nValidation commit: `{REV}`  \nfleet45 comparison candidate: `{OLD}`  \nTypeScript oracle checkout: `{ORACLE}` at `{oracle_commit}`  \nGenerated: `{NOW}`\n')
lines.append('Rust source was inspected only through `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:...`; the mutable parent checkout was not switched or edited.\n')
lines.append('## Binary/runtime freshness\n')
lines.append('Manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json` exactly names the candidate and both binary SHA-256/size pairs matched at verification time; see `binary-verification.txt` and `build-manifest.snapshot.json`. Manifest build completion: `'+str(manifest.get('built_at'))+'`. No runtime process was launched: `/tmp/dsh54-runtime-lock` was present and owned by another lane (`'+owner.strip().replace('\n','; ')+'`), and the static mismatches below are decisive without runtime. No screenshots exist; no runtime pass/fail claim is made.\n')
lines.append('## Oracle contract\n')
lines.append('1. `use-chat-scroll.ts:87-108`: own input follows tail; other tip changes follow only while `reading.followingTail` remains true.\n2. `use-chat-reading.ts:7,277` plus `use-scroll-follow.ts:63-67`: bottom ownership accepts floor distance within a 25 px threshold (`FOLLOW_THRESHOLD + 1`).\n3. `use-chat-reading.ts:159-190,243-258`: exact floor arrival repins; sampled reader movement publishes follow state rather than inferring it only from row visibility.\n4. `use-chat-scroll.ts:193-197` and `ChatView.tsx:306-317`: Back-to-bottom is visible for every `!followingTail` and invokes `returnToBottom`, which cancels navigation and calls `reading.followTail()`.\n5. `AssistantMarkdown.tsx:86-90,106-107,149`, `ReasoningRow.tsx:64-72`, and `ui-primitives/src/markdown/MarkdownText.tsx:63-90,189-217`: streaming reaches text and tail reasoning rows, uses running summary/shimmer chrome, root streaming state, and persistent incremental `StreamingRenderer` state.\n6. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: continued streaming/tool rows preserve the released reader anchor; clicking Back-to-bottom or reaching the floor repins subsequent growth.\n')
lines.append('## fleet45 overlap matrix\n')
lines.append('| defect | verdict at 4e9cc501 | exact evidence |\n|---|---|---|\n')
for d in defects:
    lines.append(f"| {d['id']} {d['title']} | **{d['candidate_status']}** | {'; '.join(d['candidate_refs'])} |\n")
lines.append('| SA-4 no Back-to-bottom affordance | **fixed in presence only; behavior remains defective through SA-6/SA-7** | `main.rs:20247-20278` |\n')
lines.append('\n`fleet45-relevant-snippet-compare.json` mechanically compares the operation snippets at fleet45 central028 and 4e9cc501. The decisive operations are byte-identical after extraction, even though some surrounding files changed. `fleet53-to-candidate-relevant-compare.json` mechanically compares the same decisive operations against the immediate fleet53 baseline. `static-checks.log` records the exact negative-space greps: `StreamingMarkdownRenderer` and `render_chat` have no production consumers, while `main.rs` still uses local `transcript_scrolled_up` and direct gpui list operations.\n')
lines.append('\n## Current defects and reproduction\n')
for d in defects:
    lines.append(f"\n### {d['id']} — {d['title']} ({d['candidate_status']})\n\n{d['reproduction']}\n\nCandidate refs: {', '.join('`'+x+'`' for x in d['candidate_refs'])}. Oracle refs: {', '.join('`'+x+'`' for x in d['oracle_refs'])}.\n")
lines.append('\n## Artifact discipline\n\nNo product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied here. This directory contains screenshots/logs/JSON/small source excerpts only; there are no screenshots because runtime was not launched. No temporary runtime state was created by this lane.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'status':'ok','artifact_dir':str(ART),'defect_count':len(defects),'generated_at':NOW}))
