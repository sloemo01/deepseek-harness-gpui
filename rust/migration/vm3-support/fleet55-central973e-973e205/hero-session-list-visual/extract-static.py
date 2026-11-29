#!/usr/bin/env python3
import json, subprocess, pathlib, re, hashlib, datetime, os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/hero-session-list-visual')
R='/Users/devin/repos/deepseek-harness-gpui'
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='973e20525b92dc7cd03d9f693c4dac30531dc9eb'

def gitshow(path, commit=C):
    return subprocess.check_output(['git','-C',R,'show',f'{commit}:{path}'],text=True)
def excerpt_lines(lines,start,end):
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def excerpt(text,start,end): return excerpt_lines(text.splitlines(),start,end)
def write(name,text):
    (ART/'sources').mkdir(exist_ok=True)
    (ART/'sources'/name).write_text(text)
def oracle(path,start,end): return excerpt((O/path).read_text(),start,end)
def rust(path,start,end): return excerpt(gitshow(path),start,end)
def find(lines, needle):
    return [i for i,l in enumerate(lines,1) if needle in l]
# Oracle excerpts (oracle HEAD is fixed separately in provenance)
write('oracle-hero-composition.txt', oracle(pathlib.Path('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx'),123,147))
write('oracle-hero-row-css.txt', oracle(pathlib.Path('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css'),690,700))
write('oracle-agent-preset-seat-css.txt', oracle(pathlib.Path('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css'),1,63))
write('oracle-workspace-chip.txt', excerpt((O/'packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx').read_text(),38,66))
write('oracle-project-row-active.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),194,233))
write('oracle-session-status-priority.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),294,351))
write('oracle-session-row-composition.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.tsx'),650,678))
write('oracle-rows-geometry-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),1,16))
write('oracle-project-row-icon-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),132,171))
write('oracle-rows-actions-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),253,324))
write('oracle-icon-button-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/Rows.module.css'),438,458))
write('oracle-flat-list-css.txt', oracle(pathlib.Path('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css'),396,400))
write('oracle-sidebar-root-vars.txt', oracle(pathlib.Path('packages/client/ui-sidebar/src/client/SidebarRoot.module.css'),9,17))
write('oracle-statedot.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.tsx'),36,77))
write('oracle-statedot-css.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.module.css'),1,15)+'\n'+oracle(pathlib.Path('packages/client/ui-primitives/src/StateDot.module.css'),34,83))
write('oracle-relative-time.txt', oracle(pathlib.Path('packages/client/ui-primitives/src/relative-time.ts'),25,36))
art=(O/'packages/client/ui-primitives/src/icons/artwork.ts').read_text().splitlines()
write('oracle-icon-artwork-sizes.txt','\n'.join(f'{i+1:6d}\t{l}' for i,l in enumerate(art) if any(g in l for g in ['folder-close','folder-open','pin-fill','pin-outline','archive-outline','unarchive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline']))+'\n')
# Candidate exact-commit excerpts.
write('rust-main-hero-placement.txt', rust('rust/apps/dsh-gpui/src/main.rs',19664,19752))
write('rust-workspace-chip.txt', rust('rust/crates/client/ui-conversation/src/units/u117c/hero.rs',22,80))
write('rust-hero-row-helper.txt', rust('rust/crates/client/ui-conversation/src/units/u117c/hero.rs',160,194))
write('rust-hero-style-constants.txt', rust('rust/crates/client/ui-conversation/src/units/u117c/styles.rs',120,128))
write('rust-agent-preset-seat-style.txt', rust('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',33,47))
write('rust-agent-preset-seat-view.txt', rust('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs',451,514))
write('rust-session-row.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1288,1610))
write('rust-workspace-row-actions.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1908,2125))
write('rust-time-and-activity.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',273,382)+'\n'+rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',3000,3053))
write('rust-flat-list.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',2741,2766))
write('rust-core-metrics.txt', rust('rust/crates/client/ui-core/src/layout/metrics.rs',51,69))
write('rust-view-ring-inset.txt', rust('rust/crates/client/ui-workspace/src/units/u165c/view.rs',3122,3126))
lock=gitshow('rust/Cargo.lock').splitlines()
gpui_line=next(i for i,l in enumerate(lock,1) if l.strip()=='name = "gpui"')
write('rust-gpui-version.txt',excerpt_lines(lock,gpui_line,gpui_line+4))
styled=pathlib.Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/styled.rs')
write('gpui-0.2.2-hidden-semantics.txt',excerpt(styled.read_text(),35,61))
# Mechanical checks with exact line evidence.
main=gitshow('rust/apps/dsh-gpui/src/main.rs'); ml=main.splitlines()
view=gitshow('rust/crates/client/ui-workspace/src/units/u165c/view.rs'); vl=view.splitlines()
hero=gitshow('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
style=gitshow('rust/crates/client/ui-conversation/src/units/u117c/styles.rs')
metrics=gitshow('rust/crates/client/ui-core/src/layout/metrics.rs')
seatstyle=gitshow('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs')
seatview=gitshow('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs')
def first(lines,needle):
    x=find(lines,needle)
    return x[0] if x else None
def first_after(lines,needle,after):
    x=[i for i in find(lines,needle) if i>=after]
    return x[0] if x else None
checks={
 'candidate_commit':C,
 'extracted_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'line_refs':{
   'main_workspace_chip_child':first(ml,'.child(workspace_chip)'),
   'main_agent_preset_child':first(ml,'.child(self.agent_preset_seat.clone())'),
   'session_actions_hidden':first(vl,'actions.hidden().group_hover'),
   'session_more_icon':first(vl,'icon("ellipsis-outline").size(16.0)'),
   'workspace_more_icon':first_after(vl,'icon("ellipsis-outline").size(16.0)',1900),
   'workspace_chevron_hidden':first_after(vl,'.hidden()',1900),
   'workspace_triangle':first_after(vl,'triangle-right-fill',1900),
   'running_loading_outline':first(vl,'loading-outline'),
   'flat_loop':first(vl,'for node in rows'),
   'view_ring_inset':first(vl,'pub(crate) fn view_ring_inset'),
 },
 'hero_preset_inside_row': False,
 'hero_integration_uses_shared_row_helper': 'render_hero_workspace_row(' in main,
 'hero_row_closes_before_agent_preset': first(ml,'.child(self.agent_preset_seat.clone())') == first(ml,'.child(workspace_chip)')+7,
 'hero_helper_exists_but_not_used': 'pub fn render_hero_workspace_row' in hero and 'render_hero_workspace_row(' not in main,
 'hero_helper_wrong_constants': 'WORKSPACE_ROW_GAP: f32 = 0.0' in style and 'WORKSPACE_ROW_MARGIN_TOP: f32 = 0.0' in style and 'WORKSPACE_ROW_PADDING_LEFT: f32 = 8.0' in style,
 'session_actions_hidden_then_visibility_only': '.hidden().group_hover(row_group, |mut style|' in view and 'style.visibility = Some(Visibility::Visible);' in view,
 'session_more_icon_size_16': 'icon("ellipsis-outline").size(16.0)' in view,
 'workspace_actions_hidden_then_visibility_only': 'actions = actions.hidden().group_hover(row_group, |mut style|' in view,
 'workspace_chevron_hidden_then_visibility_only': '.hidden()\n                        .text_color' in view and 'triangle-right-fill' in view,
 'session_pin_action_size_14': 'icon(if pinned { "pin-fill" } else { "pin-outline" }).size(14.0)' in view,
 'resting_pin_size_14': 'icon("pin-fill").size(14.0)' in view,
 'running_loading_outline_size_10': 'icon_asset_path("loading-outline", IconWeight::Regular)' in view and '.size(px(10.0))' in view,
 'triangle_size_16': '.size(px(16.0))' in view[view.index('triangle-right-fill')-200:view.index('triangle-right-fill')+400],
 'triangle_radians_not_degrees': 'Transformation::rotate(radians(' in view,
 'triangle_no_transition_animation': 'triangle-right-fill' in view and 'with_animation' not in view[view.index('triangle-right-fill')-300:view.index('triangle-right-fill')+500],
 'row_radius_md': '.rounded(px(radius::MD))' in view,
 'row_padding_uses_focus_ring_inset_not_paint_inset': 'sidebar::ROW_PADDING - view_ring_inset()' in view and 'PAINT_INSET' not in view,
 'paint_inset_constant_exists': 'PAINT_INSET: f32 = 3.0' in metrics,
 'focus_ring_width_is_2': 'RING_WIDTH: f32 = 2.0' in metrics,
 'unconditional_row_margin_top': '.mt(px(ROW_GAP))' in view,
 'flat_loop_has_no_index_or_first_exception': 'for node in rows' in view and 'enumerate' not in view[view.index('fn render_flat_body'):view.index('fn render_search_body')],
 'right_click_session_context_present': 'this.session_menu = Some((menu_target.clone(), event.position));' in view,
 'right_click_workspace_context_present': 'this.workspace_menu = Some((menu_id.clone(), event.position));' in view,
 'workspace_active_ignores_expanded_gate': 'if group.contains_current || contains_current_descendant' in view,
 'seat_constants_match_oracle': all(x in seatstyle for x in ['ANCHOR_MIN: f32 = 54.0','MAX_WIDTH: f32 = 240.0','MIN_HEIGHT: f32 = 28.0','PAD_X: f32 = 8.0','GAP: f32 = 4.0','FONT: f32 = 13.0','LINE: f32 = 20.0','ICON: f32 = 16.0','CHEVRON: f32 = 14.0']),
 'workspace_chip_chevron_12': '.size(12.0)' in hero and 'chevron-down-outline' in hero,
}
# Find exact closing relation by indentation/block text, not just line arithmetic.
start=(checks['line_refs']['main_workspace_chip_child'] or 0)-1
end=(checks['line_refs']['main_agent_preset_child'] or 0)-1
checks['hero_block_between_chip_and_preset']=''.join(f'{i}: {ml[i-1]}\n' for i in range(start+1,end+1)) if start and end else ''
(ART/'logs/static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n')
print(json.dumps(checks,indent=2,sort_keys=True))
