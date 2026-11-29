#!/usr/bin/env python3
"""Exact-commit static validation for fleet60 stats-pills TurnUsagePanel portion."""
import hashlib
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual')
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
CANDIDATE = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASELINE = '725e33f29b3c3e336fa9aade145c7de68d95701b'


def git(repo, *args):
    return subprocess.check_output(['git', '-C', repo, *args], text=True)

def show(repo, commit, path):
    return git(repo, 'show', f'{commit}:{path}')

def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()

def numbered(text, start=1, end=None):
    lines = text.splitlines()
    if end is None:
        end = len(lines)
    return ''.join(f'{i:5d}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))

def find_line(text, needle, start=0):
    for idx, line in enumerate(text.splitlines()[start:], start + 1):
        if needle in line:
            return idx
    return None

def all_lines(text, needle):
    return [i for i, line in enumerate(text.splitlines(), 1) if needle in line]

def extract_fn(text, name):
    lines = text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if re.search(rf'\bfn\s+{re.escape(name)}\b', line):
            start = i
            break
    if start is None:
        return None
    depth = 0
    seen = False
    for j in range(start, len(lines)):
        depth += lines[j].count('{')
        if '{' in lines[j]:
            seen = True
        depth -= lines[j].count('}')
        if seen and depth == 0:
            return '\n'.join(lines[start:j+1])
    return '\n'.join(lines[start:])

def extract_between(text, start_marker, end_marker):
    a = text.find(start_marker)
    if a < 0:
        return None
    b = text.find(end_marker, a)
    if b < 0:
        return text[a:]
    return text[a:b]

def write_excerpt(name, text):
    p = ART / 'usage-excerpts' / name
    p.parent.mkdir(exist_ok=True)
    p.write_text(text)

now = datetime.now(timezone.utc).isoformat()
oracle_head = git(ORACLE_REPO, 'rev-parse', 'HEAD').strip()

paths = {
    'usage': 'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
    'turn_tail': 'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs',
    'controls': 'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
    'format': 'rust/crates/client/ui-core/src/chat/format.rs',
    'view115a': 'rust/crates/client/ui-chat/src/units/u115a/view.rs',
    'main': 'rust/apps/dsh-gpui/src/main.rs',
}
cur = {k: show(RUST_REPO, CANDIDATE, p) for k, p in paths.items()}
base = {k: show(RUST_REPO, BASELINE, p) for k, p in paths.items()}
oracle = {
    'panel': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx'),
    'stat_dialog': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/src/client/chat/stat-dialog.ts'),
    'outside': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts'),
    'css': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/src/client/chat/stat-dialog.module.css'),
    'tail': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx'),
    'format': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/src/client/chat/token-format.ts'),
    'test': show(ORACLE_REPO, 'HEAD', 'packages/client/ui-chat/tests/turn-usage-panel.client.spec.tsx'),
}

file_continuity = {}
for k in paths:
    file_continuity[k] = {
        'path': paths[k],
        'candidate_sha256': sha(cur[k]),
        'baseline_sha256': sha(base[k]),
        'byte_identical_to_fleet58_candidate': cur[k] == base[k],
    }

fn_names = ['close_stats_popover_on_escape', 'escape_key_down', 'close_drawer_surface']
fn_continuity = {}
for name in fn_names:
    a = extract_fn(cur['main'], name)
    b = extract_fn(base['main'], name)
    fn_continuity[name] = {
        'candidate_sha256': sha(a or ''),
        'baseline_sha256': sha(b or ''),
        'byte_identical_to_fleet58_candidate': a == b,
        'mentions_usage_open_turns': 'usage_open_turns' in (a or ''),
    }

cur_toggle = extract_between(cur['main'], 'let usage_toggle = {', 'let branch_action = {')
base_toggle = extract_between(base['main'], 'let usage_toggle = {', 'let branch_action = {')
cur_root_mouse = extract_between(cur['main'], '.on_key_down(cx.listener(Self::escape_key_down))', '.on_scroll_wheel')
base_root_mouse = extract_between(base['main'], '.on_key_down(cx.listener(Self::escape_key_down))', '.on_scroll_wheel')

usage = cur['usage']
main = cur['main']
turn_tail = cur['turn_tail']
controls = cur['controls']

usage_open_lines = all_lines(main, 'usage_open_turns')
usage_mouse_lines = [i for i in usage_open_lines if any(
    lo <= i <= hi for lo, hi in [(20900, 20930)]
)]
# robustly classify mutation sites by nearby source text
clear_contexts = []
for line in all_lines(main, 'usage_open_turns.clear()'):
    lines = main.splitlines()
    context = '\n'.join(lines[max(0, line-5):min(len(lines), line+3)])
    clear_contexts.append({'line': line, 'context': context})

mechanical = {
    'written_at': now,
    'candidate_commit': CANDIDATE,
    'fleet58_baseline_commit': BASELINE,
    'oracle_commit': oracle_head,
    'file_continuity': file_continuity,
    'main_function_continuity': fn_continuity,
    'usage_toggle_block': {
        'candidate_sha256': sha(cur_toggle or ''),
        'baseline_sha256': sha(base_toggle or ''),
        'byte_identical_to_fleet58_candidate': cur_toggle == base_toggle,
        'uses_multi_member_btree_set_insert_remove': 'usage_open_turns.insert(turn)' in (cur_toggle or '') and 'usage_open_turns.remove(&turn)' in (cur_toggle or ''),
        'clears_siblings_before_insert': '.clear()' in (cur_toggle or ''),
        'capacity_eviction_present': 'MAX_RESIDENT_TURN_TAILS' in (cur_toggle or ''),
    },
    'root_mouse_key_block': {
        'candidate_sha256': sha(cur_root_mouse or ''),
        'baseline_sha256': sha(base_root_mouse or ''),
        'byte_identical_to_fleet58_candidate': cur_root_mouse == base_root_mouse,
        'mentions_usage_open_turns': 'usage_open_turns' in (cur_root_mouse or ''),
        'closes_language_menu_only': 'language_menu_open' in (cur_root_mouse or ''),
    },
    'candidate_lines': {
        'usage_detail_rows_start': find_line(usage, 'pub fn turn_usage_detail_rows'),
        'usage_dialog_start': find_line(usage, 'fn usage_dialog'),
        'render_turn_usage_panel_start': find_line(usage, 'pub fn render_turn_usage_panel'),
        'panel_absolute_bottom_left': find_line(usage, '.bottom(px(36.0))'),
        'usage_open_turns_type': find_line(main, 'usage_open_turns: BTreeSet<u32>'),
        'usage_toggle_insert': find_line(main, 'usage_open_turns.insert(turn)'),
        'usage_toggle_remove': find_line(main, 'usage_open_turns.remove(&turn)'),
        'usage_open_passed_to_view': find_line(main, 'usage_open: usage_open_turns.contains(&turn)'),
        'escape_key_down': find_line(main, 'fn escape_key_down'),
        'close_drawer_surface': find_line(main, 'fn close_drawer_surface'),
        'close_stats_popover_on_escape': find_line(main, 'fn close_stats_popover_on_escape'),
        'root_on_mouse_down': find_line(main, '.on_mouse_down(', find_line(main, '.on_key_down(cx.listener(Self::escape_key_down))') or 0),
        'detailed_usage': find_line(main, 'let detailed_usage = self'),
        'usage_open_lines': usage_open_lines,
        'usage_open_clear_contexts': clear_contexts,
    },
    'behavior_facts': {
        'oracle_outside_pointerdown': "document.addEventListener('pointerdown', closeOutside)" in oracle['outside'],
        'oracle_capture_click_sibling_close': "document.addEventListener('click', onClick, true)" in oracle['stat_dialog'],
        'oracle_escape_any_keydown': "e.key === 'Escape'" in oracle['stat_dialog'],
        'oracle_clamp_flip_scroll': all(x in oracle['css'] for x in ['max-height:', 'overflow-y: auto', 'position-try-fallbacks']),
        'candidate_usage_module_has_outside_handler': '.on_mouse_down_out' in usage or '.on_mouse_down(' in usage or '.capture_any_mouse_down' in usage,
        'candidate_escape_clears_usage': 'usage_open_turns' in (extract_fn(main, 'escape_key_down') or '') or 'usage_open_turns' in (extract_fn(main, 'close_drawer_surface') or ''),
        'candidate_stats_escape_clears_usage': 'usage_open_turns' in (extract_fn(main, 'close_stats_popover_on_escape') or ''),
        'candidate_root_mouse_clears_usage': 'usage_open_turns' in (cur_root_mouse or ''),
        'candidate_panel_has_viewport_clamp_or_scroll': any(x in usage for x in ['max_h(', 'overflow_y', 'position_try', 'clamp(', 'flip']),
        'candidate_trigger_click_only': '.on_click' in controls and '.on_mouse_down' not in extract_fn(controls, 'action_control'),
        'candidate_keyboard_nonheld_enter_space': '!event.is_held' in controls and '"enter" | "space"' in controls,
        'candidate_usage_after_closing_gate': 'let Some(closing) = &data.closing else' in turn_tail and 'if model.detailed_usage' in turn_tail and 'data.token_usage.as_ref()' in turn_tail,
    },
}

# Write compact exact-source excerpts.
write_excerpt('candidate-usage.rs.txt', numbered(usage, 1, min(260, len(usage.splitlines()))))
write_excerpt('candidate-turn-tail.rs.txt', numbered(turn_tail, 140, 190))
write_excerpt('candidate-controls.rs.txt', numbered(controls, 14, 36))
lines = main.splitlines()
def excerpt_ranges(ranges):
    out = []
    for a, b in ranges:
        out.append(f'--- lines {a}-{b} ---\n')
        out.append(''.join(f'{i:5d}\t{lines[i-1]}\n' for i in range(a, min(b, len(lines)) + 1)))
    return ''.join(out)
def centered(needle, before=4, after=12, start=0):
    line = find_line(main, needle, start)
    if line is None:
        return None
    return (max(1, line - before), min(len(lines), line + after))
ranges = [
    centered('usage_open_turns: BTreeSet<u32>', 3, 5),
    centered('fn close_stats_popover_on_escape', 0, 8),
    centered('fn escape_key_down', 0, 12),
    centered('fn close_drawer_surface', 0, 28),
    centered('let detailed_usage = self', 4, 12),
    centered('usage_open_turns.insert(turn)', 12, 18),
    centered('self.usage_open_turns.clear();', 8, 8, 20700),
    centered('.on_key_down(cx.listener(Self::escape_key_down))', 5, 32),
]
write_excerpt('candidate-main-usage-dismissal.rs.txt', excerpt_ranges([r for r in ranges if r]))
write_excerpt('oracle-TurnUsagePanel.tsx.txt', numbered(oracle['panel'], 31, 110))
write_excerpt('oracle-stat-dialog.ts.txt', numbered(oracle['stat_dialog'], 21, 55))
write_excerpt('oracle-useDismissOnOutsidePointer.ts.txt', numbered(oracle['outside'], 16, 34))
write_excerpt('oracle-stat-dialog.module.css.txt', numbered(oracle['css'], 1, 149))
write_excerpt('oracle-TurnTailNodeView.tsx.txt', numbered(oracle['tail'], 47, 79))
write_excerpt('oracle-turn-usage-panel-test.tsx.txt', numbered(oracle['test'], 15, 116))

(ART / 'usage-mechanical_compare.json').write_text(json.dumps(mechanical, indent=2, sort_keys=True) + '\n')
print(json.dumps({
    'ok': True,
    'oracle_commit': oracle_head,
    'unchanged_files': [k for k, v in file_continuity.items() if v['byte_identical_to_fleet58_candidate']],
    'changed_files': [k for k, v in file_continuity.items() if not v['byte_identical_to_fleet58_candidate']],
    'main_function_blocks_unchanged': {k: v['byte_identical_to_fleet58_candidate'] for k, v in fn_continuity.items()},
    'usage_toggle_unchanged': cur_toggle == base_toggle,
    'root_mouse_key_block_unchanged': cur_root_mouse == base_root_mouse,
    'behavior_facts': mechanical['behavior_facts'],
}, indent=2, sort_keys=True))
