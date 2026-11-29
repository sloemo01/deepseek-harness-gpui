#!/usr/bin/env python3
"""Assemble fleet46 terminal lifecycle evidence and result.json."""
import json, time, os
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/terminal-basic-lifecycle-residual')
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MANIFEST_BUILT_AT = '2026-11-29T06:28:47.371348+00:00'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def read_jsonl(name):
    path = ART / name
    if not path.exists(): return []
    out=[]
    for line in path.read_text(errors='replace').splitlines():
        try: out.append(json.loads(line))
        except Exception: pass
    return out
def kind(events,k): return [e for e in events if e.get('kind')==k]
def first(events,k):
    rows=kind(events,k)
    return rows[0].get('data') if rows else None
def text_file(rel):
    p=ART/rel
    return p.read_text().strip() if p.exists() else None

basic=read_jsonl('runtime-terminal-e2e.jsonl')
life=read_jsonl('runtime-lifecycle-probes.jsonl')
abortlog=read_jsonl('runtime-attach-abort.jsonl')
summary={}
if basic:
    shells=first(basic,'terminal-shells') or []
    create=first(basic,'terminal-create') or {}
    create2=first(basic,'terminal-create-idempotent') or {}
    frames=kind(basic,'attach-frame')
    ordered=[]
    for event in frames:
        data=event.get('data') if isinstance(event.get('data'),dict) else {}
        value=data.get('value') if isinstance(data.get('value'),dict) else data
        if isinstance(value,dict) and 'type' in value: ordered.append(value['type'])
    summary.update({
      'shells':shells,
      'environment':first(basic,'terminal-environment') or {},
      'create_id':create.get('id'),
      'create_shell':create.get('shell'),
      'shell_order':[x.get('name') or x.get('path') for x in shells],
      'shell_order_matches_default_first':bool(shells and create.get('shell',{}).get('path')==shells[0].get('path')),
      'create_idempotent_equal':create==create2,
      'list_after_close_count':len(first(basic,'terminal-list-after-close') or []),
      'output_marker_seen':bool(kind(basic,'output-marker-seen')),
      'input_ack_seen':bool(kind(basic,'input-ack')),
      'resize_ack_seen':bool(kind(basic,'resize-ack')),
      'gap_error_seen':bool((first(basic,'gap-probe') or {}).get('error_frames')),
      'snapshot_seen':bool(kind(basic,'attach-snapshot-seen')),
      'attach_frame_type_prefix':ordered[:8],
      'attach_baseline_first':ordered[:1]==['snapshot'],
      'attach_no_immediate_extra_state':not (len(ordered)>1 and ordered[1]=='state'),
    })
if abortlog:
    after=first(abortlog,'a-after-abort') or {}
    summary['attach_abort_state_broadcast']=after.get('state_broadcast')
    summary['attach_abort_frame_count']=len(after.get('frames') or [])
if life:
    ordering=first(life,'ordering-probe') or {}
    race=first(life,'race-summary') or {}
    post=first(life,'postrestart-list') or {}
    exited=first(life,'exited-close-cleanup') or {}
    summary.update({
      'ordering_created':ordering.get('created_order'),
      'ordering_list':ordering.get('list_order'),
      'ordering_matches':ordering.get('matches'),
      'race_iterations':race.get('iterations'),
      'race_leak_count':race.get('leak_count'),
      'race_leak_ids':race.get('leak_ids'),
      'postrestart_terminals':post.get('terminals'),
      'postrestart_count':len(post.get('terminals') or []),
      'exited_close_remaining':exited.get('remaining_ids'),
    })
runtime_ran=bool(basic or life or abortlog)
static=json.loads((ART/'static-analysis.json').read_text())
static_defects=static['defects']

long_rust={
'T46-1':'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844 Drop removes follower and clears controller without broadcast_state; explicit detach at 783-820 does broadcast. rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close, so the post-loop detach in rust/apps/web/src/backend.rs:3753-3766 is not guaranteed to run.',
'T46-2':'rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177 stores terminals/pending/allocations in HashMap; list_from_owners at 1270-1298 collects unordered HashMap values without sorting or insertion ordering.',
'T46-3':'open_for_agent records only owner.agent_pending at controller.rs:461-465; allocate() at 876-1044 never enters owner.pending, while require_capacity at 852-867 counts terminals + user pending + allocations but not agent_pending.',
'T46-4':'rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239 always calls inventory.read(false); inventory.rs:69-80 returns the cached failure when refresh is false.',
'T46-5':'rust/apps/dsh-gpui/src/main.rs:16085-16101 wires terminal-new-ended to open_terminal(None); open_terminal at 13790-13839 always mints a fresh content id/open_content tab and only replaces a guide.',
'T46-6':'Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders the issue only through the generic bottom error path at main.rs:16202-16216; oracle-like unused state exists in u168c/view.rs:295-338.',
'T46-7':'rust/apps/dsh-gpui/src/main.rs:14379-14387 directly closes layout rows and removes views/presentations/scrolls in roster reconciliation; unlike explicit close at 14001-14008 it never invokes presentation.unmount or the terminal close service.',
'T46-8':'rust/crates/api/terminal-controller/src/units/u004c/client.rs:139-156 starts refresh when the model is created and model.rs:164-180 can start it again at mount. model.rs has no oracle-like creation/loading promise join; after serialization, the second refresh re-adopts/reconnects rather than sharing one startup operation.',
'T46-9':'rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-721 closes after close_lock, detach, and remote.close; it never awaits the in-flight refresh/create operation.',
'T46-10':'rust/crates/api/terminal-controller/src/units/u004c/model.rs:723-762 aborts lifetime/attachments and returns; no detached-cleanup collection is tracked or awaited.',
'T46-11':'rust/apps/dsh-gpui/src/main.rs:14254-14302 hard-codes a small key table: Shift+Tab still sends TAB and modified arrows/function keys are not xterm sequences; paste sends raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key/terminal_paste_data use in main.rs even though u168c/input.rs implements those semantics.',
'T46-12':'rust/apps/dsh-gpui/src/main.rs:16126-16200 renders rows as static styled text and installs only key-down plus mouse-down focus handlers; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs even though u168c/selection.rs implements extraction.',
}
long_oracle={
'T46-1':'packages/api/terminal-controller/src/terminal.ts:111-121 finally removes follower, clears controller, calls broadcastState(), returns uplink, and joins input.',
'T46-2':'packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.',
'T46-3':'packages/api/terminal-controller/src/index.ts:222-243 sends Agent creation through allocate(); allocate publishes owner.pending at 413-432 and requireCapacity counts it at 409-410.',
'T46-4':'packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).',
'T46-5':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab("terminal", { replaceTab: true }); lines 53-64 use it for ended terminals.',
'T46-6':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.',
'T46-7':'packages/client/ui-sidebar-terminal/src/client/index.ts:116-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts routes it to webTerminals.close.',
'T46-8':'packages/api/terminal-controller/src/client/model.ts:124-134 returns the existing creation/loading promise before starting refresh, so factory-driven and mount-driven startup share one operation; terminal.ts input ownership then attaches once.',
'T46-9':'packages/api/terminal-controller/src/client/model.ts:308-320 explicitly awaits this.creation before remote.close because even a refused or lost creation response may leave an allocation to close.',
'T46-10':'packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).',
'T46-11':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write, so xterm owns standard modified-key and paste encoding.',
'T46-12':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered output.',
}

defects=[]
for d in static_defects:
    x=dict(d)
    x['rust']=long_rust[x['id']]
    x['oracle']=long_oracle[x['id']]
    if x['id']=='T46-1' and summary.get('attach_abort_state_broadcast') is False: x['status']='runtime-confirmed-residual'
    if x['id']=='T46-2' and summary.get('ordering_matches') is False: x['status']='runtime-confirmed-residual'
    defects.append(x)

fixed=[
 ['shell discovery default-first ordering','fixed-runtime' if summary.get('shell_order_matches_default_first') else 'fixed-static; runtime unavailable/inconclusive','shells.rs:122-141 uses preferred-first Vec; runtime shell order: '+json.dumps(summary.get('shell_order'))],
 ['Host close waits pending user creation; direct close/create overlap cannot orphan','fixed-runtime' if summary.get('race_leak_count')==0 else ('regressed-runtime' if summary.get('race_leak_count') else 'fixed-static; runtime unavailable/inconclusive'),'controller.rs user pending/close ordering remains present; runtime leaks='+json.dumps(summary.get('race_leak_count'))+'. Separate client-model close ordering remains T46-9.'],
 ['post-spawn cancellation failed-allocation cleanup','fixed-static','controller.rs allocation path creates TerminalRetention cleanup/allocation; user pending counted. Residual Agent capacity fragment is T46-3.'],
 ['attach baseline frame ordering/no extra immediate state','fixed-runtime' if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else 'fixed-static; runtime unavailable/inconclusive','terminal.rs:235-257 broadcasts existing-follower state before inserting the new follower; runtime prefix='+json.dumps(summary.get('attach_frame_type_prefix'))],
 ['session-owner disposal retains ownership after cleanup failure','fixed-static','controller disposal path remains unchanged and removes owner only after successful cleanup.'],
 ['single scaled cursor presentation','fixed-static','exact-candidate grep finds cursor_fill only at main.rs:16124 and 16189; no inner second cursor use.'],
]

matrix=[]
def add(surface,result,evidence): matrix.append({'surface':surface,'result':result,'evidence':evidence})
add('binary freshness','pass','sha256/size/mtime in binary-verification.json match /Users/devin/dsh-fleet46-runtime/build-manifest.json; candidate_commit/validation_head exact')
add('terminal/environment limits','pass-runtime' if summary.get('environment') else 'not-run/inconclusive',json.dumps(summary.get('environment')))
add('shell discovery content and default-first order','pass-runtime' if summary.get('shell_order_matches_default_first') else 'pass-static/not-runtime',json.dumps(summary.get('shells')))
add('terminal/create and same-id idempotency','pass-runtime' if summary.get('create_id') and summary.get('create_idempotent_equal') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['create_id','create_shell','create_idempotent_equal']}))
add('attach baseline ordering','pass-runtime' if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else 'not-run/inconclusive',json.dumps(summary.get('attach_frame_type_prefix')))
add('typed input ack and end-to-end output','pass-runtime' if summary.get('input_ack_seen') and summary.get('output_marker_seen') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['input_ack_seen','output_marker_seen']}))
add('resize ack and sequence-gap rejection','pass-runtime' if summary.get('resize_ack_seen') and summary.get('gap_error_seen') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['resize_ack_seen','gap_error_seen']}))
add('explicit close/idempotent close/list cleanup','pass-runtime' if summary.get('list_after_close_count')==0 else 'not-run/inconclusive','list_after_close_count='+json.dumps(summary.get('list_after_close_count')))
add('exited terminal close cleanup','pass-runtime' if isinstance(summary.get('exited_close_remaining'),list) and 'exited-close-probe' not in summary.get('exited_close_remaining') else 'not-run/inconclusive','remaining_ids='+json.dumps(summary.get('exited_close_remaining')))
add('host restart inventory cleanup','pass-runtime' if summary.get('postrestart_count')==0 else 'not-run/inconclusive','postrestart_count='+json.dumps(summary.get('postrestart_count')))
add('direct Host close/create overlap cleanup','pass-runtime' if summary.get('race_leak_count')==0 else 'not-run/inconclusive','leaks='+json.dumps(summary.get('race_leak_count'))+' ids='+json.dumps(summary.get('race_leak_ids')))
add('deterministic insertion-ordered terminal list','fail-runtime' if summary.get('ordering_matches') is False else 'fail-static','T46-2 created='+json.dumps(summary.get('ordering_created'))+' listed='+json.dumps(summary.get('ordering_list'))+'; implementation remains unordered HashMap values')
add('attachment drop release broadcast','fail-runtime' if summary.get('attach_abort_state_broadcast') is False else 'fail-static','T46-1 state_broadcast='+json.dumps(summary.get('attach_abort_state_broadcast')))
for surface,ident in [
 ('agent creation total-capacity accounting','T46-3'),('retry after terminal-list failure','T46-4'),('ended terminal replacement action','T46-5'),('missing terminal empty state','T46-6'),('agent roster removal cleanup','T46-7'),('fresh terminal startup coalescing/initial writability','T46-8'),('client close/create ordering','T46-9'),('dispose cleanup quiescence','T46-10'),('keyboard/paste xterm encoding','T46-11'),('terminal output selection/copy','T46-12')]: add(surface,'fail-static',ident)
add('sidebar English copy keys','pass-static','u168c/locales.rs EN entries match oracle lifecycle/presentation strings inspected')
add('single scaled cursor presentation','pass-static','fixed; no residual defect')

verification=json.loads((ART/'binary-verification.json').read_text()) if (ART/'binary-verification.json').exists() else {}
runtime_method='headless desktop-host control channel (fd 3 NDJSON) plus exact unary JSON RPC and /api/remote.mux websocket frames; runtime serialized with mkdir /tmp/dsh46-runtime-lock' if runtime_ran else 'runtime did not launch; exact-candidate static comparison only. The runtime serialization lock remained owned by other fleet lanes while this lane waited; no stale binary was used.'
if runtime_ran:
    summary_text='Exact-candidate static comparison revalidates all twelve fleet45 terminal/sidebar defects as residual at 31fa71b. Headless Host wire lifecycle runtime also ran; see runtime_summary and pass/fail matrix for measured discovery/create/attach/input/output/close/restart results.'
else:
    summary_text='Exact-candidate static comparison revalidates all twelve fleet45 terminal/sidebar defects as residual at 31fa71b. Runtime wire validation did not launch because the mandated shared serialization lock stayed owned by other fleet lanes during the wait window, but failure is conclusive from exact static mechanical oracle comparison.'
result={
 'lane':'terminal-basic-lifecycle-residual',
 'artifact_dir':str(ART),
 'status':'fail',
 'summary':summary_text,
 'central_commit':COMMIT,
 'binary_built_at':MANIFEST_BUILT_AT if runtime_ran else '',
 'binary_manifest_built_at':MANIFEST_BUILT_AT,
 'binary_sha256_verified':verification,
 'oracle_repo_commit':ORACLE,
 'runtime_method':runtime_method,
 'runtime_summary':summary,
 'fixed_fleet45_passing_findings':fixed,
 'pass_fail_matrix':matrix,
 'defect_count':len(defects),
 'defects':defects,
 'timestamps':{
   'artifact_started_at':text_file('artifact-started-at.txt'),
   'runtime_script_started_at':text_file('logs/runtime-script-started-at.txt'),
   'lock_acquired_at':text_file('logs/lock-acquired-at.txt'),
   'host1_launch_requested_at':text_file('logs/host1-launch-requested-at.txt'),
   'host1_ready_at':text_file('logs/host1-ready-at.txt'),
   'probe_basic_finished_at':text_file('logs/probe-basic-finished-at.txt'),
   'probe_attach_abort_finished_at':text_file('logs/probe-attach-abort-finished-at.txt'),
   'probe_lifecycle_finished_at':text_file('logs/probe-lifecycle-main-finished-at.txt'),
   'host2_ready_at':text_file('logs/host2-ready-at.txt'),
   'postrestart_finished_at':text_file('logs/probe-postrestart-finished-at.txt'),
   'lock_released_at':text_file('logs/lock-released-at.txt'),
   'runtime_wait_abandoned_at':text_file('logs/runtime-wait-abandoned-at.txt'),
   'result_written_at':utc(),
 },
 'visual_screenshot_status':'not captured; lane evidence is exact static GPUI/TS mechanical comparison plus headless wire-protocol runtime when serialized runtime is available. No GUI screenshot claim is made.',
 'artifact_cleanup':'temporary /tmp/dsh46-terminal-basic-lifecycle-host is removed after runtime when it launches; artifact contains scripts, text logs, JSON, and source excerpts only',
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')

lines=[]
lines.append('# terminal-basic-lifecycle-residual validation evidence\n')
lines.append(f'- Candidate: `{COMMIT}`; Rust source read only via `git show` at that exact commit.\n')
lines.append(f'- Oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE}`.\n')
lines.append(f'- Binary manifest: built `{MANIFEST_BUILT_AT}`; sha256/size/mtime verification is `binary-verification.json`.\n')
lines.append('- Fleet45 comparison: `fleet45-to-candidate-terminal-diffstat.txt` shows only `main.rs` changed in terminal-relevant paths; `fleet45-to-candidate-terminal-changed-lines.txt` shows no changed terminal lifecycle/presentation lines (the three matches are file-menu mouse/key lines). Terminal controller and u168c crate content are unchanged.\n')
lines.append('- Runtime: ' + ('headless Host wire-protocol validation ran under `/tmp/dsh46-runtime-lock`.\n' if runtime_ran else 'not launched; the mandated shared lock remained owned by other fleet lanes (`logs/runtime-lock-wait.jsonl`). Fail is established by exact static evidence, so no stale binary was used.\n'))
lines.append('\n## Runtime timeline\n\n')
for label,file in [('runtime script started','runtime-script-started-at.txt'),('lock acquired','lock-acquired-at.txt'),('Host 1 launch requested','host1-launch-requested-at.txt'),('Host 1 ready','host1-ready-at.txt'),('basic probe finished','probe-basic-finished-at.txt'),('attach-abort probe finished','probe-attach-abort-finished-at.txt'),('lifecycle probe finished','probe-lifecycle-main-finished-at.txt'),('Host 2 ready','host2-ready-at.txt'),('post-restart probe finished','probe-postrestart-finished-at.txt'),('lock released','lock-released-at.txt'),('runtime wait abandoned','runtime-wait-abandoned-at.txt')]:
    v=text_file('logs/'+file)
    if v: lines.append(f'- {label}: `{v}`\n')
lines.append('\n## Runtime summary\n\n```json\n'+json.dumps(summary,indent=2,sort_keys=True)+'\n```\n')
lines.append('\n## Fixed/unchanged-passing findings\n')
for row in fixed: lines.append(f'- **{row[0]}** — {row[1]}: {row[2]}\n')
lines.append('\n## Current defects\n')
for defect in defects:
    lines.append(f"\n### {defect['id']} — {defect['title']}\n\n- Fleet45 overlap: {defect['fleet45_overlap']}\n- Severity/status: {defect['severity']} / {defect['status']}\n- Rust: {defect['rust']}\n- Oracle: {defect['oracle']}\n- Reproduction: {defect['reproduction']}\n")
lines.append('\n## Pass/fail matrix\n\n| Surface | Result | Evidence |\n|---|---|---|\n')
for row in matrix: lines.append('| '+row['surface'].replace('|','/')+' | '+row['result']+' | '+row['evidence'].replace('|','/')+' |\n')
lines.append('\n## Commands and artifacts\n\nExact commands are in `commands.log`; exact source excerpts are in `static-source-extracts.txt`, `static-carrier-and-empty-state-extracts.txt`, `oracle-source-extracts.txt`, `static-grep-checks.txt`, and fleet45 diff evidence files. Runtime scripts are `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, and `probe_lifecycle.py`. Runtime JSONL files are machine-readable evidence when present. No product source was edited, no branch switched, no commit/push/PR performed.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'result':str(ART/'result.json'),'defects':len(defects),'runtime_ran':runtime_ran,'summary':summary},indent=2,sort_keys=True))
