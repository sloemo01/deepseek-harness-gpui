#!/usr/bin/env python3
"""Exact immutable-source validation for fleet60 right-sidebar-start-cards-residual."""
import subprocess, pathlib, json, hashlib, datetime, re, difflib, os

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-start-cards-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
CAND = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
F57 = '4265dcaee0524760e053106a80a1dab890e3831f'
F56 = '71192adb8480ad4c6102f808a241edc620829e61'
F55 = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'
F45 = '94dca89161d346718661593dcac0d0b06be36273'
PATH = 'rust/apps/dsh-gpui/src/main.rs'


def run(cmd, cwd=None):
    return subprocess.check_output(cmd, text=True, cwd=cwd)


def gitshow(commit, path):
    return subprocess.check_output(['git', '-C', REPO, 'show', f'{commit}:{path}'], text=True)


def lines_numbered(text, start, end):
    ls = text.splitlines()
    return ''.join(f'{i+1}: {ls[i]}\n' for i in range(start - 1, min(end, len(ls))))


def sha(s):
    return hashlib.sha256(s.encode()).hexdigest()


def line_of(text, needle, start=0):
    idx = text.find(needle, start)
    if idx < 0:
        return None
    return text[:idx].count('\n') + 1


def extract_region(text, kind):
    if kind == 'open_dock_page':
        a = text.index('    fn open_dock_page(')
        b = text.index('    fn open_files_page(', a)
    elif kind == 'open_browser_page':
        a = text.index('    fn open_browser_page(')
        b = text.index('    fn ensure_browser_view(', a)
    elif kind == 'guide_composition':
        card = text.index('.id("guide-entry-files-workspace")')
        a = text.rfind('            let mut guide = div()', 0, card)
        b = text.index('            body = body.child(guide);', card) + len('            body = body.child(guide);')
    elif kind == 'browser_card':
        a = text.index('                        .id("guide-entry-browser")')
        a = text.rfind('                guide = guide.child(', 0, a)
        b = text.index('            let mut more_card = div()', a)
    elif kind == 'post_more_tail':
        marker = '            guide = guide.child(div().flex_shrink().h(relative(0.10)));'
        a = text.index(marker)
        b = text.index('            body = body.child(guide);', a) + len('            body = body.child(guide);')
    elif kind == 'more_menu_empty_entries':
        marker = 'let menu_entries: [SidebarMenuEntry'
        a = text.rfind('\n', 0, text.index(marker)) + 1
        b = text.index('                more_card = more_card.child(gpui::deferred(', a)
    else:
        raise ValueError(kind)
    return text[a:b], text[:a].count('\n') + 1


src = gitshow(CAND, PATH)
guide_region, guide_start = extract_region(src, 'guide_composition')
browser_region, browser_start = extract_region(src, 'browser_card')
open_region, open_start = extract_region(src, 'open_dock_page')
open_browser_region, open_browser_start = extract_region(src, 'open_browser_page')

regions = {}
for kind in ['open_dock_page', 'open_browser_page', 'guide_composition', 'browser_card', 'post_more_tail', 'more_menu_empty_entries']:
    regions[kind] = {}
    for c in [CAND, F57, F56, F55, F45]:
        try:
            t = gitshow(c, PATH)
            region, start = extract_region(t, kind)
            regions[kind][c] = {'start_line': start, 'sha256': sha(region), 'bytes': len(region.encode())}
        except Exception as e:
            regions[kind][c] = {'error': str(e).splitlines()[0][:180]}
    for prior, label in [(F57, 'fleet57'), (F56, 'fleet56'), (F55, 'fleet55'), (F45, 'fleet45')]:
        regions[kind][f'candidate_equals_{label}'] = regions[kind].get(CAND, {}).get('sha256') == regions[kind].get(prior, {}).get('sha256')

ids = []
for m in re.finditer(r'\.id\("(guide-entry-files-workspace|terminal-guide-entry|guide-entry-more-tools|guide-entry-browser)"\)', src):
    ids.append({'id': m.group(1), 'line': src[:m.start()].count('\n') + 1})
expected_order = ['guide-entry-files-workspace', 'terminal-guide-entry', 'guide-entry-browser', 'guide-entry-more-tools']

# Mechanical geometry/content checks in exact candidate region.
geometry_checks = {
    'guide_column_gap_14': '.gap(px(14.0))' in guide_region,
    'guide_horizontal_padding_24': '.px(px(24.0))' in guide_region,
    'guide_vertical_padding_14': '.py(px(14.0))' in guide_region,
    'guide_overflow_y_scroll': '.overflow_y_scroll()' in guide_region,
    'hero_56': '.w(px(56.0))' in guide_region and '.h(px(56.0))' in guide_region and 'size(56.0)' in guide_region,
    'hero_margin_bottom_16': '.mb(px(16.0))' in guide_region,
    'card_width_380_count_at_least_4': guide_region.count('.w(px(380.0))') >= 4,
    'card_max_w_full_count_at_least_4': guide_region.count('.max_w_full()') >= 4,
    'card_min_h_56_count_at_least_4': guide_region.count('.min_h(px(56.0))') >= 4,
    'card_padding_14_20_count_at_least_4': guide_region.count('.px(px(20.0))') >= 4 and guide_region.count('.py(px(14.0))') >= 5,
    'card_gap_14_count_at_least_4': guide_region.count('.gap(px(14.0))') >= 5,  # includes column
    'card_border_half_count_at_least_4': guide_region.count('.border(px(0.5))') >= 4,
    'icon_box_26_count_at_least_3_plus_browser_img_26': guide_region.count('.w(px(26.0))') >= 3 and 'guide_artwork("guide-browser", 26.0)' in guide_region,
    'trailing_lift_10_percent': 'guide = guide.child(div().flex_shrink().h(relative(0.10)));' in src,
    'plain_centering_present': '.justify_center()' in guide_region,
    'safe_centering_present': 'safe_center' in guide_region or 'justify_content_safe' in guide_region,
    'browser_text_flex_1': re.search(r'\.child\(\s*div\(\)\s*\.flex\(\)\s*\.flex_col\(\)\s*\.flex_1\(\)\s*\.min_w_0\(\)', browser_region, re.S) is not None,
    'browser_has_shortcut_chip': 'render_shortcut_keys' in browser_region,
}
geometry_lines = {}
for needle in ['.gap(px(14.0))', '.px(px(24.0))', '.py(px(14.0))', '.overflow_y_scroll()', '.w(px(56.0))', '.mb(px(16.0))', '.w(px(380.0))', '.min_h(px(56.0))', '.px(px(20.0))', '.border(px(0.5))', '.w(px(26.0))']:
    geometry_lines[needle] = line_of(src, needle, src.find('let mut guide = div()'))

browser_loc = gitshow(CAND, 'rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs')
files_loc = gitshow(CAND, 'rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs')
term_loc = gitshow(CAND, 'rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs')
right_loc = gitshow(CAND, 'rust/crates/client/ui-sidebar-right/src/units/u161a/locales.rs')
files_plugin = gitshow(CAND, 'rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs')

oracle_head = subprocess.check_output(['git', '-C', ORACLE, 'rev-parse', 'HEAD'], text=True).strip()
facts = {
    'generated_at': datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ'),
    'candidate': CAND,
    'oracle_commit': oracle_head,
    'prior_fleet57_candidate': F57,
    'prior_fleet56_candidate': F56,
    'prior_fleet55_candidate': F55,
    'prior_fleet45_candidate': F45,
    'source_method': 'git show exact immutable commits; mutable gpui checkout was not used for candidate facts',
    'regions': regions,
    'fixed_card_ids_in_source_order': ids,
    'fixed_card_order_mechanical': [x['id'] for x in ids],
    'oracle_required_fixed_order': ['files workspace order 10', 'terminal new order 20', 'browser new order 30', 'then More tools after visible entries'],
    'browser_card_id_present': 'guide-entry-browser' in src,
    'browser_card_cfg_macos': '#[cfg(target_os = "macos")]' in src[max(0, src.find('.id("guide-entry-browser")') - 200):src.find('.id("guide-entry-browser")')],
    'browser_copy': {
        'title_call_line': line_of(src, 'browser_locales::copy(locale, "guide.title", &[])'),
        'description_call_line': line_of(src, '"guide.description"', src.find('.id("guide-entry-browser")')),
        'english_locale_lines': [line_of(browser_loc, '("guide.title", "Browser")'), line_of(browser_loc, '("guide.description", "Browse web pages")')],
        'english_copy_exact': '("guide.title", "Browser")' in browser_loc and '("guide.description", "Browse web pages")' in browser_loc,
    },
    'card_copy': {
        'files_english_exact': '("guide.title", "Workspace files")' in files_loc and "Browse files in this session's workspace" in files_loc,
        'terminal_english_exact': '("description", "Run commands in the Session workspace")' in term_loc and '("new", "New terminal")' in term_loc,
        'browser_english_exact': '("guide.title", "Browser")' in browser_loc and '("guide.description", "Browse web pages")' in browser_loc,
        'more_english_exact': '("tab.guide.more", "More tools")' in right_loc,
    },
    'hardcoded_files_shortcut': {
        'macos_vector_line': line_of(src, 'vec!["⌥", "⌘", "P"]'),
        'non_macos_vector_line': line_of(src, 'vec!["Ctrl", "Alt", "P"]'),
        'render_line': line_of(src, 'render_shortcut_keys(&files_shortcut_keys'),
        'uses_live_shortcut_catalog': 'useShortcuts' in src or 'workspace_files_shortcut_defaults()' in src,
    },
    'native_app_keybinding_lines': {
        'toggle_files_secondary_shift_f': line_of(src, 'KeyBinding::new("secondary-shift-f", ToggleFiles, None)'),
        'new_terminal_ctrl_backquote': line_of(src, 'KeyBinding::new("ctrl-`", NewTerminal, None)'),
        'new_terminal_secondary_t': line_of(src, 'KeyBinding::new("secondary-t", NewTerminal, None)'),
        'browser_keybinding_present': bool(re.search(r'KeyBinding::new\([^\n]*(Browser|open_browser)', src)),
    },
    'workspace_files_shortcut_defaults_lines': [line_of(files_plugin, 'pub fn workspace_files_shortcut_defaults'), line_of(files_plugin, 'code: "KeyP"')],
    'browser_shortcut': {
        'oracle_command_order30': True,
        'candidate_card_has_render_shortcut_keys': 'render_shortcut_keys' in browser_region,
        'candidate_has_browser_keybinding': bool(re.search(r'KeyBinding::new\([^\n]*(Browser|open_browser)', src)),
    },
    'guide_centering': {
        'plain_justify_center_line': line_of(src, '.justify_center()', src.find('let mut guide = div()')),
        'oracle_requires_safe_center': True,
    },
    'open_dock_page': {
        'function_line': line_of(src, 'fn open_dock_page('),
        'existing_return_line': line_of(src, 'return key;', src.find('fn open_dock_page(')),
        'guide_close_line': line_of(src, 'self.terminal_sidebar.close(&guide_key);', src.find('fn open_dock_page(')),
    },
    'open_browser_page': {
        'function_line': line_of(src, 'fn open_browser_page('),
        'guide_close_line': line_of(src, 'self.terminal_sidebar.close(&guide_key);', src.find('fn open_browser_page(')),
        'dedupes_existing': 'existing' in open_browser_region,
    },
    'more_menu': {
        'empty_entries_line': line_of(src, 'let menu_entries: [SidebarMenuEntry'),
        'entries_literal_empty': '[SidebarMenuEntry<\'_>; 0] = []' in src,
    },
    'geometry_checks': geometry_checks,
    'geometry_lines': geometry_lines,
}

# Exact candidate excerpts with dynamic line windows.
files_line = next((x['line'] for x in ids if x['id'] == 'guide-entry-files-workspace'), 1)
terminal_line = next((x['line'] for x in ids if x['id'] == 'terminal-guide-entry'), files_line)
browser_line = next((x['line'] for x in ids if x['id'] == 'guide-entry-browser'), terminal_line)
more_line = next((x['line'] for x in ids if x['id'] == 'guide-entry-more-tools'), browser_line)
menu_line = facts['more_menu']['empty_entries_line'] or more_line
keybind_line = facts['native_app_keybinding_lines']['toggle_files_secondary_shift_f'] or 1
open_line = facts['open_dock_page']['function_line'] or 1

(ART / 'static-analysis.json').write_text(json.dumps({'static_proof': facts}, indent=2, sort_keys=True))
(ART / 'candidate-numbered-excerpts.txt').write_text(
    '--- open_dock_page exact candidate ---\n' + lines_numbered(src, max(1, open_line - 2), open_line + 44)
    + '\n--- open_browser_page exact candidate ---\n' + lines_numbered(src, max(1, open_browser_start - 2), open_browser_start + 31)
    + '\n--- guide composition start/hero exact candidate ---\n' + lines_numbered(src, max(1, guide_start), guide_start + 72)
    + '\n--- files shortcut and Workspace files card exact candidate ---\n' + lines_numbered(src, max(1, files_line - 18), files_line + 66)
    + '\n--- New terminal card exact candidate ---\n' + lines_numbered(src, max(1, terminal_line - 8), terminal_line + 60)
    + '\n--- Browser card exact candidate ---\n' + lines_numbered(src, max(1, browser_line - 8), browser_line + 58)
    + '\n--- More tools card/menu exact candidate ---\n' + lines_numbered(src, max(1, more_line - 5), menu_line + 66)
    + '\n--- keybindings exact candidate ---\n' + lines_numbered(src, max(1, keybind_line - 12), keybind_line + 72)
)
(ART / 'candidate-browser-locale.txt').write_text(lines_numbered(browser_loc, 42, 54))
(ART / 'candidate-files-shortcut-defaults.txt').write_text(lines_numbered(files_plugin, 40, 84))
(ART / 'candidate-guide-copy-excerpts.txt').write_text(
    '--- files EN ---\n' + lines_numbered(files_loc, 89, 98)
    + '\n--- terminal EN ---\n' + lines_numbered(term_loc, 58, 66)
    + '\n--- browser EN ---\n' + lines_numbered(browser_loc, 45, 52)
    + '\n--- right sidebar EN ---\n' + lines_numbered(right_loc, 89, 96)
)
(ART / 'candidate-grep-proof.txt').write_text(
    'exact grep-style facts at candidate\n'
    + '\n'.join(f'{x["id"]}: line {x["line"]}' for x in ids)
    + f'\nhardcoded files mac shortcut line: {facts["hardcoded_files_shortcut"]["macos_vector_line"]}'
    + f'\nbrowser render_shortcut_keys in card: {geometry_checks["browser_has_shortcut_chip"]}'
    + f'\nbrowser text flex_1: {geometry_checks["browser_text_flex_1"]}'
    + f'\nempty more entries line: {facts["more_menu"]["empty_entries_line"]}\n'
)

# Oracle excerpts from immutable oracle HEAD tree.
def oread(p):
    return pathlib.Path(ORACLE, p).read_text()

oracle_parts = []
for p, ranges in {
    'packages/client/ui-sidebar-right/src/client/tab-registry.ts': [(405, 413)],
    'packages/client/ui-sidebar-files/src/client/definition.tsx': [(28, 39)],
    'packages/client/ui-sidebar-terminal/src/client/index.ts': [(70, 76)],
    'packages/client/ui-sidebar-terminal/src/client/locales.ts': [(34, 39)],
    'packages/client/ui-sidebar-right/src/client/locales.ts': [(88, 94)],
    'packages/client/ui-sidebar-browser/src/client/definition.tsx': [(18, 28)],
    'packages/client/ui-sidebar-browser/src/client/index.ts': [(46, 64)],
    'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx': [(62, 93), (128, 176)],
    'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css': [(4, 84), (89, 130)],
    'packages/client/ui-sidebar-files/src/client/index.ts': [(130, 140)],
    'packages/client/ui-sidebar-files/src/client/locales.ts': [(83, 87)],
    'packages/client/ui-sidebar-browser/src/client/locales.ts': [(35, 40)],
    'apps/web/tests/expected/shortcuts-panels/guide-close.expected.md': [(1, 10)],
}.items():
    t = oread(p)
    for a, b in ranges:
        oracle_parts.append(f'--- {p}:{a}-{b} ---\n' + lines_numbered(t, a, b))
(ART / 'oracle-numbered-excerpts.txt').write_text('\n'.join(oracle_parts))

terminal_oracle_parts = []
for p, ranges in {
    'packages/client/ui-sidebar-terminal/src/client/TerminalGuide.tsx': [(50, 83)],
    'packages/client/ui-sidebar-terminal/src/client/TerminalGuide.module.css': [(1, 12)],
    'packages/client/ui-sidebar-terminal/src/client/index.ts': [(55, 75)],
}.items():
    t = oread(p)
    for a, b in ranges:
        terminal_oracle_parts.append(f'--- {p}:{a}-{b} ---\n' + lines_numbered(t, a, b))
(ART / 'oracle-terminal-guide-excerpts.txt').write_text('\n'.join(terminal_oracle_parts))

try:
    a = extract_region(gitshow(F57, PATH), 'guide_composition')[0].splitlines(True)
    b = guide_region.splitlines(True)
    (ART / 'guide-fleet57-diff.txt').write_text(''.join(difflib.unified_diff(a, b, fromfile=F57, tofile=CAND, n=4)))
except Exception as e:
    (ART / 'guide-fleet57-diff.txt').write_text('diff failed: ' + str(e))

matrix_rows = [
    {'check': 'card_order_files_terminal_browser_more', 'oracle': 'Workspace files order 10, New terminal order 20, Browser order 30, then More tools', 'candidate': ids, 'status': 'pass' if [x['id'] for x in ids] == expected_order else 'fail'},
    {'check': 'browser_card_content_present', 'oracle': 'Browser title and description between terminal and More', 'candidate': facts['browser_copy'], 'status': 'pass' if facts['browser_card_id_present'] and facts['browser_copy']['english_copy_exact'] else 'fail'},
    {'check': 'browser_card_effective_shortcut_chip', 'oracle': 'browser.new effective shortcut displayed inline; desktop macOS default KeyT primary (⌘T)', 'candidate': facts['browser_shortcut'], 'status': 'pass' if geometry_checks['browser_has_shortcut_chip'] else 'fail'},
    {'check': 'browser_text_column_flex_geometry', 'oracle': 'entryText flex: 1; min-width 0', 'candidate': {'browser_text_flex_1': geometry_checks['browser_text_flex_1'], 'browser_card_start_line': browser_start}, 'status': 'pass' if geometry_checks['browser_text_flex_1'] else 'fail'},
    {'check': 'files_shortcut_live_catalog_desktop_macos_cmd_p', 'oracle': 'live shortcut catalog; desktop macOS KeyP primary (⌘P)', 'candidate': facts['hardcoded_files_shortcut'], 'status': 'fail' if facts['hardcoded_files_shortcut']['macos_vector_line'] else 'pass'},
    {'check': 'safe_centering_overflow', 'oracle': 'justify-content: safe center', 'candidate': facts['guide_centering'], 'status': 'fail' if geometry_checks['plain_centering_present'] and not geometry_checks['safe_centering_present'] else 'pass'},
    {'check': 'existing_page_closes_guide', 'oracle': 'open/reveal then guide closes unconditionally', 'candidate': facts['open_dock_page'], 'status': 'fail' if facts['open_dock_page']['existing_return_line'] and facts['open_dock_page']['existing_return_line'] < facts['open_dock_page']['guide_close_line'] else 'pass'},
]
matrix_rows += [{'check': 'geometry_' + k, 'oracle': True, 'candidate': v, 'status': 'pass' if v else 'fail'} for k, v in geometry_checks.items() if k not in ['plain_centering_present', 'safe_centering_present', 'browser_has_shortcut_chip', 'browser_text_flex_1']]
matrix = {'generated_at': facts['generated_at'], 'candidate': CAND, 'rows': matrix_rows}
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True))
print(json.dumps({'status': 'ok', 'cards': ids, 'browser': facts['browser_card_id_present'], 'generated': facts['generated_at'], 'fail_rows': [r['check'] for r in matrix_rows if r['status'] == 'fail']}))
