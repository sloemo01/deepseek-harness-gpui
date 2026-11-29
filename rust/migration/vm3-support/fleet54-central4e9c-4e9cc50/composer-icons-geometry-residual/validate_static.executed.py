#!/usr/bin/env python3
"""Exact-object static revalidation for fleet54 composer-icons-geometry-residual.

Reads candidate 4e9cc501 and oracle 4b399c39 through git show only; no mutable
checkout state is used. The row matrix is evidence, not a product test.
"""
import csv
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CANDIDATE = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
ORACLE_REV = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'


def git_show(repo, rev, path):
    return subprocess.check_output(['git', '-C', repo, 'show', f'{rev}:{path}'], text=True)

def git_text(repo, args):
    return subprocess.check_output(['git', '-C', repo, *args], text=True, stderr=subprocess.DEVNULL)

def numbered(text, start, end):
    lines = text.splitlines()
    return ''.join(f'{i:5d}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))

def write_excerpt(name, text, ranges):
    (ART / 'excerpts' / name).write_text(''.join(f'--- lines {a}-{b} ---\n{numbered(text,a,b)}\n' for a,b in ranges))

paths = {
 'input_bar': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'main': 'rust/apps/dsh-gpui/src/main.rs',
 'model_picker': 'rust/apps/dsh-gpui/src/model_picker.rs',
 'permission_view': 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',
 'skeleton_model': 'rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs',
 'icons': 'rust/crates/ui-prelude/src/generated/icons.rs',
 'icon_renderer': 'rust/crates/ui-prelude/src/icons.rs',
 'model_domain': 'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs',
 'layout': 'rust/crates/client/ui-conversation/src/units/u119c/layout.rs',
 'width_model': 'rust/crates/client/ui-conversation/src/units/u117c/width.rs',
}
src = {k: git_show(RUST, CANDIDATE, p) for k,p in paths.items()}
old_input_bar = git_show(RUST, FLEET45, paths['input_bar'])
oracle = {
 'tsx': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'),
 'css': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/InputBar.module.css'),
 'content': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx'),
 'root_css': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css'),
 'control_row': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts'),
 'permission_css': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-permission-presets/src/client/PermissionSelect.module.css'),
 'model_tsx': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-model-selection/src/client/ModelSelect.tsx'),
 'model_css': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-model-selection/src/client/ModelSelect.module.css'),
 'icons': git_show(ORACLE, ORACLE_REV, 'packages/client/ui-primitives/src/icons/artwork.ts'),
}

(ART / 'excerpts').mkdir(exist_ok=True)
write_excerpt('candidate-inputbar-facts-buttons.txt', src['input_bar'], [(35,92),(654,704),(1030,1048),(1100,1157)])
write_excerpt('candidate-inputbar-input-layout.txt', src['input_bar'], [(720,908),(960,1020),(1160,1214)])
write_excerpt('candidate-main-composer-slots.txt', src['main'], [(19035,19085)])
write_excerpt('candidate-main-permission.txt', src['main'], [(5985,6000),(6803,6818)])
write_excerpt('candidate-main-hero-row.txt', src['main'], [(19720,19765)])
write_excerpt('candidate-model-picker-trigger.txt', src['model_picker'], [(580,615),(653,710)])
write_excerpt('candidate-model-domain-trigger.txt', src['model_domain'], [(1636,1656),(2148,2216)])
write_excerpt('candidate-icon-renderer.txt', src['icon_renderer'], [(81,132)])
write_excerpt('candidate-icons-exact-stop-plus-send.txt', src['icons'], [(98,104),(337,342),(476,482),(770,789)])
write_excerpt('candidate-width-layout-control-observer.txt', src['width_model'] + '\n// --- layout.rs ---\n' + src['layout'] + '\n// --- skeleton_model.rs ---\n' + src['skeleton_model'], [(50,57)])
# Replace the synthetic combined excerpt with separate precise files.
write_excerpt('candidate-width-model.txt', src['width_model'], [(50,57)])
write_excerpt('candidate-layout-width.txt', src['layout'], [(64,85)])
write_excerpt('candidate-control-row-observer.txt', src['skeleton_model'], [(323,397)])
(ART / 'excerpts' / 'candidate-width-layout-control-observer.txt').unlink(missing_ok=True)
write_excerpt('oracle-inputbar.txt', oracle['tsx'], [(489,605)])
write_excerpt('oracle-inputbar-css.txt', oracle['css'], [(13,33),(210,220),(273,345),(392,463)])
write_excerpt('oracle-hero-row.txt', oracle['content'], [(123,147)])
write_excerpt('oracle-hero-row-css.txt', oracle['root_css'], [(690,705)])
write_excerpt('oracle-model-trigger.txt', oracle['model_tsx'], [(521,528)])
write_excerpt('oracle-model-css.txt', oracle['model_css'], [(69,80)])
write_excerpt('oracle-permission-css.txt', oracle['permission_css'], [(87,97)])
write_excerpt('oracle-control-row-layout.txt', oracle['control_row'], [(1,35)])

# Diffs proving what changed since fleet45 in the most relevant seams.
try:
    stat = git_text(RUST, ['diff','--stat',FLEET45,CANDIDATE,'--',paths['input_bar'],paths['main'],paths['model_domain'],paths['model_picker']])
    trigger_diff = git_text(RUST, ['diff','--unified=5',FLEET45,CANDIDATE,'--',paths['model_domain'],paths['input_bar']])
except subprocess.CalledProcessError as e:
    stat = f'diff failed: {e}\n'
    trigger_diff = ''
(ART / 'fleet45-to-candidate-relevant-diff.txt').write_text(stat + '\n' + trigger_diff)

ib = src['input_bar']; main = src['main']; mp = src['model_picker']; md = src['model_domain']; icons = src['icons']; ir = src['icon_renderer']
facts = {
 'candidate_exact_objects_loaded': len(ib) > 1000 and len(main) > 1000,
 'oracle_exact_objects_loaded': "renderSlot('conversation.input.model'" in oracle['tsx'] and '.heroWorkspaceRow' in oracle['root_css'],
 'round_button_geometry_exact': all(x in ib for x in ['.w(px(composer_metrics::ROUND_BUTTON))','.h(px(composer_metrics::ROUND_BUTTON))','.rounded(px(composer_metrics::ROUND_BUTTON / 2.0))','.items_center()','.justify_center()']),
 'plus_exact': 'icon("plus-outline").weight(IconWeight::Medium).size(14.0)' in ib and 'M8 2V14' in icons and 'M2 8H14' in icons,
 'send_spinner_exact': 'composer-send-exact' in ib and 'composer-sending-exact' in ib and 'M8.3125 0.980183' in icons and 'M8 2a6 6 0 0 1 6 6' in icons,
 'primary_info_fill': 'palette.alias_button_info_fill' in ib and 'palette.alias_button_info_hover' in ib,
 'disabled_opacity_exact': 'if sending { 1.0 } else { 0.4 }' in ib,
 'continue_scale_exact': 'Transformation::scale' in ib and '1.5, 1.5' in ib,
 'toolbar_wrap_justify': '.flex_wrap()' in ib and '.justify_between()' in ib and 'standard_controls' in ib,
 'scrollport_cap': '.max_h(px(composer_metrics::TEXT_MAX_HEIGHT))' in ib and '.overflow_y_scroll()' in ib,
 'accessory_renderer': 'set_accessory_renderer' in ib,
 'activity_expanded_layout': '.flex_1().min_w_0()' in ib and 'facts.activity_expanded' in ib,
 'notice_width': '.max_w(px(axis.composer_card_max_width))' in ib and '.mb(px(6.0))' in ib,
 'placeholder_overlay': 'placeholder_box.max_h(px(composer_text.line_height * 2.0))' in ib and '.whitespace_nowrap().text_ellipsis()' in ib,
 'model_slot_wired': 'slot == InputBarSlot::Model' in main and 'InputBarSlot::Model' in ib,
 'no_progress_cursor': 'cursor_progress' not in ib,
 'spinner_fixed_800': 'Duration::from_millis(800)' in ib,
 'no_reduced_motion_fact_or_branch': 'reduced_motion' not in ib and 'prefers-reduced-motion' not in ib and 'from_millis(2400)' not in ib,
 'compact_gap_basis_axis_card_max': 'axis.composer_card_max_width <= 560.0' in ib,
 'adaptive_width_floor_680': '.max(680.0)' in src['width_model'],
 'dock_unconditional_min22': '.min_h(px(22.0))' in ib and 'root.child(dock_row)' in ib,
 'dock_no_font_delta': 'font_delta' not in ib and 'FONT_DELTA' not in ib,
 'hint_is_sibling': 'input = input.child(div().text_color(palette.alias_label_caption).child(hint));' in ib,
 'plan_requested': 'InputBarSlot::Plan' in ib,
 'plan_branch_absent': 'slot == InputBarSlot::Plan' not in main,
 'hero_agent_preset_column_sibling': '.child(self.agent_preset_seat.clone())' in main,
 'control_observer_exists': 'pub fn observe_control_row' in src['skeleton_model'],
 'control_observer_not_consumed': 'observe_control_row' not in ib and 'ControlRowObserver' not in ib,
 'model_picker_no_compact': 'compact' not in mp,
 'permission_compact_false': 'compact: false,' in main,
 'permission_view_compact_branch_exists': 'Surface::Session { compact: true, .. }' in src['permission_view'],
 'model_icon_unconditional': '.child(trigger_icon)' in mp,
 'model_icon_key_now_valid': 'icon: MODEL_COMMAND_ICON_GLYPH' in md and 'MODEL_COMMAND_ICON_GLYPH: &str = "data-outline"' in md,
 'data_outline_artwork_exists': 'glyph: "data-outline"' in icons,
 'model_icon_still_no_hidden_branch': 'trigger_icon' in mp and '.hidden()' not in mp[mp.find('let trigger_icon'):mp.find('if let Some(effort)')],
 'stop_uses_generic': 'icon("stop-fill").size(16.0)' in ib,
 'exact_stop_asset_unused': 'composer-stop-exact' not in ib and 'glyph: "composer-stop-exact"' in icons and 'rect x="3" y="3" width="10" height="10" rx="3"' in icons,
 'generic_stop_differs': 'M12.5 2.5H3.5' in icons,
 'fleet45_had_stop_mouseup_protection': 'cx.stop_propagation()' in old_input_bar and old_input_bar.count('MouseButton::Left') >= 3,
 'candidate_removed_button_mouseup_protection': ib.count('MouseButton::Left') == 1,
 'oracle_keepfocus_on_buttons': 'onMouseDown={keepFocus}' in oracle['tsx'],
 'oracle_control_row_measurement': "row.toggleAttribute('data-model-compact', needed > available)" in oracle['control_row'],
 'oracle_permission_compact_rule': '@container (max-width: 460px)' in oracle['permission_css'],
 'oracle_model_icon_hidden_default': 'display: var(--dsh-composer-model-icon-display, none)' in oracle['model_css'],
 'oracle_model_text_visible_default': 'display: var(--dsh-composer-model-text-display, block)' in oracle['model_css'],
 'oracle_hint_inline': '.input p:last-child::after' in oracle['css'],
}

checks = []
def row(id,status,overlap,oracle_ref,rust_ref,expected,observed,impact,reproduction,fleet45_id=None):
    d={'id':id,'status':status,'fleet45_overlap':overlap,'oracle_ref':oracle_ref,'rust_ref':rust_ref,'oracle_expected':expected,'rust_observed':observed,'impact':impact,'reproduction':reproduction}
    if fleet45_id: d['fleet45_defect_id']=fleet45_id
    checks.append(d)

# Passes revalidated at exact candidate.
row('pass-round-button-diameter','pass','unchanged-pass','InputBar.module.css:332-340,392-408','input_bar.rs:654-704','32x32 circular centered add/primary control','ROUND_BUTTON width/height, half-radius radius, centered flex remain exact','Outer circular geometry matches.','Static token comparison.')
row('pass-plus-artwork','pass','unchanged-pass','InputBar.tsx:508-520; artwork.ts plus-outline medium','input_bar.rs:1036-1044; generated/icons.rs:98-104','14px Medium plus with oracle path data','same glyph/weight/size and exact M8 2V14 plus M2 8H14 path data present','Command glyph geometry matches.','Canonical SVG path comparison.')
row('pass-send-and-spinner-artwork','pass','unchanged-pass','InputBar.tsx:580-590','input_bar.rs:1117-1143; generated/icons.rs:770-782','send arrow and spinner circle/arc at 16px','composer-send-exact and composer-sending-exact assets are exact and used','Send/spinner artwork parity remains.','Canonical SVG path comparison.')
row('fixed-primary-fill-token','pass','fixed-remains-pass','InputBar.module.css:392-408,415-419','input_bar.rs:673-697','primary composer buttons use button-info fill/hover','candidate uses palette.alias_button_info_fill and alias_button_info_hover','Fleet45 wrong-fill fix remains fixed.','Inspect enabled send/stop fill in either theme.')
row('fixed-disabled-opacity','pass','fixed-remains-pass','InputBar.module.css:353-356,421-430','input_bar.rs:683-689','add disabled .5; primary disabled .4; sending primary opacity 1','exact three opacity branches remain','Opacity behavior remains fixed.','Disable the bar and enter sending; inspect alpha.')
row('fixed-continue-icon-scale','pass','fixed-remains-pass','InputBar.tsx:585-587; InputBar.module.css:410-413','input_bar.rs:1134-1141','triangle-right at 16px is scaled 1.5x','Transformation::scale(size(1.5,1.5)) remains','Fleet45 small-continue-glyph fix remains fixed.','Create retryable continuation state.')
row('fixed-toolbar-layout-algorithm','pass','fixed-remains-pass','InputBar.module.css:273-321,458-463; InputBar.tsx:506-547','input_bar.rs:1051-1098,1160-1171','wrapping row, space-between, intrinsic groups, right+model in standardControls','flex_wrap/justify_between/standard_controls/hidden groups/trailing flex remain','Row-structure fix remains; compaction defects tracked separately.','Narrow/crowded composer row inspection.')
row('fixed-input-scrollport-cap','pass','fixed-remains-pass','InputBar.module.css:142-151,182-202','input_bar.rs:901-908','outer scrollport alone capped at 336px with padded input inside','input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and grow/input','Fleet45 cap fix remains fixed.','Paste a draft over 14 lines and measure total text surface.')
row('fixed-accessory-row-renderer','pass','fixed-remains-pass','InputBar.tsx:470; InputBar.module.css:127-132','input_bar.rs:813-816,969-978','optional owner accessory row above draft, gap 8, padding 10px 12px 0','accessory seam and measurements remain','Accessory seam remains present.','Install an accessory renderer and inspect the row.')
row('fixed-activity-expanded-layout','pass','fixed-remains-pass','InputBar.tsx:506-547; InputBar.module.css:458-463','input_bar.rs:1068-1098','expanded activity hides tools/standard controls and trailing flexes to width','expanded branches remain exact','Fleet45 expanded-activity fix remains fixed.','Expand a toolbar activity occupant.')
row('fixed-notice-width-alignment','pass','fixed-remains-pass','InputBar.module.css:2-11,42-52','input_bar.rs:720-785','centered root; notice width 100%, max card width, mb6, padding 4px 8px','centering/width/margin/padding facts remain','Notice-width fix remains fixed.','Emit an info notice in a wide conversation.')
row('fixed-placeholder-clamp-and-color','pass','fixed-remains-pass','InputBar.module.css:231-244,255-269','input_bar.rs:833-899','absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp','overlay placeholder box retains caption color, docked ellipsis, and hero two-line cap','Placeholder fix remains fixed.','Use long docked and hero placeholders.')
row('fixed-model-seat-wiring','pass','fixed-remains-pass','InputBar.tsx:538-544','main.rs:19060-19065; input_bar.rs:1010-1019,1084-1086','conversation.input.model rendered inside standardControls for every session','production returns model_seat for InputBarSlot::Model and InputBar places it in standard_controls','Model seat wiring remains fixed.','Open/create a session and inspect the composer control row.')

# Residual, residual-changed, and new failures.
row('defect-sending-progress-cursor-residual','fail','residual','InputBar.module.css:421-431','input_bar.rs:683-698','disabled sending primary keeps opacity 1 and uses cursor: progress','opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer','Sending still lacks the oracle progress affordance.','Enter InputPhase::Sending and hover the primary button.')
row('defect-spinner-reduced-motion-residual','fail','residual','InputBar.module.css:433-445','input_bar.rs:1117-1133; InputBarFacts input_bar.rs:39-92','spinner duration 800ms normally and 2400ms under prefers-reduced-motion','duration remains fixed at 800ms; InputBarFacts and render code have no reduced-motion fact/branch (the fleet45 main.rs hardcoded-false citation is stale after refactor, but behavior is unchanged)','Reduced-motion users still receive full-speed spinner motion.','Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.')
row('defect-compact-row-gap-container-residual','fail','residual','InputBar.module.css:323-330','input_bar.rs:1030-1034; layout.rs:74-84; width.rs:51-57','actual row container compacts tools/modes/trailing gaps to 8px at inline width <=560px','candidate still bases the choice on axis.composer_card_max_width <=560, while adaptive content width floors at 680 and card max is content+32','Narrow rows can retain 12px gaps where oracle switches to 8px.','Resize so actual card row is <=560px while width resolution remains at the floor; compare gaps.')
row('defect-empty-hero-dock-height','fail','residual','InputBar.module.css:13-33','input_bar.rs:1174-1213','hero dock is display:none when empty; docked row reserves 22px plus secondary font delta','dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100%','Empty hero composers still keep an extra strip and vertical centering shifts.','Open an empty hero composer with no dock/context-meter occupant and measure below-card space.')
row('defect-claim-hint-placement','fail','residual','InputBar.tsx:489-505; InputBar.module.css:210-220','input_bar.rs:824-882','claim hint is generated inline after the last draft paragraph and hidden while composing','candidate still appends hint as a separate sibling div after the editor','Ghost hints align as another block rather than inline after the command token.','Type a bare claiming command such as /goal and compare ghost-hint position.')
row('defect-plan-seat-unwired','fail','residual','InputBar.tsx:530-533','main.rs:19051-19085; input_bar.rs:985-999,1055-1057','conversation.input.plan is rendered beside permission in modes when active','InputBar requests Plan but production render_slot still has no Plan branch','Plan-mode control cannot appear in the composer mode row.','Enable plan mode and inspect mode chips beside Workspace Write.')
row('defect-hero-agent-preset-row-split','fail','residual','ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot','main.rs:19733-19750','workspace chip/menu, agent preset, and options are children of one flex row','workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer','Standard/agent preset drops to its own line, adding vertical space and shifting composer down.','Open blank-session hero and compare workspace/Standard mode row with oracle screenshot.')
row('defect-control-row-model-compaction-not-driven','fail','residual','InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80','skeleton_model.rs:323-397; input_bar.rs:1160-1171; model_picker.rs:653-707','expanded demand is measured synchronously and data-model-compact collapses model text to icon only when needed','observer exists but has no production caller in InputBar; InputBar exposes no compact fact and ModelPicker has no compact branch','Long model names cannot collapse using oracle crowding rules and will crowd/wrap incorrectly.','Use a long model name in a narrowing row and compare text-to-icon collapse point.')
row('defect-permission-compact-hardcoded-off','fail','residual','PermissionSelect.module.css:87-97','main.rs:5987-5992,6803-6810; ui-permission-presets/view.rs:396','permission label collapses to mode glyph in a narrow composer row','production still passes compact:false in both initial construction and projection even though view implements compact branch','Narrow composers keep long permission labels visible and consume row width.','Narrow composer row below 460px with glyph-bearing mode and compare label visibility.')
row('defect-model-trigger-icon-seat-visible-always-present','fail','residual-changed','ModelSelect.tsx:521-528; ModelSelect.module.css:69-80','model_picker.rs:653-707; ui-model-selection/mod.rs:1655,2214; ui-prelude/icons.rs:90-132','data/model glyph is display:none in normal trigger and replaces text only when composer row compact variables are set','candidate still always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch. The fleet45 invalid blank-key subdefect is fixed: trigger_view now uses MODEL_COMMAND_ICON_GLYPH data-outline, so this is now a visible extra glyph rather than a blank 16px seat.','Normal-width model trigger still carries an extra leading icon the oracle hides, shifting text and changing row width/alignment; compact replacement logic remains absent.', 'Open a session with a model selection and compare normal-width trigger with oracle; inspect the leading data glyph.', fleet45_id='defect-model-trigger-icon-seat-blank-always-present')
row('defect-stop-glyph-wrong-asset','fail','residual','InputBar.tsx:558-560,577-579 (rect x=3 y=3 width=10 height=10 rx=3)','input_bar.rs:1100-1117; generated/icons.rs:337-342 versus unused exact asset generated/icons.rs:785-789','independent-stop and primary-stop use oracle rounded rectangle x/y=3,size=10,rx=3','InputBar still uses generic stop-fill (11x11 radius-1-style rounded square); exact composer-stop-exact asset exists but remains unused','Stop artwork is larger and less rounded than oracle.','Put composer in interruptible or primary-stop state and compare glyph bounding box/radius.')
row('defect-stop-primary-keepfocus-regression','fail','post-fleet45-regression-residual','InputBar.tsx:550-579: both stop buttons and primary use onMouseDown={keepFocus}','input_bar.rs:1100-1157; fleet45-to-candidate diff shows removal of MouseButton::Left stop-propagation at old input_bar.rs:1208,1257','mouse down on stop/primary must not let the card focus grab replace the hit target before click','candidate has MouseButton::Left only for the card focus grab; the two stop/primary stop_propagation handlers present at fleet45 were removed','Stop/primary clicks can be swallowed or focus can jump compared with oracle when pressing composer buttons during a running session.','Start an interruptible turn and click independent/primary stop once; compare whether Stop click emits without a second click.', fleet45_id='(not defective at fleet45; introduced before fleet53 and still residual)')

matrix = {
 'lane':'composer-icons-geometry-residual',
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'fleet45_commit_compared':FLEET45,
 'oracle_commit':ORACLE_REV,
 'comparison_mode':'static mechanical exact-git-object comparison; runtime screenshot evidence recorded separately when serialized lock allows',
 'checks':checks,
 'defect_count':sum(1 for x in checks if x['status']=='fail'),
 'pass_count':sum(1 for x in checks if x['status']=='pass'),
 'fleet45_counts':{
   'fixed_remains_pass':sum(1 for x in checks if x['fleet45_overlap']=='fixed-remains-pass'),
   'unchanged_pass':sum(1 for x in checks if x['fleet45_overlap']=='unchanged-pass'),
   'residual':sum(1 for x in checks if x['fleet45_overlap']=='residual'),
   'residual_changed':sum(1 for x in checks if x['fleet45_overlap']=='residual-changed'),
   'post_fleet45_regression_residual':sum(1 for x in checks if x['fleet45_overlap']=='post-fleet45-regression-residual'),
 },
 'facts':facts,
 'fact_failures':[k for k,v in facts.items() if not v],
}
(ART/'static-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
with (ART/'pass-fail-matrix.csv').open('w',newline='') as f:
    fields=['id','status','fleet45_overlap','fleet45_defect_id','oracle_ref','rust_ref','oracle_expected','rust_observed','impact','reproduction']
    w=csv.DictWriter(f,fieldnames=fields); w.writeheader()
    for x in checks: w.writerow({k:x.get(k,'') for k in fields})
print(json.dumps({'defect_count':matrix['defect_count'],'pass_count':matrix['pass_count'],'counts':matrix['fleet45_counts'],'fact_failures':matrix['fact_failures']},indent=2))
