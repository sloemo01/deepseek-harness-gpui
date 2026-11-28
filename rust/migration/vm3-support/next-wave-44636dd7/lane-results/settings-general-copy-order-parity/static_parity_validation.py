#!/usr/bin/env python3
"""Static oracle-parity evidence for the settings-general lane.

This script intentionally performs no compilation. It checks exact Rust source
contracts against the TypeScript oracle and reports composition defects that
remain in the out-of-scope shell integration file.
"""
from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path('/Users/devin/dsh14-lane-settings-general-copy-order-parity')
ARTIFACT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-44636dd7/lane-results/settings-general-copy-order-parity')


def read(rel: str) -> str:
    return (ROOT / rel).read_text()


def line_of(text: str, needle: str) -> int | None:
    for index, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return index
    return None


def require(checks, rel: str, needle: str, oracle: str, label: str) -> None:
    text = read(rel)
    line = line_of(text, needle)
    checks.append({
        'label': label,
        'passed': line is not None,
        'rust': {'path': rel, 'line': line, 'needle': needle},
        'oracle': oracle,
    })


def forbid(checks, rel: str, needle: str, oracle: str, label: str) -> None:
    text = read(rel)
    line = line_of(text, needle)
    checks.append({
        'label': label,
        'passed': line is None,
        'rust': {'path': rel, 'line': line, 'forbiddenNeedle': needle},
        'oracle': oracle,
    })


checks = []
rows = 'rust/crates/client/ui-theme/src/units/u138b/rows.rs'
rows_text = read(rows)
appearance_order = [
    rows_text.index('ThemePreference::Light'),
    rows_text.index('ThemePreference::Dark'),
    rows_text.index('ThemePreference::System'),
]
checks.append({
    'label': 'appearance cube order is Light, Dark, System',
    'passed': appearance_order == sorted(appearance_order),
    'rust': {'path': rows, 'lines': [line_of(rows_text, 'ThemePreference::Light'), line_of(rows_text, 'ThemePreference::Dark'), line_of(rows_text, 'ThemePreference::System')]},
    'oracle': 'packages/client/ui-theme/src/client/AppearanceRow.tsx:30-34',
})
for needle, oracle, label in [
    ('.flex_wrap()', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:19-24', 'appearance cube row wraps with oracle 8px gap'),
    ('.flex_basis(px(180.0))', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:31', 'appearance cube flex basis is 180px'),
    ('.px(px(32.0))', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:37', 'appearance cube horizontal padding is 32px'),
    ('.py(px(20.0))', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:37', 'appearance cube vertical padding is 20px'),
    ('.border(px(0.5))', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:38', 'appearance cube border is 0.5px'),
    ('.rounded(px(20.0))', 'packages/client/ui-theme/src/client/AppearanceRow.module.css:39 + oracle radius xl=20px', 'appearance cube radius is xl/20px'),
    ('.size(16.0)', 'packages/client/ui-theme/src/client/AppearanceRow.tsx:30-34 + artwork intrinsic sizes', 'appearance icons use oracle intrinsic 16px'),
    ('.group(stepper_group)', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:90-106', 'font stepper arrows attach to hover group'),
    ('.opacity(0.0)', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:90-97', 'font stepper arrows are opacity-hidden at rest'),
    ('.group_hover(stepper_group, |style| style.opacity(1.0))', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:99-106', 'font stepper arrows reveal on hover'),
    ('.w(px(17.0))', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:120', 'font stepper arrow width is 17px'),
    ('.h(px(12.0))', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:121', 'font stepper arrow height is 12px'),
    ('.size(px(24.0))', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:146-147', 'font expander is 24px square'),
    ('.rounded(px(4.0))', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:148 + oracle radius xs=4px', 'font expander radius is xs/4px'),
    ('let narrow = f32::from(window.viewport_size().width) <= 767.0;', 'packages/client/ui-theme/src/client/FontSizeRow.module.css:22-37', 'font family row follows oracle 767px stacked-layout breakpoint'),
    ('flex_basis(px(240.0))', 'packages/client/ui-theme/src/client/FontFamilyRow.module.css:3-5', 'wide font family input uses 240px shrinkable basis'),
]:
    require(checks, rows, needle, oracle, label)

inp = 'rust/crates/client/ui-theme/src/units/u138b/input.rs'
for needle, oracle, label in [
    ('.h(px(32.))', 'packages/client/ui-primitives/src/Input.module.css:5', 'font family input height is 32px'),
    ('.px(px(8.))', 'packages/client/ui-primitives/src/Input.module.css:6', 'font family input horizontal padding is 8px'),
    ('p.alias_state_business_primary', 'packages/client/ui-primitives/src/Input.module.css:12-14', 'focused font family input uses business-primary border'),
]:
    require(checks, inp, needle, oracle, label)

perm = 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs'
require(checks, perm, 'if self.catalog.is_some() {', 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx:58', 'permission row disappears when resolved catalog does not advertise the default')
require(checks, perm, 'let fallback = self.t("loading");', 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx:63-80', 'permission row keeps loading pill only while unresolved')
for forbidden in ['truncated(self.t("title"))', 'truncated(self.t("description"))']:
    forbid(checks, perm, forbidden, 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx:69-81 (plain text nodes)', 'permission settings row does not force ellipsis')
perm_text = read(perm)
settings_trigger = perm_text.split('// Settings `.selector` pill', 1)[1].split('} else {', 1)[0]
checks.append({
    'label': 'permission settings selector label is plain text, not ellipsized',
    'passed': 'truncated(self.label(current))' not in settings_trigger,
    'rust': {'path': perm, 'line': line_of(perm_text, '.child(self.label(current))')},
    'oracle': 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx:75-80',
})

short = 'rust/crates/client/ui-shortcuts/src/units/u142c/view.rs'
for forbidden in ['truncated(title)', 'truncated(description)', 'truncated(view)']:
    forbid(checks, short, forbidden, 'packages/client/ui-shortcuts/src/client/Reference.tsx:55-66 and Reference.module.css:32-49', 'shortcut settings row copy uses oracle wrapping/nowrap rather than ellipsis')
require(checks, short, 'pub fn settings_row', 'packages/client/ui-shortcuts/src/client/Reference.tsx:55', 'shortcut settings row adapter exists')

lang = 'rust/crates/client/locale/src/units/u145a/language_row.rs'
for needle, oracle, label in [
    ('cx.focus_handle().tab_stop(true)', 'packages/client/locale/src/client/LanguageRow.tsx:61-68', 'language selector is keyboard tabbable'),
    ('.rounded(px(12.0))', 'packages/client/locale/src/client/LanguageRow.module.css:44 + radius md=12px', 'language selector radius is md/12px'),
    ('.size(14.0)', 'packages/client/ui-primitives/src/icons/artwork.ts:39', 'language chevron uses intrinsic 14px'),
]:
    require(checks, lang, needle, oracle, label)

enter = 'rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs'
enter_text = read(enter)
checks.append({
    'label': 'enter behavior option order is Queue then Steer',
    'passed': enter_text.index('InputSubmitMode::Queue') < enter_text.index('InputSubmitMode::Steer'),
    'rust': {'path': enter, 'lines': [line_of(enter_text, 'InputSubmitMode::Queue'), line_of(enter_text, 'InputSubmitMode::Steer')]},
    'oracle': 'packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx:26-32',
})
require(checks, enter, 'cx.focus_handle().tab_stop(true)', 'packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx:63-70', 'enter selector is keyboard tabbable')
require(checks, enter, '.size(14.0)', 'packages/client/ui-primitives/src/icons/artwork.ts:39', 'enter chevron uses intrinsic 14px')

transcript = 'rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs'
transcript_text = read(transcript)
opt_idx = transcript_text.index('this.mode = mode')
callback_idx = transcript_text.index('(on_select)(selection, window, cx);')
checks.append({
    'label': 'transcript preference selection publishes locally before durable write callback',
    'passed': opt_idx < callback_idx,
    'rust': {'path': transcript, 'lines': [line_of(transcript_text, 'this.mode = mode'), line_of(transcript_text, '(on_select)(selection, window, cx);')]},
    'oracle': 'packages/client/ui-chat/src/client/transcript-view.ts:42-46',
})
require(checks, transcript, '.child(icon("chevron-down-outline").size(14.0))', 'packages/client/ui-primitives/src/icons/artwork.ts:39', 'transcript selector chevron uses intrinsic 14px')

main_rel = 'rust/apps/dsh-gpui/src/main.rs'
main = read(main_rel)
for needle, oracle, label in [
    ('let mut args = json!({ "ns": ns, "ops": ops });', 'packages/client/ui-settings/src/client/config-form.ts:133-134', 'settings/mutate argument composition uses named ns and ops'),
    ('if let Some(revision) = expected_revision {', 'packages/client/ui-settings/src/client/config-form.ts:133-134', 'settings/mutate expectedRevision is conditional'),
    ('args["expectedRevision"] = json!(revision);', 'packages/client/ui-settings/src/client/config-form.ts:133-134', 'settings/mutate revision is omitted rather than null when absent'),
]:
    require(checks, main_rel, needle, oracle, label)

settings_integrations = 'rust/apps/dsh-gpui/src/settings_integrations.rs'
for needle, oracle, label in [
    ('let mut args = json!({ "ns": namespace, "patch": patch });', 'packages/client/ui-agent-preset/src/client/settings-store.ts:35', 'settings/update argument composition uses named ns and patch'),
    ('args["expectedRevision"] = json!(revision);', 'packages/client/ui-agent-preset/tests/section-store.client.spec.ts:134', 'settings/update expectedRevision is omitted rather than null when absent'),
]:
    require(checks, settings_integrations, needle, oracle, label)

performance_idx = main.index('"performance-usage"')
permission_idx = main.index('col = col.child(self.permission_picker.clone());')
residuals = [
    {
        'id': 'permission-order-shell-integration',
        'blocking': True,
        'detail': 'oracle order -20 places permission before language; current shell appends it after performance-usage',
        'rust': {'path': main_rel, 'performanceLine': line_of(main, '"performance-usage"'), 'permissionAppendLine': line_of(main, 'col = col.child(self.permission_picker.clone());')},
        'oracle': 'permission registration order -20; authoritative slot order supplied by lane assignment',
        'observed': permission_idx > performance_idx,
    },
    {
        'id': 'composer-enter-row-not-composed',
        'blocking': True,
        'detail': 'EnterBehaviorRow exists in ui-conversation but is not referenced by the shell composition',
        'rust': {'path': main_rel, 'enterBehaviorReferences': main.count('EnterBehaviorRow')},
        'oracle': 'composer-enter order 20; packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx',
        'observed': 'EnterBehaviorRow' not in main,
    },
    {
        'id': 'manual-language-row-not-generated-row',
        'blocking': True,
        'detail': 'shell uses its own language selector with radius 8px/16px chevron instead of the corrected generated LanguageRow',
        'rust': {'path': main_rel, 'selectorRadiusLine': line_of(main, '.rounded(px(8.0))'), 'chevronLine': 11274},
        'oracle': 'packages/client/locale/src/client/LanguageRow.module.css:44 and icons/artwork.ts:39',
        'observed': '.rounded(px(8.0))' in main,
    },
    {
        'id': 'developer-tools-write-local-only',
        'blocking': True,
        'detail': 'shell click handler flips local developer_tools state and does not compose a settings/mutate write',
        'rust': {'path': main_rel, 'line': line_of(main, 'this.developer_tools = !this.developer_tools;')},
        'oracle': 'settings mutation through ConfigForm/settings.mutate',
        'observed': 'this.developer_tools = !this.developer_tools;' in main,
    },
    {
        'id': 'transcript-mutation-positional-and-unrevised',
        'blocking': True,
        'detail': 'transcript preference callback uses legacy positional spawn_rpc settings/mutate arguments and supplies no descriptor revision; oracle ConfigForm writes named ns/ops with revision',
        'rust': {'path': main_rel, 'line': line_of(main, 'transcript_bridge.spawn_rpc('), 'payloadLine': line_of(main, 'json!([{ "op": "set", "path": [key], "value": value }])')},
        'oracle': 'packages/client/ui-settings/src/client/config-form.ts:133-134 and packages/client/ui-chat/src/client/transcript-view.ts:42-66',
        'observed': 'transcript_bridge.spawn_rpc(' in main,
    },
    {
        'id': 'chat-preference-selection-not-optimistic',
        'blocking': True,
        'detail': 'hand-composed link-opening and performance rows invoke persist_setting without locally publishing the selected value first',
        'rust': {'path': main_rel, 'line': line_of(main, 'this.persist_setting(ns, key, json!(write_value.clone()));')},
        'oracle': 'oracle feature policies publish the selected value before queueing the durable Host write',
        'observed': 'this.persist_setting(ns, key, json!(write_value.clone()));' in main,
    },
    {
        'id': 'permission-confirmation-not-shared-modal',
        'blocking': True,
        'detail': 'permission confirmation remains an inline hand-composed panel because viewport-level modal ownership is shell integration',
        'rust': {'path': 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs', 'line': line_of(read('rust/crates/client/ui-permission-presets/src/units/u147b/view.rs'), 'if let Some((_, gate, checked)) = self.confirmation')},
        'oracle': 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx:105-126 uses ui-primitives RiskConfirmation modal',
        'observed': True,
    },
]

passed = sum(1 for check in checks if check['passed'])
failed = [check for check in checks if not check['passed']]
commit = subprocess.check_output(['git', '-C', str(ROOT), 'log', '-1', '--format=%H'], text=True).strip()
result = {
    'commit': commit,
    'mode': 'static-source-validation-no-cargo',
    'passed': len(failed) == 0,
    'passedChecks': passed,
    'totalChecks': len(checks),
    'failedChecks': failed,
    'checks': checks,
    'shellIntegrationResiduals': residuals,
}
out = ARTIFACT / 'static-parity-validation.json'
out.write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps({'passed': result['passed'], 'passedChecks': passed, 'totalChecks': len(checks), 'failed': len(failed), 'output': str(out)}, indent=2))
raise SystemExit(0 if not failed else 1)
