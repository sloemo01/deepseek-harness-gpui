#!/usr/bin/env python3
"""Static acceptance evidence for the wave-5 stats/memory/visual lane.

This script is intentionally cargo-independent. It checks exact oracle facts and
Rust conversion seams that can be evaluated on a constrained shared VM; runtime
commands and their results are recorded separately in acceptance-results JSON.
"""
import argparse, json, re, subprocess, time
from pathlib import Path

ORACLE = Path('/Users/devin/repos/deepseek-harness')
CENTRAL = Path('/Users/devin/dsh-main-f893')

def read(path):
    return Path(path).read_text(errors='replace')

def line_of(text, needle):
    for i, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return i
    return None

def git_commit(root):
    try:
        return subprocess.check_output(['git','-C',str(root),'rev-parse','HEAD'], text=True).strip()
    except Exception:
        return None

def exists(root, rel):
    return (Path(root)/rel).exists()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--rust-root', required=True)
    ap.add_argument('--label', required=True)
    ap.add_argument('--output', required=True)
    args = ap.parse_args()
    rust = Path(args.rust_root)

    oracle_initial = read(ORACLE/'packages/client/ui-dockkit/src/engine/initial.ts')
    oracle_layout = read(ORACLE/'packages/client/ui-layout/src/client/stores.ts')
    oracle_stats = read(ORACLE/'packages/session/session-stats/src/projection.ts')
    oracle_columns = read(ORACLE/'packages/client/ui-layout/src/client/columns.ts')
    rust_model_p = rust/'rust/crates/client/ui-sidebar-right/src/units/u161a/model.rs'
    rust_main_p = rust/'rust/apps/dsh-gpui/src/main.rs'
    rust_stats_p = rust/'rust/crates/session/session-stats/src/units/u028c/mod.rs'
    rust_resilience_p = rust/'rust/apps/dsh-gpui/src/resilience.rs'
    rust_session_p = rust/'rust/crates/api/session-controller/src/units/u003/session.rs'
    rust_terminal_remote_p = rust/'rust/apps/dsh-gpui/src/remote.rs'
    rust_terminal_model_p = rust/'rust/crates/api/terminal-controller/src/units/u004c/model.rs'
    rust_projection_p = rust/'rust/crates/session/session-projection/src/units/u038a/mod.rs'
    rust_model = read(rust_model_p)
    rust_main = read(rust_main_p)
    rust_stats = read(rust_stats_p)
    rust_resilience = read(rust_resilience_p)
    rust_session = read(rust_session_p)
    rust_terminal_remote = read(rust_terminal_remote_p)
    rust_terminal_model = read(rust_terminal_model_p)
    rust_projection = read(rust_projection_p)

    def rel_line(text, needle):
        return line_of(text, needle)

    oracle_expanded_false = 'expanded: false' in oracle_initial
    rust_expanded_false = re.search(r'impl Default for SidebarRightLayout[\s\S]*?expanded: false', rust_model) is not None
    files_match = re.search(r'files_open: (true|false)', rust_main)
    files_initial = files_match.group(1) if files_match else None

    stats_wire_keys = ['turns','steps','llmMs','toolMs','ttftMs','ttftSteps','decodeMs','decodeTokens']
    stats_key_evidence = {
        'oracle_schema_has_exact_keys': all((key in oracle_stats) for key in stats_wire_keys),
        'rust_view_projects_exact_keys': all((key in rust_stats or re.sub(r'(?<!^)([A-Z])', r'_\1', key).lower() in rust_stats) for key in stats_wire_keys),
        'step_end_is_counted_in_both': "case 'step/end'" in oracle_stats and '"step/end" =>' in rust_stats,
        'tool_pairs_call_id_in_both': 'pendingCalls' in oracle_stats and 'pending_calls' in rust_stats,
        'first_token_stream_in_both': 'assistantStreamFirstTokenTime' in oracle_stats and 'assistant_stream_first_token_time' in rust_stats,
    }

    memory_evidence = {
        'renderer_limit_defaults': {
            'max_items': 256 if 'max_items: 256' in rust_resilience else None,
            'max_bytes_1mib': 'max_bytes: 1024 * 1024' in rust_resilience,
            'max_item_bytes_64kib': 'max_item_bytes: 64 * 1024' in rust_resilience,
        },
        'render_tail_budget_applied': all(s in rust_main for s in ['browser_rows_tail_within(', 'retain_rows_tail_within(', 'enforce_row_budget(']),
        'session_tail_fold_exists': 'pub fn buffer_older' in rust_session and 'tail_page_start' in rust_session,
        'projection_frame_fixed_keys': 'COMPOSER_PROJECTION_KEYS: [&str; 4]' in rust_main,
        'terminal_input_accounting_exists': 'max_buffered_bytes' in rust_terminal_model and 'in_flight_bytes' in rust_terminal_model,
        'projection_catchup_reads_suffix_once': 'let events = session.snapshot_events(start, end);' in rust_projection and 'for seq in (cell.observed_seq + 1)..=through_seq' not in rust_projection,
        'terminal_transport_unbounded_channel_lines': [
            rel_line(rust_terminal_remote, 'let (output, receiver) = tokio::sync::mpsc::unbounded_channel()'),
            rel_line(rust_terminal_remote, 'let (input, uplink) = tokio::sync::mpsc::unbounded_channel::<TerminalInput>()'),
        ],
    }

    checks = [
        {
            'id': 'stats.projection.static-parity',
            'status': 'pass' if all(stats_key_evidence.values()) else 'fail',
            'kind': 'static-oracle-diff',
            'oracle': 'packages/session/session-stats/src/projection.ts',
            'rust': 'rust/crates/session/session-stats/src/units/u028c/mod.rs',
            'evidence': stats_key_evidence,
        },
        {
            'id': 'memory.renderer-residency.static',
            'status': 'pass' if memory_evidence['renderer_limit_defaults']['max_items'] == 256 and memory_evidence['renderer_limit_defaults']['max_bytes_1mib'] and memory_evidence['render_tail_budget_applied'] else 'fail',
            'kind': 'static',
            'rust': 'rust/apps/dsh-gpui/src/resilience.rs; rust/apps/dsh-gpui/src/main.rs',
            'evidence': memory_evidence,
        },
        {
            'id': 'memory.projection-catchup-allocation.static',
            'status': 'pass' if memory_evidence['projection_catchup_reads_suffix_once'] else 'fail',
            'kind': 'static-oracle-diff',
            'oracle': 'packages/session/session-projection/src/index.ts (oracle reads indexed events without materializing suffixes per step)',
            'rust': 'rust/crates/session/session-projection/src/units/u038a/mod.rs',
            'evidence': {'batched_suffix_read': memory_evidence['projection_catchup_reads_suffix_once']},
        },
        {
            'id': 'memory.session-window-fold.static',
            'status': 'pass' if memory_evidence['session_tail_fold_exists'] else 'fail',
            'kind': 'static',
            'oracle': 'packages/api/session-controller/src/client/sessions/session.ts:686-705',
            'rust': 'rust/crates/api/session-controller/src/units/u003/session.rs',
            'evidence': {'buffer_older_line': rel_line(rust_session, 'pub fn buffer_older'), 'tail_page_start_line': rel_line(rust_session, 'fn tail_page_start')},
        },
        {
            'id': 'visual.initial-right-panes-collapsed.static',
            'status': 'pass' if oracle_expanded_false and rust_expanded_false and files_initial == 'false' else 'fail',
            'kind': 'static-oracle-diff',
            'oracle_evidence': {
                'createInitialState_expanded_false_line': line_of(oracle_initial, 'expanded: false'),
                'layout_store_rightbar_shown_false_line': line_of(oracle_layout, 'rightbarShown: false'),
                'columns_rightbar_zero_rule_line': line_of(oracle_columns, 'const r = rightbar === 0'),
            },
            'rust_evidence': {
                'sidebar_default_expanded_line': line_of(rust_model, 'expanded: false') or line_of(rust_model, 'expanded: true'),
                'sidebar_default_expanded_false': rust_expanded_false,
                'files_open_initial': files_initial,
                'files_open_line': line_of(rust_main, 'files_open: false') or line_of(rust_main, 'files_open: true'),
            },
            'expectation': '1440x900 initial frame matches oracle: sidebar 280px, center 1160px, rightbar 0px; no files/terminal/right panes on first paint',
        },
    ]

    result = {
        'schema': 'dsh-vm3-stats-memory-visual-acceptance-static/v1',
        'label': args.label,
        'generated_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
        'rust_root': str(rust),
        'rust_commit': git_commit(rust),
        'oracle_root': str(ORACLE),
        'oracle_commit': git_commit(ORACLE),
        'central_baseline': str(CENTRAL),
        'checks': checks,
        'go_no_go': {
            'static_go': all(c['status'] == 'pass' for c in checks),
            'runtime_visual_go': 'blocked-not-run',
            'runtime_rss_go': 'blocked-not-run',
        },
    }
    out = Path(args.output)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({'output': str(out), 'static_go': result['go_no_go']['static_go'], 'checks': {c['id']: c['status'] for c in checks}}, indent=2))

if __name__ == '__main__':
    main()
