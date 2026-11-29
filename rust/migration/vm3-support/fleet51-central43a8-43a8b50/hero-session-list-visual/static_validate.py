#!/usr/bin/env python3
import datetime, hashlib, json, re, subprocess
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/hero-session-list-visual')
R='/Users/devin/repos/deepseek-harness-gpui'
O=Path('/Users/devin/repos/deepseek-harness')
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
F45='94dca89161d346718661593dcac0d0b06be36273'
F50='2af33fae601a4cfcadca2582fa313f4737286564'

def show(commit,path): return subprocess.check_output(['git','-C',R,'show',f'{commit}:{path}'],text=True)
def lines(path): return show(C,path).splitlines()
def blob(commit,path):
    out=subprocess.check_output(['git','-C',R,'ls-tree',commit,path],text=True).split()
    return out[2] if len(out)>=3 else None
def find(ls,needle,start=0):
    for i in range(start,len(ls)):
        if needle in ls[i]: return i+1
    return None
def findre(ls,pat,start=0):
    rx=re.compile(pat)
    for i in range(start,len(ls)):
        if rx.search(ls[i]): return i+1
    return None
main=lines('rust/apps/dsh-gpui/src/main.rs')
view=lines('rust/crates/client/ui-workspace/src/units/u165c/view.rs')
hero=lines('rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
styles=lines('rust/crates/client/ui-conversation/src/units/u117c/styles.rs')
metrics=lines('rust/crates/client/ui-core/src/layout/metrics.rs')
agentv=lines('rust/crates/client/ui-agent-preset/src/units/u154a/views.rs')
agentstyle=lines('rust/crates/client/ui-agent-preset/src/units/u154a/style.rs')
# Hero chain exact geometry.
workspace_child=find(main,'.child(workspace_chip)',19000)
row_start=None
for i in range(workspace_child-1, max(0,workspace_child-40), -1):
    if '.relative()' in main[i-1]: row_start=i; break
agent_line=find(main,'.child(self.agent_preset_seat.clone())',workspace_child)
composer_line=find(main,'.child(self.composer(true',agent_line)
row_chain='\n'.join(main[row_start-1:workspace_child]) if row_start and workspace_child else ''
# Flat loop segment.
flat_start=find(view,'for node in rows {',2740)
flat_segment='\n'.join(view[(flat_start or 1)-1:(flat_start or 1)+25])
# Helper constants.
def const_value(ls,name):
    for line in ls:
        m=re.search(rf'{name}:\s*f32\s*=\s*([0-9.]+)',line)
        if m: return m.group(1)
checks={
 'candidate_commit':C,
 'generated_utc':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'comparison_bases':{'fleet45':F45,'fleet50':F50},
 'blobs':{},
 'hero':{
   'row_start_line':row_start,
   'workspace_chip_line':workspace_child,
   'agent_preset_after_row_close_line':agent_line,
   'composer_after_agent_preset_line':composer_line,
   'integrated_row_gap_2':'.gap(px(2.0))' in row_chain,
   'integrated_row_margin_top_4':'.mt(px(4.0))' in row_chain,
   'integrated_row_padding_left_20':'.pl(px(20.0))' in row_chain,
   'integrated_row_padding_right_16':'.pr(px(16.0))' in row_chain,
   'integrated_row_min_w_zero_in_row_chain':'.min_w_0()' in row_chain,
   'integrated_row_width_full':'.w_full()' in row_chain,
   'integrated_row_flex_wrap':'.flex_wrap()' in row_chain,
   'integrated_row_justify_center':'.justify_center()' in row_chain,
   'helper_accepts_agent_preset_line':find(hero,'agent_preset: Option<AnyElement>'),
   'helper_used_in_main': any('render_hero_workspace_row' in line for line in main),
   'helper_actual_gap':const_value(styles,'WORKSPACE_ROW_GAP'),
   'helper_oracle_gap_2':const_value(styles,'WORKSPACE_ROW_GAP')=='2.0',
 },
 'session_rows':{
   'height_32_line':find(view,'.h(px(ROW_HEIGHT))',1280),
   'unconditional_margin_top_line':find(view,'.mt(px(ROW_GAP))',1280),
   'radius_md_line':find(view,'.rounded(px(radius::MD))',1280),
   'left_padding_focus_ring_inset_line':find(view,'ROW_PADDING - view_ring_inset()',1280),
   'timestamp_fallback_line':find(view,'unwrap_or_else(|| sidebar_time_label',1300),
   'resting_hidden_on_group_hover_line':find(view,'.group_hover(row_group, |style| style.hidden())',1340),
   'passive_pin_14_line':find(view,'.child(icon("pin-fill").size(14.0)',1360),
   'actions_hidden_line':find(view,'actions.hidden().group_hover(row_group',1380),
   'actions_visibility_only_line':find(view,'style.visibility = Some(Visibility::Visible);',1380),
   'session_ellipsis_size16_line':find(view,'.size(16.0)',1400),
   'archive_icon_size14_line':find(view,'.size(14.0)',1460),
   'pin_action_icon_size14_line':find(view,'pin-outline" }).size(14.0)',1500),
   'right_click_context_menu_line':find(view,'MouseButton::Right',1588),
   'flat_loop_start_line':flat_start,
   'flat_loop_has_index_or_first_suppression': bool(re.search(r'enumerate\(\)|index == 0|first',flat_segment)),
 },
 'workspace_rows':{
   'folder_hidden_on_hover_line':find(view,'.group_hover(row_group, |style| style.hidden())',1975),
   'triangle_initial_hidden_line':find(view,'.hidden()',1995),
   'triangle_visibility_only_line':find(view,'style.visibility = Some(Visibility::Visible);',1995),
   'triangle_size16_line':find(view,'.size(px(16.0))',2000),
   'workspace_actions_hidden_line':find(view,'actions = actions.hidden().group_hover(row_group',2025),
   'workspace_actions_visibility_only_line':find(view,'style.visibility = Some(Visibility::Visible);',2035),
   'workspace_ellipsis_size16_line':find(view,'.size(16.0)',2060),
   'workspace_new_chat_size14_line':find(view,'.size(14.0)',2095),
 },
 'activity':{
   'pending_first_line':find(view,'if node.pending_interaction',2970),
   'running_before_completed_line':find(view,'} else if node.running',2970),
   'completed_after_running_line':find(view,'} else if node.completed',2970),
   'running_loading_outline_line':find(view,'icon_asset_path("loading-outline"',2995),
   'running_size10_line':find(view,'.size(px(10.0))',2995),
   'solid_dot_size6_line':find(view,'.size(px(6.0))',3025),
 },
 'geometry_tokens':{
   'sidebar_paint_inset_value':None,
   'paint_inset_used_in_view':'PAINT_INSET' in '\n'.join(view),
   'focus_ring_width_value':None,
   'radius_md_value':None,
   'view_ring_inset_line':find(view,'fn view_ring_inset()',3100),
 },
 'agent_preset_seat':{
   'icon_line':find(agentv,'icon("agent-preset-outline")',430),
   'chip_gap_line':find(agentv,'.gap(px(style::seat::GAP))',470),
   'chip_height_line':find(agentv,'.min_h(px(style::seat::MIN_HEIGHT))',470),
   'chip_min_width_line':find(agentv,'.min_w(px(style::seat::ANCHOR_MIN))',470),
   'chip_max_width_line':find(agentv,'.max_w(px(style::seat::MAX_WIDTH))',470),
   'chevron_line':find(agentv,'chevron-down-outline',480),
   'intro_animation_opacity_only': '.opacity(t)' in '\n'.join(agentv) and 'scale' not in '\n'.join(agentv[450:475]),
 }
}
# Metrics extraction.
mj='\n'.join(metrics)
for key,pat in [('sidebar_paint_inset_value',r'PAINT_INSET:\s*f32\s*=\s*([0-9.]+)'),('focus_ring_width_value',r'RING_WIDTH:\s*f32\s*=\s*([0-9.]+)'),('radius_md_value',r'MD:\s*f32\s*=\s*([0-9.]+)')]:
    m=re.search(pat,mj); checks['geometry_tokens'][key]=m.group(1) if m else None
# Blob comparison.
paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-workspace/src/units/u165c/view.rs','rust/crates/client/ui-conversation/src/units/u117c/hero.rs','rust/crates/client/ui-conversation/src/units/u117c/styles.rs','rust/crates/client/ui-core/src/layout/metrics.rs','rust/crates/client/ui-agent-preset/src/units/u154a/views.rs','rust/crates/client/ui-agent-preset/src/units/u154a/style.rs']
for p in paths:
    checks['blobs'][p]={'fleet45':blob(F45,p),'fleet50':blob(F50,p),'candidate':blob(C,p),'unchanged_since_fleet50':blob(F50,p)==blob(C,p),'unchanged_since_fleet45':blob(F45,p)==blob(C,p)}
# Mechanical icon comparison: regular weight uses oracle stroke 1.
art=(O/'packages/client/ui-primitives/src/icons/artwork.ts').read_text()
icons={}
for name in ['agent-preset-outline','archive-outline','chevron-down-outline','ellipsis-outline','folder-close','folder-open','pin-fill','pin-outline','triangle-right-fill','unarchive-outline']:
    m=re.search(rf"'{re.escape(name)}': \{{ size: (\d+), svg: strokeWidth => `([^`]+)` \}}",art)
    oracle=None; size=None
    if m:
        size=int(m.group(1)); oracle=m.group(2).replace('${strokeWidth}','1')
    try:
        rust=show(C,f'rust/crates/ui-prelude/assets/icons/{name}-regular.svg').strip()
    except subprocess.CalledProcessError:
        rust=None
    icons[name]={'oracle_default_size':size,'exact_svg_match':oracle is not None and rust==oracle,'oracle_len':len(oracle or ''),'rust_len':len(rust or ''),'rust_sha256':hashlib.sha256((rust or '').encode()).hexdigest()}
iconout={'candidate_commit':C,'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),'glyphs':icons}
(ART/'logs/icon-comparison.json').write_text(json.dumps(iconout,indent=2,sort_keys=True)+'\n')
(ART/'logs/static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n')
print(json.dumps({'static_checks':str(ART/'logs/static-checks.json'),'icons_all_exact':all(v['exact_svg_match'] for v in icons.values())},indent=2))
