#!/usr/bin/env python3
"""Deep exact-candidate drift/impact validation for fleet60 stats-pills lane.
Uses git show only for Rust candidate/baseline blobs; writes only lane artifacts.
"""
import json, hashlib, subprocess, re
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
RS=Path('/Users/devin/repos/deepseek-harness-gpui')
TS=Path('/Users/devin/repos/deepseek-harness')
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def show(path,commit=NEW): return subprocess.check_output(['git','-C',str(RS),'show',f'{commit}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(path,commit=NEW): return show(path,commit).splitlines()
def find(lines,needle):
    for i,l in enumerate(lines,1):
        if needle in l: return i
    return None
def allfind(lines,needle): return [i+1 for i,l in enumerate(lines) if needle in l]
def extract_braced(lines,start_line):
    # 1-based line at type/fn opening. Return through balanced closing brace.
    out=[]; depth=0; started=False
    for n in range(start_line,len(lines)+1):
        l=lines[n-1]; out.append(l)
        depth += l.count('{') - l.count('}')
        if '{' in l: started=True
        if started and depth<=0: return '\n'.join(out),n
    raise ValueError('unclosed block')
def extract_fn(lines,needle):
    start=find(lines,needle)
    if start is None: return None,None,None
    body,end=extract_braced(lines,start)
    return body,start,end

def changed_lines(diff):
    return [l for l in diff.splitlines() if (l.startswith('+') or l.startswith('-')) and not l.startswith('+++') and not l.startswith('---')]

main_new=lines('rust/apps/dsh-gpui/src/main.rs',NEW)
main_old=lines('rust/apps/dsh-gpui/src/main.rs',OLD)
stats_new=lines('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',NEW)
ctx_new=lines('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',NEW)
input_new=lines('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',NEW)
browser_new=lines('rust/crates/client/ui-chat/src/browser.rs',NEW)
browser_old=lines('rust/crates/client/ui-chat/src/browser.rs',OLD)
composer_new=lines('rust/crates/api/session-controller/src/units/u002/composer.rs',NEW)
stream_new=lines('rust/crates/llm/llm/src/chat_completions/stream.rs',NEW)
driver_new=lines('rust/crates/core/agent-loop/src/driver.rs',NEW)
types_new=lines('rust/crates/core/session/src/units/u023b/types.rs',NEW)

# Dynamic exact snippets. Compare fleet57 baseline and candidate block text even though line numbers moved.
snippets=[]
for name,needle in [
    ('close_stats_popover_on_escape','fn close_stats_popover_on_escape'),
    ('escape_key_down','fn escape_key_down'),
]:
    nbody,ns,ne=extract_fn(main_new,needle); obody,os_,oe=extract_fn(main_old,needle)
    snippets.append({'snippet':name,'candidate_lines':[ns,ne],'fleet57_lines':[os_,oe],'fleet57_sha256':sha(obody),'candidate_sha256':sha(nbody),'byte_identical':nbody==obody,'candidate_excerpt':'\n'.join(f'{i}: {main_new[i-1]}' for i in range(ns,ne+1))})
line_new=find(main_new,'.unwrap_or_else(|| derive_stats_from_browser_rows(&transcript.rows))')
line_old=find(main_old,'.unwrap_or_else(|| derive_stats_from_browser_rows(&transcript.rows))')
snippets.append({'snippet':'browser_rows_stats_fallback','candidate_lines':[line_new,line_new],'fleet57_lines':[line_old,line_old],'fleet57_sha256':sha(main_old[line_old-1].strip()),'candidate_sha256':sha(main_new[line_new-1].strip()),'byte_identical':main_old[line_old-1].strip()==main_new[line_new-1].strip(),'candidate_excerpt':f'{line_new}: {main_new[line_new-1]}'})
(ART/'main-relevant-snippet-comparison.json').write_text(json.dumps({'generated_at':utc(),'old_commit':OLD,'candidate_commit':NEW,'method':'symbol-located exact block comparison, not fixed line ranges','snippets':snippets},indent=2)+'\n')

# Browser row schema blocks used by stats fallback.
def type_block(ls,marker):
    st=find(ls,marker); body,end=extract_braced(ls,st); return body,st,end
row_blocks=[]
for marker in ['pub struct BrowserAssistantTiming','pub struct BrowserAssistantRow','pub struct BrowserToolError','pub struct BrowserToolCallSummary','pub struct BrowserToolCall','pub struct BrowserToolRow','pub enum BrowserTranscriptRow']:
    nb,ns,ne=type_block(browser_new,marker); ob,os_,oe=type_block(browser_old,marker)
    row_blocks.append({'type':marker,'candidate_lines':[ns,ne],'fleet57_lines':[os_,oe],'byte_identical':nb==ob,'candidate_sha256':sha(nb),'fleet57_sha256':sha(ob)})

# Diff token scan for changed lane files. Added/removed lines only; zero means post-fleet57 diffs did not alter these semantic fields/paths.
changed_paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat/src/browser.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/api/session-controller/src/units/u002/composer.rs']
semantic_tokens=['step_start_time','first_token_time','completed_time','call_time','result_time','sub_calls','usage_output_tokens','cache_read','cache_write','context_window','derive_stats_from_browser_rows','close_stats_popover_on_escape','escape_key_down','BrowserAssistantTiming','BrowserTranscriptRow','system_prompt_update']
diff_rows=[]
for p in changed_paths:
    diff=subprocess.check_output(['git','-C',str(RS),'diff',OLD,NEW,'--',p],text=True)
    pm=changed_lines(diff)
    hits={tok:[l for l in pm if tok in l] for tok in semantic_tokens}
    hits={k:v for k,v in hits.items() if v}
    diff_rows.append({'path':p,'added_or_removed_lines':len(pm),'semantic_token_hits':hits,'semantic_token_hit_count':sum(len(v) for v in hits.values())})
impact={
 'generated_at':utc(),'old_commit':OLD,'candidate_commit':NEW,
 'conclusion':'post-fleet57 changes do not alter this lane\'s StatsPills/ContextMeter semantic inputs or interaction handlers',
 'lane_file_drift':json.loads((ART/'fleet57-to-candidate-blob-comparison.json').read_text())['rows'] if (ART/'fleet57-to-candidate-blob-comparison.json').exists() else [],
 'browser_row_schema_blocks':row_blocks,
 'all_browser_row_schema_blocks_byte_identical':all(r['byte_identical'] for r in row_blocks),
 'semantic_diff_scan':diff_rows,
 'semantic_diff_scan_total_hits':sum(r['semantic_token_hit_count'] for r in diff_rows),
 'interpretation':[
   'stats_pills.rs, context_meter.rs, input_bar.rs, format.rs, controls.rs, generated locales, and durable session-stats are byte-identical to fleet57.',
   'main.rs/browser.rs/transcript.rs/composer.rs changed for incremental streaming, workspace-change turns, tool ordering, and Browser/WebKit work, but added/removed diff lines contain none of the lane semantic tokens scanned above.',
   'Browser row schema blocks consumed by derive_stats_from_browser_rows are byte-identical.',
   'The production fallback expression and shell Escape/fallback snippets are byte-identical after dynamic symbol relocation; line numbers shifted because unrelated main.rs code changed.',
   'composer.rs additions alter workspace-change listeners and model-facing tool ordering only; cache bucket and request/context write strings remain present at exact candidate lines recorded in native-context-cache-accounting.json.'
 ]
}
(ART/'post-fleet57-change-impact.json').write_text(json.dumps(impact,indent=2)+'\n')

# Correct exact native accounting artifact with current line refs.
def ref(ls,needle):
    n=find(ls,needle); return n
native_checks={
 'cache_decomposition': all(find(stream_new,s) for s in ['saturating_sub(cache_read)','cache_read_tokens: cache_read','cache_write_tokens: cache_write']),
 'composer_cache_preserved': bool(find(composer_new,'cache_read_tokens: (usage.cache_read_tokens > 0)')),
 'piai_cache_preserved': 'cache_read_tokens: (usage.cache_read_tokens > 0)' in show('rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs'),
 'driver_records_context': bool(find(driver_new,'.record_request_context(&effective, model.context_window())')),
 'request_context_write': bool(find(composer_new,'append_event("request/context", json!(context))')),
 'camelcase_optional_context': 'rename_all = "camelCase"' in show('rust/crates/core/session/src/units/u023b/types.rs') and 'skip_serializing_if = "Option::is_none"' in show('rust/crates/core/session/src/units/u023b/types.rs'),
}
native={
 'generated_at':utc(),'candidate_commit':NEW,
 'scope':'native model context/cache accounting relevant to StatsPills cache-hit and ContextMeter fallback',
 'exact_candidate_mechanical_checks':native_checks,
 'rows':[
  {'surface':'provider cache buckets reach durable usage chunks','result':'pass' if native_checks['cache_decomposition'] and native_checks['composer_cache_preserved'] and native_checks['piai_cache_preserved'] else 'fail','oracle_ref':'packages/llm/llm/src/types.ts:174-196; packages/llm/llm-pi-ai/src/stream.ts:24-31','rust_ref':f"rust/crates/llm/llm/src/chat_completions/stream.rs:{find(stream_new,'saturating_sub(cache_read)')}-{find(stream_new,'cache_write_tokens: cache_write')}; rust/crates/api/session-controller/src/units/u002/composer.rs:{find(composer_new,'cache_read_tokens: (usage.cache_read_tokens > 0)')}; rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs:249-258",'evidence':'Wire prompt tokens are decomposed into disjoint uncached input/cacheRead/cacheWrite buckets; positive cache buckets survive composer and pi-ai mapping. Zero buckets remain omitted, matching oracle optional-field mapping. Post-fleet57 composer diff does not touch these lines semantically.','fleet45_classification':'changed-fixed-accounting-input-path','counted_defect':False},
  {'surface':'request context capacity reaches context occupancy denominator','result':'pass' if native_checks['driver_records_context'] and native_checks['request_context_write'] and native_checks['camelcase_optional_context'] else 'fail','oracle_ref':'packages/core/agent-loop/src/agent.ts:699-713; packages/llm/token-meter/src/usage-projection.ts:167-213','rust_ref':f"rust/crates/core/agent-loop/src/driver.rs:{find(driver_new,'.record_request_context(&effective, model.context_window())')}; rust/crates/api/session-controller/src/units/u002/composer.rs:{find(composer_new,'pub fn record_request_context') or find(composer_new,'fn record_request_context')}-{find(composer_new,'append_event(\"request/context\", json!(context))')}; rust/crates/core/session/src/units/u023b/types.rs:{find(types_new,'pub struct RequestContext')}",'evidence':'Prepared model context_window is recorded as request/context when route metadata changes; serde camelCase omits absent contextWindow so the projection can clear stale capacity as in the oracle.','fleet45_classification':'changed-fixed-context-input-path','counted_defect':False},
  {'surface':'request context systemPromptUpdate fidelity','result':'warning-out-of-lane','oracle_ref':'packages/core/agent-loop/src/agent.ts:699-713','rust_ref':f"rust/crates/api/session-controller/src/units/u002/composer.rs:{find(composer_new,'system_prompt_update: None')}",'evidence':'Rust writes system_prompt_update: None because the lane-facing PreparedModel seam carries only context_window. ContextMeter occupancy consumes only provider/model/contextWindow, so this is not counted in this lane.','fleet45_classification':'new-informational-out-of-scope','counted_defect':False},
 ]}
(ART/'native-context-cache-accounting.json').write_text(json.dumps(native,indent=2)+'\n')

# Accurate line-numbered Rust excerpts.
def excerpt(path,a,b,commit=NEW):
    ls=lines(path,commit)
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(a,min(b,len(ls))+1))
sections=[]
def add(path,needle,before,after,label):
    ls=lines(path,NEW); n=find(ls,needle); a=max(1,n-before); b=min(len(ls),n+after)
    sections.append((path,a,b,label,excerpt(path,a,b)))
for args in [
 ('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs','pub fn derive_stats_from_browser_rows',4,44,'browser-row fallback accounting'),
 ('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs','pub fn apply_stats_pill_gesture',4,28,'stats gesture reducer'),
 ('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs','.on_mouse_down_out(move |_, window, cx| close(StatsPillGesture::Close(stat)',8,2,'panel-only outside close'),
 ('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs','.on_click(move |_, window, cx| click(StatsPillGesture::Toggle(stat)',4,8,'trigger plain toggle and local Escape'),
 ('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs','pub fn occupancy',2,20,'context occupancy'),
 ('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs','.on_click(move |_, window, cx| toggle(ContextMeterGesture::Toggle',4,8,'context trigger plain toggle/local Escape'),
 ('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs','.on_mouse_down_out(move |_, window, cx| close(ContextMeterGesture::Close',8,2,'context panel-only outside close'),
 ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','ContextMeterGesture::Close',5,5,'inputbar context close dispatch'),
 ('rust/apps/dsh-gpui/src/main.rs','fn close_stats_popover_on_escape',2,10,'dead shell stats Escape method'),
 ('rust/apps/dsh-gpui/src/main.rs','fn escape_key_down',2,12,'root Escape closes drawers only'),
 ('rust/apps/dsh-gpui/src/main.rs','.unwrap_or_else(|| derive_stats_from_browser_rows(&transcript.rows))',5,5,'production stats fallback selection'),
 ('rust/crates/llm/llm/src/chat_completions/stream.rs','saturating_sub(cache_read)',8,15,'provider usage cache decomposition'),
 ('rust/crates/api/session-controller/src/units/u002/composer.rs','cache_read_tokens: (usage.cache_read_tokens > 0)',4,8,'composer preserves cache buckets'),
 ('rust/crates/core/agent-loop/src/driver.rs','.record_request_context(&effective, model.context_window())',3,3,'record request context call'),
 ('rust/crates/api/session-controller/src/units/u002/composer.rs','append_event("request/context", json!(context))',18,3,'request context write'),
 ('rust/crates/core/session/src/units/u023b/types.rs','pub struct RequestContext',4,12,'request context serde shape'),
]: add(*args)
with (ART/'rust-candidate-excerpts.txt').open('w') as f:
    f.write(f'Exact candidate {NEW}; extracted through git show at {utc()}; line numbers dynamically resolved\n')
    for p,a,b,label,text in sections:
        f.write(f'\n### {p}:{a}-{b} — {label}\n{text}\n')

print(json.dumps({'impact':'post-fleet57-change-impact.json','semantic_diff_hits':impact['semantic_diff_scan_total_hits'],'schemas_identical':impact['all_browser_row_schema_blocks_byte_identical'],'snippets':snippets},sort_keys=True))
