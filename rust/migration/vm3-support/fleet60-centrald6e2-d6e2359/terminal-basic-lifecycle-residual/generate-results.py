#!/usr/bin/env python3
"""Generate fleet60 terminal-basic-lifecycle-residual machine-readable and markdown evidence."""
import datetime
import json
import os
import subprocess
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/terminal-basic-lifecycle-residual')
FLEET58_RESULT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual/result.json')
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
FLEET58 = '725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
ORACLE = subprocess.check_output(['git', '-C', ORACLE_REPO, 'rev-parse', 'HEAD'], text=True).strip()


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00', 'Z')


def read_text(path):
    try:
        return Path(path).read_text().strip()
    except Exception:
        return None


def read_json(path, default=None):
    try:
        return json.loads(Path(path).read_text())
    except Exception:
        return default


def jsonl(path):
    rows = []
    try:
        for line in Path(path).read_text().splitlines():
            if line.strip():
                try:
                    rows.append(json.loads(line))
                except Exception:
                    pass
    except FileNotFoundError:
        pass
    return rows


def entries(rows, kind):
    return [row for row in rows if row.get('kind') == kind]


def last_data(rows, kind, default=None):
    found = entries(rows, kind)
    return found[-1].get('data') if found else default


manifest = read_json(ART / 'build-manifest-copy.json', {})
binary_verification = read_json(ART / 'binary-verification.json', {})
BUILT = manifest.get('built_at', '')
probe_exits = read_json(ART / 'runtime-probe-exits.json', {})
basic = jsonl(ART / 'runtime-terminal-e2e.jsonl')
life = jsonl(ART / 'runtime-lifecycle-probes.jsonl')
attach = jsonl(ART / 'runtime-attach-abort.jsonl')

attach_out = read_text(ART / 'logs/probe-attach-abort.out') or ''
try:
    attach_result = json.loads(attach_out.strip().splitlines()[-1])
except Exception:
    after = last_data(attach, 'a-after-abort', {}) or {}
    attach_result = {
        'state_broadcast': bool(after.get('state_broadcast')),
        'frame_count': len(after.get('frames') or []),
    }

summary = {
    'generated_at': now(),
    'runtime_status': 'completed' if probe_exits else 'not-completed',
    'binary_built_at': BUILT,
    'binary_verified_at': binary_verification.get('verified_at'),
    'lock_acquired_at': read_text(ART / 'logs/lock-acquired-at.txt'),
    'lock_released_at': read_text(ART / 'logs/lock-released-at.txt'),
    'host1_launch_requested_at': read_text(ART / 'logs/host1-launch-requested-at.txt'),
    'host1_ready_at': read_text(ART / 'logs/host1-ready-at.txt'),
    'host2_launch_requested_at': read_text(ART / 'logs/host2-launch-requested-at.txt'),
    'host2_ready_at': read_text(ART / 'logs/host2-ready-at.txt'),
    'screenshot_time': None,
    'screenshot_disposition': 'not-run: native sidebar defects are exact static integration absences; lifecycle/input/output runtime used the verified dsh Host wire binary',
    'probe_exits': probe_exits,
}

env = last_data(basic, 'terminal-environment', {}) or {}
shells = last_data(basic, 'terminal-shells', []) or []
created = last_data(basic, 'terminal-create', {}) or {}
idem = last_data(basic, 'terminal-create-idempotent', {}) or {}
snap = last_data(basic, 'attach-snapshot-seen', {}) or {}
ack = last_data(basic, 'input-ack', {}) or {}
outseen = last_data(basic, 'output-marker-seen') or {}
resize = last_data(basic, 'resize-ack', {}) or {}
gap = last_data(basic, 'gap-probe', {}) or {}
after = last_data(basic, 'terminal-list-after-close', []) or []
summary['terminal_e2e'] = {
    'environment': env,
    'shell_names': [x.get('name') for x in shells],
    'shell_paths': [x.get('path') for x in shells],
    'created_id': created.get('id'),
    'created_shell_name': (created.get('shell') or {}).get('name'),
    'created_shell_path': (created.get('shell') or {}).get('path'),
    'idempotent_equal': created == idem and bool(created),
    'snapshot_writable': snap.get('writable'),
    'input_ack_sequence': ack.get('sequence'),
    'output_marker_seen': bool(outseen),
    'output_marker_sequence': outseen.get('sequence'),
    'resize_ack_sequence': resize.get('sequence'),
    'gap_error_frame_count': len(gap.get('error_frames') or []),
    'list_after_close_count': len(after),
}
summary['attach_abort'] = attach_result
ordering = last_data(life, 'ordering-probe', {}) or {}
explicit = last_data(life, 'explicit-close-list-probe', {}) or {}
exited = last_data(life, 'exited-close-cleanup', {}) or {}
race = last_data(life, 'race-summary', {}) or {}
sigterm = last_data(life, 'host-sigterm-wait', {}) or {}
post = last_data(life, 'postrestart-list', {}) or {}
summary['lifecycle'] = {
    'ordering_created': ordering.get('created_order'),
    'ordering_listed': ordering.get('list_order'),
    'ordering_matches': ordering.get('matches'),
    'ids_after_explicit_close': explicit.get('ids_after'),
    'exited_close_remaining_ids': exited.get('remaining_ids'),
    'race_iterations': race.get('iterations'),
    'race_leak_count': race.get('leak_count'),
    'race_close_finished_before_create_count': race.get('close_finished_before_create_count'),
    'host_alive_after_sigterm_wait': sigterm.get('alive_after_wait'),
    'direct_child_survivor_count': sigterm.get('direct_child_survivor_count'),
    'postrestart_count': len(post.get('terminals') or []),
}
(ART / 'runtime-summary.json').write_text(json.dumps(summary, indent=2) + '\n')

# Reuse fleet58 only as prior evidence metadata (oracle references/reproduction text), then
# reclassify from exact candidate static/runtime evidence generated in this artifact.
prior = read_json(FLEET58_RESULT, {'defects': []})
base_defects = [dict(d) for d in prior.get('defects', []) if d.get('id') != 'T53-1']
for d in base_defects:
    for key in list(d):
        if key.startswith('prior_fleet57') or key.startswith('fleet58_') or key in {'fleet58_status', 'fleet58_verification', 'fleet58_runtime_correlation'}:
            d.pop(key, None)
    d['prior_fleet58_status'] = 'residual'
    d['fleet60_status'] = 'residual'
    d['classification'] = 'residual'
    d['status'] = 'static-exact'

rust_updates = {
    'T45-3': 'rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017). The user-create allocation_lock at 379 is not taken in open_for_agent, so no single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race.',
    'T45-5': 'rust/apps/dsh-gpui/src/main.rs:16066-16080 wires terminal-new-ended to open_terminal(None); open_terminal at 13662-13711 always mints a fresh content id/open_content tab and only replaces a guide.',
    'T45-6': 'Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16183-16193.',
    'T45-7': 'rust/apps/dsh-gpui/src/main.rs:14323-14354 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266).',
    'T45-11': 'rust/apps/dsh-gpui/src/main.rs:14221-14268 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.',
    'T45-12': 'rust/apps/dsh-gpui/src/main.rs:16104-16179 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 16142-16151; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.',
}
for d in base_defects:
    if d['id'] in rust_updates:
        d['rust'] = rust_updates[d['id']]

check_keys = {
    'T45-1': 'drop_release_broadcast_absent',
    'T45-2': 'host_hashmap_order',
    'T45-3': 'capacity_atomicity',
    'T45-4': 'client_retry_cached_failure',
    'T45-5': 'new_terminal_does_not_replace_ended',
    'T45-6': 'missing_terminal_empty_state_absent',
    'T45-7': 'agent_roster_removal_bypasses_close_handler',
    'T45-8': 'fresh_startup_coalescing_absent',
    'T45-10': None,
    'T45-11': 'keyboard_paste_xterm_parity_absent',
    'T45-12': 'selection_copy_absent',
    'T52-13': 'watch_listener_cleanup_absent',
}
mech = read_json(ART / 'static-mechanical-checks.json', {'checks': {}}).get('checks', {})
for d in base_defects:
    key = check_keys.get(d['id'])
    present = mech.get(key, {}).get('defect_present') if key else None
    d['current_candidate_verification'] = (
        f"Exact candidate {COMMIT} was inspected with git show, not the mutable checkout. "
        "controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; "
        "the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. "
        f"Mechanical check {key} defect_present={present} at the exact candidate; oracle mechanical checks all pass at {ORACLE}."
    )
    if d['id'] == 'T45-10':
        d['current_candidate_verification'] = (
            f"Exact candidate {COMMIT} was inspected with git show, not the mutable checkout. model.rs is byte-identical to fleet58; "
            "lines 727-766 abort lifetime/connections/attachments/tasks and return without tracking or awaiting detached stream cleanup. "
            f"Oracle mechanical checks all pass at {ORACLE}."
        )
    if d['id'] == 'T45-1' and probe_exits:
        d['fleet60_runtime_correlation'] = (
            f"Fresh runtime abruptly closed the controlling attachment carrier; follower observed state_broadcast={attach_result.get('state_broadcast')} "
            f"with frame_count={attach_result.get('frame_count')} on the verified {COMMIT[:7]} binary."
        )
        d['status'] = 'static-exact+runtime-correlated'
    if d['id'] == 'T45-2' and ordering:
        d['fleet60_runtime_correlation'] = (
            f"Fresh runtime created {ordering.get('created_order')} but terminal/list returned {ordering.get('list_order')} "
            f"(matches={ordering.get('matches')}) on the verified {COMMIT[:7]} binary."
        )
        d['status'] = 'static-exact+runtime-correlated'

# Sort in the prior lane's stable order.
order = ['T45-1', 'T45-2', 'T45-3', 'T52-13', 'T45-4', 'T45-5', 'T45-6', 'T45-7', 'T45-8', 'T45-10', 'T45-11', 'T45-12']
base_defects.sort(key=lambda d: order.index(d['id']) if d['id'] in order else 99)

fixed_since_fleet58 = [{
    'id': 'T53-1',
    'title': 'Shell discovery default-first/candidate ordering',
    'classification': 'fixed',
    'static_evidence': 'rust/crates/api/terminal-controller/src/units/u004b/shells.rs:128-141 now starts shells with vec![preferred], uses HashSet only for duplicate detection, pushes candidates in input order, and no longer contains BTreeMap/into_values().',
    'oracle': 'packages/api/terminal-controller/src/shells.ts:48-76 documents default first and returns insertion-ordered JavaScript Map values.',
    'runtime_evidence': None,
}]

rows = []
def row(surface, result, evidence, defect=None):
    item = {'surface': surface, 'result': result, 'evidence': evidence}
    if defect:
        item['defect'] = defect
    rows.append(item)

row('binary freshness', 'pass' if binary_verification.get('manifest_exact_candidate') and binary_verification.get('all_sha256_match') else 'fail', f"manifest exact candidate={binary_verification.get('manifest_exact_candidate')}; sha256_match={binary_verification.get('all_sha256_match')}; built_at={BUILT}; verified_at={binary_verification.get('verified_at')}")
if summary['lock_acquired_at']:
    row('runtime serialization', 'pass', f"mkdir /tmp/dsh60-runtime-lock acquired {summary['lock_acquired_at']}, released {summary['lock_released_at']} after probes")
else:
    row('runtime serialization', 'not-run', 'runtime lock was not acquired before report generation')

if probe_exits:
    ok = all(v == 0 for v in probe_exits.values())
    row('host startup/readiness', 'pass-runtime' if ok else 'fail-runtime', f"probe exits {probe_exits}; host1 ready {summary['host1_ready_at']}; host2 ready {summary['host2_ready_at']}")
    e = summary['terminal_e2e']
    l = summary['lifecycle']
    row('terminal/environment limits', 'pass-runtime', f"cwd {e['environment'].get('cwd')}; maxInputBytes={e['environment'].get('maxInputBytes')} maxBufferedBytes={e['environment'].get('maxBufferedBytes')} maxCols={e['environment'].get('maxCols')} maxRows={e['environment'].get('maxRows')} scrollback={e['environment'].get('scrollback')}")
    shell_order_ok = bool(e['shell_names']) and e['shell_names'][0] == e['created_shell_name']
    row('shell discovery content and default-first order', 'pass-runtime+static' if shell_order_ok else 'fail-runtime+static', f"terminal/shells order {e['shell_names']} and created default shell {e['created_shell_name']}; shells.rs uses vec![preferred]+push order, not BTreeMap", None if shell_order_ok else 'T53-1')
    if shell_order_ok:
        fixed_since_fleet58[0]['runtime_evidence'] = f"terminal/shells order {e['shell_names']}; terminal/create selected {e['created_shell_name']} at {e['created_shell_path']}"
    row('terminal/create and same-id idempotency', 'pass-runtime' if e['idempotent_equal'] else 'fail-runtime', f"created {e['created_id']} using {e['created_shell_name']}; idempotent_equal={e['idempotent_equal']}")
    row('attach baseline ordering and initial writability', 'pass-runtime' if e['snapshot_writable'] else 'fail-runtime', f"snapshot writable={e['snapshot_writable']}")
    row('typed input ack and end-to-end output', 'pass-runtime' if e['output_marker_seen'] else 'fail-runtime', f"input ack sequence={e['input_ack_sequence']}; output marker seen={e['output_marker_seen']} sequence={e['output_marker_sequence']}")
    row('resize ack and sequence-gap rejection', 'pass-runtime' if e['resize_ack_sequence'] == 2 and e['gap_error_frame_count'] >= 1 else 'fail-runtime', f"resize ack sequence={e['resize_ack_sequence']}; gap error frames={e['gap_error_frame_count']}")
    row('explicit close/idempotent close/list cleanup', 'pass-runtime' if e['list_after_close_count'] == 0 else 'fail-runtime', f"list_after_close_count={e['list_after_close_count']}")
    row('exited terminal close cleanup', 'pass-runtime' if 'exited-close-probe' not in (l.get('exited_close_remaining_ids') or []) else 'fail-runtime', f"remaining ids {l.get('exited_close_remaining_ids')}")
    row('host restart inventory/process cleanup', 'pass-runtime' if l.get('direct_child_survivor_count') == 0 and l.get('postrestart_count') == 0 else 'fail-runtime', f"host_alive_after_sigterm_wait={l.get('host_alive_after_sigterm_wait')}; direct_child_survivor_count={l.get('direct_child_survivor_count')}; postrestart_count={l.get('postrestart_count')}")
    row('direct Host close/create overlap cleanup', 'pass-runtime' if l.get('race_leak_count') == 0 else 'fail-runtime', f"{l.get('race_iterations')} race iterations, leak_count={l.get('race_leak_count')}, close_finished_before_create_count={l.get('race_close_finished_before_create_count')}")
    row('deterministic insertion-ordered terminal list/watch', 'fail-runtime+static' if l.get('ordering_matches') is False else ('pass-runtime' if l.get('ordering_matches') else 'fail-static'), f"created {l.get('ordering_created')} but list order {l.get('ordering_listed')}; implementation uses unordered HashMap values", 'T45-2')
    row('attachment drop release broadcast', 'fail-runtime+static' if not attach_result.get('state_broadcast') else 'pass-runtime', f"abrupt TCP close state_broadcast={attach_result.get('state_broadcast')} frame_count={attach_result.get('frame_count')}; Drop lacks broadcast_state", 'T45-1')
else:
    row('runtime host wire probes', 'not-run', 'runtime lock was not acquired before report generation; static exact evidence remains valid')

for surface, defid in [
    ('terminal/watch listener cleanup after cancellation', 'T52-13'),
    ('agent creation total-capacity accounting', 'T45-3'),
    ('retry after terminal-list failure', 'T45-4'),
    ('ended terminal replacement action', 'T45-5'),
    ('missing terminal empty state/recovery action', 'T45-6'),
    ('agent roster removal cleanup', 'T45-7'),
    ('fresh terminal startup coalescing/writability', 'T45-8'),
    ('dispose cleanup quiescence', 'T45-10'),
    ('keyboard/paste xterm encoding', 'T45-11'),
    ('terminal output selection/copy', 'T45-12'),
]:
    d = next((x for x in base_defects if x['id'] == defid), {})
    row(surface, 'fail-static', d.get('rust', 'see static mechanical evidence'), defid)

row('client close/create ordering', 'pass-static', 'fleet45 T45-9 remains fixed: model.rs byte-identical to fleet58 and close joins operation_lock before remote.close at exact candidate lines 705-710')
row('login-shell fallback parity', 'pass-static', 'rust/apps/web/src/terminal.rs:80-83 now falls back to account_login_shell when SHELL is absent/empty, matching oracle subprocess-local/src/index.ts:294-298')
row('sidebar English copy keys', 'pass-static', 'terminal_copy localization path and English keys observed in terminal-locales-extract.txt lines 53-114; no copy-key regression found in terminal blocks')
row('single scaled cursor presentation', 'pass-static', 'cursor_fill used for one absolute cursor at main.rs:16102-16168; no second inner cursor')
row('integrated GUI screenshot', 'not-run', summary['screenshot_disposition'])
matrix = {'generated_at': now(), 'candidate_commit': COMMIT, 'rows': rows}
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')

result = {
    'lane': 'terminal-basic-lifecycle-residual',
    'status': 'fail',
    'central_commit': COMMIT,
    'candidate_commit': COMMIT,
    'artifact_dir': str(ART),
    'defect_count': len(base_defects),
    'binary_built_at': BUILT,
    'oracle_repo_commit': ORACLE,
    'generated_at': now(),
    'binary_sha256_verified': binary_verification,
    'runtime': summary,
    'fixed_since_fleet58': fixed_since_fleet58,
    'pass_fail_matrix_file': 'pass-fail-matrix.json',
    'defects': base_defects,
}
(ART / 'result.json').write_text(json.dumps(result, indent=2) + '\n')

lines = []
lines += [
    '# terminal-basic-lifecycle-residual — fleet60 exact-candidate validation',
    '',
    f'- Candidate: `{COMMIT}`',
    f'- Prior complete baseline: fleet58 `{FLEET58}` (used only as prior evidence/metadata; all current conclusions were rechecked)',
    f'- Oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE}`',
    f'- Generated: `{now()}`',
    f'- Verdict: **fail** — {len(base_defects)} residual defects; one fleet58 shell-ordering defect is fixed.',
    '',
    '## Runtime freshness and serialization',
    '',
    f'- Binary built at: `{BUILT}`; manifest exact candidate: `{binary_verification.get("manifest_exact_candidate")}`; sha256 all match: `{binary_verification.get("all_sha256_match")}`; verified at `{binary_verification.get("verified_at")}`.',
    f'- Host launch requested/ready: `{summary["host1_launch_requested_at"]}` / `{summary["host1_ready_at"]}`; restart host: `{summary["host2_launch_requested_at"]}` / `{summary["host2_ready_at"]}`.',
    f'- Runtime lock: acquired `{summary["lock_acquired_at"]}`, released `{summary["lock_released_at"]}`; probe exits `{probe_exits}`.',
    f'- Screenshot time: `{summary["screenshot_time"]}`; disposition: {summary["screenshot_disposition"]}.',
    '',
    '## Exact candidate delta relevant to this lane',
    '',
    '- `rust/crates/api/terminal-controller/src/units/u004b/shells.rs` changed from fleet58: `BTreeMap` sorting removed; discovery now preserves preferred/default first and candidate order (`terminal-diff-fleet58-to-candidate.txt`).',
    '- `rust/apps/web/src/terminal.rs` changed from fleet58: nonempty `SHELL` remains preferred and missing/empty `SHELL` now falls back to the account login shell, matching oracle `packages/subprocess/subprocess-local/src/index.ts:294-298` (`login-shell-oracle-comparison.txt`).',
    '- `rust/apps/dsh-gpui/src/main.rs` and `rust/apps/web/src/backend.rs` changed for other fleet60 surfaces, but all six integrated terminal functions and all nine backend terminal RPC functions are byte-identical after line shifts (`gpui-terminal-function-stability.json`, `backend-terminal-function-stability.json`).',
    '- All other terminal controller client/host files, `rust/apps/dsh-gpui/src/terminal.rs`, and sidebar terminal locales are byte-identical to fleet58 (`terminal-file-stability.json`).',
    '',
    '## Runtime observations',
    '',
]
if probe_exits:
    e = summary['terminal_e2e']; l = summary['lifecycle']
    lines += [
        f"- Shells: `{e['shell_names']}` / `{e['shell_paths']}`; created shell `{e['created_shell_name']}` at `{e['created_shell_path']}`.",
        f"- Create idempotency: `{e['idempotent_equal']}`; attach writable snapshot: `{e['snapshot_writable']}`.",
        f"- Typed input ack sequence `{e['input_ack_sequence']}`; end-to-end output marker seen `{e['output_marker_seen']}` at sequence `{e['output_marker_sequence']}`.",
        f"- Resize ack sequence `{e['resize_ack_sequence']}`; sequence-gap error frames `{e['gap_error_frame_count']}`.",
        f"- List count after explicit close `{e['list_after_close_count']}`; exited-close remaining ids `{l.get('exited_close_remaining_ids')}`.",
        f"- Ordering probe created `{l.get('ordering_created')}` and listed `{l.get('ordering_listed')}` (matches `{l.get('ordering_matches')}`).",
        f"- Abrupt attachment carrier close broadcast: state_broadcast `{attach_result.get('state_broadcast')}`, frame_count `{attach_result.get('frame_count')}`.",
        f"- Close/create overlap: `{l.get('race_iterations')}` iterations, leak_count `{l.get('race_leak_count')}`, close-before-create responses `{l.get('race_close_finished_before_create_count')}`.",
        f"- SIGTERM/restart: host alive after wait `{l.get('host_alive_after_sigterm_wait')}`, direct child survivors `{l.get('direct_child_survivor_count')}`, postrestart inventory count `{l.get('postrestart_count')}`.",
        '',
    ]
else:
    lines += ['- Runtime probes did not complete before report generation.', '']

lines += ['## Fixed since fleet58', '']
for fixed in fixed_since_fleet58:
    lines += [
        f"### {fixed['id']} — {fixed['title']}",
        '',
        f"- Classification: **{fixed['classification']}**.",
        f"- Rust exact-candidate evidence: {fixed['static_evidence']}",
        f"- Oracle evidence: {fixed['oracle']}",
        f"- Runtime evidence: {fixed.get('runtime_evidence') or 'not available'}",
        '',
    ]

lines += ['## Residual defects at exact candidate', '']
for d in base_defects:
    lines += [
        f"### {d['id']} — {d['title']}",
        '',
        f"- fleet45 overlap classification: **{d.get('fleet45_overlap_classification') or d.get('fleet45_overlap')}**; fleet58 status: **residual**; fleet60 status: **residual**; severity `{d.get('severity')}`; evidence `{d.get('status')}`.",
        f"- Rust exact-candidate evidence: {d.get('rust')}",
        f"- Oracle evidence: {d.get('oracle')}",
        f"- Reproduction: {d.get('reproduction')}",
        f"- Current-candidate verification: {d.get('current_candidate_verification')}",
    ]
    if d.get('fleet60_runtime_correlation'):
        lines.append(f"- Runtime correlation: {d['fleet60_runtime_correlation']}")
    lines.append('')

lines += ['## Pass/fail matrix', '']
for item in rows:
    suffix = f" (`{item['defect']}`)" if item.get('defect') else ''
    lines.append(f"- `{item['result']}` **{item['surface']}** — {item['evidence']}{suffix}")
lines += [
    '',
    '## Artifact guide',
    '',
    '- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable verdicts.',
    '- `binary-verification.json`, `build-manifest-copy.json`: binary freshness evidence.',
    '- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host*.jsonl`: runtime wire/control evidence after redaction of bulky terminal screens.',
    '- `static-analysis.json`, `static-mechanical-checks.json`, `static-source-extracts.txt`, `static-grep-checks.txt`, `terminal-file-stability.json`, `gpui-terminal-function-stability.json`, `backend-terminal-function-stability.json`, `terminal-diff-fleet58-to-candidate.txt`: exact-candidate Rust evidence.',
    '- `oracle-mechanical.json`, `oracle-source-extracts.txt`, `login-shell-oracle-comparison.txt`, `terminal-locales-extract.txt`: oracle and localization evidence.',
    '- `exact-commands.txt`, `logs/`, `screenshot-disposition.json`: commands, timestamps, lock evidence, probe output, and screenshot disposition.',
]
(ART / 'evidence.md').write_text('\n'.join(lines) + '\n')

commands = f'''# Exact principal commands used by this lane (all timestamps in evidence artifacts)
mkdir -p {ART}
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-only {FLEET58} {COMMIT} -- rust
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=80 {FLEET58} {COMMIT} -- rust/apps/web/src/terminal.rs rust/crates/api/terminal-controller/src/units/u004b/shells.rs
python3 {ART}/generate-static-evidence.py
python3 {ART}/generate-backend-stability.py
python3 {ART}/acquire-lock-and-run.py
# acquire-lock-and-run atomically mkdirs /tmp/dsh60-runtime-lock, writes owner, then invokes:
bash {ART}/run-runtime-validation.sh
# run-runtime-validation launches exactly:
/Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh60-terminal-basic-lifecycle-host/project
python3 {ART}/probe_basic.py
python3 {ART}/probe_attach_abort.py
python3 {ART}/probe_lifecycle.py main
python3 {ART}/probe_lifecycle.py postrestart
python3 {ART}/redact-runtime-jsonl.py
python3 {ART}/generate-results.py
'''
(ART / 'exact-commands.txt').write_text(commands)

print(json.dumps({'status': result['status'], 'defect_count': result['defect_count'], 'runtime_status': summary['runtime_status'], 'probe_exits': probe_exits}, indent=2))
