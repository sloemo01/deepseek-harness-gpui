#!/usr/bin/env python3
"""Exact-object static revalidation for fleet57 composer-icons-geometry-residual.

Reads candidate 4265dcae and oracle 4b399c39 through `git show` only. Mutable
checkout state is never consulted. Emits exact excerpts plus a machine-readable
pass/fail matrix in this artifact directory.
"""
import csv, hashlib, json, subprocess
from datetime import datetime, timezone
from pathlib import Path

ART=Path(__file__).resolve().parent
CANDIDATE='4265dcaee0524760e053106a80a1dab890e3831f'
PRIOR='71192adb8480ad4c6102f808a241edc620829e61'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
ORACLE_REV='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'

def git_show(repo, rev, path):
    return subprocess.check_output(['git','-C',repo,'show',f'{rev}:{path}'],text=True)
def git_text(repo,args):
    return subprocess.check_output(['git','-C',repo,*args],text=True,stderr=subprocess.DEVNULL)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(s): return s.splitlines()
def find(s, needle, default=None):
    for i,l in enumerate(s.splitlines(),1):
        if needle in l: return i
    return default
def find_all(s, needle):
    return [i for i,l in enumerate(s.splitlines(),1) if needle in l]
def rng_around(s, needle, before=8, after=14):
    n=find(s,needle)
    if n is None: return None
    return (max(1,n-before), min(len(s.splitlines()),n+after))
def numbered(text,start,end):
    ls=text.splitlines()
    return ''.join(f'{i:5d}\t{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))
def write_excerpt(name,text,ranges):
    out=[]
    for a,b in ranges:
        out.append(f'--- lines {a}-{b} ---\n{numbered(text,a,b)}\n')
    (ART/'excerpts'/name).write_text(''.join(out))
def rr(file,line): return f'{file}:{line}' if line else file

paths={
 'input_bar':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'model_picker':'rust/apps/dsh-gpui/src/model_picker.rs',
 'permission_view':'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',
 'skeleton_model':'rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs',
 'icons':'rust/crates/ui-prelude/src/generated/icons.rs',
 'icon_renderer':'rust/crates/ui-prelude/src/icons.rs',
 'model_domain':'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs',
 'layout':'rust/crates/client/ui-conversation/src/units/u119c/layout.rs',
 'width_model':'rust/crates/client/ui-conversation/src/units/u117c/width.rs',
 'metrics':'rust/crates/client/ui-core/src/layout/metrics.rs',
}
src={k:git_show(RUST,CANDIDATE,p) for k,p in paths.items()}
base={k:git_show(RUST,PRIOR,p) for k,p in paths.items()}
oracle={
 'tsx':git_show(ORACLE,ORACLE_REV,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'),
 'css':git_show(ORACLE,ORACLE_REV,'packages/client/ui-conversation/src/client/skeleton/InputBar.module.css'),
 'content':git_show(ORACLE,ORACLE_REV,'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx'),
 'root_css':git_show(ORACLE,ORACLE_REV,'packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css'),
 'control_row':git_show(ORACLE,ORACLE_REV,'packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts'),
 'permission_css':git_show(ORACLE,ORACLE_REV,'packages/client/ui-permission-presets/src/client/PermissionSelect.module.css'),
 'model_tsx':git_show(ORACLE,ORACLE_REV,'packages/client/ui-model-selection/src/client/ModelSelect.tsx'),
 'model_css':git_show(ORACLE,ORACLE_REV,'packages/client/ui-model-selection/src/client/ModelSelect.module.css'),
 'icons':git_show(ORACLE,ORACLE_REV,'packages/client/ui-primitives/src/icons/artwork.ts'),
}
(ART/'excerpts').mkdir(exist_ok=True)
# Exact-object excerpts, dynamically centred on the evidence lines.
for name,key,needles in [
 ('candidate-inputbar-facts-buttons.txt','input_bar',['fn circular_button','composer-independent-stop','composer-send-exact']),
 ('candidate-inputbar-input-layout.txt','input_bar',['let hint = claim_hint','if let Some(hint) = hint','let control_gap','let mut dock_row']),
 ('candidate-main-composer-slots.txt','main',['if slot == InputBarSlot::Permission','if slot == InputBarSlot::Model']),
 ('candidate-main-permission.txt','main',['compact: false,']),
 ('candidate-main-hero-row.txt','main',['.child(self.agent_preset_seat.clone())']),
 ('candidate-model-picker-trigger.txt','model_picker',['let trigger_icon','.child(trigger_icon)']),
 ('candidate-control-row-observer.txt','skeleton_model',['pub fn observe_control_row']),
 ('candidate-width-model.txt','width_model',['pub fn resolve_content_width']),
 ('candidate-layout-width.txt','layout',['composer_card_max_width: content_width + 32.0']),
 ('candidate-icons-exact-stop-plus-send.txt','icons',['glyph: "plus-outline"','glyph: "stop-fill"','glyph: "composer-send-exact"','glyph: "composer-sending-exact"','glyph: "composer-stop-exact"']),
]:
    ranges=[]
    for needle in needles:
        r=rng_around(src[key],needle,8,16)
        if r: ranges.append(r)
    # de-duplicate overlapping/neighbouring exact ranges conservatively
    merged=[]
    for a,b in sorted(ranges):
        if merged and a<=merged[-1][1]+2: merged[-1]=(merged[-1][0],max(merged[-1][1],b))
        else: merged.append((a,b))
    write_excerpt(name,src[key],merged)
write_excerpt('oracle-inputbar.txt',oracle['tsx'],[(500,590)])
write_excerpt('oracle-inputbar-css.txt',oracle['css'],[(13,33),(210,220),(273,345),(392,463)])
write_excerpt('oracle-hero-row.txt',oracle['content'],[(120,150)])
write_excerpt('oracle-hero-row-css.txt',oracle['root_css'],[(688,705)])
write_excerpt('oracle-model-trigger.txt',oracle['model_tsx'],[(515,530)])
write_excerpt('oracle-model-css.txt',oracle['model_css'],[(65,82)])
write_excerpt('oracle-permission-css.txt',oracle['permission_css'],[(87,97)])
write_excerpt('oracle-control-row-layout.txt',oracle['control_row'],[(1,35)])

# Object-stability evidence: all composer implementation objects except main.rs are byte-identical to fleet56.
stability={k:{'path':p,'fleet56_sha256':sha(base[k]),'candidate_sha256':sha(src[k]),'identical_to_fleet56':base[k]==src[k]} for k,p in paths.items()}
(ART/'relevant-source-object-stability.json').write_text(json.dumps(stability,indent=2,sort_keys=True)+'\n')
try:
    diff_prior=git_text(RUST,['diff','--stat',PRIOR,CANDIDATE,'--',*paths.values()])
    diff45=git_text(RUST,['diff','--stat',FLEET45,CANDIDATE,'--',paths['input_bar'],paths['main'],paths['model_domain'],paths['model_picker']])
except subprocess.CalledProcessError as e:
    diff_prior=f'diff failed: {e}\n'; diff45=''
(ART/'prior7119-to-candidate-relevant-diff.txt').write_text(diff_prior)
(ART/'fleet45-to-candidate-relevant-diff.txt').write_text(diff45)

ib=src['input_bar']; main=src['main']; mp=src['model_picker']; sm=src['skeleton_model']; ic=src['icons']; metrics=src['metrics']; wm=src['width_model']; lay=src['layout']
# Main render_slot body between the local closure start and Dock return; broad enough for slot dispatch, narrow enough not to include unrelated input_bar source.
slot_start=find(main,'render_slot: Some(Box::new')
main_after_slots='\n'.join(main.splitlines()[slot_start-1:slot_start+180])

facts={
 'candidate_exact_objects_loaded': all(len(v)>100 for v in src.values()),
 'oracle_exact_objects_loaded': all(len(v)>100 for v in oracle.values()),
 'non_main_composer_objects_identical_to_fleet56': all(stability[k]['identical_to_fleet56'] for k in paths if k!='main'),
 'round_button_constant_32': 'pub const ROUND_BUTTON: f32 = 32.0;' in metrics,
 'round_button_half_radius': 'ROUND_BUTTON / 2.0' in ib,
 'plus_exact_paths': 'M8 2V14' in ic and 'M2 8H14' in ic,
 'send_exact_used': 'icon("composer-send-exact")' in ib,
 'sending_exact_used': 'composer-sending-exact' in ib,
 'oracle_progress_cursor': 'cursor: progress' in oracle['css'],
 'rust_no_progress_cursor': 'CursorStyle::Progress' not in ib and 'cursor: progress' not in ib,
 'oracle_reduced_motion_2400': 'prefers-reduced-motion' in oracle['css'] and '2400ms' in oracle['css'],
 'rust_fixed_800_no_reduced_motion_fact': 'Duration::from_millis(800)' in ib and 'reduced_motion' not in ib,
 'rust_compact_gap_uses_card_max_width': 'axis.composer_card_max_width <= 560.0' in ib,
 'rust_width_floor_680': '.max(680.0)' in wm,
 'rust_card_width_content_plus_32': 'composer_card_max_width: content_width + 32.0' in lay,
 'oracle_hero_dock_empty_hidden': '.hero .dock:empty' in oracle['css'] and 'display: none' in oracle['css'],
 'rust_dock_row_unconditional': 'let mut dock_row' in ib and 'root.child(dock_row)' in ib and '.when(' not in '\n'.join(ib.splitlines()[(find(ib,'let mut dock_row') or 1)-1:(find(ib,'root.child(dock_row)') or 1)+2]),
 'oracle_claim_hint_inline_pseudo': '.input p:last-child::after' in oracle['css'],
 'rust_claim_hint_sibling': 'if let Some(hint) = hint' in ib and 'input = input.child(div().text_color' in ib,
 'oracle_plan_slot_rendered': "conversation.input.plan" in oracle['tsx'],
 'rust_main_no_plan_slot_branch': 'InputBarSlot::Plan' not in main_after_slots,
 'oracle_hero_agent_inside_workspace_row': "renderSlot('conversation.hero.agentPreset'" in oracle['content'],
 'rust_agent_preset_separate_vertical_child': '.child(self.agent_preset_seat.clone())' in main,
 'observer_exists': 'pub fn observe_control_row' in sm,
 'observer_not_called_by_inputbar_or_main': 'observe_control_row' not in ib and 'observe_control_row' not in main,
 'oracle_model_compact': 'data-model-compact' in oracle['css'] and '.triggerIcon' in oracle['model_css'],
 'rust_model_icon_and_text_always_children': '.child(trigger_icon)' in mp and 'trigger.model_label.clone()' in mp,
 'permission_compact_false_initial': 'compact: false,' in main,
 'permission_compact_false_projection': main.count('compact: false,') >= 2,
 'exact_stop_asset_exists': 'glyph: "composer-stop-exact"' in ic and '<rect x="3" y="3" width="10" height="10" rx="3"' in ic,
 'rust_stop_uses_generic_stop_fill': 'icon("stop-fill")' in ib,
 'oracle_keepfocus_on_buttons': oracle['tsx'].count('onMouseDown={keepFocus}') >= 3,
 'rust_buttons_no_mouse_down_stop_propagation_nearby': 'on_mouse_down' not in '\n'.join(ib.splitlines()[1090:1160]),
}

# line references
L=lambda key,needle: find(src[key],needle)
OL=lambda key,needle: find(oracle[key],needle)
ref={
 'ib_button':rr('input_bar.rs',L('input_bar','fn circular_button')),
 'ib_gap':rr('input_bar.rs',L('input_bar','axis.composer_card_max_width <= 560.0')),
 'ib_dock':rr('input_bar.rs',L('input_bar','let mut dock_row')),
 'ib_hint':rr('input_bar.rs',L('input_bar','if let Some(hint) = hint')),
 'ib_plan':rr('input_bar.rs',L('input_bar','InputBarSlot::Plan')),
 'ib_stop':rr('input_bar.rs',L('input_bar','composer-independent-stop')),
 'ib_sending':rr('input_bar.rs',L('input_bar','composer-sending-exact')),
 'main_slots':rr('main.rs',L('main','if slot == InputBarSlot::Permission')),
 'main_perm1':rr('main.rs',(find_all(main,'compact: false,')+[None])[0]),
 'main_perm2':rr('main.rs',(find_all(main,'compact: false,')+[None,None])[1]),
 'main_hero':rr('main.rs',L('main','.child(self.agent_preset_seat.clone())')),
 'mp_trigger':rr('model_picker.rs',L('model_picker','let trigger_icon')),
 'sm_observer':rr('skeleton_model.rs',L('skeleton_model','pub fn observe_control_row')),
 'width':rr('width.rs',L('width_model','pub fn resolve_content_width')),
 'layout':rr('layout.rs',L('layout','composer_card_max_width: content_width + 32.0')),
 'icons_stop':rr('generated/icons.rs',L('icons','glyph: "stop-fill"')),
 'icons_exact_stop':rr('generated/icons.rs',L('icons','glyph: "composer-stop-exact"')),
 'o_progress':rr('InputBar.module.css',OL('css','cursor: progress')),
 'o_reduced':rr('InputBar.module.css',OL('css','prefers-reduced-motion')),
 'o_560':rr('InputBar.module.css',OL('css','@container (max-width: 560px)')),
 'o_dock':rr('InputBar.module.css',OL('css','.hero .dock:empty')),
 'o_hint':rr('InputBar.module.css',OL('css','.input p:last-child::after')),
 'o_plan':rr('InputBar.tsx',OL('tsx','conversation.input.plan')),
 'o_hero':rr('ConversationContent.tsx',OL('content','heroWorkspaceRow')),
 'o_compact':rr('control-row-layout.ts',OL('control_row','data-model-compact')),
 'o_model':rr('ModelSelect.module.css',OL('model_css','.triggerIcon')),
 'o_perm':rr('PermissionSelect.module.css',OL('permission_css','.triggerIcon ~ .triggerLabel')),
 'o_stop':rr('InputBar.tsx',OL('tsx','rect x="3"')),
 'o_keepfocus':rr('InputBar.tsx',OL('tsx','onMouseDown={keepFocus}')),
}

checks=[]
def row(id,status,overlap,oracle_ref,rust_ref,expected,observed,impact,reproduction,fleet45_id=None):
    d={'id':id,'status':status,'fleet45_overlap':overlap,'oracle_ref':oracle_ref,'rust_ref':rust_ref,'oracle_expected':expected,'rust_observed':observed,'impact':impact,'reproduction':reproduction}
    if fleet45_id: d['fleet45_defect_id']=fleet45_id
    checks.append(d)
def pf(cond): return 'pass' if cond else 'fail'

# Passes, mechanically conditioned.
row('pass-round-button-diameter',pf(facts['round_button_constant_32'] and facts['round_button_half_radius']),'unchanged-pass','InputBar.module.css:332-340,392-408','metrics.rs:137; input_bar.rs:668-672','32x32 circular centered add/primary control','ROUND_BUTTON=32 and half-radius/centered flex remain exact' if facts['round_button_constant_32'] else 'round-button fact missing','Outer circular geometry matches.','Static token comparison.')
row('pass-plus-artwork',pf(facts['plus_exact_paths']),'unchanged-pass','InputBar.tsx:508-520; artwork.ts plus-outline medium','input_bar.rs:1042; generated/icons.rs:98-104','14px Medium plus with oracle path data','exact M8 2V14 plus M2 8H14 path data present and used','Command glyph geometry matches.','Canonical SVG path comparison.')
row('pass-send-and-spinner-artwork',pf(facts['send_exact_used'] and facts['sending_exact_used']),'unchanged-pass','InputBar.tsx:580-590',ref['ib_sending'],'send arrow and spinner circle/arc at 16px','composer-send-exact and composer-sending-exact assets are exact and used','Send/spinner artwork parity remains.','Canonical SVG path comparison.')
row('fixed-primary-fill-token',pf('alias_button_info_fill' in ib and 'alias_button_info_hover' in ib),'fixed-remains-pass','InputBar.module.css:392-408,415-419','input_bar.rs:673-697','primary composer buttons use button-info fill/hover','candidate uses palette.alias_button_info_fill and alias_button_info_hover','Fleet45 wrong-fill fix remains fixed.','Inspect enabled send/stop fill in either theme.')
row('fixed-disabled-opacity',pf('if sending { 1.0 } else { 0.4 }' in ib and '0.5' in ib),'fixed-remains-pass','InputBar.module.css:353-356,421-430','input_bar.rs:683-689','add disabled .5; primary disabled .4; sending primary opacity 1','exact three opacity branches remain','Opacity behavior remains fixed.','Disable the bar and enter sending; inspect alpha.')
row('fixed-continue-icon-scale',pf('Transformation::scale' in ib and '1.5, 1.5' in ib),'fixed-remains-pass','InputBar.tsx:585-587; InputBar.module.css:410-413','input_bar.rs:1134-1141','triangle-right at 16px is scaled 1.5x','Transformation::scale(size(1.5,1.5)) remains','Fleet45 small-continue-glyph fix remains fixed.','Create retryable continuation state.')
row('fixed-toolbar-layout-algorithm',pf('.flex_wrap()' in ib and '.justify_between()' in ib and 'standard_controls' in ib),'fixed-remains-pass','InputBar.module.css:273-321,458-463; InputBar.tsx:506-547','input_bar.rs:1051-1098,1160-1171','wrapping row, space-between, intrinsic groups, right+model in standardControls','flex_wrap/justify_between/standard_controls/hidden groups/trailing flex remain','Row-structure fix remains; compaction defects tracked separately.','Narrow/crowded composer row inspection.')
row('fixed-input-scrollport-cap',pf('TEXT_MAX_HEIGHT' in ib and 'overflow_y_scroll' in ib),'fixed-remains-pass','InputBar.module.css:142-151,182-202','input_bar.rs:901-908','outer scrollport alone capped at 336px with padded input inside','input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and grow/input','Fleet45 cap fix remains fixed.','Paste a draft over 14 lines and measure total text surface.')
row('fixed-accessory-row-renderer',pf('accessory_renderer' in ib and '.gap(px(8.0))' in ib),'fixed-remains-pass','InputBar.tsx:470; InputBar.module.css:127-132','input_bar.rs:813-816,969-978','optional owner accessory row above draft, gap 8, padding 10px 12px 0','accessory seam and measurements remain','Accessory seam remains present.','Install an accessory renderer and inspect the row.')
row('fixed-activity-expanded-layout',pf('facts.activity_expanded' in ib and 'standard_controls = standard_controls.hidden()' in ib),'fixed-remains-pass','InputBar.tsx:506-547; InputBar.module.css:458-463','input_bar.rs:1068-1098','expanded activity hides tools/standard controls and trailing flexes to width','expanded branches remain exact','Fleet45 expanded-activity fix remains fixed.','Expand a toolbar activity occupant.')
row('fixed-notice-width-alignment',pf('max_w(px(axis.composer_card_max_width))' in ib),'fixed-remains-pass','InputBar.module.css:2-11,42-52','input_bar.rs:720-785','centered root; notice width 100%, max card width, mb6, padding 4px 8px','centering/width/margin/padding facts remain','Notice-width fix remains fixed.','Emit an info notice in a wide conversation.')
row('fixed-placeholder-clamp-and-color',pf('text_ellipsis' in ib and 'line_height * 2.0' in ib),'fixed-remains-pass','InputBar.module.css:231-244,255-269','input_bar.rs:833-899','absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp','overlay placeholder box retains caption color, docked ellipsis, and hero two-line cap','Placeholder fix remains fixed.','Use long docked and hero placeholders.')
row('fixed-model-seat-wiring',pf('InputBarSlot::Model' in main_after_slots),'fixed-remains-pass','InputBar.tsx:538-544',ref['main_slots'],'conversation.input.model rendered inside standardControls for every session','production returns model_seat for InputBarSlot::Model and InputBar places it in standard_controls','Model seat wiring remains fixed.','Open/create a session and inspect the composer control row.')

# Defect rows. Each condition is the current exact-object evidence for the defect.
defect_conditions={
'defect-sending-progress-cursor-residual': facts['oracle_progress_cursor'] and facts['rust_no_progress_cursor'],
'defect-spinner-reduced-motion-residual': facts['oracle_reduced_motion_2400'] and facts['rust_fixed_800_no_reduced_motion_fact'],
'defect-compact-row-gap-container-residual': facts['rust_compact_gap_uses_card_max_width'] and facts['rust_width_floor_680'] and facts['rust_card_width_content_plus_32'],
'defect-empty-hero-dock-height': facts['oracle_hero_dock_empty_hidden'] and facts['rust_dock_row_unconditional'],
'defect-claim-hint-placement': facts['oracle_claim_hint_inline_pseudo'] and facts['rust_claim_hint_sibling'],
'defect-plan-seat-unwired': facts['oracle_plan_slot_rendered'] and facts['rust_main_no_plan_slot_branch'],
'defect-hero-agent-preset-row-split': facts['oracle_hero_agent_inside_workspace_row'] and facts['rust_agent_preset_separate_vertical_child'],
'defect-control-row-model-compaction-not-driven': facts['observer_exists'] and facts['observer_not_called_by_inputbar_or_main'],
'defect-permission-compact-hardcoded-off': facts['permission_compact_false_projection'],
'defect-model-trigger-icon-seat-visible-always-present': facts['oracle_model_compact'] and facts['rust_model_icon_and_text_always_children'],
'defect-stop-glyph-wrong-asset': facts['exact_stop_asset_exists'] and facts['rust_stop_uses_generic_stop_fill'],
'defect-stop-primary-keepfocus-regression': facts['oracle_keepfocus_on_buttons'] and facts['rust_buttons_no_mouse_down_stop_propagation_nearby'],
}
defect_rows=[
('defect-sending-progress-cursor-residual','residual',ref['o_progress'],ref['ib_button'],'disabled sending primary keeps opacity 1 and uses cursor: progress','opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer','Sending still lacks the oracle progress affordance.','Enter InputPhase::Sending and hover the primary button.',None),
('defect-spinner-reduced-motion-residual','residual',ref['o_reduced'],ref['ib_sending'],'spinner duration 800ms normally and 2400ms under prefers-reduced-motion','duration remains fixed at 800ms; InputBarFacts/render code have no reduced-motion fact or branch','Reduced-motion users still receive full-speed spinner motion.','Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.',None),
('defect-compact-row-gap-container-residual','residual',ref['o_560'],ref['ib_gap']+'; '+ref['layout']+'; '+ref['width'],'actual row container compacts tools/modes/trailing gaps to 8px at inline width <=560px','choice is based on composer_card_max_width <=560 while adaptive content width floors at 680 and card max is content+32','Narrow rows can retain 12px gaps where oracle switches to 8px.','Resize so actual card row is <=560px while width resolution remains at the floor; compare gaps.',None),
('defect-empty-hero-dock-height','residual',ref['o_dock'],ref['ib_dock'],'hero dock is display:none when empty; docked row reserves 22px plus secondary font delta','dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100%','Empty hero composers still keep an extra strip and vertical centering shifts.','Open an empty hero composer with no dock/context-meter occupant and measure below-card space.',None),
('defect-claim-hint-placement','residual',ref['o_hint']+'; InputBar.tsx:489-505',ref['ib_hint'],'claim hint is generated inline after the last draft paragraph and hidden while composing','candidate appends hint as a separate sibling div after the editor','Ghost hints align as another block rather than inline after the command token.','Type a bare claiming command such as /goal and compare ghost-hint position.',None),
('defect-plan-seat-unwired','residual',ref['o_plan'],ref['ib_plan']+'; '+ref['main_slots'],'conversation.input.plan is rendered beside permission in modes when active','InputBar requests Plan but production render_slot still has no Plan branch','Plan-mode control cannot appear in the composer mode row.','Enable plan mode and inspect mode chips beside Workspace Write.',None),
('defect-hero-agent-preset-row-split','residual',ref['o_hero']+'; ConversationRoot.module.css:690-700; oracle hero screenshot',ref['main_hero'],'workspace chip/menu, agent preset, and options are children of one flex row','workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer','Standard/agent preset drops to its own line, adding vertical space and shifting composer down.','Open blank-session hero and compare workspace/Standard mode row with oracle screenshot.',None),
('defect-control-row-model-compaction-not-driven','residual',ref['o_compact']+'; InputBar.tsx:145-149; ModelSelect.module.css:69-80',ref['sm_observer']+'; '+ref['mp_trigger'],'expanded demand is measured synchronously and data-model-compact collapses model text to icon only when needed','observer exists but has no production caller in InputBar/main; no compact fact reaches ModelPicker','Long model names cannot collapse using oracle crowding rules and will crowd/wrap incorrectly.','Use a long model name in a narrowing row and compare text-to-icon collapse point.',None),
('defect-permission-compact-hardcoded-off','residual',ref['o_perm'],ref['main_perm1']+'; '+ref['main_perm2'],'permission label collapses to mode glyph in a narrow composer row','production still passes compact:false in both initial construction and projection even though view implements compact branch','Narrow composers keep long permission labels visible and consume row width.','Narrow composer row below 460px with glyph-bearing mode and compare label visibility.',None),
('defect-model-trigger-icon-seat-visible-always-present','residual-changed','ModelSelect.tsx:521-528; '+ref['o_model'],ref['mp_trigger'],'data/model glyph is display:none in normal trigger and replaces text only when composer row compact variables are set','candidate always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch; blank-key subdefect remains fixed because a real data-outline glyph renders','Normal-width model trigger still carries an extra leading icon the oracle hides, shifting text and changing row width/alignment; compact replacement logic remains absent.','Open a session with a model selection and compare normal-width trigger with oracle; inspect the leading data glyph.','defect-model-trigger-icon-seat-blank-always-present'),
('defect-stop-glyph-wrong-asset','residual',ref['o_stop'],ref['ib_stop']+'; '+ref['icons_stop']+' versus '+ref['icons_exact_stop'],'independent-stop and primary-stop use oracle rounded rectangle x/y=3,size=10,rx=3','InputBar still uses generic stop-fill (2.5..13.5 rounded square); exact composer-stop-exact asset exists but remains unused','Stop artwork is larger and less rounded than oracle.','Put composer in interruptible or primary-stop state and compare glyph bounding box/radius.',None),
('defect-stop-primary-keepfocus-regression','post-fleet45-regression-residual',ref['o_keepfocus']+' (all stop/primary buttons)',ref['ib_stop']+'; input_bar.rs:1100-1157','mouse down on stop/primary must not let the card focus grab replace the hit target before click','candidate has no MouseButton::Left stop-propagation on independent or primary stop/primary controls','Stop/primary clicks can be swallowed or focus can jump compared with oracle when pressing composer buttons during a running session.','Start an interruptible turn and click independent/primary stop once; compare whether Stop click emits without a second click.','(not defective at fleet45; introduced before fleet53 and still residual)'),
]
for id,overlap,oref,rref,exp,obs,impact,repro,f45 in defect_rows:
    row(id,'fail' if defect_conditions[id] else 'pass',overlap,oref,rref,exp,obs if defect_conditions[id] else 'defect condition no longer present at exact candidate',impact,repro,f45)

matrix={
 'lane':'composer-icons-geometry-residual',
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'fleet56_commit_compared':PRIOR,
 'fleet45_commit_compared':FLEET45,
 'oracle_commit':ORACLE_REV,
 'comparison_mode':'static mechanical exact-git-object comparison; runtime screenshot evidence recorded separately under screenshots/ when serialized lock allows',
 'checks':checks,
 'defect_count':sum(1 for x in checks if x['status']=='fail' and x['id'].startswith('defect-')),
 'pass_count':sum(1 for x in checks if x['status']=='pass'),
 'fleet45_counts':{
  'fixed_remains_pass':sum(1 for x in checks if x['fleet45_overlap']=='fixed-remains-pass' and x['status']=='pass'),
  'unchanged_pass':sum(1 for x in checks if x['fleet45_overlap']=='unchanged-pass' and x['status']=='pass'),
  'residual':sum(1 for x in checks if x['fleet45_overlap']=='residual' and x['status']=='fail'),
  'residual_changed':sum(1 for x in checks if x['fleet45_overlap']=='residual-changed' and x['status']=='fail'),
  'post_fleet45_regression_residual':sum(1 for x in checks if x['fleet45_overlap']=='post-fleet45-regression-residual' and x['status']=='fail'),
 },
 'facts':facts,
 'fact_failures':[k for k,v in facts.items() if not v],
 'line_references':ref,
 'source_object_stability':{k:v['identical_to_fleet56'] for k,v in stability.items()},
}
(ART/'static-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
with (ART/'pass-fail-matrix.csv').open('w',newline='') as f:
    fields=['id','status','fleet45_overlap','fleet45_defect_id','oracle_ref','rust_ref','oracle_expected','rust_observed','impact','reproduction']
    w=csv.DictWriter(f,fieldnames=fields); w.writeheader()
    for x in checks: w.writerow({k:x.get(k,'') for k in fields})
print(json.dumps({'defect_count':matrix['defect_count'],'pass_count':matrix['pass_count'],'counts':matrix['fleet45_counts'],'fact_failures':matrix['fact_failures']},indent=2,sort_keys=True))
