#!/usr/bin/env python3
"""Mechanical oracle/Rust comparison for the stats-pills-elapsed lane.
Reads the TypeScript oracle checkout and the exact central Rust commit through git show;
writes machine-readable results beside this script. No repository files are modified.
"""
import ast, json, math, os, re, subprocess, sys
from pathlib import Path

ART = Path(__file__).resolve().parent
TS = Path('/Users/devin/repos/deepseek-harness')
RS = Path('/Users/devin/repos/deepseek-harness-gpui')
COMMIT = 'b94d86436aaa20a324f00ddacd43788c1bc2ffb0'

def git_show(path):
    return subprocess.check_output(['git','-C',str(RS),'show',f'{COMMIT}:{path}'], text=True)

def read(path):
    return path.read_text()

def parse_ts_object_entries(text):
    # These dictionaries are flat single-line string entries in the oracle files.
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
    # Tuples may wrap across lines but use plain double-quoted string literals for these keys.
    out = {}
    pat = re.compile(r'\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)', re.S)
    for ns, lang, key, value in pat.findall(text):
        try:
            decoded = json.loads('"' + value + '"')
        except json.JSONDecodeError:
            decoded = value
        out.setdefault(lang, {})[f'{ns}:{key}'] = decoded
    return out

def interpolate(template, **args):
    value = template
    for k, v in args.items():
        value = value.replace('{'+k+'}', str(v))
    return value

def js_round_positive(x):
    return math.floor(x + 0.5)

def fmt_decimal_one(value):
    # Rust port trims .0 exactly like JS String(number).
    if abs(value - round(value)) < 1e-12:
        return str(int(round(value)))
    return f'{value:.1f}'

def rust_format_compact_duration(ms):
    seconds = ms / 1000.0
    if seconds < 60.0:
        rounded = round(seconds * 10.0) / 10.0  # positive: same as JS Math.round
        return fmt_decimal_one(rounded) + 's'
    whole = round(seconds)
    return f'{int(whole//60)}m{int(whole%60)}s'

def oracle_format_duration(ms):
    return rust_format_compact_duration(ms)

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

def oracle_derive_fallback(assistant_timing, root_tool, child_tool):
    # assistant_timing: (step_start, first_token, completed, output)
    step_start, first, completed, output = assistant_timing
    stats = dict(turns=1, steps=1, llm_ms=0, tool_ms=0, ttft_ms=0, ttft_steps=0, decode_ms=0, decode_tokens=0)
    if step_start is not None:
        stats['llm_ms'] += max(0, completed - step_start)
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0, first - step_start)
        stats['ttft_steps'] += 1
    # Oracle turn-metrics.ts: decode depends on firstTokenTime only, not stepStartTime.
    if first is not None and output is not None:
        stats['decode_ms'] += max(0, completed - first)
        stats['decode_tokens'] += output
    # Oracle StatsPills.tsx: only the flat tool-result node's own pair; no subCalls recursion.
    if root_tool is not None:
        call, result = root_tool
        stats['tool_ms'] += max(0, result - call)
    return stats

def rust_derive_fallback(assistant_timing, root_tool, child_tool):
    step_start, first, completed, output = assistant_timing
    stats = dict(turns=1, steps=1, llm_ms=0, tool_ms=0, ttft_ms=0, ttft_steps=0, decode_ms=0, decode_tokens=0)
    if step_start is not None:
        stats['llm_ms'] += max(0, completed - step_start)
    # Rust stats_pills.rs nests decode inside the step_start branch.
    if step_start is not None and first is not None:
        stats['ttft_ms'] += max(0, first - step_start)
        stats['ttft_steps'] += 1
        if output is not None:
            stats['decode_ms'] += max(0, completed - first)
            stats['decode_tokens'] += output
    # Rust recursively folds subcalls.
    for pair in [root_tool, child_tool]:
        if pair is not None:
            call, result = pair
            stats['tool_ms'] += max(0, result - call)
    return stats

def oracle_context_occupancy(pressure):
    used = pressure.get('projectedTokens', pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap = pressure['contextWindow']
    try:
        ratio = used / cap
    except ZeroDivisionError:
        ratio = math.inf if used > 0 else math.nan
    if math.isnan(ratio):
        pct = math.nan
    elif math.isinf(ratio):
        pct = 100
    else:
        pct = min(100, js_round_positive(ratio * 100))
    return {'percent': pct, 'usedTokens': used, 'contextWindow': cap}

def rust_context_occupancy(pressure):
    used = pressure.get('projectedTokens', pressure.get('pressureTokens'))
    if used is None or pressure.get('contextWindow') is None: return None
    cap = pressure['contextWindow']
    pct = 100 if cap == 0 else min(100, round((used / cap) * 100))
    return {'percent': pct, 'usedTokens': used, 'contextWindow': cap}

results = {'central_commit': COMMIT, 'checks': []}
def check(name, status, oracle, rust, notes='', oracle_ref='', rust_ref=''):
    results['checks'].append({
        'name': name, 'status': status, 'oracle': oracle, 'rust': rust,
        'notes': notes, 'oracle_ref': oracle_ref, 'rust_ref': rust_ref,
    })

# Exact locale comparisons for every locale and every copy key used by the lane.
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
for lang, entries in chat_ts.items():
    if lang not in {'zh','en','ja','es','fr','de','ru','pt'}: continue
    for key in chat_keys:
        rv = rust_locales.get(lang, {}).get('chat:'+key)
        ov = entries.get(key)
        if rv != ov:
            locale_mismatches.append({'lang':lang,'key':'chat:'+key,'oracle':ov,'rust':rv})
for lang, entries in conv_ts.items():
    if lang not in {'zh','en','ja','es','fr','de','ru','pt'}: continue
    for key in conv_keys:
        rv = rust_locales.get(lang, {}).get('conversation:'+key)
        ov = entries.get(key)
        if rv != ov:
            locale_mismatches.append({'lang':lang,'key':'conversation:'+key,'oracle':ov,'rust':rv})
for lang in ['zh','en','ja','es','fr','de','ru','pt']:
    common_text = read(TS/f'packages/client/locale/src/locales/{lang}.ts')
    common_entries = parse_ts_object_entries(common_text).get(lang, {})
    for key in common_keys:
        rv = rust_locales.get(lang, {}).get('common:'+key)
        ov = common_entries.get(key)
        if rv != ov:
            locale_mismatches.append({'lang':lang,'key':'common:'+key,'oracle':ov,'rust':rv})
check('exact locale copy keys', 'pass' if not locale_mismatches else 'fail',
      'all compared keys equal', locale_mismatches[:20],
      f'{len(locale_mismatches)} mismatches across {len(chat_keys)+len(conv_keys)+len(common_keys)} keys x 8 locales',
      'packages/client/ui-chat/src/client/locale.ts; packages/client/ui-conversation/src/client/locales.ts; packages/client/locale/src/locales/*.ts',
      'rust/crates/client/ui-core/src/locale/generated.rs')

# Formatter cases from oracle tests.
for ms, expected in [(45_230,'45.2s'),(162_000,'2m42s'),(100_000,'1m40s'),(62_000,'1m2s'),(800,'0.8s')]:
    check(f'compact duration {ms}ms', 'pass' if rust_format_compact_duration(ms)==expected else 'fail',
          expected, rust_format_compact_duration(ms), oracle_ref='packages/client/ui-chat/tests/chat-stats.client.spec.tsx:135-138,506-509', rust_ref='rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:278-300')

# Cache-hit oracle acceptance matrix.
cache_cases = [
 (986,14,'99'),(991,9,'99'),(9949,51,'99'),(995,5,'99.5'),(9994,6,'99.9'),(9995,5,'99.95'),
 (19991,9,'99.96'),(19997,3,'99.99'),(19999,1,'99.995'),(39999,1,'99.998'),
 (9007199254740990,1,'99.99999999999999'),(10000,0,'100')]
cache_bad=[]
for cache, uncached, expected in cache_cases:
    got = cache_hit_percent(cache, cache+uncached, 0)
    if got != expected:
        cache_bad.append({'input':[cache,uncached],'expected':expected,'got':got})
check('cache-hit exact rounding matrix', 'pass' if not cache_bad else 'fail',
      [c[2] for c in cache_cases], cache_bad or [cache_hit_percent(c,c+u,0) for c,u,_ in cache_cases],
      'Python transcription of the shared integer algorithm compared against oracle acceptance rows',
      'packages/client/ui-chat/tests/chat-stats.client.spec.tsx:215-236; packages/client/ui-chat/src/client/chat/token-format.ts:67-98',
      'rust/crates/client/ui-core/src/chat/format.rs:36-104')

# Fallback accounting mismatch cases.
timing = (None, 1_800, 4_800, 60)  # step/start outside loaded window, first-token and completion in-window
root=(4_000,7_000); child=(5_000,5_500)
o = oracle_derive_fallback(timing, root, child)
r = rust_derive_fallback(timing, root, child)
check('window fallback decode with missing step start', 'fail' if o!=r else 'pass', o, r,
      'Oracle decodeMs needs firstTokenTime only; the production Rust browser-row fallback nests decode under stepStartTime, and both Rust window fallbacks recursively add subcalls',
      'packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42; packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-83',
      'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:128-183,196-239')

# Context occupancy core cases.
ctx_cases = [
 {'pressureTokens':32_000,'projectedTokens':6_000,'contextWindow':128_000},
 {'pressureTokens':32_000,'contextWindow':128_000},
 {'pressureTokens':300_000,'contextWindow':128_000},
 {'pressureTokens':0,'contextWindow':128_000},
 {'pressureTokens':0,'contextWindow':0},
]
ctx_diff=[]
for case in ctx_cases:
    oc=oracle_context_occupancy(case); rc=rust_context_occupancy(case)
    same = (oc==rc) or (oc and rc and isinstance(oc['percent'],float) and math.isnan(oc['percent']) and isinstance(rc['percent'],float) and math.isnan(rc['percent']))
    ctx_diff.append({'input':case,'oracle':oc,'rust':rc,'equal':same})
check('context occupancy normal cases', 'pass' if all(x['equal'] for x in ctx_diff[:4]) else 'fail',
      ctx_diff[:4], 'same inputs through Rust algorithm', 'projectedTokens preference, fallback, clamp, and zero-percent behavior match',
      'packages/client/ui-conversation/src/client/context-occupancy.ts:15-25; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:31-40,101-124',
      'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:32-47')
check('context occupancy zero-capacity edge', 'warning' if not ctx_diff[4]['equal'] else 'pass',
      ctx_diff[4]['oracle'], ctx_diff[4]['rust'],
      'Oracle propagates NaN for 0/0; Rust hard-codes 100% for zero capacity',
      'packages/client/ui-conversation/src/client/context-occupancy.ts:20-24',
      'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:37-43')

# Static popover event-order facts, encoded explicitly so result.json is machine-readable.
check('popover trigger toggle event order', 'fail',
      'own trigger is inside root, so pointerdown does not close; click toggles open=false',
      'panel-only on_mouse_down_out fires in capture phase outside panel; it closes before the trigger click, then click toggles open=true',
      'Own trigger cannot close an open stats/context popover; outside and sibling close paths still work',
      'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31; packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67',
      'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:324,479; rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:703,786')
check('popover Escape listener scope', 'fail',
      'document keydown listener closes regardless of focus while open',
      'key handler is attached only to the trigger element',
      'Escape after focus leaves the trigger does not meet oracle behavior',
      'packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-46; packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80',
      'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:787-790; rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:325-329')
check('static-to-interactive update state', 'warning',
      'PlainPill and DialogPill are different component states; a later interactive pill starts closed',
      'one shell-owned open boolean is reused; when a pinned static pill becomes interactive the full dialog opens without a new gesture',
      'Open state is not reset when model.interactive changes within one session/mode; session switches and performance-mode changes are reset by the shell, so this is an edge residual rather than a counted primary defect',
      'packages/client/ui-chat/src/client/chat/StatsPills.tsx:181-245,256-265',
      'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:751-808')

# Rust sessionStats projection fractional-output divergence admitted in source.
check('sessionStats fractional output-token accounting', 'warning',
      'TypeScript sums any finite non-negative number, including fractional outputTokens',
      'Rust converts outputTokens with `as u64`/as_u64, truncating or rejecting non-integers',
      'Unreachable for normal integer provider usage but not exact oracle parity',
      'packages/session/session-stats/src/projection.ts:94-99,147-153',
      'rust/crates/session/session-stats/src/units/u028c/mod.rs:95-101; rust/crates/client/ui-core/src/chat/model.rs:1081-1084')

results['summary'] = {
    'pass': sum(1 for c in results['checks'] if c['status']=='pass'),
    'fail': sum(1 for c in results['checks'] if c['status']=='fail'),
    'warning': sum(1 for c in results['checks'] if c['status']=='warning'),
}
out = ART/'mechanical_compare.json'
out.write_text(json.dumps(results, indent=2, ensure_ascii=False) + '\n')
print(json.dumps(results['summary']))
print(out)
