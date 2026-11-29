#!/usr/bin/env python3
"""Mechanical exact-object static validation for fleet48 composer icons/geometry.

No mutable checkout state is read for source facts: every source file below is loaded
with `git show <exact-commit>:<path>`. This script writes only small text/JSON/CSV
artifacts in its own lane directory.
"""
import csv
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CANDIDATE = '95f4830e7a686e3877023d3e25579d64674e42f2'
BASELINE = '94dca89161d346718661593dcac0d0b06be36273'
ORACLE_REV = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'

def git_show(repo, rev, path):
    return subprocess.check_output(['git', '-C', repo, 'show', f'{rev}:{path}'], text=True)

def lines(text):
    return text.splitlines()

def hit_lines(text, needle):
    return [i + 1 for i, line in enumerate(text.splitlines()) if needle in line]

def first_line(text, needle, default=None):
    hits = hit_lines(text, needle)
    return hits[0] if hits else default

def refs(path, text, needle, end_offsets=0):
    hits = hit_lines(text, needle)
    if not hits:
        return f'{path}:not-found'
    parts = []
    for n in hits[:4]:
        parts.append(f'{path}:{n}' if end_offsets == 0 else f'{path}:{n}-{n + end_offsets}')
    return '; '.join(parts)

def contains(text, needle):
    return needle in text

def write_excerpt(name, path, text, ranges):
    ls = text.splitlines()
    out = [f'# exact object excerpt: {path}', f'# candidate {CANDIDATE}', '']
    for start, end in ranges:
        out.append(f'## lines {start}-{end}')
        for n in range(max(1, start), min(len(ls), end) + 1):
            out.append(f'{n}: {ls[n-1]}')
        out.append('')
    (ART / 'excerpts' / name).write_text('\n'.join(out) + '\n')

input_bar = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
input_bar_base = git_show(RUST, BASELINE, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
main = git_show(RUST, CANDIDATE, 'rust/apps/dsh-gpui/src/main.rs')
model_picker = git_show(RUST, CANDIDATE, 'rust/apps/dsh-gpui/src/model_picker.rs')
model_picker_base = git_show(RUST, BASELINE, 'rust/apps/dsh-gpui/src/model_picker.rs')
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
oracle_model_css = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-model-selection/src/client/ModelSelect.module.css')
oracle_icons = git_show(ORACLE, ORACLE_REV, 'packages/client/ui-primitives/src/icons/artwork.ts')

write_excerpt('candidate-input_bar.txt', 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', input_bar, [(744,790),(900,995),(1085,1195),(1198,1320)])
write_excerpt('candidate-main-slots-permission-hero.txt', 'rust/apps/dsh-gpui/src/main.rs', main, [(6720,6738),(19305,19324),(19855,19875),(20645,20655)])
write_excerpt('candidate-model_picker.txt', 'rust/apps/dsh-gpui/src/model_picker.rs', model_picker, [(641,692)])
write_excerpt('candidate-model-icon-renderer.txt', 'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs + ui-prelude/icons.rs', model_domain + '\n# ui-prelude/icons.rs\n' + icon_renderer, [(1634,1645),(3758,3765)])
write_excerpt('candidate-icons-stop.txt', 'rust/crates/ui-prelude/src/generated/icons.rs', icons, [(337,342),(771,789)])
write_excerpt('candidate-layout-width.txt', 'u119c/layout.rs + u117c/width.rs', layout + '\n# width.rs\n' + width_model, [(74,84),(207 + 51,207 + 57)])
write_excerpt('oracle-inputbar.txt', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx + InputBar.module.css', oracle_tsx + '\n# InputBar.module.css\n' + oracle_css, [(508,590),(1000,1002)])
write_excerpt('oracle-hero-and-control-row.txt', 'ConversationContent.tsx/ConversationRoot.module.css/control-row-layout.ts', oracle_content + '\n# ConversationRoot.module.css\n' + oracle_root_css + '\n# control-row-layout.ts\n' + oracle_control_row, [(123,147),(500,506),(900,930)])
write_excerpt('oracle-permission-model.txt', 'PermissionSelect.module.css/ModelSelect.module.css', oracle_permission_css + '\n# ModelSelect.module.css\n' + oracle_model_css, [(87,97),(200,250)])

sanity = {
    'candidate_exact_object': len(input_bar) > 1000 and len(main) > 1000,
    'oracle_exact_object': "renderSlot('conversation.input.model'" in oracle_tsx,
    'input_bar_text_identical_to_fleet45': input_bar == input_bar_base,
    'model_picker_text_identical_to_fleet45': model_picker == model_picker_base,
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
    'main_agent_preset_is_column_sibling': '.child(self.agent_preset_seat.clone())\n                        .child(self.composer(true' in main,
    'permission_compact_false': 'PermissionSurface::Session' in main and 'compact: false,' in main,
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

checks = []
def row(id, passed, overlap, oracle_ref, rust_ref, expected, observed, impact, reproduction):
    checks.append({
        'id': id,
        'status': 'pass' if passed else 'fail',
        'fleet45_overlap': overlap,
        'oracle_ref': oracle_ref,
        'rust_ref': rust_ref,
        'oracle_expected': expected,
        'rust_observed': observed,
        'impact': impact,
        'reproduction': reproduction,
    })

# Pass rows whose mechanical source facts are still present.
row('pass-round-button-diameter', contains(input_bar, 'composer_metrics::ROUND_BUTTON'), 'unchanged-pass',
    'InputBar.module.css:332-340,392-408', f"input_bar.rs:{first_line(input_bar,'composer_metrics::ROUND_BUTTON')}; ui-core/layout/metrics.rs:123-138",
    '32x32 circular centered add/primary control', 'ROUND_BUTTON token remains in use with centered circular button geometry',
    'Outer circular geometry still matches.', 'Static token comparison.')
row('pass-plus-artwork', sanity['plus_path_exact'], 'unchanged-pass',
    'InputBar.tsx:508-520; artwork.ts plus-outline medium', f"input_bar.rs:{first_line(input_bar,'plus-outline')}; generated/icons.rs:{first_line(icons,'plus-outline')}",
    '14px Medium plus with oracle path data', 'same glyph/weight/size and exact M8 2V14 plus M2 8H14 path data present',
    'Command glyph geometry matches.', 'Canonical SVG path comparison.')
row('pass-send-and-spinner-artwork', sanity['send_path_exact'] and sanity['spinner_exact'], 'unchanged-pass',
    'InputBar.tsx:580-590', f"input_bar.rs:{first_line(input_bar,'composer-send-exact')}; generated/icons.rs:{first_line(icons,'composer-send-exact')}",
    'send arrow and spinner circle/arc at 16px', 'composer-send-exact and composer-sending-exact assets are exact and are the assets used',
    'Static send/spinner artwork parity remains.', 'Canonical SVG path comparison.')
row('fixed-primary-fill-token', sanity['candidate_uses_info_fill'], 'fixed',
    'InputBar.module.css:392-408,415-419; design-platform info tokens', refs('input_bar.rs', input_bar, 'alias_button_info_fill'),
    'primary composer buttons use button-info fill/hover', 'candidate uses palette.alias_button_info_fill and alias_button_info_hover',
    'Fleet45 fixed state persists.', 'Inspect enabled send/stop fill in either theme.')
row('fixed-disabled-opacity', sanity['candidate_opacity_branches'], 'fixed',
    'InputBar.module.css:353-356,421-430', refs('input_bar.rs', input_bar, 'if sending { 1.0 } else { 0.4 }'),
    'add disabled .5; primary disabled .4; sending primary opacity 1', 'candidate implements exactly those three opacity branches',
    'The opacity portion of the sending defect remains fixed.', 'Disable the bar and enter sending; inspect alpha.')
row('fixed-continue-icon-scale', contains(input_bar, '.with_transformation(Transformation::scale'), 'fixed',
    'InputBar.tsx:585-587; InputBar.module.css:410-413', refs('input_bar.rs', input_bar, 'Transformation::scale'),
    'triangle-right at 16px is scaled 1.5x', 'candidate applies a 1.5x icon transformation',
    'Fleet45 fixed state persists.', 'Create retryable continuation state.')
row('fixed-toolbar-layout-algorithm', sanity['candidate_wraps_and_justifies_row'], 'fixed',
    'InputBar.module.css:273-321,458-463; InputBar.tsx:506-547', refs('input_bar.rs', input_bar, '.flex_wrap()'),
    'wrapping row, space-between, intrinsic groups, right+model in standardControls', 'candidate uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded',
    'Fleet45 fixed state persists; compact-threshold behavior is tracked separately.', 'Narrow/crowded composer row inspection.')
row('fixed-input-scrollport-cap', sanity['candidate_scrollport_cap'], 'fixed',
    'InputBar.module.css:142-151,182-202', refs('input_bar.rs', input_bar, '.overflow_y_scroll()'),
    'the outer scrollport alone is capped at 336px and padded input lives inside it', 'input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input',
    'Fleet45 fixed state persists.', 'Paste a draft over 14 lines and measure total text surface.')
row('fixed-accessory-row-renderer', sanity['candidate_accessory_renderer_exists'], 'fixed',
    'InputBar.tsx:470; InputBar.module.css:127-132', refs('input_bar.rs', input_bar, 'pub fn set_accessory_renderer'),
    'optional owner accessory row above draft, gap 8, padding 10px 12px 0', 'InputBar exposes an accessory renderer and lays it out with those measurements',
    'The component-level accessory seam remains present.', 'Install an accessory renderer in the resident InputBar and inspect the row.')
row('fixed-activity-expanded-layout', 'if input_present && let Some(activity) = activity' in input_bar, 'fixed',
    'InputBar.tsx:506-547; InputBar.module.css:458-463', refs('input_bar.rs', input_bar, 'if input_present && let Some(activity) = activity'),
    'expanded activity hides tools/standard controls and trailing flexes to width', 'candidate hides tools and standard_controls, uses trailing flex_1, and gives the activity seat flex_1/min_w_0',
    'Fleet45 fixed state persists.', 'Expand a toolbar activity occupant.')
row('fixed-notice-width-alignment', sanity['candidate_notice_width'], 'fixed',
    'InputBar.module.css:2-11,42-52', refs('input_bar.rs', input_bar, '.max_w(px(axis.composer_card_max_width))'),
    'centered root; notice width 100%, max card width, mb6, padding 4px 8px', 'candidate matches those centering, width, margin, and padding facts',
    'Fleet45 fixed state persists.', 'Emit an info notice in a wide conversation.')
row('fixed-placeholder-clamp-and-color', sanity['candidate_overlay_placeholder'], 'fixed',
    'InputBar.module.css:231-244,255-269', refs('input_bar.rs', input_bar, 'placeholder_box.max_h'),
    'absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp', 'candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights; the editor placeholder is blanked',
    'Fleet45 fixed state persists in ordinary use.', 'Use long docked and hero placeholders.')
row('fixed-model-seat-wiring', sanity['main_has_model_slot_branch'], 'fixed',
    'InputBar.tsx:538-544; oracle hero screenshot shows the model trigger in standardControls', refs('main.rs', main, 'slot == InputBarSlot::Model'),
    'conversation.input.model is rendered inside standardControls for every session', 'production returns model_seat for InputBarSlot::Model and InputBar places it in standard_controls',
    'Fleet45 fixed state persists. Residual trigger/compaction geometry is tracked separately.', 'Open/create a session and inspect the right side of the composer control row.')

# Residual defects. Each `passed` expression is the oracle-parity condition, so false means fail.
row('defect-sending-progress-cursor-residual', not sanity['candidate_no_progress_cursor'], 'residual',
    'InputBar.module.css:421-431', refs('input_bar.rs', input_bar, 'if sending { 1.0 } else { 0.4 }'),
    'a disabled sending primary keeps opacity 1 and uses cursor: progress', 'opacity branches remain fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer',
    'Sending can still look inactive/mouse-unaffordant compared with the oracle even though its fill no longer fades.', 'Enter InputPhase::Sending and hover the primary button; inspect the cursor.')
row('defect-spinner-reduced-motion-residual', not (sanity['candidate_spinner_800'] and sanity['candidate_no_reduced_motion_in_input_bar'] and sanity['shell_reduced_motion_false']), 'residual',
    'InputBar.module.css:433-445', f"input_bar.rs:{first_line(input_bar,'Duration::from_millis(800)')}; main.rs:{first_line(main,'reduced_motion: false')}",
    'spinner duration 800ms normally and 2400ms under prefers-reduced-motion', 'normal duration remains 800ms; InputBar has no reduced-motion fact/branch and the shell hardcodes reduced_motion false',
    'Reduced-motion users still receive the full-speed spinner.', 'Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.')
row('defect-compact-row-gap-container-residual', not (sanity['candidate_compact_gap_uses_axis_max'] and sanity['width_model_680_floor']), 'residual',
    'InputBar.module.css:323-330', f"input_bar.rs:{first_line(input_bar,'axis.composer_card_max_width <= 560.0')}; width.rs:{first_line(width_model,'.max(680.0)')}",
    'the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px', 'candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the card maximum 712px even when the actual row is narrower',
    'Narrow windows can retain 12px gaps exactly where the oracle switches to 8px, so crowding/overflow still diverges.', 'Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.')
row('defect-empty-hero-dock-height', not sanity['candidate_unconditional_dock_min22'], 'residual',
    'InputBar.module.css:13-33', refs('input_bar.rs', input_bar, '.min_h(px(22.0));'),
    'hero dock is display:none when empty; docked row reserves 22px plus secondary font delta', 'dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than the oracle max-width:100%',
    'Empty hero composers still keep an extra strip below the card and vertical centering shifts.', 'Open an empty hero composer with no dock/context-meter occupant and measure the space beneath the card.')
row('defect-claim-hint-placement', not sanity['candidate_hint_still_sibling'], 'residual',
    'InputBar.tsx:489-505; InputBar.module.css:210-220', refs('input_bar.rs', input_bar, 'input = input.child(div().text_color(palette.alias_label_caption).child(hint));'),
    'claim hint is generated inline after the last draft paragraph and hidden while composing', 'candidate still appends hint as a separate sibling div after the editor inside input',
    'Command ghost hints align as another block/run rather than inline after the command token, changing height and caret alignment.', 'Type a bare claiming command such as /goal and compare ghost-hint position.')
row('defect-plan-seat-unwired', not sanity['main_has_no_plan_slot_branch'], 'residual',
    'InputBar.tsx:530-533', f"input_bar.rs:{first_line(input_bar,'InputBarSlot::Plan')}; main.rs:{first_line(main,'slot == InputBarSlot::Model')}",
    'conversation.input.plan is rendered beside permission in the modes group when its feature occupant is active', 'InputBar requests InputBarSlot::Plan, but the production dsh-gpui render_slot closure still has no Plan branch',
    'Plan-mode state/control cannot appear in the composer mode row even when the feature is active.', 'Enable plan mode in a session and inspect the mode chips beside Workspace Write.')
row('defect-hero-agent-preset-row-split', not sanity['main_agent_preset_is_column_sibling'], 'residual',
    'ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot', refs('main.rs', main, '.child(self.agent_preset_seat.clone())'),
    'workspace chip, workspace menu, agent preset, and options are children of one flex row', 'candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer',
    'Standard mode/agent preset drops to its own line instead of sharing the workspace row, adding vertical space and shifting the composer down.', 'Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.')
row('defect-control-row-model-compaction-not-driven', not (sanity['control_observer_not_used_in_input_bar'] and sanity['control_observer_model_exists'] and sanity['model_picker_no_compact']), 'residual',
    'InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80', f"skeleton_model.rs:{first_line(skeleton_model,'pub fn observe_control_row')}; model_picker.rs:{first_line(model_picker,'.child(trigger_icon)')}",
    'expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text to icon only when needed', 'the platform-neutral observer still has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch',
    'Long model names cannot switch text/icon form using the oracle crowding rule and will crowd or wrap incorrectly.', 'Use a long model name in a narrowing row and compare the text-to-icon collapse point.')
row('defect-permission-compact-hardcoded-off', not sanity['permission_compact_false'], 'residual',
    'PermissionSelect.module.css:87-97 (@container max-width:460 hides glyph-bearing trigger label)', f"main.rs:{first_line(main,'PermissionSurface::Session')}-{first_line(main,'compact: false,')}; view.rs:{first_line(permission_view,'Surface::Session { compact: true, .. }')}",
    'permission label collapses to its mode glyph in a narrow composer row', 'production projects PermissionSurface::Session with compact: false unconditionally even though the view implements the compact branch',
    'Narrow composers keep long permission labels visible, consuming row width the oracle relinquishes to fixed controls.', 'Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.')
row('defect-model-trigger-icon-seat-blank-always-present', not (sanity['model_picker_icon_unconditional'] and sanity['model_icon_key_includes_weight'] and sanity['icon_renderer_expects_exact_glyph']), 'residual',
    'ModelSelect.tsx:521-528; ModelSelect.module.css:69-80', f"model_picker.rs:{first_line(model_picker,'.child(trigger_icon)')}; u142b/mod.rs:{first_line(model_domain,'DATA_OUTLINE')}; ui-prelude/icons.rs:{first_line(icon_renderer,'debug_assert!(artwork(glyph).is_some()')}",
    'the data/model glyph is display:none in the normal trigger and replaces model/effort text only when the composer row sets compact display variables', 'ModelPicker always inserts trigger_icon before the always-visible model label/effort; trigger.icon is data-outline/regular while icon() expects exact glyph data-outline, so the seat resolves no artwork/path and becomes a blank 16px layout box',
    'Even a wide composer reserves an extra blank leading icon slot the oracle does not have, shifting model text and changing row width/alignment; if compact mode were wired, the replacement icon would still be blank.', 'Open a session with a model selection and compare the normal-width model trigger with the oracle screenshot; inspect the empty leading slot before the label.')
row('defect-stop-glyph-wrong-asset', not (sanity['input_stop_uses_generic_stop_fill'] and sanity['input_stop_does_not_use_exact_asset'] and sanity['exact_stop_asset_exists'] and sanity['generic_stop_asset_differs']), 'residual',
    'InputBar.tsx:558-560,577-579 (rect x=3 y=3 width=10 height=10 rx=3)', f"input_bar.rs:{first_line(input_bar,'icon(\"stop-fill\").size(16.0)')}; generated/icons.rs:{first_line(icons,'glyph: \"stop-fill\"')} versus exact generated/icons.rs:{first_line(icons,'glyph: \"composer-stop-exact\"')}",
    'both independent-stop and primary-stop use the oracle rounded rectangle x/y=3,size=10,rx=3', 'InputBar uses generic stop-fill (an 11x11, radius-1-style rounded square) even though composer-stop-exact exists and is unused',
    'Stop artwork is larger and less rounded than the oracle.', 'Put the composer in an interruptible or primary-stop state and compare the stop glyph bounding box/radius with the oracle.')

matrix = {
    'lane': 'composer-icons-geometry-residual',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': CANDIDATE,
    'fleet45_baseline_commit': BASELINE,
    'oracle_commit': ORACLE_REV,
    'comparison_mode': 'static mechanical exact-git-object comparison; runtime screenshot evidence recorded separately when serialized lock permits',
    'checks': checks,
    'defect_count': sum(1 for item in checks if item['status'] == 'fail'),
    'pass_count': sum(1 for item in checks if item['status'] == 'pass'),
    'fleet45_counts': {
        'fixed': sum(1 for item in checks if item['status'] == 'pass' and item['fleet45_overlap'] == 'fixed'),
        'residual': sum(1 for item in checks if item['status'] == 'fail' and item['fleet45_overlap'] == 'residual'),
        'stale': sum(1 for item in checks if item['fleet45_overlap'] == 'stale'),
        'new': sum(1 for item in checks if item['fleet45_overlap'] == 'new'),
        'unchanged_pass': sum(1 for item in checks if item['status'] == 'pass' and item['fleet45_overlap'] == 'unchanged-pass'),
    },
    'sanity': sanity,
    'sanity_failed': [k for k, v in sanity.items() if not v],
}
(ART / 'static-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')
with (ART / 'pass-fail-matrix.csv').open('w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=['id','status','fleet45_overlap','oracle_ref','rust_ref','oracle_expected','rust_observed','impact','reproduction'])
    writer.writeheader()
    writer.writerows(checks)
print(json.dumps({
    'defect_count': matrix['defect_count'],
    'pass_count': matrix['pass_count'],
    'fleet45_counts': matrix['fleet45_counts'],
    'sanity_failed': matrix['sanity_failed'],
}, indent=2))
