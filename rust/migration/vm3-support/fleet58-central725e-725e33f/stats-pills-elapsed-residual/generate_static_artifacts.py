#!/usr/bin/env python3
"""Generate exact-candidate static evidence for fleet58 stats-pills lane.
Reads Rust only through git show at exact commits; writes only lane artifacts.
"""
import json, hashlib, subprocess, re
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
RS=Path('/Users/devin/repos/deepseek-harness-gpui')
TS=Path('/Users/devin/repos/deepseek-harness')
NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
F45='94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def show(path,commit=NEW):
    return subprocess.check_output(['git','-C',str(RS),'show',f'{commit}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(path,commit=NEW): return show(path,commit).splitlines()
def excerpt_lines(path,start,end,commit=NEW):
    ls=lines(path,commit)
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))
def find_line(text,needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None

lane_paths=[
'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',
'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
'rust/apps/dsh-gpui/src/main.rs',
'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
'rust/crates/client/ui-core/src/chat/format.rs',
'rust/crates/client/ui-core/src/locale/generated.rs',
'rust/crates/session/session-stats/src/units/u028c/mod.rs',
'rust/crates/client/ui-chat/src/browser.rs',
'rust/crates/client/ui-chat/src/leptos.rs',
'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
'rust/crates/client/ui-chat/src/lib.rs',
'rust/crates/client/ui-conversation/src/lib.rs',
'rust/crates/session/session-stats/src/lib.rs',
'rust/crates/llm/llm/src/chat_completions/stream.rs',
'rust/crates/api/session-controller/src/units/u002/composer.rs',
'rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs',
'rust/crates/core/agent-loop/src/driver.rs',
'rust/crates/core/session/src/units/u023b/types.rs',
]
blob_rows=[]
for p in lane_paths:
    def tryshow(c):
        try: return show(p,c)
        except subprocess.CalledProcessError: return None
    old=tryshow(OLD); new=tryshow(NEW)
    blob_rows.append({'path':p,'fleet57_central4265_sha256':None if old is None else sha(old),'candidate725e_sha256':None if new is None else sha(new),'byte_identical':old==new,'fleet57_bytes':None if old is None else len(old.encode()),'candidate_bytes':None if new is None else len(new.encode())})
(ART/'fleet57-to-candidate-blob-comparison.json').write_text(json.dumps({'generated_at':utc(),'old_commit':OLD,'candidate_commit':NEW,'rows':blob_rows,'all_lane_relevant_files_byte_identical':all(r['byte_identical'] for r in blob_rows)},indent=2)+'\n')

stats=show('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs')
ctx=show('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs')
inputbar=show('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
main=show('rust/apps/dsh-gpui/src/main.rs')
controls=show('rust/crates/client/ui-chat/src/units/u116b/controls.rs')
scan={
 'generated_at':utc(),'candidate_commit':NEW,
 'symbols':{},
 'close_stats_popover_on_escape_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'close_stats_popover_on_escape' in l],
 'escape_key_down_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'escape_key_down' in l],
 'derive_stats_from_browser_rows_main_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'derive_stats_from_browser_rows(&transcript.rows)' in l],
}
for sym in ['ToggleAt','CloseOutside','suppressed_toggle','click_mouse_down_position','begin_pointer_sequence']:
    scan['symbols'][sym]={
      'stats_pills_lines':[i+1 for i,l in enumerate(stats.splitlines()) if sym in l],
      'context_meter_lines':[i+1 for i,l in enumerate(ctx.splitlines()) if sym in l],
      'controls_lines':[i+1 for i,l in enumerate(controls.splitlines()) if sym in l],
      'main_lines':[i+1 for i,l in enumerate(main.splitlines()) if sym in l],
    }
scan['conclusion']='No same-position suppression reducer exists; close_stats_popover_on_escape has only its definition line and no call site.'
(ART/'static-symbol-scan.json').write_text(json.dumps(scan,indent=2)+'\n')

# Main snippets: exact line ranges established by symbol search in candidate. Since main blob is byte-identical,
# corresponding fleet57 snippets are byte-identical; retain content hashes and ranges.
snippet_specs={
 'close_stats_popover_on_escape':(7638,7645),
 'escape_key_down':(9564,9574),
 'browser_rows_stats_fallback':(18841,18844),
}
snips=[]
for name,(a,b) in snippet_specs.items():
    def extract(c):
        ls=lines('rust/apps/dsh-gpui/src/main.rs',c)
        return '\n'.join(ls[a-1:b])
    oldsn=extract(OLD); newsn=extract(NEW)
    snips.append({'snippet':name,'lines':[a,b],'fleet57_sha256':sha(oldsn),'candidate_sha256':sha(newsn),'byte_identical':oldsn==newsn,'candidate_excerpt':excerpt_lines('rust/apps/dsh-gpui/src/main.rs',a,b,NEW)})
(ART/'main-relevant-snippet-comparison.json').write_text(json.dumps({'generated_at':utc(),'old_commit':OLD,'candidate_commit':NEW,'snippets':snips},indent=2)+'\n')

# Overall diff evidence: candidate does differ from fleet57 globally, even though lane files do not.
diffstat=subprocess.check_output(['git','-C',str(RS),'diff','--stat',OLD,NEW],text=True)
(ART/'fleet57-to-candidate-overall-diffstat.txt').write_text(diffstat)
lane_diff=subprocess.check_output(['git','-C',str(RS),'diff',OLD,NEW,'--']+lane_paths,text=True)
(ART/'fleet57-to-candidate-lane-files.diff').write_text(lane_diff if lane_diff else '# no diff: all listed lane-relevant blobs are byte-identical\n')
try:
    regression=subprocess.check_output(['git','-C',str(RS),'diff',F45,NEW,'--','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs'],text=True)
except subprocess.CalledProcessError as e:
    regression=e.output or str(e)
(ART/'fleet45-to-candidate-regression-diff.txt').write_text(regression[:250000])

# Exact excerpts.
rust_sections=[
('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',70,84,'usage output token conversion'),
('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',193,239,'browser-row fallback accounting'),
('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',554,590,'stats gesture reducer'),
('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',695,705,'panel-only outside close'),
('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',780,791,'trigger plain toggle and local Escape'),
('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',27,43,'context occupancy'),
('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',315,329,'context trigger plain toggle/local Escape'),
('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',470,480,'context panel-only outside close'),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',1194,1203,'inputbar context close dispatch'),
('rust/apps/dsh-gpui/src/main.rs',7638,7645,'dead shell stats Escape method'),
('rust/apps/dsh-gpui/src/main.rs',9564,9574,'root Escape closes drawers only'),
('rust/apps/dsh-gpui/src/main.rs',18841,18848,'production stats fallback selection'),
('rust/crates/llm/llm/src/chat_completions/stream.rs',76,101,'provider usage cache decomposition'),
('rust/crates/api/session-controller/src/units/u002/composer.rs',2023,2034,'composer preserves cache buckets'),
('rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs',249,258,'pi-ai preserves cache buckets'),
('rust/crates/core/agent-loop/src/driver.rs',347,350,'record request context call'),
('rust/crates/api/session-controller/src/units/u002/composer.rs',1404,1422,'request context write'),
('rust/crates/core/session/src/units/u023b/types.rs',415,421,'request context serde shape'),
]
with (ART/'rust-candidate-excerpts.txt').open('w') as f:
    f.write(f'Exact candidate {NEW}; extracted through git show at {utc()}\n')
    for p,a,b,label in rust_sections:
        f.write(f'\n### {p}:{a}-{b} — {label}\n{excerpt_lines(p,a,b,NEW)}\n')

def ts_excerpt(path,start,end):
    ls=(TS/path).read_text().splitlines()
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))
oracle_sections=[
(Path('packages/client/ui-chat/src/client/contract/turn-metrics.ts'),30,44,'assistant timing decode requires firstTokenTime only'),
(Path('packages/client/ui-chat/src/client/chat/StatsPills.tsx'),55,84,'legacy window fold direct tool-result only'),
(Path('packages/client/ui-chat/src/client/chat/StatsPills.tsx'),201,218,'dialog trigger inside root toggles open state'),
(Path('packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts'),16,33,'outside pointer excludes trigger root'),
(Path('packages/client/ui-chat/src/client/chat/stat-dialog.ts'),28,51,'document-level Escape close'),
(Path('packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx'),60,80,'context root dismissal and document Escape'),
(Path('packages/client/ui-conversation/tests/context-meter.client.spec.tsx'),60,70,'oracle own-trigger toggle test'),
(Path('packages/client/ui-conversation/src/client/context-occupancy.ts'),15,25,'context occupancy algorithm'),
(Path('packages/client/ui-chat/src/client/chat/token-format.ts'),1,105,'token/cache formatting algorithms'),
(Path('packages/llm/llm/src/types.ts'),174,196,'disjoint token usage contract'),
(Path('packages/llm/llm-pi-ai/src/stream.ts'),20,31,'oracle pi-ai cache field mapping'),
(Path('packages/core/agent-loop/src/agent.ts'),699,713,'oracle request context write'),
(Path('packages/llm/token-meter/src/usage-projection.ts'),175,183,'oracle contextWindow projection update'),
]
with (ART/'oracle-excerpts.txt').open('w') as f:
    f.write(f'TypeScript oracle checkout {subprocess.check_output(["git","-C",str(TS),"rev-parse","HEAD"],text=True).strip()} at {utc()}\n')
    for p,a,b,label in oracle_sections:
        f.write(f'\n### {p}:{a}-{b} — {label}\n{ts_excerpt(p,a,b)}\n')

# Native accounting artifact regenerated against exact candidate. The files are byte-identical to fleet57;
# the line contents below are mechanically checked, not copied as conclusions.
checks={
 'cache_decomposition': all(s in show('rust/crates/llm/llm/src/chat_completions/stream.rs') for s in ['saturating_sub(cache_read)','cache_read_tokens: cache_read','cache_write_tokens: cache_write']),
 'composer_cache_preserved': 'cache_read_tokens: (usage.cache_read_tokens > 0)' in show('rust/crates/api/session-controller/src/units/u002/composer.rs'),
 'piai_cache_preserved': 'cache_read_tokens: (usage.cache_read_tokens > 0)' in show('rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs'),
 'driver_records_context': '.record_request_context(&effective, model.context_window())' in show('rust/crates/core/agent-loop/src/driver.rs'),
 'request_context_write': 'append_event("request/context", json!(context))' in show('rust/crates/api/session-controller/src/units/u002/composer.rs'),
 'camelcase_optional_context': 'rename_all = "camelCase"' in show('rust/crates/core/session/src/units/u023b/types.rs') and 'skip_serializing_if = "Option::is_none"' in show('rust/crates/core/session/src/units/u023b/types.rs'),
}
native={
 'generated_at':utc(),'candidate_commit':NEW,
 'scope':'native model context/cache accounting relevant to StatsPills cache-hit and ContextMeter fallback',
 'exact_candidate_mechanical_checks':checks,
 'rows':[
  {'surface':'provider cache buckets reach durable usage chunks','result':'pass' if checks['cache_decomposition'] and checks['composer_cache_preserved'] and checks['piai_cache_preserved'] else 'fail','oracle_ref':'packages/llm/llm/src/types.ts:174-196; packages/llm/llm-pi-ai/src/stream.ts:24-31','rust_ref':'rust/crates/llm/llm/src/chat_completions/stream.rs:76-100; rust/crates/api/session-controller/src/units/u002/composer.rs:2023-2034; rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs:249-258','evidence':'Wire prompt tokens are decomposed into disjoint uncached input/cacheRead/cacheWrite buckets; positive cache buckets survive composer and pi-ai mapping. Zero buckets remain omitted, matching oracle optional-field mapping.','fleet45_classification':'changed-fixed-accounting-input-path','counted_defect':False},
  {'surface':'request context capacity reaches context occupancy denominator','result':'pass' if checks['driver_records_context'] and checks['request_context_write'] and checks['camelcase_optional_context'] else 'fail','oracle_ref':'packages/core/agent-loop/src/agent.ts:699-713; packages/llm/token-meter/src/usage-projection.ts:167-213','rust_ref':'rust/crates/core/agent-loop/src/driver.rs:347-350; rust/crates/api/session-controller/src/units/u002/composer.rs:1404-1422; rust/crates/core/session/src/units/u023b/types.rs:415-420','evidence':'Prepared model context_window is recorded as request/context when route metadata changes; serde camelCase omits absent contextWindow so the projection can clear stale capacity as in the oracle.','fleet45_classification':'changed-fixed-context-input-path','counted_defect':False},
  {'surface':'request context systemPromptUpdate fidelity','result':'warning-out-of-lane','oracle_ref':'packages/core/agent-loop/src/agent.ts:699-713','rust_ref':'rust/crates/api/session-controller/src/units/u002/composer.rs:1409-1414','evidence':'Rust writes system_prompt_update: None because the lane-facing PreparedModel seam carries only context_window. ContextMeter occupancy consumes only provider/model/contextWindow, so this is not counted in this lane.','fleet45_classification':'new-informational-out-of-scope','counted_defect':False},
 ]}
(ART/'native-context-cache-accounting.json').write_text(json.dumps(native,indent=2)+'\n')

# Matrix and defects derived from freshly generated mechanical compare + native rows.
mech=json.loads((ART/'mechanical_compare.json').read_text())
rows=[]
for c in mech['checks']:
    rows.append({'surface':c['name'],'result':c['status'],'counted_defect':bool(c.get('counted_defect')),'fleet45_classification':c.get('fleet45_classification'),'oracle_ref':c.get('oracle_ref'),'rust_ref':c.get('rust_ref'),'notes':c.get('notes'),'oracle':c.get('oracle'),'rust':c.get('rust')})
proj=json.loads((ART/'projection_compare.json').read_text())
rows.append({'surface':'backend durable sessionStats projection normal rows','result':'pass' if proj.get('normal_projection_rows_equal') else 'fail','counted_defect':False,'fleet45_classification':'unchanged-pass','oracle_ref':proj.get('oracle_ref'),'rust_ref':proj.get('rust_ref'),'notes':'Executable oracle projection rows equal Rust fold transcription for basic, message-only/no-usage, and tool/cancellation scenarios; fractional outputTokens remains a separate non-counted warning.','oracle':proj.get('rows'),'rust':'Rust transcription rows embedded in oracle field pairs; see projection_compare.json'})
for nr in native['rows']:
    if nr['result'].startswith('warning'):
        continue  # informational out-of-lane row remains in native-context-cache-accounting.json, not the lane matrix
    rows.append({'surface':nr['surface'],'result':nr['result'],'counted_defect':False,'fleet45_classification':nr['fleet45_classification'],'oracle_ref':nr['oracle_ref'],'rust_ref':nr['rust_ref'],'notes':nr['evidence'],'oracle':'see oracle excerpts','rust':'exact candidate mechanical checks: '+json.dumps(checks,sort_keys=True)})
summary={'pass':sum(1 for r in rows if str(r['result']).startswith('pass')),'fail':sum(1 for r in rows if r['result']=='fail'),'warning':sum(1 for r in rows if str(r['result']).startswith('warning')),'counted_defects':sum(1 for r in rows if r['counted_defect'])}
matrix={'lane':'stats-pills-elapsed-residual','candidate_commit':NEW,'generated_at':utc(),'summary':summary,'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')

def defect(id,classification,surface,oracle_ref,rust_ref,steps,expected,actual,mechanical_expected=None,mechanical_actual=None,structural=None):
    d={'id':id,'status':'fail','fleet45_classification':classification,'surface':surface,'oracle_ref':oracle_ref,'rust_ref':rust_ref,'reproduction_steps':steps,'expected':expected,'actual':actual}
    if mechanical_expected is not None: d['mechanical_expected']=mechanical_expected
    if mechanical_actual is not None: d['mechanical_actual']=mechanical_actual
    if structural is not None: d['structural_evidence']=structural
    return d
mc={c['name']:c for c in mech['checks']}
defects=[
 defect('defect.fallback-decode-missing-start','residual','windowed stats fallback decode accounting when stepStartTime is absent','packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219; rust/apps/dsh-gpui/src/main.rs:18844',['Ensure durable sessionStats projection is absent so the composer falls back at rust/apps/dsh-gpui/src/main.rs:18844.','Use a settled assistant browser row with stepStartTime=null, firstTokenTime=1800, completedTime=4800, outputTokens=60.','Observe activity decode speed / statistics accounting.'],'Oracle assistantStepReading computes decodeMs=3000 and outputTokens=60 from firstTokenTime alone (executable oracle probe).','Candidate nests decode accumulation inside the stepStartTime+firstTokenTime tuple, so decodeMs=0 and decodeTokens=0.',mc['window fallback decode with missing step start']['oracle'],mc['window fallback decode with missing step start']['rust']),
 defect('defect.fallback-recursive-tool-time','residual','windowed stats fallback recursive nested tool time','packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:202; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:232',['Ensure durable sessionStats projection is absent.','Use one root browser tool row with callTime=4000/resultTime=7000 and a nested subcall with callTime=5000/resultTime=5500.','Observe tool time in the activity statistics popover.'],'Oracle counts only direct compatibility tool-result nodes: 3000 ms.','Candidate recursively adds nested subcalls through tool_wall_ms: 3500 ms.',mc['window fallback recursive nested tool time']['oracle'],mc['window fallback recursive nested tool time']['rust']),
 defect('defect.stats-popover-trigger-toggle','new-regression-after-fleet45-fix','StatsPills popover dismissal by its own trigger','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:564; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:703; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:786',['Open the activity or usage statistics popover by pressing its pill.','Press the same pill again without moving the pointer.'],'Oracle treats the trigger as inside the root and toggles the popover closed.','Candidate combines panel-only outside Close plus plain trigger Toggle. The outside pointerdown closes the popover, then the click toggles it open again; the fleet45 same-position suppression reducer is absent.',structural='Exact candidate scan has no ToggleAt/CloseOutside/suppressed_toggle/click_mouse_down_position/begin_pointer_sequence symbols; stats_pills.rs:703 puts on_mouse_down_out only on the panel while stats_pills.rs:786 uses plain Toggle.'),
 defect('defect.context-popover-trigger-toggle','residual','ContextMeter popover dismissal by its own trigger','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67','rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324; rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:479',['Open the ContextMeter popover by pressing the context trigger.','Press the same context trigger again.'],'Oracle treats the trigger as inside the root, so the second trigger activation toggles the popover closed; this is explicitly tested.','Candidate uses plain Toggle on the trigger and panel-only on_mouse_down_out Close. The capture-phase outside close is followed by the trigger click toggle, reopening the popover.',structural='ContextMeter exact candidate lines 324 and 479 still use plain Toggle plus panel-only on_mouse_down_out Close; no suppression reducer exists.'),
 defect('defect.stats-popover-escape-scope','new-regression-after-fleet45-fix','StatsPills popover Escape dismissal scope','packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51','rust/apps/dsh-gpui/src/main.rs:7638; rust/apps/dsh-gpui/src/main.rs:9564; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:788',['Open an interactive StatsPills dialog.','Move keyboard focus away from the pill without causing outside pointer dismissal (for example Tab).','Press Escape.'],'Oracle document-level keydown listener closes the dialog regardless of focus while open.','Candidate close_stats_popover_on_escape is a dead, unreferenced method. Root Escape handling only closes drawer surfaces, so once focus leaves the pill there is no document-level StatsPills close path.',structural={'close_stats_popover_on_escape_reference_lines':scan['close_stats_popover_on_escape_lines'],'trigger_local_escape_line':find_line(stats,'event.keystroke.key == "escape"'),'root_escape_line':find_line(main,'fn escape_key_down')}),
 defect('defect.context-popover-escape-scope','residual','ContextMeter popover Escape dismissal scope','packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80','rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:326; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1199',['Open the ContextMeter popover.','Move keyboard focus away from the context trigger without pointer dismissal.','Press Escape.'],'Oracle document-level keydown listener closes the popover regardless of focus while open.','Candidate Escape handler remains trigger-local; InputBar has no global close path, and the dead shell stats Escape method neither handles context_meter nor is invoked.',structural='ContextMeter Escape handler remains trigger-local; InputBar dispatch has no global Escape path and shell close_stats_popover_on_escape neither closes context_meter nor is invoked.'),
]
(ART/'defects.json').write_text(json.dumps({'generated_at':utc(),'candidate_commit':NEW,'defect_count':len(defects),'defects':defects},indent=2,ensure_ascii=False)+'\n')

artifact_validation={'generated_at':utc(),'json_files':[],'invalid_json':[]}
for p in sorted(ART.glob('*.json'))+sorted((ART/'logs').glob('*.json')):
    try:
        json.loads(p.read_text()); artifact_validation['json_files'].append(str(p.relative_to(ART)))
    except Exception as e:
        artifact_validation['invalid_json'].append({'file':str(p.relative_to(ART)),'error':str(e)})
artifact_validation['temp_runtime_exists']=Path('/tmp/dsh58-stats-pills-runtime').exists()
artifact_validation['runtime_lock_exists']=Path('/tmp/dsh58-runtime-lock').exists()
(ART/'artifact-validation.json').write_text(json.dumps(artifact_validation,indent=2)+'\n')
print(json.dumps({'summary':summary,'defects':len(defects),'all_lane_files_identical':all(r['byte_identical'] for r in blob_rows)}))
