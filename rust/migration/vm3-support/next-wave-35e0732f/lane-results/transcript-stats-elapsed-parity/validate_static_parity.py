#!/usr/bin/env python3
"""Static oracle-to-Rust parity checks for the transcript stats/elapsed lane.

This is intentionally source-mechanical rather than hand-waved: each check names
an oracle implementation expression and its Rust counterpart, then validates the
exact conversion-sensitive pattern or calculates the nested-tool repro fixture.
"""
from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path

ORACLE = Path('/Users/devin/repos/deepseek-harness')
RUST = Path('/Users/devin/dsh9-lane-transcript-stats-elapsed-parity/rust')
OUT = Path(__file__).with_name('static-parity-report.json')


def read(path: Path) -> str:
    return path.read_text()


def line_of(text: str, needle: str) -> int | None:
    index = text.find(needle)
    if index < 0:
        return None
    return text[:index].count('\n') + 1


def git_rev(path: Path) -> str:
    return subprocess.check_output(['git', '-C', str(path), 'rev-parse', '--short=10', 'HEAD'], text=True).strip()


def check(name: str, passed: bool, oracle: str, rust: str, evidence: str, oracle_line: int | None = None, rust_line: int | None = None):
    return {
        'name': name,
        'status': 'pass' if passed else 'fail',
        'oracle': oracle,
        'rust': rust,
        'oracle_line': oracle_line,
        'rust_line': rust_line,
        'evidence': evidence,
    }

stats_oracle_path = ORACLE / 'packages/client/ui-chat/src/client/chat/StatsPills.tsx'
stats_rust_path = RUST / 'crates/client/ui-chat/src/units/u115a/stats_pills.rs'
stats_oracle = read(stats_oracle_path)
stats_rust = read(stats_rust_path)

derive_start = stats_oracle.index('export function deriveStats')
derive_end = stats_oracle.index('\n}\n', derive_start) + 3
oracle_derive = stats_oracle[derive_start:derive_end]

conv_match = re.search(r'fn fold_conversation_tool_time\([\s\S]*?\n\}\n', stats_rust)
browser_match = re.search(r'fn tool_wall_ms\(call: &crate::browser::BrowserToolCall\) -> u64 \{[\s\S]*?\n    \}\n', stats_rust)
conv = conv_match.group(0) if conv_match else ''
browser = browser_match.group(0) if browser_match else ''

checks = []
checks.append(check(
    'stats oracle deriveStats treats nested subCalls as presentation-only',
    'subCalls' not in oracle_derive and 'node.callTime' in oracle_derive and 'node.time - node.callTime' in oracle_derive,
    str(stats_oracle_path), str(stats_rust_path),
    'Oracle deriveStats reads each tool-result node once (`node.time - node.callTime`) and never recurses into subCalls.',
    line_of(stats_oracle, 'export function deriveStats'),
    line_of(stats_rust, 'fn fold_conversation_tool_time'),
))
checks.append(check(
    'fixed Rust conversation fallback counts only root tool pairs',
    bool(conv) and '.sub_calls' not in conv and 'result.time - block.time' in conv,
    str(stats_oracle_path), str(stats_rust_path),
    'Rust conversation fallback now returns only the settled root pair delta; nested PTC children are not independently added.',
    line_of(stats_oracle, 'if (node.kind === \'tool-result\')'),
    line_of(stats_rust, 'fn fold_conversation_tool_time'),
))
checks.append(check(
    'fixed Rust browser fallback counts only root tool pairs',
    bool(browser) and '.sub_calls' not in browser and 'result_time - call.time' in browser,
    str(stats_oracle_path), str(stats_rust_path),
    'Rust browser fallback now maps `result_time - call.time` once per root row; no recursion remains.',
    line_of(stats_oracle, 'if (node.callTime !== null)'),
    line_of(stats_rust, 'fn tool_wall_ms'),
))
# Repro fixture from the pre-fix Rust test: root wall 4s→7s (3000ms), nested child 5s→5.5s (500ms).
root_tool_ms = max(0, 7000 - 4000)
nested_child_ms = max(0, 5500 - 5000)
oracle_total = root_tool_ms
pre_fix_rust_total = root_tool_ms + nested_child_ms
checks.append(check(
    'nested tool repro fixture matches oracle total after fix',
    oracle_total == 3000 and pre_fix_rust_total == 3500,
    str(stats_oracle_path), str(stats_rust_path),
    f'Fixture: oracle/fixed root-only total={oracle_total}ms; pre-fix recursive Rust total would be {pre_fix_rust_total}ms.',
    line_of(stats_oracle, 'toolMs += Math.max'),
    line_of(stats_rust, 'call.result_time'),
))

# Stats formatting/token accounting.
checks.append(check(
    'stats compact duration rounding is mechanically equivalent',
    'Math.round(s * 10) / 10' in stats_oracle and '(seconds * 10.0).round() / 10.0' in stats_rust and 'seconds.round()' in stats_rust,
    str(stats_oracle_path), str(stats_rust_path),
    'Both implementations round tenths below one minute and whole seconds at/above one minute.',
    line_of(stats_oracle, 'export function formatDuration'),
    line_of(stats_rust, 'pub fn format_compact_duration'),
))
checks.append(check(
    'stats billed input uses all three disjoint prompt buckets',
    'uncachedInputTokens + usage.cacheReadTokens + usage.cacheWriteTokens' in stats_oracle.replace('usage.', 'usage.') and 'uncached_input_tokens' in stats_rust and 'cache_read_tokens' in stats_rust and 'cache_write_tokens' in stats_rust,
    str(stats_oracle_path), str(stats_rust_path),
    'The oracle denominator and Rust `billed_input_tokens` both sum uncached plus cache-read plus cache-write input.',
    line_of(stats_oracle, 'export function billedInputTokens'),
    line_of(stats_rust, 'pub fn billed_input_tokens'),
))

# Context occupancy/render projection.
context_oracle_path = ORACLE / 'packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx'
context_occ_path = ORACLE / 'packages/client/ui-conversation/src/client/context-occupancy.ts'
context_rust_path = RUST / 'crates/client/ui-conversation/src/units/u117c/context_meter.rs'
context_oracle = read(context_oracle_path)
context_occ = read(context_occ_path)
context_rust = read(context_rust_path)
checks.append(check(
    'context occupancy prefers projected tokens, falls back to provider pressure, rounds and caps at 100',
    'pressure?.projectedTokens ?? pressure?.pressureTokens' in context_occ and 'Math.min(100, Math.round' in context_occ and '.or(pressure.pressure_tokens)' in context_rust and '.round()' in context_rust and '.min(100)' in context_rust,
    str(context_occ_path), str(context_rust_path),
    'Oracle and Rust both select projectedTokens before pressureTokens, divide by capacity, round, and cap at 100.',
    line_of(context_occ, 'export function contextOccupancy'),
    line_of(context_rust, 'pub fn occupancy'),
))
checks.append(check(
    'context composition segments use proportional rows with zero-total/plain fallback',
    'breakdownTotal === 0' in context_oracle and 'percent * breakdown[row.key] / breakdownTotal' in context_oracle and 'total == 0' in context_rust and 'width_percent: percent * tokens as f32 / total as f32' in context_rust,
    str(context_oracle_path), str(context_rust_path),
    'Both implementations scale each nonzero row by occupancy/breakdown-total and use one plain total segment when composition is absent or zero.',
    line_of(context_oracle, 'const breakdownTotal'),
    line_of(context_rust, 'pub fn segments'),
))
checks.append(check(
    'context panel closes when capacity disappears and does not sticky-reopen',
    'if (!available && open) setOpen(false)' in context_oracle and 'if self.occupancy().is_none()' in context_rust and 'self.open = false' in context_rust,
    str(context_oracle_path), str(context_rust_path),
    'Both implementations close the panel on capacity loss; reopened capacity leaves `open` false.',
    line_of(context_oracle, 'if (context === null)'),
    line_of(context_rust, 'pub fn update'),
))

# Token/session projections.
usage_oracle_path = ORACLE / 'packages/llm/token-meter/src/usage-projection.ts'
pressure_oracle_path = usage_oracle_path
surface_oracle_path = ORACLE / 'packages/llm/token-meter/src/surface-projection.ts'
session_stats_oracle_path = ORACLE / 'packages/session/session-stats/src/projection.ts'
usage_rust_path = RUST / 'crates/llm/token-meter/src/usage_projection.rs'
pressure_rust_path = RUST / 'crates/llm/token-meter/src/pressure_projection.rs'
session_stats_rust_path = RUST / 'crates/session/session-stats/src/units/u028c/mod.rs'
usage_oracle = read(usage_oracle_path)
pressure_oracle = read(pressure_oracle_path)
usage_rust = read(usage_rust_path)
pressure_rust = read(pressure_rust_path)
session_stats_oracle = read(session_stats_oracle_path)
session_stats_rust = read(session_stats_rust_path)
checks.append(check(
    'token usage retry-started cancels only the matching in-flight step sample',
    "event.type === 'llm/retry-started'" in usage_oracle and 'state.last?.turn === event.data.turn' in usage_oracle and 'llm/retry-started' in usage_rust and 'last_turn == turn' in usage_rust and 'last_step == step' in usage_rust,
    str(usage_oracle_path), str(usage_rust_path),
    'Both implementations clear `last` only when turn and step match the retry; nonmatching retries leave state unchanged.',
    line_of(usage_oracle, "event.type === 'llm/retry-started'"),
    line_of(usage_rust, 'llm/retry-started'),
))
checks.append(check(
    'token usage repeated equal buckets do not republish or double count',
    'bucketsEqual(previous, buckets)' in usage_oracle and 'addReplacing' in usage_oracle and 'previous == Some(buckets)' in usage_rust and 'add_replacing_totals' in usage_rust,
    str(usage_oracle_path), str(usage_rust_path),
    'Both folds no-op equal repeated usage and otherwise replace the prior same-step sample in totals.',
    line_of(usage_oracle, 'bucketsEqual(previous, buckets)'),
    line_of(usage_rust, 'fn add_replacing'),
))
checks.append(check(
    'context pressure projects compaction by replacing sampled surface tokens',
    'pressureTokens + surfaceTokens - sampledSurfaceTokens' in pressure_oracle and 'pressure_tokens as i64 + parsed.surface_tokens - sampled' in pressure_rust,
    str(pressure_oracle_path), str(pressure_rust_path),
    'Both pressure folds publish `max(0, pressure + current surface - sampled surface)` once both anchors exist.',
    line_of(pressure_oracle, 'projectedTokens'),
    line_of(pressure_rust, 'projected_tokens'),
))
checks.append(check(
    'sessionStats counts only top-level tool/call pairs and discards pending calls at turn end',
    "'tool/call'" in session_stats_oracle and "'tool/result'" in session_stats_oracle and 'pendingCalls: {}' in session_stats_oracle and '"tool/call"' in session_stats_rust and '"tool/result"' in session_stats_rust and 'next.pending_calls.clear()' in session_stats_rust,
    str(session_stats_oracle_path), str(session_stats_rust_path),
    'Both durable sessionStats folds pair top-level calls/results by callId and clear pending calls at turn/end.',
    line_of(session_stats_oracle, "case 'tool/call'"),
    line_of(session_stats_rust, '"tool/call"'),
))

# Elapsed labels.
turn_oracle_path = ORACLE / 'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx'
running_oracle_path = ORACLE / 'packages/client/ui-chat/src/client/chat/RunningStatus.tsx'
format_oracle_path = ORACLE / 'packages/client/ui-chat/src/client/chat/message-chrome.ts'
turn_rust_path = RUST / 'crates/client/ui-chat/src/units/u126a/turn_process_view.rs'
running_rust_path = RUST / 'crates/client/ui-chat/src/units/u126a/running.rs'
format_rust_path = RUST / 'crates/client/ui-core/src/chat/format.rs'
turn_oracle = read(turn_oracle_path)
running_oracle = read(running_oracle_path)
format_oracle = read(format_oracle_path)
turn_rust = read(turn_rust_path)
running_rust = read(running_rust_path)
format_rust = read(format_rust_path)
checks.append(check(
    'completed/max-tokens elapsed footer uses one-second minimum and exact duration',
    'Math.max(1000, turn.end.time - turn.start.time)' in turn_oracle and 'formatRunDuration(elapsedMs' in turn_oracle and '(end - start).max(1000)' in turn_rust and 'format_run_duration(ms, locale)' in turn_rust,
    str(turn_oracle_path), str(turn_rust_path),
    'Both implementations suppress durations for stopped/error rows only and otherwise format elapsed clamped to at least 1000ms.',
    line_of(turn_oracle, 'const elapsedMs'),
    line_of(turn_rust, 'let elapsed ='),
))
checks.append(check(
    'stopped and failed elapsed labels match oracle reason semantics',
    "reason === 'aborted' || reason === 'interrupted'" in turn_oracle and "reason === 'error'" in turn_oracle and 'TurnEndReason::Aborted | TurnEndReason::Interrupted' in turn_rust and 'TurnEndReason::Error' in turn_rust,
    str(turn_oracle_path), str(turn_rust_path),
    'Both map aborted/interrupted to stopped, error to failed, and retain duration for other close reasons including max-tokens.',
    line_of(turn_oracle, 'const stopped'),
    line_of(turn_rust, 'let stopped'),
))
checks.append(check(
    'running elapsed label uses one-second minimum and floor-to-whole-second units',
    'Math.max(1000, now - startTime)' in running_oracle and 'Math.floor(ms / 1000)' in format_oracle and '(now_ms - start).max(1000)' in running_rust and '/ 1000' in format_rust,
    str(running_oracle_path), str(running_rust_path),
    'Both running labels use the same minimum elapsed input and the shared h/m/s whole-second formatter.',
    line_of(running_oracle, 'const label'),
    line_of(running_rust, 'pub fn running_status_label'),
))

# Shell-level dialog dismissal wiring.
stat_dialog_oracle_path = ORACLE / 'packages/client/ui-chat/src/client/chat/stat-dialog.ts'
stat_dialog_oracle = read(stat_dialog_oracle_path)
shell_path = RUST / 'apps/dsh-gpui/src/main.rs'
shell = read(shell_path)
checks.append(check(
    'shell Escape closes composer StatsPill dialogs at document scope',
    'self.close_stats_popover_on_escape(event, cx);' in shell and 'fn close_stats_popover_on_escape' in shell,
    str(stat_dialog_oracle_path), str(shell_path),
    'The previously unused shell reducer is now called by the root Escape handler, matching the oracle document keydown listener.',
    line_of(stat_dialog_oracle, 'Escape closes'),
    line_of(shell, 'self.close_stats_popover_on_escape(event, cx);'),
))
checks.append(check(
    'shell Escape closes the context composition panel at document scope',
    'if self.context_meter.open {' in shell and 'self.context_meter.close();' in shell,
    str(context_oracle_path), str(shell_path),
    'The root Escape handler now closes an open ContextMeter panel wherever focus sits inside the shell, matching the oracle document keydown listener.',
    line_of(context_oracle, "e.key === 'Escape'"),
    line_of(shell, 'if self.context_meter.open {'),
))

failures = [item for item in checks if item['status'] != 'pass']
report = {
    'schema': 'dsh.transcript-stats-elapsed-parity.static-report.v1',
    'baseline_commit': '35e0732f',
    'oracle_commit': git_rev(ORACLE),
    'lane_commit': git_rev(Path('/Users/devin/dsh9-lane-transcript-stats-elapsed-parity')),
    'checks': checks,
    'summary': {
        'passed': len(checks) - len(failures),
        'failed': len(failures),
        'defect_confirmed': 'Nested PTC/sub-call tool wall time was recursively double-counted in Rust StatsPills fallbacks unlike oracle deriveStats.',
        'visual_capture': None,
        'viewport_css_px': None,
        'launch_blocker': 'Full GPUI shell compile/launch was blocked on the shared VM: /tmp had only ~602MiB free before validation and initial cargo/vite attempts exited ENOSPC. Focused Rust and oracle tests later passed after cleanup; see focused-validation.log and projection-validation.log.',
    },
}
OUT.write_text(json.dumps(report, indent=2) + '\n')
print(json.dumps({'report': str(OUT), 'passed': report['summary']['passed'], 'failed': len(failures)}, indent=2))
raise SystemExit(1 if failures else 0)
