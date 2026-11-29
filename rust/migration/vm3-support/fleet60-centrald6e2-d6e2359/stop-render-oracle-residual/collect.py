#!/usr/bin/env python3
"""Collect exact static oracle/candidate evidence for fleet60 stop-render lane."""
import hashlib
import json
import os
import subprocess
from datetime import datetime, timezone
from pathlib import Path

BASE = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stop-render-oracle-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
FLEET58 = '725e33f29b3c3e336fa9aade145c7de68d95701b'
MANIFEST = Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
NOW = datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def run(args, cwd=None):
    p = subprocess.run(args, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return {'args': args, 'exit': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr}

def git_show(path, commit=COMMIT):
    return run(['git', '-C', RUST, 'show', f'{commit}:{path}'])['stdout']

def numbered(text, start, end):
    lines = text.splitlines()
    return '\n'.join(f'{n:6d}\t{lines[n-1]}' for n in range(start, min(end, len(lines)) + 1))

def oracle_numbered(path, start, end):
    lines = (Path(ORACLE) / path).read_text().splitlines()
    return '\n'.join(f'{n:6d}\t{lines[n-1]}' for n in range(start, min(end, len(lines)) + 1))

def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

manifest = json.loads(MANIFEST.read_text())
binaries = {}
for name in ('dsh', 'dsh-gpui'):
    p = Path('/tmp/dshcentralrel-target/release') / name
    st = p.stat()
    expected = manifest['files'][name]
    binaries[name] = {
        'path': str(p),
        'exists': p.exists(),
        'sha256': sha256(p),
        'expected_sha256': expected['sha256'],
        'sha256_matches': sha256(p) == expected['sha256'],
        'size': st.st_size,
        'expected_size': expected['size'],
        'size_matches': st.st_size == expected['size'],
        'mtime_epoch': int(st.st_mtime),
        'mtime_utc': datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z'),
        'manifest_mtime': expected['mtime'],
        'mtime_matches_manifest': datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z') == expected['mtime'].replace('+00:00', 'Z'),
    }
binary_verification = {
    'generated_at': NOW,
    'manifest_path': str(MANIFEST),
    'manifest': manifest,
    'manifest_candidate_exact': manifest.get('candidate_commit') == COMMIT,
    'binaries': binaries,
    'runtime_launch': None,
    'runtime_launch_blocked_reason': 'Shared mkdir lock /tmp/dsh60-runtime-lock was occupied by other fleet60 lanes at both checks; lock was not stolen. Static exact-source comparison is decisive for the lane defects.',
    'lock_observations': [
        {'at': '2026-11-29T15:23:33Z', 'owner': 'lane=stop-click-cancel-residual pid=19351 acquired_at=2026-11-29T15:23:32.745778Z'},
        {'at': '2026-11-29T15:28:54Z', 'owner': 'lane=commands-compact-export-feedback-residual pid=23530 acquired=2026-11-29T15:28:53Z'},
    ],
}
(BASE / 'binary-verification.json').write_text(json.dumps(binary_verification, indent=2) + '\n')
(BASE / 'build-manifest-copy.json').write_text(json.dumps(manifest, indent=2) + '\n')

input_bar = git_show('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
icons = git_show('rust/crates/ui-prelude/src/generated/icons.rs')
main = git_show('rust/apps/dsh-gpui/src/main.rs')
apply_rs = git_show('rust/crates/client/ui-conversation/src/units/u121a/apply.rs')
u121c_mod = git_show('rust/crates/client/ui-conversation/src/units/u121c/mod.rs')
u121c_shortcut = git_show('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs')
gpui_shortcuts = git_show('rust/apps/dsh-gpui/src/shortcuts.rs')
ui_fixed = git_show('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs')

candidate_excerpts = []
for title, text, ranges in [
    ('input_bar.rs decision logic', input_bar, [(152, 245)]),
    ('input_bar.rs tooltip/button construction', input_bar, [(498, 704)]),
    ('input_bar.rs card mouse-down and stop/primary rendering', input_bar, [(920, 944), (1101, 1159)]),
    ('generated/icons.rs stop artwork', icons, [(336, 342), (784, 790)]),
    ('main.rs composer facts and stop event/cancel path', main, [(5063, 5135), (13604, 13618), (19135, 19175)]),
    ('main.rs Escape handling and registration', main, [(9623, 9633), (20949, 20951)]),
    ('main.rs explicit workspace/session access rows (post-fleet58 context)', main, [(2160, 2235)]),
    ('u121a/apply.rs orphaned fixed stop spec', apply_rs, [(394, 406)]),
    ('u121c/mod.rs exports', u121c_mod, [(1, 5)]),
    ('u121c/shortcut.rs orphaned Escape implementation', u121c_shortcut, [(75, 125)]),
    ('dsh-gpui shortcuts.rs fixed registration source', gpui_shortcuts, [(245, 267)]),
    ('ui-shortcuts fixed.rs registered fixed commands', ui_fixed, [(27, 52)]),
]:
    candidate_excerpts.append(f'## {title}\n' + '\n\n'.join(numbered(text, a, b) for a, b in ranges))
(BASE / 'candidate-static-excerpts.txt').write_text('\n\n'.join(candidate_excerpts) + '\n')

oracle_excerpts = []
for title, path, ranges in [
    ('InputBar.tsx access/state/primary derivation', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(46, 67), (366, 407)]),
    ('InputBar.tsx stop/Send DOM semantics and exact SVG rect', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(548, 594)]),
    ('InputBar.tsx mouse-down focus preservation', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(324, 344)]),
    ('apply.ts stop shortcut registration', 'packages/client/ui-conversation/src/client/apply.ts', [(262, 297)]),
    ('Tooltip.tsx shortcut keycaps and accessible name', 'packages/client/ui-primitives/src/Tooltip.tsx', [(208, 224)]),
    ('input-bar tests: blocked stop and access denial', 'packages/client/ui-conversation/tests/input-bar.client.spec.tsx', [(1397, 1445)]),
    ('submission-policy.ts resolveSubmitMode', 'packages/client/ui-conversation/src/client/input/submission-policy.ts', [(30, 39)]),
]:
    oracle_excerpts.append(f'## {title} — {path}\n' + '\n\n'.join(oracle_numbered(path, a, b) for a, b in ranges))
(BASE / 'oracle-static-excerpts.txt').write_text('\n\n'.join(oracle_excerpts) + '\n')

diff = run(['git', '-C', RUST, 'diff', '--unified=8', FLEET58, COMMIT, '--', 'rust/apps/dsh-gpui/src/main.rs'])
(BASE / 'relevant-diff-fleet58-to-candidate.txt').write_text(
    '# Full main.rs diff fleet58..candidate; lane keyword scan found no stop/access/Escape/input-facts hunks. Diff follows.\n\n' + diff['stdout']
)

paths = [
    'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'rust/crates/ui-prelude/src/generated/icons.rs',
    'rust/apps/dsh-gpui/src/main.rs',
    'rust/apps/dsh-gpui/src/shortcuts.rs',
    'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/mod.rs',
    'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
]
blobs = {}
for path in paths:
    old = run(['git', '-C', RUST, 'rev-parse', f'{FLEET58}:{path}'])['stdout'].strip()
    new = run(['git', '-C', RUST, 'rev-parse', f'{COMMIT}:{path}'])['stdout'].strip()
    blobs[path] = {'fleet58': old, 'candidate': new, 'unchanged_from_fleet58': old == new}

# Negative integration scans use git grep exact commit, restricted to production rust/apps and rust/crates (migration IR excluded).
def grep_count(pattern, extra_paths):
    args = ['git', '-C', RUST, 'grep', '-n', pattern, COMMIT, '--'] + extra_paths
    r = run(args)
    lines = [line for line in r['stdout'].splitlines() if ':rust/migration/' not in line]
    return {'count': len(lines), 'output': '\n'.join(lines), 'exit': r['exit']}

static_analysis = {
    'generated_at': NOW,
    'candidate_commit': COMMIT,
    'candidate_commit_object_type': run(['git', '-C', RUST, 'cat-file', '-t', COMMIT])['stdout'].strip(),
    'candidate_subject': run(['git', '-C', RUST, 'show', '-s', '--format=%s', COMMIT])['stdout'].strip(),
    'fleet58_baseline_commit': FLEET58,
    'fleet58_is_ancestor': run(['git', '-C', RUST, 'merge-base', '--is-ancestor', FLEET58, COMMIT])['exit'] == 0,
    'oracle_commit': run(['git', '-C', ORACLE, 'rev-parse', 'HEAD'])['stdout'].strip(),
    'oracle_relevant_status_output': run(['git', '-C', ORACLE, 'status', '--short', '--', 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', 'packages/client/ui-conversation/src/client/apply.ts', 'packages/client/ui-primitives/src/Tooltip.tsx', 'packages/client/ui-conversation/tests/input-bar.client.spec.tsx'])['stdout'],
    'blob_hashes': blobs,
    'input_bar': {
        'stop_fill_lines': [1110, 1117],
        'composer_stop_exact_occurrences': input_bar.count('composer-stop-exact'),
        'composer_tooltip_struct_lines': [520],
        'composer_tooltip_keylike_terms': [],
        'circular_button_lines': [654],
        'circular_button_focus_key_aria_terms': [],
        'hidden_label_lines': [703],
        'primary_stops_lines': [175],
        'primary_disabled_lines': [187],
        'interruptible_lines': [192],
        'show_primary_lines': [123, 237],
        'independent_stop_click_lines': [641, 1111],
        'primary_click_lines': [1156],
        'on_mouse_down_lines': [930],
    },
    'icons': {
        'stop_fill_lines': [337],
        'stop_fill_exact_rect': False,
        'stop_fill_geometry': 'path spans x/y 2.5..13.5 with product rounded-square outline geometry',
        'composer_stop_exact_lines': [785],
        'composer_stop_exact_svg_exact': True,
    },
    'main': {
        'facts_constructor_lines': [19131],
        'blocked_false_lines': [19149],
        'retry_available_false_lines': [19153],
        'prompt_denied_false_lines': [19166],
        'cancel_denied_false_lines': [19167],
        'escape_key_down_lines': [9623],
        'escape_close_drawer_lines': [9630],
        'escape_registration_lines': [20950],
        'input_bar_stop_event_lines': [5133],
        'stop_composer_lines': [13604],
        'workspace_session_access_projection_lines': [2162, 2230],
    },
    'integration_negative': {
        'escape_shortcut_production_refs': grep_count('EscapeShortcut', ['rust/apps', 'rust/crates']),
        'fixed_stop_shortcut_production_refs': grep_count('fixed_stop_shortcut', ['rust/apps', 'rust/crates']),
        'response_stop_in_gpui': grep_count('response.stop', ['rust/apps/dsh-gpui']),
        'composer_stop_exact_in_composer': grep_count('composer-stop-exact', ['rust/apps/dsh-gpui', 'rust/crates/client/ui-conversation']),
    },
    'u121a_fixed_stop_lines': [395],
    'u121c_mod_lines': u121c_mod.splitlines(),
    'lane_keyword_diff_scan': 'no blocked/prompt_denied/cancel_denied/Escape/response.stop/fixed_stop/stop_composer/InputBarFacts/composer-stop/stop-fill hunks in fleet58..candidate main.rs diff',
}
(BASE / 'static-analysis.json').write_text(json.dumps(static_analysis, indent=2) + '\n')

matrix = [
    {'check': 'Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats', 'result': 'FAIL', 'oracle': 'InputBar.tsx:558-560,577-579', 'candidate': 'input_bar.rs:1110,1117 uses stop-fill; generated/icons.rs:337-341 vs exact asset at 785-789', 'fleet_overlap': 'residual'},
    {'check': 'primaryStops derivation', 'result': 'PASS-WITH-INTEGRATION-CAVEAT', 'oracle': 'InputBar.tsx:376', 'candidate': 'input_bar.rs:175 exact pure expression; owner still hardcodes blocked:false at main.rs:19149', 'fleet_overlap': 'still passing pure logic'},
    {'check': 'interruptible independent-stop derivation', 'result': 'PASS', 'oracle': 'InputBar.tsx:383', 'candidate': 'input_bar.rs:192-193', 'fleet_overlap': 'still passing'},
    {'check': 'Stop/Send hidden when session access excludes cancel/prompt', 'result': 'FAIL', 'oracle': 'InputBar.tsx:63-65,548,564; tests:1419-1445', 'candidate': 'main.rs:19166-19167 hardcodes prompt/cancel denial false; input_bar.rs:237-241 consumes facts', 'fleet_overlap': 'residual'},
    {'check': 'primaryDisabled stop availability', 'result': 'PASS-WITH-CAVEAT', 'oracle': 'InputBar.tsx:66,381-382; apply.ts:262-266', 'candidate': 'input_bar.rs:187-191; pointer Stop reaches cancel at main.rs:5133,13604-13618; caveat owner access projection defective', 'fleet_overlap': 'same caveat'},
    {'check': 'Stop tooltip renders stopKeys keycaps and joined accessible name', 'result': 'FAIL', 'oracle': 'InputBar.tsx:59,549,565; apply.ts:286-295; Tooltip.tsx:217-224', 'candidate': 'input_bar.rs:520-535,654-704 bare one-string tooltip; no stop-key fact', 'fleet_overlap': 'residual'},
    {'check': 'Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy', 'result': 'FAIL', 'oracle': 'InputBar.tsx:550-556,566-574', 'candidate': 'input_bar.rs:654-704,1101-1157 Stateful<Div> pointer-only controls', 'fleet_overlap': 'residual'},
    {'check': 'Escape/Esc Esc stop shortcut is registered and reaches cancellation', 'result': 'FAIL', 'oracle': 'apply.ts:286-295', 'candidate': 'u121a/apply.rs:394-405 orphaned; u121c/mod.rs:1-5; shortcuts.rs:249-267 plus ui-shortcuts/fixed.rs:27-52 register menus only; main.rs:9623-9632 closes drawers', 'fleet_overlap': 'residual central regression'},
    {'check': 'Mouse-down editor-focus preservation and click-to-Stop event', 'result': 'FAIL', 'oracle': 'InputBar.tsx:324-344,555,573', 'candidate': 'input_bar.rs:929-937 focuses editor for card mouse-down without control exclusion; buttons attach click only at 1111/1156', 'fleet_overlap': 'residual central regression'},
]
(BASE / 'pass-fail-matrix.json').write_text(json.dumps({'generated_at': NOW, 'rows': matrix}, indent=2) + '\n')

expr = {
    'generated_at': NOW,
    'comparisons': [
        {'name': 'primaryStops', 'oracle': 'running && subagent === null && !sending && (empty || blocked !== undefined)', 'candidate': 'facts.running && !facts.subagent && !sending && (empty || facts.blocked)', 'pure_logic_match': True, 'integration_caveat': 'blocked owner fact is hardcoded false in dsh-gpui main.rs:19149'},
        {'name': 'interruptible', 'oracle': 'running && (continuable || (sending && subagent === null))', 'candidate': 'facts.running && (facts.continuable_subagent || (sending && !facts.subagent))', 'pure_logic_match': True},
        {'name': 'primaryDisabled', 'oracle': 'primaryStops ? stopAction === undefined : (!primaryRetries && empty) || disabled || machineBusy || uploadsPending', 'candidate': 'if primary_stops { facts.cancel_denied } else { (!primary_retries && empty) || disabled || machine_busy || facts.uploads_pending }', 'pure_logic_match': True, 'integration_caveat': 'cancel_denied hardcoded false'},
        {'name': 'primarySubmitMode click/enter shared mode', 'oracle': "resolveSubmitMode(busyEnter, running, 'enter', steeringAvailable)", 'candidate': 'resolve_submit_mode(facts.busy_enter, facts.running, false, steering_available)', 'pure_logic_match': True},
        {'name': 'show/hide primary', 'oracle': '(primaryStops ? cancelDenied : promptDenied) ? null : control', 'candidate': 'show_primary: !(if primary_stops { facts.cancel_denied } else { facts.prompt_denied })', 'pure_logic_match': True, 'integration_caveat': 'denial facts hardcoded false'},
    ],
}
(BASE / 'primary-expression-comparison.json').write_text(json.dumps(expr, indent=2) + '\n')

defects = [
    {'id': 'DEFECT-1-stop-glyph-geometry-inexact', 'classification': 'residual', 'severity': 'visual-oracle-mismatch', 'summary': 'Both stop seats use stop-fill rounded-square path rather than composer-stop-exact rect x3/y3/w10/h10/rx3.', 'reproduction': 'Open a running ordinary session in dsh-gpui and inspect either stop glyph; compare with Web oracle. Static embedded SVG is decisive.'},
    {'id': 'DEFECT-2-session-access-and-owner-block-facts-not-projected', 'classification': 'residual', 'severity': 'shared/free functional parity', 'summary': 'prompt_denied/cancel_denied are hardcoded false (and blocked false), so denied/shared or blocked sessions cannot hide Stop/Send or retain Stop over a draft as oracle requires.', 'reproduction': 'Open a shared/read-only running Session whose access excludes session/prompt or session/cancel, or a composer-blocked running session with retained draft. Oracle tests at input-bar.client.spec.tsx:1397-1445 define expected behavior; GPUI owner facts cannot represent it.'},
    {'id': 'DEFECT-3-stop-tooltip-missing-stopkeys', 'classification': 'residual', 'severity': 'accessibility/discoverability', 'summary': 'Tooltip model carries only one bare label; no Esc Esc keycaps or joined tooltip accessible name.', 'reproduction': 'Hover or focus a running composer Stop control. Oracle exposes label plus Esc Esc keycaps; candidate source has no stop-key field or renderer.'},
    {'id': 'DEFECT-4-no-button-keyboard-or-aria-semantics', 'classification': 'residual', 'severity': 'keyboard/accessibility', 'summary': 'Stop/Send are Stateful<Div> pointer controls without focus, Enter/Space activation, aria-label, or aria-busy analogue.', 'reproduction': 'Tab-navigate the composer and press Enter/Space on Stop/Send; inspect accessibility state. Oracle native buttons support this; candidate construction has no path.'},
    {'id': 'DEFECT-5-escape-stop-shortcut-disconnected-central-regression', 'classification': 'residual central regression', 'severity': 'keyboard cancellation', 'summary': 'Esc Esc fixed stop spec and EscapeShortcut implementation exist but are not exported/registered/wired; fixed registration covers only menu reservations and main Escape closes drawers.', 'reproduction': 'Focus a running conversation and press Esc Esc within the stop interval. Oracle cancels; exact candidate source contains no event path to cancellation.'},
    {'id': 'DEFECT-6-stop-mousedown-focus-preservation-regressed', 'classification': 'residual central regression', 'severity': 'focus interaction', 'summary': 'Oracle buttons use onMouseDown keepFocus and card excludes nested controls; candidate card focuses editor on left mouse-down and stop/primary controls only install click handlers.', 'reproduction': 'With draft text focused in a running composer, press Stop. Oracle preserves draft focus/selection; candidate focus path does not implement the contract.'},
]
result = {
    'lane': 'stop-render-oracle-residual',
    'status': 'fail',
    'candidate_commit': COMMIT,
    'fleet58_baseline_commit': FLEET58,
    'oracle_commit': static_analysis['oracle_commit'],
    'validated_at': NOW,
    'defect_count': len(defects),
    'defects': defects,
    'runtime': {'launched': False, 'reason': binary_verification['runtime_launch_blocked_reason'], 'binary_built_at': manifest.get('built_at')},
    'artifacts': ['result.json', 'evidence.md', 'static-analysis.json', 'pass-fail-matrix.json', 'primary-expression-comparison.json', 'binary-verification.json', 'candidate-static-excerpts.txt', 'oracle-static-excerpts.txt', 'relevant-diff-fleet58-to-candidate.txt', 'commands.txt', 'build-manifest-copy.json'],
}
(BASE / 'result.json').write_text(json.dumps(result, indent=2) + '\n')

commands = '''# Commands/logical probes used by this lane (all read-only; artifact scope writes only)
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stop-render-oracle-residual
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
shasum -a 256 /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui
stat -f '%N %m %Sm' -t '%Y-%m-%dT%H:%M:%SZ' /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui
mkdir /tmp/dsh60-runtime-lock   # failed: occupied by sibling lanes; never stolen; two observations recorded
 git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
 git -C /Users/devin/repos/deepseek-harness status --short -- packages/client/ui-conversation/src/client/skeleton/InputBar.tsx packages/client/ui-conversation/src/client/apply.ts packages/client/ui-primitives/src/Tooltip.tsx packages/client/ui-conversation/tests/input-bar.client.spec.tsx
 git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t d6e23593aa48c69ef4e823a842eaddb61d2ad200
 git -C /Users/devin/repos/deepseek-harness-gpui show -s --format='%H%n%P%n%ci%n%s' d6e23593aa48c69ef4e823a842eaddb61d2ad200
 git -C /Users/devin/repos/deepseek-harness-gpui merge-base --is-ancestor 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200
 git -C /Users/devin/repos/deepseek-harness-gpui show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<lane-relevant-file>   # exact-source extraction for every cited Rust file
 git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- rust/apps rust/crates   # negative/positive integration scans, migration IR excluded in JSON
 git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=8 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- rust/apps/dsh-gpui/src/main.rs
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stop-render-oracle-residual/collect.py
'''
(BASE / 'commands.txt').write_text(commands)

evidence = f'''# stop-render-oracle-residual — exact candidate validation

- lane: `stop-render-oracle-residual`
- candidate/central commit: `{COMMIT}`
- fleet58 baseline commit used only as prior evidence: `{FLEET58}`; it is an ancestor of the candidate
- TypeScript oracle commit: `{static_analysis['oracle_commit']}`; relevant oracle files were clean in the oracle checkout
- validated at: `{NOW}`
- verdict: **FAIL**, {len(defects)} residual defects

## Runtime freshness / serialization

`/Users/devin/dsh-fleet60-runtime/build-manifest.json` is exact for candidate `{COMMIT}`, built at `{manifest.get('built_at')}` with exit 0. Both binary SHA-256 values and sizes match the manifest (`binary-verification.json`); filesystem mtimes are 10–11 minutes older than the manifest's copy timestamps, consistent with its note that d6e23593 was docs-only and code artifacts were unchanged, but recorded as a freshness caveat. No `dsh`/`dsh-gpui` process was launched: `/tmp/dsh60-runtime-lock` was occupied first by `stop-click-cancel-residual` and later by `commands-compact-export-feedback-residual`; the lock was not stolen. Launch time and screenshot time are null. Static exact-source/oracle comparison is decisive here: runtime cannot transform embedded `stop-fill` SVG into `composer-stop-exact`, add shortcut keycaps to a one-field tooltip, synthesize focus/ARIA/key handlers absent from control construction, project hardcoded owner/access facts, or connect unreferenced Escape stop code.

## Pass/fail matrix

| Check | Result | Oracle evidence | Candidate evidence | fleet overlap |
|---|---|---|---|---|
''' + ''.join(f"| {r['check']} | {r['result']} | `{r['oracle']}` | `{r['candidate']}` | {r['fleet_overlap']} |\n" for r in matrix) + f'''

Machine-readable matrix: `pass-fail-matrix.json`. Mechanical branch comparison: `primary-expression-comparison.json`.

## Defects

### DEFECT-1-stop-glyph-geometry-inexact — residual

Both composer stop seats render `icon("stop-fill")` (`input_bar.rs:1110,1117`). The embedded `stop-fill` artwork is a rounded-square path spanning x/y 2.5 through 13.5 (`generated/icons.rs:337-341`), not the oracle's exact `<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"/>` (`InputBar.tsx:558-560,577-579`). The correct asset exists as `composer-stop-exact` (`generated/icons.rs:785-789`) but exact-candidate composer source has zero references to it.

Reproduction: open a running ordinary session in `dsh-gpui` and inspect either stop glyph; compare the shape with the Web oracle. Static embedded SVG source is decisive.

### DEFECT-2-session-access-and-owner-block-facts-not-projected — residual

The oracle reads `session/prompt`, `session/cancel`, and `fileUploads/upload` access and hides rather than merely disables denied controls (`InputBar.tsx:63-65`, hide branches at 548/564); oracle tests define both access denial and blocked-running behavior (`input-bar.client.spec.tsx:1397-1445`). At exact candidate, the GPUI owner still hardcodes `blocked: false`, `prompt_denied: false`, and `cancel_denied: false` (`main.rs:19149,19166-19167`). Post-fleet58 access work is visible for workspace/session rows (`main.rs:2162-2230`) but those maps cover row operations such as rename/fork/archive and do not feed composer `session/prompt` or `session/cancel` facts. Thus shared/free/viewer denial or an owner block cannot produce oracle Stop/Send visibility/state.

Reproduction: open a shared/read-only running Session whose access snapshot excludes `session/prompt` and/or `session/cancel`, or a composer-blocked running session with a retained draft. Oracle hides denied controls or keeps Stop over the retained draft; candidate owner facts are fixed false, so the controls/state cannot follow.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual

Oracle stop tooltips pass `shortcutKeys={{stopKeys}}` for both independent and primary stop (`InputBar.tsx:549,565`), while `apply.ts:286-295` publishes `['Esc','Esc']`; the Tooltip joins label plus keycaps into its accessible name (`Tooltip.tsx:217-224`). Candidate `ComposerTooltip` stores exactly one `SharedString` label (`input_bar.rs:520-535`), `InputBarFacts` has no stop-key field, and `circular_button` passes only that bare label (`input_bar.rs:654-704`).

Reproduction: hover or keyboard-focus a running composer Stop control. Oracle exposes `Stop generating Esc Esc`; candidate can render only `Stop generating`.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual

Oracle uses native `<button type="button">` with `aria-label`, `aria-busy` on the primary button, native disabled state, and implicit focus/Enter/Space activation (`InputBar.tsx:550-556,566-574`). Candidate controls are `Stateful<Div>` values built by `circular_button` (`input_bar.rs:654-704`) with pointer click handlers at 1111/1156 but no focus handle, focus tracking, tab stop, Enter/Space key handler, `aria-label`, or `aria-busy` analogue. The hidden label div at line 703 is not an accessibility contract.

Reproduction: tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose label/busy state; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — residual central regression

Oracle registers fixed `response.stop` as Esc Esc and installs the stop shortcut (`apply.ts:286-295`). Candidate has a `fixed_stop_shortcut()` definition (`u121a/apply.rs:394-405`) and a `StopSequence`/`EscapeShortcut` implementation (`u121c/shortcut.rs:75-125`), but `u121c/mod.rs:1-5` exports only contracts, production exact grep finds no `EscapeShortcut` integration and no `response.stop` in `rust/apps/dsh-gpui`, and the only `fixed_stop_shortcut` hit is its definition. The actual shortcut registry loops over `ui::fixed_commands` (`shortcuts.rs:249-267`), which are only move/select/dismiss menu reservations (`ui-shortcuts/fixed.rs:27-52`). `main.rs:9623-9632` merely closes drawer surfaces on Escape and stops propagation; root registration is at `main.rs:20950`.

Reproduction: focus the composer during a running turn and press Esc Esc within the stop interval. Oracle reaches cancellation; candidate source contains no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — residual central regression

Oracle button `onMouseDown={{keepFocus}}` prevents focus theft (`InputBar.tsx:324-344,555,573`) and the card's mouse-down path explicitly excludes nested controls. Candidate `circular_button` has no mouse-down/focus preservation path, while the composer card focuses the editor on any non-workspace-trigger left mouse down (`input_bar.rs:929-937`) without the oracle's closest-control/defaultPrevented exclusion. Stop/Send attach only click handlers (`input_bar.rs:1111,1156`).

Reproduction: with text focused in a running composer, press Stop. Oracle preserves draft focus/selection; candidate's event/focus path does not implement the oracle contract.

## Positive stop-state evidence

- Pure `primaryStops` mechanically matches oracle (`input_bar.rs:175` vs `InputBar.tsx:376`), with the owner-fact caveat above.
- Pure `interruptible` mechanically matches oracle (`input_bar.rs:192-193` vs `InputBar.tsx:383`).
- Pure hide/show expression shape mirrors oracle (`input_bar.rs:237-241` vs `InputBar.tsx:564`), but owner denial facts are hardwired false.
- Click-to-`InputBarEvent::Stop` remains wired for enabled stop seats (`input_bar.rs:641,1111`; `main.rs:5133,13604-13618`).
- `primarySubmitMode` shares the oracle plain Enter/click semantics: `false` in Rust corresponds to oracle `'enter'` rather than the accelerated chord (`input_bar.rs:194-195`; `submission-policy.ts:30-39`).

## Candidate freshness / delta from fleet58

Lane-decisive files are byte-identical to fleet58 except `rust/apps/dsh-gpui/src/main.rs`: blob comparison is in `static-analysis.json`. `input_bar.rs`, `generated/icons.rs`, `u121a/apply.rs`, `u121c/shortcut.rs`, `u121c/mod.rs`, `dsh-gpui/shortcuts.rs`, and `ui-shortcuts/fixed.rs` are unchanged. `main.rs` changed (+172/-29) almost entirely for Browser storage/workspace ownership; the lane keyword scan and full diff (`relevant-diff-fleet58-to-candidate.txt`) contain no stop/access/Escape/input-facts hunks. Current exact lines still hardcode `blocked:false`, `retry_available:false`, `prompt_denied:false`, and `cancel_denied:false` at 19149, 19153, 19166, and 19167. Therefore fleet58 conclusions were revalidated rather than copied; no lane defect is fixed at d6e23593.

## Artifact files

- `result.json`
- `static-analysis.json`
- `pass-fail-matrix.json`
- `primary-expression-comparison.json`
- `binary-verification.json`
- `candidate-static-excerpts.txt`
- `oracle-static-excerpts.txt`
- `relevant-diff-fleet58-to-candidate.txt`
- `commands.txt`
- `build-manifest-copy.json`
'''
(BASE / 'evidence.md').write_text(evidence)
print(json.dumps({'ok': True, 'defect_count': len(defects), 'base': str(BASE), 'generated_at': NOW}))
