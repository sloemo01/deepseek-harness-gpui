#!/usr/bin/env python3
"""Structural exact-source comparison for TurnUsagePanel content/timing/activation."""
import json, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
RS='/Users/devin/repos/deepseek-harness-gpui'
TS=Path('/Users/devin/repos/deepseek-harness')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def rust(path): return subprocess.check_output(['git','-C',RS,'show',f'{COMMIT}:{path}'],text=True)
def line(text,needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None
usage=rust('rust/crates/client/ui-chat/src/units/u116b/usage.rs')
tail=rust('rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs')
controls=rust('rust/crates/client/ui-chat/src/units/u116b/controls.rs')
main=rust('rust/apps/dsh-gpui/src/main.rs')
oracle_panel=(TS/'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx').read_text()
oracle_tail=(TS/'packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx').read_text()
oracle_dialog=(TS/'packages/client/ui-chat/src/client/chat/stat-dialog.ts').read_text()
oracle_css=(TS/'packages/client/ui-chat/src/client/chat/stat-dialog.module.css').read_text()
oracle_outside=(TS/'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts').read_text()

def pos_order(text, needles):
    vals=[]
    for needle in needles:
        p=text.find(needle)
        vals.append(p)
    return all(p>=0 for p in vals) and vals==sorted(vals)
row_order_oracle=pos_order(oracle_panel,["message.turnUsage.model","message.turnUsage.cacheHit","message.turnUsage.input","message.turnUsage.cacheRead","message.turnUsage.cacheWrite","message.turnUsage.output"])
row_order_rust=pos_order(usage,['"message.turnUsage.model"','"message.turnUsage.cacheHit"','"message.turnUsage.input"','"message.turnUsage.cacheRead"','"message.turnUsage.cacheWrite"','"message.turnUsage.output"'])
features=[
 {'feature':'detail row order model/cache-hit/input/cache-read/cache-write/output','oracle':row_order_oracle,'rust':row_order_rust,'oracle_ref':'TurnUsagePanel.tsx:68-104','rust_ref':'usage.rs:40-111'},
 {'feature':'route row conditional on nonempty routes','oracle':"routes !== ''" in oracle_panel,'rust':'if !routes.is_empty()' in usage,'oracle_ref':'TurnUsagePanel.tsx:69-73','rust_ref':'usage.rs:53-60'},
 {'feature':'cache-hit row conditional and one-decimal percent','oracle':'cacheHit !== null' in oracle_panel and 'formatCacheHitPercent(usage.cacheReadTokens, usage.totalTokens - usage.outputTokens, 1)' in oracle_panel,'rust':'if let Some(cache_read) = usage.cache_read_tokens' in usage and 'format_cache_hit_percent(cache_read, prompt_tokens, 1)' in usage,'oracle_ref':'TurnUsagePanel.tsx:33-35,75-80','rust_ref':'usage.rs:61-70'},
 {'feature':'cache read/write rows conditional on optional buckets','oracle':'usage.cacheReadTokens !== undefined' in oracle_panel and 'usage.cacheWriteTokens !== undefined' in oracle_panel,'rust':usage.count('if let Some(cache_read)')>=1 and 'if let Some(cache_write)' in usage,'oracle_ref':'TurnUsagePanel.tsx:83-94','rust_ref':'usage.rs:78-93'},
 {'feature':'output reasoning suffix nested with exact token count','oracle':'usage.reasoningTokens !== undefined' in oracle_panel and 'message.turnUsage.reasoning' in oracle_panel,'rust':'reasoning_tokens' in usage and 'message.turnUsage.reasoning' in usage,'oracle_ref':'TurnUsagePanel.tsx:95-103','rust_ref':'usage.rs:94-109'},
 {'feature':'title exact total plus compact trigger total','oracle':'formatExactCount(usage.totalTokens' in oracle_panel and 'formatCompactCount(usage.totalTokens' in oracle_panel,'rust':'format_exact_count(usage.total_tokens' in usage and 'format_compact_count(usage.total_tokens' in usage,'oracle_ref':'TurnUsagePanel.tsx:36,65','rust_ref':'usage.rs:146,207'},
 {'feature':'usage action hidden until turn closing data exists','oracle':'if (closing === null) return' in oracle_tail and 'data.tokenUsage !== undefined' in oracle_tail,'rust':'let Some(closing) = &data.closing else' in tail and 'data.token_usage.as_ref()' in tail,'oracle_ref':'TurnTailNodeView.tsx:49,74-76','rust_ref':'turn_tail.rs:157-174'},
 {'feature':'usage action gated to detailed performance mode','oracle':"usePerformanceUsage(mode => mode) === 'detailed'" in oracle_tail and 'usageAction={detailed &&' in oracle_tail,'rust':'model.detailed_usage' in tail and 'PerformanceUsageMode::Detailed' in main,'oracle_ref':'TurnTailNodeView.tsx:31,74-76','rust_ref':'turn_tail.rs:161-174; main.rs:20205-20210'},
 {'feature':'trigger activation is click completion not mouse down','oracle':'onClick={() => { setOpen(!open) }}' in oracle_panel,'rust':'.on_click' in controls and '.on_mouse_down' not in controls,'oracle_ref':'TurnUsagePanel.tsx:42-48','rust_ref':'controls.rs:29'},
 {'feature':'keyboard Enter/Space activate once without held repeats','oracle':'<button' in oracle_panel and 'type="button"' in oracle_panel,'rust':'!event.is_held' in controls and '"enter" | "space"' in controls,'oracle_ref':'TurnUsagePanel.tsx:42-48 native button','rust_ref':'controls.rs:30-35'},
 {'feature':'oracle document outside/Escape dismissal machinery exists','oracle':"document.addEventListener('pointerdown', closeOutside)" in oracle_outside and "e.key === 'Escape'" in oracle_dialog,'rust':'see counted dismissal defects: candidate shell lacks usage_open_turns outside/Escape paths','oracle_ref':'useDismissOnOutsidePointer.ts:24-32; stat-dialog.ts:34-47','rust_ref':'usage-mechanical_compare.json behavior_facts'},
 {'feature':'oracle panel viewport clamp/flip/scroll machinery exists','oracle':all(x in oracle_css for x in ['max-height:','overflow-y: auto','position-try-fallbacks']),'rust':'candidate panel fixed at bottom 36px/left 0 only; no max_h/overflow/flip/clamp','oracle_ref':'stat-dialog.module.css:24-34,106-149','rust_ref':'usage.rs:243-252'},
]
all_equal=all((f['oracle']==f['rust'] or f['feature'].startswith('oracle ')) for f in features[:10])
out={'generated_at':utc(),'candidate_commit':COMMIT,'oracle_commit':subprocess.check_output(['git','-C',str(TS),'rev-parse','HEAD'],text=True).strip(),'content_timing_activation_features_equal':all_equal,'features':features,'line_refs':{
 'usage_detail_rows':line(usage,'pub fn turn_usage_detail_rows'),
 'usage_render_panel':line(usage,'pub fn render_turn_usage_panel'),
 'usage_panel_bottom':line(usage,'.bottom(px(36.0))'),
 'turn_tail_closing_gate':line(tail,'let Some(closing) = &data.closing else'),
 'controls_click':line(controls,'.on_click'),
 'main_usage_toggle_insert':line(main,'usage_open_turns.insert(turn)'),
 'main_escape_key_down':line(main,'fn escape_key_down'),
}}
(ART/'usage-content-structure-compare.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'content_timing_activation_features_equal':all_equal,'feature_count':len(features)},sort_keys=True))
