#!/usr/bin/env python3
"""Structural feature comparison for StatsPills label/model branches at exact candidate."""
import json, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
RS='/Users/devin/repos/deepseek-harness-gpui'; TS=Path('/Users/devin/repos/deepseek-harness')
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
rust=subprocess.check_output(['git','-C',RS,'show',f'{COMMIT}:rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs'],text=True)
ts=(TS/'packages/client/ui-chat/src/client/chat/StatsPills.tsx').read_text()
def pos_all(text,needle):
    out=[]; start=0
    while True:
        i=text.find(needle,start)
        if i<0: return out
        out.append(i); start=i+1
def line(text,pos): return text.count('\n',0,pos)+1
def feature(name,ts_needles,rust_needles):
    tp=[line(ts,p) for n in ts_needles for p in pos_all(ts,n)]
    rp=[line(rust,p) for n in rust_needles for p in pos_all(rust,n)]
    return {'feature':name,'oracle_present':bool(tp),'candidate_present':bool(rp),'equal':bool(tp)==bool(rp),'oracle_lines':sorted(tp),'candidate_lines':sorted(rp),'oracle_patterns':ts_needles,'candidate_patterns':rust_needles}
features=[
 feature('decode speed absent when decode time is zero',['stats.decodeMs > 0 ? decodeSpeed(stats, t) : null'],['if stats.decode_ms == 0']),
 feature('exact count uses localized count template',['t(\'message.turnUsage.count\''],['t_with(\n        locale,\n        "message.turnUsage.count"']),
 feature('reading segments join with middle dot',['`${first} · ${second}`','<span className={css.sep}'],['segments.join(" · ")']),
 feature('activity compact keeps only speed reading',['if (mode === \'compact\') return speed === null ? null : <PlainPill stat="activity"'],['if mode == PerformanceUsageMode::Compact']),
 feature('activity detailed hidden when steps are zero',['if (stats.steps === 0) return null'],['if stats.steps == 0']),
 feature('activity counts use stats.counts template',['t(\'stats.counts\''],['t_with(\n        locale,\n        "stats.counts"']),
 feature('activity rows conditional llm time',['stats.llmMs > 0 && ('],['if stats.llm_ms > 0']),
 feature('activity rows conditional tool time',['stats.toolMs > 0 && ('],['if stats.tool_ms > 0']),
 feature('activity rows conditional ttft',['stats.ttftSteps > 0 && ('],['if stats.ttft_steps > 0']),
 feature('activity rows conditional speed',['speed !== null && ('],['if let Some(speed) = &speed']),
 feature('activity static when all rows absent',['stats.llmMs <= 0 && stats.toolMs <= 0 && stats.ttftSteps <= 0 && speed === null'],['let interactive = !rows.is_empty()']),
 feature('activity dialog title keys',['stats.dialog.title'],['"stats.dialog.title"']),
 feature('usage hidden when absent or zero billing',['usage === undefined || (billedInputTokens(usage) === 0 && usage.outputTokens === 0)'],['if billed_input_tokens(usage) == 0 && usage.output_tokens == 0']),
 feature('usage compact keeps only cache hit',['<PlainPill stat="usage" icon={icon} {...reading(cacheHitText, null)} />'],['if mode == PerformanceUsageMode::Compact']),
 feature('usage total is billed input plus output',['billedInputTokens(usage) + usage.outputTokens'],['billed_input_tokens(usage).saturating_add(usage.output_tokens)']),
 feature('usage cache write row conditional nonzero',['usage.cacheWriteTokens !== 0 && ('],['if usage.cache_write_tokens != 0']),
 feature('usage dialog title keys',['stats.dialog.usageTitle'],['"stats.dialog.usageTitle"']),
]
# Row order is mechanically compared by first occurrence positions inside the pill bodies.
def order(text, needles):
    return [(n,line(text,text.find(n)) if text.find(n)>=0 else None) for n in needles]
activity_ts_keys=['stats.dialog.llmTime','stats.dialog.toolTime','stats.dialog.ttft','stats.dialog.speed']
activity_rs_keys=['"stats.dialog.llmTime"','"stats.dialog.toolTime"','"stats.dialog.ttft"','"stats.dialog.speed"']
usage_ts_keys=['message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output']
usage_rs_keys=['"message.turnUsage.cacheHit"','"message.turnUsage.input"','"message.turnUsage.cacheRead"','"message.turnUsage.cacheWrite"','"message.turnUsage.output"']
def ordered_positions(text,keys): return [text.find(k) for k in keys]
row_order={
 'activity':{'oracle':ordered_positions(ts,activity_ts_keys),'candidate':ordered_positions(rust,activity_rs_keys)},
 'usage':{'oracle':ordered_positions(ts,usage_ts_keys),'candidate':ordered_positions(rust,usage_rs_keys)},
}
row_order['activity_order_equal']=row_order['activity']['oracle']==sorted(row_order['activity']['oracle']) and row_order['activity']['candidate']==sorted(row_order['activity']['candidate'])
row_order['usage_order_equal']=row_order['usage']['oracle']==sorted(row_order['usage']['oracle']) and row_order['usage']['candidate']==sorted(row_order['usage']['candidate'])
# Icon identities and dock ids.
identity={
 'activity_stat_id':{'oracle':'stat="activity"' in ts,'candidate':'Self::Activity => "activity"' in rust},
 'usage_stat_id':{'oracle':'stat="usage"' in ts,'candidate':'Self::Usage => "usage"' in rust},
 'activity_icon':{'oracle':'IconGaugeOutlineRegular' in ts,'candidate':'Self::Activity => "gauge-outline"' in rust},
 'usage_icon':{'oracle':'IconDatabaseOutlineRegular' in ts,'candidate':'Self::Usage => "database-outline"' in rust},
}
all_equal=all(f['equal'] for f in features) and row_order['activity_order_equal'] and row_order['usage_order_equal'] and all(v['oracle'] and v['candidate'] for v in identity.values())
out={'generated_at':utc(),'candidate_commit':COMMIT,'oracle_path':'packages/client/ui-chat/src/client/chat/StatsPills.tsx','candidate_path':'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs','features':features,'row_order':row_order,'identity':identity,'all_equal':all_equal}
(ART/'label-model-structure-compare.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({'all_equal':all_equal,'feature_count':len(features),'failed':[f['feature'] for f in features if not f['equal']]},sort_keys=True))
