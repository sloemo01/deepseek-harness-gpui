#!/usr/bin/env python3
"""Mechanical oracle/Rust comparison for fleet45 stats-pills-elapsed-residual.
Reads the TypeScript oracle checkout and exact candidate Rust commit through git show.
No product repository files are modified.
"""
import ast, json, math, re, subprocess
from pathlib import Path
from datetime import datetime, timezone

ART = Path(__file__).resolve().parent
TS = Path('/Users/devin/repos/deepseek-harness')
RS = Path('/Users/devin/repos/deepseek-harness-gpui')
COMMIT = 'c9ff5b7565c004d124b2c523119c712b01256938'
CENTRAL = 'c9ff5b7565c004d124b2c523119c712b01256938'

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def git_show(path):
    return subprocess.check_output(['git','-C',str(RS),'show',f'{COMMIT}:{path}'], text=True)

def read(path):
    return path.read_text()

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
            current = m.group(1)
            objects[current] = {}
            continue
        if current and line.startswith('}'):
            current = None
            continue
        if current:
            m = re.match(r"\s*'([^']+)':\s*(\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'),?", line)
            if m:
                try:
                    objects[current][m.group(1)] = ast.literal_eval(m.group(2))
                except (SyntaxError, ValueError):
                    objects[current][m.group(1)] = m.group(2)[1:-1]
    return objects

def parse_rust_locale_tuples(text):
    out = {}
    pat = re.compile(r'\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)', re.S)
    for ns, lang, key, value in pat.findall(text):
        try:
            decoded = json.loads('"' + value + '"')
        except json.JSONDecodeError:
            decoded = value
        out.setdefault(lang, {})[f'{ns}:{key}'] = decoded
    return out

def fmt_decimal_one(value):
    if abs(value - round(value)) < 1e-12:
        return str(int(round(value)))
    return f'{value:.1f}'

def rust_format_compact_duration(ms):
    seconds = ms / 1000.0
    if seconds < 60.0:
        rounded = round(seconds * 10.0) / 10.0
        return fmt_decimal_one(rounded) + 's'
    whole = round(seconds)
    return f'{int(whole//60)}m{int(whole%60)}s'

def rounded_percent_units(cache, denom, places):
    units_per_percent = 1 if places == 0 else 10
    scale = units_per_percent * 100
    doubled = scale * 2
    q = denom // doubled
    r = denom % doubled
    lo, hi = 0, scale
    while lo < hi:
        cand = (lo + hi + 1) // 2
        factor = cand * 2 - 1
        threshold = factor * q + math.ceil(factor * r / doubled)
        if cache >= threshold:
            lo = cand
        else:
            hi = cand - 1
    return lo

def cache_hit_percent(cache, denom, places=0):
    if denom == 0: return None
    missed = denom - cache
    if missed == 0: return '100'
    rounded = rounded_percent_units(cache, denom, places)
    full = 100 if places == 0 else 1000
    if rounded < full:
        if places == 0: return str(rounded)
        whole, tenths = divmod(rounded, 10)
        return str(whole) if tenths == 0 else f'{whole}.{tenths}'
    distinguishing = 1
    scaled_double_gap = missed * 200
    denominator_tens = denom // 10
    while scaled_double_gap <= denominator_tens:
        scaled_double_gap *= 10
        distinguishing += 1
    denominator_ones = denom % 10
    rounded_loss = 5
    for loss in range(1,5):
        factor = loss * 2 + 1
        threshold = factor * denominator_tens + (factor * denominator_ones)//10
        if scaled_double_gap <= threshold:
            rounded_loss = loss
            break
    return '99.' + ('9' * (distinguishing - 1)) + str(10 - rounded_loss)

def oracle_fallback(step_start, first, complete, output, root_tool, child_tool):
    stats = dict(llm_ms=0, tool_ms=0, ttft_ms=0, ttft_steps=0, decode_ms=0, decode_tokens=0)
    if step_start is not None:
        stats['llm_ms'] += max(0, complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0, first-step_start)
        stats['ttft_steps'] += 1
    if first is not None and output is not None:
        stats['decode_ms'] += max(0, complete-first)
        stats['decode_tokens'] += output
    if root_tool:
        stats['tool_ms'] += max(0, root_tool[1]-root_tool[0])
    return stats

def rust_browser_fallback(step_start, first, complete, output, root_tool, child_tool):
    # Exact structural semantics of derive_stats_from_browser_rows at the candidate:
    # decode remains inside the step-start tuple and tool_wall_ms recurses sub_calls.
    stats = dict(llm_ms=0, tool_ms=0, ttft_ms=0, ttft_steps=0, decode_ms=0, decode_tokens=0)
    if step_start is not None:
        stats['llm_ms'] += max(0, complete-step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0, first-step_start)
        stats['ttft_steps'] += 1
        if output is not None:
            stats['decode_ms'] += max(0, complete-first)
            stats['decode_tokens'] += output
    for pair in (root_tool, child_tool):
        if pair:
            stats['tool_ms'] += max(0, pair[1]-pair[0])
    return stats

def js_round_positive(x):
    return math.floor(x + 0.5)

def oracle_context_occupancy(pressure):
    used = pressure.get('projectedTokens', pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap = pressure['contextWindow']
    try: ratio = used / cap
    except ZeroDivisionError: ratio = math.inf if used > 0 else math.nan
    if math.isnan(ratio): pct = math.nan
    elif math.isinf(ratio): pct = 100
    else: pct = min(100, js_round_positive(ratio * 100))
    return {'percent': pct, 'usedTokens': used, 'contextWindow': cap}

def rust_context_occupancy(pressure):
    used = pressure.get('projectedTokens', pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap = pressure['contextWindow']
    pct = 100 if cap == 0 else min(100, round((used / cap) * 100))
    return {'percent': pct, 'usedTokens': used, 'contextWindow': cap}

stats_path = 'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs'
ctx_path = 'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs'
inputbar_path = 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'
main_path = 'rust/apps/dsh-gpui/src/main.rs'
controls_path = 'rust/crates/client/ui-chat/src/units/u116b/controls.rs'
stats_rs = git_show(stats_path)
ctx_rs = git_show(ctx_path)
inputbar_rs = git_show(inputbar_path)
main_rs = git_show(main_path)
controls_rs = git_show(controls_path)

results = {
  'lane': 'stats-pills-elapsed-residual',
  'candidate_commit': COMMIT,
  'central_commit': CENTRAL,
  'oracle_checkout': subprocess.check_output(['git','-C',str(TS),'rev-parse','HEAD'], text=True).strip(),
  'generated_at': utc(),
  'checks': []
}
def check(name, status, oracle, rust, notes='', oracle_ref='', rust_ref='', counted=False, fleet40='new'):
    results['checks'].append({
      'name': name, 'status': status, 'oracle': oracle, 'rust': rust,
      'notes': notes, 'oracle_ref': oracle_ref, 'rust_ref': rust_ref,
      'counted_defect': counted, 'fleet40_classification': fleet40,
    })

# Exact locale comparisons for copy keys used by the lane.
chat_ts = parse_ts_object_entries(read(TS/'packages/client/ui-chat/src/client/locale.ts'))
conv_ts = parse_ts_object_entries(read(TS/'packages/client/ui-conversation/src/client/locales.ts'))
rust_locales = parse_rust_locale_tuples(git_show('rust/crates/client/ui-core/src/locale/generated.rs'))
chat_keys = [
 'duration.compactSeconds','duration.compactMinutes','stats.counts','stats.cacheHit',
 'stats.dialog.title','stats.dialog.usageTitle','stats.dialog.llmTime','stats.dialog.toolTime',
 'stats.dialog.ttft','stats.dialog.speed','message.tokensPerSecond','message.turnUsage.count',
 'message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead',
 'message.turnUsage.cacheWrite','message.turnUsage.output','number.groupSeparator'
]
conv_keys = ['context.aria','context.used','context.system','context.tools','context.messages']
common_keys = ['number.thousand','number.million']
locale_mismatches = []
langs = {'zh','en','ja','es','fr','de','ru','pt'}
for lang, entries in chat_ts.items():
    if lang not in langs: continue
    for key in chat_keys:
        rv = rust_locales.get(lang, {}).get('chat:'+key)
        ov = entries.get(key)
        if rv != ov: locale_mismatches.append({'lang':lang,'key':'chat:'+key,'oracle':ov,'rust':rv})
for lang, entries in conv_ts.items():
    if lang not in langs: continue
    for key in conv_keys:
        rv = rust_locales.get(lang, {}).get('conversation:'+key)
        ov = entries.get(key)
        if rv != ov: locale_mismatches.append({'lang':lang,'key':'conversation:'+key,'oracle':ov,'rust':rv})
for lang in sorted(langs):
    common_entries = parse_ts_object_entries(read(TS/f'packages/client/locale/src/locales/{lang}.ts')).get(lang, {})
    for key in common_keys:
        rv = rust_locales.get(lang, {}).get('common:'+key)
        ov = common_entries.get(key)
        if rv != ov: locale_mismatches.append({'lang':lang,'key':'common:'+key,'oracle':ov,'rust':rv})
check('exact locale copy keys', 'pass' if not locale_mismatches else 'fail',
      'all compared keys equal', locale_mismatches[:20],
      f'{len(locale_mismatches)} mismatches across {len(chat_keys)+len(conv_keys)+len(common_keys)} keys x 8 locales',
      'packages/client/ui-chat/src/client/locale.ts; packages/client/ui-conversation/src/client/locales.ts; packages/client/locale/src/locales/*.ts',
      'rust/crates/client/ui-core/src/locale/generated.rs', counted=bool(locale_mismatches), fleet40='unchanged-pass')

for ms, expected in [(45_230,'45.2s'),(162_000,'2m42s'),(100_000,'1m40s'),(62_000,'1m2s'),(800,'0.8s')]:
    got = rust_format_compact_duration(ms)
    check(f'compact duration {ms}ms', 'pass' if got==expected else 'fail', expected, got,
          oracle_ref='packages/client/ui-chat/tests/chat-stats.client.spec.tsx:135-138,506-509',
          rust_ref=ref(stats_path,stats_rs,'pub fn format_compact_duration'), counted=got!=expected, fleet40='unchanged-pass')

cache_cases = [
 (986,14,'99'),(991,9,'99'),(9949,51,'99'),(995,5,'99.5'),(9994,6,'99.9'),(9995,5,'99.95'),
 (19991,9,'99.96'),(19997,3,'99.99'),(19999,1,'99.995'),(39999,1,'99.998'),
 (9007199254740990,1,'99.99999999999999'),(10000,0,'100')]
cache_bad=[]
for cache, uncached, expected in cache_cases:
    got = cache_hit_percent(cache, cache+uncached, 0)
    if got != expected: cache_bad.append({'input':[cache,uncached],'expected':expected,'got':got})
check('cache-hit exact rounding matrix', 'pass' if not cache_bad else 'fail',
      [c[2] for c in cache_cases], cache_bad or [cache_hit_percent(c,c+u,0) for c,u,_ in cache_cases],
      'Python transcription of shared integer algorithm compared against oracle acceptance rows',
      'packages/client/ui-chat/tests/chat-stats.client.spec.tsx:215-236; packages/client/ui-chat/src/client/chat/token-format.ts:67-98',
      'rust/crates/client/ui-core/src/chat/format.rs:36-104', counted=bool(cache_bad), fleet40='unchanged-pass')

# Production fallback mismatch cases. Actual GPUI main uses derive_stats_from_browser_rows.
step_start, first, complete, output = None, 1800, 4800, 60
root, child = (4000,7000), (5000,5500)
o = oracle_fallback(step_start, first, complete, output, root, child)
r = rust_browser_fallback(step_start, first, complete, output, root, child)
production_uses_browser_rows = 'derive_stats_from_browser_rows(&transcript.rows)' in main_rs
check('production fallback selection', 'pass' if production_uses_browser_rows else 'fail',
      'GPUI composer fallback should be identifiable exactly',
      {'uses_browser_rows': production_uses_browser_rows, 'main_line': line_no(main_rs,'derive_stats_from_browser_rows(&transcript.rows)')},
      'The live composer fallback is the browser-row implementation, so browser-row semantics are user-visible.',
      rust_ref=ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)'), fleet40='confirmed')
check('window fallback decode with missing step start', 'fail' if o!=r else 'pass', o, r,
      'Oracle decodeMs needs firstTokenTime only; Rust browser-row fallback nests decode under stepStartTime. The separate conversation-node fallback was fixed, but GPUI production does not use it.',
      'packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81',
      f"{ref(stats_path,stats_rs,'if let (Some(start), Some(first)) =')}; {ref(main_path,main_rs,'derive_stats_from_browser_rows(&transcript.rows)')}",
      counted=(o!=r), fleet40='residual')
# Isolate recursive-tool mismatch with step start present so decode is otherwise equal.
o2 = oracle_fallback(1000, 1800, 4800, 60, root, child)
r2 = rust_browser_fallback(1000, 1800, 4800, 60, root, child)
check('window fallback recursive nested tool time', 'fail' if o2!=r2 else 'pass', o2, r2,
      'Oracle counts only the direct tool-result node pair; Rust browser tool_wall_ms recursively adds child subcalls. Root 4000→7000 plus child 5000→5500 yields 3000 oracle vs 3500 Rust.',
      'packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65',
      f"{ref(stats_path,stats_rs,'for child in &call.sub_calls')}; {ref(stats_path,stats_rs,'stats.tool_ms += tool_wall_ms')}",
      counted=(o2!=r2), fleet40='residual')

ctx_cases = [
 {'pressureTokens':32_000,'projectedTokens':6_000,'contextWindow':128_000},
 {'pressureTokens':32_000,'contextWindow':128_000},
 {'pressureTokens':300_000,'contextWindow':128_000},
 {'pressureTokens':0,'contextWindow':128_000},
 {'pressureTokens':0,'contextWindow':0},
]
ctx=[]
for case in ctx_cases:
    oc=oracle_context_occupancy(case); rc=rust_context_occupancy(case)
    same=(oc==rc) or (oc and rc and isinstance(oc['percent'],float) and math.isnan(oc['percent']) and isinstance(rc['percent'],float) and math.isnan(rc['percent']))
    ctx.append({'input':case,'oracle':oc,'rust':rc,'equal':same})
check('context occupancy normal cases', 'pass' if all(x['equal'] for x in ctx[:4]) else 'fail',
      ctx[:4], 'same inputs through Rust algorithm',
      'projectedTokens preference, pressureTokens fallback, clamp, and zero-percent behavior match',
      'packages/client/ui-conversation/src/client/context-occupancy.ts:15-25; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:31-40,101-124',
      ref(ctx_path,ctx_rs,'pub fn context_occupancy'), counted=not all(x['equal'] for x in ctx[:4]), fleet40='unchanged-pass')
check('context occupancy zero-capacity edge', 'warning' if not ctx[4]['equal'] else 'pass', ctx[4]['oracle'], ctx[4]['rust'],
      'Oracle propagates NaN for 0/0; Rust hard-codes 100%. Valid projections require positive capacity, so this remains non-counted.',
      'packages/client/ui-conversation/src/client/context-occupancy.ts:20-24', ref(ctx_path,ctx_rs,'if context_window == 0'), fleet40='unchanged-warning')

stats_suppression = all(s in stats_rs for s in ['ToggleAt', 'CloseOutside', 'suppressed_toggle']) and 'click_mouse_down_position' in controls_rs and 'begin_pointer_sequence' in main_rs
check('stats popover own-trigger toggle', 'pass' if stats_suppression else 'fail',
      'own trigger is inside oracle root; pressing it while open toggles closed',
      'candidate at c9ff5b75 has no ToggleAt/CloseOutside suppression, no click pointer-position capture, and no root pointer sequence; the trigger uses plain Toggle while the panel uses on_mouse_down_out Close',
      'Regression/changed versus fleet45: the former StatsPills suppression workaround is absent, so the outside-pointer close can be followed by the same-trigger click reopening the dialog.',
      'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-chat/src/client/chat/stat-dialog.ts:36-48',
      f"{ref(stats_path,stats_rs,'StatsPillGesture::Toggle')}; {ref(stats_path,stats_rs,'on_mouse_down_out')}; {ref(main_path,main_rs,'composer_stats_dispatch')}",
      counted=not stats_suppression, fleet40='changed-regression')
ctx_suppression = 'ToggleAt' in ctx_rs or 'suppressed_toggle' in ctx_rs
check('context popover own-trigger toggle', 'fail' if not ctx_suppression else 'pass',
      'own trigger is inside oracle root; pressing it while open toggles closed',
      'context meter still uses plain Toggle plus panel-only on_mouse_down_out Close, so capture close precedes click and the click reopens',
      'Same GPUI capture/bubble ordering defect remains for ContextMeter; the StatsPills workaround was not ported.',
      'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67',
      f"{ref(ctx_path,ctx_rs,'ContextMeterGesture::Toggle')}; {ref(ctx_path,ctx_rs,'on_mouse_down_out')}",
      counted=not ctx_suppression, fleet40='residual')

# A definition alone is dead code. The global dismissal is present only when the
# shell invokes close_stats_popover_on_escape in addition to defining it.
stats_global_escape = main_rs.count('close_stats_popover_on_escape') > 1
check('stats popover Escape dismissal', 'pass' if stats_global_escape else 'fail',
      'document keydown listener closes regardless of focus while open',
      'main.rs defines close_stats_popover_on_escape but never invokes it; the only remaining Escape handling is trigger-local .on_key_down in stats_pills.rs',
      'Regression/changed versus fleet45: plain Escape after focus leaves the trigger no longer closes the stats dialog globally.',
      'packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-46',
      f"{ref(main_path,main_rs,'fn close_stats_popover_on_escape')}; {ref(stats_path,stats_rs,'event.keystroke.key == \"escape\"')}",
      counted=not stats_global_escape, fleet40='changed-regression')
ctx_escape_global = 'close_stats_popover_on_escape' in main_rs and 'context_meter' in main_rs[main_rs.find('fn close_stats_popover_on_escape'):main_rs.find('fn close_stats_popover_on_escape')+700]
check('context popover Escape dismissal', 'fail' if not ctx_escape_global else 'pass',
      'document keydown listener closes regardless of focus while open',
      'ContextMeter Escape handler remains attached only to the trigger; InputBar dispatch has no global Escape path and main close_stats_popover_on_escape does not close context_meter',
      'Residual fleet40 defect, narrowed to ContextMeter after stats global Escape fix.',
      'packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80',
      f"{ref(ctx_path,ctx_rs,'event.keystroke.key == \"escape\"')}; {ref(inputbar_path,inputbar_rs,'ContextMeterGesture::Close => this.context_meter.close()')}",
      counted=not ctx_escape_global, fleet40='residual')

check('Escape modifier/IME exactness edge', 'warning',
      'document listener closes for every KeyboardEvent whose key is Escape, independent of modifiers/composition',
      'besides the counted loss of global dismissal, GPUI input routing filters composition/held forms before ordinary shortcut handling',
      'Subsumed by the counted stats/context Escape defects; not separately counted.',
      'packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-46',
      ref(main_path,main_rs,'identity.composition'), fleet40='changed-warning')
check('static-to-interactive pill state transition', 'warning',
      'PlainPill and DialogPill are different component states; a later interactive pill starts closed',
      'shell-owned ComposerStatsOpen has no interactive-identity reconciliation in apps/dsh-gpui main; if rows appear while a pinned/static pill is open, the dialog can open without a new gesture',
      'Performance-mode switches are reset, but projection/stat availability changes within detailed mode remain an edge residual.',
      'packages/client/ui-chat/src/client/chat/StatsPills.tsx:181-265',
      ref(main_path,main_rs,'composer_stats_open: ComposerStatsOpen'), fleet40='unchanged-warning')
check('sessionStats fractional output-token accounting', 'warning',
      'TypeScript sums any finite non-negative number, including fractional outputTokens',
      'Rust converts outputTokens with `as u64`/as_u64, truncating or rejecting non-integers',
      'Unreachable for normal integer provider usage but not exact oracle parity.',
      'packages/session/session-stats/src/projection.ts:94-99,147-153',
      ref(stats_path,stats_rs,'fn usage_output_tokens'), fleet40='unchanged-warning')

results['summary'] = {
  'pass': sum(1 for c in results['checks'] if c['status']=='pass'),
  'fail': sum(1 for c in results['checks'] if c['status']=='fail'),
  'warning': sum(1 for c in results['checks'] if c['status']=='warning'),
  'counted_defects': sum(1 for c in results['checks'] if c.get('counted_defect')),
}
(ART/'mechanical_compare.json').write_text(json.dumps(results, indent=2, ensure_ascii=False)+'\n')
print(json.dumps(results['summary']))
