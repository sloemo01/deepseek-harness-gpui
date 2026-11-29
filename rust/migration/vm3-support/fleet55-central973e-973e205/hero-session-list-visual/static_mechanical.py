#!/usr/bin/env python3
import subprocess,pathlib,json,datetime,re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/hero-session-list-visual')
R='/Users/devin/repos/deepseek-harness-gpui'; O=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
def show(path,c=C): return subprocess.check_output(['git','-C',R,'show',f'{c}:{path}'],text=True)
def lines(text): return text.splitlines()
def first(ls,needle):
 for i,l in enumerate(ls,1):
  if needle in l: return i
 return None
def firstafter(ls,needle,after):
 for i,l in enumerate(ls,1):
  if i>=after and needle in l: return i
 return None
main=show('rust/apps/dsh-gpui/src/main.rs'); ml=lines(main)
view=show('rust/crates/client/ui-workspace/src/units/u165c/view.rs'); vl=lines(view)
hero=show('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
style=show('rust/crates/client/ui-conversation/src/units/u117c/styles.rs')
metrics=show('rust/crates/client/ui-core/src/layout/metrics.rs')
seatstyle=show('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs')
seatview=show('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs')
locales=show('rust/crates/client/ui-workspace/src/units/u163a/locales.rs')
oracle_locales=(O/'packages/client/ui-workspace/src/client/locales.ts').read_text()
keys=['time.now','time.minutes','time.hours','time.days','time.months','time.years','time.ago','hover.copied']
en_rust=locales[locales.index('const EN:'):locales.index('const JA:')]
en_oracle=oracle_locales[oracle_locales.index('export const en ='):oracle_locales.index('export const ja =')]
def rustval(k):
 m=re.search(r'\("'+re.escape(k)+r'",\s*"([^"]+)"\)',en_rust); return m.group(1) if m else None
def oracleval(k):
 m=re.search(r"'"+re.escape(k)+r"': '([^']+)'",en_oracle); return m.group(1) if m else None
time_detail={k:{'rust_en':rustval(k),'oracle_en':oracleval(k),'match':rustval(k)==oracleval(k)} for k in keys}
# Exact hero block relation.
chip=first(ml,'.child(workspace_chip)'); seat=first(ml,'.child(self.agent_preset_seat.clone())')
hero_between=''.join(f'{i}: {ml[i-1]}\n' for i in range(chip,seat)) if chip and seat else ''
res={
 'candidate_commit':C,
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'line_refs':{
  'main_workspace_chip_child':chip,
  'main_agent_preset_child':seat,
  'session_actions_hidden':first(vl,'actions.hidden().group_hover'),
  'session_more_icon':first(vl,'icon("ellipsis-outline").size(16.0)'),
  'workspace_chevron_hidden':firstafter(vl,'.hidden()',1900),
  'workspace_triangle':firstafter(vl,'triangle-right-fill',1900),
  'workspace_more_icon':firstafter(vl,'icon("ellipsis-outline").size(16.0)',1900),
  'running_loading_outline':first(vl,'loading-outline'),
  'flat_loop':first(vl,'for node in rows'),
  'view_ring_inset':first(vl,'pub(crate) fn view_ring_inset'),
  'search_only_escape':first(vl,'event.keystroke.key == "escape"'),
  'session_right_click':first(vl,'this.session_menu = Some((menu_target.clone(), event.position));'),
  'workspace_right_click':first(vl,'this.workspace_menu = Some((menu_id.clone(), event.position));'),
  'root_right_dismissal':firstafter(vl,'MouseButton::Right',3300),
 },
 'hero_block_between_chip_and_preset':hero_between,
 'hero_preset_inside_row':False,
 'hero_integration_uses_shared_row_helper':'render_hero_workspace_row(' in main,
 'hero_row_closes_before_agent_preset': seat == chip+7 if chip and seat else None,
 'hero_helper_exists_but_not_used':'pub fn render_hero_workspace_row' in hero and 'render_hero_workspace_row(' not in main,
 'hero_helper_wrong_constants': all(x in style for x in ['WORKSPACE_ROW_GAP: f32 = 0.0','WORKSPACE_ROW_MARGIN_TOP: f32 = 0.0','WORKSPACE_ROW_PADDING_LEFT: f32 = 8.0']),
 'session_actions_hidden_then_visibility_only':'.hidden().group_hover(row_group, |mut style|' in view and 'style.visibility = Some(Visibility::Visible);' in view,
 'session_more_icon_size_16':'icon("ellipsis-outline").size(16.0)' in view,
 'workspace_actions_hidden_then_visibility_only':'actions = actions.hidden().group_hover(row_group, |mut style|' in view,
 'workspace_chevron_hidden_then_visibility_only':'.hidden()\n                        .text_color' in view and 'triangle-right-fill' in view,
 'session_pin_action_size_14':'icon(if pinned { "pin-fill" } else { "pin-outline" }).size(14.0)' in view,
 'resting_pin_size_14':'icon("pin-fill").size(14.0)' in view,
 'running_loading_outline_size_10':'icon_asset_path("loading-outline", IconWeight::Regular)' in view and '.size(px(10.0))' in view,
 'triangle_size_16':'.size(px(16.0))' in view[view.index('triangle-right-fill')-200:view.index('triangle-right-fill')+400],
 'triangle_radians_not_degrees':'Transformation::rotate(radians(' in view,
 'triangle_no_transition_animation':'triangle-right-fill' in view and 'with_animation' not in view[view.index('triangle-right-fill')-300:view.index('triangle-right-fill')+500],
 'row_radius_md':'.rounded(px(radius::MD))' in view,
 'row_padding_uses_focus_ring_inset_not_paint_inset':'sidebar::ROW_PADDING - view_ring_inset()' in view and 'PAINT_INSET' not in view,
 'paint_inset_constant_exists':'PAINT_INSET: f32 = 3.0' in metrics,
 'focus_ring_width_is_2':'RING_WIDTH: f32 = 2.0' in metrics,
 'unconditional_row_margin_top':'.mt(px(ROW_GAP))' in view,
 'flat_loop_has_no_index_or_first_exception':'for node in rows' in view and 'enumerate' not in view[view.index('fn render_flat_body'):view.index('fn render_search_body')],
 'right_click_session_context_present':'this.session_menu = Some((menu_target.clone(), event.position));' in view,
 'right_click_workspace_context_present':'this.workspace_menu = Some((menu_id.clone(), event.position));' in view,
 'workspace_active_ignores_expanded_gate':'if group.contains_current || contains_current_descendant' in view,
 'seat_constants_match_oracle':all(x in seatstyle for x in ['ANCHOR_MIN: f32 = 54.0','MAX_WIDTH: f32 = 240.0','MIN_HEIGHT: f32 = 28.0','PAD_X: f32 = 8.0','GAP: f32 = 4.0','FONT: f32 = 13.0','LINE: f32 = 20.0','ICON: f32 = 16.0','CHEVRON: f32 = 14.0']),
 'workspace_chip_chevron_12':'.size(12.0)' in hero and 'chevron-down-outline' in hero,
 'en_time_copy_detail':time_detail,
 'en_time_copy_matches_oracle':all(v['match'] for v in time_detail.values()),
 'activity_priority_matches_oracle': all(x in view for x in ['if let Some(pending) = node.pending_interaction','} else if node.running {','} else if let Some(subagents) = subagents.clone() {','if out.is_empty()']),
 'resting_timestamp_pin_composition_matches_oracle': all(x in view for x in ['let trailing_text =','sidebar_time_label','if node.pinned && !node.archived','icon("pin-fill").size(14.0)']),
 'context_menu_data_model_present': all(x in view for x in ['resolve_session_menu(&context, copy)','SessionMenuAction::Pin','SessionMenuAction::Unpin','SessionMenuAction::Rename','SessionMenuAction::Fork','SessionMenuAction::CopySessionId','SessionMenuAction::Archive']),
 'context_menus_independent_no_replacement': all(x in view for x in ['this.session_menu = Some((menu_target.clone(), event.position));','this.workspace_menu = Some((menu_id.clone(), event.position));','cx.stop_propagation();']),
 'context_menu_escape_absent_except_search': view.count('event.keystroke.key == "escape"')==1,
 'shell_escape_handler_closes_drawer_surfaces_not_workspace_menus': 'fn close_drawer_surface' in main and 'session_menu' not in main[main.index('fn close_drawer_surface'):main.index('fn start_workspace_session')],
 'shell_escape_handler_refs': {'escape_key_down':'rust/apps/dsh-gpui/src/main.rs:9561-9572','close_drawer_surface':'rust/apps/dsh-gpui/src/main.rs:10662-10686','registration':'rust/apps/dsh-gpui/src/main.rs:20648'},
}
res['mechanical_passes']={
 'workspace_chip': bool(res['workspace_chip_chevron_12']),
 'agent_preset_seat_internal': bool(res['seat_constants_match_oracle']),
 'time': bool(res['en_time_copy_matches_oracle']),
 'resting_pin_timestamp': bool(res['resting_timestamp_pin_composition_matches_oracle']),
 'activity': bool(res['activity_priority_matches_oracle']),
 'row_geometry_partial_height_radius': bool(res['row_radius_md']),
 'context_data_model': bool(res['context_menu_data_model_present']),
}
(ART/'logs/static-mechanical-checks.json').write_text(json.dumps(res,indent=2,sort_keys=True)+'\n')
print(json.dumps(res,indent=2,sort_keys=True))
