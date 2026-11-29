#!/usr/bin/env python3
import json, subprocess, pathlib, re, hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/hero-session-list-visual')
R='/Users/devin/repos/deepseek-harness-gpui'
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='c9ff5b7565c004d124b2c523119c712b01256938'

def gitshow(path):
    return subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'],text=True)

def excerpt(text,start,end):
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))

def write(name, text):
    (ART/'sources'/name).write_text(text)

def oracle(path,start,end):
    return excerpt((O/path).read_text(),start,end)

def rust(path,start,end):
    return excerpt(gitshow(path),start,end)

# Exact source excerpts used by the matrix.
write('oracle-hero-composition.txt', oracle(pathlib.Path('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx'),123,147))
write('oracle-hero-row-css.txt', oracle(pathlib.Path('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css'),690,700))
write('oracle-agent-preset-seat-css.txt', oracle(pathlib.Path('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css'),1,63))
write('oracle-rows-composition.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),228,258)+'\n'+oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),294,351)+'\n'+oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),650,678))
write('oracle-rows-geometry-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),1,16))
write('oracle-rows-actions-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),253,324))
write('oracle-icon-button-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),438,458))
write('oracle-flat-list-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css'),396,400))
write('oracle-sidebar-root-vars.txt', oracle(pathlib.Path('packages/client/ui-sidebar/src/client/SidebarRoot.module.css'),1,20))
write('oracle-statedot.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.tsx'),36,77))
write('oracle-statedot-css.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.module.css'),1,15)+'\n'+oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.module.css'),34,66))
write('oracle-relative-time.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/relative-time.ts'),25,36))
write('oracle-icon-artwork-sizes.txt', '\n'.join(f'{i+1:6d}\t{l}' for i,l in enumerate((O/'packages/client/ui-primitives/src/icons/artwork.ts').read_text().splitlines()) if any(g in l for g in ['folder-close','pin-fill','archive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline']))+'\n')

write('rust-main-hero-placement.txt', rust('rust/apps/dsh-gpui/src/main.rs',19680,19765))
write('rust-hero-row-helper.txt', rust('rust/crates/client/ui-conversation/src/units/u117c/hero.rs',160,194))
write('rust-hero-style-constants.txt', rust('rust/crates/client/ui-conversation/src/units/u117c/styles.rs',111,133))
write('rust-agent-preset-seat-style.txt', rust('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',17,47))
write('rust-agent-preset-seat-view.txt', rust('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs',451,514))
write('rust-session-row.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1280,1610))
write('rust-workspace-row-actions.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1904,2145))
write('rust-time-and-activity.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',273,381)+'\n'+rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',2980,3041))
write('rust-flat-list.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',2741,2766))
write('rust-core-metrics.txt', rust('rust/crates/client/ui-core/src/layout/metrics.rs',3,12)+'\n'+rust('rust/crates/client/ui-core/src/layout/metrics.rs',51,69))
lock=gitshow('rust/Cargo.lock')
write('rust-gpui-version.txt','Cargo.lock exact candidate gpui package entry:\n'+excerpt(lock,8048,8052))
gpui=pathlib.Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/styled.rs')
write('gpui-0.2.2-hidden-semantics.txt',excerpt(gpui.read_text(),56,61))

view=gitshow('rust/crates/client/ui-workspace/src/units/u165c/view.rs')
main=gitshow('rust/apps/dsh-gpui/src/main.rs')
# Mechanical checks: booleans are intentionally exact source-pattern checks, not visual guesses.
checks={
 'candidate_commit':C,
 'hero_row_closes_before_agent_preset': '.child(self.agent_preset_seat.clone())' in main and main.index('.child(self.agent_preset_seat.clone())')>main.index('.child(workspace_chip)'),
 'hero_row_has_min_w0_near_integration': '.min_w_0()' in main[main.index('.child(workspace_chip)')-1000:main.index('.child(workspace_chip)')+1000],
 'session_actions_hidden_then_visibility_only': '.hidden().group_hover(row_group, |mut style|' in view and 'style.visibility = Some(Visibility::Visible);' in view,
 'session_more_icon_size_16': 'icon("ellipsis-outline").size(16.0)' in view,
 'session_pin_action_size_14': 'icon(if pinned { "pin-fill" } else { "pin-outline" }).size(14.0)' in view,
 'resting_pin_size_14': 'icon("pin-fill").size(14.0)' in view,
 'running_loading_outline_size_10': '.path(icon_asset_path("loading-outline", IconWeight::Regular))' in view and '.size(px(10.0))' in view,
 'triangle_size_16': '.path(icon_asset_path("triangle-right-fill", IconWeight::Regular))' in view and '.size(px(16.0))' in view,
 'row_radius_md': '.rounded(px(radius::MD))' in view,
 'row_padding_uses_ring_inset': 'sidebar::ROW_PADDING - view_ring_inset()' in view,
 'paint_inset_constant_exists_but_not_used_in_row_padding': 'PAINT_INSET' in gitshow('rust/crates/client/ui-core/src/layout/metrics.rs') and 'PAINT_INSET' not in view,
 'unconditional_row_margin_top': '.mt(px(ROW_GAP))' in view,
 'flat_loop_enumerates_rows': 'for (index, node) in rows' in view or 'rows.iter().enumerate()' in view,
 'right_click_session_context_present': 'MouseButton::Right' in view and 'this.session_menu = Some((menu_target.clone(), event.position));' in view,
 'right_click_workspace_context_present': 'this.workspace_menu = Some((menu_id.clone(), event.position));' in view,
}
(ART/'logs/static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n')
print(json.dumps(checks,indent=2,sort_keys=True))
