#!/usr/bin/env python3
import json, re, subprocess, hashlib, time
from pathlib import Path
R='/Users/devin/repos/deepseek-harness-gpui'
O='/Users/devin/repos/deepseek-harness'
C='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/hero-session-list-visual')
SRC=ART/'sources'; LOGS=ART/'logs'
SRC.mkdir(parents=True,exist_ok=True); LOGS.mkdir(parents=True,exist_ok=True)
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def gitshow(path):
    return subprocess.check_output(['git','-C',R,'show',f'{C}:{path}'],text=True)
def blob(path):
    return subprocess.check_output(['git','-C',R,'rev-parse',f'{C}:{path}'],text=True).strip()
def excerpt(path, start, end, outname, rust=True):
    text=gitshow(path) if rust else open(Path(O)/path).read()
    lines=text.splitlines()
    body=''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
    (SRC/outname).write_text(f'# {"rust candidate" if rust else "TypeScript oracle"} {path}:{start}-{end}\n'+body)
def line_of(text, needle, start=1):
    for n,line in enumerate(text.splitlines(),1):
        if n>=start and needle in line: return n
    return None
# Candidate excerpts
excerpt('rust/crates/client/ui-conversation/src/units/u117c/hero.rs',22,80,'rust-workspace-chip.txt')
excerpt('rust/crates/client/ui-conversation/src/units/u117c/hero.rs',160,194,'rust-hero-row-helper.txt')
excerpt('rust/apps/dsh-gpui/src/main.rs',19788,19875,'rust-main-hero-placement.txt')
excerpt('rust/crates/client/ui-conversation/src/units/u117c/styles.rs',112,129,'rust-hero-style-constants.txt')
excerpt('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs',33,47,'rust-agent-preset-seat-style.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',270,308,'rust-time-label.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',317,386,'rust-session-statuses.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1290,1552,'rust-session-row.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',1995,2035,'rust-workspace-triangle.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',2759,2784,'rust-flat-body.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',2998,3059,'rust-activity-marker.txt')
excerpt('rust/crates/client/ui-workspace/src/units/u165c/view.rs',3140,3144,'rust-view-ring-inset.txt')
excerpt('rust/crates/client/ui-core/src/layout/metrics.rs',51,69,'rust-core-metrics.txt')
# Oracle excerpts
excerpt('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',123,147,'oracle-hero-composition.txt',False)
excerpt('packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',673,710,'oracle-hero-css.txt',False)
excerpt('packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx',27,62,'oracle-workspace-chip.txt',False)
excerpt('packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css',148,200,'oracle-workspace-chip-css.txt',False)
excerpt('packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css',1,63,'oracle-agent-preset-seat-css.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.tsx',650,678,'oracle-session-trailing-actions.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.module.css',253,324,'oracle-row-actions-css.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.module.css',438,463,'oracle-icon-button-css.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.tsx',294,351,'oracle-session-statuses.txt',False)
excerpt('packages/client/ui-primitives/src/StateDot.tsx',36,77,'oracle-statedot.txt',False)
excerpt('packages/client/ui-primitives/src/StateDot.module.css',1,83,'oracle-statedot-css.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.tsx',210,245,'oracle-workspace-triangle.txt',False)
excerpt('packages/client/ui-primitives/src/icons/artwork.ts',36,46,'oracle-icon-artwork-sizes.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/Rows.module.css',1,16,'oracle-row-base-css.txt',False)
excerpt('packages/client/ui-sidebar/src/client/SidebarRoot.module.css',1,20,'oracle-sidebar-root-vars.txt',False)
excerpt('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css',390,400,'oracle-flat-list-css.txt',False)
# Mechanical checks
view=gitshow('rust/crates/client/ui-workspace/src/units/u165c/view.rs')
hero=gitshow('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
main=gitshow('rust/apps/dsh-gpui/src/main.rs')
metrics=gitshow('rust/crates/client/ui-core/src/layout/metrics.rs')
checks={
 'candidate_commit':C,
 'generated_at':utc(),
 'blob_identity_vs_fleet45':{},
 'mechanical_observations':{}
}
for p in ['rust/crates/client/ui-workspace/src/units/u165c/view.rs','rust/crates/client/ui-core/src/layout/metrics.rs','rust/crates/client/ui-conversation/src/units/u117c/hero.rs','rust/apps/dsh-gpui/src/main.rs']:
    try: old=subprocess.check_output(['git','-C',R,'rev-parse',f'94dca89161d346718661593dcac0d0b06be36273:{p}'],text=True).strip()
    except subprocess.CalledProcessError: old=None
    new=blob(p)
    checks['blob_identity_vs_fleet45'][p]={'fleet45':old,'candidate':new,'identical':old==new}
hero_segment='\n'.join(main.splitlines()[19801:19875])
obs=checks['mechanical_observations']
obs['integrated_hero_workspace_chip_before_menu']= '.child(workspace_chip)' in hero_segment
obs['integrated_hero_row_closes_before_agent_preset']= hero_segment.find('.child(self.agent_preset_seat.clone())') > hero_segment.find('.child(workspace_chip)') and hero_segment.find('.child(self.composer(true') > hero_segment.find('.child(self.agent_preset_seat.clone())')
obs['integrated_hero_agent_preset_inside_workspace_row']= bool(re.search(r'\.child\(workspace_chip\)[\s\S]{0,500}\.child\(self\.agent_preset_seat\.clone\(\)\)[\s\S]{0,200}\.child\(self\.composer',hero_segment)) and hero_segment.find('.child(self.agent_preset_seat.clone())') < hero_segment.find('})\n')
# Explicit simpler structural fact: seat is a sibling child of outer stack because row chain closes at line 19871.
obs['integrated_agent_preset_line']=line_of(main,'.child(self.agent_preset_seat.clone())',19780)
obs['integrated_workspace_chip_line']=line_of(main,'.child(workspace_chip)',19780)
obs['integrated_workspace_row_close_line']=19871
obs['integrated_hero_row_min_width_zero_present']='.min_w_0()' in '\n'.join(main.splitlines()[19855:19871])
obs['hero_helper_accepts_agent_preset']='agent_preset: Option<AnyElement>' in hero
obs['hero_helper_used_by_main']='render_hero_workspace_row' in main
obs['actions_hidden_then_visibility_only']= '.when(!menu_open, |actions|' in view and 'actions.hidden().group_hover' in view and 'style.visibility = Some(Visibility::Visible)' in view
obs['ellipsis_context_trigger_size_px']=16.0 if '.child(icon("ellipsis-outline").size(16.0))' in view else None
obs['archive_pin_action_size_14']= '.size(14.0)' in view
obs['running_marker_loading_outline_size_10']= '.path(icon_asset_path("loading-outline", IconWeight::Regular))' in view and '.size(px(10.0))' in view
obs['workspace_triangle_size_px']=16.0 if '.path(icon_asset_path("triangle-right-fill", IconWeight::Regular))' in view and '.size(px(16.0))' in view else None
obs['paint_inset_modeled_as_focus_ring_width']= 'dsh_ui_prelude::metrics::focus::RING_WIDTH' in view and 'pub const RING_WIDTH: f32 = 2.0' in metrics
obs['oracle_paint_inset_px']=3.0 if 'PAINT_INSET: f32 = 3.0' in metrics else None
obs['session_row_margin_top_every_row_line']=line_of(view,'.mt(px(ROW_GAP))',1290)
obs['flat_render_loop_suppression_present']= bool(re.search(r'for \(index, node\)|enumerate\(\).*render_session_row',view))
obs['resting_uses_compact_timestamp']='sidebar_time_label(node.updated_at, now, copy)' in view
obs['resting_passive_pin_size_14']='icon("pin-fill").size(14.0)' in view
obs['session_radius_md']= '.rounded(px(radius::MD))' in view
obs['radius_md_value_px']=12.0 if 'pub const MD: f32 = 12.0' in metrics else None
(LOGS/'static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n')
# Exact SVG comparison
glyphs=['folder-close','folder-open','pin-fill','pin-outline','archive-outline','unarchive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline']
text=open(Path(O)/'packages/client/ui-primitives/src/icons/artwork.ts').read()
out={}
for glyph in glyphs:
    m=re.search(r"'"+re.escape(glyph)+r"': \{ size: ([0-9]+), svg: strokeWidth => `(.+?)` \}", text)
    if not m:
        out[glyph]={'error':'oracle glyph not found'}; continue
    oracle=m.group(2).replace('${strokeWidth}','1')
    p=f'rust/crates/ui-prelude/assets/icons/{glyph}-regular.svg'
    try: rust=gitshow(p).strip(); rb=blob(p)
    except subprocess.CalledProcessError:
        out[glyph]={'error':'rust asset missing'}; continue
    out[glyph]={'oracle_default_size':int(m.group(1)),'exact_svg_match':rust==oracle,'rust_blob':rb,'rust_len':len(rust),'oracle_len':len(oracle)}
(LOGS/'icon-comparison.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps({'written':str(ART),'checks':len(obs),'icons':len(out)},sort_keys=True))
