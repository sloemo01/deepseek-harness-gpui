#!/usr/bin/env python3
"""Exact-object mechanical static validation for fleet50 composer icon/geometry rows.

This does not execute the product and does not trust the mutable checkouts: every
compared source string is read through `git show <exact-commit>:<path>`.
"""
import csv
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CANDIDATE = '2af33fae601a4cfcadca2582fa313f4737286564'
ORACLE_REV = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'

def git_show(repo, rev, path):
    return subprocess.check_output(['git', '-C', repo, 'show', f'{rev}:{path}'], text=True)

def lines(text):
    return text.splitlines()

def find_line(text, needle, occurrence=1):
    seen = 0
    for i, line in enumerate(text.splitlines(), 1):
        if needle in line:
            seen += 1
            if seen == occurrence:
                return i
    return None

def ref(path, text, needle, occurrence=1):
    line = find_line(text, needle, occurrence)
    return f'{path}:{line}' if line else f'{path}:PATTERN-NOT-FOUND({needle})'

src = {}
rust_paths = {
    'input': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'main': 'rust/apps/dsh-gpui/src/main.rs',
    'model_picker': 'rust/apps/dsh-gpui/src/model_picker.rs',
    'permission_view': 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',
    'skeleton_model': 'rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs',
    'icons': 'rust/crates/ui-prelude/src/generated/icons.rs',
    'icon_renderer': 'rust/crates/ui-prelude/src/icons.rs',
    'model_domain': 'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs',
    'layout': 'rust/crates/client/ui-conversation/src/units/u119c/layout.rs',
    'width': 'rust/crates/client/ui-conversation/src/units/u117c/width.rs',
}
oracle_paths = {
    'oracle_tsx': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',
    'oracle_css': 'packages/client/ui-conversation/src/client/skeleton/InputBar.module.css',
    'oracle_content': 'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',
    'oracle_root_css': 'packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',
    'oracle_control_row': 'packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts',
    'oracle_permission_css': 'packages/client/ui-permission-presets/src/client/PermissionSelect.module.css',
    'oracle_model_tsx': 'packages/client/ui-model-selection/src/client/ModelSelect.tsx',
    'oracle_model_css': 'packages/client/ui-model-selection/src/client/ModelSelect.module.css',
    'oracle_icons': 'packages/client/ui-primitives/src/icons/artwork.ts',
}
for key, path in rust_paths.items():
    src[key] = git_show(RUST, CANDIDATE, path)
for key, path in oracle_paths.items():
    src[key] = git_show(ORACLE, ORACLE_REV, path)

def has(key, needle):
    return needle in src[key]

def missing(key, needle):
    return needle not in src[key]

facts = {
    'candidate_input_exact_nonempty': len(src['input']) > 10000,
    'oracle_input_exact_nonempty': len(src['oracle_tsx']) > 10000,
    'round_button_32_geometry': all(has('input', x) for x in ['composer_metrics::ROUND_BUTTON', 'composer_metrics::ROUND_BUTTON / 2.0', '.items_center()', '.justify_center()']),
    'primary_fill_and_hover_info_tokens': all(has('input', x) for x in ['alias_button_info_fill', 'alias_button_info_hover']),
    'exact_opacity_branches': has('input', 'if sending { 1.0 } else { 0.4 }') and has('input', '0.5'),
    'no_cursor_progress_anywhere': missing('input', 'cursor_progress') and missing('input', 'CursorStyle::Progress'),
    'only_enabled_buttons_get_pointer': has('input', '.when(!disabled, |button|') and has('input', 'button.cursor_pointer()'),
    'spinner_800ms': has('input', 'Animation::new(Duration::from_millis(800))'),
    'no_reduced_motion_in_composer': missing('input', 'reduced_motion') and missing('input', 'prefers-reduced-motion'),
    'shell_hardcodes_reduced_motion_false': has('main', 'reduced_motion: false') and has('main', 'set_reduced_motion(false'),
    'plus_exact_path_and_medium_14': all(has('icons', x) for x in ['glyph: "plus-outline"', 'M8 2V14', 'M2 8H14']) and has('input', 'icon("plus-outline").weight(IconWeight::Medium).size(14.0)'),
    'oracle_plus_exact_path': all(has('oracle_icons', x) for x in ["'plus-outline'", 'M8 2V14', 'M2 8H14']),
    'send_exact_asset_used': has('input', 'icon("composer-send-exact").size(16.0)') and has('icons', 'M8.3125 0.980183'),
    'oracle_send_exact_path': has('oracle_tsx', 'M8.3125 0.980183'),
    'spinner_exact_asset_used': has('input', '"composer-sending-exact"') and has('icons', 'M8 2a6 6 0 0 1 6 6'),
    'oracle_spinner_exact_path': has('oracle_tsx', 'M8 2a6 6 0 0 1 6 6'),
    'continue_scale_1_5': has('input', 'Transformation::scale') and has('input', '1.5, 1.5'),
    'row_wrap_space_between_groups': all(has('input', x) for x in ['.flex_wrap()', '.justify_between()', 'standard_controls']),
    'compact_gap_basis_is_max_width_not_row': has('input', 'axis.composer_card_max_width <= 560.0'),
    'width_model_680_floor': has('width', '.max(680.0)'),
    'layout_card_width_content_plus_32': has('layout', 'composer_card_max_width: content_width + 32.0'),
    'oracle_compact_container_query': has('oracle_css', '@container (max-width: 560px)'),
    'input_scrollport_cap': all(has('input', x) for x in ['.max_h(px(composer_metrics::TEXT_MAX_HEIGHT))', '.overflow_y_scroll()']),
    'accessory_renderer_exists': has('input', 'pub fn set_accessory_renderer'),
    'activity_expanded_layout': all(has('input', x) for x in ['facts.activity_expanded', 'div().flex().flex_1()', 'standard_controls = standard_controls.hidden()']),
    'notice_width_alignment': has('input', '.max_w(px(axis.composer_card_max_width))') and has('input', '.mb(px(6.0))'),
    'placeholder_overlay_clamp': all(has('input', x) for x in ['placeholder_box.max_h(px(composer_text.line_height * 2.0))', '.whitespace_nowrap().text_ellipsis()']),
    'model_slot_requested_and_rendered': has('input', 'InputBarSlot::Model') and has('main', 'if slot == InputBarSlot::Model'),
    'dock_row_unconditional_min22': has('input', 'let mut dock_row = div()') and has('input', '.min_h(px(22.0));') and has('input', 'root.child(dock_row)'),
    'oracle_hero_empty_dock_hidden': has('oracle_css', '.hero .dock:empty'),
    'oracle_docked_minheight_font_delta': has('oracle_css', 'min-height: calc(22px + var(--dsh-content-font-delta-secondary, 0px))'),
    'claim_hint_is_sibling_block': has('input', 'input = input.child(div().text_color(palette.alias_label_caption).child(hint));'),
    'oracle_claim_hint_generated_inline': has('oracle_css', '.input p:last-child::after'),
    'plan_requested_but_no_main_branch': has('input', 'InputBarSlot::Plan') and missing('main', 'slot == InputBarSlot::Plan'),
    'oracle_plan_rendered': has('oracle_tsx', "renderSlot('conversation.input.plan'"),
    'hero_agent_preset_column_sibling': has('main', '.child(self.agent_preset_seat.clone())'),
    'oracle_hero_agent_same_row': has('oracle_content', "renderSlot('conversation.hero.agentPreset', {})") and has('oracle_root_css', '.heroWorkspaceRow'),
    'control_observer_exists_only_platform_neutral': has('skeleton_model', 'pub fn observe_control_row'),
    'control_observer_not_used_in_inputbar': missing('input', 'observe_control_row') and missing('input', 'ControlRowObserver'),
    'oracle_control_measurement_exact': has('oracle_control_row', "row.toggleAttribute('data-model-compact', needed > available)"),
    'model_picker_no_compact_fact_or_branch': missing('model_picker', 'compact'),
    'model_icon_unconditionally_inserted': has('model_picker', 'let trigger_icon = icon(trigger.icon).size(16.0);') and has('model_picker', '.child(trigger_icon)'),
    'model_icon_glyph_now_resolves': has('model_domain', 'pub const MODEL_COMMAND_ICON_GLYPH: &str = "data-outline";') and has('model_domain', 'icon: MODEL_COMMAND_ICON_GLYPH') and has('icons', 'glyph: "data-outline"'),
    'oracle_model_icon_hidden_by_default': has('oracle_model_css', 'display: var(--dsh-composer-model-icon-display, none)'),
    'oracle_model_text_visible_by_default': has('oracle_model_css', 'display: var(--dsh-composer-model-text-display, block)'),
    'permission_compact_false_constructor': has('main', 'PermissionSurface::Session') and has('main', 'compact: false'),
    'permission_view_compact_branch_exists': has('permission_view', 'Surface::Session { compact: true, .. }'),
    'oracle_permission_container_rule': has('oracle_permission_css', '@container (max-width: 460px)'),
    'stop_uses_generic_asset': has('input', 'icon("stop-fill").size(16.0)'),
    'exact_stop_asset_unused': missing('input', 'composer-stop-exact') and has('icons', 'glyph: "composer-stop-exact"') and has('icons', 'rect x="3" y="3" width="10" height="10" rx="3"'),
    'generic_stop_asset_differs': has('icons', 'M12.5 2.5H3.5'),
    'oracle_stop_exact_rect': has('oracle_tsx', '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />'),
}

# concise exact-source references used in the matrix
R = {
    'button': ref(rust_paths['input'], src['input'], 'fn circular_button'),
    'button_size': ref(rust_paths['input'], src['input'], '.w(px(composer_metrics::ROUND_BUTTON))'),
    'opacity': ref(rust_paths['input'], src['input'], 'if sending { 1.0 } else { 0.4 }'),
    'cursor': ref(rust_paths['input'], src['input'], 'button.cursor_pointer()'),
    'plus': ref(rust_paths['input'], src['input'], 'icon("plus-outline")'),
    'compact_gap': ref(rust_paths['input'], src['input'], 'axis.composer_card_max_width <= 560.0'),
    'stop1': ref(rust_paths['input'], src['input'], 'icon("stop-fill").size(16.0)', 1),
    'stop2': ref(rust_paths['input'], src['input'], 'icon("stop-fill").size(16.0)', 2),
    'spinner': ref(rust_paths['input'], src['input'], 'Duration::from_millis(800)'),
    'continue': ref(rust_paths['input'], src['input'], 'Transformation::scale'),
    'send': ref(rust_paths['input'], src['input'], 'composer-send-exact'),
    'row': ref(rust_paths['input'], src['input'], '.flex_wrap()'),
    'dock': ref(rust_paths['input'], src['input'], 'let mut dock_row = div()'),
    'dock_min': ref(rust_paths['input'], src['input'], '.min_h(px(22.0));'),
    'hint': ref(rust_paths['input'], src['input'], 'input = input.child(div().text_color'),
    'scroll': ref(rust_paths['input'], src['input'], '.max_h(px(composer_metrics::TEXT_MAX_HEIGHT))'),
    'accessory': ref(rust_paths['input'], src['input'], 'pub fn set_accessory_renderer'),
    'model_slot': ref(rust_paths['main'], src['main'], 'if slot == InputBarSlot::Model'),
    'hero_agent': ref(rust_paths['main'], src['main'], '.child(self.agent_preset_seat.clone())'),
    'permission_project': ref(rust_paths['main'], src['main'], 'compact: false', 2),
    'reduced_shell': ref(rust_paths['main'], src['main'], 'set_reduced_motion(false'),
    'model_trigger_icon': ref(rust_paths['model_picker'], src['model_picker'], '.child(trigger_icon)'),
    'model_icon_glyph': ref(rust_paths['model_domain'], src['model_domain'], 'icon: MODEL_COMMAND_ICON_GLYPH'),
    'permission_branch': ref(rust_paths['permission_view'], src['permission_view'], 'Surface::Session { compact: true, .. }'),
    'observer': ref(rust_paths['skeleton_model'], src['skeleton_model'], 'pub fn observe_control_row'),
    'layout_floor': ref(rust_paths['width'], src['width'], '.max(680.0)'),
    'axis': ref(rust_paths['layout'], src['layout'], 'composer_card_max_width: content_width + 32.0'),
    'exact_stop': ref(rust_paths['icons'], src['icons'], 'glyph: "composer-stop-exact"'),
    'generic_stop': ref(rust_paths['icons'], src['icons'], 'glyph: "stop-fill"'),
}

checks = []
def row(id, status, overlap, oracle_ref, rust_ref, expected, observed, impact, reproduction, evidence):
    checks.append({
        'id': id, 'status': status, 'fleet45_overlap': overlap,
        'oracle_ref': oracle_ref, 'rust_ref': rust_ref,
        'oracle_expected': expected, 'rust_observed': observed,
        'impact': impact, 'reproduction': reproduction, 'mechanical_evidence': evidence,
    })

# Passes revalidated at exact 2af33fa.
row('pass-round-button-diameter', 'pass', 'unchanged-pass', 'InputBar.module.css:332-340,392-408', f"{R['button_size']}; {R['button']}", '32x32 circular centered add/primary control', 'w/h composer_metrics::ROUND_BUTTON, half-radius, centered flex remain exact', 'Outer circular geometry matches.', 'Static token comparison.', ['round_button_32_geometry'])
row('pass-plus-artwork', 'pass', 'unchanged-pass', 'InputBar.tsx:508-520; artwork.ts:36', f"{R['plus']}; rust/crates/ui-prelude/src/generated/icons.rs:99-103", '14px medium plus with oracle path data', 'same glyph/weight/size and exact M8 2V14/M2 8H14 path data present', 'Command glyph geometry matches.', 'Canonical SVG path comparison.', ['plus_exact_path_and_medium_14','oracle_plus_exact_path'])
row('pass-send-and-spinner-artwork', 'pass', 'unchanged-pass', 'InputBar.tsx:580-590', f"{R['send']}; {R['spinner']}; rust/crates/ui-prelude/src/generated/icons.rs:771-782", 'send arrow and spinner circle/arc at 16px', 'composer-send-exact and composer-sending-exact assets are exact and used', 'Static send/spinner artwork parity remains.', 'Canonical SVG path comparison.', ['send_exact_asset_used','oracle_send_exact_path','spinner_exact_asset_used','oracle_spinner_exact_path'])
row('pass-primary-fill-token', 'pass', 'unchanged-pass', 'InputBar.module.css:392-408,415-419', f"{R['button']}", 'primary buttons use button-info fill/hover', 'candidate uses palette.alias_button_info_fill/hover', 'Fleet45 fill parity remains.', 'Inspect enabled send/stop fill in either theme.', ['primary_fill_and_hover_info_tokens'])
row('pass-disabled-opacity', 'pass', 'unchanged-pass', 'InputBar.module.css:353-356,421-430', R['opacity'], 'add disabled .5; primary disabled .4; sending primary opacity 1', 'candidate implements those opacity branches', 'Opacity parity remains.', 'Disable the bar and enter sending; inspect alpha.', ['exact_opacity_branches'])
row('pass-continue-icon-scale', 'pass', 'unchanged-pass', 'InputBar.tsx:585-587; InputBar.module.css:410-413', R['continue'], 'triangle-right at 16px is scaled 1.5x', 'candidate applies Transformation::scale(size(1.5,1.5))', 'Small continuation glyph defect remains fixed.', 'Create retryable continuation state.', ['continue_scale_1_5'])
row('pass-toolbar-layout-algorithm', 'pass', 'unchanged-pass', 'InputBar.module.css:273-321,458-463; InputBar.tsx:506-547', R['row'], 'wrapping row, space-between, intrinsic groups, right+model in standardControls', 'candidate uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded', 'Basic row structure matches; compact triggering is separately defective.', 'Narrow/crowded composer row inspection.', ['row_wrap_space_between_groups','activity_expanded_layout'])
row('pass-input-scrollport-cap', 'pass', 'unchanged-pass', 'InputBar.module.css:142-151,182-202', R['scroll'], 'outer scrollport alone is capped at 336px and padded input lives inside it', 'input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input', '340px-cap geometry defect remains fixed.', 'Paste a draft over 14 lines and measure total text surface.', ['input_scrollport_cap'])
row('pass-accessory-row-renderer', 'pass', 'unchanged-pass', 'InputBar.tsx:470; InputBar.module.css:127-132', R['accessory'], 'optional owner accessory row above draft, gap 8, padding 10px 12px 0', 'InputBar exposes an accessory renderer and lays it out with those measurements', 'Component-level accessory seam remains present.', 'Install an accessory renderer in the resident InputBar.', ['accessory_renderer_exists'])
row('pass-notice-width-alignment', 'pass', 'unchanged-pass', 'InputBar.module.css:2-11,42-52', ref(rust_paths['input'], src['input'], '.max_w(px(axis.composer_card_max_width))'), 'centered root; notice width 100%, max card width, mb6, padding 4px 8px', 'candidate matches centering, width, margin, and padding facts', 'Notice-width defect remains fixed.', 'Emit an info notice in a wide conversation.', ['notice_width_alignment'])
row('pass-placeholder-clamp-and-color', 'pass', 'unchanged-pass', 'InputBar.module.css:231-269', ref(rust_paths['input'], src['input'], 'placeholder_box.max_h'), 'absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp', 'candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights', 'Placeholder color/layout remains fixed in ordinary use.', 'Use long docked and hero placeholders.', ['placeholder_overlay_clamp'])
row('pass-model-seat-wiring', 'pass', 'unchanged-pass', 'InputBar.tsx:538-544', R['model_slot'], 'conversation.input.model is rendered inside standardControls for every session', 'production returns model_seat for InputBarSlot::Model; InputBar places it in standard_controls', 'The earlier missing-model-seat defect remains fixed. Trigger/compaction geometry is separately defective.', 'Open/create a session and inspect the right side of the composer control row.', ['model_slot_requested_and_rendered'])
row('pass-model-icon-asset-resolution-partial-fix', 'pass', 'fixed', 'ModelSelect.tsx:521; ui-primitives data-outline artwork', f"{R['model_icon_glyph']}; rust/crates/ui-prelude/src/generated/icons.rs:477-481", 'when the model glyph is shown, it must resolve to data-outline artwork', '2af33fa now uses MODEL_COMMAND_ICON_GLYPH="data-outline", and that exact glyph exists; the fleet45 invalid data-outline/regular lookup is fixed', 'The icon no longer renders as an empty box when shown. Visibility/compaction remains defective below.', 'Inspect normal and compact model triggers.', ['model_icon_glyph_now_resolves'])

# Residual failures at exact 2af33fa.
row('defect-sending-progress-cursor-residual', 'fail', 'residual', 'InputBar.module.css:421-431', f"{R['opacity']}; {R['cursor']}", 'a disabled sending primary keeps opacity 1 and uses cursor: progress', 'opacity branches remain correct, but no progress cursor branch exists; only enabled controls receive cursor_pointer', 'Sending still lacks the oracle progress mouse affordance.', 'Enter InputPhase::Sending and hover the primary button; inspect cursor.', ['no_cursor_progress_anywhere','only_enabled_buttons_get_pointer'])
row('defect-spinner-reduced-motion-residual', 'fail', 'residual', 'InputBar.module.css:433-445', f"{R['spinner']}; {R['reduced_shell']}", 'spinner duration 800ms normally and 2400ms under prefers-reduced-motion', 'normal duration remains hardcoded at 800ms; InputBar has no reduced-motion branch and shell motion facts are hardcoded false', 'Reduced-motion users still receive full-speed rotation.', 'Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.', ['spinner_800ms','no_reduced_motion_in_composer','shell_hardcodes_reduced_motion_false'])
row('defect-compact-row-gap-container-residual', 'fail', 'residual', 'InputBar.module.css:323-330', f"{R['compact_gap']}; {R['axis']}; {R['layout_floor']}", 'the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px', 'candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the nominal card maximum 712px even when the actual row is narrower', 'Narrow windows can retain 12px gaps exactly where the oracle switches to 8px.', 'Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.', ['compact_gap_basis_is_max_width_not_row','width_model_680_floor','layout_card_width_content_plus_32','oracle_compact_container_query'])
row('defect-empty-hero-dock-height', 'fail', 'residual', 'InputBar.module.css:13-33', f"{R['dock']}; {R['dock_min']}", 'hero dock is display:none when empty; docked row reserves 22px plus secondary font delta', 'dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than max-width:100%', 'Empty hero composers still keep an extra strip below the card and vertical centering shifts.', 'Open an empty hero composer with no dock/context-meter occupant and measure space beneath the card.', ['dock_row_unconditional_min22','oracle_hero_empty_dock_hidden','oracle_docked_minheight_font_delta'])
row('defect-claim-hint-placement', 'fail', 'residual', 'InputBar.tsx:489-505; InputBar.module.css:210-220', R['hint'], 'claim hint is generated inline after the last draft paragraph and hidden while composing', 'candidate still appends hint as a separate sibling div after the editor inside input', 'Command ghost hints align as another block/run rather than inline after the command token.', 'Type a bare claiming command such as /goal and compare ghost-hint position.', ['claim_hint_is_sibling_block','oracle_claim_hint_generated_inline'])
row('defect-plan-seat-unwired', 'fail', 'residual', 'InputBar.tsx:530-533', f"{ref(rust_paths['input'], src['input'], 'InputBarSlot::Plan')}; rust/apps/dsh-gpui/src/main.rs:18931-18967", 'conversation.input.plan is rendered beside permission in the modes group when active', 'InputBar requests InputBarSlot::Plan, but production render_slot still has no Plan branch and falls through to None', 'Plan-mode state/control cannot appear in the composer mode row.', 'Enable plan mode in a session and inspect mode chips beside Workspace Write.', ['plan_requested_but_no_main_branch','oracle_plan_rendered'])
row('defect-hero-agent-preset-row-split', 'fail', 'residual', 'ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot', R['hero_agent'], 'workspace chip/menu, agent preset, and options are children of one flex row', 'candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer', 'Standard mode/agent preset drops to its own line, adding vertical space and shifting the composer down.', 'Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.', ['hero_agent_preset_column_sibling','oracle_hero_agent_same_row'])
row('defect-control-row-model-compaction-not-driven', 'fail', 'residual', 'InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80', f"{R['observer']}; {R['row']}; {R['model_trigger_icon']}", 'expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text to icon only when needed', 'the observer has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch', 'Long model names cannot switch text/icon form using the oracle crowding rule and will crowd or wrap incorrectly.', 'Use a long model name in a narrowing row and compare the text-to-icon collapse point.', ['control_observer_exists_only_platform_neutral','control_observer_not_used_in_inputbar','oracle_control_measurement_exact','model_picker_no_compact_fact_or_branch'])
row('defect-permission-compact-hardcoded-off', 'fail', 'residual', 'PermissionSelect.module.css:87-97', f"{R['permission_project']}; {R['permission_branch']}", 'permission label collapses to its mode glyph in a narrow composer row', 'production projects PermissionSurface::Session with compact:false even though the view implements compact:true rendering', 'Narrow composers keep long permission labels visible, consuming row width the oracle relinquishes.', 'Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.', ['permission_compact_false_constructor','permission_view_compact_branch_exists','oracle_permission_container_rule'])
row('defect-model-trigger-icon-always-visible-and-uncompacted', 'fail', 'residual', 'ModelSelect.tsx:521-528; ModelSelect.module.css:69-80', f"{R['model_trigger_icon']}; {R['model_icon_glyph']}", 'the data/model glyph is display:none in the normal trigger and replaces model/effort text only when the composer row sets compact display variables', 'the invalid blank glyph lookup is fixed at 2af33fa, but ModelPicker still unconditionally inserts the now-visible data-outline icon before the always-visible model label/effort', 'Even a wide composer shows/reserves a leading icon the oracle hides, shifting model text and changing row width/alignment; compact replacement still cannot occur.', 'Open a session with a model selection and compare the normal-width model trigger with oracle; inspect the leading data icon before the label.', ['model_icon_unconditionally_inserted','model_icon_glyph_now_resolves','oracle_model_icon_hidden_by_default','oracle_model_text_visible_by_default','model_picker_no_compact_fact_or_branch'])
row('defect-stop-glyph-wrong-asset', 'fail', 'residual', 'InputBar.tsx:548-579 (rect x=3 y=3 width=10 height=10 rx=3)', f"{R['stop1']}; {R['stop2']}; {R['generic_stop']} versus unused {R['exact_stop']}", 'both independent-stop and primary-stop use the oracle rounded rectangle x/y=3,size=10,rx=3', 'InputBar uses generic stop-fill (an 11x11-radius-1-style rounded square) even though composer-stop-exact exists and is unused', 'Stop artwork remains larger and less rounded than oracle.', 'Put the composer in interruptible or primary-stop state and compare glyph bounding box/radius.', ['stop_uses_generic_asset','exact_stop_asset_unused','generic_stop_asset_differs','oracle_stop_exact_rect'])

for item in checks:
    missing_facts = [name for name in item['mechanical_evidence'] if not facts.get(name, False)]
    item['missing_mechanical_evidence'] = missing_facts

matrix = {
    'lane': 'composer-icons-geometry-residual',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': CANDIDATE,
    'oracle_commit': ORACLE_REV,
    'comparison_mode': 'static mechanical exact-git-object comparison; no runtime binary was available for exact fleet50 candidate when generated',
    'checks': checks,
    'defect_count': sum(1 for item in checks if item['status'] == 'fail'),
    'pass_count': sum(1 for item in checks if item['status'] == 'pass'),
    'fleet45_overlap_counts': {
        key: sum(1 for item in checks if item['fleet45_overlap'] == key)
        for key in sorted({item['fleet45_overlap'] for item in checks})
    },
    'facts': facts,
    'facts_false': [k for k, v in facts.items() if not v],
    'rows_with_missing_evidence': {item['id']: item['missing_mechanical_evidence'] for item in checks if item['missing_mechanical_evidence']},
}
(ART / 'static-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')
with (ART / 'pass-fail-matrix.csv').open('w', newline='') as f:
    fieldnames = ['id','status','fleet45_overlap','oracle_ref','rust_ref','oracle_expected','rust_observed','impact','reproduction']
    writer = csv.DictWriter(f, fieldnames=fieldnames)
    writer.writeheader()
    for item in checks:
        writer.writerow({key: item[key] for key in fieldnames})
print(json.dumps({
    'defect_count': matrix['defect_count'],
    'pass_count': matrix['pass_count'],
    'fleet45_overlap_counts': matrix['fleet45_overlap_counts'],
    'facts_false': matrix['facts_false'],
    'rows_with_missing_evidence': matrix['rows_with_missing_evidence'],
}, indent=2))
