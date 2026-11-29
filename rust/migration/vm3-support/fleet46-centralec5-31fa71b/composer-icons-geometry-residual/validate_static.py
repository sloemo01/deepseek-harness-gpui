#!/usr/bin/env python3
"""Mechanical static revalidation for fleet46 composer-icons-geometry-residual.

Reads exact git objects only. Rows reclassify the fleet44 composer geometry findings
at candidate 94dca89 and compare the newly wired model/mode row against the exact
TypeScript/React oracle object.
"""
import csv
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CANDIDATE = '31fa71b4669701467269b310d760e99e69779a77'
ORACLE_REV = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'


def git_show(repo, rev, path):
    return subprocess.check_output(['git', '-C', repo, 'show', f'{rev}:{path}'], text=True)


def contains(text, needle):
    return needle in text


input_bar = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
main = git_show(RUST, CANDIDATE, 'rust/apps/dsh-gpui/src/main.rs')
model_picker = git_show(RUST, CANDIDATE, 'rust/apps/dsh-gpui/src/model_picker.rs')
permission_view = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs')
skeleton_model = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs')
icons = git_show(RUST, CANDIDATE, 'rust/crates/ui-prelude/src/generated/icons.rs')
icon_renderer = git_show(RUST, CANDIDATE, 'rust/crates/ui-prelude/src/icons.rs')
model_domain = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs')
layout = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u119c/layout.rs')
width_model = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u117c/width.rs')

oracle_tsx = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
oracle_css = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/InputBar.module.css')
oracle_content = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx')
oracle_root_css = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css')
oracle_control_row = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts')
oracle_permission_css = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-permission-presets/src/client/PermissionSelect.module.css')
oracle_model_tsx = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-model-selection/src/client/ModelSelect.tsx')
oracle_model_css = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-model-selection/src/client/ModelSelect.module.css')
oracle_icons = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-primitives/src/icons/artwork.ts')

checks = []

def row(id, status, overlap, oracle_ref, rust_ref, expected, observed, impact, reproduction):
    checks.append({
        'id': id,
        'status': status,
        'fleet44_overlap': overlap,
        'oracle_ref': oracle_ref,
        'rust_ref': rust_ref,
        'oracle_expected': expected,
        'rust_observed': observed,
        'impact': impact,
        'reproduction': reproduction,
    })

# Passes revalidated at the exact candidate.
row('pass-round-button-diameter', 'pass', 'unchanged-pass',
    'InputBar.module.css:332-340,392-408',
    'input_bar.rs:744-794; ui-core/layout/metrics.rs:123-138',
    '32x32 circular centered add/primary control',
    'w/h composer_metrics::ROUND_BUTTON (32), half-radius, centered flex remain exact',
    'Outer circular geometry still matches.', 'Static token comparison.')
row('pass-plus-artwork', 'pass', 'unchanged-pass',
    'InputBar.tsx:508-520; artwork.ts plus-outline medium',
    'input_bar.rs:1130-1138; generated/icons.rs:99-103',
    '14px Medium plus with oracle path data',
    'same glyph/weight/size and exact M8 2V14 plus M2 8H14 path data present',
    'Command glyph geometry matches.', 'Canonical SVG path comparison.')
row('pass-send-and-spinner-artwork', 'pass', 'unchanged-pass',
    'InputBar.tsx:580-590',
    'input_bar.rs:1215-1245; generated/icons.rs:771-782',
    'send arrow and spinner circle/arc at 16px',
    'composer-send-exact and composer-sending-exact assets are exact and are the assets used',
    'Static send/spinner artwork parity remains.', 'Canonical SVG path comparison.')
row('fixed-primary-fill-token', 'pass', 'fixed',
    'InputBar.module.css:392-408,415-419; design-platform info tokens',
    'input_bar.rs:763-786',
    'primary composer buttons use button-info fill/hover',
    'candidate uses palette.alias_button_info_fill and alias_button_info_hover',
    'Fleet44 wrong-fill defect remains fixed.', 'Inspect enabled send/stop fill in either theme.')
row('fixed-disabled-opacity', 'pass', 'fixed',
    'InputBar.module.css:353-356,421-430',
    'input_bar.rs:773-779',
    'add disabled .5; primary disabled .4; sending primary opacity 1',
    'candidate implements exactly those three opacity branches',
    'The opacity portion of the sending defect remains fixed.', 'Disable the bar and enter sending; inspect alpha.')
row('fixed-continue-icon-scale', 'pass', 'fixed',
    'InputBar.tsx:585-587; InputBar.module.css:410-413',
    'input_bar.rs:1235-1242',
    'triangle-right at 16px is scaled 1.5x',
    'candidate applies Transformation::scale(size(1.5,1.5))',
    'Fleet44 small-continue-glyph defect remains fixed.', 'Create retryable continuation state.')
row('fixed-toolbar-layout-algorithm', 'pass', 'fixed',
    'InputBar.module.css:273-321,458-463; InputBar.tsx:506-547',
    'input_bar.rs:1145-1192,1267-1278',
    'wrapping row, space-between, intrinsic groups, right+model in standardControls',
    'candidate uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded',
    'Fleet44 row-structure defect remains fixed; compact-threshold behavior is tracked separately.', 'Narrow/crowded composer row inspection.')
row('fixed-input-scrollport-cap', 'pass', 'fixed',
    'InputBar.module.css:142-151,182-202',
    'input_bar.rs:938-995',
    'the outer scrollport alone is capped at 336px and padded input lives inside it',
    'input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input',
    'Fleet44 340px-cap geometry defect remains fixed.', 'Paste a draft over 14 lines and measure total text surface.')
row('fixed-accessory-row-renderer', 'pass', 'fixed',
    'InputBar.tsx:470; InputBar.module.css:127-132',
    'input_bar.rs:690-699,900-903,1063-1072',
    'optional owner accessory row above draft, gap 8, padding 10px 12px 0',
    'InputBar exposes an accessory renderer and lays it out with those measurements',
    'The component-level accessory seam remains present.', 'Install an accessory renderer in the resident InputBar and inspect the row.')
row('fixed-activity-expanded-layout', 'pass', 'fixed',
    'InputBar.tsx:506-547; InputBar.module.css:458-463',
    'input_bar.rs:1162-1192',
    'expanded activity hides tools/standard controls and trailing flexes to width',
    'candidate hides tools and standard_controls, uses trailing flex_1, and gives the activity seat flex_1/min_w_0',
    'Fleet44 expanded-activity compression defect remains fixed.', 'Expand a toolbar activity occupant.')
row('fixed-notice-width-alignment', 'pass', 'fixed',
    'InputBar.module.css:2-11,42-52',
    'input_bar.rs:833-870',
    'centered root; notice width 100%, max card width, mb6, padding 4px 8px',
    'candidate matches those centering, width, margin, and padding facts',
    'Fleet44 notice-width defect remains fixed.', 'Emit an info notice in a wide conversation.')
row('fixed-placeholder-clamp-and-color', 'pass', 'fixed',
    'InputBar.module.css:231-244,255-269',
    'input_bar.rs:916-986',
    'absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp',
    'candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights; the editor placeholder is blanked',
    'Fleet44 placeholder color/layout defect remains fixed in ordinary use.', 'Use long docked and hero placeholders.')
row('fixed-model-seat-wiring', 'pass', 'fixed',
    'InputBar.tsx:538-544; oracle hero screenshot shows the model trigger in standardControls',
    'main.rs:6543-6595,19075-19079,19158-19164; input_bar.rs:1104-1111,1174-1180',
    'conversation.input.model is rendered inside standardControls for every session',
    'production now returns model_seat for InputBarSlot::Model and projects a ModelPicker; InputBar places it in standard_controls',
    'The fleet44 missing-model-seat defect is fixed. Residual trigger/compaction geometry is tracked separately.', 'Open/create a session and inspect the right side of the composer control row.')

# Residual or changed fleet44 failures.
row('defect-sending-progress-cursor-residual', 'fail', 'residual',
    'InputBar.module.css:421-431',
    'input_bar.rs:773-788',
    'a disabled sending primary keeps opacity 1 and uses cursor: progress',
    'opacity branches are fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer',
    'Sending can still look inactive/mouse-unaffordant compared with the oracle even though its fill no longer fades.',
    'Enter InputPhase::Sending and hover the primary button; inspect the cursor.')
row('defect-spinner-reduced-motion-residual', 'fail', 'residual',
    'InputBar.module.css:433-445',
    'input_bar.rs:1225-1233; main.rs:20434',
    'spinner duration 800ms normally and 2400ms under prefers-reduced-motion',
    'normal duration remains 800ms; InputBar has no reduced-motion fact/branch and the shell hardcodes reduced_motion false',
    'Reduced-motion users still receive the full-speed spinner.',
    'Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.')
row('defect-compact-row-gap-container-residual', 'fail', 'residual',
    'InputBar.module.css:323-330',
    'input_bar.rs:1124-1128; layout.rs:74-84; u117c/width.rs:51-57',
    'the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px',
    'candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the card maximum 712px even when the actual row is narrower',
    'Narrow windows can retain 12px gaps exactly where the oracle switches to 8px, so crowding/overflow still diverges.',
    'Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.')
row('defect-empty-hero-dock-height', 'fail', 'residual',
    'InputBar.module.css:13-33',
    'input_bar.rs:1281-1320',
    'hero dock is display:none when empty; docked row reserves 22px plus secondary font delta',
    'dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than the oracle max-width:100%',
    'Empty hero composers still keep an extra strip below the card and vertical centering shifts.',
    'Open an empty hero composer with no dock/context-meter occupant and measure the space beneath the card.')
row('defect-claim-hint-placement', 'fail', 'residual',
    'InputBar.tsx:489-505; InputBar.module.css:210-220',
    'input_bar.rs:827,911-919,967-969',
    'claim hint is generated inline after the last draft paragraph and hidden while composing',
    'candidate still appends hint as a separate sibling div after the editor inside input',
    'Command ghost hints align as another block/run rather than inline after the command token, changing height and caret alignment.',
    'Type a bare claiming command such as /goal and compare ghost-hint position.')
row('defect-plan-seat-unwired', 'fail', 'residual',
    'InputBar.tsx:530-533',
    'main.rs:19147-19165; input_bar.rs:1089-1093,1145-1151',
    'conversation.input.plan is rendered beside permission in the modes group when its feature occupant is active',
    'InputBar requests InputBarSlot::Plan, but the production dsh-gpui render_slot closure still has no Plan branch',
    'Plan-mode state/control cannot appear in the composer mode row even when the feature is active.',
    'Enable plan mode in a session and inspect the mode chips beside Workspace Write.')
row('defect-hero-agent-preset-row-split', 'fail', 'residual',
    'ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot',
    'main.rs:19653-19717',
    'workspace chip, workspace menu, agent preset, and options are children of one flex row',
    'candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer',
    'Standard mode/agent preset drops to its own line instead of sharing the workspace row, adding vertical space and shifting the composer down.',
    'Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.')
row('defect-control-row-model-compaction-not-driven', 'fail', 'residual-changed',
    'InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80',
    'u125b/skeleton_model.rs:339-397; input_bar.rs:1267-1278; model_picker.rs:641-691',
    'expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text to icon only when needed',
    'the platform-neutral observer still has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch',
    'Now that the model seat is wired, long model names cannot switch text/icon form using the oracle crowding rule and will crowd or wrap incorrectly.',
    'Use a long model name in a narrowing row and compare the text-to-icon collapse point.')
row('defect-permission-compact-hardcoded-off', 'fail', 'residual',
    'PermissionSelect.module.css:87-97 (@container max-width:460 hides glyph-bearing trigger label)',
    'main.rs:6520-6537; ui-permission-presets/u147b/view.rs:389-432',
    'permission label collapses to its mode glyph in a narrow composer row',
    'production projects PermissionSurface::Session with compact: false unconditionally even though the view implements the compact branch',
    'Narrow composers keep long permission labels visible, consuming row width the oracle relinquishes to fixed controls.',
    'Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.')

# Newly identified at this exact candidate/review generation.
row('defect-model-trigger-icon-seat-blank-always-present', 'fail', 'new',
    'ModelSelect.tsx:521-528; ModelSelect.module.css:69-80',
    'model_picker.rs:641-691; ui-model-selection/u142b/mod.rs:1636-1645; ui-prelude/icons.rs:90-98,118-132',
    'the data/model glyph is display:none in the normal trigger and replaces model/effort text only when the composer row sets compact display variables',
    'ModelPicker always inserts trigger_icon before the always-visible model label/effort; worse, trigger.icon is data-outline/regular while icon() expects the exact glyph data-outline, so the seat resolves no artwork/path and becomes a blank 16px layout box',
    'Even a wide composer reserves an extra blank leading icon slot the oracle does not have, shifting model text and changing row width/alignment; if compact mode were wired, the replacement icon would still be blank.',
    'Open a session with a model selection and compare the normal-width model trigger with the oracle screenshot; inspect the empty leading slot before the label.')
row('defect-stop-glyph-wrong-asset', 'fail', 'new',
    'InputBar.tsx:558-560,577-579 (rect x=3 y=3 width=10 height=10 rx=3)',
    'input_bar.rs:1194-1217; generated/icons.rs:337-342 versus unused exact asset generated/icons.rs:785-789',
    'both independent-stop and primary-stop use the oracle rounded rectangle x/y=3,size=10,rx=3',
    'InputBar uses generic stop-fill (an 11x11, radius-1-style rounded square) even though composer-stop-exact exists and is unused',
    'Stop artwork is larger and less rounded than the oracle; fleet44\'s pass conclusion was not mechanically correct.',
    'Put the composer in an interruptible or primary-stop state and compare the stop glyph bounding box/radius with the oracle.')

sanity = {
    'candidate_exact_object': len(input_bar) > 1000 and len(main) > 1000,
    'oracle_exact_object': "renderSlot('conversation.input.model'" in oracle_tsx,
    'candidate_uses_info_fill': contains(input_bar, 'palette.alias_button_info_fill'),
    'candidate_opacity_branches': contains(input_bar, 'if sending { 1.0 } else { 0.4 }'),
    'candidate_no_progress_cursor': 'cursor_progress' not in input_bar,
    'candidate_spinner_800': contains(input_bar, 'Duration::from_millis(800)'),
    'candidate_no_reduced_motion_in_input_bar': 'reduced_motion' not in input_bar and 'prefers-reduced-motion' not in input_bar,
    'shell_reduced_motion_false': contains(main, 'reduced_motion: false'),
    'candidate_wraps_and_justifies_row': contains(input_bar, '.flex_wrap()') and contains(input_bar, '.justify_between()'),
    'candidate_compact_gap_uses_axis_max': contains(input_bar, 'axis.composer_card_max_width <= 560.0'),
    'width_model_680_floor': contains(width_model, '.max(680.0)'),
    'candidate_scrollport_cap': contains(input_bar, '.max_h(px(composer_metrics::TEXT_MAX_HEIGHT))') and contains(input_bar, '.overflow_y_scroll()'),
    'candidate_accessory_renderer_exists': contains(input_bar, 'pub fn set_accessory_renderer'),
    'candidate_notice_width': contains(input_bar, '.max_w(px(axis.composer_card_max_width))'),
    'candidate_unconditional_dock_min22': contains(input_bar, '.min_h(px(22.0));'),
    'candidate_overlay_placeholder': contains(input_bar, 'placeholder_box.max_h(px(composer_text.line_height * 2.0))'),
    'candidate_hint_still_sibling': contains(input_bar, 'input = input.child(div().text_color(palette.alias_label_caption).child(hint));'),
    'candidate_model_slot_requested': contains(input_bar, 'InputBarSlot::Model'),
    'main_has_model_slot_branch': contains(main, 'slot == InputBarSlot::Model'),
    'main_has_no_plan_slot_branch': 'slot == InputBarSlot::Plan' not in main,
    'main_agent_preset_is_column_sibling': contains(main, '.child(self.agent_preset_seat.clone())'),
    'permission_compact_false': contains(main, 'compact: false,'),
    'permission_view_has_compact_branch': contains(permission_view, 'Surface::Session { compact: true, .. }'),
    'control_observer_not_used_in_input_bar': 'observe_control_row' not in input_bar and 'ControlRowObserver' not in input_bar,
    'control_observer_model_exists': contains(skeleton_model, 'pub fn observe_control_row'),
    'model_picker_icon_unconditional': contains(model_picker, '.child(trigger_icon)'),
    'model_icon_key_includes_weight': contains(model_domain, 'DATA_OUTLINE: &str = "data-outline/regular"'),
    'icon_renderer_expects_exact_glyph': contains(icon_renderer, 'debug_assert!(artwork(glyph).is_some()') and contains(icon_renderer, 'format!("icons/{glyph}-{}.svg"'),
    'model_picker_no_compact': 'compact' not in model_picker,
    'input_stop_uses_generic_stop_fill': contains(input_bar, 'icon("stop-fill").size(16.0)'),
    'input_stop_does_not_use_exact_asset': 'composer-stop-exact' not in input_bar,
    'exact_stop_asset_exists': 'glyph: "composer-stop-exact"' in icons and 'rect x="3" y="3" width="10" height="10" rx="3"' in icons,
    'generic_stop_asset_differs': 'M12.5 2.5H3.5' in icons,
    'oracle_control_row_measurement': contains(oracle_control_row, "row.toggleAttribute('data-model-compact', needed > available)"),
    'oracle_permission_compact_rule': '@container (max-width: 460px)' in oracle_permission_css,
    'oracle_model_icon_hidden_default': 'display: var(--dsh-composer-model-icon-display, none)' in oracle_model_css,
    'oracle_model_text_visible_default': 'display: var(--dsh-composer-model-text-display, block)' in oracle_model_css,
    'plus_path_exact': 'M8 2V14' in oracle_icons and 'M8 2V14' in icons,
    'send_path_exact': 'M8.3125 0.980183' in oracle_tsx and 'M8.3125 0.980183' in icons,
    'spinner_exact': 'M8 2a6 6 0 0 1 6 6' in oracle_tsx and 'M8 2a6 6 0 0 1 6 6' in icons,
    'oracle_hero_row_contains_agent_preset': "renderSlot('conversation.hero.agentPreset', {})" in oracle_content,
    'oracle_hero_row_css': '.heroWorkspaceRow' in oracle_root_css,
    'oracle_placeholder_rules': '.placeholder' in oracle_css and '-webkit-line-clamp: 2' in oracle_css,
    'oracle_hint_generated_inline': '.input p:last-child::after' in oracle_css,
}

matrix = {
    'lane': 'composer-icons-geometry-residual',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': CANDIDATE,
    'oracle_commit': ORACLE_REV,
    'comparison_mode': 'static mechanical exact-git-object comparison; runtime screenshot evidence recorded separately',
    'checks': checks,
    'defect_count': sum(1 for item in checks if item['status'] == 'fail'),
    'pass_count': sum(1 for item in checks if item['status'] == 'pass'),
    'fleet44_counts': {
        'fixed': sum(1 for item in checks if item['fleet44_overlap'] == 'fixed'),
        'residual': sum(1 for item in checks if item['fleet44_overlap'] == 'residual'),
        'residual_changed': sum(1 for item in checks if item['fleet44_overlap'] == 'residual-changed'),
        'new': sum(1 for item in checks if item['fleet44_overlap'] == 'new'),
        'unchanged_pass': sum(1 for item in checks if item['fleet44_overlap'] == 'unchanged-pass'),
    },
    'sanity': sanity,
    'sanity_failed': [k for k, v in sanity.items() if not v],
}
(ART / 'static-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')
with (ART / 'pass-fail-matrix.csv').open('w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=['id','status','fleet44_overlap','oracle_ref','rust_ref','oracle_expected','rust_observed','impact','reproduction'])
    writer.writeheader()
    writer.writerows(checks)
print(json.dumps({
    'defect_count': matrix['defect_count'],
    'pass_count': matrix['pass_count'],
    'fleet44_counts': matrix['fleet44_counts'],
    'sanity_failed': matrix['sanity_failed'],
}, indent=2))
