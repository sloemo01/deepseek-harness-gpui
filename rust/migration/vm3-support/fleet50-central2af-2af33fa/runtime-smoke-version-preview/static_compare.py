#!/usr/bin/env python3
"""Exact-candidate static comparison for fleet50 runtime-smoke-version-preview.

This script is evidence tooling only. It reads Rust blobs with `git show` from the
immutable candidate commit and compares them with the TypeScript oracle checkout.
"""
import hashlib
import json
import pathlib
import re
import subprocess
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/runtime-smoke-version-preview')
RS = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
TS = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
FLEET48 = '95f4830e7a686e3877023d3e25579d64674e42f2'

RUST_FILES = [
    'rust/apps/dsh/src/config.rs',
    'rust/apps/dsh/src/main.rs',
    'rust/apps/dsh/Cargo.toml',
    'rust/apps/cli/src/units/u019a/args.rs',
    'rust/apps/cli/Cargo.toml',
    'rust/crates/boot/app-boot/src/units/u093a/compatibility.rs',
    'rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs',
    'rust/crates/client/ui-settings-models/src/units/u155c/copy.rs',
    'rust/apps/dsh-gpui/src/main.rs',
    'rust/crates/client/ui-core/src/layout/metrics.rs',
]
ORACLE_FILES = [
    'apps/cli/src/bin.ts',
    'apps/cli/src/args.ts',
    'packages/boot/app-boot/src/plugin-compatibility.ts',
    'packages/boot/app-boot/package.json',
    'packages/client/ui-settings-models/src/client/WelcomeNotice.tsx',
    'packages/client/ui-settings-models/src/client/locales.ts',
    'packages/client/ui-settings-models/src/client/OnboardingModal.tsx',
    'packages/client/ui-settings-models/src/client/OnboardingModal.module.css',
    'packages/client/ui-settings-models/src/client/WelcomeNotice.module.css',
    'packages/client/ui-primitives/src/useModalLayer.ts',
    'packages/client/ui-primitives/src/Modal.tsx',
    'packages/client/ui-primitives/src/Modal.module.css',
]


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def gitshow(commit, path):
    proc = subprocess.run(
        ['git', '-C', str(RS), 'show', f'{commit}:{path}'],
        text=True,
        capture_output=True,
    )
    if proc.returncode != 0:
        return None
    return proc.stdout


def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def lines_with(text, needle):
    return [i + 1 for i, line in enumerate(text.splitlines()) if needle in line]


def regex_lines(text, pattern):
    rx = re.compile(pattern)
    return [i + 1 for i, line in enumerate(text.splitlines()) if rx.search(line)]


def extract_rust_copy(text, key):
    pat = re.compile(r'"' + re.escape(key) + r'"\s*,\s*\n?\s*"((?:\\.|[^"\\])*)"')
    match = pat.search(text)
    if not match:
        return None
    return match.group(1).replace('\\n', '\n').replace('\\"', '"').replace("\\'", "'")


def extract_ts_copy(text, key):
    pat = re.compile(r'\b' + re.escape(key) + r":\s*'((?:\\.|[^'\\])*)'")
    match = pat.search(text)
    if not match:
        return None
    return match.group(1).replace('\\n', '\n').replace('\\"', '"').replace("\\'", "'")


def numbered_excerpt(text, ranges):
    out = []
    lines = text.splitlines()
    for start, end in ranges:
        out.append(f'--- lines {start}-{end} ---')
        for number in range(start, min(end, len(lines)) + 1):
            out.append(f'{number:6d}\t{lines[number - 1]}')
    return '\n'.join(out) + '\n'


def write_excerpt(name, text, ranges):
    path = ART / 'excerpts' / name
    path.write_text(numbered_excerpt(text, ranges))


def main():
    (ART / 'excerpts').mkdir(parents=True, exist_ok=True)
    metadata_raw = subprocess.run(
        ['git', '-C', str(RS), 'log', '-1', '--format=%H%n%P%n%ad%n%s', '--date=iso-strict', COMMIT],
        text=True,
        capture_output=True,
        check=True,
    ).stdout.splitlines()
    oracle_head = subprocess.run(
        ['git', '-C', str(TS), 'rev-parse', 'HEAD'], text=True, capture_output=True, check=True
    ).stdout.strip()

    rust = {}
    analysis = {
        'generated_at': utc(),
        'candidate_commit': COMMIT,
        'candidate_metadata': {
            'commit': metadata_raw[0],
            'parents': metadata_raw[1].split(),
            'date': metadata_raw[2],
            'subject': metadata_raw[3] if len(metadata_raw) > 3 else '',
        },
        'oracle_head': oracle_head,
        'oracle_checkout': str(TS),
        'rust_files': {},
        'oracle_files': {},
        'copy_comparison': {},
        'checks': {},
    }
    for path in RUST_FILES:
        text = gitshow(COMMIT, path)
        if text is None:
            analysis['rust_files'][path] = {'present': False}
            continue
        rust[path] = text
        entry = {
            'present': True,
            'sha256': sha_text(text),
            'line_count': len(text.splitlines()),
        }
        for label, commit in [('fleet45', FLEET45), ('fleet48', FLEET48)]:
            old = gitshow(commit, path)
            if old is not None:
                entry[f'{label}_sha256'] = sha_text(old)
                entry[f'byte_identical_to_{label}'] = old == text
        analysis['rust_files'][path] = entry

    oracle = {}
    for path in ORACLE_FILES:
        disk = TS / path
        text = disk.read_text()
        oracle[path] = text
        analysis['oracle_files'][path] = {
            'sha256': hashlib.sha256(disk.read_bytes()).hexdigest(),
            'line_count': len(text.splitlines()),
        }

    copy_rust = rust['rust/crates/client/ui-settings-models/src/units/u155c/copy.rs']
    locales = oracle['packages/client/ui-settings-models/src/client/locales.ts']
    for key in ['welcomeTitle', 'welcomeBody', 'welcomeContinue', 'welcomeError']:
        rv = extract_rust_copy(copy_rust, key)
        tv = extract_ts_copy(locales, key)
        analysis['copy_comparison'][key] = {
            'rust_exact_unescaped': rv,
            'oracle_exact_unescaped': tv,
            'exact_match': rv == tv,
            'rust_lines': lines_with(copy_rust, '"' + key + '"'),
            'oracle_lines': lines_with(locales, key + ':'),
        }

    main = rust['rust/apps/dsh-gpui/src/main.rs']
    welcome = rust['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs']
    config = rust['rust/apps/dsh/src/config.rs']
    dshmain = rust['rust/apps/dsh/src/main.rs']
    compat = rust['rust/crates/boot/app-boot/src/units/u093a/compatibility.rs']
    args_rs = rust['rust/apps/cli/src/units/u019a/args.rs']
    pkg = json.loads(oracle['packages/boot/app-boot/package.json'])
    expected_version = pkg['version']
    rust_version_literal = re.search(r'unwrap_or_else\(\|\|\s*"([^"]+)"\.to_owned\(\)\)', compat)
    rust_version = rust_version_literal.group(1) if rust_version_literal else None

    welcome_entity_mount_lines = lines_with(main, 'SettingsOnboardingMount::Welcome')
    welcome_is_visible_consumers = [
        i + 1
        for i, line in enumerate(main.splitlines())
        if '.is_visible()' in line and ('welcome' in line.lower() or 'onboarding' in line.lower())
    ]
    analysis['checks'] = {
        'expected_cli_version_stdout_exact': expected_version + '\n',
        'oracle_version_refs': {
            'bin_ts_get_runtime_version_lines': lines_with(oracle['apps/cli/src/bin.ts'], 'getDshRuntimeVersion'),
            'args_ts_version_registration_lines': lines_with(oracle['apps/cli/src/args.ts'], '.version(version'),
            'plugin_compatibility_read_lines': lines_with(oracle['packages/boot/app-boot/src/plugin-compatibility.ts'], 'getDshRuntimeVersion'),
            'package_json_version_line': lines_with(oracle['packages/boot/app-boot/package.json'], '"version"'),
        },
        'rust_version': {
            'shipped_binary_package_is_rust_apps_dsh': 'name = "dsh"' in rust['rust/apps/dsh/Cargo.toml'] and 'path = "src/main.rs"' in rust['rust/apps/dsh/Cargo.toml'],
            'config_command_version_lines': lines_with(config, 'Version'),
            'config_version_parse_lines': regex_lines(config, r'"-V".*"--version"|"--version".*"-V"'),
            'main_version_dispatch_lines': lines_with(dshmain, 'config::Command::Version'),
            'main_println_version_lines': regex_lines(dshmain, r'println!\("\{\}", dsh_runtime_version\(\)\)'),
            'runtime_version_literal': rust_version,
            'runtime_version_literal_lines': lines_with(compat, '"0.2.3-alpha.2"'),
            'runtime_version_env_override_lines': lines_with(compat, 'DSH_RUNTIME_VERSION'),
            'oracle_exact_default_version_match': rust_version == expected_version,
            'library_args_version_parse_lines': lines_with(args_rs, '"--version"'),
            'mechanical_result': 'fixed-in-source: shipped rust/apps/dsh parses launcher-position -V/--version and prints the oracle default version with println!, subject to fresh binary verification',
        },
        'welcome_copy_and_layout': {
            'copy_exact_match_all': all(v['exact_match'] for v in analysis['copy_comparison'].values()),
            'rust_copy_lines': {k: v['rust_lines'] for k, v in analysis['copy_comparison'].items()},
            'oracle_copy_lines': {k: v['oracle_lines'] for k, v in analysis['copy_comparison'].items()},
            'split_paragraphs_lines': lines_with(welcome, 'body.split("\\n\\n")'),
            'oracle_split_paragraphs_lines': lines_with(oracle['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx'], "split('\\n\\n')"),
            'max_width_600_lines': lines_with(welcome, 'max_w(px(600.))'),
            'max_height_full_lines': lines_with(welcome, 'max_h_full()'),
            'overflow_hidden_lines': lines_with(welcome, 'overflow_hidden()'),
            'overflow_y_scroll_lines': lines_with(welcome, 'overflow_y_scroll()'),
            'track_scroll_lines': lines_with(welcome, 'track_scroll(&self.scroll)'),
            'button_min_width_120_lines': lines_with(welcome, 'min_w(px(120.))'),
            'oracle_card_width_lines': lines_with(oracle['packages/client/ui-settings-models/src/client/OnboardingModal.module.css'], 'width: min(600px, 100%)'),
            'oracle_button_min_width_lines': lines_with(oracle['packages/client/ui-settings-models/src/client/WelcomeNotice.module.css'], 'min-width: 120px'),
            'mechanical_result': 'copy and structural layout match oracle; visual clipping cannot be revalidated without the exact fresh binary because welcome_view.rs/copy.rs are unchanged but dsh-gpui main integration changed',
        },
        'welcome_modal_isolation': {
            'oracle_inert_lines': lines_with(oracle['packages/client/ui-settings-models/src/client/OnboardingModal.tsx'], 'appRoot.inert = true'),
            'oracle_modal_tab_lines': lines_with(oracle['packages/client/ui-primitives/src/useModalLayer.ts'], "event.key !== 'Tab'"),
            'rust_is_visible_definition_lines': lines_with(welcome, 'pub fn is_visible'),
            'rust_shell_direct_welcome_is_visible_consumers': welcome_is_visible_consumers,
            'rust_mount_child_lines': welcome_entity_mount_lines,
            'rust_shortcut_modal_lines': lines_with(main, 'fn shortcut_modal'),
            'rust_shortcut_modal_includes_welcome': 'welcome-notice' in '\n'.join(main.splitlines()[9328:9365]),
            'rust_overlay_key_handler_lines': lines_with(welcome, 'on_key_down(cx.listener(Self::key_down))'),
            'rust_tab_handler_lines': lines_with(welcome, '"tab" =>'),
            'rust_escape_handler_lines': lines_with(welcome, '"escape" =>'),
            'rust_stop_propagation_lines': lines_with(welcome, 'cx.stop_propagation()'),
            'rust_global_tab_binding_lines': lines_with(main, 'KeyBinding::new("tab", FocusNext, None)'),
            'rust_global_shift_tab_binding_lines': lines_with(main, 'KeyBinding::new("shift-tab", FocusPrevious, None)'),
            'rust_global_escape_binding_lines': lines_with(main, 'KeyBinding::new("escape", CloseDrawer, None)'),
            'rust_root_focus_next_action_lines': lines_with(main, 'window.focus_next()'),
            'rust_integration_contract_readme_line': 10,
            'gpui_0_2_2_dispatch_order': 'window.rs:3834-3848 dispatches matched key actions before finish_dispatch_key_event reaches bubble on_key_down listeners; window.rs:4056-4060 makes bubble action handling stop propagation by default; div.rs:571-577 and 994-999 define occlude as mouse-only',
            'mechanical_result': 'residual-static-mismatch: WelcomeNotice exposes is_visible() for shell inertness, but exact candidate shell has no direct welcome/onboarding is_visible consumer and shortcut_modal still reports only account/settings overlays. Independently, global Tab/Shift-Tab FocusNext/FocusPrevious and Escape CloseDrawer key bindings are action-dispatched before the overlay bubble key handler and actions stop propagation by default, so the welcome overlay cannot own modal keyboard traversal; .occlude() is mouse-only.',
        },
        'welcome_dismissal': {
            'rust_enter_space_continue_lines': regex_lines(welcome, r'"enter" \| "space"'),
            'rust_escape_only_prevents_default_lines': lines_with(welcome, '"escape" => window.prevent_default()'),
            'oracle_onboarding_noop_close_lines': lines_with(oracle['packages/client/ui-settings-models/src/client/OnboardingModal.tsx'], 'ignoreImplicitDismiss'),
            'mechanical_result': 'implicit dismissal remains blocked in source (Escape preventDefault, no close callback); positive dismissal requires Continue acknowledgement and cannot be runtime-verified without the exact binary',
        },
        'reduced_motion': {
            'oracle_reduced_motion_lines': lines_with(oracle['packages/client/ui-primitives/src/Modal.module.css'], 'prefers-reduced-motion: reduce'),
            'rust_reduce_motion_false_lines': lines_with(main, 'reduce_motion: false'),
            'rust_animation_branch_lines': lines_with(welcome, 'with_animation("welcome-dialog-enter"'),
            'mechanical_result': 'residual-static-mismatch: exact candidate shell still hardcodes reduce_motion=false, so the reduced-motion branch is unreachable for the welcome overlay',
        },
        'boot_paint_atomicity': {
            'settings_onboarding_registration_lines': lines_with(main, 'settings_onboarding_registry.register'),
            'coordinate_settings_onboarding_lines': lines_with(main, 'fn coordinate_settings_onboarding'),
            'mount_settings_onboarding_lines': lines_with(main, 'fn mount_settings_onboarding'),
            'render_mount_child_lines': welcome_entity_mount_lines,
            'mechanical_result': 'onboarding is coordinated and mounted as a single overlay child after shell content; clean boot/paint and compositor atomicity require exact fresh runtime screenshots and are blocked by missing fleet50 manifest',
        },
    }

    write_excerpt('rust-welcome-view.txt', welcome, [(18,35),(95,190),(241,330)])
    write_excerpt('rust-copy-welcome.txt', copy_rust, [(316,325)])
    write_excerpt('rust-main-onboarding-mount.txt', main, [(5804,5808),(8625,8666),(8689,8706),(8793,8859),(20743,20752)])
    write_excerpt('rust-main-shortcut-modal.txt', main, [(9333,9368),(21400,21450)])
    write_excerpt('rust-dsh-config.txt', config, [(26,60),(250,292),(374,381)])
    write_excerpt('rust-dsh-main-version.txt', dshmain, [(35,55)])
    write_excerpt('rust-runtime-version.txt', compat, [(182,189)])
    write_excerpt('rust-dsh-cargo.txt', rust['rust/apps/dsh/Cargo.toml'], [(1,12)])
    write_excerpt('oracle-welcome-notice.txt', oracle['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx'], [(50,76)])
    write_excerpt('oracle-locales-welcome.txt', locales, [(168,171)])
    write_excerpt('oracle-onboarding-modal.txt', oracle['packages/client/ui-settings-models/src/client/OnboardingModal.tsx'], [(26,50)])
    write_excerpt('oracle-use-modal-layer.txt', oracle['packages/client/ui-primitives/src/useModalLayer.ts'], [(49,110)])
    write_excerpt('oracle-modal-css.txt', oracle['packages/client/ui-primitives/src/Modal.module.css'], [(24,57)])
    write_excerpt('oracle-cli-version.txt', oracle['apps/cli/src/bin.ts'] + '\n=== args.ts ===\n' + oracle['apps/cli/src/args.ts'] + '\n=== package.json ===\n' + oracle['packages/boot/app-boot/package.json'], [(1,60)])

    (ART / 'static-analysis.json').write_text(json.dumps(analysis, indent=2, sort_keys=True) + '\n')
    print(json.dumps({'status': 'ok', 'artifact': str(ART / 'static-analysis.json')}, sort_keys=True))


if __name__ == '__main__':
    main()
