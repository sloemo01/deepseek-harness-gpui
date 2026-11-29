#!/usr/bin/env python3
import subprocess
from pathlib import Path
R='/Users/devin/repos/deepseek-harness-gpui'; C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-goal-plan-permission-residual')
cand=[
('rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',68,107),
('rust/crates/cordis/src/js_bridge/node_worker.rs',2898,2912),
('rust/crates/cordis/src/js_bridge/node_worker.rs',6623,6650),
('rust/apps/web/src/backend.rs',1876,1900),
('rust/apps/web/src/backend.rs',2958,2995),
('rust/apps/web/src/backend.rs',5217,5232),
('rust/apps/web/src/backend.rs',5811,5827),
('rust/apps/dsh/src/desktop_remote.rs',908,918),
('rust/crates/interaction/permission-presets/src/units/u006b/service.rs',633,718),
('rust/crates/goal/command-goal/src/units/u035b/mod.rs',290,310),
('rust/crates/boot/app-boot/src/units/u093a/inventory.rs',340,485),
('rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',43,58),
('rust/migration/validation/gpui-desktop-backend-contract.md',34,67),
]
oracle=[
('packages/goal/goal/src/index.ts',465,478),
('packages/goal/goal/src/index.ts',608,625),
('packages/plan/plan-mode/src/index.ts',277,285),
('packages/plan/plan-mode/src/index.ts',405,420),
('packages/plan/plan-mode/src/index.ts',453,471),
('packages/interaction/commands/src/index.ts',309,320),
('packages/interaction/commands/src/index.ts',421,428),
('packages/interaction/permission-presets/src/index.ts',271,280),
('packages/interaction/permission-presets/src/index.ts',325,368),
('packages/api/gateway/src/index.ts',1493,1505),
('packages/api/session-controller/src/agent.ts',128,139),
('packages/api/session-controller/src/agent.ts',152,189),
('packages/goal/command-goal/src/index.ts',35,45),
]
def excerpt_from_lines(lines,start,end):
    return ''.join(f'{i:5d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
out=[]
for path,a,b in cand:
    text=subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'],text=True).splitlines()
    out.append(f'===== exact candidate {C} :: {path}:{a}-{b} =====\n'+excerpt_from_lines(text,a,b))
(ART/'src/candidate-decisive-excerpts.txt').write_text('\n'.join(out))
out=[]
O=Path('/Users/devin/repos/deepseek-harness')
for path,a,b in oracle:
    text=(O/path).read_text().splitlines()
    out.append(f'===== TypeScript oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 :: {path}:{a}-{b} =====\n'+excerpt_from_lines(text,a,b))
(ART/'src/oracle-decisive-excerpts.txt').write_text('\n'.join(out))
print('wrote excerpts')
