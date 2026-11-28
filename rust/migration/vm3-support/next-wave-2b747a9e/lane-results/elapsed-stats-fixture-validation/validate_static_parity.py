#!/usr/bin/env python3
"""Cargo-independent static parity validator for the wave-10 elapsed/StatsPills lane.

Compares oracle-executed locale payloads with the Rust dictionaries and checks
that the Rust conversion retains the exact branch/arithmetic expressions under
acceptance. This is static evidence, deliberately not a substitute for the
runtime lane's compiled/screenshot acceptance.
"""
import json,re,sys
from pathlib import Path

ROOT=Path('/Users/devin/dsh10-lane-elapsed-stats-fixture-validation')
ART=Path(sys.argv[1]) if len(sys.argv)>1 else Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2b747a9e/lane-results/elapsed-stats-fixture-validation')
oracle=json.load(open(ART/'oracle-ui-semantics.json'))

def unescape_rust(s):
    # Selected locale values contain no exotic Rust escapes; handle the ordinary ones.
    return bytes(s,'utf8').decode('unicode_escape') if '\\' in s else s

def pairs(section):
    return {m.group(1):unescape_rust(m.group(2)) for m in re.finditer(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',section,re.S)}

def rust_chat_locales():
    text=(ROOT/'rust/crates/client/ui-core/src/chat/locale_data.rs').read_text()
    out={}
    for lang in ['ZH','EN','JA','ES','FR','DE','RU','PT']:
        start=text.index(f'pub const {lang}:')
        following=[text.find(f'pub const {n}:',start+1) for n in ['ZH','EN','JA','ES','FR','DE','RU','PT']]
        following=[x for x in following if x>start]
        end=min(following) if following else len(text)
        out[lang.lower()]=pairs(text[start:end])
    return out

def triples(path):
    text=path.read_text()
    return {(m.group(1),m.group(2)):unescape_rust(m.group(3)) for m in re.finditer(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',text,re.S)}

def quadruples_generated(path):
    text=path.read_text()
    return {(m.group(1),m.group(2)):unescape_rust(m.group(3)) for m in re.finditer(r'\(\s*"common"\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',text,re.S)}

def line_of(path, needle):
    for n,line in enumerate(path.read_text().splitlines(),1):
        if needle in line: return n
    return None

fail=[]; checks=[]
def check(name,ok,detail):
    checks.append({'name':name,'pass':bool(ok),'detail':detail})
    if not ok: fail.append(name)

# Locale equality for every selected key in all eight shipped languages.
chat_rust=rust_chat_locales()
for lang, payload in oracle['locales'].items():
    rust=chat_rust[lang]
    mism={k:{'oracle':v,'rust':rust.get(k)} for k,v in payload['chat'].items() if rust.get(k)!=v}
    check(f'chat locale {lang}',not mism,mism)
conv_rows=triples(ROOT/'rust/crates/client/ui-conversation/src/units/u117a/locales.rs')
for lang,payload in oracle['locales'].items():
    mism={k:{'oracle':v,'rust':conv_rows.get((lang,k))} for k,v in payload['conversation'].items() if conv_rows.get((lang,k))!=v}
    check(f'conversation context locale {lang}',not mism,mism)
common_rows=quadruples_generated(ROOT/'rust/crates/client/ui-core/src/locale/generated.rs')
for lang,payload in oracle['locales'].items():
    mism={k:{'oracle':v,'rust':common_rows.get((lang,k))} for k,v in payload['common'].items() if common_rows.get((lang,k))!=v}
    check(f'common number locale {lang}',not mism,mism)

# Exact branch/arithmetic anchors in the Rust conversion.
def source_check(name, rel, needles):
    p=ROOT/rel; text=p.read_text()
    missing=[x for x in needles if x not in text]
    lines={x:line_of(p,x) for x in needles if x in text}
    check(name,not missing,{'missing':missing,'lines':lines,'path':rel})

source_check('turn process exact branch arithmetic','rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',[
    '(end - start).max(1000)',
    'Some(TurnEndReason::Aborted | TurnEndReason::Interrupted)',
    'reason != Some(TurnEndReason::Error)',
    't(locale, "message.turnProcess.took")',
    't(locale, "message.turnProcess.worked")',
    't(locale, "message.turnProcess.failed")',
    't(locale, "message.stopped")',
    'Some("max-tokens" | "maxTokens")',
])
source_check('running clock exact clamp','rust/crates/client/ui-chat/src/units/u126a/running.rs',[
    '(now_ms - start).max(1000)', 'chat.deepDivingFor', 'LIVE_RUN_CLOCK_INTERVAL_MS: u64 = 1000'
])
source_check('stats pill oracle branches','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',[
    'if mode == PerformanceUsageMode::Compact', 'if stats.steps == 0', 'if stats.llm_ms > 0', 'if stats.tool_ms > 0', 'if stats.ttft_steps > 0', 'let interactive = !rows.is_empty();', 'if billed_input_tokens(usage) == 0 && usage.output_tokens == 0', 'if usage.cache_write_tokens != 0'
])
source_check('nested tool wall time root-only fallback','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',[
    'only this result node\'s own', 'call.result_time', 'sub_calls: vec![', 'assert_eq!(stats.tool_ms, 3_000);'
])
source_check('context meter exact occupancy/dialog state','rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',[
    'pressure.projected_tokens.or(pressure.pressure_tokens)', '((used_tokens as f64 / context_window as f64) * 100.0).round() as u64', 'percent.min(100)', 'if self.occupancy().is_none()', 'width_percent: percent * tokens as f32 / total as f32', '.filter(|segment| segment.width_percent > 0.0)'
])
source_check('shell document-scope escape composition','rust/apps/dsh-gpui/src/main.rs',[
    'close_stats_popover_on_escape(event, cx);', 'if self.context_meter.open {', 'self.context_meter.close();'
])

source_check('chat formatting exact rounding arithmetic','rust/crates/client/ui-core/src/chat/format.rs',[
    'let rounded = (candidate * 10.0).round() / 10.0;',
    'let threshold = factor * denominator_quotient',
    '+ (factor * denominator_remainder).div_ceil(doubled_scale);',
    'let mut scaled_double_gap = missed_input_tokens.saturating_mul(200);',
    'let total = (ms.max(0) as u64) / 1000;',
    'if clamped >= 10.0',
    'let rounded = (clamped * 10.0).round() / 10.0;',
])
source_check('compact stats duration exact rounding arithmetic','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',[
    'let rounded = (seconds * 10.0).round() / 10.0;',
    'let whole = seconds.round() as u64;',
])

# Rust unit-test coverage anchors for variant matrices (static because cargo is disallowed here).
source_check('rust unit tests cover elapsed variants','rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',[
    'footer_renders_exact_completed_elapsed_time','footer_replaces_elapsed_time_for_stopped_turns','footer_replaces_elapsed_time_for_failed_turns','other_end_reasons_retain_elapsed_time','missing_start_uses_completed_without_elapsed_time','raw_turn_events_project_replacement_statuses'
])
source_check('rust unit tests cover stats fallback/nesting','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',[
    'browser_fallback_folds_only_settled_rows_with_oracle_timing_semantics','conversation_fallback_counts_only_root_tool_pairs_and_decode_inputs','durable_session_stats_projection_wins_over_window_fallback','sibling_activation_swaps_the_single_open_dialog'
])

result={'schema':'dsh.wave10.elapsed-stats-static-parity.v1','status':'pass' if not fail else 'fail','checks':checks,'failed':fail,'note':'Static/locale parity only; compiled Rust and screenshots are owned by the runtime lane.'}
out=ART/'static-parity-report.json'
out.write_text(json.dumps(result,indent=2,ensure_ascii=False))
print(json.dumps({'status':result['status'],'checks':len(checks),'failed':fail}))
sys.exit(0 if not fail else 1)
