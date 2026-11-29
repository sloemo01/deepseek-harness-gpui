#!/usr/bin/env python3
"""Generate fleet60 exact-candidate scan, oracle excerpts, and fleet58 drift controls."""
import hashlib, json, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
RS=Path('/Users/devin/repos/deepseek-harness-gpui')
TS=Path('/Users/devin/repos/deepseek-harness')
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
F58='725e33f29b3c3e336fa9aade145c7de68d95701b'
F45='94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def show(repo,path,commit):
    return subprocess.check_output(['git','-C',str(repo),'show',f'{commit}:{path}'],text=True)
def rust(path,commit=NEW): return show(RS,path,commit)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(path,commit=NEW): return rust(path,commit).splitlines()
def excerpt_rust(path,start,end,commit=NEW):
    ls=lines(path,commit)
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))
def excerpt_ts(path,start,end):
    ls=(TS/path).read_text().splitlines()
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))

lane_paths=[
'rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',
'rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs',
'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
'rust/crates/client/ui-core/src/chat/format.rs',
'rust/crates/client/ui-core/src/locale/generated.rs',
'rust/crates/session/session-stats/src/units/u028c/mod.rs',
'rust/crates/client/ui-chat/src/browser.rs',
'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
'rust/crates/api/session-controller/src/units/u002/composer.rs',
'rust/crates/llm/llm/src/chat_completions/stream.rs',
'rust/crates/llm/llm-pi-ai/src/units/u084b/plugin.rs',
'rust/crates/core/agent-loop/src/driver.rs',
'rust/crates/core/session/src/units/u023b/types.rs',
'rust/apps/dsh-gpui/src/main.rs',
]
rows=[]
for p in lane_paths:
    old=rust(p,F58); new=rust(p,NEW)
    rows.append({'path':p,'fleet58_sha256':sha(old),'candidate_sha256':sha(new),'byte_identical':old==new,'fleet58_bytes':len(old.encode()),'candidate_bytes':len(new.encode())})
(ART/'fleet58-to-candidate-blob-comparison.json').write_text(json.dumps({'generated_at':utc(),'fleet58_commit':F58,'candidate_commit':NEW,'rows':rows,'unchanged_paths':[r['path'] for r in rows if r['byte_identical']],'changed_paths':[r['path'] for r in rows if not r['byte_identical']]},indent=2)+'\n')
for name,args in [
 ('fleet58-to-candidate-lane-files.diff',['diff',F58,NEW,'--']+lane_paths),
 ('fleet58-to-candidate-overall-diffstat.txt',['diff','--stat',F58,NEW]),
 ('fleet45-to-candidate-stats-regression-diff.txt',['diff',F45,NEW,'--','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs']),
]:
    out=subprocess.check_output(['git','-C',str(RS),*args],text=True)
    (ART/name).write_text(out if out else '# no diff\n')

stats=rust('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs')
ctx=rust('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs')
inputbar=rust('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
main=rust('rust/apps/dsh-gpui/src/main.rs')
controls=rust('rust/crates/client/ui-chat/src/units/u116b/controls.rs')
scan={'generated_at':utc(),'candidate_commit':NEW,'symbols':{},
 'close_stats_popover_on_escape_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'close_stats_popover_on_escape' in l],
 'escape_key_down_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'escape_key_down' in l],
 'derive_stats_from_browser_rows_main_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'derive_stats_from_browser_rows(&transcript.rows)' in l],
 'usage_open_turns_lines':[i+1 for i,l in enumerate(main.splitlines()) if 'usage_open_turns' in l],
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

oracle_sections=[
(Path('packages/client/ui-chat/src/client/contract/turn-metrics.ts'),30,44,'assistant timing decode requires firstTokenTime only'),
(Path('packages/client/ui-chat/src/client/chat/StatsPills.tsx'),55,84,'legacy window fold direct tool-result only'),
(Path('packages/client/ui-chat/src/client/chat/StatsPills.tsx'),201,218,'dialog trigger inside root toggles open state'),
(Path('packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts'),16,33,'outside pointer excludes trigger root'),
(Path('packages/client/ui-chat/src/client/chat/stat-dialog.ts'),28,51,'document-level Escape and capture click close'),
(Path('packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx'),31,110,'turn usage rows and trigger toggle'),
(Path('packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx'),60,80,'context root dismissal and document Escape'),
(Path('packages/client/ui-conversation/tests/context-meter.client.spec.tsx'),60,70,'oracle own-trigger toggle test'),
(Path('packages/client/ui-conversation/src/client/context-occupancy.ts'),15,25,'context occupancy algorithm'),
(Path('packages/client/ui-chat/src/client/chat/token-format.ts'),1,105,'token/cache formatting algorithms'),
]
oracle_head=subprocess.check_output(['git','-C',str(TS),'rev-parse','HEAD'],text=True).strip()
with (ART/'oracle-excerpts.txt').open('w') as f:
    f.write(f'TypeScript oracle checkout {oracle_head} at {utc()}\n')
    for p,a,b,label in oracle_sections:
        f.write(f'\n### {p}:{a}-{b} — {label}\n{excerpt_ts(p,a,b)}\n')
print(json.dumps({'scan':'static-symbol-scan.json','fleet58_changed':[r['path'] for r in rows if not r['byte_identical']]},sort_keys=True))
