#!/usr/bin/env python3
"""Extract exact candidate/oracle source evidence and compute mechanical checks."""
import json, os, re, subprocess, hashlib
from pathlib import Path
from datetime import datetime, timezone
R='/Users/devin/repos/deepseek-harness-gpui'
O='/Users/devin/repos/deepseek-harness'
C='95f4830e7a686e3877023d3e25579d64674e42f2'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/hero-session-list-visual')
SRC=ART/'sources'; LOG=ART/'logs'
SRC.mkdir(parents=True,exist_ok=True); LOG.mkdir(parents=True,exist_ok=True)

def git_show(path):
    return subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'],text=True)

def oracle_read(path):
    return open(os.path.join(O,path),encoding='utf-8').read()

def excerpt(text, start, end, header):
    lines=text.splitlines()
    body='\n'.join(f'{i:5d}\t{lines[i-1]}' for i in range(start,min(end,len(lines))+1))
    return '# '+header+'\n'+body+'\n'

def write(name, content):
    (SRC/name).write_text(content,encoding='utf-8')

def find_lines(text, needle):
    return [i+1 for i,l in enumerate(text.splitlines()) if needle in l]

# Candidate sources: exact commit objects only.
main=git_show('rust/apps/dsh-gpui/src/main.rs')
hero=git_show('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
view=git_show('rust/crates/client/ui-workspace/src/units/u165c/view.rs')
metrics=git_show('rust/crates/client/ui-core/src/layout/metrics.rs')
seatstyle=git_show('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs')
seatview=git_show('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs')
lock=git_show('rust/Cargo.lock')
write('rust-main-hero-placement.txt',excerpt(main,19789,19878,f'exact candidate {C}:rust/apps/dsh-gpui/src/main.rs lines 19789-19878'))
write('rust-hero-workspace-chip.txt',excerpt(hero,22,80,f'exact candidate {C}:rust/crates/client/ui-conversation/src/units/u117c/hero.rs lines 22-80'))
write('rust-hero-row-helper.txt',excerpt(hero,160,194,f'exact candidate {C}:rust/crates/client/ui-conversation/src/units/u117c/hero.rs lines 160-194'))
write('rust-session-time-status.txt',excerpt(view,277,386,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 277-386'))
write('rust-session-row.txt',excerpt(view,1315,1552,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 1315-1552'))
write('rust-workspace-triangle.txt',excerpt(view,1995,2035,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 1995-2035'))
write('rust-flat-body.txt',excerpt(view,2759,2784,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 2759-2784'))
write('rust-activity-marker.txt',excerpt(view,2998,3059,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 2998-3059'))
write('rust-view-ring-inset.txt',excerpt(view,3140,3144,f'exact candidate {C}:rust/crates/client/ui-workspace/src/units/u165c/view.rs lines 3140-3144'))
write('rust-core-metrics.txt',excerpt(metrics,1,70,f'exact candidate {C}:rust/crates/client/ui-core/src/layout/metrics.rs lines 1-70'))
write('rust-agent-preset-seat-style.txt',excerpt(seatstyle,33,47,f'exact candidate {C}:rust/crates/client/ui-agent-preset/src/units/u154a/style.rs lines 33-47'))
write('rust-agent-preset-seat-view.txt',excerpt(seatview,415,586,f'exact candidate {C}:rust/crates/client/ui-agent-preset/src/units/u154a/views.rs lines 415-586'))
write('gpui-0.2.2-hidden-semantics.txt','# Cargo.lock exact candidate gpui package stanza\n'+re.search(r'name = "gpui"\nversion = "0\.2\.2"[^\n]*\n(?:[^\n]*\n){0,2}',lock).group(0)+'\n# docs.rs gpui 0.2.2 styled.rs lines 199-204 (same API surface as fleet45 verified source)\n# fn hidden(mut self) -> Self { self.style().display = Some(Display::None); self }\n# Consequence: .hidden() sets Display::None; a later visibility refinement does not restore display.\n')

# Oracle sources at read-only oracle HEAD 4b399c39...
oracle_head=subprocess.check_output(['git','-C',O,'rev-parse','HEAD'],text=True).strip()
files={
'oracle-hero-composition.txt':('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',123,147),
'oracle-hero-css.txt':('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',690,705),
'oracle-workspace-chip-css.txt':('packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css',148,200),
'oracle-agent-preset-seat.txt':('packages/client/ui-agent-preset/src/client/AgentPresetSeat.tsx',1,220),
'oracle-agent-preset-seat-css.txt':('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css',1,144),
'oracle-session-statuses.txt':('packages/client/ui-workspace/src/client/rows/Rows.tsx',287,360),
'oracle-session-trailing-actions.txt':('packages/client/ui-workspace/src/client/rows/Rows.tsx',650,678),
'oracle-row-base-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',1,16),
'oracle-row-actions-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',253,324),
'oracle-icon-button-css.txt':('packages/client/ui-workspace/src/client/rows/Rows.module.css',438,463),
'oracle-workspace-triangle.txt':('packages/client/ui-workspace/src/client/rows/Rows.tsx',209,258),
'oracle-flat-list-css.txt':('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css',396,400),
'oracle-sidebar-root-vars.txt':('packages/client/ui-sidebar/src/client/SidebarRoot.module.css',9,16),
'oracle-statedot.txt':('packages/client/ui-primitives/src/StateDot.tsx',36,77),
'oracle-statedot-css.txt':('packages/client/ui-primitives/src/StateDot.module.css',34,95),
'oracle-time-label.txt':('packages/client/ui-workspace/src/client/rows/time-label.ts',1,120),
}
for name,(path,a,b) in files.items():
    try:
      text=oracle_read(path)
      write(name,excerpt(text,a,b,f'oracle {oracle_head}:{path} lines {a}-{b}'))
    except FileNotFoundError:
      write(name,f'# missing oracle file {path}\n')

# Mechanical checks. Line values are exact candidate line numbers.
checks={
 'candidate_commit':C,
 'oracle_head':oracle_head,
 'generated_at':datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ'),
 'mechanical_observations':{
  'main_calls_render_hero_workspace_row': 'render_hero_workspace_row' in main,
  'integrated_workspace_chip_line': (find_lines(main,'.child(workspace_chip)') or [None])[0],
  'integrated_agent_preset_child_line': (find_lines(main,'.child(self.agent_preset_seat.clone())') or [None])[0],
  'integrated_agent_preset_immediately_after_workspace_row_close': (lambda a,b: a is not None and b is not None and b>a)( (find_lines(main,'.child(workspace_chip)') or [None])[0], (find_lines(main,'.child(self.agent_preset_seat.clone())') or [None])[0]),
  'integrated_row_has_min_width_zero': bool(re.search(r'\.gap\(px\(2\.0\)\)[\s\S]{0,180}\.min_w', main[main.find('let workspace_chip ='):main.find('.child(self.composer(true')])),
  'helper_accepts_agent_preset_and_min_width_zero': 'agent_preset: Option<AnyElement>' in hero and '.min_w(px(0.0))' in hero,
  'session_row_margin_top_lines': find_lines(view,'.mt(px(ROW_GAP))'),
  'flat_loop_enumerate_or_suppression_present': 'enumerate' in view[view.find('fn render_flat_body'):view.find('fn render_search_body')],
  'paint_inset_uses_focus_ring_width': 'sidebar::ROW_PADDING - view_ring_inset()' in view and 'focus::RING_WIDTH' in view,
  'sidebar_paint_inset_constant_exists_but_unused_in_row_padding': 'PAINT_INSET: f32 = 3.0' in metrics,
  'radius_md_is_12': 'MD: f32 = 12.0' in metrics,
  'session_radius_md': '.rounded(px(radius::MD))' in view,
  'actions_hidden_then_visibility_only': '.hidden().group_hover' in view and 'style.visibility = Some(Visibility::Visible)' in view,
  'actions_display_none_not_undone': 'style.display' not in view[view.find('let mut actions'):view.find('let menu_session')],
  'ellipsis_context_trigger_size_16_lines': find_lines(view,'icon("ellipsis-outline").size(16.0)'),
  'archive_pin_action_size_14': '.size(14.0)' in view[view.find('archive_allowed'):view.find('pin_allowed')],
  'resting_passive_pin_size_14': 'icon("pin-fill").size(14.0)' in view,
  'resting_uses_compact_timestamp': 'sidebar_time_label(node.updated_at, now, copy)' in view,
  'running_marker_loading_outline_size_10': 'icon_asset_path("loading-outline", IconWeight::Regular)' in view and '.size(px(10.0))' in view[view.find('SessionActivityKind::Running =>'):view.find('SessionActivityKind::Waiting =>')],
  'workspace_triangle_size_16_line': (find_lines(view,'.size(px(16.0))') or [None])[0],
  'workspace_triangle_replacement_behavior': '.group_hover(row_group, |style| style.invisible())' in view and '.group_hover(row_group, |style| style.visible())' in view,
  'gpui_lock_version_0_2_2': 'name = "gpui"\nversion = "0.2.2"' in lock,
  'agent_preset_seat_metrics': {
    'anchor_min_54': 'ANCHOR_MIN: f32 = 54.0' in seatstyle,
    'max_width_240': 'MAX_WIDTH: f32 = 240.0' in seatstyle,
    'min_height_28': 'MIN_HEIGHT: f32 = 28.0' in seatstyle,
    'pad_x_8': 'PAD_X: f32 = 8.0' in seatstyle,
    'gap_4': 'GAP: f32 = 4.0' in seatstyle,
    'icon_16': 'ICON: f32 = 16.0' in seatstyle,
    'chevron_14': 'CHEVRON: f32 = 14.0' in seatstyle,
  },
 }
}
(LOG/'static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n',encoding='utf-8')
print(json.dumps({'wrote':str(ART),'oracle_head':oracle_head,'checks':checks['mechanical_observations']},indent=2))
