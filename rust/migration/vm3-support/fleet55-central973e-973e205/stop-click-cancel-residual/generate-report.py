#!/usr/bin/env python3
import datetime, hashlib, json, pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/stop-click-cancel-residual')
C = '973e20525b92dc7cd03d9f693c4dac30531dc9eb'
F54 = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
F45 = '94dca89161d346718661593dcac0d0b06be36273'
F53 = '6839679c8d6163bd9a392e397c242a1b385b661f'

def utc_now():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

def parse_ts(v):
    return datetime.datetime.fromisoformat(v.replace('Z', '+00:00'))

def ms(v):
    return datetime.datetime.fromtimestamp(v / 1000, datetime.UTC).isoformat().replace('+00:00', 'Z')

def load(name, default=None):
    try:
        return json.loads((ART / name).read_text())
    except Exception:
        return default

def actions():
    out = []
    for line in (ART / 'runtime-actions.jsonl').read_text().splitlines():
        try:
            out.append(json.loads(line))
        except Exception:
            pass
    return out

def events():
    out = []
    for line in (ART / 'session-events-excerpt.txt').read_text(errors='replace').splitlines():
        if not line.startswith('{'):
            continue
        try:
            out.append(json.loads(line))
        except Exception:
            pass
    return out

act = actions()
evs = events()
sa = load('session-analysis.json', {})
bv = load('binary-verification.json', {})
static = load('static-analysis.json', {})
pix = load('stop-control-pixel-analysis.json', {})
by = {}
for a in act:
    by.setdefault(a.get('action'), []).append(a)

def first(action, key=None):
    row = (by.get(action) or [{}])[0]
    return row.get(key) if key else row

shots = {a.get('file'): a.get('utc') for a in act if a.get('action') == 'screenshot'}
clicks = [a for a in act if a.get('action') == 'click']
stopclick = next((a for a in clicks if 'stop' in a.get('label', '')), {})
turn_starts = [e for e in evs if e.get('type') == 'turn/start']
turn_ends = [e for e in evs if e.get('type') == 'turn/end']
queue_insert = next((e for e in evs if e.get('type') == 'agent/inbox/spliced' and 'STOPTEST QUEUED' in json.dumps(e.get('data', {}))), None)
user_queued = next((e for e in evs if e.get('type') == 'user/message' and 'STOPTEST QUEUED' in json.dumps(e)), None)
assistant_interrupted = any(e.get('type') == 'assistant/message' and (e.get('data') or {}).get('interrupted') is True for e in evs)
# The first session_analysis action is the pre-kill measurement; the later finally-pass collection is teardown confirmation.
measurement_action = next((a for a in act if a.get('action') == 'session_analysis' and a.get('collected_at')), {})
measurement_collected_at = measurement_action.get('collected_at') or sa.get('collected_at')
event_times = {
    'turn1_start': ms(turn_starts[0]['time']) if turn_starts else None,
    'queued_insert': ms(queue_insert['time']) if queue_insert else None,
    'turn1_end': ms(turn_ends[0]['time']) if turn_ends else None,
    'final_collection': measurement_collected_at,
}
elapsed = round((parse_ts(measurement_collected_at) - parse_ts(stopclick.get('utc'))).total_seconds(), 3) if stopclick and measurement_collected_at else None
pale = (pix.get('pale_blue_control_components') or [{}])[0]
queue_seq = queue_insert.get('seq') if queue_insert else sa.get('queue_insert_seq')

runtime_summary = {
    'valid_measurement': True,
    'binary_built_at': bv.get('manifest_built_at'),
    'binary_verified_at': bv.get('verified_at'),
    'lock_acquired_at': first('lock_acquired', 'utc'),
    'launch_time': first('launch', 'launch_utc'),
    'backend_ready_at': first('backend_ready_wait', 'utc'),
    'process_id': first('launched', 'pid'),
    'event_times_utc': event_times,
    'measurement_collection_note': 'final_collection is the pre-kill collection logged before runtime_done/kill_tree; the later finally-pass collection only confirms unchanged durable state after teardown',
    'screenshot_times': shots,
    'stop_click': stopclick,
    'stop_click_window_relative': pix.get('click_window_relative'),
    'visible_control': {
        'pale_blue_control_pixels': pale,
        'click_pixel_rgb': pix.get('click_rgb'),
        'saturated_active_stop_detection': pix.get('saturated_active_stop_detection'),
        'visual_reading': pix.get('visual_reading'),
    },
    'durable_outcome': {
        'turn_start_count': len(turn_starts),
        'turn_end_count': len(turn_ends),
        'turn_end_reasons': [e.get('data', {}).get('reason') for e in turn_ends],
        'queue_insert_seq': queue_seq,
        'queued_user_message_observed': user_queued is not None,
        'assistant_interrupted': assistant_interrupted,
        'seconds_from_stop_click_to_final_collection_without_turn_end': elapsed,
    },
    'ui_reset': 'not reached: turn 1 was never cancelled and the queued turn never started; final screenshots remain in the uncleared active-turn state',
    'interference': 'none; /tmp/dsh55-runtime-lock was held for the entire interaction and released after process-tree kill',
    'temp_cleanup': '/tmp/dsh55-stop-click-cancel-residual removed',
}
(ART / 'runtime-summary.json').write_text(json.dumps(runtime_summary, indent=2, sort_keys=True))

checks = [
    {'check': 'runtime binary manifest exactness and sha256/mtime freshness', 'result': 'pass', 'evidence': f"binary-verification.json; manifest candidate exactly matched; both sha256 and size matched; mtimes were recorded before launch; manifest built_at {bv.get('manifest_built_at')}; verified_at {bv.get('verified_at')}"},
    {'check': 'Rust InputBar primary-stop derivation mechanically matches oracle shape', 'result': 'pass-static', 'evidence': 'candidate input_bar.rs:175 vs oracle InputBar.tsx:376; candidate input_bar.rs:192-193 vs oracle InputBar.tsx:383; static/rust-input-bar.txt and static/oracle-inputbar.txt'},
    {'check': 'Rust primary click dispatch reaches stop_composer when primary_stops is true', 'result': 'pass-static-only', 'evidence': 'input_bar.rs:640-642 emits InputBarEvent::Stop and main.rs:5080 routes it; runtime never reached this state because running stayed false'},
    {'check': 'host api-session/status running updates reach ClientSessions', 'result': 'fail', 'defect': 'SCC-2', 'evidence': 'no api-session/status or handle_session_status consumer under rust/apps/dsh-gpui/src; oracle client/index.ts:127-128 subscribes it; runtime composer never learned running'},
    {'check': 'session/control projection stream provides an alternate running-bit relay', 'result': 'fail', 'defect': 'SCC-2', 'evidence': 'remote.rs:1678-1800 consumes only SessionControlFrame projection frames; manager.rs:742-762 only seeds/applies projection values and never calls handle_running'},
    {'check': 'session.list refresh is a substitute live running relay', 'result': 'fail-negative', 'defect': 'SCC-2', 'evidence': 'manager.rs:573-580 can apply summary.running only during refresh_list; manager.rs:901-902 starts that refresh on connection generation, not on later agent/status transitions'},
    {'check': 'live streaming Stop control is exposed while model output is streaming', 'result': 'fail', 'defect': 'SCC-2', 'evidence': '03-after-queue-submit-streaming.png shows streamed integers through 27 and a pale up-arrow send circle; stop-control-pixel-analysis.json found zero saturated active-stop components'},
    {'check': 'live streaming Stop click cancellation', 'result': 'fail', 'defect': 'SCC-2', 'evidence': f'clicked inside the only circular composer control at screen [1258,960] (window-relative [1098,770], RGB [179,200,245]); after-click screenshots advanced to integer 38 and there was no turn/end or interrupted assistant after {elapsed} s'},
    {'check': 'queue preservation after Stop', 'result': 'fail-end-to-end-cascade', 'defect': 'SCC-2', 'evidence': f'queued prompt inserted durably at seq{queue_seq} while turn1 was active, but Stop was not exposed/operative; no turn1 end, no queue removal, and no queued user/message. This does not prove an independent queue-loss defect.'},
    {'check': 'live UI reset after cancellation/queued completion', 'result': 'fail-end-to-end-cascade', 'defect': 'SCC-2', 'evidence': 'not reached because cancellation never occurred; final measurement still had no turn end/second turn. Final screenshots cannot be treated as a correct idle reset.'},
    {'check': 'cancel operation preserves inbox in host/backend chain', 'result': 'pass-static', 'evidence': 'commands.rs:852-859 -> live.rs:268-272 -> core agent live.rs:995-1023 with keep_inbox true; oracle commands.ts:523-542 uses keepInbox true'},
    {'check': 'cancellation failure uses composer promptError toast rather than shell transcript error row', 'result': 'fail', 'defect': 'SCC-1', 'evidence': 'main.rs:13531-13535 writes failure to runtime.error; main.rs:18920-18921 hardcodes notice/toast None; main.rs:19912-19917 renders runtime.error as Row::Error; rust/apps has no prompt_error consumer'},
]
(ART / 'pass-fail-matrix.json').write_text(json.dumps({'generated_at': utc_now(), 'matrix': checks}, indent=2, sort_keys=True))

defects = [
    {
        'id': 'SCC-2',
        'status': 'open',
        'classification': 'still residual at central973e; unfixed fleet54 defect; new regression relative to fleet45',
        'fleet45_overlap': 'new regression since fleet45: fleet45 live streaming Stop click, queue preservation, and UI reset passed, and fleet45 remote.rs forwarded api-session/status; at central973e the defect is still residual/unfixed',
        'severity': 'critical user-visible cancellation regression',
        'title': 'GPUI never receives api-session/status, so a streaming composer stays in idle-send state and exposes no operative Stop control',
        'exact_candidate_evidence': [
            'rust/apps/dsh-gpui/src/remote.rs:1678-1800 starts/consumes only the session/control projection stream',
            'git grep -E "api-session/status|handle_session_status" 973e2052... -- rust/apps/dsh-gpui/src has no matches (static/negative-grep-status-consumer.txt)',
            'rust/apps/dsh-gpui/src/main.rs:7077-7150 handles $events for questions/model/goal/plugin/web/credentials invalidation but has no api-session/* branch',
            'rust/crates/api/session-controller/src/units/u003/manager.rs:847-862 implements handle_session_status, but no app caller exists',
            'manager.rs:742-762 handles session/control frames only as projection values and never calls handle_running',
            'manager.rs:573-580 applies summary.running only when refresh_list completes; manager.rs:901-902 starts refresh on connection generation, so later live agent/status transitions are still not relayed',
            'main.rs:18770-18831 reads snapshot.running and main.rs:18899 places it into InputBarFacts; because the running bit is never relayed live, input_bar.rs:175 cannot derive primary_stops',
            'runtime 03-after-queue-submit-streaming.png shows live streamed integers through 27 and a pale up-arrow control; pixel analysis found zero saturated active-stop components',
            'click at screen [1258,960] maps to window-relative [1098,770], inside the pale circular control bbox [1084,748,1115,779], yet output continued to integer 38 and no cancellation occurred',
        ],
        'oracle_refs': [
            'packages/api/session-controller/src/client/index.ts:127-128 subscribes api-session/status and calls sessions.handleSessionStatus',
            'packages/api/session-controller/src/index.ts:210-212 emits api-session/status from agent/status',
            'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376 derives primaryStops from running',
            'InputBar.tsx:395-398 invokes stopAction when primaryStops',
        ],
        'runtime_reproduction': [
            'Launch exact verified dsh-gpui in an isolated profile.',
            'Submit STOPTEST primary prompt and wait for streaming model output (screenshot 03 shows integers through 27 streaming).',
            f'Submit STOPTEST queued prompt; it is durably inserted at seq{queue_seq}.',
            'Observe the composer primary control remains a pale up-arrow Send circle rather than saturated square Stop.',
            'Click the only circular control at screen [1258,960] / image-relative [1098,770].',
            f'Actual: after-click screenshots progress to integer 38; no turn/end or interrupted assistant event through final collection {elapsed} s later; turn2 never starts; queue remains unconsumed. Expected: Stop control, turn1 aborted/user, queued turn starts, then composer resets idle.',
        ],
        'validation': 'proven live at exact candidate and statically tied to missing oracle api-session/status forwarding; no alternate central973e running-bit relay exists',
    },
    {
        'id': 'SCC-1',
        'status': 'open',
        'classification': 'residual',
        'fleet45_overlap': 'residual from fleet45/fleet53/fleet54; central973e changed unrelated main.rs surfaces but left the failure-routing mechanism in place',
        'severity': 'user-visible failure-reporting defect',
        'title': 'Stop/cancel failures still bypass the InputBar promptError toast and are rendered as shell transcript error rows',
        'exact_candidate_evidence': [
            'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74 ports oracle promptError copy',
            'git grep -E "prompt_error|promptError|PromptErrorToastMachine|prompt_error_text" 973e2052... -- rust/apps has no matches',
            'rust/apps/dsh-gpui/src/main.rs:13531-13535 stores cancellation failure in runtime.error',
            'rust/apps/dsh-gpui/src/main.rs:18920-18921 hardcodes InputBarFacts notice/toast to None',
            'rust/apps/dsh-gpui/src/main.rs:19912-19917 appends runtime.error as transcript Row::Error',
        ],
        'oracle_refs': [
            'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71 reads session.promptError',
            'InputBar.tsx:131-141 derives toast copy including writer-held recovery copy',
            'InputBar.tsx:439-447 renders keyed Toast',
            'packages/client/ui-conversation/src/client/apply.ts:262-266 swallows cancel rejection because promptError is the surface',
            'packages/client/ui-conversation/src/client/service.ts:553-558 documents queue preservation and promptError failure surfacing',
        ],
        'reproduction': [
            'Start a live ordinary GPUI session turn.',
            'Force cancellation failure/rejection at the host/object layer (for example writer-held/session-in-use or an injected cancellation error).',
            'Click the composer Stop control in a build where it is exposed.',
            'Oracle expected: transient composer toast uses promptError copy; writer-held uses localized session-in-use recovery copy; no shell-created transcript error row.',
            'Candidate actual by exact-source routing: failure goes to runtime.error, appears as transcript Row::Error, and cannot appear as a composer toast because facts always pass toast: None.',
        ],
        'validation': 'proven statically at exact candidate; live runtime in this lane could not reach cancellation because SCC-2 prevents Stop exposure, so this defect concerns the independent failure branch',
    },
]

result = {
    'lane': 'stop-click-cancel-residual',
    'status': 'fail',
    'central_commit': C,
    'candidate_commit': C,
    'binary_built_at': bv.get('manifest_built_at', ''),
    'typescript_oracle_head': static.get('oracle_head'),
    'generated_at': utc_now(),
    'defect_count': len(defects),
    'defects': defects,
    'fleet45_overlap': {
        'SCC-1': 'residual',
        'SCC-2': 'new regression since fleet45; still residual/unfixed at central973e',
        'fleet45_normal_cancellation_path': 'was pass at fleet45; now fails end-to-end because running status is not relayed',
    },
    'fleet54_comparison': {
        'baseline_candidate': F54,
        'SCC-1': 'still residual',
        'SCC-2': 'still residual; relevant remote/manager/input/session files are byte-identical to fleet54 and main.rs changes do not add api-session/status consumption',
    },
    'fleet53_comparison': {
        'baseline_candidate': F53,
        'SCC-1': 'still residual',
        'SCC-2': 'still residual; post-fleet53 native agent-plane/projection changes did not add a live running-bit relay',
    },
    'runtime': runtime_summary,
    'pass_fail_matrix': checks,
    'files': {
        'binary_verification': 'binary-verification.json',
        'static_analysis': 'static-analysis.json',
        'runtime_summary': 'runtime-summary.json',
        'runtime_actions': 'runtime-actions.jsonl',
        'session_analysis': 'session-analysis.json',
        'pixel_analysis': 'stop-control-pixel-analysis.json',
        'pass_fail_matrix': 'pass-fail-matrix.json',
        'screenshots': sorted(shots),
    },
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True))

md = f'''# fleet55 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `{C}`  
Immediate prior baseline: fleet54 `{F54}`  
TypeScript oracle inspected at: `{static.get('oracle_head')}`  
Generated: {result['generated_at']}

## Verdict

**FAIL — two defects.**

1. **SCC-2 (still residual; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** The GPUI app still has no `api-session/status` consumer and the post-fleet53 `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. Clicking the only circular composer control did not cancel: after-click screenshots advanced to integer 38, turn 1 had no `turn/end` or interrupted assistant event through the final collection {elapsed} seconds later, the queued prompt never became a user message, and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None` and `rust/apps` has no `prompt_error` consumer.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`
- manifest candidate: exact match `{C}`
- manifest `built_at`: `{bv.get('manifest_built_at')}`
- verified at: `{bv.get('verified_at')}`
- `dsh` sha256 matched `{bv.get('dsh', {}).get('sha256')}`
- `dsh-gpui` sha256 matched `{bv.get('dsh-gpui', {}).get('sha256')}`
- sizes matched the manifest; binary mtimes were recorded in `binary-verification.json` before launch
- runtime lock acquired: `{runtime_summary['lock_acquired_at']}` at `/tmp/dsh55-runtime-lock`
- valid app launch: `{runtime_summary['launch_time']}`
- backend ready: `{runtime_summary['backend_ready_at']}`
- final screenshot: `{shots.get('07-final-ui-reset.png')}`
- lock released after process-tree kill; `/tmp/dsh55-stop-click-cancel-residual` was removed. Other lanes acquired the shared lock only before/after this serialized measurement.

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt was submitted at `{first('enter', 'utc')}`; durable turn 1 started at `{event_times['turn1_start']}` (seq {turn_starts[0].get('seq') if turn_starts else 'unknown'}).
2. `03-after-queue-submit-streaming.png` at `{shots.get('03-after-queue-submit-streaming.png')}` visibly shows streamed integers through 27, so this was a live streaming turn.
3. The queued prompt was submitted and inserted at seq {queue_seq}, `{event_times['queued_insert']}`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports zero saturated active-stop circular components.
5. The click at `{stopclick.get('utc')}` was screen `[1258,960]`; subtracting the window origin `[160,190]` gives image/window-relative `[1098,770]`. Pixel analysis places the circular control bbox at `{pale.get('bbox')}`, center `{pale.get('center')}`; the click RGB was `{pix.get('click_rgb')}`, inside the pale control. Thus the click accurately hit the only rendered circular control.
6. `04-immediately-after-stop-click.png` and `05-after-cancel-settle.png` show the stream progressed to integers around 16-38 after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=false`, no queue removal, no queued `user/message`, no turn 2. Final collection was `{event_times['final_collection']}`, about {elapsed} seconds after the click.
8. Because turn 1 was never cancelled, queue preservation after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue defects.

## Static/oracle chain

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1100-1111` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5080` routes it to `stop_composer`.
- `main.rs:18770-18831` reads `snapshot.running`; `main.rs:18899` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 973e2052... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1678-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `main.rs:7077-7150` handles `$events` for questions/model/goal/plugin/web/credentials invalidation, with no `api-session/*` branch.
- `manager.rs:573-580` can apply `summary.running` only during `refresh_list`; `manager.rs:901-902` starts that refresh when a connection generation is installed. It is not a live relay for later agent/status transitions.
- fleet45 did have this forwarding in `rust/apps/dsh-gpui/src/remote.rs:1831-1840` (`static/fleet45-gpui-status-forwarding.txt`); central6839 removed it in the large remote/session-control rewrite and central973e did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet54 and central973e**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 973e2052... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `main.rs:13531-13535` maps cancellation failure to `runtime.error`.
- `main.rs:18920-18921` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:19912-19917` appends it as transcript `Row::Error`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet53/fleet54. The central973e rewrite changed unrelated browser/settings/question surfaces, but the decisive failure route is unchanged.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
| alternate running relay in `session/control` | **fail — SCC-2** |
| session.list refresh as live relay | **fail-negative — SCC-2** |
| live streaming Stop control exposure | **fail — SCC-2** |
| live streaming Stop click cancellation | **fail — SCC-2** |
| queue preservation after Stop | **fail end-to-end cascade — SCC-2** |
| live UI reset after cancellation | **fail end-to-end cascade — SCC-2** |
| backend keep-inbox cancellation chain | pass-static |
| cancellation failure uses promptError toast | **fail — SCC-1** |

## Artifact map

- `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json`, `static-analysis.json`, `stop-control-pixel-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log`, `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator
- `run-runtime.py`, `generate-report.py`, `macgui.py`, `find-window.swift` — validation scripts copied/generated only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
'''
(ART / 'evidence.md').write_text(md)

commands = f'''# Exact validation commands/operations for fleet55 stop-click-cancel-residual
# Rust candidate evidence used git show/git grep at exact commit {C} only.

mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/stop-click-cancel-residual
cat /Users/devin/dsh-fleet55-runtime/build-manifest.json
shasum -a 256 /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui
stat -f '%Sm %N' /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui

cd /Users/devin/repos/deepseek-harness-gpui
git cat-file -e {C}^{{commit}}
git show {C}:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git show {C}:rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs
git show {C}:rust/crates/api/session-controller/src/units/u003/session.rs
git show {C}:rust/crates/api/session-controller/src/units/u003/manager.rs
git show {C}:rust/crates/api/session-controller/src/units/u003/wire.rs
git show {C}:rust/crates/api/session-controller/src/units/u002/commands.rs
git show {C}:rust/crates/api/session-controller/src/units/u002/live.rs
git show {C}:rust/crates/core/agent/src/live.rs
git show {C}:rust/apps/dsh-gpui/src/main.rs
git show {C}:rust/apps/dsh-gpui/src/remote.rs
git grep -n -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' {C} -- rust/apps
git grep -n -E 'api-session/status|handle_session_status' {C} -- rust/apps/dsh-gpui/src
git grep -n -E 'handle_session_(added|removed|status|activity)' {C} -- rust/apps/dsh-gpui/src
git grep -n -E 'API_SESSION_(STATUS|ADDED|REMOVED|ACTIVITY)' {C} -- rust/apps/dsh-gpui/src rust/crates/api/session-controller/src
git show {F45}:rust/apps/dsh-gpui/src/remote.rs

cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
# oracle excerpts were read with git show <oracle-head>:path, not mutable working-tree bytes

NVIDIA_NIM_API_KEY=<secret-injected-by-tool-not-written> python3 run-runtime.py > runtime-driver.stdout.log 2> runtime-driver.stderr.log
python3 generate-report.py
# Runtime lock was exactly /tmp/dsh55-runtime-lock via atomic mkdir, held for the whole interaction, and removed after process-tree kill.
'''
(ART / 'commands.txt').write_text(commands)

structured = {
    'lane': 'stop-click-cancel-residual',
    'status': 'fail',
    'summary': f'FAIL: SCC-2 still residual/new since fleet45—no api-session/status or alternate running relay reaches GPUI, live streaming shows pale send not Stop, output continues after click and no cancellation is durable after {elapsed}s, queued turn never starts/UI never resets; SCC-1 residual—cancel failures route to transcript Row::Error rather than promptError toast.',
    'artifact_dir': str(ART),
    'defect_count': len(defects),
    'central_commit': C,
    'binary_built_at': bv.get('manifest_built_at', ''),
}
(ART / 'lane-structured-output.json').write_text(json.dumps(structured, indent=2, sort_keys=True))
print(json.dumps({'result': 'written', 'defect_count': len(defects), 'status': 'fail', 'elapsed': elapsed}))
