from pathlib import Path
import json

root = Path('/Users/devin/dsh16-lane-elapsed-clock-forward-rebase')
oracle = Path('/Users/devin/repos/deepseek-harness')
rust = (root / 'rust/apps/dsh-gpui/src/main.rs').read_text()
running = (oracle / 'packages/client/ui-chat/src/client/chat/RunningStatus.tsx').read_text()
flow = (oracle / 'packages/client/ui-chat/src/client/chat/ChatFlow.tsx').read_text()
chrome = (oracle / 'packages/client/ui-chat/src/client/chat/message-chrome.ts').read_text()
tests = (oracle / 'packages/client/ui-chat/tests/chat-view.client.spec.tsx').read_text()

checks = {
    'oracle_running_state_uses_committed_now': 'useState(Date.now)' in running,
    'oracle_running_pause_before_reset': running.index('if (startTime === undefined || paused || holding) return') < running.index('setNow(Date.now())'),
    'oracle_connection_pause_mapping': "state === 'disconnected' || state === 'connecting'" in flow,
    'oracle_completed_duration_event_end_minus_start': 'turn.end.time - turn.start.time' in (oracle / 'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx').read_text(),
    'oracle_duration_interval_and_floor': 'LIVE_RUN_CLOCK_INTERVAL_MS = 1000' in chrome and 'Math.floor(ms / 1000)' in chrome,
    'oracle_behavioral_freeze_catchup_test': 'the running clock freezes while the connection is recovering' in tests and "h.setConnection('connected')" in tests,
    'rust_seed_preserves_committed_now_while_paused': 'self.now_ms.is_some() && (paused || self.start_time_ms == start_time_ms)' in rust,
    'rust_initial_window_carries_pause_state': 'initial_clock_paused' in rust and 'running_clock_paused(binding.session.snapshot().open_state)' in rust,
    'rust_watcher_window_carries_pause_state': 'running_clock_paused(session_snapshot.open_state)' in rust,
    'rust_ticks_commit_only_unpaused_state': 'if paused {\n            return false;' in rust and 'let advanced = runtime.advance_running_clock(' in rust,
    'rust_session_observability_subscription': 'session.subscribe(Arc::new' in rust and 'unsubscribe_session();' in rust,
    'rust_open_state_transition_advances_clock': 'open_state_changed' in rust and 'last_open_state = Some(session_snapshot.open_state);' in rust,
    'rust_row_uses_committed_clock': 'now_ms: running_clock_now_ms.unwrap_or(0),' in rust,
    'rust_no_duplicate_shell_clock': 'fn start_running_clock' not in rust and 'this.start_running_clock(cx);' not in rust,
    'rust_completed_rows_use_event_end_minus_start': '(turn.end_time_ms - start).max(1000)' in rust,
    'rust_terminal_replacements': 'NativeTurnEndReason::Aborted | NativeTurnEndReason::Interrupted' in rust and 'NativeTurnEndReason::Error' in rust,
    'rust_pause_seed_unit_test': 'running_clock_window_seed_never_rebases_while_paused' in rust,
    'rust_terminal_unit_test': 'completed_turn_rows_use_end_event_time_and_terminal_replacements' in rust,
}
failed = [name for name, ok in checks.items() if not ok]
print(json.dumps({'passed': len(checks) - len(failed), 'total': len(checks), 'failed': failed, 'checks': checks}, indent=2))
raise SystemExit(1 if failed else 0)
