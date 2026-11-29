#!/usr/bin/env python3
"""Mechanical static revalidation for fleet44 composer-icons-geometry-residual.

Reads exact git objects only. The check rows classify every fleet40 composer
geometry defect at candidate 2675a9d and add currently visible row-integration
mismatches found by the same oracle comparison.
"""
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CANDIDATE = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'


def git_show(repo, rev, path):
    return subprocess.check_output(['git', '-C', repo, 'show', f'{rev}:{path}'], text=True)


def contains(text, needle):
    return needle in text

input_bar = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
main = git_show(RUST, CANDIDATE, 'rust/apps/dsh-gpui/src/main.rs')
composer_view = git_show(RUST, CANDIDATE, 'rust/crates/ui-prelude/src/composer_view.rs')
icons = git_show(RUST, CANDIDATE, 'rust/crates/ui-prelude/src/generated/icons.rs')
layout = git_show(RUST, CANDIDATE, 'rust/crates/client/ui-conversation/src/units/u119c/layout.rs')
oracle_tsx = git_show(ORACLE, 'HEAD', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
oracle_css = git_show(ORACLE, 'HEAD', 'packages/client/ui-conversation/src/client/skeleton/InputBar.module.css')
oracle_content = git_show(ORACLE, 'HEAD', 'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx')
oracle_control_row = git_show(ORACLE, 'HEAD', 'packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts')
oracle_permission_css = git_show(ORACLE, 'HEAD', 'packages/client/ui-permission-presets/src/client/PermissionSelect.module.css')
oracle_icons = git_show(ORACLE, 'HEAD', 'packages/client/ui-primitives/src/icons/artwork.ts')
oracle_commit = subprocess.check_output(['git', '-C', ORACLE, 'rev-parse', 'HEAD'], text=True).strip()

checks = []

def row(id, status, overlap, oracle_ref, rust_ref, expected, observed, impact, reproduction):
    checks.append({
        'id': id,
        'status': status,
        'fleet40_overlap': overlap,
        'oracle_ref': oracle_ref,
        'rust_ref': rust_ref,
        'oracle_expected': expected,
        'rust_observed': observed,
        'impact': impact,
        'reproduction': reproduction,
    })

# Carried-forward passes and fixed fleet40 findings.
row('pass-round-button-diameter', 'pass', 'unchanged-pass',
    'InputBar.module.css:332-340,392-400',
    'input_bar.rs:754-763; metrics.rs composer::ROUND_BUTTON',
    '32x32 circular centered control',
    'w/h composer_metrics::ROUND_BUTTON (32), half-radius, centered flex',
    'Outer circular geometry still matches.', 'Static token comparison.')
row('pass-plus-artwork', 'pass', 'unchanged-pass',
    'InputBar.tsx:519; artwork.ts plus-outline medium',
    'input_bar.rs:1130-1138; generated/icons.rs plus-outline',
    '14px Medium plus with oracle path data',
    'same icon name/weight/size and exact path data present',
    'Command glyph geometry matches.', 'Canonical SVG path comparison.')
row('pass-send-and-spinner-artwork', 'pass', 'unchanged-pass',
    'InputBar.tsx:581-590',
    'input_bar.rs:1216-1245; generated/icons.rs composer-send/sending exact',
    'send arrow and spinner paths at 16px',
    'exact path assets remain embedded at 16px',
    'Static artwork parity remains.', 'Canonical SVG path comparison.')
row('pass-stop-shape', 'pass', 'unchanged-pass',
    'InputBar.tsx:558-560,577-579',
    'input_bar.rs:1194-1217; generated/icons.rs stop-fill',
    'rounded square x/y=3,size=10,rx=3',
    'stop-fill equivalent geometry',
    'Stop glyph geometry matches.', 'SVG geometry comparison.')
row('fixed-primary-fill-token', 'pass', 'fixed',
    'InputBar.module.css:392-408,415-419; design-platform.css info tokens',
    'input_bar.rs:763-786',
    'primary composer buttons use button-info fill/hover',
    'candidate uses palette.alias_button_info_fill and alias_button_info_hover',
    'Fleet40 wrong-fill defect is no longer reproducible.', 'Inspect enabled send/stop fill in either theme.')
row('fixed-disabled-opacity', 'pass', 'fixed',
    'InputBar.module.css:353-356,421-430',
    'input_bar.rs:773-779',
    'add disabled .5; primary disabled .4; sending primary opacity 1',
    'candidate implements exactly those three opacity branches',
    'The opacity portion of the fleet40 defect is fixed.', 'Disable the bar and enter sending; inspect alpha.')
row('fixed-continue-icon-scale', 'pass', 'fixed',
    'InputBar.tsx:585-587; InputBar.module.css:410-413',
    'input_bar.rs:1235-1242',
    'triangle-right at 16px is scaled 1.5x',
    'candidate applies Transformation::scale(size(1.5,1.5))',
    'Fleet40 small-continue-glyph defect is fixed.', 'Create retryable continuation state.')
row('fixed-toolbar-layout-algorithm', 'pass', 'fixed',
    'InputBar.module.css:273-321,458-463; InputBar.tsx:506-547',
    'input_bar.rs:1145-1192,1267-1278',
    'wrapping row, space-between, intrinsic groups, right+model in standardControls',
    'candidate now uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded',
    'Fleet40 row structure defect is fixed.', 'Narrow/crowded composer row inspection.')
row('fixed-input-scrollport-cap', 'pass', 'fixed',
    'InputBar.module.css:142-151,182-202',
    'input_bar.rs:938-995',
    'the outer scrollport alone is capped at 336px and padded input lives inside it',
    'input_surface now owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input',
    'Fleet40 340px-cap geometry defect is fixed.', 'Paste a draft over 14 lines and measure total text surface.')
row('fixed-accessory-row-renderer', 'pass', 'fixed',
    'InputBar.tsx:470; InputBar.module.css:127-132',
    'input_bar.rs:690-699,900-903,1063-1072',
    'optional owner accessory row above draft, gap 8, padding 10px 12px 0',
    'InputBar now exposes an accessory renderer and lays it out with those measurements',
    'The component-level fleet40 accessory hole now exists. Current oracle hero chrome itself places the workspace row outside InputBar, so no default visual remainder is counted.',
    'Install an accessory renderer in the resident InputBar and inspect the row.')
row('fixed-activity-expanded-layout', 'pass', 'fixed',
    'InputBar.tsx:506-547; InputBar.module.css:458-463',
    'input_bar.rs:1162-1192',
    'expanded activity hides tools/standard controls and trailing flexes to width',
    'candidate hides tools and standard_controls, uses trailing flex_1, and gives the activity seat flex_1/min_w_0',
    'Fleet40 expanded-activity compression defect is fixed.', 'Expand a toolbar activity occupant.')
row('fixed-notice-width-alignment', 'pass', 'fixed',
    'InputBar.module.css:2-11,42-52',
    'input_bar.rs:833-870',
    'centered root; notice width 100%, max card width, mb6, padding 4px 8px',
    'candidate matches those centering, width, margin, and padding facts',
    'Fleet40 notice-width defect is fixed.', 'Emit an info notice in a wide conversation.')
row('fixed-placeholder-clamp-and-color', 'pass', 'fixed',
    'InputBar.module.css:231-244,255-269',
    'input_bar.rs:916-986',
    'absolute caption-colored placeholder; docked single-line ellipsis; hero two-line clamp',
    'candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights; the editor placeholder is blanked',
    'Fleet40 placeholder color/layout defect is fixed in ordinary use.', 'Use long docked and hero placeholders.')

# Residual fleet40 findings, some narrowed by partial fixes.
row('defect-sending-progress-cursor-residual', 'fail', 'residual',
    'InputBar.module.css:421-431',
    'input_bar.rs:773-788',
    'a disabled sending primary keeps opacity 1 and uses cursor: progress',
    'opacity branches are fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer',
    'Sending can still look inactive/mouse-unaffordant compared with the oracle even though its fill no longer fades.',
    'Enter InputPhase::Sending and hover the primary button; inspect the cursor.')
row('defect-spinner-reduced-motion-residual', 'fail', 'residual',
    'InputBar.module.css:433-445',
    'input_bar.rs:1225-1233',
    'spinner duration 800ms normally and 2400ms under prefers-reduced-motion',
    'normal duration is now 800ms, but there is no reduced-motion branch or fact in InputBar',
    'Reduced-motion users still receive the full-speed spinner.',
    'Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.')
row('defect-compact-row-gap-container-residual', 'fail', 'residual',
    'InputBar.module.css:323-330',
    'input_bar.rs:1124-1128; layout.rs:58-83',
    'the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px',
    'candidate chooses 8px from axis.composer_card_max_width <=560, a maximum-axis value rather than the actual row inline width; in a narrow nonembedded column the adaptive maximum can remain 712px while the rendered card/row is smaller',
    'Narrow windows can retain 12px gaps exactly where the oracle switches to 8px, so crowding/overflow still diverges in changed form.',
    'Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.')
row('defect-empty-hero-dock-height', 'fail', 'residual',
    'InputBar.module.css:13-33',
    'input_bar.rs:1281-1320',
    'hero dock is display:none when empty; docked row reserves 22px plus secondary font delta',
    'dock_row is unconditional, always min_h(22px), and has no hero-empty suppression or font-delta term',
    'Empty hero composers still keep an extra strip below the card and vertical centering shifts.',
    'Open an empty hero composer with no dock/context-meter occupant and measure the space beneath the card.')
row('defect-claim-hint-placement', 'fail', 'residual',
    'InputBar.tsx:409-426; InputBar.module.css:210-220',
    'input_bar.rs:967-969',
    'claim hint is generated inline after the last draft paragraph and hidden while composing',
    'candidate still appends hint as a separate sibling div after the editor inside input',
    'Command ghost hints align as another block/run rather than inline after the command token, changing height and caret alignment.',
    'Type a bare claiming command such as /goal and compare ghost-hint position.')

# Newly identified candidate/oracle integration mismatches in the same row surface.
row('defect-model-seat-unwired', 'fail', 'new',
    'InputBar.tsx:538-544; oracle hero screenshot shows DeepSeek model trigger at trailing row',
    'main.rs:18984-18999; input_bar.rs:1104-1111,1174-1180',
    'conversation.input.model is rendered inside standardControls for every session',
    'InputBar requests InputBarSlot::Model, but the production dsh-gpui render_slot closure handles only Overlay, Attachments, Permission, and Dock stats; no Model branch exists',
    'The model trigger is absent from the composer trailing row, so users cannot see or change the session model from the oracle position.',
    'Open/create a session and inspect the right side of the composer control row.')
row('defect-plan-seat-unwired', 'fail', 'new',
    'InputBar.tsx:530-533',
    'main.rs:18984-18999; input_bar.rs:1089-1093,1145-1151',
    'conversation.input.plan is rendered beside permission in the modes group when its feature occupant is active',
    'InputBar requests InputBarSlot::Plan, but production never returns a plan element',
    'Plan-mode state/control cannot appear in the composer mode row even when the feature is active.',
    'Enable plan mode in a session and inspect the mode chips beside Workspace Write.')
row('defect-hero-agent-preset-row-split', 'fail', 'residual',
    'ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700',
    'main.rs:19533-19551',
    'workspace chip, workspace menu, agent preset, and options are children of one flex row',
    'candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer',
    'Standard mode/agent preset drops to its own line instead of sharing the workspace row, adding vertical space and shifting the composer down.',
    'Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.')
row('defect-control-row-model-compaction-not-driven', 'fail', 'new',
    'InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291',
    'u125b/skeleton_model.rs:323-397; input_bar.rs:1267-1278; no production caller of observe_control_row/control_row_needs_compact',
    'expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text only when needed',
    'a platform-neutral observer model exists, but the native InputBar does not instantiate or feed it and exposes no compact fact to the model seat',
    'Once a model seat is present it cannot switch text/icon form using the oracle crowding rule; long model names crowd or wrap incorrectly.',
    'Use a long model name in a narrowing row and compare the text-to-icon collapse point.')
row('defect-permission-compact-hardcoded-off', 'fail', 'new',
    'PermissionSelect.module.css:69-91 (@container max-width:460 hides glyph-bearing trigger label)',
    'main.rs:6493-6511; ui-permission-presets/u147b/view.rs session trigger compact branch',
    'permission label collapses to its mode glyph in a narrow composer row',
    'production projects PermissionSurface::Session with compact: false unconditionally',
    'Narrow composers keep long permission labels visible, consuming row width the oracle relinquish­es to fixed controls.',
    'Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.')

sanity = {
    'candidate_uses_info_fill': contains(input_bar, 'palette.alias_button_info_fill'),
    'candidate_opacity_branches': contains(input_bar, 'if sending { 1.0 } else { 0.4 }'),
    'candidate_no_progress_cursor': 'cursor_progress' not in input_bar,
    'candidate_spinner_800': contains(input_bar, 'Duration::from_millis(800)'),
    'candidate_no_reduced_motion_in_input_bar': 'reduced_motion' not in input_bar and 'prefers-reduced-motion' not in input_bar,
    'candidate_wraps_and_justifies_row': contains(input_bar, '.flex_wrap()') and contains(input_bar, '.justify_between()'),
    'candidate_compact_gap_uses_axis_max': contains(input_bar, 'axis.composer_card_max_width <= 560.0'),
    'candidate_scrollport_cap': contains(input_bar, '.max_h(px(composer_metrics::TEXT_MAX_HEIGHT))') and contains(input_bar, '.overflow_y_scroll()'),
    'candidate_accessory_renderer_exists': contains(input_bar, 'pub fn set_accessory_renderer'),
    'candidate_notice_width': contains(input_bar, '.max_w(px(axis.composer_card_max_width))'),
    'candidate_unconditional_dock_min22': contains(input_bar, '.min_h(px(22.0));'),
    'candidate_overlay_placeholder': contains(input_bar, 'placeholder_box.max_h(px(composer_text.line_height * 2.0))'),
    'candidate_hint_still_sibling': contains(input_bar, 'input = input.child(div().text_color(palette.alias_label_caption).child(hint));'),
    'candidate_model_slot_requested': contains(input_bar, 'InputBarSlot::Model'),
    'main_has_no_model_slot_branch': 'slot == InputBarSlot::Model' not in main,
    'main_has_no_plan_slot_branch': 'slot == InputBarSlot::Plan' not in main,
    'main_agent_preset_is_column_sibling': contains(main, '.child(self.agent_preset_seat.clone())'),
    'permission_compact_false': contains(main, 'compact: false,'),
    'oracle_control_row_measurement': contains(oracle_control_row, "row.toggleAttribute('data-model-compact', needed > available)"),
    'oracle_permission_compact_rule': '@container (max-width: 460px)' in oracle_permission_css,
    'plus_path_exact': 'M8 2V14' in oracle_icons and 'M8 2V14' in icons,
    'send_path_exact': 'M8.3125 0.980183' in oracle_tsx and 'M8.3125 0.980183' in icons,
    'oracle_hero_row_contains_agent_preset': "renderSlot('conversation.hero.agentPreset', {})" in oracle_content,
    'oracle_placeholder_rules': '.placeholder' in oracle_css and '-webkit-line-clamp: 2' in oracle_css,
    'oracle_hint_generated_inline': '.input p:last-child::after' in oracle_css,
}

matrix = {
    'lane': 'composer-icons-geometry-residual',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': CANDIDATE,
    'oracle_commit': oracle_commit,
    'comparison_mode': 'static mechanical exact-git-object comparison; runtime screenshot evidence recorded separately',
    'checks': checks,
    'defect_count': sum(1 for item in checks if item['status'] == 'fail'),
    'pass_count': sum(1 for item in checks if item['status'] == 'pass'),
    'fleet40_counts': {
        'fixed': sum(1 for item in checks if item['fleet40_overlap'] == 'fixed'),
        'residual': sum(1 for item in checks if item['fleet40_overlap'] == 'residual'),
        'new': sum(1 for item in checks if item['fleet40_overlap'] == 'new'),
        'unchanged_pass': sum(1 for item in checks if item['fleet40_overlap'] == 'unchanged-pass'),
    },
    'sanity': sanity,
}
(ART / 'static-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')
print(json.dumps({
    'defect_count': matrix['defect_count'],
    'pass_count': matrix['pass_count'],
    'sanity_failed': [k for k, v in sanity.items() if not v],
}, indent=2))
