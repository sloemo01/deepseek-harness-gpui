#!/usr/bin/env python3
import datetime, json, pathlib, re

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/double-escape-cancel-residual')
COMMIT = '95f4830e7a686e3877023d3e25579d64674e42f2'
ORACLE_HEAD = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

def read_json(name, default):
    try:
        return json.loads((ART / name).read_text())
    except Exception:
        return default

def read_actions():
    rows = []
    try:
        for line in (ART / 'runtime-actions.jsonl').read_text().splitlines():
            try:
                rows.append(json.loads(line))
            except Exception:
                pass
    except Exception:
        pass
    return rows

static = read_json('static-checks.json', {})
comparison = read_json('fleet45-comparison.json', {})
binver = read_json('binary-verification.json', {})
runtime_status = read_json('runtime-status.json', {})
trace = read_json('stop-trace-summary.json', {})
session = read_json('session-analysis.json', {})
actions = read_actions()

launch_rows = [r for r in actions if r.get('action') == 'launch']
shot_rows = [r for r in actions if r.get('action') == 'screenshot']
lock_acquired = any(r.get('action') == 'lock_acquired' for r in actions)
process_launched = bool(launch_rows)
runtime_complete = runtime_status.get('runtime_status') == 'completed'

press_rows = []
for line in trace.get('lines', []):
    m = re.search(r'stop press session=.* cancelled=(true|false)', line)
    if m:
        press_rows.append(m.group(1) == 'true')

timing_observed = press_rows[:3]
timing_pass = timing_observed == [False, False, True]
pointer_observed = press_rows[3:5]
pointer_residual_confirmed = len(pointer_observed) >= 2 and pointer_observed[1] is True
pointer_oracle_correct = len(pointer_observed) >= 2 and pointer_observed[1] is False

matrix = [
    {'check':'production first/second Escape cancellation path exists','status':'pass_static','evidence':'main.rs:9520-9664 resolves a live target, stop_sequence.rs:83-128 presses/cancels, main.rs:9633-9644 enqueues session/cancel-request.'},
    {'check':'default stop interval is 500 ms','status':'pass_static','evidence':'main.rs:1831-1835 validates 1..=2147483646 and falls back to 500; main.rs:5972 initializes atomic 500.'},
    {'check':'inclusive endpoint and expiry behavior','status':'pass_static','evidence':'stop_sequence.rs:101 uses now <= deadline; stop_sequence.rs:124 expires at interval+1; timer generation guard at stop_sequence.rs:69-75.'},
    {'check':'volatile stopSequenceMs reread','status':'pass_static','evidence':'main.rs:7570-7574 syncs Host setting into atomic; constructor reads atomic at main.rs:6134-6136; stop_sequence.rs:84 invokes closure per press.'},
    {'check':'session/turn/generation/region identity comparison','status':'partial_fail','evidence':'stop_sequence.rs:97-101 compares all four stored fields, but production region is scalar 1/2 at main.rs:9645-9653 rather than oracle Element identity, and lifecycle invalidation watchers are absent.'},
    {'check':'non-Escape local key input resets the armed sequence','status':'fail','evidence':'oracle stop-shortcut.ts:34 resets whenever gesture.code is not Escape; candidate main.rs:9316-9378 routes non-Escape keys to shortcut dispatch without stop_sequence.reset.'},
    {'check':'pointer/focus/blur/composition/modal-mutation reset','status':'fail','evidence':'main.rs:20832-20838 pointer capture has no reset; reset call sites are only main.rs:9545,9553,9575,9628; constructor release closure is empty at main.rs:6134-6137.'},
    {'check':'stats/usage popover Escape close resets armed sequence','status':'fail','evidence':'main.rs:9580-9585 closes stats/usage popover and returns without stop_sequence.reset.'},
    {'check':'Conversation target/region containment','status':'fail','evidence':'main.rs:9587-9614 always resolves active runtime session; no data-conversation-session/data-conversation-region or native hit-test ownership equivalent; oracle stop-shortcut.ts:37-44 requires containment.'},
    {'check':'modal/menu/defaultPrevented/local-control gating','status':'fail','evidence':'main.rs:20830 capture registration routes Escape at main.rs:9334-9336 and stops propagation at main.rs:9663; input_bar.rs:843-851 child menu handler is preempted; no defaultPrevented equivalent.'},
    {'check':'pending approval/question interaction blocks and invalidates cancellation','status':'fail','evidence':'oracle stop-shortcut.ts:48-50,58-62 uses uiSession.pendingInteractions and subscriptions; candidate main.rs:9591-9600 instead inspects inbox.next_step user-source queue rows.'},
    {'check':'repeat/composition/modifier/terminal gating','status':'pass_static_partial','evidence':'main.rs:9526-9578 explicitly filters held/composition/modifiers/modal and terminal region, subject to capture/target defects.'},
    {'check':'keyboard cancellation uses same scoped cancellation as Stop button','status':'pass_static','evidence':'double Escape host event reaches cancel_active_session; Stop button calls stop_composer then same cancel_active_session at main.rs:13815-13820; generation checked at main.rs:13778-13784.'},
    {'check':'response.stop fixed registration and Esc Esc reference','status':'fail','evidence':'apply.rs:394-406 is a dead helper; shortcuts.rs:249-266 registers only ui::fixed_commands; fixed.rs:27-52 contains only move/select/dismiss.'},
    {'check':'lower-level cancellation failure records promptError op stop','status':'pass_static','evidence':'rust/crates/api/session-controller/src/units/u003/session.rs:625-630.'},
    {'check':'cancellation failure composer toast surface','status':'fail','evidence':'main.rs:19205 hardcodes toast None; main.rs has no prompt_error reference; failure written to runtime.error at main.rs:13803-13806.'},
    {'check':'fresh binary manifest and sha256 verification','status':'pass' if binver.get('fresh') or binver.get('exact_commit_matches') else 'fail','evidence':'binary-verification.json; manifest built_at '+str(binver.get('manifest_built_at') or binver.get('manifest',{}).get('built_at'))},
]

if lock_acquired:
    matrix.append({'check':'runtime serialization lock acquisition and process launch','status':'pass' if process_launched else 'fail','evidence':'runtime-actions.jsonl records lock_acquired and launch' if process_launched else 'lock acquired but no launch row'})
else:
    matrix.append({'check':'runtime serialization lock acquisition and process launch','status':'blocked','evidence':'/tmp/dsh48-runtime-lock remained owned by other lanes; lock was never stolen or removed'})

if runtime_complete:
    matrix.append({'check':'live stream timing: first press, expired second press, quick third press','status':'pass_runtime' if timing_pass else 'fail_runtime','evidence':'observed cancelled booleans '+repr(timing_observed)+'; expected [False, False, True] under 500 ms default'})
    if len(pointer_observed) >= 2:
        status = 'fail_runtime_residual_confirmed' if pointer_residual_confirmed else ('pass_runtime' if pointer_oracle_correct else 'fail_runtime')
        matrix.append({'check':'pointerdown between presses resets armed first Escape','status':status,'evidence':'post-timing cancelled booleans '+repr(pointer_observed)+'; oracle expects second post-click press to be only a new first press (false)'})
    else:
        matrix.append({'check':'pointerdown between presses resets armed first Escape','status':'inconclusive_runtime','evidence':'fewer than two post-timing press rows observed'})
    cancels = trace.get('cancel_invocations', 0)
    accepted = trace.get('cancel_accepted', 0)
    matrix.append({'check':'matched double Escape invokes scoped cancellation','status':'pass_runtime' if cancels >= 1 and accepted >= 1 else 'fail_runtime','evidence':f'stop trace cancel_invocations={cancels}, cancel_accepted={accepted}; session analysis turn_end_reasons={session.get("turn_end_reasons", [])}'})
elif process_launched:
    matrix.append({'check':'live runtime measurement completion','status':'fail' if runtime_status.get('runtime_status') == 'exception' else 'incomplete','evidence':'runtime-status.json: '+json.dumps(runtime_status, sort_keys=True)})
else:
    matrix.append({'check':'live runtime measurement completion','status':'blocked','evidence':'no process launched; static exact-source verdict remains decisive'})

(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True))

defects = [
    {'id':'R1','classification':'residual','severity':'major','title':'Non-Escape input, pointer, focus, blur, composition, modal, lifecycle, and popover-close invalidation do not reset an armed first Escape','reproduction':'During a live stream with composer focus, press Escape once, click inside the composer or type any ordinary non-Escape key within 500 ms, then press Escape again within the original interval. Oracle reset makes the final key only a new first press; GPUI keeps the first press armed and cancels. The stats/usage popover Escape path also closes without reset.','oracle_evidence':['packages/client/shortcuts/src/client/dom.ts:37-62','packages/client/shortcuts/src/client/dom.ts:95-101','packages/client/shortcuts/src/client/dom.ts:149-155','packages/client/ui-conversation/src/client/stop-shortcut.ts:31-36','packages/client/ui-conversation/src/client/stop-shortcut.ts:58-62'],'rust_evidence':['rust/apps/dsh-gpui/src/main.rs:6134-6137 empty release closure','rust/apps/dsh-gpui/src/main.rs:9316-9378 non-Escape path never calls stop_sequence.reset','rust/apps/dsh-gpui/src/main.rs:9580-9585 stats/usage popover close omits reset','rust/apps/dsh-gpui/src/main.rs:20832-20838 capture_any_mouse_down never calls stop_sequence.reset','rust/apps/dsh-gpui/src/main.rs:9545,9553,9575,9628 are the only reset call sites']},
    {'id':'R2','classification':'residual','severity':'major','title':'Escape cancellation is accepted from non-Conversation page/shell focus and region identity is overbroad','reproduction':'During a live stream, focus a sidebar/session-list or other shell control outside the Conversation and press Escape twice quickly. Oracle rejects because the target is outside data-conversation-session/data-conversation-region; GPUI uses the active session and matching scalar region 2, so it can cancel.','oracle_evidence':['packages/client/ui-conversation/src/client/stop-shortcut.ts:37-44','packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:96-110,152-164'],'rust_evidence':['rust/apps/dsh-gpui/src/main.rs:9289-9300 non-terminal/non-editable focus defaults to Page','rust/apps/dsh-gpui/src/main.rs:9550-9555 rejects only Terminal','rust/apps/dsh-gpui/src/main.rs:9587-9614 always resolves the active runtime session without conversation containment','rust/apps/dsh-gpui/src/main.rs:9645-9653 maps region to scalar 1 or 2']},
    {'id':'R3','classification':'residual','severity':'major','title':'Root capture routing preempts local menu/defaultPrevented arbitration','reproduction':'During a live stream, open the composer slash/reference menu and press Escape twice quickly. Oracle local/menu handling consumes/prevents the first Escape, so no cancellation; GPUI capture handles both keys before the menu child handler and can arm/cancel.','oracle_evidence':['packages/client/shortcuts/src/client/dom.ts:64-100','packages/client/ui-conversation/src/client/stop-shortcut.ts:34-36','packages/client/ui-conversation/src/client/input/editor/keymap.ts:299-307'],'rust_evidence':['rust/apps/dsh-gpui/src/main.rs:20830 installs capture_key_down(Self::shortcut_key_down)','rust/apps/dsh-gpui/src/main.rs:9334-9336 routes Escape immediately in capture','rust/apps/dsh-gpui/src/main.rs:9663 stops propagation after valid target handling','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:843-851 composer menu Escape handling is only a child key handler','rust/apps/dsh-gpui/src/main.rs:9511-9518 surface guard omits composer command/reference menus']},
    {'id':'R6','classification':'residual','severity':'major','title':'Approval/question pending-interaction eligibility uses inbox user-queue rows instead of the uiSession pending-interaction service','reproduction':'During a live stream, press Escape once, have an approval or user question appear and then be answered within the interval, then press Escape again while the same turn is still running. Oracle invalidates the first press; GPUI never models that pending interaction and can cancel. Double Escape while the approval/question is pending is likewise not blocked by the correct source.','oracle_evidence':['packages/client/ui-conversation/src/client/stop-shortcut.ts:48-50','packages/client/ui-session/src/client/index.ts:284-294,398-417','packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:124-139'],'rust_evidence':['rust/apps/dsh-gpui/src/main.rs:9591-9600 pending_interaction means inbox.next_step user-source rows','rust/crates/client/ui-conversation/src/units/u121b/hub.rs:143-151 is_user_source is only a queued-message source predicate']},
    {'id':'R4','classification':'residual','severity':'minor','title':'Fixed response.stop registration and Esc Esc shortcut reference remain absent','reproduction':'Open shortcut reference/conflict metadata or inspect Stop control shortcut metadata while streaming. Oracle publishes response.stop with Esc Esc; GPUI never registers it.','oracle_evidence':['packages/client/ui-conversation/src/client/apply.ts:289-296'],'rust_evidence':['rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406 dead fixed_stop_shortcut()','rust/apps/dsh-gpui/src/shortcuts.rs:249-266 production registry registers only ui::fixed_commands(locale)','rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52 contains only fixed.move/fixed.select/fixed.dismiss']},
    {'id':'R5','classification':'residual','severity':'major','title':'Cancellation failure is not surfaced in the oracle composer toast slot','reproduction':'Force session cancellation or subagent interruption failure while streaming, then use Stop or double-Escape. Oracle composer toast shows message plus code; GPUI leaves composer toast absent and routes failure to runtime.error/transcript presentation.','oracle_evidence':['packages/api/session-controller/src/client/sessions/session.ts:371-388','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141'],'rust_evidence':['rust/crates/api/session-controller/src/units/u003/session.rs:625-630 lower layer records prompt_error op stop','rust/apps/dsh-gpui/src/main.rs:19205 hardcodes InputBarFacts toast: None','rust/apps/dsh-gpui/src/main.rs:13803-13806 writes failure to runtime.error; main.rs has no prompt_error reference']},
]

block_ids = comparison.get('main_relevant_blocks', {})
identical_blocks = [k for k,v in block_ids.items() if v.get('identical')]
identical_files = [k for k,v in comparison.get('files', {}).items() if v.get('identical')]

built_at = ''
if process_launched:
    built_at = (binver.get('manifest_built_at') or binver.get('manifest',{}).get('built_at') or '')

runtime_summary = {
    'binary_built_at': binver.get('manifest_built_at') or binver.get('manifest',{}).get('built_at'),
    'binary_verified': bool(binver.get('fresh') or binver.get('exact_commit_matches')),
    'binary_verified_at': binver.get('verified_at'),
    'manifest_candidate_commit': binver.get('manifest_candidate_commit') or binver.get('manifest',{}).get('candidate_commit'),
    'lock_acquired': lock_acquired,
    'process_launched': process_launched,
    'launched_at': launch_rows[0].get('launch_utc') if launch_rows else '',
    'screenshot_count': len(shot_rows),
    'first_screenshot_at': shot_rows[0].get('utc') if shot_rows else '',
    'last_screenshot_at': shot_rows[-1].get('utc') if shot_rows else '',
    'runtime_status': runtime_status.get('runtime_status', 'blocked_lock_contention' if not lock_acquired else 'incomplete'),
    'press_cancelled_booleans': press_rows,
    'timing_observed_first_three': timing_observed,
    'pointer_probe_observed': pointer_observed,
    'stop_trace_counts': {k:v for k,v in trace.items() if k != 'lines'},
    'session_analysis': session,
}

status = 'fail'
summary = ('Exact-candidate static revalidation at 95f4830e confirms the production double-Escape path, 500 ms configurable timing, inclusive expiry, volatile reread, and basic tuple comparison remain present. '
           'All six fleet45 defect clusters are residual: lane-relevant implementation blocks are byte-identical to fleet45 even though main.rs changed elsewhere. ')
if runtime_complete:
    summary += 'Serialized live runtime measurement completed with fresh hash-verified binaries; timing/cancellation observations are recorded in pass-fail-matrix.json and stop-trace-summary.json. '
elif lock_acquired:
    summary += 'The serialized runtime process launched but did not complete cleanly; runtime artifacts record the partial measurement. '
else:
    summary += 'Runtime interaction was blocked by mandatory shared-lock contention; no runtime behavior is claimed, but the exact-source static verdict is decisive. '
summary += 'No additional lane-relevant defect was identified.'

result = {
    'lane':'double-escape-cancel-residual',
    'status':status,
    'summary':summary,
    'artifact_dir':str(ART),
    'defect_count':len(defects),
    'central_commit':COMMIT,
    'candidate_commit':COMMIT,
    'integrated_central_commit':'5fbcc5e8b',
    'binary_built_at':built_at,
    'generated_at':utc(),
    'oracle':{'repository':'/Users/devin/repos/deepseek-harness','commit':ORACLE_HEAD,'references':['packages/client/ui-conversation/src/client/stop-sequence.ts:14-52','packages/client/ui-conversation/src/client/stop-shortcut.ts:25-64','packages/client/shortcuts/src/client/dom.ts:31-115','packages/client/ui-conversation/src/client/apply.ts:283-296','packages/api/session-controller/src/client/sessions/session.ts:371-388','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141','packages/client/ui-conversation/src/client/input/editor/keymap.ts:299-308','packages/client/ui-session/src/client/index.ts:284-294,398-417','packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:124-139']},
    'defects':defects,
    'fleet45_overlap':[{ 'item':d['id']+' '+d['title'], 'classification':'residual', 'note':'Exact candidate lane-relevant file/block hash matches fleet45 or the same mechanical check still fails at 95f4830e.'} for d in defects],
    'fleet45_mechanical_comparison':{'identical_main_blocks':identical_blocks,'identical_files':identical_files,'main_rs_whole_file_identical':comparison.get('files',{}).get('rust/apps/dsh-gpui/src/main.rs',{}).get('identical')},
    'pass_fail_matrix':'pass-fail-matrix.json',
    'runtime':runtime_summary,
    'artifacts':sorted(p.name for p in ART.iterdir() if p.is_file()),
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True))

md=[]
md.append('# double-escape-cancel-residual — fleet48 central5fb validation\n')
md.append(f'- Candidate: `{COMMIT}` (integration parent central `5fbcc5e8b`)')
md.append(f'- Oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE_HEAD}`')
md.append(f'- Generated: `{result["generated_at"]}`')
md.append(f'- Verdict: **FAIL**, `{len(defects)}` residual defect clusters')
md.append(f'- Runtime: `{runtime_summary["runtime_status"]}`; lock acquired: `{lock_acquired}`; process launched: `{process_launched}`\n')
md.append('## Method\n')
md.append('Static inspection used only `git show 95f4830e7a686e3877023d3e25579d64674e42f2:path`; the mutable Rust checkout was not used as evidence. Oracle excerpts were read from the TypeScript/React oracle checkout at the recorded head. Fleet45 overlap was mechanical: lane-relevant main.rs blocks and implementation files were SHA-256 compared rather than copying prior conclusions.\n')
md.append('## Fleet45 comparison\n')
md.append('Lane-relevant main.rs blocks identical to fleet45: `'+', '.join(identical_blocks)+'`. Whole `main.rs` differs because unrelated wave26/central5fb work landed, but every escape/cancel block relevant to this lane is byte-identical. Other lane-relevant files identical: `'+', '.join(identical_files)+'`.\n')
md.append('## Positive semantics confirmed statically\n')
md.append('- Default/validated interval: `main.rs:1831-1835` fallback 500 ms; `main.rs:5972` initial atomic 500; `main.rs:7570-7574` synchronizes Host setting; `stop_sequence.rs:84` rereads per press.')
md.append('- Inclusive deadline: `stop_sequence.rs:101` uses `now <= first.deadline`; expiry task waits interval+1 ms at `stop_sequence.rs:124` and uses timer-generation invalidation at `stop_sequence.rs:69-75`.')
md.append('- Tuple comparison exists at `stop_sequence.rs:97-101`, and cancellation uses the same generation-scoped `cancel_active_session` route as the Stop control (`main.rs:13773-13820`).\n')
md.append('## Residual defects\n')
for d in defects:
    md.append(f'### {d["id"]} — {d["title"]} ({d["severity"]}, {d["classification"]})')
    md.append(f'Reproduction: {d["reproduction"]}')
    md.append('Oracle evidence: ' + '; '.join(f'`{x}`' for x in d['oracle_evidence']))
    md.append('Candidate evidence: ' + '; '.join(f'`{x}`' for x in d['rust_evidence']) + '\n')
md.append('## Runtime evidence\n')
if runtime_complete:
    md.append(f'- Binary built at `{runtime_summary["binary_built_at"]}`, launch `{runtime_summary["launched_at"]}`, screenshots `{runtime_summary["screenshot_count"]}` (first `{runtime_summary["first_screenshot_at"]}`, last `{runtime_summary["last_screenshot_at"]}`).')
    md.append(f'- Stop press cancelled booleans: `{press_rows}`; first three timing probe observations: `{timing_observed}`; pointer probe observations: `{pointer_observed}`.')
    md.append(f'- Stop trace counts: `{runtime_summary["stop_trace_counts"]}`')
    md.append(f'- Session analysis: `{session}`')
elif lock_acquired:
    md.append('A process launch was attempted/started but the measurement did not complete cleanly. Inspect runtime-actions.jsonl, gpui-stderr.log, runtime-driver.stderr.log, and runtime-status.json.')
else:
    md.append('Runtime interaction was blocked by `/tmp/dsh48-runtime-lock` contention. The lock was never stolen or removed, no dsh/dsh-gpui process was launched by this lane, and no runtime behavior is claimed. Static exact-source evidence is nevertheless decisive for all six residual defects.')
md.append('\n## Pass/fail matrix\n')
for row in matrix:
    md.append(f'- **{row["status"]}** — {row["check"]}: {row["evidence"]}')
md.append('\n## Artifact inventory\n')
for name in result['artifacts']:
    md.append(f'- `{name}`')
(ART / 'evidence.md').write_text('\n'.join(md)+'\n')
print(json.dumps({'status':status,'defect_count':len(defects),'runtime_status':runtime_summary['runtime_status'],'binary_built_at':built_at},sort_keys=True))
