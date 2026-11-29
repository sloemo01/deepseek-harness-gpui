#!/usr/bin/env python3
"""Extract exact-candidate Rust and TypeScript-oracle evidence for fleet46 tool rows."""
import hashlib, json, pathlib, subprocess
from datetime import datetime, timezone

C = '31fa71b4669701467269b310d760e99e69779a77'
OLD = '94dca89161d346718661593dcac0d0b06be36273'
R = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O = pathlib.Path('/Users/devin/repos/deepseek-harness')
A = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/tool-rows-residual')
OUT = A / 'static'
OUT.mkdir(parents=True, exist_ok=True)

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def git_text(path, commit=C):
    return subprocess.check_output(['git', '-C', str(R), 'show', f'{commit}:{path}'], text=True)

def oracle_text(path):
    return (O / path).read_text()

def numbered(text, a, b):
    lines = text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a, min(b, len(lines)) + 1))

def rust_range(path, a, b, commit=C):
    return numbered(git_text(path, commit), a, b)

def oracle_range(path, a, b):
    return numbered(oracle_text(path), a, b)

def grep(pattern, paths, commit=C):
    p = subprocess.run(['git', '-C', str(R), 'grep', '-n', pattern, commit, '--'] + paths, text=True, capture_output=True)
    return p.stdout

def sha_text(s):
    return hashlib.sha256(s.encode()).hexdigest()

snips = {
    'rust-central-merge-browser-only-note.txt':
        rust_range('rust/crates/client/ui-chat/src/browser_detail.rs', 1, 34) +
        '\n--- leptos browser-only usage ---\n' +
        rust_range('rust/crates/client/ui-chat/src/leptos.rs', 317, 382),
    'rust-nested-tool-rows.txt':
        rust_range('rust/crates/client/ui-chat/src/browser.rs', 328, 363) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/browser.rs', 1227, 1314) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 470, 496) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1552, 1602) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1754, 1794) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 155, 170) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 1146, 1155) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/row.rs', 610, 622),
    'oracle-nested-tool-rows.txt':
        oracle_range('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx', 70, 104) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css', 1, 12) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/models/tool-call-model.ts', 385, 408),
    'rust-generic-tool-row.txt':
        rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs', 1188, 1249) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs', 1259, 1437),
    'oracle-generic-tool-row.txt':
        oracle_range('packages/client/ui-primitives/src/DisclosureRow.tsx', 43, 118) + '\n' +
        oracle_range('packages/client/ui-primitives/src/DisclosureRow.module.css', 35, 115) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx', 309, 331) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx', 459, 477) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css', 148, 173),
    'rust-tool-assembly.txt':
        rust_range('rust/crates/client/ui-tool/src/units/u127a/assembly.rs', 135, 190) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 938, 963) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 1175, 1200) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs', 1280, 1296),
    'oracle-generic-card.txt':
        oracle_range('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx', 47, 86) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts', 85, 113) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts', 287, 299) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts', 343, 350),
    'rust-tool-icons.txt':
        rust_range('rust/crates/client/ui-tool/src/units/u127a/row.rs', 80, 105) + '\n' +
        rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs', 60, 78),
    'oracle-tool-icons.txt':
        oracle_range('packages/client/ui-tool/src/client/tool/models/tool-call-model.ts', 46, 75) + '\n' +
        oracle_range('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx', 17, 26),
    'rust-expansion-and-turn-control.txt':
        rust_range('rust/apps/dsh-gpui/src/main.rs', 1272, 1307) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 19815, 19890) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 20090, 20135) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 2036, 2113),
    'oracle-turn-control.txt':
        oracle_range('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx', 14, 60) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css', 1, 62) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/contract/turn-process.ts', 48, 58) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx', 55, 130) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/chat/use-disclosure.ts', 1, 35),
    'rust-process-group-production-gap.txt':
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 539, 543) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 768, 775) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 19815, 19890) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/view.rs', 974, 1035) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/view.rs', 1810, 1905),
    'oracle-process-group-rules.txt':
        oracle_range('packages/client/ui-chat/src/client/conversation-nodes/README.md', 110, 125) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/conversation-nodes/README.md', 153, 197) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/conversation-nodes/README.md', 201, 236) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts', 130, 170) + '\n' +
        oracle_range('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts', 120, 170),
    'rust-process-activity.txt':
        rust_range('rust/crates/client/ui-core/src/chat/process.rs', 97, 200) + '\n' +
        rust_range('rust/crates/client/ui-chat/src/units/u115a/view.rs', 974, 1035),
    'rust-trajectory-integration.txt':
        rust_range('rust/apps/dsh-gpui/Cargo.toml', 78, 86) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 296, 310) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 5108, 5128) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 5674, 5684) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 9728, 9744) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 19630, 19643) + '\n' +
        rust_range('rust/apps/dsh-gpui/src/main.rs', 19790, 19806) + '\n--- oracle ---\n' +
        oracle_range('packages/client/ui-trajectory/src/client/index.ts', 70, 115),
}
for name, text in snips.items():
    (OUT / name).write_text(text)

main = git_text('rust/apps/dsh-gpui/src/main.rs')
transcript = git_text('rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
render = git_text('rust/crates/client/ui-tool/src/units/u127a/render.rs')
assembly = git_text('rust/crates/client/ui-tool/src/units/u127a/assembly.rs')
cards = git_text('rust/crates/client/ui-tool/src/units/u127a/cards.rs')
browser_detail = git_text('rust/crates/client/ui-chat/src/browser_detail.rs')
exact_region = transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
render_tool = render[render.find('pub fn tool_row('):]

checks = {
    'extracted_at': utc(),
    'candidate_commit': C,
    'fleet45_candidate_commit': OLD,
    'oracle_head': subprocess.check_output(['git', '-C', str(O), 'rev-parse', 'HEAD'], text=True).strip(),
    'candidate_subject': subprocess.check_output(['git', '-C', str(R), 'log', '-1', '--format=%H %cI %s', C], text=True).strip(),
    'central_merge_browser_detail_explicitly_says_gpui_untouched': 'GPUI rendering is\n//! untouched' in browser_detail or 'GPUI rendering is untouched' in browser_detail,
    'trajectory_dependency_present': 'dsh-client-ui-trajectory' in git_text('rust/apps/dsh-gpui/Cargo.toml'),
    'trajectory_production_view_present': 'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
    'single_file_body_raw_suppressed': 'if single_file || auto_review.is_some()' in assembly,
    'terminal_failure_promoted': 'terminal_failed_state' in assembly and 'ToolRowState::Error' in assembly,
    'terminal_null_exit_flattened_to_success': '.flatten()' in cards and 'Some(parsed)' in cards,
    'nested_children_flattened_recursive': 'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
    'nested_geometry_only_padding': '.pl(px((depth as f32) * 16.0))' in transcript,
    'exact_tool_parent_none_count': exact_region.count('parent_call_id: None'),
    'exact_tool_subcalls_empty_count': exact_region.count('sub_calls: Vec::new()'),
    'generic_header_colors_whole_row': '.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
    'generic_collapsed_uses_business_icon': 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
    'generic_has_hover_disclosure_preview': 'chevron-down-outline' in render_tool or '.hover(' in render_tool,
    'tool_key_includes_seq': 'format!("tool:{seq}:{call_id}")' in main,
    'tool_seq_uses_result_or_call_time': 'call.result_seq.unwrap_or(call.time)' in transcript,
    'turn_error_disclosure_removed': 'let disclosure = if replacement_status { None } else { process };' in transcript,
    'production_manual_flat_rows': 'browser_rows_tail_within(' in main and 'merge_turn_tail_rows(base_rows, turn_tail_rows)' in main,
    'production_render_chat_invocation_count': main.count('render_chat('),
    'production_process_group_mentions': main.count('process_group'),
    'turn_toggle_only_insert_remove': 'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
    'files': sorted(snips),
}
(OUT / 'static-checks.json').write_text(json.dumps(checks, indent=2, sort_keys=True) + '\n')
(OUT / 'production-integration-grep.txt').write_text(
    '## main transcript/view integration grep\n' + grep(r'render_chat\|process_group\|ChatView\|browser_rows_tail_within\|merge_turn_tail_rows', ['rust/apps/dsh-gpui/src/main.rs']) +
    '\n## transcript settings grep in main\n' + grep(r'transcriptView\|collapseTiming\|foldedReplies', ['rust/apps/dsh-gpui/src/main.rs']) +
    '\n## process group implementation grep in ui-chat\n' + grep(r'process_group_row\|render_chat\|ToggleProcessGroup', ['rust/crates/client/ui-chat/src/units/u115a']) +
    '\n## browser_detail references\n' + grep('browser_detail', ['rust/crates/client/ui-chat/src', 'rust/apps/dsh-gpui/src/main.rs'])
)

relevant = [
    'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
    'rust/crates/client/ui-tool/src/units/u127a/render.rs',
    'rust/crates/client/ui-tool/src/units/u127a/assembly.rs',
    'rust/crates/client/ui-tool/src/units/u127a/cards.rs',
    'rust/crates/client/ui-tool/src/units/u127a/row.rs',
    'rust/crates/client/ui-chat/src/browser.rs',
]
hashes = {}
for p in relevant:
    old = git_text(p, OLD)
    new = git_text(p, C)
    hashes[p] = {'fleet45_sha256': sha_text(old), 'candidate_sha256': sha_text(new), 'byte_identical_to_fleet45': old == new}
main_diff = subprocess.run(['git', '-C', str(R), 'diff', '--unified=2', OLD, C, '--', 'rust/apps/dsh-gpui/src/main.rs'], text=True, capture_output=True).stdout
interesting = []
for line in main_diff.splitlines():
    if line.startswith(('+', '-')) and not line.startswith(('+++', '---')) and any(token in line for token in ['render_chat', 'process_group', 'browser_rows_tail_within', 'merge_turn_tail_rows', 'tool:{seq}', 'process_open_rows', 'completed_turn_rows', 'TurnStatus']):
        interesting.append(line)
(OUT / 'relevant-file-hash-comparison.json').write_text(json.dumps({'candidate': C, 'fleet45_candidate': OLD, 'files': hashes, 'main_relevant_diff_lines': interesting, 'main_relevant_diff_line_count': len(interesting)}, indent=2, sort_keys=True) + '\n')
meta = {k: checks[k] for k in ['extracted_at', 'candidate_commit', 'oracle_head', 'candidate_subject']}
meta['files'] = sorted(snips)
(OUT / 'extract-meta.json').write_text(json.dumps(meta, indent=2, sort_keys=True) + '\n')
print(json.dumps(checks, indent=2, sort_keys=True))
