#!/usr/bin/env python3
"""Exact-commit extraction and mechanical oracle comparison for fleet53 tool-rows-residual."""
import hashlib
import json
import os
import pathlib
import subprocess
from datetime import datetime, timezone

C = '6839679c8d6163bd9a392e397c242a1b385b661f'
PREV52 = 'c9ff5b7565c004d124b2c523119c712b01256938'
R = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O = pathlib.Path('/Users/devin/repos/deepseek-harness')
A = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/tool-rows-residual')
S = A / 'static'
L = A / 'logs'
S.mkdir(parents=True, exist_ok=True)
L.mkdir(parents=True, exist_ok=True)

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def git(args, check=True):
    p = subprocess.run(['git', '-C', str(R)] + args, text=True, capture_output=True)
    if check and p.returncode:
        raise RuntimeError(p.stderr)
    return p.stdout

def git_text(commit, path):
    return git(['show', f'{commit}:{path}'])

def lines_from_text(text, a, b):
    lines = text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a, min(b, len(lines)) + 1))

def rust_lines(path, a, b):
    return lines_from_text(git_text(C, path), a, b)

def oracle_lines(path, a, b):
    return lines_from_text((O / path).read_text(), a, b)

def write(name, text):
    (S / name).write_text(text)

# Exact candidate excerpts (line numbers are commit contents, not mutable checkout contents).
write('rust-main-completed-process-rows.txt', rust_lines('rust/apps/dsh-gpui/src/main.rs', 1355, 1414))
write('rust-main-production-transcript.txt', rust_lines('rust/apps/dsh-gpui/src/main.rs', 19767, 19806) + '\n' + rust_lines('rust/apps/dsh-gpui/src/main.rs', 20042, 20086))
write('rust-main-settings-only.txt', rust_lines('rust/apps/dsh-gpui/src/main.rs', 7717, 7738) + '\n' + rust_lines('rust/apps/dsh-gpui/src/main.rs', 7826, 7852))
write('rust-transcript-nested.txt', rust_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 440, 495))
write('rust-transcript-exact-tool.txt', rust_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1553, 1601))
write('rust-transcript-native-tool.txt', rust_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1728, 1795))
write('rust-transcript-turnstatus.txt', rust_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 2052, 2129))
write('rust-u127a-tool-row.txt', rust_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs', 1146, 1437))
write('rust-u127a-terminal.txt', rust_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 937, 964))
write('rust-u127a-assembly.txt', rust_lines('rust/crates/client/ui-tool/src/units/u127a/assembly.rs', 18, 115))
write('rust-view-process-composition-unwired.txt', rust_lines('rust/crates/client/ui-chat/src/units/u115a/view.rs', 974, 1125) + '\n' + rust_lines('rust/crates/client/ui-chat/src/units/u115a/view.rs', 1312, 1438) + '\n' + rust_lines('rust/crates/client/ui-chat/src/units/u115a/view.rs', 1803, 1890))
write('rust-u116b-process-group.txt', rust_lines('rust/crates/client/ui-chat/src/units/u116b/process_group.rs', 277, 345))
write('rust-u126a-turn-process.txt', rust_lines('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs', 160, 183) + '\n' + rust_lines('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs', 320, 390))

# Oracle excerpts at the oracle checkout HEAD recorded in static-checks.json.
write('oracle-tool-call-tree.txt', oracle_lines('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx', 62, 103) + '\n' + oracle_lines('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css', 1, 12) + '\n' + oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/tool.ts', 121, 163) + '\n' + oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/tool.ts', 202, 263))
write('oracle-ask-question-row.txt', oracle_lines('packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx', 214, 386))
write('oracle-disclosure-row.txt', oracle_lines('packages/client/ui-primitives/src/DisclosureRow.tsx', 43, 100) + '\n' + oracle_lines('packages/client/ui-primitives/src/DisclosureRow.module.css', 30, 102))
write('oracle-running-shimmer.txt', oracle_lines('packages/client/ui-primitives/src/DisclosureRow.tsx', 74, 120) + '\n' + oracle_lines('packages/client/ui-primitives/src/TextShimmer.tsx', 37, 62))
write('rust-running-shimmer.txt', rust_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs', 1238, 1360))
write('oracle-tool-row.txt', oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx', 214, 331) + '\n' + oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx', 459, 478) + '\n' + oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css', 165, 173))
write('oracle-generic-tool-card.txt', oracle_lines('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx', 47, 86))
write('oracle-turn-process.txt', oracle_lines('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx', 10, 60) + '\n' + oracle_lines('packages/client/ui-chat/src/client/contract/turn-process.ts', 48, 58) + '\n' + oracle_lines('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx', 55, 131) + '\n' + oracle_lines('packages/client/ui-chat/src/client/chat/use-disclosure.ts', 11, 35))
write('oracle-process-groups.txt', oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts', 120, 170) + '\n' + oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts', 130, 170))
write('oracle-terminal.txt', oracle_lines('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts', 88, 113))

# Hash lane-relevant exact files across fleet52 and candidate.
files = [
    'rust/apps/dsh-gpui/src/main.rs',
    'rust/apps/dsh-gpui/Cargo.toml',
    'rust/crates/client/ui-chat/src/browser.rs',
    'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
    'rust/crates/client/ui-chat/src/units/u115a/view.rs',
    'rust/crates/client/ui-chat/src/units/u116b/process_group.rs',
    'rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',
    'rust/crates/client/ui-tool/src/units/u127a/render.rs',
    'rust/crates/client/ui-tool/src/units/u127a/cards.rs',
    'rust/crates/client/ui-tool/src/units/u127a/assembly.rs',
    'rust/crates/client/ui-tool/src/units/u127a/row.rs',
    'rust/crates/client/ui-core/src/chat/process.rs',
]
hashes = {}
for f in files:
    row = {}
    for label, commit in [('fleet52', PREV52), ('candidate', C)]:
        try:
            data = subprocess.check_output(['git', '-C', str(R), 'show', f'{commit}:{f}'])
        except subprocess.CalledProcessError:
            row[label] = None
            continue
        row[label] = hashlib.sha256(data).hexdigest()
    row['same_fleet52_candidate'] = row['fleet52'] == row['candidate']
    hashes[f] = row
(S / 'lane-file-hash-comparison.json').write_text(json.dumps({
    'generated_at': utc(), 'commits': {'fleet52': PREV52, 'candidate': C}, 'files': hashes,
}, indent=2, sort_keys=True) + '\n')

main = git_text(C, 'rust/apps/dsh-gpui/src/main.rs')
transcript = git_text(C, 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
render = git_text(C, 'rust/crates/client/ui-tool/src/units/u127a/render.rs')
cards = git_text(C, 'rust/crates/client/ui-tool/src/units/u127a/cards.rs')
assembly = git_text(C, 'rust/crates/client/ui-tool/src/units/u127a/assembly.rs')
cargo = git_text(C, 'rust/apps/dsh-gpui/Cargo.toml')
view = git_text(C, 'rust/crates/client/ui-chat/src/units/u115a/view.rs')
tool_row = render[render.find('pub fn tool_row('):]
exact_section = transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
completed_section = main[main.find('fn completed_process_rows'):main.find('#[derive(Clone, Debug, serde::Deserialize)]\nstruct NativeCommandInputDescriptor')]
terminal_failed_section = cards[cards.find('pub fn terminal_failed'):cards.find('pub fn terminal_exit_label')]
checks = {
    'generated_at': utc(),
    'candidate_commit': C,
    'candidate_subject': git(['log', '-1', '--format=%H %cI %s', C]).strip(),
    'oracle_head': subprocess.check_output(['git', '-C', str(O), 'rev-parse', 'HEAD'], text=True).strip(),
    'oracle_dirty': bool(subprocess.check_output(['git', '-C', str(O), 'status', '--porcelain'], text=True).strip()),
    'lane_files_different_from_fleet52': sorted(f for f, v in hashes.items() if not v['same_fleet52_candidate']),
    'production_render_chat_count': main.count('render_chat('),
    'production_render_chat_node_count': main.count('render_chat_node'),
    'production_process_group_mentions': main.count('process_group'),
    'production_chat_projection_mentions': main.count('ChatProjection'),
    'transcript_view_mentions_in_main': main.count('transcriptView'),
    'collapse_timing_mentions_in_main': main.count('collapseTiming'),
    'folded_replies_mentions_in_main': main.count('foldedReplies'),
    'nested_children_flattened_recursive': 'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
    'nested_geometry_only_padding': '.pl(px((depth as f32) * 16.0))' in transcript,
    'exact_tool_parent_none_count': exact_section.count('parent_call_id: None'),
    'exact_tool_subcalls_empty_count': exact_section.count('sub_calls: Vec::new()'),
    'generic_header_colors_whole_row': '.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
    'generic_collapsed_uses_business_icon': 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
    'generic_has_chevron_down_outline_in_tool_row': 'chevron-down-outline' in tool_row,
    'generic_has_hover_in_tool_row': '.hover(' in tool_row or 'on_hover' in tool_row or 'group_hover' in tool_row,
    'tool_row_has_running_text_shimmer': 'text_shimmer(' in tool_row,
    'tool_row_title_plain_sharedstring': '.child(SharedString::from(model.title.clone()))' in render,
    'tool_row_summary_plain_sharedstring': '.child(SharedString::from(summary_text.clone()))' in render,
    'tool_key_includes_seq': 'format!("tool:{seq}:{call_id}")' in main,
    'tool_seq_uses_result_or_call_time': 'call.result_seq.unwrap_or(call.time)' in transcript,
    'turn_error_disclosure_removed': 'let disclosure = if replacement_status { None } else { process };' in transcript,
    'turn_toggle_only_insert_remove': 'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
    'turn_control_has_no_has_content_gate_in_production': 'has_content' not in completed_section and 'hasContent' not in main,
    'completed_process_groups_bash_only': 'matches!(&row, Row::Tool { name, .. } if name == "bash")' in completed_section,
    'completed_process_ignores_step_grouping_settings': 'step_grouping' not in main.lower() and 'StepGrouping' not in main,
    'terminal_null_exit_flattened_to_success': '.flatten()' in terminal_failed_section and '.is_some_and(|exit_code| exit_code != 0)' in cards,
    'assembly_single_file_body_suppression_absent': 'single_file' not in assembly,
    'assembly_auto_review_fallback_absent': 'auto_review' not in assembly and 'localize_auto_review_denial' not in assembly,
    'assembly_terminal_failure_promotion_absent': 'terminal_failed' not in assembly and 'ToolRowState::Error' not in assembly,
    'assembly_ask_question_absent': 'ask_question_row_model' not in assembly and 'ask_question: None' in assembly,
    'terminal_failure_promoted': 'terminal_failed' in assembly and 'ToolRowState::Error' in assembly,
    'single_file_body_raw_suppressed': 'single_file' in assembly,
    'trajectory_dependency_present': 'dsh-client-ui-trajectory' in cargo,
    'trajectory_production_view_present': 'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
    'unused_process_composition_exists_in_view': 'pub fn render_chat(' in view and 'RenderEntry::Group' in view and 'process_group_row' in view,
}
(S / 'static-checks.json').write_text(json.dumps(checks, indent=2, sort_keys=True) + '\n')

# Exact grep evidence.
grepout = []
for pat in ['render_chat', 'render_chat_node', 'process_group', 'ChatProjection', 'transcriptView', 'collapseTiming', 'foldedReplies', 'format!("tool:', 'StepGrouping']:
    p = subprocess.run(['git', '-C', str(R), 'grep', '-n', pat, C, '--', 'rust/apps/dsh-gpui/src/main.rs'], text=True, capture_output=True)
    grepout.append(f'## git grep -n {pat!r} {C} -- rust/apps/dsh-gpui/src/main.rs\n' + p.stdout + p.stderr)
(S / 'production-integration-grep.txt').write_text('\n'.join(grepout))

for args, name in [
    (['diff', '--name-only', PREV52, C, '--', 'rust/apps/dsh-gpui/src/main.rs', 'rust/apps/dsh-gpui/Cargo.toml', 'rust/crates/client/ui-chat', 'rust/crates/client/ui-tool', 'rust/crates/client/ui-core/src/chat/process.rs'], 'fleet52-to-candidate-lane-diff.txt'),
    (['diff', '--stat', PREV52, C], 'fleet52-to-candidate-full-diff-stat.txt'),
    (['diff', '--name-only', PREV52, C], 'fleet52-to-candidate-full-diff-names.txt'),
    (['diff', PREV52, C, '--', 'rust/crates/client/ui-tool/src/units/u127a/assembly.rs'], 'fleet52-to-candidate-assembly.diff'),
]:
    (S / name).write_text(git(args))

# Binary freshness verification; never copies the binary.
manifest_path = pathlib.Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json')
binary_ver = {'verified_at': utc(), 'manifest': str(manifest_path)}
if manifest_path.exists():
    m = json.loads(manifest_path.read_text())
    rec = m.get('files', {}).get('dsh-gpui', {})
    bp = pathlib.Path('/tmp/dshcentralrel-target/release/dsh-gpui')
    binary_ver.update({'manifest_candidate_commit': m.get('candidate_commit'), 'manifest_built_at': m.get('built_at'), 'build_exit': m.get('build_exit')})
    if bp.exists():
        h = hashlib.sha256()
        with bp.open('rb') as fh:
            for chunk in iter(lambda: fh.read(1024 * 1024), b''):
                h.update(chunk)
        st = bp.stat()
        binary_ver.update({
            'binary': str(bp), 'sha256': h.hexdigest(), 'manifest_sha256': rec.get('sha256'),
            'sha256_matches': h.hexdigest() == rec.get('sha256'), 'size_bytes': st.st_size,
            'manifest_size': rec.get('size'), 'size_matches': st.st_size == rec.get('size'),
            'binary_mtime_epoch': st.st_mtime, 'manifest_mtime': rec.get('mtime'),
            'candidate_matches': m.get('candidate_commit') == C,
        })
    else:
        binary_ver['error'] = 'dsh-gpui missing'
else:
    binary_ver['error'] = 'manifest missing'
(L / 'binary-verification.json').write_text(json.dumps(binary_ver, indent=2, sort_keys=True) + '\n')

lock = pathlib.Path('/tmp/dsh53-runtime-lock')
lock_info = {'checked_at': utc(), 'path': str(lock), 'present': lock.exists()}
if lock.exists():
    lock_info['entries'] = sorted(p.name for p in lock.iterdir())
    owner = lock / 'owner'
    if owner.exists():
        lock_info['owner'] = owner.read_text(errors='replace')
(L / 'runtime-lock-initial.json').write_text(json.dumps(lock_info, indent=2, sort_keys=True) + '\n')

commands = '''# Principal exact commands (run from artifact script unless noted)
git -C /Users/devin/repos/deepseek-harness-gpui show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> 6839679c8d6163bd9a392e397c242a1b385b661f -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff c9ff5b7565c004d124b2c523119c712b01256938 6839679c8d6163bd9a392e397c242a1b385b661f -- <lane paths>
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
shasum -a 256 /tmp/dshcentralrel-target/release/dsh-gpui /tmp/dshcentralrel-target/release/dsh
stat -f '%N %z %m %Sm' /tmp/dshcentralrel-target/release/dsh-gpui /tmp/dshcentralrel-target/release/dsh
python3 extract_validate.py
'''
(A / 'commands.txt').write_text(commands)
print(json.dumps({'checks': checks, 'binary': binary_ver, 'lock': lock_info}, indent=2, sort_keys=True))
