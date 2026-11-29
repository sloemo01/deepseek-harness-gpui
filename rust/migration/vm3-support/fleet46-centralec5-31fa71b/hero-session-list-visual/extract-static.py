#!/usr/bin/env python3
"""Extract exact-commit candidate and oracle source excerpts for this lane."""
from pathlib import Path
import subprocess
ART=Path(__file__).resolve().parent
SRC=ART/'sources'; SRC.mkdir(exist_ok=True)
R='/Users/devin/repos/deepseek-harness-gpui'
O=Path('/Users/devin/repos/deepseek-harness')
C='31fa71b4669701467269b310d760e99e69779a77'
def gitshow(path):
    return subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'],text=True)
def write_lines(name,text,a,b,header):
    lines=text.splitlines(); out=[header,'']
    for i in range(a,min(b,len(lines))+1): out.append(f'{i:5d}\t{lines[i-1]}')
    (SRC/name).write_text('\n'.join(out)+'\n')
candidate=[
('rust-main-hero-placement.txt','rust/apps/dsh-gpui/src/main.rs',19706,19792),
('rust-hero-row-helper.txt','rust/crates/client/ui-conversation/src/units/u117c/hero.rs',1,205),
('rust-hero-style-constants.txt','rust/crates/client/ui-conversation/src/units/u117c/styles.rs',110,135),
('rust-agent-preset-seat-style.txt','rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',1,90),
('rust-agent-preset-seat-view.txt','rust/crates/client/ui-agent-preset/src/units/u154a/views.rs',370,440),
('rust-session-time.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',265,310),
('rust-session-statuses.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',317,386),
('rust-session-row.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',1300,1552),
('rust-workspace-triangle.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',2000,2040),
('rust-flat-body.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',2750,2790),
('rust-activity-marker.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',2990,3062),
('rust-view-ring-inset.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',3135,3148),
('rust-core-metrics.txt','rust/crates/client/ui-core/src/layout/metrics.rs',1,90),
]
for name,path,a,b in candidate:
    write_lines(name,gitshow(path),a,b,f'# git show {C}:{path} lines {a}-{b}')
oracle=[
('oracle-hero-composition.txt','packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',123,147),
('oracle-hero-css.txt','packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',690,710),
('oracle-workspace-chip.txt','packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx',1,90),
('oracle-workspace-chip-css.txt','packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css',130,180),
('oracle-agent-preset-seat-css.txt','packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css',1,63),
('oracle-workspace-triangle.txt','packages/client/ui-workspace/src/client/rows/Rows.tsx',210,245),
('oracle-session-statuses.txt','packages/client/ui-workspace/src/client/rows/Rows.tsx',294,360),
('oracle-session-trailing-actions.txt','packages/client/ui-workspace/src/client/rows/Rows.tsx',650,678),
('oracle-row-base-css.txt','packages/client/ui-workspace/src/client/rows/Rows.module.css',1,16),
('oracle-row-actions-css.txt','packages/client/ui-workspace/src/client/rows/Rows.module.css',253,324),
('oracle-icon-button-css.txt','packages/client/ui-workspace/src/client/rows/Rows.module.css',439,458),
('oracle-flat-list-css.txt','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css',396,400),
('oracle-statedot.txt','packages/client/ui-primitives/src/StateDot.tsx',36,77),
('oracle-statedot-css.txt','packages/client/ui-primitives/src/StateDot.module.css',1,83),
('oracle-time-label.txt','packages/client/ui-workspace/src/client/rows/Rows.tsx',50,90),
('oracle-relative-time.txt','packages/client/ui-primitives/src/relative-time.ts',1,90),
('oracle-sidebar-root-vars.txt','packages/client/ui-sidebar/src/client/SidebarRoot.module.css',1,20),
('oracle-icon-artwork-sizes.txt','packages/client/ui-primitives/src/icons/artwork.ts',1,70),
]
for name,path,a,b in oracle:
    write_lines(name,(O/path).read_text(),a,b,f'# oracle {path} lines {a}-{b} (read-only checkout)')
