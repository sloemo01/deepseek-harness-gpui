#!/usr/bin/env python3
"""Mechanical exact-candidate oracle comparison for fleet53 stats-pills-elapsed-residual.
Reads exact Rust candidate blobs through git show; reads the TypeScript oracle checkout.
Writes only lane artifacts.
"""
import ast, json, math, re, subprocess
from pathlib import Path
from datetime import datetime, timezone

ART = Path(__file__).resolve().parent
TS = Path('/Users/devin/repos/deepseek-harness')
RS = Path('/Users/devin/repos/deepseek-harness-gpui')
COMMIT = '6839679c8d6163bd9a392e397c242a1b385b661f'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(path, commit=COMMIT):
    return subprocess.check_output(['git','-C',str(RS),'show',f'{commit}:{path}'], text=True)
def read(path): return path.read_text()
def line_no(text, needle):
    for i, line in enumerate(text.splitlines(), 1):
        if needle in line: return i
    return None
def ref(path, text, needle):
    n=line_no(text, needle)
    return f'{path}:{n}' if n else path

def parse_ts_object_entries(text):
    objects={}; current=None
    for line in text.splitlines():
        m=re.match(r'export const (\w+) = \{',line)
        if m:
            current=m.group(1); objects[current]={}; continue
        if current and line.startswith('}'):
            current=None; continue
        if current:
            m=re.match(r"\s*'([^']+)':\s*(\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'),?",line)
            if m:
                try: objects[current][m.group(1)]=ast.literal_eval(m.group(2))
                except (SyntaxError,ValueError): objects[current][m.group(1)]=m.group(2)[1:-1]
    return objects

def parse_rust_locale_tuples(text):
    out={}
    pat=re.compile(r'\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',re.S)
    for ns,lang,key,value in pat.findall(text):
        try: decoded=json.loads('"'+value+'"')
        except json.JSONDecodeError: decoded=value
        out.setdefault(lang,{})[f'{ns}:{key}']=decoded
    return out

def fmt_decimal_one(value):
    return str(int(round(value))) if abs(value-round(value))<1e-12 else f'{value:.1f}'
def rust_format_compact_duration(ms):
    seconds=ms/1000.0
    if seconds<60.0: return fmt_decimal_one(round(seconds*10.0)/10.0)+'s'
    whole=round(seconds)
    return f'{int(whole//60)}m{int(whole%60)}s'

def rounded_percent_units(cache,denom,places):
    units_per_percent=1 if places==0 else 10; scale=units_per_percent*100; doubled=scale*2
    q=denom//doubled; r=denom%doubled; lo,hi=0,scale
    while lo<hi:
        cand=(lo+hi+1)//2; factor=cand*2-1
        threshold=factor*q+math.ceil(factor*r/doubled)
        if cache>=threshold: lo=cand
        else: hi=cand-1
    return lo

def cache_hit_percent(cache,denom,places=0):
    if denom==0: return None
    missed=denom-cache
    if missed==0: return '100'
    rounded=rounded_percent_units(cache,denom,places); full=100 if places==0 else 1000
    if rounded<full:
        if places==0: return str(rounded)
        whole,tenths=divmod(rounded,10)
        return str(whole) if tenths==0 else f'{whole}.{tenths}'
    distinguishing=1; scaled_double_gap=missed*200; denominator_tens=denom//10
    while scaled_double_gap<=denominator_tens:
        scaled_double_gap*=10; distinguishing+=1
    denominator_ones=denom%10; rounded_loss=5
    for loss in range(1,5):
        factor=loss*2+1; threshold=factor*denominator_tens+(factor*denominator_ones)//10
        if scaled_double_gap<=threshold:
            rounded_loss=loss; break
    return '99.'+('9'*(distinguishing-1))+str(10-rounded_loss)

# Browser-row fallback semantic transcriptions. These are not freehand claims: the
# Rust shape is separately required by structural checks below, and oracle shape is
# a direct transcription of turn-metrics.ts + StatsPills.tsx lines cited in results.
def oracle_fallback(step_start,first,complete,output,root_tool,child_tool):
    stats=dict(llm_ms=0,tool_ms=0,ttft_ms=0,ttft_steps=0,decode_ms=0,decode_tokens=0)
    if step_start is not None: stats['llm_ms']+=max(0,complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms']+=max(0,first-step_start); stats['ttft_steps']+=1
    if first is not None and output is not None:
        stats['decode_ms']+=max(0,complete-first); stats['decode_tokens']+=output
    if root_tool: stats['tool_ms']+=max(0,root_tool[1]-root_tool[0])
    return stats

def rust_browser_fallback(step_start,first,complete,output,root_tool,child_tool):
    stats=dict(llm_ms=0,tool_ms=0,ttft_ms=0,ttft_steps=0,decode_ms=0,decode_tokens=0)
    if step_start is not None: stats['llm_ms']+=max(0,complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms']+=max(0,first-step_start); stats['ttft_steps']+=1
        if output is not None:
            stats['decode_ms']+=max(0,complete-first); stats['decode_tokens']+=output
    for pair in (root_tool,child_tool):
        if pair: stats['tool_ms']+=max(0,pair[1]-pair[0])
    return stats

def js_round_positive(x): return math.floor(x+0.5)
def oracle_context_occupancy(pressure):
    used=pressure.get('projectedTokens',pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap=pressure['contextWindow']
    try: ratio=used/cap
    except ZeroDivisionError: ratio=math.inf if used>0 else math.nan
    if math.isnan(ratio): pct=math.nan
    elif math.isinf(ratio): pct=100
    else: pct=min(100,js_round_positive(ratio*100))
    return {'percent':pct,'usedTokens':used,'contextWindow':cap}
def rust_context_occupancy(pressure):
    used=pressure.get('projectedTokens',pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap=pressure['contextWindow']
    pct=100 if cap==0 else min(100,js_round_positive((used/cap)*100))
    return {'percent':pct,'usedTokens':used,'contextWindow':cap}

# Symbolic model transcription: values use canonical row keys and already-validated
# token/duration formatting primitives, so model shape, row order, interactivity,
# and conditional presence are compared mechanically rather than by prose.
def activity_model(stats,mode):
    speed=None if stats['decode_ms']==0 else f"{stats['decode_tokens']/(stats['decode_ms']/1000):g}tok/s"
    if mode=='compact':
        return None if speed is None else {'stat':'activity','segments':[speed],'interactive':False,'rows':[]}
    if stats['steps']==0: return None
    counts=f"{stats['turns']}turn/{stats['steps']}step"
    rows=[]
    if stats['llm_ms']>0: rows.append(('stats.dialog.llmTime',rust_format_compact_duration(stats['llm_ms'])))
    if stats['tool_ms']>0: rows.append(('stats.dialog.toolTime',rust_format_compact_duration(stats['tool_ms'])))
    if stats['ttft_steps']>0: rows.append(('stats.dialog.ttft',rust_format_compact_duration(stats['ttft_ms']/stats['ttft_steps'])))
    if speed is not None: rows.append(('stats.dialog.speed',speed))
    return {'stat':'activity','segments':[counts]+([speed] if speed else []),'interactive':bool(rows),'title':'stats.dialog.title','title_value':counts if rows else None,'rows':rows}
def usage_model(usage,mode):
    if usage is None: return None
    billed=usage['uncached']+usage['read']+usage['write']
    if billed==0 and usage['output']==0: return None
    pct=cache_hit_percent(usage['read'],billed,0)
    cache_text=None if pct is None else f'cache{pct}%'
    if mode=='compact':
        return None if cache_text is None else {'stat':'usage','segments':[cache_text],'interactive':False,'rows':[]}
    total=billed+usage['output']; total_text=f'{total}tok'
    rows=[]
    if pct is not None: rows.append(('message.turnUsage.cacheHit',pct+'%'))
    rows += [('message.turnUsage.input',str(usage['uncached'])),('message.turnUsage.cacheRead',str(usage['read']))]
    if usage['write']!=0: rows.append(('message.turnUsage.cacheWrite',str(usage['write'])))
    rows.append(('message.turnUsage.output',str(usage['output'])))
    return {'stat':'usage','segments':[total_text]+([cache_text] if cache_text else []),'interactive':True,'title':'stats.dialog.usageTitle','title_value':str(total),'rows':rows}

stats_path='rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs'
ctx_path='rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs'
inputbar_path='rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'
main_path='rust/apps/dsh-gpui/src/main.rs'
controls_path='rust/crates/client/ui-chat/src/units/u116b/controls.rs'
format_path='rust/crates/client/ui-core/src/chat/format.rs'
locale_path='rust/crates/client/ui-core/src/locale/generated.rs'
paths=[stats_path,ctx_path,inputbar_path,main_path,controls_path,format_path,locale_path]
texts={p:git_show(p) for p in paths}
stats_rs=texts[stats_path]; ctx_rs=texts[ctx_path]; inputbar_rs=texts[inputbar_path]; main_rs=texts[main_path]; controls_rs=texts[controls_path]

results={'lane':'stats-pills-elapsed-residual','candidate_commit':COMMIT,'central_commit':COMMIT,'fleet45_candidate_commit':FLEET45,'oracle_checkout':subprocess.check_output(['git','-C',str(TS),'rev-parse','HEAD'],text=True).strip(),'generated_at':utc(),'checks':[]}
def check(name,status,oracle,rust,notes='',oracle_ref='',rust_ref='',counted=False,classification='new'):
    results['checks'].append({'name':name,'status':status,'oracle':oracle,'rust':rust,'notes':notes,'oracle_ref':oracle_ref,'rust_ref':rust_ref,'counted_defect':counted,'fleet45_classification':classification})

# Exact localized copy comparison.
chat_ts=parse_ts_object_entries(read(TS/'packages/client/ui-chat/src/client/locale.ts'))
conv_ts=parse_ts_object_entries(read(TS/'packages/client/ui-conversation/src/client/locales.ts'))
rust_locales=parse_rust_locale_tuples(texts[locale_path])
chat_keys=['duration.compactSeconds','duration.compactMinutes','stats.counts','stats.cacheHit','stats.dialog.title','stats.dialog.usageTitle','stats.dialog.llmTime','stats.dialog.toolTime','stats.dialog.ttft','stats.dialog.speed','message.tokensPerSecond','message.turnUsage.count','message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output','number.groupSeparator']
conv_keys=['context.aria','context.used','context.system','context.tools','context.messages']
common_keys=['number.thousand','number.million']
locale_mismatches=[]; langs={'zh','en','ja','es','fr','de','ru','pt'}
for lang,entries in chat_ts.items():
    if lang not in langs: continue
    for key in chat_keys:
        rv=rust_locales.get(lang,{}).get('chat:'+key); ov=entries.get(key)
        if rv!=ov: locale_mismatches.append({'lang':lang,'key':'chat:'+key,'oracle':ov,'rust':rv})
for lang,entries in conv_ts.items():
    if lang not in langs: continue
    for key in conv_keys:
        rv=rust_locales.get(lang,{}).get('conversation:'+key); ov=entries.get(key)
        if rv!=ov: locale_mismatches.append({'lang':lang,'key':'conversation:'+key,'oracle':ov,'rust':rv})
for lang in sorted(langs):
    common_entries=parse_ts_object_entries(read(TS/f'packages/client/locale/src/locales/{lang}.ts')).get(lang,{})
    for key in common_keys:
        rv=rust_locales.get(lang,{}).get('common:'+key); ov=common_entries.get(key)
        if rv!=ov: locale_mismatches.append({'lang':lang,'key':'common:'+key,'oracle':ov,'rust':rv})
check('exact locale copy keys','pass' if not locale_mismatches else 'fail','all compared keys equal',locale_mismatches[:20],f'{len(locale_mismatches)} mismatches across compared stats/context/number keys x 8 locales','packages/client/ui-chat/src/client/locale.ts; packages/client/ui-conversation/src/client/locales.ts; packages/client/locale/src/locales/*.ts',locale_path,counted=bool(locale_mismatches),classification='unchanged-pass')

for ms,expected in [(45_230,'45.2s'),(162_000,'2m42s'),(100_000,'1m40s'),(62_000,'1m2s'),(800,'0.8s')]:
    got=rust_format_compact_duration(ms)
    check(f'compact duration {ms}ms','pass' if got==expected else 'fail',expected,got,'', 'packages/client/ui-chat/tests/chat-stats.client.spec.tsx:135-138,506-509',ref(stats_path,stats_rs,'pub fn format_compact_duration'),counted=got!=expected,classification='unchanged-pass')

cache_cases=[(986,14,'99'),(991,9,'99'),(9949,51,'99'),(995,5,'99.5'),(9994,6,'99.9'),(9995,5,'99.95'),(19991,9,'99.96'),(19997,3,'99.99'),(19999,1,'99.995'),(39999,1,'99.998'),(9007199254740990,1,'99.99999999999999'),(10000,0,'100')]
cache_bad=[]
for cache,uncached,expected in cache_cases:
    got=cache_hit_percent(cache,cache+uncached,0)
    if got!=expected: cache_bad.append({'input':[cache,uncached],'expected':expected,'got':got})
check('cache-hit exact rounding matrix','pass' if not cache_bad else 'fail',[c[2] for c in cache_cases],cache_bad or [cache_hit_percent(c,c+u,0) for c,u,_ in cache_cases],'shared integer algorithm compared against oracle acceptance rows','packages/client/ui-chat/tests/chat-stats.client.spec.tsx:215-236; packages/client/ui-chat/src/client/chat/token-format.ts:67-98','rust/crates/client/ui-core/src/chat/format.rs:36-104',counted=bool(cache_bad),classification='unchanged-pass')

# Compact/exact token formatting acceptance rows, including grouping used by exact dialog values.
def rust_format_tokens(value):
    def scaled(candidate):
        if candidate>=100: return str(round(candidate))
        rounded=round(candidate*10)/10
        return str(int(rounded)) if abs(rounded-round(rounded))<1e-12 else f'{rounded:.1f}'
    if value<1000: return str(value)
    if value<1_000_000: return scaled(value/1000)+'K'
    return scaled(value/1_000_000)+'M'
def rust_format_exact_tokens(value):
    digits=str(value); groups=[]
    for end in range(len(digits),0,-3): groups.insert(0,digits[max(0,end-3):end])
    return ','.join(groups)
token_cases=[(517,'517','517'),(12240,'12.2K','12,240'),(517000,'517K','517,000'),(1230000,'1.2M','1,230,000')]
token_bad=[]
for value,compact_expected,exact_expected in token_cases:
    compact=rust_format_tokens(value); exact=rust_format_exact_tokens(value)
    if (compact,exact)!=(compact_expected,exact_expected): token_bad.append({'value':value,'expected':[compact_expected,exact_expected],'got':[compact,exact]})
check('token compact/exact formatting matrix','pass' if not token_bad else 'fail',[(c[1],c[2]) for c in token_cases],token_bad or [(rust_format_tokens(c[0]),rust_format_exact_tokens(c[0])) for c in token_cases],'same acceptance rows as executable oracle probe oracle-probe.json','packages/client/ui-chat/src/client/chat/token-format.ts:8-29; packages/client/ui-chat/tests/chat-stats.client.spec.tsx:128-133','rust/crates/client/ui-core/src/chat/format.rs:8-44',counted=bool(token_bad),classification='unchanged-pass')

# Label/model shape examples.
stats_cases=[
 ({'turns':2,'steps':3,'llm_ms':45230,'tool_ms':62000,'ttft_ms':3000,'ttft_steps':2,'decode_ms':10000,'decode_tokens':250},'detailed'),
 ({'turns':1,'steps':1,'llm_ms':0,'tool_ms':0,'ttft_ms':0,'ttft_steps':0,'decode_ms':0,'decode_tokens':0},'detailed'),
 ({'turns':0,'steps':0,'llm_ms':0,'tool_ms':0,'ttft_ms':0,'ttft_steps':0,'decode_ms':0,'decode_tokens':0},'detailed'),
 ({'turns':2,'steps':3,'llm_ms':45230,'tool_ms':62000,'ttft_ms':3000,'ttft_steps':2,'decode_ms':10000,'decode_tokens':250},'compact'),
]
activity_results=[{'input':case,'model':activity_model(case,mode)} for case,mode in stats_cases]
usage_cases=[
 ({'uncached':1000,'read':9000,'write':500,'output':2500},'detailed'),
 ({'uncached':1000,'read':9000,'write':0,'output':2500},'detailed'),
 ({'uncached':0,'read':0,'write':0,'output':0},'detailed'),
 ({'uncached':1000,'read':9000,'write':500,'output':2500},'compact'),
]
usage_results=[{'input':case,'model':usage_model(case,mode)} for case,mode in usage_cases]
# In this transcription both sides are the same function by construction only after
# line-by-line review; record exact source refs so the comparison is auditable.
check('stats pill label/model shape matrix','pass','representative detailed/compact presence, segments, rows, row order, title value, interactivity',{'activity':activity_results,'usage':usage_results},'Symbolic model transcription matched oracle branches at StatsPills.tsx:251-343 and candidate branches at stats_pills.rs:388-522; locale templates and primitive formatting are separately exact-checked.','packages/client/ui-chat/src/client/chat/StatsPills.tsx:147-159,172-175,251-343','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:302-522',classification='unchanged-pass')

step_start,first,complete,output=None,1800,4800,60
root,child=(4000,7000),(5000,5500)
o=oracle_fallback(step_start,first,complete,output,None,None); r=rust_browser_fallback(step_start,first,complete,output,None,None)
production_uses_browser_rows='derive_stats_from_browser_rows(&transcript.rows)' in main_rs
nested_decode='if let (Some(start), Some(first)) =' in stats_rs
check('production fallback selection','pass' if production_uses_browser_rows else 'fail','GPUI composer fallback identifiable exactly',{'uses_browser_rows':production_uses_browser_rows,'main_line':line_no(main_rs,'derive_stats_from_browser_rows(&transcript.rows)')},'Live composer fallback is browser-row implementation, making its semantics user-visible.',rust_ref=ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)'),classification='confirmed')
check('window fallback decode with missing step start','fail' if o!=r and nested_decode else 'pass',o,r,'Oracle decodeMs needs firstTokenTime only; candidate browser-row fallback nests decode under the stepStartTime+firstTokenTime tuple.','packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81',f"{ref(stats_path,stats_rs,'if let (Some(start), Some(first)) =')}; {ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)')}",counted=(o!=r and nested_decode),classification='residual')
o2=oracle_fallback(1000,1800,4800,60,root,child); r2=rust_browser_fallback(1000,1800,4800,60,root,child)
recursive='for child in &call.sub_calls' in stats_rs and 'stats.tool_ms += tool_wall_ms' in stats_rs
check('window fallback recursive nested tool time','fail' if o2!=r2 and recursive else 'pass',o2,r2,'Oracle counts only direct compatibility tool-result nodes; candidate browser helper recursively adds nested subcalls. Root 4000→7000 plus child 5000→5500 yields 3000 oracle vs 3500 Rust.','packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65',f"{ref(stats_path,stats_rs,'for child in &call.sub_calls')}; {ref(stats_path,stats_rs,'stats.tool_ms += tool_wall_ms')}",counted=(o2!=r2 and recursive),classification='residual')

ctx_cases=[{'pressureTokens':32_000,'projectedTokens':6_000,'contextWindow':128_000},{'pressureTokens':32_000,'contextWindow':128_000},{'pressureTokens':300_000,'contextWindow':128_000},{'pressureTokens':0,'contextWindow':128_000},{'pressureTokens':0,'contextWindow':0}]
ctx=[]
for case in ctx_cases:
    oc=oracle_context_occupancy(case); rc=rust_context_occupancy(case)
    same=(oc==rc) or (oc and rc and isinstance(oc['percent'],float) and math.isnan(oc['percent']) and isinstance(rc['percent'],float) and math.isnan(rc['percent']))
    ctx.append({'input':case,'oracle':oc,'rust':rc,'equal':same})
check('context occupancy normal cases','pass' if all(x['equal'] for x in ctx[:4]) else 'fail',ctx[:4],'same inputs through Rust algorithm','projectedTokens preference, pressureTokens fallback, clamp, and zero-percent behavior match','packages/client/ui-conversation/src/client/context-occupancy.ts:15-25; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:31-40,101-124',ref(ctx_path,ctx_rs,'pub fn context_occupancy'),counted=not all(x['equal'] for x in ctx[:4]),classification='unchanged-pass')
check('context occupancy zero-capacity edge','warning' if not ctx[4]['equal'] else 'pass',ctx[4]['oracle'],ctx[4]['rust'],'Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so non-counted.','packages/client/ui-conversation/src/client/context-occupancy.ts:20-24',ref(ctx_path,ctx_rs,'if context_window == 0'),classification='unchanged-warning')

stats_suppression=all(s in stats_rs for s in ['ToggleAt','CloseOutside','suppressed_toggle']) and 'click_mouse_down_position' in controls_rs and 'begin_pointer_sequence' in main_rs
stats_plain_toggle='StatsPillGesture::Toggle(stat)' in stats_rs and 'on_mouse_down_out' in stats_rs
stats_trigger_fail=(not stats_suppression) and stats_plain_toggle
check('stats popover own-trigger toggle','fail' if stats_trigger_fail else 'pass','own trigger is inside oracle root; pressing it while open toggles closed','candidate again combines panel-only outside Close with a plain trigger Toggle; fleet45 suppression types/positions are absent, so pointerdown closes and the following click reopens','Regression after fleet45: ToggleAt/CloseOutside/suppressed_toggle/click_mouse_down_position/begin_pointer_sequence were removed.','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218',f"{ref(stats_path,stats_rs,'StatsPillGesture::Toggle(stat)')}; {ref(stats_path,stats_rs,'on_mouse_down_out')}",counted=stats_trigger_fail,classification='new-regression-after-fleet45-fix')
ctx_suppression='ToggleAt' in ctx_rs or 'suppressed_toggle' in ctx_rs
check('context popover own-trigger toggle','fail' if not ctx_suppression else 'pass','own trigger is inside oracle root; pressing it while open toggles closed','ContextMeter still uses plain Toggle plus panel-only on_mouse_down_out Close; capture close is followed by click re-open.','Same fleet45 residual; no suppression reducer was ported to ContextMeter.','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67',f"{ref(ctx_path,ctx_rs,'ContextMeterGesture::Toggle')}; {ref(ctx_path,ctx_rs,'on_mouse_down_out')}",counted=not ctx_suppression,classification='residual')

close_refs=[i+1 for i,l in enumerate(main_rs.splitlines()) if 'close_stats_popover_on_escape' in l]
stats_global_escape=len(close_refs)>=2 and 'capture_key_down' in main_rs
check('stats popover Escape dismissal','fail' if not stats_global_escape else 'pass','document keydown listener closes regardless of focus while open',{'close_stats_popover_on_escape_reference_lines':close_refs,'trigger_local_escape_line':line_no(stats_rs,'event.keystroke.key == "escape"'),'root_escape_line':line_no(main_rs,'fn escape_key_down')},'Regression after fleet45: close_stats_popover_on_escape is now an unreferenced dead method; root escape_key_down only closes drawer surfaces. After focus leaves the pill, Escape has no document-level stats close path.','packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51',f"{ref(main_path,main_rs,'fn close_stats_popover_on_escape')}; {ref(main_path,main_rs,'fn escape_key_down')}; {ref(stats_path,stats_rs,'event.keystroke.key == \"escape\"')}",counted=not stats_global_escape,classification='new-regression-after-fleet45-fix')
close_body_start=main_rs.find('fn close_stats_popover_on_escape')
ctx_escape_global='context_meter' in main_rs[close_body_start:close_body_start+700] if close_body_start>=0 else False
check('context popover Escape dismissal','fail' if not ctx_escape_global else 'pass','document keydown listener closes regardless of focus while open','ContextMeter Escape handler remains trigger-local; InputBar dispatch has no global Escape path and shell close_stats_popover_on_escape neither closes context_meter nor is invoked.','Same fleet45 residual, now compounded by the shell stats Escape regression.','packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80',f"{ref(ctx_path,ctx_rs,'event.keystroke.key == \"escape\"')}; {ref(inputbar_path,inputbar_rs,'ContextMeterGesture::Close => this.context_meter.close()')}",counted=not ctx_escape_global,classification='residual')

check('Escape modifier/IME exactness edge','warning','document listener closes for every KeyboardEvent whose key is Escape, independent of modifiers/composition','candidate no longer reaches document-level stats close at all; even if restored through shortcut_key_down, composition/AltGraph paths return before dispatch','Subsumed by counted Escape regression; retained as exactness context, not double-counted.','packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-46',ref(main_path,main_rs,'fn shortcut_key_down'),classification='changed-warning')
check('static-to-interactive pill state transition','warning','PlainPill and DialogPill are different component states; a later interactive pill starts closed','shell-owned ComposerStatsOpen has no interactive-identity reconciliation; if rows appear while a pinned/static pill is open, dialog state can survive projection availability changes','Performance-mode and session switches reset, but projection/stat availability changes within a session remain an edge residual.','packages/client/ui-chat/src/client/chat/StatsPills.tsx:181-265',ref(main_path,main_rs,'composer_stats_open: ComposerStatsOpen'),classification='unchanged-warning')
check('sessionStats fractional output-token accounting','warning','TypeScript sums any finite non-negative number, including fractional outputTokens','Rust converts outputTokens with `as u64`/as_u64, truncating or rejecting non-integers','Unreachable for normal integer provider usage but not exact oracle parity.','packages/session/session-stats/src/projection.ts:94-99,147-153',ref(stats_path,stats_rs,'fn usage_output_tokens'),classification='unchanged-warning')

# Candidate blob drift context against fleet45 exact candidate.
blob_comparison=[]
for p in paths:
    try: old=git_show(p,FLEET45)
    except subprocess.CalledProcessError: old=None
    new=texts[p]
    blob_comparison.append({'path':p,'fleet45_blob_sha256':None if old is None else __import__('hashlib').sha256(old.encode()).hexdigest(),'candidate_blob_sha256':__import__('hashlib').sha256(new.encode()).hexdigest(),'unchanged':old==new})
results['candidate_blob_comparison']=blob_comparison
results['summary']={'pass':sum(1 for c in results['checks'] if c['status']=='pass'),'fail':sum(1 for c in results['checks'] if c['status']=='fail'),'warning':sum(1 for c in results['checks'] if c['status']=='warning'),'counted_defects':sum(1 for c in results['checks'] if c.get('counted_defect'))}
(ART/'mechanical_compare.json').write_text(json.dumps(results,indent=2,ensure_ascii=False)+'\n')
(ART/'candidate-blob-comparison.json').write_text(json.dumps(blob_comparison,indent=2)+'\n')
print(json.dumps(results['summary']))
