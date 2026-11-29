#!/usr/bin/env python3
"""Extract exact line-numbered oracle and candidate snippets for this lane."""
import subprocess
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/hero-session-list-visual')
R = '/Users/devin/repos/deepseek-harness-gpui'
O = Path('/Users/devin/repos/deepseek-harness')
C = '43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'

def numbered(lines, start, end):
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))

def rust_lines(path):
    return subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'], text=True).splitlines()

def write(name, text):
    (ART/'sources'/name).write_text(text)

def rust_excerpt(name, path, ranges):
    lines = rust_lines(path)
    body = f'# git show {C}:{path}\n'
    for start,end in ranges:
        body += f'\n# lines {start}-{end}\n' + numbered(lines,start,end)
    write(name, body)

def oracle_excerpt(name, path, ranges):
    lines = (O/path).read_text().splitlines()
    body = f'# oracle working tree {path}\n'
    for start,end in ranges:
        body += f'\n# lines {start}-{end}\n' + numbered(lines,start,end)
    write(name, body)

rust_excerpt('rust-main-hero-placement.txt','rust/apps/dsh-gpui/src/main.rs',[(19664,19766)])
rust_excerpt('rust-session-row.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',[(1270,1536),(1588,1610),(2741,2766),(2980,3041),(3122,3126)])
rust_excerpt('rust-workspace-row.txt','rust/crates/client/ui-workspace/src/units/u165c/view.rs',[(1895,2165)])
rust_excerpt('rust-hero-helper.txt','rust/crates/client/ui-conversation/src/units/u117c/hero.rs',[(22,80),(160,194)])
rust_excerpt('rust-hero-styles.txt','rust/crates/client/ui-conversation/src/units/u117c/styles.rs',[(111,133)])
rust_excerpt('rust-agent-preset-seat.txt','rust/crates/client/ui-agent-preset/src/units/u154a/views.rs',[(415,586)])
rust_excerpt('rust-agent-preset-seat-style.txt','rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',[(33,47)])
rust_excerpt('rust-core-metrics.txt','rust/crates/client/ui-core/src/layout/metrics.rs',[(1,75)])
oracle_excerpt('oracle-hero-composition.txt',Path('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx'),[(123,147)])
oracle_excerpt('oracle-hero-css.txt',Path('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css'),[(690,710)])
oracle_excerpt('oracle-workspace-chip.txt',Path('packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx'),[(38,60)])
oracle_excerpt('oracle-workspace-chip-css.txt',Path('packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css'),[(152,200)])
oracle_excerpt('oracle-agent-preset-seat.txt',Path('packages/client/ui-agent-preset/src/client/AgentPresetSeat.tsx'),[(162,204)])
oracle_excerpt('oracle-agent-preset-seat-css.txt',Path('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css'),[(1,62),(64,122)])
oracle_excerpt('oracle-session-row.txt',Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),[(294,351),(366,374),(620,678)])
oracle_excerpt('oracle-workspace-row.txt',Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),[(210,258)])
oracle_excerpt('oracle-session-row-css.txt',Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),[(1,16),(253,324),(438,458)])
oracle_excerpt('oracle-flat-list-css.txt',Path('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css'),[(387,400)])
oracle_excerpt('oracle-statedot.txt',Path('packages/client/ui-primitives/src/StateDot.tsx'),[(36,77)])
oracle_excerpt('oracle-statedot-css.txt',Path('packages/client/ui-primitives/src/StateDot.module.css'),[(1,90)])
oracle_excerpt('oracle-time-label.txt',Path('packages/client/ui-primitives/src/relative-time.ts'),[(25,36)])
oracle_excerpt('oracle-sidebar-root-vars.txt',Path('packages/client/ui-sidebar/src/client/SidebarRoot.module.css'),[(9,18)])
oracle_excerpt('oracle-icon-artwork-sizes.txt',Path('packages/client/ui-primitives/src/icons/artwork.ts'),[(35,43)])
write('gpui-0.2.2-hidden-semantics.txt','''# local cargo registry gpui 0.2.2 styled.rs
# /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/styled.rs
55: 
56:     /// Sets the display type of the element to `none`.
57:     /// [Docs](https://tailwindcss.com/docs/display)
58:     fn hidden(mut self) -> Self {
59:         self.style().display = Some(Display::None);
60:         self
61:     }
62: 
# Candidate lock entry: rust/Cargo.lock gpui version 0.2.2 at exact commit.
# Consequence: .hidden() sets Display::None. A group-hover refinement that only
# writes visibility = Visible never restores display, so it cannot reveal the element.
''')
print('extracted')
