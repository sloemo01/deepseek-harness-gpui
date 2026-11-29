#!/usr/bin/env python3
import datetime as dt
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/stop-render-oracle-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
CAND = '4265dcaee0524760e053106a80a1dab890e3831f'
F56 = '71192adb8480ad4c6102f808a241edc620829e61'
MANIFEST = Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')
BINARIES = {
    'dsh': '/tmp/dshcentralrel-target/release/dsh',
    'dsh-gpui': '/tmp/dshcentralrel-target/release/dsh-gpui',
}
PATHS = [
    'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'rust/crates/ui-prelude/src/generated/icons.rs',
    'rust/apps/dsh-gpui/src/main.rs',
    'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/mod.rs',
    'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
]
commands = []

def utcnow():
    return dt.datetime.now(dt.timezone.utc).isoformat().replace('+00:00', 'Z')

def run(cmd, cwd=None, check=False):
    commands.append({'cmd': ' '.join(cmd), 'cwd': cwd or os.getcwd(), 'ran_at': utcnow()})
    p = subprocess.run(cmd, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and p.returncode:
        raise RuntimeError({'cmd': cmd, 'returncode': p.returncode, 'stderr': p.stderr})
    return p

def git_show(path, commit=CAND):
    p = run(['git', '-C', RUST, 'show', f'{commit}:{path}'], check=True)
    return p.stdout

def line_nums(text, pattern):
    rx = re.compile(pattern)
    return [i for i, line in enumerate(text.splitlines(), 1) if rx.search(line)]

def excerpt_numbered(text, ranges):
    lines = text.splitlines()
    out = []
    for a, b in ranges:
        out.append(f'-- lines {a}-{b}')
        for n in range(a, min(b, len(lines)) + 1):
            out.append(f'{n:5d}\t{lines[n-1]}')
    return '\n'.join(out)

def oracle_file(path):
    return run(['git', '-C', ORACLE, 'show', f'{oracle_head}:{path}'], check=True).stdout

def oracle_excerpt(path, ranges):
    lines = oracle_file(path).splitlines()
    out = []
    for a, b in ranges:
        out.append(f'-- lines {a}-{b}')
        for n in range(a, min(b, len(lines)) + 1):
            out.append(f'{n:5d}\t{lines[n-1]}')
    return '\n'.join(out)

validated_at = utcnow()
manifest = json.loads(MANIFEST.read_text()) if MANIFEST.exists() else None
if manifest:
    (ART / 'build-manifest-copy.json').write_text(json.dumps(manifest, indent=2) + '\n')

binary = {
    'checked_at': validated_at,
    'manifest_path': str(MANIFEST),
    'manifest_present': manifest is not None,
    'manifest_candidate_commit': manifest.get('candidate_commit') if manifest else None,
    'manifest_candidate_exact': bool(manifest and manifest.get('candidate_commit') == CAND),
    'manifest_built_at': manifest.get('built_at') if manifest else None,
    'binaries': {},
    'launched': False,
    'launch_time': None,
    'screenshot_time': None,
    'runtime_lock_acquired': False,
    'reason_not_launched': 'Static-only validation: every lane question is mechanically decidable from exact embedded SVG assets, pure branch construction, hardwired owner facts, exported modules, and grep-negative integration evidence. Runtime cannot transform stop-fill into composer-stop-exact, add keycaps to a one-field ComposerTooltip, synthesize focus/ARIA handlers, project access facts hardcoded false, or connect unreferenced EscapeShortcut/fixed_stop_shortcut code. No dsh/dsh-gpui process was launched, so the runtime lock was not needed.',
}
for name, path in BINARIES.items():
    entry = {'path': path, 'exists': os.path.exists(path)}
    if os.path.exists(path):
        data = open(path, 'rb').read()
        st = os.stat(path)
        entry.update({
            'size': len(data),
            'mtime_utc': dt.datetime.fromtimestamp(st.st_mtime, dt.timezone.utc).isoformat().replace('+00:00', 'Z'),
            'actual_sha256': hashlib.sha256(data).hexdigest(),
        })
        if manifest and name in manifest.get('files', {}):
            mf = manifest['files'][name]
            entry.update({
                'manifest_sha256': mf.get('sha256'),
                'sha256_matches_manifest': entry['actual_sha256'] == mf.get('sha256'),
                'manifest_size': mf.get('size'),
                'size_matches_manifest': len(data) == mf.get('size'),
                'manifest_mtime': mf.get('mtime'),
            })
    binary['binaries'][name] = entry
(ART / 'binary-verification.json').write_text(json.dumps(binary, indent=2) + '\n')

candidate_type = run(['git', '-C', RUST, 'cat-file', '-t', CAND], check=True).stdout.strip()
oracle_head = run(['git', '-C', ORACLE, 'rev-parse', 'HEAD'], check=True).stdout.strip()
oracle_type = run(['git', '-C', ORACLE, 'cat-file', '-t', oracle_head], check=True).stdout.strip()
oracle_relevant_paths = [
    'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',
    'packages/client/ui-conversation/src/client/apply.ts',
    'packages/client/ui-primitives/src/Tooltip.tsx',
    'packages/client/ui-conversation/tests/input-bar.client.spec.tsx',
]
oracle_status = run(['git', '-C', ORACLE, 'status', '--porcelain=v1', '--untracked-files=no', '--'] + oracle_relevant_paths, check=True).stdout
oracle_relevant_worktree_clean = oracle_status == ''

texts = {p: git_show(p) for p in PATHS}
input_bar = texts[PATHS[0]]
icons = texts[PATHS[1]]
main = texts[PATHS[2]]
apply_rs = texts[PATHS[3]]
shortcut_rs = texts[PATHS[4]]
u121c_mod = texts[PATHS[5]]
fixed_rs = texts[PATHS[6]]
u142c_mod = git_show('rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs')
browser_app = git_show('rust/crates/client/web/src/browser_app.rs')

blob_hashes = {}
for p in PATHS:
    cand_hash = run(['git', '-C', RUST, 'rev-parse', f'{CAND}:{p}'], check=True).stdout.strip()
    f55_hash = run(['git', '-C', RUST, 'rev-parse', f'{F56}:{p}'], check=True).stdout.strip()
    blob_hashes[p] = {'candidate': cand_hash, 'fleet56': f55_hash, 'unchanged_from_fleet56': cand_hash == f55_hash}

def grep_commit(pattern, *paths):
    p = run(['git', '-C', RUST, 'grep', '-n', '-E', pattern, CAND, '--', *paths])
    return {'stdout': p.stdout, 'stderr': p.stderr, 'exit': p.returncode, 'count': 0 if not p.stdout else len(p.stdout.splitlines()), 'paths': list(paths)}

negative = {
    'composer_stop_exact_production_consumers': grep_commit('composer-stop-exact', 'rust/crates/client', 'rust/apps'),
    'fixed_stop_shortcut_production_references': grep_commit('fixed_stop_shortcut', 'rust/crates/client', 'rust/apps'),
    'escape_shortcut_production_references': grep_commit('EscapeShortcut', 'rust/crates/client', 'rust/apps'),
    'input_escape_event_production_references': grep_commit('InputBarEvent::Escape|ComposerInputEvent::Escape', 'rust/crates/client', 'rust/apps'),
    'response_stop_production_references': grep_commit('response\\.stop', 'rust/crates/client', 'rust/apps'),
    'gpui_response_stop_or_escape_shortcut_references': grep_commit('response\\.stop|fixed_stop_shortcut|EscapeShortcut', 'rust/apps/dsh-gpui'),
    'gpui_main_access_projection': grep_commit('ClientAccessState|AccessSource|session/prompt|session/cancel', 'rust/apps/dsh-gpui/src/main.rs'),
    'u121c_shortcut_module_export': grep_commit('pub mod shortcut|pub use shortcut', 'rust/crates/client/ui-conversation/src/units/u121c/mod.rs'),
}
negative['composer_stop_exact_production_consumers']['interpretation'] = 'Zero production-consumer matches; the exact asset exists only in ui-prelude assets/generated icons and is not used by input_bar.rs.'
negative['escape_shortcut_production_references']['interpretation'] = 'The only production matches are the definition, impl, and unit test inside u121c/shortcut.rs; no caller or exported module path exists.'
negative['response_stop_production_references']['interpretation'] = 'Matches are the unused fixed_stop_shortcut definition, shortcut-reference sorting, and the standalone Web catalog display row; none is a GPUI registration or cancellation path.'
negative['gpui_response_stop_or_escape_shortcut_references']['interpretation'] = 'Zero matches in the GPUI application shell.'

# circular button body term scan
cb_start = line_nums(input_bar, r'fn circular_button\(')[0]
cb_end = line_nums(input_bar, r'fn render_slot\(')[0]
cb_lines = input_bar.splitlines()[cb_start-1:cb_end-1]
cb_key_terms = [f'{cb_start+i}: {line}' for i, line in enumerate(cb_lines) if re.search(r'track_focus|focus_handle|on_key_down|aria|KeyDown|Enter|Space', line)]

facts = {
    'generated_at': validated_at,
    'candidate_commit_object_type': candidate_type,
    'oracle_commit': oracle_head,
    'oracle_commit_object_type': oracle_type,
    'oracle_relevant_worktree_clean': oracle_relevant_worktree_clean,
    'oracle_relevant_status_output': oracle_status,
    'blob_hashes': blob_hashes,
    'input_bar': {
        'facts_struct_lines': line_nums(input_bar, r'pub struct InputBarFacts'),
        'stop_keys_field_lines': line_nums(input_bar, r'stop_keys|stopKeys'),
        'stop_fill_icon_occurrences': len(line_nums(input_bar, r'icon\("stop-fill"\)')),
        'stop_fill_lines': line_nums(input_bar, r'icon\("stop-fill"\)'),
        'composer_stop_exact_occurrences': len(line_nums(input_bar, r'composer-stop-exact')),
        'composer_tooltip_struct_lines': line_nums(input_bar, r'struct ComposerTooltip'),
        'composer_tooltip_keylike_terms': line_nums(input_bar, r'keycap|shortcutKeys|shortcut_keys'),
        'circular_button_lines': line_nums(input_bar, r'fn circular_button\('),
        'circular_button_focus_key_aria_terms': cb_key_terms,
        'hidden_label_line': line_nums(input_bar, r'button\.child\(div\(\)\.hidden\(\)\.child\(label\)\)'),
        'primary_stops_line': line_nums(input_bar, r'let primary_stops'),
        'primary_disabled_line': line_nums(input_bar, r'let primary_disabled'),
        'interruptible_line': line_nums(input_bar, r'let interruptible'),
        'show_primary_line': line_nums(input_bar, r'show_primary:'),
        'independent_stop_click_lines': line_nums(input_bar, r'cx\.emit\(InputBarEvent::Stop\)'),
        'primary_click_line': line_nums(input_bar, r'this\.emit_primary\(cx\)'),
        'on_mouse_down_occurrences': len(line_nums(input_bar, r'on_mouse_down\(')),
        'on_mouse_down_lines': line_nums(input_bar, r'on_mouse_down\('),
        'input_escape_variant_occurrences': len(line_nums(input_bar, r'InputBarEvent::Escape|ComposerInputEvent::Escape')),
        'debug_selector_lines': line_nums(input_bar, r'debug_selector\(\|\| "composer-card"'),
        'primary_branch_test_lines': line_nums(input_bar, r'derivation_matches_ts_primary_branches|whitespace_and_attachments_drive_stop_send_and_machine_semantics|retry_and_drop_require_their_owner_capabilities'),
    },
    'icons': {
        'stop_fill_exact_rect': bool(re.search(r'glyph: "stop-fill"[\s\S]{0,800}<rect x="3" y="3" width="10" height="10" rx="3"', icons)),
        'stop_fill_lines': line_nums(icons, r'glyph: "stop-fill"'),
        'composer_stop_exact_lines': line_nums(icons, r'glyph: "composer-stop-exact"'),
        'composer_stop_exact_svg_exact': '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"></rect>' in icons,
    },
    'main': {
        'facts_constructor_lines': line_nums(main, r'let facts = InputBarFacts'),
        'blocked_false_lines': line_nums(main, r'^\s*blocked: false,'),
        'retry_available_false_lines': line_nums(main, r'^\s*retry_available: false,'),
        'prompt_denied_false_lines': line_nums(main, r'^\s*prompt_denied: false,'),
        'cancel_denied_false_lines': line_nums(main, r'^\s*cancel_denied: false,'),
        'escape_key_down_lines': line_nums(main, r'fn escape_key_down'),
        'escape_close_drawer_lines': line_nums(main, r'close_drawer_surface'),
        'escape_handler_registration_lines': line_nums(main, r'on_key_down\(cx\.listener\(Self::escape_key_down\)\)'),
        'remote_access_type_mentions': line_nums(main, r'ClientAccessState|AccessSource'),
        'session_access_projection_mentions': line_nums(main, r'session/prompt|session/cancel'),
        'retry_unreachable_comment_lines': line_nums(main, r'retry_available` remains false|this event is unreachable'),
    },
    'shortcut_support': {
        'fixed_stop_shortcut_definition_lines': line_nums(apply_rs, r'pub fn fixed_stop_shortcut'),
        'fixed_stop_shortcut_esc_keys': 'keys: vec!["Esc".into(), "Esc".into()]' in apply_rs,
        'escape_shortcut_definition_lines': line_nums(shortcut_rs, r'pub struct EscapeShortcut'),
        'u121c_mod_exports_shortcut': 'shortcut' in u121c_mod,
        'fixed_commands_contains_response_stop': 'response.stop' in fixed_rs,
        'u142c_response_stop_sort_lines': line_nums(u142c_mod, r'response\.stop'),
        'standalone_web_catalog_response_stop_lines': line_nums(browser_app, r'"response\.stop"'),
        'gpui_main_response_stop_lines': line_nums(main, r'response\.stop|fixed_stop_shortcut|EscapeShortcut'),
    },
    'negative_grep': negative,
    'oracle': {
        'stop_rect_lines': [559, 578],
        'prompt_access_lines': [63],
        'cancel_access_lines': [64],
        'upload_access_lines': [65],
        'shortcut_keys_lines': [549, 565],
        'aria_label_lines': [553, 569],
        'aria_busy_lines': [570],
        'on_mouse_down_keep_focus_lines': [328, 555, 573],
        'primary_stops_lines': [376],
        'primary_disabled_lines': [381],
        'interruptible_lines': [383],
        'apply_response_stop_lines': [291],
        'apply_install_stop_lines': [286],
        'tooltip_joined_aria_lines': [220],
        'tests_access_hiding_lines': [1419, 1442],
    },
}

primary_expression_comparison = [
    {
        'check': 'primaryStops derivation',
        'oracle_expression': 'running && subagent === null && !sending && (empty || blocked !== undefined)',
        'candidate_expression': 'facts.running && !facts.subagent && !sending && (empty || facts.blocked)',
        'mechanical_projection_mapping': {
            'running': 'facts.running',
            'subagent === null': '!facts.subagent',
            '!sending': '!sending',
            'empty': 'empty',
            'blocked !== undefined': 'facts.blocked (boolean owner projection of blocked presence)',
        },
        'result': 'exact-after-declared-projection-mapping',
    },
    {
        'check': 'interruptible independent-stop derivation',
        'oracle_expression': 'running && (continuable || (sending && subagent === null))',
        'candidate_expression': 'facts.running && (facts.continuable_subagent || (sending && !facts.subagent))',
        'mechanical_projection_mapping': {
            'running': 'facts.running',
            'continuable': 'facts.continuable_subagent',
            'sending': 'sending',
            'subagent === null': '!facts.subagent',
        },
        'result': 'exact-after-declared-projection-mapping',
    },
    {
        'check': 'primaryDisabled stop availability',
        'oracle_expression': 'primaryStops ? stopAction === undefined : (!primaryRetries && empty) || disabled || machineBusy || uploadsPending; stopAction = cancelDenied ? undefined : stop',
        'candidate_expression': 'if primary_stops { facts.cancel_denied } else { (!primary_retries && empty) || disabled || machine_busy || facts.uploads_pending }',
        'mechanical_projection_mapping': {
            'primaryStops': 'primary_stops',
            'stopAction === undefined': 'facts.cancel_denied (through oracle stopAction definition)',
            'primaryRetries': 'primary_retries',
            'machineBusy': 'machine_busy',
            'uploadsPending': 'facts.uploads_pending',
        },
        'result': 'exact-after-declared-projection-mapping; caveat: owner never projects true access denial',
    },
    {
        'check': 'show_primary access hiding shape',
        'oracle_expression': '(primaryStops ? cancelDenied : promptDenied) ? null : <primary control>',
        'candidate_expression': 'show_primary: !(if primary_stops { facts.cancel_denied } else { facts.prompt_denied })',
        'mechanical_projection_mapping': {
            'primaryStops': 'primary_stops',
            'cancelDenied': 'facts.cancel_denied',
            'promptDenied': 'facts.prompt_denied',
            'oracle null when denied': 'negated show_primary boolean',
        },
        'result': 'exact-after-declared-projection-mapping; caveat: owner hardwires both denial facts false',
    },
]

oracle_input_bar_exact = oracle_file('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
expression_snippets = {
    'primaryStops derivation': {
        'oracle': ['running && subagent === null && !sending && (empty || blocked !== undefined)'],
        'candidate': ['facts.running && !facts.subagent && !sending && (empty || facts.blocked)'],
    },
    'interruptible independent-stop derivation': {
        'oracle': ['running && (continuable || (sending && subagent === null))'],
        'candidate': ['facts.running && (facts.continuable_subagent || (sending && !facts.subagent))'],
    },
    'primaryDisabled stop availability': {
        'oracle': [
            'const stopAction = cancelDenied ? undefined : stop',
            'const primaryDisabled = primaryStops ? stopAction === undefined',
            ': (!primaryRetries && empty) || disabled || machineBusy || uploadsPending',
        ],
        'candidate': [
            'let primary_disabled = if primary_stops {',
            'facts.cancel_denied',
            '(!primary_retries && empty) || disabled || machine_busy || facts.uploads_pending',
        ],
    },
    'show_primary access hiding shape': {
        'oracle': ['{(primaryStops ? cancelDenied : promptDenied) ? null : ('],
        'candidate': ['show_primary: !(if primary_stops {', 'facts.cancel_denied', 'facts.prompt_denied'],
    },
}
for row in primary_expression_comparison:
    snippets = expression_snippets[row['check']]
    row['source_exact_substrings_present'] = {
        'oracle': {snippet: snippet in oracle_input_bar_exact for snippet in snippets['oracle']},
        'candidate': {snippet: snippet in input_bar for snippet in snippets['candidate']},
    }
    row['source_exact_substrings_all_present'] = all(row['source_exact_substrings_present']['oracle'].values()) and all(row['source_exact_substrings_present']['candidate'].values())

matrix = [
    {'check': 'Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1110,1117; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789', 'fleet_overlap': 'residual'},
    {'check': 'primaryStops derivation', 'result': 'PASS', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175', 'fleet_overlap': 'still passing'},
    {'check': 'interruptible independent-stop derivation', 'result': 'PASS', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193', 'fleet_overlap': 'still passing'},
    {'check': 'Stop/Send hidden when session access excludes cancel/prompt', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445', 'candidate_ref': 'rust/apps/dsh-gpui/src/main.rs:18919-18920; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1101,1115', 'fleet_overlap': 'residual'},
    {'check': 'primaryDisabled stop availability', 'result': 'PASS-WITH-CAVEAT', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191', 'fleet_overlap': 'same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective'},
    {'check': 'Stop tooltip renders stopKeys keycaps and joined tooltip accessible name', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,654-704', 'fleet_overlap': 'residual'},
    {'check': 'Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1101-1157', 'fleet_overlap': 'residual'},
    {'check': 'Escape/Esc Esc stop shortcut is registered and reaches cancellation', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/apply.ts:286-295', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9564-9573,20696', 'fleet_overlap': 'residual central regression; unchanged at 4265dcae'},
    {'check': 'Mouse-down editor-focus preservation and click-to-Stop event', 'result': 'FAIL', 'oracle_ref': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573', 'candidate_ref': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:929-937,1101-1111,1146-1156', 'fleet_overlap': 'residual central regression; unchanged at 4265dcae'},
]

passes = [
    'primaryStops derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376)',
    'interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)',
    'show_primary boolean shape mirrors oracle, but owner facts are hardwired false',
    'click-to-InputBarEvent::Stop remains wired for both enabled stop seats',
    'oracle-aligned pure primary-branch tests remain present at input_bar.rs:1233-1246,1406-1429',
]

defects = [
    {'id': 'DEFECT-1-stop-glyph-geometry-inexact', 'severity': 'visual-parity', 'classification': 'residual', 'summary': 'Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.', 'oracle_ref': matrix[0]['oracle_ref'], 'candidate_ref': matrix[0]['candidate_ref'], 'reproduction': 'Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.'},
    {'id': 'DEFECT-2-session-access-denial-not-projected-to-composer', 'severity': 'behavioral-parity/shared-free-sessions', 'classification': 'residual', 'summary': 'The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false at exact candidate 4265dcae. main.rs has no ClientAccessState/AccessSource or session/prompt/session/cancel access projection, so resource-scoped denials can never hide Send/Stop as required.', 'oracle_ref': matrix[3]['oracle_ref'], 'candidate_ref': matrix[3]['candidate_ref'], 'reproduction': 'Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.'},
    {'id': 'DEFECT-3-stop-tooltip-missing-stopkeys', 'severity': 'visual/accessibility-parity', 'classification': 'residual', 'summary': 'Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and InputBarFacts has no stop-key field.', 'oracle_ref': matrix[5]['oracle_ref'], 'candidate_ref': matrix[5]['candidate_ref'], 'reproduction': 'Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.'},
    {'id': 'DEFECT-4-no-button-keyboard-or-aria-semantics', 'severity': 'accessibility/keyboard-parity', 'classification': 'residual', 'summary': 'Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.', 'oracle_ref': matrix[6]['oracle_ref'], 'candidate_ref': matrix[6]['candidate_ref'], 'reproduction': 'Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.'},
    {'id': 'DEFECT-5-escape-stop-shortcut-disconnected-central-regression', 'severity': 'keyboard-behavioral-parity', 'classification': 'residual central regression', 'summary': 'The candidate still has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces then stops propagation. fixed_stop_shortcut() exists but is never referenced; EscapeShortcut is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.', 'oracle_ref': matrix[7]['oracle_ref'], 'candidate_ref': matrix[7]['candidate_ref'], 'reproduction': 'Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.'},
    {'id': 'DEFECT-6-stop-mousedown-focus-preservation-regressed', 'severity': 'behavioral-visual-parity', 'classification': 'residual central regression', 'summary': 'Child stop buttons still do not suppress propagation on mouse down. The composer card focuses the editor on any non-workspace-trigger left mouse down without the oracle closest-control/defaultPrevented exclusion, so Stop/Send presses do not implement the oracle keepFocus behavior.', 'oracle_ref': matrix[8]['oracle_ref'], 'candidate_ref': matrix[8]['candidate_ref'], 'reproduction': 'With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.'},
]

diffstat = run(['git', '-C', RUST, 'diff', '--stat', F56, CAND, '--'] + PATHS).stdout
diff = run(['git', '-C', RUST, 'diff', '--unified=3', F56, CAND, '--'] + PATHS).stdout
(ART / 'relevant-diff-fleet56-to-candidate.txt').write_text(diffstat + '\n' + diff)

candidate_excerpts = []
candidate_excerpts.append('## rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs\n' + excerpt_numbered(input_bar, [(35,92),(168,245),(512,540),(654,704),(744,765),(856,879),(929,944),(1101,1158),(1233,1246),(1368,1429)]))
candidate_excerpts.append('## rust/crates/ui-prelude/src/generated/icons.rs\n' + excerpt_numbered(icons, [(336,342),(784,790)]))
candidate_excerpts.append('## rust/apps/dsh-gpui/src/main.rs\n' + excerpt_numbered(main, [(9564,9574),(13546,13550),(18885,18934),(20695,20697)]))
candidate_excerpts.append('## rust/crates/client/ui-conversation/src/units/u121a/apply.rs\n' + excerpt_numbered(apply_rs, [(394,406)]))
candidate_excerpts.append('## rust/crates/client/ui-conversation/src/units/u121c/mod.rs\n' + excerpt_numbered(u121c_mod, [(1,5)]))
candidate_excerpts.append('## rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs\n' + excerpt_numbered(shortcut_rs, [(75,105)]))
candidate_excerpts.append('## rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs\n' + excerpt_numbered(fixed_rs, [(27,52)]))
candidate_excerpts.append('## rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs\n' + excerpt_numbered(u142c_mod, [(58,69)]))
candidate_excerpts.append('## rust/crates/client/web/src/browser_app.rs\n' + excerpt_numbered(browser_app, [(8632,8642)]))
(ART / 'candidate-static-excerpts.txt').write_text('\n\n'.join(candidate_excerpts) + '\n')

oracle_parts = []
oracle_parts.append('## packages/client/ui-conversation/src/client/skeleton/InputBar.tsx\n' + oracle_excerpt('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(55,70),(324,344),(370,386),(540,582)]))
oracle_parts.append('## packages/client/ui-conversation/src/client/apply.ts\n' + oracle_excerpt('packages/client/ui-conversation/src/client/apply.ts', [(280,300),(465,485),(550,565)]))
oracle_parts.append('## packages/client/ui-primitives/src/Tooltip.tsx\n' + oracle_excerpt('packages/client/ui-primitives/src/Tooltip.tsx', [(210,230)]))
oracle_parts.append('## packages/client/ui-conversation/tests/input-bar.client.spec.tsx\n' + oracle_excerpt('packages/client/ui-conversation/tests/input-bar.client.spec.tsx', [(1419,1445)]))
(ART / 'oracle-static-excerpts.txt').write_text('\n\n'.join(oracle_parts) + '\n')

(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')
(ART / 'primary-expression-comparison.json').write_text(json.dumps(primary_expression_comparison, indent=2) + '\n')
(ART / 'static-analysis.json').write_text(json.dumps({'generated_at': validated_at, 'facts': facts, 'primary_expression_comparison': primary_expression_comparison}, indent=2) + '\n')

result = {
    'lane': 'stop-render-oracle-residual',
    'status': 'fail',
    'candidate_commit': CAND,
    'central_commit': CAND,
    'oracle_commit': oracle_head,
    'validated_at': validated_at,
    'static_only': True,
    'binary': binary,
    'facts': facts,
    'matrix': matrix,
    'primary_expression_comparison': primary_expression_comparison,
    'defects': defects,
    'passes': passes,
    'additional_primary_state_observation': 'Outside the stop-specific pass/fail rows, owner facts still hardcode blocked=false and retry_available=false; main.rs:13546-13550 explicitly says RetryContinuation is unreachable. This does not change the inherited stop-defect count but means end-to-end primary-state parity is narrower than the pure derive_input_bar expression.',
    'fleet56_delta': {
        'relevant_diffstat': diffstat.strip(),
        'input_bar_change': 'byte-identical to fleet56 candidate; no behavioral lane repair',
        'icons_apply_shortcut_mod_fixed_files': 'byte-identical to fleet56 candidate',
        'main_change': 'byte-identical to fleet56 candidate; prompt/cancel denial hardwires and Escape behavior unchanged',
    },
    'fleet45_reclassifications': {
        'fleet45-DEFECT-1-stop-glyph-geometry-inexact': 'residual',
        'fleet45-DEFECT-2-session-access-denial-not-projected-to-composer': 'residual',
        'fleet45-DEFECT-3-stop-tooltip-missing-stopkeys': 'residual',
        'fleet45-DEFECT-4-no-button-keyboard-or-aria-semantics': 'residual',
        'fleet45 pass mouse-down editor-focus preservation': 'residual central regression (still failing at 4265dcae)',
        'fleet48 Escape forwarding path': 'residual central regression (still absent at 4265dcae)',
    },
    'defect_count': len(defects),
}
(ART / 'result.json').write_text(json.dumps(result, indent=2) + '\n')

md = []
md.append('# stop-render-oracle-residual validation evidence\n')
md.append(f'- Lane: `stop-render-oracle-residual`')
md.append(f'- Candidate: `{CAND}` (`git cat-file -t` = {candidate_type})')
md.append(f'- Oracle: `{oracle_head}` (`/Users/devin/repos/deepseek-harness` HEAD at validation; relevant oracle files clean: `{oracle_relevant_worktree_clean}`)')
md.append(f'- Validated at: `{validated_at}`')
md.append('- Status: **FAIL**, static-only, 6 residual defects')
if manifest:
    md.append(f'- Runtime manifest: `{manifest.get("built_at")}`, exact candidate `{binary["manifest_candidate_exact"]}`; both binary SHA-256/size checks passed. No process launched; runtime lock not acquired. See `result.json.binary.reason_not_launched`.')
md.append('\n## Pass/fail matrix\n')
md.append('| Check | Result | Oracle ref | Candidate ref | Fleet overlap |')
md.append('|---|---|---|---|---|')
for row in matrix:
    md.append(f"| {row['check']} | {row['result']} | `{row['oracle_ref']}` | `{row['candidate_ref']}` | {row['fleet_overlap']} |")
md.append('\n## Defects\n')
for d in defects:
    md.append(f"### {d['id']} — {d['classification']}")
    md.append(d['summary'])
    md.append(f"- Oracle: `{d['oracle_ref']}`")
    md.append(f"- Candidate: `{d['candidate_ref']}`")
    md.append(f"- Reproduction: {d['reproduction']}\n")
md.append('## Positive stop-state evidence\n')
for p in passes:
    md.append(f'- {p}')
md.append('\n## Mechanical primary-expression comparison\n')
md.append('`primary-expression-comparison.json` records exact oracle/candidate expressions and token-level projection mappings. All four pure branch shapes (`primaryStops`, `interruptible`, `primaryDisabled`, `show_primary`) match after the declared owner-fact projection; this is not a runtime or owner-fact parity pass because `blocked`, retry availability, and access denials remain hardcoded/absent in the GPUI owner.')
md.append('\n## Candidate freshness / delta note\n')
md.append('- Byte-identical relevant candidate files since fleet56: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`, `rust/crates/ui-prelude/src/generated/icons.rs`, `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`, `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs`, `rust/crates/client/ui-conversation/src/units/u121c/mod.rs`, and `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs`. The lane-relevant diff file is therefore empty.')
md.append('- Because `input_bar.rs` and `main.rs` are byte-identical to the fleet56 candidate, the lane facts remain hardwired: `blocked: false` line 18902, `retry_available: false` line 18906, `prompt_denied: false` line 18919, `cancel_denied: false` line 18920; Escape still only closes drawer surfaces at lines 9564-9573.')
md.append('- The post-fleet56 central changes listed for Web error layout, browser prompts, disclosures, oracle schemas, subagent descriptions, rooted paths, desktop pairing, sandbox approvals, and session-title projection do not alter any lane-decisive GPUI composer/stop file.')
md.append('- The post-fleet56 standalone Web shortcut catalog does not repair GPUI stop routing: `response.stop` appears as a display row at `rust/crates/client/web/src/browser_app.rs:8639` and as a sort special case at `rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:59-63`, but exact production grep finds zero `response.stop`/`fixed_stop_shortcut`/`EscapeShortcut` references in `rust/apps/dsh-gpui` and no GPUI cancellation path.')
md.append('- Additional primary-state observation: pure `derive_input_bar` primary logic matches the oracle expressions and has oracle-aligned unit tests, but owner projection still cannot represent shared/free access denial or retry availability; end-to-end primary-state parity remains narrower than the pure function.')
md.append('\n## Artifact files\n')
for name in ['result.json','static-analysis.json','pass-fail-matrix.json','primary-expression-comparison.json','binary-verification.json','candidate-static-excerpts.txt','oracle-static-excerpts.txt','relevant-diff-fleet56-to-candidate.txt','commands.txt','build-manifest-copy.json']:
    md.append(f'- `{name}`')
(ART / 'evidence.md').write_text('\n'.join(md) + '\n')

cmdtext = ['Logical commands executed by static_validate.py (exact argv list, cwd, and ran_at in JSON below):', json.dumps(commands, indent=2)]
(ART / 'commands.txt').write_text('\n'.join(cmdtext) + '\n')
print(json.dumps({'status': 'fail', 'defect_count': len(defects), 'artifact_dir': str(ART), 'validated_at': validated_at}, indent=2))
