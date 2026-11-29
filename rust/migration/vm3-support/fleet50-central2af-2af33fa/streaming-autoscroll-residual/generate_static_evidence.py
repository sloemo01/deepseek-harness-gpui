#!/usr/bin/env python3
"""Extract small exact-commit evidence snippets for lane streaming-autoscroll-residual."""
from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/streaming-autoscroll-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'
OLD = '94dca89161d346718661593dcac0d0b06be36273'
GPUI_LIST = Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/elements/list.rs')
commands: list[str] = []


def utc() -> str:
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')


def run(cmd: list[str], cwd: str | None = None) -> str:
    commands.append(' '.join(cmd) + (f'    # cwd={cwd}' if cwd else ''))
    p = subprocess.run(cmd, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return p.stdout


def git_show(path: str, commit: str = COMMIT) -> str:
    return subprocess.check_output(['git', '-C', RUST, 'show', f'{commit}:{path}'], text=True)


def numbered(text: str, start: int, end: int) -> str:
    lines = text.splitlines()
    return ''.join(f'{i:6}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))


def rust_excerpt(path: str, start: int, end: int, out: str, commit: str = COMMIT) -> None:
    text = git_show(path, commit)
    header = f'# {commit}:{path}:{start}-{end}\n'
    (ART / out).write_text(header + numbered(text, start, end))


def oracle_excerpt(path: str, start: int, end: int, out: str) -> None:
    text = (Path(ORACLE) / path).read_text()
    header = f'# oracle worktree HEAD {oracle_head()}:{path}:{start}-{end}\n'
    (ART / out).write_text(header + numbered(text, start, end))


def gpui_excerpt(ranges: list[tuple[int, int]], out: str) -> None:
    lines = GPUI_LIST.read_text().splitlines()
    body = [f'# local registry crate source {GPUI_LIST}\n']
    for start, end in ranges:
        body.append(f'\n## lines {start}-{end}\n')
        body.extend(f'{i:6}\t{lines[i-1]}\n' for i in range(start, end + 1))
    (ART / out).write_text(''.join(body) + '\n')


def oracle_head() -> str:
    return subprocess.check_output(['git', '-C', ORACLE, 'rev-parse', 'HEAD'], text=True).strip()


def file_at(commit: str, path: str) -> str:
    p = subprocess.run(['git', '-C', RUST, 'show', f'{commit}:{path}'], text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    return p.stdout if p.returncode == 0 else ''


def sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def main() -> None:
    ART.mkdir(parents=True, exist_ok=True)
    generated = utc()

    # Exact candidate snippets.
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 78, 100, 'rust-row-enum.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 264, 286, 'rust-push-blocks.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 542, 563, 'rust-browser-projection.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1618, 1639, 'rust-reasoning-adapter.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 1916, 1931, 'rust-render-assistant-row.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs', 222, 390, 'rust-markdown-block-renderer.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs', 392, 416, 'rust-markdown-adapter.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs', 392, 455, 'fleet45-markdown-adapter.txt', OLD)
    rust_excerpt('rust/crates/client/ui-primitives/src/units/u130c/markdown.rs', 1174, 1268, 'rust-primitive-settled-streaming.txt')
    rust_excerpt('rust/crates/ui-prelude/src/markdown.rs', 1, 42, 'rust-ui-prelude-settled-parse.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u116b/reasoning.rs', 58, 132, 'rust-reasoning-model.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u116b/reasoning.rs', 160, 215, 'rust-reasoning-render.txt')
    rust_excerpt('rust/crates/client/ui-chat/src/units/u116b/reasoning.rs', 160, 225, 'fleet45-reasoning-render.txt', OLD)
    rust_excerpt('rust/apps/dsh-gpui/src/main.rs', 109, 113, 'rust-main-transcript-import.txt')
    rust_excerpt('rust/apps/dsh-gpui/src/main.rs', 19553, 19562, 'rust-main-browser-rows.txt')
    rust_excerpt('rust/apps/dsh-gpui/src/main.rs', 19756, 19796, 'rust-main-reset-scrollhandler.txt')
    rust_excerpt('rust/apps/dsh-gpui/src/main.rs', 19972, 19986, 'rust-main-render-row-call.txt')
    rust_excerpt('rust/apps/dsh-gpui/src/main.rs', 20027, 20064, 'rust-main-back-bottom.txt')
    rust_excerpt('rust/apps/web/src/backend.rs', 2488, 2505, 'rust-backend-model-composition.txt')
    rust_excerpt('rust/crates/api/session-controller/src/units/u002/composer.rs', 2222, 2232, 'rust-backend-nvidia-adapter.txt')
    gpui_excerpt([(241, 255), (359, 389), (495, 550)], 'gpui-list-scroll.txt')

    # Oracle snippets.
    oracle_excerpt('packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx', 70, 155, 'oracle-assistant-markdown.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/ReasoningRow.tsx', 49, 90, 'oracle-reasoning-row.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/ReasoningContent.tsx', 9, 26, 'oracle-reasoning-content.txt')
    oracle_excerpt('packages/client/ui-primitives/src/markdown/MarkdownText.tsx', 189, 218, 'oracle-markdown-text-streaming.txt')
    oracle_excerpt('packages/client/ui-primitives/src/markdown/render.tsx', 430, 466, 'oracle-markdown-fences.txt')
    oracle_excerpt('packages/client/ui-primitives/src/markdown/render.tsx', 689, 731, 'oracle-markdown-images.txt')
    oracle_excerpt('packages/client/ui-primitives/src/markdown/render.tsx', 779, 835, 'oracle-markdown-footnotes.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-chat-scroll.ts', 75, 109, 'oracle-use-chat-scroll.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-chat-scroll.ts', 193, 197, 'oracle-return-to-bottom.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/ChatView.tsx', 306, 317, 'oracle-chatview-tail-control.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-chat-reading.ts', 1, 9, 'oracle-chat-reading-threshold.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-chat-reading.ts', 159, 197, 'oracle-chat-reading-scroll.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-chat-reading.ts', 272, 282, 'oracle-use-chat-reading-constructor.txt')
    oracle_excerpt('packages/client/ui-chat/src/client/chat/use-scroll-follow.ts', 62, 107, 'oracle-scroll-follow.txt')
    oracle_excerpt('apps/web/tests/chat-scroll-contract.e2e.ts', 1673, 1736, 'oracle-test-streaming-scroll-cycle.txt')
    oracle_excerpt('apps/web/tests/chat-scroll-contract.e2e.ts', 1928, 1999, 'oracle-test-fling-stream.txt')

    # Mechanical checks.
    cur = {
        'transcript': file_at(COMMIT, 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
        'markdown_view': file_at(COMMIT, 'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs'),
        'reasoning': file_at(COMMIT, 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs'),
        'main': file_at(COMMIT, 'rust/apps/dsh-gpui/src/main.rs'),
        'primitive': file_at(COMMIT, 'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs'),
    }
    old = {
        'transcript': file_at(OLD, 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
        'markdown_view': file_at(OLD, 'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs'),
        'reasoning': file_at(OLD, 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs'),
        'main': file_at(OLD, 'rust/apps/dsh-gpui/src/main.rs'),
        'primitive': file_at(OLD, 'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs'),
    }
    checks = {
        'generated_at': generated,
        'candidate_commit': COMMIT,
        'fleet45_commit': OLD,
        'oracle_head': oracle_head(),
        'file_sha256': {
            name: {'fleet45': sha(old[name]), 'candidate': sha(cur[name]), 'file_changed': old[name] != cur[name]}
            for name in cur
        },
        'behavior_snippets': {
            'reasoning_row_has_running_field': 'running:' in re.search(r'Reasoning \{(?P<body>.*?)\n    \}', cur['transcript'], re.S).group('body') if re.search(r'Reasoning \{(?P<body>.*?)\n    \}', cur['transcript'], re.S) else False,
            'browser_reasoning_projection_uses_row_status': bool(re.search(r'BrowserAssistantBlock::Reasoning[\s\S]{0,500}row\.status', cur['transcript'])),
            'flat_reasoning_adapter_hardcodes_running_false': 'reasoning_row_model(text, false, open, true)' in cur['transcript'],
            'assistant_row_render_discards_streaming': 'Row::Assistant { text, .. }' in cur['transcript'] and '.child(markdown_document(text, None, cx))' in cur['transcript'],
            'assistant_markdown_reparses_settled_source_each_render': 'parse(source)' in cur['markdown_view'] and 'StreamingMarkdownRenderer' not in cur['markdown_view'],
            'streaming_renderer_has_no_client_consumer': cur['primitive'].count('StreamingMarkdownRenderer') >= 2 and 'StreamingMarkdownRenderer' not in cur['markdown_view'] and 'StreamingMarkdownRenderer' not in cur['transcript'] and 'StreamingMarkdownRenderer' not in cur['main'],
            'row_count_change_calls_list_reset': 'self.transcript_list.reset(row_count);' in cur['main'],
            'release_visibility_requires_final_row_outside_visible_range': 'event.is_scrolled && event.visible_range.end < event.count' in cur['main'],
            'back_to_bottom_calls_scroll_to_reveal': 'scroll_to_reveal_item(row_count - 1)' in cur['main'],
            'ported_scroll_architecture_integrated_in_gpui_shell': any(token in cur['main'] for token in ['ChatReading', 'ScrollFollow', 'following_tail', 'follow_tail', 'returnToBottom', 'SCROLL_FOLLOW_THRESHOLD']),
            'reasoning_component_uses_text_shimmer': 'text_shimmer' in cur['reasoning'],
            'markdown_adapter_delegates_to_primitive': 'dsh_client_ui_primitives::units::u130c::markdown_document' in cur['markdown_view'],
        },
        'fleet45_comparison': {
            'reset_scrollhandler_operations_unchanged': all(token in old['main'] and token in cur['main'] for token in ['self.transcript_list.reset(row_count);', 'event.is_scrolled && event.visible_range.end < event.count', 'scroll_to_reveal_item(row_count - 1)']),
            'flat_reasoning_hardcode_unchanged': 'reasoning_row_model(text, false, open, true)' in old['transcript'] and 'reasoning_row_model(text, false, open, true)' in cur['transcript'],
            'assistant_streaming_discard_unchanged': 'Row::Assistant { text, .. }' in old['transcript'] and 'Row::Assistant { text, .. }' in cur['transcript'],
            'markdown_adapter_changed_since_fleet45': old['markdown_view'] != cur['markdown_view'],
            'reasoning_render_changed_since_fleet45': old['reasoning'] != cur['reasoning'],
        },
    }
    (ART / 'static-checks.json').write_text(json.dumps(checks, indent=2) + '\n')

    log = []
    log.append(f'generated_at={generated}\ncandidate={COMMIT}\nfleet45={OLD}\noracle={oracle_head()}\n')
    for title, cmd, cwd in [
        ('relevant diff names', ['git', 'diff', '--name-status', OLD, COMMIT, '--', 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs', 'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs', 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs', 'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs', 'rust/apps/dsh-gpui/src/main.rs', 'rust/crates/client/ui-chat/src/browser.rs', 'rust/apps/web/src/backend.rs'], RUST),
        ('StreamingMarkdownRenderer references in client/apps', ['git', 'grep', '-n', 'StreamingMarkdownRenderer', COMMIT, '--', 'rust/crates/client', 'rust/apps/dsh-gpui'], RUST),
        ('ported scroll architecture in gpui shell', ['git', 'grep', '-n', '-E', 'u115b|SCROLL_FOLLOW_THRESHOLD|ScrollFollow|ChatReading|follow_tail|following_tail|returnToBottom', COMMIT, '--', 'rust/apps/dsh-gpui/src/main.rs'], RUST),
        ('gpui crate lock selection', ['git', 'show', f'{COMMIT}:rust/Cargo.lock'], RUST),
    ]:
        log.append(f'\n## {title}\n$ {" ".join(cmd)}\n')
        out = run(cmd, cwd)
        if title == 'gpui crate lock selection':
            m = re.search(r'name = "gpui"\nversion = "([^"]+)"\nsource = "([^"]+)"\nchecksum = "([^"]+)"', out)
            out = (f'version={m.group(1)}\nsource={m.group(2)}\nchecksum={m.group(3)}\n' if m else 'gpui package not found\n')
        log.append(out if out else '(no output)\n')
    (ART / 'static-checks.log').write_text(''.join(log))
    (ART / 'commands.txt').write_text('\n'.join(commands) + '\n')

    provenance = f'''generated_at={generated}
candidate_commit={COMMIT}
fleet45_comparison_commit={OLD}
oracle_head={oracle_head()}
rust_repo={RUST}
oracle_repo={ORACLE}
inspection_method=git show exact candidate commit; oracle read-only worktree at HEAD; no branch switch/product edit
gpui_dependency_source={GPUI_LIST}
'''
    (ART / 'static-provenance.txt').write_text(provenance)

if __name__ == '__main__':
    main()
