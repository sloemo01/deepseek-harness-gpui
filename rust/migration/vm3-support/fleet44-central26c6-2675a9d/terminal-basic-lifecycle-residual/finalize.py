#!/usr/bin/env python3
"""Assemble lane evidence and result.json from static checks plus runtime JSONL probes."""
import json, os, time
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/terminal-basic-lifecycle-residual')
COMMIT='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def read_jsonl(path):
    p=ART/path
    if not p.exists(): return []
    out=[]
    for line in p.read_text().splitlines():
        try: out.append(json.loads(line))
        except Exception: pass
    return out
def kind(events,k):
    return [e for e in events if e.get('kind')==k]
def first(events,k):
    rows=kind(events,k); return rows[0]['data'] if rows else None
basic=read_jsonl('runtime-terminal-e2e.jsonl')
life=read_jsonl('runtime-lifecycle-probes.jsonl')
abortlog=read_jsonl('runtime-attach-abort.jsonl')
summary={}
if basic:
    shells=first(basic,'terminal-shells') or []
    create=first(basic,'terminal-create') or {}
    create2=first(basic,'terminal-create-idempotent') or {}
    env=first(basic,'terminal-environment') or {}
    after=first(basic,'terminal-list-after-close') or []
    frames=kind(basic,'attach-frame')
    values=[f.get('data',{}).get('value') for f in frames]
    # Events log shape is {kind,data: frame}; support both direct and nested shapes defensively.
    if not values or values[0] is None: values=[f.get('value') for f in frames]
    summary['shells']=shells
    summary['environment']=env
    summary['create_id']=create.get('id')
    summary['create_shell']=create.get('shell')
    summary['shell_order']=[x.get('name') or x.get('path') for x in shells]
    summary['shell_order_matches_default_first']=bool(shells and create.get('shell',{}).get('path')==shells[0].get('path'))
    summary['create_idempotent_equal']=create==create2
    summary['list_after_close_count']=len(after)
    summary['output_marker_seen']=bool(kind(basic,'output-marker-seen'))
    summary['input_ack_seen']=bool(kind(basic,'input-ack'))
    summary['resize_ack_seen']=bool(kind(basic,'resize-ack'))
    summary['gap_error_seen']=bool((first(basic,'gap-probe') or {}).get('error_frames'))
    snap_events=kind(basic,'attach-snapshot-seen')
    summary['snapshot_seen']=bool(snap_events)
    # Exact attach parity probe: baseline must be the first frame; no state frame should precede the first ack/output.
    ordered=[]
    for e in frames:
        v=(e.get('data') or {}).get('value') if isinstance(e.get('data'),dict) else None
        if v is None and isinstance(e.get('data'),dict): v=e.get('data')
        if isinstance(v,dict) and 'type' in v: ordered.append(v.get('type'))
    summary['attach_frame_type_prefix']=ordered[:8]
    summary['attach_baseline_first']=ordered[:1]==['snapshot']
    summary['attach_no_immediate_extra_state']=not (len(ordered)>1 and ordered[1]=='state')
if abortlog:
    after=first(abortlog,'a-after-abort') or {}
    summary['attach_abort_state_broadcast']=after.get('state_broadcast')
    summary['attach_abort_frame_count']=len(after.get('frames') or [])
if life:
    ordering=first(life,'ordering-probe') or {}
    race=first(life,'race-summary') or {}
    post=first(life,'postrestart-list') or {}
    exited=first(life,'exited-close-cleanup') or {}
    summary['ordering_created']=ordering.get('created_order')
    summary['ordering_list']=ordering.get('list_order')
    summary['ordering_matches']=ordering.get('matches')
    summary['race_iterations']=race.get('iterations')
    summary['race_leak_count']=race.get('leak_count')
    summary['race_leak_ids']=race.get('leak_ids')
    summary['postrestart_terminals']=post.get('terminals')
    summary['postrestart_count']=len(post.get('terminals') or [])
    summary['exited_close_remaining']=exited.get('remaining_ids')
# Static oracle/candidate verdicts, with fleet40 overlap classification.
defects=[
 {"id":"T44-1","severity":"minor","fleet40_overlap":"residual (terminal-basic D5; partially changed because explicit detach now broadcasts)","title":"Abrupt attachment drop still clears controller without broadcasting control release","rust":"rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844 Drop removes follower/controller but never calls broadcast_state; normal detach at 783-820 does broadcast. rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels then aborts the pump on socket close, so the backend post-loop detach at rust/apps/web/src/backend.rs:3735-3748 is not guaranteed to run.","oracle":"packages/api/terminal-controller/src/terminal.ts:111-121 finally always removes the follower, clears controller, broadcastState(), returns uplink, and joins input.","reproduction":"Attach follower A, attach follower B (B takes input control), then abruptly close B's websocket/TCP carrier without a logical cancel. The mux aborts B's pump; A should receive the oracle-mandated state release frame but does not when Drop is the only cleanup path.","status":"runtime-confirmed" if summary.get('attach_abort_state_broadcast') is False else "static-exact"},
 {"id":"T44-2","severity":"minor","fleet40_overlap":"residual (terminal-basic D6 / terminal-lifecycle TL-D9)","title":"Host terminal list/watch order remains nondeterministic HashMap iteration","rust":"rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177 stores terminals in HashMap; list_from_owners at 1282-1298 collects unordered values and allocations.","oracle":"packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.","reproduction":"Create terminals order-a, order-b, order-c in one Session and inspect terminal/list or terminal/watch order.","status":"runtime-confirmed" if summary.get('ordering_matches') is False else "static-exact"},
 {"id":"T44-3","severity":"major","fleet40_overlap":"changed/residual fragment of terminal-lifecycle TL-D2 (user-create pending and failed allocation cleanup are now fixed)","title":"In-flight Agent terminal creations are still omitted from total Session terminal capacity","rust":"open_for_agent records only owner.agent_pending at controller.rs:461-465 and allocate() never enters owner.pending for Agent creations; require_capacity at 852-867 counts terminals + user pending + allocations but not agent_pending.","oracle":"packages/api/terminal-controller/src/index.ts:222-243 sends every Agent creation through allocate(); allocate publishes owner.pending at 413-432, and requireCapacity at 409-410 counts pending plus terminals plus allocations.","reproduction":"With seven retained terminals (default maxTerminals=8), start two concurrent Agent terminal opens. Both can pass the total-capacity check before either commits because agent_pending is excluded, yielding nine retained terminals.","status":"static-exact"},
 {"id":"T44-4","severity":"major","fleet40_overlap":"residual (terminal-lifecycle TL-D4)","title":"Retry after terminal-list failure reuses the cached failure","rust":"rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239 always calls inventory.read(false); inventory.rs:75-80 returns cached failure when refresh is false.","oracle":"packages/api/terminal-controller/src/client/model.ts:128-134 computes retry from a non-idle phase and passes it to inventory.read(retry).","reproduction":"Open/restore an existing-terminal tab while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.","status":"static-exact"},
 {"id":"T44-5","severity":"major","fleet40_overlap":"residual (terminal-lifecycle TL-D5)","title":"New terminal after exit/closure opens an additional tab instead of replacing the ended tab","rust":"rust/apps/dsh-gpui/src/main.rs:15728-15744 wires terminal-new-ended to open_terminal(None); open_terminal at 13433-13482 always mints a fresh content id/open_content tab and only replaces a guide.","oracle":"packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates the New terminal action with openTab('terminal', { replaceTab: true }) and lines 53-64 use it for ended terminals.","reproduction":"Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and an additional terminal tab accumulates.","status":"static-exact"},
 {"id":"T44-6","severity":"major","fleet40_overlap":"residual (terminal-lifecycle TL-D6)","title":"Missing-terminal empty state and in-place replacement action are absent from the GPUI body","rust":"candidate main.rs has no missingTerminal/terminal-new-missing match (static-grep-checks.txt); missingTerminal is rendered only through the generic bottom error path at main.rs:15845-15858. The generic u168c empty state at view.rs:263-302 is not wired into main.rs.","oracle":"packages/client/ui-sidebar-terminal/src/client/terminal.tsx:36-45 returns a centered icon, missingTerminal message, and New terminal button before rendering the screen.","reproduction":"Restore or bind a sidebar tab to a terminal the Host no longer retains; observe a blank/normal terminal body plus bottom error rather than the dedicated empty state.","status":"static-exact"},
 {"id":"T44-7","severity":"major","fleet40_overlap":"residual (terminal-lifecycle TL-D7)","title":"Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted","rust":"rust/apps/dsh-gpui/src/main.rs:14022-14029 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (terminal.rs:251-267).","oracle":"packages/client/ui-sidebar-terminal/src/client/index.ts:116-125 closes ended agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.","reproduction":"Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.","status":"static-exact"},
]
# Fixed fleet40 rows and current runtime/static pass matrix.
fixed=[
 ["shell discovery default-first ordering","fixed" if summary.get('shell_order_matches_default_first') else "fixed-static; runtime unavailable/inconclusive","fleet40 D1. Candidate shells.rs:128-141 uses preferred-first Vec; runtime shell order: "+json.dumps(summary.get('shell_order'))],
 ["close waits pending user creation; close/create overlap cannot orphan","fixed" if summary.get('race_leak_count')==0 else ("regressed" if summary.get('race_leak_count') else "fixed-static; runtime unavailable/inconclusive"),"fleet40 D2/TL-D1. controller.rs:344-399 tracks pending and 582-592 waits; runtime leaks="+json.dumps(summary.get('race_leak_count'))],
 ["post-spawn cancellation failed-allocation cleanup","fixed-static","fleet40 D3/TL-D2 main spawn-cancellation path. controller.rs:894-980 now creates TerminalRetention cleanup/allocation; user pending counted. Residual Agent capacity fragment is T44-3."],
 ["attach baseline frame ordering/no extra immediate state","fixed" if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else "fixed-static; runtime unavailable/inconclusive","fleet40 D4. terminal.rs:235-257 broadcast_state before followers.insert; runtime prefix="+json.dumps(summary.get('attach_frame_type_prefix'))],
 ["session-owner disposal retains ownership after cleanup failure","fixed-static","fleet40 TL-D3. controller.rs:726-801 now disposes first and removes owner only when errors are empty."],
 ["single scaled cursor presentation","fixed-static","fleet40 TL-D8. candidate main.rs has one cursor_fill use at 15767-15833 and scaled terminal_cell_width/line_height; static grep found no inner second cursor."],
]
matrix=[]
def add(surface,result,evidence): matrix.append({"surface":surface,"result":result,"evidence":evidence})
add('binary freshness','pass','sha256 values in binary-sha256.txt match build-manifest-copy.json exactly; candidate_commit/validation_head are correct')
add('terminal/environment limits','pass-runtime' if summary.get('environment') else 'not-run',json.dumps(summary.get('environment')))
add('shell discovery content and default-first order','pass-runtime' if summary.get('shell_order_matches_default_first') else 'pass-static/not-runtime',json.dumps(summary.get('shells')))
add('terminal/create and same-id idempotency','pass-runtime' if summary.get('create_id') and summary.get('create_idempotent_equal') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['create_id','create_shell','create_idempotent_equal']}))
add('attach baseline ordering','pass-runtime' if summary.get('attach_baseline_first') and summary.get('attach_no_immediate_extra_state') else 'not-run/inconclusive',json.dumps(summary.get('attach_frame_type_prefix')))
add('typed input ack and end-to-end output','pass-runtime' if summary.get('input_ack_seen') and summary.get('output_marker_seen') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['input_ack_seen','output_marker_seen']}))
add('resize ack and sequence-gap rejection','pass-runtime' if summary.get('resize_ack_seen') and summary.get('gap_error_seen') else 'not-run/inconclusive',json.dumps({k:summary.get(k) for k in ['resize_ack_seen','gap_error_seen']}))
add('explicit close/idempotent close/list cleanup','pass-runtime' if summary.get('list_after_close_count')==0 else 'not-run/inconclusive','list_after_close_count='+json.dumps(summary.get('list_after_close_count')))
add('exited terminal close cleanup','pass-runtime' if isinstance(summary.get('exited_close_remaining'),list) and 'exited-close-probe' not in summary.get('exited_close_remaining') else 'not-run/inconclusive','remaining_ids='+json.dumps(summary.get('exited_close_remaining'))+'; exited-close-probe absent')
add('host restart inventory cleanup','pass-runtime' if summary.get('postrestart_count')==0 else 'not-run/inconclusive','postrestart_count='+json.dumps(summary.get('postrestart_count')))
add('close/create overlap cleanup','pass-runtime' if summary.get('race_leak_count')==0 else 'not-run/inconclusive','leaks='+json.dumps(summary.get('race_leak_count'))+' ids='+json.dumps(summary.get('race_leak_ids')))
add('deterministic insertion-ordered terminal list','fail-runtime' if summary.get('ordering_matches') is False else 'fail-static','T44-2 created='+json.dumps(summary.get('ordering_created'))+' listed='+json.dumps(summary.get('ordering_list'))+'; this runtime sample coincidentally matched, but candidate still uses unordered HashMap values rather than insertion order')
add('attachment drop release broadcast','fail-runtime' if summary.get('attach_abort_state_broadcast') is False else 'fail-static','T44-1 state_broadcast='+json.dumps(summary.get('attach_abort_state_broadcast')))
add('agent creation total-capacity accounting','fail-static','T44-3')
add('retry after terminal-list failure','fail-static','T44-4')
add('ended terminal replacement action','fail-static','T44-5')
add('missing terminal empty state','fail-static','T44-6')
add('agent roster removal cleanup','fail-static','T44-7')
add('sidebar English copy keys','pass-static','u168c/locales.rs EN entries match oracle locales.ts:32-52 for lifecycle/presentation strings')
add('single scaled cursor presentation','pass-static','fixed; no residual defect')
runtime_ran=bool(basic or life or abortlog)
result={
 "lane":"terminal-basic-lifecycle-residual",
 "status":"fail",
 "summary":"Runtime basic terminal lifecycle mostly passes and six fleet40 findings are fixed, but seven defects remain: runtime-confirmed attachment-drop missing release broadcast; static exact unordered roster, Agent capacity, retry, ended-tab replacement, missing-terminal empty state, and roster-removal cleanup defects.",
 "central_commit":COMMIT,
 "binary_built_at":"2026-11-29T05:19:43.209565+00:00" if runtime_ran else "",
 "binary_sha256_verified":{
   "dsh":"a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53",
   "dsh_mtime_utc":"2026-11-29T05:19:42.987199Z",
   "dsh_gpui":"da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8",
   "dsh_gpui_mtime_utc":"2026-11-29T05:19:43.028807Z",
   "note":"sha256, size, and exact mtime epoch matched /Users/devin/dsh-fleet44-runtime/build-manifest.json; initial sha256/mtime check at 2026-11-29T05:20:35Z preceded Host launch at 2026-11-29T05:31:52Z; only /Users/devin/dsh-fleet44-runtime/dsh was executed. See binary-verification.json."
 },
 "oracle_repo_commit":"4b399c39a6d1479cd84ca591b4d7c88e24d38a96",
 "runtime_method":"headless desktop-host control channel (fd 3 NDJSON) plus exact unary JSON RPC and /api/remote.mux websocket frames; runtime serialized with mkdir /tmp/dsh44-runtime-lock" if runtime_ran else "runtime did not run; static exact-candidate comparison only",
 "runtime_summary":summary,
 "fixed_fleet40_findings":fixed,
 "pass_fail_matrix":matrix,
 "defect_count":len(defects),
 "defects":defects,
 "timestamps":{
   "result_written_at":utc(),
   "artifact_started_at":(ART/'artifact-started-at.txt').read_text().strip() if (ART/'artifact-started-at.txt').exists() else None,
   "lock_acquired_at":(ART/'logs/lock-acquired-at.txt').read_text().strip() if (ART/'logs/lock-acquired-at.txt').exists() else None,
   "host1_ready_at":(ART/'logs/host1-ready-at.txt').read_text().strip() if (ART/'logs/host1-ready-at.txt').exists() else None,
   "probe_basic_finished_at":(ART/'logs/probe-basic-finished-at.txt').read_text().strip() if (ART/'logs/probe-basic-finished-at.txt').exists() else None,
   "probe_lifecycle_finished_at":(ART/'logs/probe-lifecycle-main-finished-at.txt').read_text().strip() if (ART/'logs/probe-lifecycle-main-finished-at.txt').exists() else None,
   "postrestart_finished_at":(ART/'logs/probe-postrestart-finished-at.txt').read_text().strip() if (ART/'logs/probe-postrestart-finished-at.txt').exists() else None,
   "lock_released_at":(ART/'logs/lock-released-at.txt').read_text().strip() if (ART/'logs/lock-released-at.txt').exists() else None,
 },
 "visual_screenshot_status":"not captured; lane evidence is exact static GPUI/TS mechanical comparison plus headless wire-protocol runtime. No GUI screenshot claim is made.",
 "artifact_cleanup":"temporary /tmp/dsh44-terminal-basic-lifecycle-host is removed after runtime; artifact contains scripts, text logs, JSON, and source excerpts only",
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+"\n")
# concise human evidence
lines=[]
lines.append('# terminal-basic-lifecycle-residual validation evidence\n')
lines.append(f'- Candidate: `{COMMIT}`; source read via `git show` at that exact commit.\n')
lines.append('- Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.\n')
lines.append('- Binary manifest: built `2026-11-29T05:19:43.209565+00:00`; sha256, size, and exact mtime epoch matched (`binary-verification.json`). Initial verification at `2026-11-29T05:20:35Z` preceded Host launch (`prelaunch-verification-note.txt`).\n')
lines.append('\n## Runtime timeline\n\n')
for label,file in [('lock acquired','lock-acquired-at.txt'),('Host 1 launch requested','host1-launch-requested-at.txt'),('Host 1 ready','host1-ready-at.txt'),('basic probe finished','probe-basic-finished-at.txt'),('attach-abort probe finished','probe-attach-abort-finished-at.txt'),('lifecycle probe finished','probe-lifecycle-main-finished-at.txt'),('Host 2 ready','host2-ready-at.txt'),('post-restart probe finished','probe-postrestart-finished-at.txt'),('lock released','lock-released-at.txt')]:
    p=ART/'logs'/file
    if p.exists(): lines.append(f'- {label}: `{p.read_text().strip()}`\n')
lines.append('\n## Runtime summary\n\n```json\n'+json.dumps(summary,indent=2,sort_keys=True)+'\n```\n')
lines.append('\n## Fixed fleet40 findings\n')
for row in fixed: lines.append(f'- **{row[0]}** — {row[1]}: {row[2]}\n')
lines.append('\n## Current defects\n')
for d in defects:
    lines.append(f"\n### {d['id']} — {d['title']}\n\n- Fleet40 overlap: {d['fleet40_overlap']}\n- Severity/status: {d['severity']} / {d['status']}\n- Rust: {d['rust']}\n- Oracle: {d['oracle']}\n- Reproduction: {d['reproduction']}\n")
lines.append('\n## Pass/fail matrix\n\n| Surface | Result | Evidence |\n|---|---|---|\n')
for row in matrix: lines.append('| '+row['surface'].replace('|','/')+' | '+row['result']+' | '+row['evidence'].replace('|','/')+' |\n')
lines.append('\n## Commands and artifacts\n\nExact commands are in `commands.log`; exact source excerpts in `static-source-extracts.txt`; runtime scripts are `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, and `probe_lifecycle.py`. Runtime JSONL files are machine-readable evidence. No product source was edited, no branch switched, no commit/push/PR performed.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'result':str(ART/'result.json'),'defects':len(defects),'runtime_ran':runtime_ran,'summary':summary},indent=2))
