#!/usr/bin/env python3
"""Assemble fleet45 terminal lifecycle evidence and result.json."""
import json, os, time
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/terminal-basic-lifecycle-residual')
COMMIT = '94dca89161d346718661593dcac0d0b06be36273'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MANIFEST_BUILT_AT = '2026-11-29T06:01:22.763363+00:00'

def utc():
    return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())

def read_jsonl(name):
    path = ART / name
    if not path.exists():
        return []
    out = []
    for line in path.read_text(errors='replace').splitlines():
        try:
            out.append(json.loads(line))
        except Exception:
            pass
    return out

def kind(events, k):
    return [e for e in events if e.get('kind') == k]

def first(events, k):
    rows = kind(events, k)
    return rows[0].get('data') if rows else None

basic = read_jsonl('runtime-terminal-e2e.jsonl')
life = read_jsonl('runtime-lifecycle-probes.jsonl')
abortlog = read_jsonl('runtime-attach-abort.jsonl')
summary = {}
if basic:
    shells = first(basic, 'terminal-shells') or []
    create = first(basic, 'terminal-create') or {}
    create2 = first(basic, 'terminal-create-idempotent') or {}
    frames = kind(basic, 'attach-frame')
    ordered = []
    for event in frames:
        data = event.get('data') if isinstance(event.get('data'), dict) else {}
        value = data.get('value') if isinstance(data.get('value'), dict) else data
        if isinstance(value, dict) and 'type' in value:
            ordered.append(value['type'])
    summary.update({
        'shells': shells,
        'environment': first(basic, 'terminal-environment') or {},
        'create_id': create.get('id'),
        'create_shell': create.get('shell'),
        'shell_order': [x.get('name') or x.get('path') for x in shells],
        'shell_order_matches_default_first': bool(shells and create.get('shell', {}).get('path') == shells[0].get('path')),
        'create_idempotent_equal': create == create2,
        'list_after_close_count': len(first(basic, 'terminal-list-after-close') or []),
        'output_marker_seen': bool(kind(basic, 'output-marker-seen')),
        'input_ack_seen': bool(kind(basic, 'input-ack')),
        'resize_ack_seen': bool(kind(basic, 'resize-ack')),
        'gap_error_seen': bool((first(basic, 'gap-probe') or {}).get('error_frames')),
        'snapshot_seen': bool(kind(basic, 'attach-snapshot-seen')),
        'attach_frame_type_prefix': ordered[:8],
        'attach_baseline_first': ordered[:1] == ['snapshot'],
        'attach_no_immediate_extra_state': not (len(ordered) > 1 and ordered[1] == 'state'),
    })
if abortlog:
    after = first(abortlog, 'a-after-abort') or {}
    summary['attach_abort_state_broadcast'] = after.get('state_broadcast')
    summary['attach_abort_frame_count'] = len(after.get('frames') or [])
if life:
    ordering = first(life, 'ordering-probe') or {}
    race = first(life, 'race-summary') or {}
    post = first(life, 'postrestart-list') or {}
    exited = first(life, 'exited-close-cleanup') or {}
    summary.update({
        'ordering_created': ordering.get('created_order'),
        'ordering_list': ordering.get('list_order'),
        'ordering_matches': ordering.get('matches'),
        'race_iterations': race.get('iterations'),
        'race_leak_count': race.get('leak_count'),
        'race_leak_ids': race.get('leak_ids'),
        'postrestart_terminals': post.get('terminals'),
        'postrestart_count': len(post.get('terminals') or []),
        'exited_close_remaining': exited.get('remaining_ids'),
    })
runtime_ran = bool(basic or life or abortlog)

defects = [
  {
    'id': 'T45-1', 'severity': 'minor', 'fleet44_overlap': 'residual (T44-1; same behavior as STS-007)',
    'title': 'Abrupt attachment drop clears controller without broadcasting control release',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844 Drop removes the follower and clears controller but never calls broadcast_state; explicit detach at 783-820 does broadcast. rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close, so the post-loop detach in rust/apps/web/src/backend.rs:3735-3748 is not guaranteed to run.',
    'oracle': 'packages/api/terminal-controller/src/terminal.ts:111-121 finally removes the follower, clears controller, calls broadcastState(), returns the uplink, and joins input.',
    'reproduction': "Attach follower A, attach follower B so B owns input, then abruptly close B's websocket/TCP carrier without a logical cancel. A must receive a state frame showing writable/control released; the Drop-only path publishes none.",
    'status': 'runtime-confirmed' if summary.get('attach_abort_state_broadcast') is False else 'static-exact'
  },
  {
    'id': 'T45-2', 'severity': 'minor', 'fleet44_overlap': 'residual (T44-2)',
    'title': 'Host terminal list/watch order remains nondeterministic HashMap iteration',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177 stores terminals/pending/allocations in HashMap; list_from_owners at 1270-1298 collects unordered HashMap values.',
    'oracle': 'packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.',
    'reproduction': 'Create terminals order-a, order-b, order-c in one Session and inspect terminal/list or terminal/watch ordering across processes or hash seeds.',
    'status': 'runtime-confirmed' if summary.get('ordering_matches') is False else 'static-exact'
  },
  {
    'id': 'T45-3', 'severity': 'major', 'fleet44_overlap': 'residual (T44-3; user-create pending accounting remains fixed)',
    'title': 'In-flight Agent terminal creations are omitted from total Session terminal capacity',
    'rust': 'open_for_agent records only owner.agent_pending at controller.rs:461-465; allocate() at 876-1044 never enters owner.pending, while require_capacity at 852-867 counts terminals + user pending + allocations but not agent_pending.',
    'oracle': 'packages/api/terminal-controller/src/index.ts:222-243 sends Agent creation through allocate(); allocate publishes owner.pending at 413-432 and requireCapacity counts it at 409-410.',
    'reproduction': 'With seven retained terminals at the default maxTerminals=8, start two concurrent Agent terminal opens. Both pass the total-capacity check before either commits because agent_pending is excluded, allowing nine retained terminals.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-4', 'severity': 'major', 'fleet44_overlap': 'residual (T44-4)',
    'title': 'Retry after terminal-list failure reuses the cached failure',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239 always calls inventory.read(false); inventory.rs:69-80 returns the cached failure when refresh is false.',
    'oracle': 'packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).',
    'reproduction': 'Open/restore an existing-terminal tab while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-5', 'severity': 'major', 'fleet44_overlap': 'residual (T44-5)',
    'title': 'New terminal after exit/closure opens an additional tab instead of replacing the ended tab',
    'rust': 'rust/apps/dsh-gpui/src/main.rs:15889-15905 wires terminal-new-ended to open_terminal(None); open_terminal at 13594-13643 always mints a fresh content id/open_content tab and only replaces a guide.',
    'oracle': "packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab('terminal', { replaceTab: true }); lines 53-64 use it for ended terminals.",
    'reproduction': 'Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and an additional terminal tab accumulates.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-6', 'severity': 'major', 'fleet44_overlap': 'residual (T44-6; same behavior as RSP-003)',
    'title': 'Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body',
    'rust': 'Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders the issue only through the generic bottom error path at main.rs:16006-16019; the oracle-like unused state exists in u168c/view.rs:295-338.',
    'oracle': 'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.',
    'reproduction': 'Restore or bind a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to normal/blank screen plus footer error rather than the dedicated recovery empty state.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-7', 'severity': 'major', 'fleet44_overlap': 'residual (T44-7)',
    'title': 'Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted',
    'rust': 'rust/apps/dsh-gpui/src/main.rs:14183-14190 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:251-267).',
    'oracle': 'packages/client/ui-sidebar-terminal/src/client/index.ts:116-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.',
    'reproduction': 'Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-8', 'severity': 'major', 'fleet44_overlap': 'residual (fleet44 right-sidebar TERM-001 cross-lane overlap)',
    'title': 'Fresh terminal creation can mount read-only because refresh/connect work is not coalesced like the oracle',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004c/client.rs:152-155 starts refresh when the model is created and model.rs:164-180 can start it again at mount. model.rs:189-264 has no creation/loading promise join; adopt/connect at 303-370 can therefore run duplicate attachment generations.',
    'oracle': 'packages/api/terminal-controller/src/client/model.ts:124-134 returns the existing creation/loading promise before starting refresh, so factory-driven and mount-driven startup share one operation; terminal.ts:96-101 gives each new attachment input control.',
    'reproduction': 'Open a fresh terminal from the shell menu or shortcut in the integrated native shell. Fleet44 runtime observed “This view is read-only. Take control” before typing; the implicated startup code is byte-for-byte behaviorally unchanged at this candidate.',
    'status': 'static-exact; fleet44 runtime symptom still applicable'
  },
  {
    'id': 'T45-9', 'severity': 'major', 'fleet44_overlap': 'residual (fleet44 sync-terminal-settings STS-005 cross-lane overlap)',
    'title': 'Client close does not await in-flight creation before remote.close',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-721 closes after only close_lock, detach, and remote.close; it never awaits the in-flight refresh/create operation.',
    'oracle': 'packages/api/terminal-controller/src/client/model.ts:308-320 explicitly awaits this.creation before remote.close because even a refused or lost creation response may leave an allocation to close.',
    'reproduction': 'Start terminal creation on a slow Host/shell and close the tab before creation settles. The close can become a missing/no-op close, after which create commits and leaves an orphaned terminal.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-10', 'severity': 'major', 'fleet44_overlap': 'residual (fleet44 sync-terminal-settings STS-006 cross-lane overlap)',
    'title': 'Client dispose returns without attachment/stream/input cleanup quiescence',
    'rust': 'rust/crates/api/terminal-controller/src/units/u004c/model.rs:723-762 aborts lifetime/attachments and returns; no detached-cleanup collection is tracked or awaited.',
    'oracle': 'packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).',
    'reproduction': 'Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and previously detached stream iterators close.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-11', 'severity': 'major', 'fleet44_overlap': 'new (not a fleet44 defect row; underlying input gap predates fleet44 and central028 parity helper is still unwired)',
    'title': 'Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation',
    'rust': 'rust/apps/dsh-gpui/src/main.rs:14058-14105 hard-codes a small key table: Shift+Tab still sends TAB and modified arrows/function keys are not xterm sequences; paste sends raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key/terminal_paste_data use in main.rs even though u168c/input.rs:184-235 and 340-370 now implement those semantics.',
    'oracle': 'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:102-108 constructs xterm.js and lines 119-121 forward xterm-encoded onData to model.write, so xterm owns standard modified-key and paste encoding.',
    'reproduction': 'Focus a terminal and press Shift+Tab or a modified arrow in an application that reads key input. Oracle xterm emits the modified escape sequence; integrated GPUI sends the unmodified key. Paste into a bracketed-paste application likewise lacks the bracketed-paste wrapper.',
    'status': 'static-exact'
  },
  {
    'id': 'T45-12', 'severity': 'major', 'fleet44_overlap': 'new (not a fleet44 defect row; central028 selection parity helper landed but is still unwired)',
    'title': 'Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation',
    'rust': 'rust/apps/dsh-gpui/src/main.rs:15930-16004 renders rows as static styled text and installs only key-down plus mouse-down focus handlers; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use outside u168c tests. u168c/selection.rs:130-175 implements extraction but nothing consumes it.',
    'oracle': 'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:102-108 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on the rendered terminal.',
    'reproduction': 'Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.',
    'status': 'static-exact'
  },
]

fixed = [
  ['shell discovery default-first ordering', 'fixed' if summary.get('shell_order_matches_default_first') else 'fixed-static; runtime unavailable/inconclusive', 'fleet44 D1 remained fixed. shells.rs:122-141 uses preferred-first Vec; runtime shell order: ' + json.dumps(summary.get('shell_order'))],
  ['Host close waits pending user creation; direct close/create overlap cannot orphan', 'fixed' if summary.get('race_leak_count') == 0 else ('regressed' if summary.get('race_leak_count') else 'fixed-static; runtime unavailable/inconclusive'), 'controller.rs:344-399 tracks user pending creation and 582-592 waits; runtime leaks=' + json.dumps(summary.get('race_leak_count')) + '. Separate client-model close ordering remains T45-9.'],
  ['post-spawn cancellation failed-allocation cleanup', 'fixed-static', 'controller.rs:894-980 creates TerminalRetention cleanup/allocation; user pending counted. Residual Agent capacity fragment is T45-3.'],
  ['attach baseline frame ordering/no extra immediate state', 'fixed' if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else 'fixed-static; runtime unavailable/inconclusive', 'terminal.rs:235-257 broadcasts existing-follower state before inserting the new follower; runtime prefix=' + json.dumps(summary.get('attach_frame_type_prefix'))],
  ['session-owner disposal retains ownership after cleanup failure', 'fixed-static', 'controller.rs disposal path remains unchanged from fleet44 and removes owner only after successful cleanup.'],
  ['single scaled cursor presentation', 'fixed-static', 'exact-candidate grep finds cursor_fill only at main.rs:15928 and 15993; no inner second cursor use.'],
]

matrix = []
def add(surface, result, evidence):
    matrix.append({'surface': surface, 'result': result, 'evidence': evidence})

add('binary freshness', 'pass', 'sha256, size, and mtime epoch in binary-verification.json match /Users/devin/dsh-fleet45-runtime/build-manifest.json; candidate_commit/validation_head are exact')
add('terminal/environment limits', 'pass-runtime' if summary.get('environment') else 'not-run', json.dumps(summary.get('environment')))
add('shell discovery content and default-first order', 'pass-runtime' if summary.get('shell_order_matches_default_first') else 'pass-static/not-runtime', json.dumps(summary.get('shells')))
add('terminal/create and same-id idempotency', 'pass-runtime' if summary.get('create_id') and summary.get('create_idempotent_equal') else 'not-run/inconclusive', json.dumps({k: summary.get(k) for k in ['create_id','create_shell','create_idempotent_equal']}))
add('attach baseline ordering', 'pass-runtime' if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else 'not-run/inconclusive', json.dumps(summary.get('attach_frame_type_prefix')))
add('typed input ack and end-to-end output', 'pass-runtime' if summary.get('input_ack_seen') and summary.get('output_marker_seen') else 'not-run/inconclusive', json.dumps({k: summary.get(k) for k in ['input_ack_seen','output_marker_seen']}))
add('resize ack and sequence-gap rejection', 'pass-runtime' if summary.get('resize_ack_seen') and summary.get('gap_error_seen') else 'not-run/inconclusive', json.dumps({k: summary.get(k) for k in ['resize_ack_seen','gap_error_seen']}))
add('explicit close/idempotent close/list cleanup', 'pass-runtime' if summary.get('list_after_close_count') == 0 else 'not-run/inconclusive', 'list_after_close_count=' + json.dumps(summary.get('list_after_close_count')))
add('exited terminal close cleanup', 'pass-runtime' if isinstance(summary.get('exited_close_remaining'), list) and 'exited-close-probe' not in summary.get('exited_close_remaining') else 'not-run/inconclusive', 'remaining_ids=' + json.dumps(summary.get('exited_close_remaining')))
add('host restart inventory cleanup', 'pass-runtime' if summary.get('postrestart_count') == 0 else 'not-run/inconclusive', 'postrestart_count=' + json.dumps(summary.get('postrestart_count')))
add('direct Host close/create overlap cleanup', 'pass-runtime' if summary.get('race_leak_count') == 0 else 'not-run/inconclusive', 'leaks=' + json.dumps(summary.get('race_leak_count')) + ' ids=' + json.dumps(summary.get('race_leak_ids')))
add('deterministic insertion-ordered terminal list', 'fail-runtime' if summary.get('ordering_matches') is False else 'fail-static', 'T45-2 created=' + json.dumps(summary.get('ordering_created')) + ' listed=' + json.dumps(summary.get('ordering_list')) + '; implementation remains unordered HashMap values')
add('attachment drop release broadcast', 'fail-runtime' if summary.get('attach_abort_state_broadcast') is False else 'fail-static', 'T45-1 state_broadcast=' + json.dumps(summary.get('attach_abort_state_broadcast')))
for surface, ident in [
  ('agent creation total-capacity accounting','T45-3'), ('retry after terminal-list failure','T45-4'),
  ('ended terminal replacement action','T45-5'), ('missing terminal empty state','T45-6'),
  ('agent roster removal cleanup','T45-7'), ('fresh terminal initial writability','T45-8'),
  ('client close/create ordering','T45-9'), ('dispose cleanup quiescence','T45-10'),
  ('keyboard/paste xterm encoding','T45-11'), ('terminal output selection/copy','T45-12')]:
    add(surface, 'fail-static', ident)
add('sidebar English copy keys', 'pass-static', 'u168c/locales.rs EN entries match oracle locales.ts for lifecycle/presentation strings inspected')
add('single scaled cursor presentation', 'pass-static', 'fixed; no residual defect')

verification = json.loads((ART / 'binary-verification.json').read_text()) if (ART / 'binary-verification.json').exists() else {}
result = {
  'lane': 'terminal-basic-lifecycle-residual',
  'artifact_dir': str(ART),
  'status': 'fail',
  'summary': 'Exact-candidate static comparison revalidates all seven fleet44 terminal-basic defects as residual and adds five relevant cross-lane/central028 terminal defects: initial writability startup mismatch, client close/create ordering, dispose quiescence, unwired xterm keyboard/paste parity, and unwired selection/copy parity. Host wire lifecycle runtime was not measured because the mandated lock stayed owned by other lanes, but the lane fails conclusively with twelve exact static defects.',
  'central_commit': COMMIT,
  'binary_built_at': MANIFEST_BUILT_AT if runtime_ran else '',
  'binary_manifest_built_at': MANIFEST_BUILT_AT,
  'binary_sha256_verified': verification,
  'oracle_repo_commit': ORACLE,
  'runtime_method': 'headless desktop-host control channel (fd 3 NDJSON) plus exact unary JSON RPC and /api/remote.mux websocket frames; runtime serialized with mkdir /tmp/dsh45-runtime-lock' if runtime_ran else 'runtime did not launch; exact-candidate static comparison only. The runtime serialization lock remained owned by other fleet lanes while this lane waited.',
  'runtime_summary': summary,
  'fixed_fleet44_findings': fixed,
  'pass_fail_matrix': matrix,
  'defect_count': len(defects),
  'defects': defects,
  'timestamps': {
    'result_written_at': utc(),
    'artifact_started_at': (ART/'artifact-started-at.txt').read_text().strip() if (ART/'artifact-started-at.txt').exists() else None,
    'runtime_script_started_at': (ART/'logs/runtime-script-started-at.txt').read_text().strip() if (ART/'logs/runtime-script-started-at.txt').exists() else None,
    'lock_acquired_at': (ART/'logs/lock-acquired-at.txt').read_text().strip() if (ART/'logs/lock-acquired-at.txt').exists() else None,
    'host1_ready_at': (ART/'logs/host1-ready-at.txt').read_text().strip() if (ART/'logs/host1-ready-at.txt').exists() else None,
    'probe_basic_finished_at': (ART/'logs/probe-basic-finished-at.txt').read_text().strip() if (ART/'logs/probe-basic-finished-at.txt').exists() else None,
    'probe_lifecycle_finished_at': (ART/'logs/probe-lifecycle-main-finished-at.txt').read_text().strip() if (ART/'logs/probe-lifecycle-main-finished-at.txt').exists() else None,
    'postrestart_finished_at': (ART/'logs/probe-postrestart-finished-at.txt').read_text().strip() if (ART/'logs/probe-postrestart-finished-at.txt').exists() else None,
    'lock_released_at': (ART/'logs/lock-released-at.txt').read_text().strip() if (ART/'logs/lock-released-at.txt').exists() else None,
  },
  'visual_screenshot_status': 'not captured; lane evidence is exact static GPUI/TS mechanical comparison plus headless wire-protocol runtime when serialized runtime is available. No GUI screenshot claim is made.',
  'artifact_cleanup': 'temporary /tmp/dsh45-terminal-basic-lifecycle-host is removed after runtime when it launches; artifact contains scripts, text logs, JSON, and source excerpts only',
}
(ART/'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True) + '\n')
(ART/'static-analysis.json').write_text(json.dumps({'candidate': COMMIT, 'oracle': ORACLE, 'terminal_controller_diff_from_fleet44_candidate': 'empty for rust/crates/api/terminal-controller', 'defects': defects}, indent=2, sort_keys=True) + '\n')

lines = []
lines.append('# terminal-basic-lifecycle-residual validation evidence\n')
lines.append(f'- Candidate: `{COMMIT}`; source read via `git show` at that exact commit.\n')
lines.append(f'- Oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE}`.\n')
lines.append(f'- Binary manifest: built `{MANIFEST_BUILT_AT}`; sha256/size/mtime verification is `binary-verification.json`.\n')
if runtime_ran:
    lines.append('- Runtime: headless Host wire-protocol validation ran under `/tmp/dsh45-runtime-lock`.\n')
else:
    lines.append('- Runtime: not launched; the mandated shared lock remained owned by other fleet lanes (`logs/runtime-lock-wait.jsonl`). Fail is established by exact static evidence, so no stale binary was used.\n')
lines.append('\n## Runtime timeline\n\n')
for label, file in [('runtime script started','runtime-script-started-at.txt'),('lock acquired','lock-acquired-at.txt'),('Host 1 launch requested','host1-launch-requested-at.txt'),('Host 1 ready','host1-ready-at.txt'),('basic probe finished','probe-basic-finished-at.txt'),('attach-abort probe finished','probe-attach-abort-finished-at.txt'),('lifecycle probe finished','probe-lifecycle-main-finished-at.txt'),('Host 2 ready','host2-ready-at.txt'),('post-restart probe finished','probe-postrestart-finished-at.txt'),('lock released','lock-released-at.txt'),('runtime wait abandoned','runtime-wait-abandoned-at.txt')]:
    path = ART/'logs'/file
    if path.exists():
        lines.append(f'- {label}: `{path.read_text().strip()}`\n')
lines.append('\n## Runtime summary\n\n```json\n' + json.dumps(summary, indent=2, sort_keys=True) + '\n```\n')
lines.append('\n## Fixed/unchanged-passing findings\n')
for row in fixed:
    lines.append(f'- **{row[0]}** — {row[1]}: {row[2]}\n')
lines.append('\n## Current defects\n')
for defect in defects:
    lines.append(f"\n### {defect['id']} — {defect['title']}\n\n- Fleet44 overlap: {defect['fleet44_overlap']}\n- Severity/status: {defect['severity']} / {defect['status']}\n- Rust: {defect['rust']}\n- Oracle: {defect['oracle']}\n- Reproduction: {defect['reproduction']}\n")
lines.append('\n## Pass/fail matrix\n\n| Surface | Result | Evidence |\n|---|---|---|\n')
for row in matrix:
    lines.append('| ' + row['surface'].replace('|','/') + ' | ' + row['result'] + ' | ' + row['evidence'].replace('|','/') + ' |\n')
lines.append('\n## Commands and artifacts\n\nExact commands are in `commands.log`; exact source excerpts are in `static-source-extracts.txt`, `static-carrier-and-empty-state-extracts.txt`, `oracle-source-extracts.txt`, and grep/diff evidence files. Runtime scripts are `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, and `probe_lifecycle.py`. Runtime JSONL files are machine-readable evidence when present. No product source was edited, no branch switched, no commit/push/PR performed.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'result': str(ART/'result.json'), 'defects': len(defects), 'runtime_ran': runtime_ran, 'summary': summary}, indent=2, sort_keys=True))
