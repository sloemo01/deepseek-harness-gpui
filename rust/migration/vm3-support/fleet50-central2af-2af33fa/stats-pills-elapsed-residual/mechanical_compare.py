#!/usr/bin/env python3
"""Fleet50 exact-candidate mechanical oracle comparison for stats pills/context popovers.
Reads TypeScript oracle files and Rust sources only through `git show <candidate>:path`.
No product checkout is modified."""
import ast, json, math, re, subprocess
from pathlib import Path
from datetime import datetime, timezone

ART = Path(__file__).resolve().parent
TS = Path('/Users/devin/repos/deepseek-harness')
RS = Path('/Users/devin/repos/deepseek-harness-gpui')
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def git_show(path, commit=COMMIT):
    return subprocess.check_output(['git','-C',str(RS),'show',f'{commit}:{path}'], text=True)

def line_no(text, needle):
    for i, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return i
    return None

def ref(path, text, needle):
    n = line_no(text, needle)
    return f'{path}:{n}' if n else path

def parse_ts_object_entries(text):
    objects = {}
    current = None
    for line in text.splitlines():
        m = re.match(r'export const (\w+) = \{', line)
        if m:
            current = m.group(1); objects[current] = {}; continue
        if current and line.startswith('}'):
            current = None; continue
        if current:
            m = re.match(r"\s*'([^']+)':\s*(\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'),?", line)
            if m:
                try: objects[current][m.group(1)] = ast.literal_eval(m.group(2))
                except (SyntaxError, ValueError): objects[current][m.group(1)] = m.group(2)[1:-1]
    return objects

def parse_rust_locale_tuples(text):
    out = {}
    pat = re.compile(r'\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)', re.S)
    for ns, lang, key, value in pat.findall(text):
        try: decoded = json.loads('"' + value + '"')
        except json.JSONDecodeError: decoded = value
        out.setdefault(lang, {})[f'{ns}:{key}'] = decoded
    return out

def fmt_decimal_one(value):
    return str(int(round(value))) if abs(value-round(value)) < 1e-12 else f'{value:.1f}'

def rust_format_compact_duration(ms):
    seconds = ms/1000.0
    if seconds < 60.0:
        return fmt_decimal_one(round(seconds*10.0)/10.0)+'s'
    whole = round(seconds)
    return f'{int(whole//60)}m{int(whole%60)}s'

def rounded_percent_units(cache, denom, places):
    units_per_percent = 1 if places == 0 else 10
    scale = units_per_percent*100; doubled = scale*2
    q,r = divmod(denom,doubled)
    lo,hi = 0,scale
    while lo < hi:
        cand=(lo+hi+1)//2; factor=cand*2-1
        threshold=factor*q+math.ceil(factor*r/doubled)
        if cache >= threshold: lo=cand
        else: hi=cand-1
    return lo

def cache_hit_percent(cache, denom, places=0):
    if denom == 0: return None
    missed = denom-cache
    if missed == 0: return '100'
    rounded=rounded_percent_units(cache,denom,places)
    full=100 if places == 0 else 1000
    if rounded < full:
        if places == 0: return str(rounded)
        whole,tenths=divmod(rounded,10)
        return str(whole) if tenths == 0 else f'{whole}.{tenths}'
    distinguishing=1; scaled_double_gap=missed*200; denominator_tens=denom//10
    while scaled_double_gap <= denominator_tens:
        scaled_double_gap *= 10; distinguishing += 1
    denominator_ones=denom%10; rounded_loss=5
    for loss in range(1,5):
        factor=loss*2+1
        threshold=factor*denominator_tens+(factor*denominator_ones)//10
        if scaled_double_gap <= threshold:
            rounded_loss=loss; break
    return '99.'+('9'*(distinguishing-1))+str(10-rounded_loss)

def oracle_fallback(step_start, first, complete, output, root_tool):
    stats=dict(llm_ms=0,tool_ms=0,ttft_ms=0,ttft_steps=0,decode_ms=0,decode_tokens=0)
    if step_start is not None: stats['llm_ms'] += max(0,complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0,first-step_start); stats['ttft_steps'] += 1
    if first is not None and output is not None:
        stats['decode_ms'] += max(0,complete-first); stats['decode_tokens'] += output
    if root_tool: stats['tool_ms'] += max(0,root_tool[1]-root_tool[0])
    return stats

def rust_browser_fallback(step_start, first, complete, output, root_tool, child_tool, decode_nested, recursive_tools):
    stats=dict(llm_ms=0,tool_ms=0,ttft_ms=0,ttft_steps=0,decode_ms=0,decode_tokens=0)
    if step_start is not None: stats['llm_ms'] += max(0,complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0,first-step_start); stats['ttft_steps'] += 1
    decode_condition = first is not None and ((not decode_nested) or step_start is not None)
    if decode_condition and output is not None:
        stats['decode_ms'] += max(0,complete-first); stats['decode_tokens'] += output
    if root_tool: stats['tool_ms'] += max(0,root_tool[1]-root_tool[0])
    if recursive_tools and child_tool: stats['tool_ms'] += max(0,child_tool[1]-child_tool[0])
    return stats

def js_round_positive(x): return math.floor(x+0.5)

def oracle_context_occupancy(p):
    used=p.get('projectedTokens',p.get('pressureTokens'))
    if used is None or p.get('contextWindow') is None: return None
    cap=p['contextWindow']
    ratio=used/cap if cap != 0 else (math.inf if used > 0 else math.nan)
    pct=math.nan if math.isnan(ratio) else (100 if math.isinf(ratio) else min(100,js_round_positive(ratio*100)))
    return {'percent':pct,'usedTokens':used,'contextWindow':cap}

def rust_context_occupancy(p):
    used=p.get('projectedTokens',p.get('pressureTokens'))
    if used is None or p.get('contextWindow') is None: return None
    cap=p['contextWindow']
    pct=100 if cap == 0 else min(100,round((used/cap)*100))
    return {'percent':pct,'usedTokens':used,'contextWindow':cap}

stats_path='rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs'
ctx_path='rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs'
inputbar_path='rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'
main_path='rust/apps/dsh-gpui/src/main.rs'
cargo_path='rust/Cargo.toml'
stats_rs=git_show(stats_path); ctx_rs=git_show(ctx_path); inputbar_rs=git_show(inputbar_path); main_rs=git_show(main_path); cargo_toml=git_show(cargo_path)
fleet48_cargo=git_show(cargo_path,'95f4830e7a686e3877023d3e25579d64674e42f2')

results={'lane':'stats-pills-elapsed-residual','candidate_commit':COMMIT,'central_commit':COMMIT,
 'oracle_checkout':subprocess.check_output(['git','-C',str(TS),'rev-parse','HEAD'],text=True).strip(),
 'generated_at':utc(),'checks':[]}
def check(name,status,oracle,rust,notes='',oracle_ref='',rust_ref='',counted=False,fleet45='new'):
    results['checks'].append({'name':name,'status':status,'oracle':oracle,'rust':rust,'notes':notes,
      'oracle_ref':oracle_ref,'rust_ref':rust_ref,'counted_defect':counted,'fleet45_classification':fleet45})

# Locale/copy parity.
chat_ts=parse_ts_object_entries((TS/'packages/client/ui-chat/src/client/locale.ts').read_text())
conv_ts=parse_ts_object_entries((TS/'packages/client/ui-conversation/src/client/locales.ts').read_text())
rust_locales=parse_rust_locale_tuples(git_show('rust/crates/client/ui-core/src/locale/generated.rs'))
chat_keys=['duration.compactSeconds','duration.compactMinutes','stats.counts','stats.cacheHit','stats.dialog.title','stats.dialog.usageTitle','stats.dialog.llmTime','stats.dialog.toolTime','stats.dialog.ttft','stats.dialog.speed','message.tokensPerSecond','message.turnUsage.count','message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output','number.groupSeparator']
conv_keys=['context.aria','context.used','context.system','context.tools','context.messages']
common_keys=['number.thousand','number.million']
langs={'zh','en','ja','es','fr','de','ru','pt'}; mismatches=[]
for lang,entries in chat_ts.items():
    if lang in langs:
        for key in chat_keys:
            rv=rust_locales.get(lang,{}).get('chat:'+key); ov=entries.get(key)
            if rv != ov: mismatches.append({'lang':lang,'key':'chat:'+key,'oracle':ov,'rust':rv})
for lang,entries in conv_ts.items():
    if lang in langs:
        for key in conv_keys:
            rv=rust_locales.get(lang,{}).get('conversation:'+key); ov=entries.get(key)
            if rv != ov: mismatches.append({'lang':lang,'key':'conversation:'+key,'oracle':ov,'rust':rv})
for lang in sorted(langs):
    common=parse_ts_object_entries((TS/f'packages/client/locale/src/locales/{lang}.ts').read_text()).get(lang,{})
    for key in common_keys:
        rv=rust_locales.get(lang,{}).get('common:'+key); ov=common.get(key)
        if rv != ov: mismatches.append({'lang':lang,'key':'common:'+key,'oracle':ov,'rust':rv})
check('exact locale copy keys','pass' if not mismatches else 'fail','all compared keys equal',mismatches[:20],
 f'{len(mismatches)} mismatches across {len(chat_keys)+len(conv_keys)+len(common_keys)} keys x 8 locales',
 'packages/client/ui-chat/src/client/locale.ts; packages/client/ui-conversation/src/client/locales.ts; packages/client/locale/src/locales/*.ts',
 'rust/crates/client/ui-core/src/locale/generated.rs',counted=bool(mismatches),fleet45='unchanged-pass')

for ms,expected in [(45230,'45.2s'),(162000,'2m42s'),(100000,'1m40s'),(62000,'1m2s'),(800,'0.8s')]:
    got=rust_format_compact_duration(ms)
    check(f'compact duration {ms}ms','pass' if got == expected else 'fail',expected,got,
      oracle_ref='packages/client/ui-chat/src/client/chat/StatsPills.tsx:91-99',
      rust_ref=ref(stats_path,stats_rs,'pub fn format_compact_duration'),counted=got != expected,fleet45='unchanged-pass')

cache_cases=[(986,14,'99'),(991,9,'99'),(9949,51,'99'),(995,5,'99.5'),(9994,6,'99.9'),(9995,5,'99.95'),(19991,9,'99.96'),(19997,3,'99.99'),(19999,1,'99.995'),(39999,1,'99.998'),(9007199254740990,1,'99.99999999999999'),(10000,0,'100')]
cache_bad=[]
for cache,uncached,expected in cache_cases:
    got=cache_hit_percent(cache,cache+uncached,0)
    if got != expected: cache_bad.append({'input':[cache,uncached],'expected':expected,'got':got})
check('cache-hit exact rounding matrix','pass' if not cache_bad else 'fail',[c[2] for c in cache_cases],
 cache_bad or [cache_hit_percent(c,c+u,0) for c,u,_ in cache_cases],
 'Python transcription of candidate integer algorithm compared against oracle acceptance rows',
 'packages/client/ui-chat/tests/chat-stats.client.spec.tsx:215-236; packages/client/ui-chat/src/client/chat/token-format.ts:67-98',
 'rust/crates/client/ui-core/src/chat/format.rs:46-123',counted=bool(cache_bad),fleet45='unchanged-pass')

# Browser fallback semantics. Structural booleans are extracted from exact candidate source before simulation.
browser_fn=stats_rs[stats_rs.index('pub fn derive_stats_from_browser_rows'):stats_rs.index('/// Decode the canonical whole-log')]
decode_nested=bool(re.search(r'if let \(Some\(start\), Some\(first\)\)[\s\S]*?stats\.ttft_ms[\s\S]*?if let Some\(output_tokens\)[\s\S]*?stats\.decode_ms',browser_fn))
recursive_tools='for child in &call.sub_calls' in browser_fn and 'total += tool_wall_ms(child)' in browser_fn
production_uses_browser_rows='derive_stats_from_browser_rows(&transcript.rows)' in main_rs
check('production fallback selection','pass' if production_uses_browser_rows else 'fail','browser-row fallback selected when sessionStats is absent',
 {'uses_browser_rows':production_uses_browser_rows,'main_line':line_no(main_rs,'derive_stats_from_browser_rows(&transcript.rows)')},
 'The live composer fallback is the browser-row implementation, so browser-row semantics are user-visible.',rust_ref=ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)'),fleet45='confirmed')
step_start,first,complete,output=None,1800,4800,60; root,child=(4000,7000),(5000,5500)
o=oracle_fallback(step_start,first,complete,output,None)
r=rust_browser_fallback(step_start,first,complete,output,None,None,decode_nested,recursive_tools)
check('window fallback decode with missing step start','fail' if o != r else 'pass',o,{**r,'decode_nested_in_source':decode_nested},
 'Oracle decodeMs needs firstTokenTime only; candidate browser-row fallback nests decode under stepStartTime.' if decode_nested else 'Candidate decode independence matches oracle.',
 'packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81',
 f"{ref(stats_path,stats_rs,'if let (Some(start), Some(first)) =')}; {ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)')}",
 counted=o != r,fleet45='residual')
o2=oracle_fallback(1000,first,complete,output,root)
r2=rust_browser_fallback(1000,first,complete,output,root,child,decode_nested,recursive_tools)
check('window fallback recursive nested tool time','fail' if o2 != r2 else 'pass',o2,{**r2,'recursive_tool_source':recursive_tools},
 'Oracle counts only direct tool-result nodes; candidate browser fallback recursively adds nested subcalls.' if recursive_tools else 'Candidate direct-only tool accounting matches oracle.',
 'packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65',
 f"{ref(stats_path,stats_rs,'for child in &call.sub_calls')}; {ref(stats_path,stats_rs,'stats.tool_ms += tool_wall_ms')}",
 counted=o2 != r2,fleet45='residual')

ctx_cases=[{'pressureTokens':32000,'projectedTokens':6000,'contextWindow':128000},{'pressureTokens':32000,'contextWindow':128000},{'pressureTokens':300000,'contextWindow':128000},{'pressureTokens':0,'contextWindow':128000},{'pressureTokens':0,'contextWindow':0}]
ctx=[]
for case in ctx_cases:
    oc=oracle_context_occupancy(case); rc=rust_context_occupancy(case)
    same=(oc == rc) or (oc and rc and isinstance(oc['percent'],float) and math.isnan(oc['percent']) and isinstance(rc['percent'],float) and math.isnan(rc['percent']))
    ctx.append({'input':case,'oracle':oc,'rust':rc,'equal':same})
check('context occupancy normal cases','pass' if all(x['equal'] for x in ctx[:4]) else 'fail',ctx[:4],'same inputs through candidate algorithm',
 'projectedTokens preference, pressureTokens fallback, clamp, and zero-percent behavior match',
 'packages/client/ui-conversation/src/client/context-occupancy.ts:15-25',ref(ctx_path,ctx_rs,'pub fn context_occupancy'),
 counted=not all(x['equal'] for x in ctx[:4]),fleet45='unchanged-pass')
check('context occupancy zero-capacity edge','warning' if not ctx[4]['equal'] else 'pass',ctx[4]['oracle'],ctx[4]['rust'],
 'Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so this remains non-counted.',
 'packages/client/ui-conversation/src/client/context-occupancy.ts:20-24',ref(ctx_path,ctx_rs,'if context_window == 0'),fleet45='unchanged-warning')

# Popover trigger/dismissal semantics. gpui remains 0.2.2 at both fleet48 and candidate; gpui div.rs lines 221-235 define on_mouse_down_out as capture-phase outside the panel.
gpui_version=re.search(r'^gpui = "([^"]+)"',cargo_toml,re.M).group(1)
gpui_fleet48=re.search(r'^gpui = "([^"]+)"',fleet48_cargo,re.M).group(1)
stats_suppression=all(s in stats_rs for s in ['ToggleAt','CloseOutside','suppressed_toggle'])
ctx_suppression='ToggleAt' in ctx_rs or 'suppressed_toggle' in ctx_rs
stats_trigger_final_open = False if stats_suppression else True
ctx_trigger_final_open = False if ctx_suppression else True
trigger_common={'gpui_version':gpui_version,'gpui_version_matches_fleet48':gpui_version == gpui_fleet48,'outside_listener':'capture phase before click (gpui-0.2.2 src/elements/div.rs:221-235)','plain_toggle':True}
check('stats popover own-trigger toggle','pass' if stats_trigger_final_open == False else 'fail',
 'own trigger is inside oracle root; pressing it while open toggles closed',
 {**trigger_common,'suppression_present':stats_suppression,'simulated_final_open_after_second_trigger_press':stats_trigger_final_open},
 'fleet45/fleet48 suppression workaround is absent at candidate: no ToggleAt/CloseOutside/suppressed_toggle; capture outside-close is followed by trigger click toggle and reopens.',
 'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47',
 f"{ref(stats_path,stats_rs,'StatsPillGesture::Toggle(stat)')}; {ref(stats_path,stats_rs,'on_mouse_down_out')}",
 counted=stats_trigger_final_open,fleet45='regressed-new; fleet45 fixed evidence stale')
check('context popover own-trigger toggle','pass' if ctx_trigger_final_open == False else 'fail',
 'own trigger is inside oracle root; pressing it while open toggles closed',
 {**trigger_common,'suppression_present':ctx_suppression,'simulated_final_open_after_second_trigger_press':ctx_trigger_final_open},
 'ContextMeter still uses plain Toggle plus panel-only capture outside-close; the second click reopens.',
 'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67',
 f"{ref(ctx_path,ctx_rs,'ContextMeterGesture::Toggle')}; {ref(ctx_path,ctx_rs,'on_mouse_down_out')}",
 counted=ctx_trigger_final_open,fleet45='residual')

stats_escape_call='self.close_stats_popover_on_escape(' in main_rs
stats_escape_body=main_rs[main_rs.index('fn close_stats_popover_on_escape'):main_rs.index('fn performance_usage_mode')]
stats_escape_valid=stats_escape_call and 'composer_stats_open = ComposerStatsOpen::default()' in stats_escape_body
check('stats popover Escape dismissal','pass' if stats_escape_valid else 'fail',
 'document keydown listener closes regardless of focus while open',
 {'close_method_defined':'fn close_stats_popover_on_escape' in main_rs,'close_method_invoked':stats_escape_call,'root_escape_handler_closes_stats':'composer_stats_open' in main_rs[main_rs.index('fn escape_key_down'):main_rs.index('fn begin_settings_open')]},
 'The close method exists but is dead at candidate; root escape_key_down only calls close_drawer_surface, so focus-away Escape leaves stats open.',
 'packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47',
 f"{ref(main_path,main_rs,'fn close_stats_popover_on_escape')}; {ref(main_path,main_rs,'fn escape_key_down')}; {ref(main_path,main_rs,'.on_key_down(cx.listener(Self::escape_key_down))')}",
 counted=not stats_escape_valid,fleet45='regressed-new; fleet45 fixed evidence stale')
close_fn=main_rs[main_rs.index('fn close_stats_popover_on_escape'):main_rs.index('fn performance_usage_mode')]
ctx_escape_global='context_meter' in close_fn or 'ContextMeterGesture::Close' in main_rs[main_rs.index('fn escape_key_down'):main_rs.index('fn begin_settings_open')]
check('context popover Escape dismissal','pass' if ctx_escape_global else 'fail',
 'document keydown listener closes regardless of focus while open',
 {'trigger_local_escape':'event.keystroke.key == "escape"' in ctx_rs,'global_close_present':ctx_escape_global,'inputbar_dispatch_lines':'1194-1200 only Toggle/Close gesture dispatch'},
 'ContextMeter Escape remains trigger-local; neither shell escape_key_down nor close_stats_popover_on_escape closes context_meter.',
 'packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80',
 f"{ref(ctx_path,ctx_rs,'event.keystroke.key == \"escape\"')}; {ref(inputbar_path,inputbar_rs,'ContextMeterGesture::Close => this.context_meter.close()')}; {ref(main_path,main_rs,'fn escape_key_down')}",
 counted=not ctx_escape_global,fleet45='residual')

check('Escape modifier/IME exactness edge','warning',
 'document listener closes for every KeyboardEvent whose key is Escape, independent of modifiers/composition',
 'plain-Escape document-level stats dismissal is absent entirely at candidate; modifier/IME exactness is subsumed by the counted regression',
 'Not separately counted because stats Escape is already a counted fail.',
 'packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47',ref(main_path,main_rs,'fn escape_key_down'),fleet45='changed-warning-subsumed')
check('static-to-interactive pill state transition','warning',
 'PlainPill and DialogPill are different component states; a later interactive pill starts closed',
 'shell-owned ComposerStatsOpen still has no interactive-identity reconciliation in apps/dsh-gpui main',
 'Performance-mode switches are reset, but projection/stat availability changes within detailed mode remain an edge residual.',
 'packages/client/ui-chat/src/client/chat/StatsPills.tsx:181-265',ref(main_path,main_rs,'composer_stats_open: ComposerStatsOpen'),fleet45='unchanged-warning')
check('sessionStats fractional output-token accounting','warning',
 'TypeScript sums any finite non-negative number, including fractional outputTokens',
 'Rust converts outputTokens with `as u64`, truncating non-integers',
 'Unreachable for normal integer provider usage but not exact oracle parity.',
 'packages/session/session-stats/src/projection.ts:94-99,147-153',ref(stats_path,stats_rs,'fn usage_output_tokens'),fleet45='unchanged-warning')

results['summary']={'pass':sum(c['status']=='pass' for c in results['checks']),'fail':sum(c['status']=='fail' for c in results['checks']),'warning':sum(c['status']=='warning' for c in results['checks']),'counted_defects':sum(bool(c.get('counted_defect')) for c in results['checks'])}
(ART/'mechanical_compare.json').write_text(json.dumps(results,indent=2,ensure_ascii=False)+'\n')
print(json.dumps(results['summary']))
