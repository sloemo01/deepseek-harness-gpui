#!/usr/bin/env python3
"""Exact-commit static validation for fleet58 lane hero-session-list-visual.

Reads candidate blobs only through `git show <exact-commit>:path`; never uses the mutable
parent checkout for candidate source. Oracle reads the fixed TypeScript oracle checkout.
"""
import datetime, hashlib, json, pathlib, re, subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/hero-session-list-visual')
R = '/Users/devin/repos/deepseek-harness-gpui'
O = pathlib.Path('/Users/devin/repos/deepseek-harness')
C = '725e33f29b3c3e336fa9aade145c7de68d95701b'
PRIOR = '4265dcaee0524760e053106a80a1dab890e3831f'

def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')

def show(path, commit=C):
    return subprocess.check_output(['git','-C',R,'show',f'{commit}:{path}'], text=True)

def blob(path, commit=C):
    return subprocess.check_output(['git','-C',R,'rev-parse',f'{commit}:{path}'], text=True).strip()

def lines_at(text, center, before=8, after=12):
    ls=text.splitlines()
    a=max(1,center-before); b=min(len(ls),center+after)
    return ''.join(f'{i:6d}\t{ls[i-1]}\n' for i in range(a,b+1))

def excerpt_file(path, start, end):
    ls=(O/path).read_text().splitlines()
    return ''.join(f'{i:6d}\t{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))

def first(ls, needle):
    for i,l in enumerate(ls,1):
        if needle in l: return i

def firstafter(ls, needle, after):
    for i,l in enumerate(ls,1):
        if i>=after and needle in l: return i

def write_source(name, text):
    d=ART/'sources'; d.mkdir(parents=True,exist_ok=True)
    (d/name).write_text(text)

main=show('rust/apps/dsh-gpui/src/main.rs'); ml=main.splitlines()
view=show('rust/crates/client/ui-workspace/src/units/u165c/view.rs'); vl=view.splitlines()
hero=show('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
style=show('rust/crates/client/ui-conversation/src/units/u117c/styles.rs')
metrics=show('rust/crates/client/ui-core/src/layout/metrics.rs')
seatstyle=show('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs')
seatview=show('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs')
locales=show('rust/crates/client/ui-workspace/src/units/u163a/locales.rs')
lock=show('rust/Cargo.lock').splitlines()

# Dynamic exact-candidate excerpts.
chip=first(ml,'.child(workspace_chip)')
seat=first(ml,'.child(self.agent_preset_seat.clone())')
close_drawer=first(ml,'fn close_drawer_surface')
escape_key=first(ml,'fn escape_key_down')
refs={
 'main_workspace_chip_child':chip,
 'main_agent_preset_child':seat,
 'main_escape_key_down':escape_key,
 'main_close_drawer_surface':close_drawer,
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
 'workspace_active_gate':first(vl,'if group.contains_current || contains_current_descendant'),
}
write_source('rust-main-hero-placement.txt', lines_at(main, chip, 22, 28))
write_source('rust-main-escape-close-drawer.txt', lines_at(main, escape_key, 3, 12)+'\n'+lines_at(main, close_drawer, 3, 28))
write_source('rust-session-row.txt', lines_at(view, refs['session_actions_hidden'] or 1394, 95, 210))
write_source('rust-workspace-row-actions.txt', lines_at(view, refs['workspace_right_click'] or 1963, 55, 165))
write_source('rust-root-menu-dismissal.txt', lines_at(view, refs['root_right_dismissal'] or 3331, 17, 20))
write_source('rust-time-and-activity.txt', lines_at(view, first(vl,'fn sidebar_time_label') or 273, 8, 70)+'\n'+lines_at(view, refs['running_loading_outline'] or 3015, 20, 40))
write_source('rust-flat-list.txt', lines_at(view, refs['flat_loop'] or 2755, 14, 14))
write_source('rust-view-ring-inset.txt', lines_at(view, refs['view_ring_inset'] or 3124, 3, 5))
write_source('rust-hero-row-helper.txt', lines_at(hero, first(hero.splitlines(),'pub fn render_hero_workspace_row') or 162, 3, 34))
write_source('rust-hero-style-constants.txt', lines_at(style, first(style.splitlines(),'WORKSPACE_ROW_GAP') or 124, 4, 7))
write_source('rust-agent-preset-seat-style.txt', lines_at(seatstyle, first(seatstyle.splitlines(),'ANCHOR_MIN') or 33, 3, 17))
write_source('rust-agent-preset-seat-view.txt', lines_at(seatview, first(seatview.splitlines(),'pub fn agent_preset_seat') or 451, 5, 65))
write_source('rust-core-metrics.txt', lines_at(metrics, first(metrics.splitlines(),'PAINT_INSET') or 51, 5, 20))
gpui_line=next(i for i,l in enumerate(lock,1) if l.strip()=='name = "gpui"')
write_source('rust-gpui-version.txt',''.join(f'{i:6d}\t{lock[i-1]}\n' for i in range(gpui_line,gpui_line+5)))

# Oracle excerpts. These ranges are the exact oracle checkout files and include line numbers.
oracle_files={
 'oracle-hero-composition.txt':('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',118,150),
 'oracle-hero-row-css.txt':('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',686,704),
 'oracle-agent-preset-seat-css.txt':('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css',1,63),
 'oracle-workspace-chip.txt':('packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx',38,66),
 'oracle-project-row-active.txt':('packages/client/ui-workspace/src/client/rows/Rows.tsx',188,238),
 'oracle-session-row-composition.txt':('packages/client/ui-workspace/src/client/rows/Rows.tsx',645,682),
 'oracle-rows-geometry-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',1,20),
 'oracle-project-row-icon-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',128,175),
 'oracle-rows-actions-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',249,325),
 'oracle-icon-button-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',434,462),
 'oracle-flat-list-css.txt':('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css',392,403),
 'oracle-sidebar-root-vars.txt':('packages/client/ui-sidebar/src/client/SidebarRoot.module.css',1,20),
 'oracle-statedot.txt':('packages/client/ui-primitives/src/StateDot.tsx',36,80),
 'oracle-statedot-css.txt':('packages/client/ui-primitives/src/StateDot.module.css',1,86),
 'oracle-relative-time.txt':('packages/client/ui-primitives/src/relative-time.ts',1,45),
 'oracle-context-menu-lifecycle.txt':('packages/client/ui-context-menu/src/client/index.ts',135,175),
 'oracle-menu-escape.txt':('packages/client/ui-primitives/src/Menu.tsx',100,116),
}
for name,(path,a,b) in oracle_files.items(): write_source(name, excerpt_file(pathlib.Path(path),a,b))

# gpui semantics: hidden() is Display::None, so later visibility mutation cannot reveal it.
gpuiroot=pathlib.Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src')
try:
    styled=(gpuiroot/'styled.rs').read_text().splitlines()
    write_source('gpui-0.2.2-hidden-semantics.txt',''.join(f'{i:6d}\t{styled[i-1]}\n' for i in range(51,62)))
    geom=(gpuiroot/'geometry.rs').read_text().splitlines()
    write_source('gpui-0.2.2-radians-semantics.txt',''.join(f'{i:6d}\t{geom[i-1]}\n' for i in range(2493,2499)))
except Exception as e:
    write_source('gpui-semantics-error.txt',str(e)+'\n')

# Locale copy comparison.
oracle_locales=(O/'packages/client/ui-workspace/src/client/locales.ts').read_text()
keys=['time.now','time.minutes','time.hours','time.days','time.months','time.years','time.ago','hover.copied']
en_rust=locales[locales.index('const EN:'):locales.index('const JA:')]
en_oracle=oracle_locales[oracle_locales.index('export const en ='):oracle_locales.index('export const ja =')]
def rustval(k):
    m=re.search(r'\("'+re.escape(k)+r'",\s*"([^"]+)"\)',en_rust); return m.group(1) if m else None
def oracleval(k):
    m=re.search(r"'"+re.escape(k)+r"': '([^']+)'",en_oracle); return m.group(1) if m else None
time_detail={k:{'rust_en':rustval(k),'oracle_en':oracleval(k),'match':rustval(k)==oracleval(k)} for k in keys}

# Exact SVG comparison against oracle artwork template.
artwork=(O/'packages/client/ui-primitives/src/icons/artwork.ts').read_text()
glyphs=['folder-close','folder-open','pin-fill','pin-outline','archive-outline','unarchive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline','new-chat-outline','loading-outline']
icons={}
for glyph in glyphs:
    m=re.search(r"'"+re.escape(glyph)+r"': \{ size: ([0-9]+), svg: strokeWidth => `(.+?)` \}", artwork)
    if not m:
        icons[glyph]={'error':'oracle glyph not found'}; continue
    oracle=m.group(2).replace('${strokeWidth}','1')
    try: rust=show(f'rust/crates/ui-prelude/assets/icons/{glyph}-regular.svg').strip()
    except subprocess.CalledProcessError:
        icons[glyph]={'error':'rust asset missing'}; continue
    icons[glyph]={
      'oracle_default_size':int(m.group(1)),
      'exact_svg_match':rust==oracle,
      'rust_blob':blob(f'rust/crates/ui-prelude/assets/icons/{glyph}-regular.svg'),
      'rust_sha256':hashlib.sha256(rust.encode()).hexdigest(),
      'oracle_sha256':hashlib.sha256(oracle.encode()).hexdigest(),
      'rust_len':len(rust),'oracle_len':len(oracle),
    }

hero_between=''.join(f'{i}: {ml[i-1]}\n' for i in range(chip,seat)) if chip and seat else ''
# Mechanical probes. True values named as *_defective indicate proven oracle mismatch.
res={
 'candidate_commit':C,
 'prior_complete_baseline_commit':PRIOR,
 'generated_at':utc(),
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'line_refs':refs,
 'hero_block_between_chip_and_preset':hero_between,
 'hero_integration_uses_shared_row_helper':'render_hero_workspace_row(' in main,
 'hero_row_closes_before_agent_preset': bool(chip and seat and seat==chip+7),
 'hero_helper_exists_but_not_used':'pub fn render_hero_workspace_row' in hero and 'render_hero_workspace_row(' not in main,
 'hero_helper_wrong_constants':all(x in style for x in ['WORKSPACE_ROW_GAP: f32 = 0.0','WORKSPACE_ROW_MARGIN_TOP: f32 = 0.0','WORKSPACE_ROW_PADDING_LEFT: f32 = 8.0']),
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
 'activity_priority_matches_oracle':all(x in view for x in ['if let Some(pending) = node.pending_interaction','} else if node.running {','} else if let Some(subagents) = subagents.clone() {','if out.is_empty()']),
 'resting_timestamp_pin_composition_matches_oracle':all(x in view for x in ['let trailing_text =','sidebar_time_label','if node.pinned && !node.archived','icon("pin-fill").size(14.0)']),
 'context_menu_data_model_present':all(x in view for x in ['resolve_session_menu(&context, copy)','SessionMenuAction::Pin','SessionMenuAction::Unpin','SessionMenuAction::Rename','SessionMenuAction::Fork','SessionMenuAction::CopySessionId','SessionMenuAction::Archive']),
 'context_menus_independent_no_replacement':all(x in view for x in ['this.session_menu = Some((menu_target.clone(), event.position));','this.workspace_menu = Some((menu_id.clone(), event.position));','cx.stop_propagation();']),
 'context_menu_escape_absent_except_search':view.count('event.keystroke.key == "escape"')==1,
 'shell_escape_handler_closes_drawer_surfaces_not_workspace_menus':'fn close_drawer_surface' in main and 'session_menu' not in main[main.index('fn close_drawer_surface'):main.index('fn start_workspace_session')],
 'shell_escape_handler_refs':{
   'escape_key_down':f'rust/apps/dsh-gpui/src/main.rs:{escape_key}' if escape_key else None,
   'close_drawer_surface':f'rust/apps/dsh-gpui/src/main.rs:{close_drawer}' if close_drawer else None,
 },
 'icons':icons,
}
res['mechanical_passes']={
 'workspace_chip':bool(res['workspace_chip_chevron_12']),
 'agent_preset_seat_internal':bool(res['seat_constants_match_oracle']),
 'time':bool(res['en_time_copy_matches_oracle']),
 'resting_pin_timestamp':bool(res['resting_timestamp_pin_composition_matches_oracle']),
 'activity':bool(res['activity_priority_matches_oracle']),
 'row_geometry_partial_height_radius':bool(res['row_radius_md']),
 'context_data_model':bool(res['context_menu_data_model_present']),
 'icon_artwork_exact':all(v.get('exact_svg_match') for v in icons.values()),
}
# Blob evolution for exact relevant candidate files.
evolution={}
for p in [
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/crates/client/ui-workspace/src/units/u165c/view.rs',
 'rust/crates/client/ui-conversation/src/units/u117c/hero.rs',
 'rust/crates/client/ui-conversation/src/units/u117c/styles.rs',
 'rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',
 'rust/crates/client/ui-agent-preset/src/units/u154a/views.rs',
 'rust/crates/client/ui-core/src/layout/metrics.rs',
 'rust/crates/client/ui-workspace/src/units/u163a/locales.rs',
]:
    try:
      evolution[p]={'prior_blob':blob(p,PRIOR),'candidate_blob':blob(p,C),'unchanged_from_fleet57_baseline':blob(p,PRIOR)==blob(p,C)}
    except Exception as e: evolution[p]={'error':str(e)}
res['source_blob_evolution']=evolution
(ART/'logs').mkdir(parents=True,exist_ok=True)
(ART/'logs/static-mechanical-checks.json').write_text(json.dumps(res,indent=2,sort_keys=True)+'\n')
(ART/'logs/icon-comparison.json').write_text(json.dumps(icons,indent=2,sort_keys=True)+'\n')
(ART/'logs/relevant-source-blob-evolution.json').write_text(json.dumps(evolution,indent=2,sort_keys=True)+'\n')
print(json.dumps(res,indent=2,sort_keys=True))
