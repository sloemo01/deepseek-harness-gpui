#!/usr/bin/env python3
import subprocess
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/stats-pills-elapsed-residual')
RS='/Users/devin/repos/deepseek-harness-gpui'; TS=Path('/Users/devin/repos/deepseek-harness')
COMMIT='31fa71b4669701467269b310d760e99e69779a77'
def gitshow(p): return subprocess.check_output(['git','-C',RS,'show',f'{COMMIT}:{p}'],text=True)
def excerpt(text,start,end,label,out):
    lines=text.splitlines(); out.append(f'===== {label} lines {start}-{end} =====')
    for n in range(start,min(end,len(lines))+1): out.append(f'{n:5d}|{lines[n-1]}')
    out.append('')
rust_specs=[
 ('rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',[(55,90),(185,238),(260,290),(630,655),(870,890)]),
 ('rust/crates/client/ui-chat/src/units/u116b/controls.rs',[(1,80)]),
 ('rust/crates/client/ui-core/src/chat/format.rs',[(30,110)]),
 ('rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs',[(25,50),(315,335),(470,485)]),
 ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',[(1295,1312)]),
 ('rust/apps/dsh-gpui/src/main.rs',[(5265,5278),(7568,7590),(9545,9585),(19025,19039),(20744,20755)]),
]
out=[]
for path,ranges in rust_specs:
 text=gitshow(path)
 for a,b in ranges: excerpt(text,a,b,f'{COMMIT}:{path}',out)
(ART/'rust-candidate-excerpts.txt').write_text('\n'.join(out))
oracle_specs=[
 ('packages/client/ui-chat/src/client/contract/turn-metrics.ts',[(30,48)]),
 ('packages/client/ui-chat/src/client/chat/StatsPills.tsx',[(55,90),(170,270)]),
 ('packages/client/ui-chat/src/client/chat/stat-dialog.ts',[(25,52)]),
 ('packages/client/ui-chat/src/client/chat/token-format.ts',[(60,105)]),
 ('packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts',[(1,45)]),
 ('packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx',[(60,90)]),
 ('packages/client/ui-conversation/src/client/context-occupancy.ts',[(1,35)]),
 ('packages/client/ui-conversation/tests/context-meter.client.spec.tsx',[(25,75),(95,130)]),
 ('packages/client/ui-chat/tests/chat-stats.client.spec.tsx',[(130,145),(210,240),(500,512)]),
]
out=[]
for path,ranges in oracle_specs:
 text=(TS/path).read_text()
 for a,b in ranges: excerpt(text,a,b,f'oracle:{path}',out)
(ART/'oracle-excerpts.txt').write_text('\n'.join(out))
print('wrote excerpts')
