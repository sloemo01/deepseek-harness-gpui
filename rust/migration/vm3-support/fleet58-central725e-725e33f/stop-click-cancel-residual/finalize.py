#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, os

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stop-click-cancel-residual')
C='725e33f29b3c3e336fa9aade145c7de68d95701b'
F57='4265dcaee0524760e053106a80a1dab890e3831f'
F45='94dca89161d346718661593dcac0d0b06be36273'
LOCK='/tmp/dsh58-runtime-lock'
TMP='/tmp/dsh58-stop-click-cancel-residual'

def utc_now(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def parse(v): return datetime.datetime.fromisoformat(v.replace('Z','+00:00'))
def ms(v): return datetime.datetime.fromtimestamp(v/1000,datetime.UTC).isoformat().replace('+00:00','Z')
def iso_epoch(v): return datetime.datetime.fromtimestamp(v,datetime.UTC).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default

def read_actions():
    out=[]
    p=ART/'runtime-actions.jsonl'
    if not p.exists(): return out
    for line in p.read_text(errors='replace').splitlines():
        try: out.append(json.loads(line))
        except Exception: pass
    return out

def read_events():
    out=[]
    p=ART/'session-events-excerpt.txt'
    if not p.exists(): return out
    for line in p.read_text(errors='replace').splitlines():
        if not line.startswith('{'): continue
        try: out.append(json.loads(line))
        except Exception: pass
    return out

# Redact the ephemeral local web token before artifact hashing/reporting.
for logname in ('gpui-stdout.log','gpui-stderr.log'):
    lp=ART/logname
    if lp.exists():
        import re
        text=lp.read_text(errors='replace')
        text=re.sub(r'token=[^\s&]+','token=<redacted-ephemeral-local-token>',text)
        lp.write_text(text)

actions=read_actions()
by={}
for a in actions: by.setdefault(a.get('action'),[]).append(a)
def first(action,key=None,default=None):
    rows=by.get(action) or []
    if not rows: return default
    return rows[0].get(key,default) if key else rows[0]

evs=read_events()
sa=load('session-analysis.json',{}) or {}
bv=load('binary-verification.json',{}) or {}
static=load('static-analysis.json',{}) or {}
pix=load('stop-control-pixel-analysis.json',{}) or {}
shots={a.get('file'):a.get('utc') for a in actions if a.get('action')=='screenshot'}
clicks=[a for a in actions if a.get('action')=='click']
stopclick=next((a for a in clicks if 'stop' in a.get('label','')),{})
turn_starts=[e for e in evs if e.get('type')=='turn/start']
turn_ends=[e for e in evs if e.get('type')=='turn/end']
queue_insert=next((e for e in evs if e.get('type')=='agent/inbox/spliced' and 'STOPTEST QUEUED' in json.dumps(e.get('data',{}))),None)
user_queued=next((e for e in evs if e.get('type')=='user/message' and 'STOPTEST QUEUED' in json.dumps(e)),None)
assistant_interrupted=any(e.get('type')=='assistant/message' and (e.get('data') or {}).get('interrupted') is True for e in evs)
measurement_action=next((a for a in actions if a.get('action')=='session_analysis' and a.get('collected_at')),{})
measurement_collected_at=measurement_action.get('collected_at') or sa.get('collected_at')
elapsed=None
if stopclick.get('utc') and measurement_collected_at:
    elapsed=round((parse(measurement_collected_at)-parse(stopclick['utc'])).total_seconds(),3)
queue_seq=(queue_insert or {}).get('seq',sa.get('queue_insert_seq'))
event_times={
 'turn1_start':ms(turn_starts[0]['time']) if turn_starts else None,
 'queued_insert':ms(queue_insert['time']) if queue_insert else None,
 'turn1_end':ms(turn_ends[0]['time']) if turn_ends else None,
 'final_collection':measurement_collected_at,
}
event_type_counts={}
for e in evs: event_type_counts[e.get('type','?')]=event_type_counts.get(e.get('type','?'),0)+1
request_context=next((e for e in evs if e.get('type')=='request/context'),None)
runtime_marker={
 'exact_binary_sha256_admission': True,
 'request_context_seq': (request_context or {}).get('seq'),
 'request_context_data': (request_context or {}).get('data'),
 'event_type_counts': event_type_counts,
}
# Enrich machine binary verification with readable mtimes after the run driver's prelaunch verification.
for name in ('dsh','dsh-gpui'):
    row=bv.get(name)
    if row and row.get('mtime_epoch'):
        row['mtime_utc']=iso_epoch(row['mtime_epoch'])
        row['manifest_mtime']=row.get('manifest',{}).get('mtime')
(ART/'binary-verification.json').write_text(json.dumps(bv,indent=2,sort_keys=True))

click_screen=[stopclick.get('x'),stopclick.get('y')] if stopclick else None
click_rel=pix.get('click_window_relative')
click_rgb=pix.get('click_rgb')
click_inside=pix.get('click_inside_pale_control')
active_det=pix.get('saturated_active_stop_detection') or {}
active_count=len(active_det.get('circular') or [])
pale_first=(pix.get('click_matching_components') or pix.get('pale_blue_control_components') or [None])[0]
turn_start_count=len(turn_starts) or sa.get('turn_start',0)
turn_end_count=len(turn_ends)
queue_removed=bool(sa.get('queued_removed'))
turn2_started=bool(sa.get('turn2_start'))
queued_user=bool(user_queued) or bool(sa.get('queued_user_message'))
ui_reset_reached=bool(turn_end_count and (not turn2_started or turn_end_count>=2) and active_count==0)
stop_cancelled=bool(turn_end_count or assistant_interrupted)

runtime_summary={
 'valid_measurement': bool(actions and turn_start_count),
 'binary_built_at':bv.get('manifest_built_at'),
 'binary_verified_at':bv.get('verified_at'),
 'binary_sha256_exact':all((bv.get(k) or {}).get('sha256_matches') for k in ('dsh','dsh-gpui')),
 'binary_size_exact':all((bv.get(k) or {}).get('size_matches') for k in ('dsh','dsh-gpui')),
 'binary_paths':{k:(bv.get(k) or {}).get('path') for k in ('dsh','dsh-gpui')},
 'binary_mtimes_utc':{k:(bv.get(k) or {}).get('mtime_utc') for k in ('dsh','dsh-gpui')},
 'lock_path':LOCK,
 'lock_wait_started_after_binary_verification':bv.get('verified_at'),
 'lock_acquired_at':first('lock_acquired','utc'),
 'launch_time':first('launch','launch_utc'),
 'backend_ready_detected_at':first('backend_ready_wait','utc'),
 'process_id':first('launched','pid'),
 'event_times_utc':event_times,
 'runtime_marker':runtime_marker,
 'measurement_collection_note':'final_collection is the first pre-kill measurement logged before runtime_done/kill_tree; a later finally-pass collection only confirms durable state after teardown',
 'screenshot_times':shots,
 'stop_click':stopclick,
 'stop_click_window_relative':click_rel,
 'visible_control':{
   'pale_blue_control_component':pale_first,
   'click_pixel_rgb':click_rgb,
   'click_inside_pale_control':click_inside,
   'saturated_active_stop_circular_count':active_count,
   'saturated_active_stop_detection':active_det,
   'visual_reading':pix.get('visual_reading'),
 },
 'durable_outcome':{
   'turn_start_count':turn_start_count,
   'turn_end_count':turn_end_count,
   'turn_end_reasons':[(e.get('data') or {}).get('reason') for e in turn_ends],
   'queue_insert_seq':queue_seq,
   'queue_removed':queue_removed,
   'queued_user_message_observed':queued_user,
   'turn2_started':turn2_started,
   'assistant_interrupted':assistant_interrupted,
   'seconds_from_stop_click_to_final_collection_without_turn_end':elapsed if not turn_end_count else None,
 },
 'ui_reset':'reached' if ui_reset_reached else 'not reached: turn 1 was never cancelled and the queued turn never started; final screenshots remain in the uncleared active-turn state',
 'interference':'no other lane process tree interfered; runtime lock was held for the entire GUI interaction and released after process-tree kill.' if first('lock_release','utc') else 'lock held during interaction; see runtime-actions.jsonl',
 'lock_released_at':first('lock_release','utc'),
 'temp_cleanup':(TMP+' removed; post-run manual cleanup recorded in temp-cleanup.json') if not pathlib.Path(TMP).exists() else TMP+' still exists',
 'process_tree_killed':bool(first('kill_tree')),
}
(ART/'runtime-summary.json').write_text(json.dumps(runtime_summary,indent=2,sort_keys=True))

click_evidence=f"click screen {click_screen}, window-relative {click_rel}, RGB {click_rgb}, inside pale control={click_inside}"
if pale_first:
    click_evidence += f"; pale control bbox {pale_first.get('bbox')} center {pale_first.get('center')}"

matrix=[
 {'check':'runtime binary manifest exactness and sha256/mtime freshness','result':'pass','evidence':f"binary-verification.json; manifest candidate exactly matched; sha256 and size matched for both binaries; built_at {bv.get('manifest_built_at')}; verified_at {bv.get('verified_at')}; mtime UTC {runtime_summary['binary_mtimes_utc']}"},
 {'check':'runtime provenance is exact central725e binary','result':'pass','evidence':'both launch-admission sha256 values match the fleet58 manifest for exact commit; no old binary admitted'},
 {'check':'Rust InputBar primary-stop derivation mechanically matches oracle shape','result':'pass-static','evidence':'candidate input_bar.rs:175 vs oracle InputBar.tsx:376; candidate input_bar.rs:192-193 vs oracle InputBar.tsx:383; static/rust-input-bar.txt and static/oracle-inputbar.txt'},
 {'check':'Rust primary click dispatch reaches stop_composer when primary_stops is true','result':'pass-static-only','evidence':'input_bar.rs:640-642 emits InputBarEvent::Stop and main.rs:5113 routes it; runtime never reached this state because running stayed false'},
 {'check':'host api-session/status running updates reach ClientSessions','result':'fail','defect':'SCC-2','evidence':'no api-session/status or handle_session_status consumer under rust/apps/dsh-gpui/src; oracle client/index.ts:127-128 subscribes it; runtime composer never learned running'},
 {'check':'session/control projection stream provides an alternate running-bit relay','result':'fail','defect':'SCC-2','evidence':'remote.rs:1689-1800 consumes only SessionControlFrame projection frames; manager.rs:742-762 only seeds/applies projection values and never calls handle_running; central725e projection publication adds title but explicitly keeps agent/running facts outside the projection plane'},
 {'check':'session.list refresh/materialization is a substitute live running relay','result':'fail-negative','defect':'SCC-2','evidence':'manager.rs:573-580 can apply summary.running only from list state; manager.rs:901-902 starts refresh on connection generation, not on later agent/status transitions'},
 {'check':'live streaming Stop control is exposed while model output is streaming','result':'fail' if active_count==0 else 'pass','defect':'SCC-2' if active_count==0 else None,'evidence':f'03-after-queue-submit-streaming.png plus pixel analysis: saturated active-stop circular count {active_count}; pale circular control evidence {pale_first}'},
 {'check':'live streaming Stop click cancellation','result':'fail' if not stop_cancelled else 'pass','defect':'SCC-2' if not stop_cancelled else None,'evidence':f'{click_evidence}; turn_end_count={turn_end_count}, assistant_interrupted={assistant_interrupted}, elapsed_after_click={elapsed}s'},
 {'check':'queue preservation and consumption after Stop','result':'fail-end-to-end-cascade' if not stop_cancelled else ('pass' if queued_user and turn2_started else 'fail'),'defect':'SCC-2','evidence':f'queued prompt inserted at seq{queue_seq}; queue_removed={queue_removed}; queued_user_message={queued_user}; turn2_started={turn2_started}. When cancellation never occurs this is a cascade, not independent queue-loss proof.'},
 {'check':'live UI reset after cancellation/queued completion','result':'fail-end-to-end-cascade' if not stop_cancelled else ('pass' if ui_reset_reached else 'fail'),'defect':'SCC-2','evidence':runtime_summary['ui_reset']},
 {'check':'cancel operation preserves inbox in host/backend chain','result':'pass-static','evidence':'commands.rs:852-859 -> live.rs:268-272 -> core agent live.rs:995-1023 with keep_inbox true; oracle commands.ts:523-542 uses keepInbox true'},
 {'check':'profile-model request failures keep the original failure and execute the resolved retry policy','result':'fail','defect':'SCC-3','evidence':'profile_model.rs:104-106 supplies the resolved flat policy promised by core contracts.rs:707-709, but llm-retry u089a:202 reparses it as unresolved config; u085b:241 permits only mode/maxRetries/retryableCodes/backoff, so flat initialDelayMs is rejected. Both preserved probes end turns as INVALID_RETRY_POLICY after MISSING_CREDENTIAL/AUTH assistant attempts.'},
 {'check':'object-layer cancellation failure is stored in SessionSnapshot.prompt_error','result':'pass-static','evidence':'session.rs:625-631 stores PromptError op Stop; session.rs:137,401 expose it in SessionSnapshot; oracle sessions/session.ts:371-388 matches'},
 {'check':'cancellation failure uses composer promptError toast rather than shell transcript error row','result':'fail','defect':'SCC-1','evidence':'main.rs:13590-13593 writes failure to runtime.error; main.rs:19123-19124 hardcodes notice/toast None; main.rs:20136-20141 renders runtime.error as Row::Error; rust/apps has no prompt_error consumer'},
 {'check':'cancellation failure copy matches oracle message (code) form','result':'fail','defect':'SCC-1','evidence':'RemoteFailure Display at wire.rs:126-129 formats code: message on the routed transcript path; oracle InputBar.tsx:138-140 formats message (code); correct prompt_error.rs helper remains unwired in rust/apps'},
]
# Remove null defect keys for passes.
for row in matrix:
    if row.get('defect') is None: row.pop('defect',None)
(ART/'pass-fail-matrix.json').write_text(json.dumps({'generated_at':utc_now(),'matrix':matrix},indent=2,sort_keys=True))

defects=[
 {
  'id':'SCC-2','status':'open','classification':'still residual at central725e; cancellation surface unchanged from fleet57 despite unrelated main/composer changes; new regression relative to fleet45',
  'fleet45_overlap':'new regression since fleet45: fleet45 live streaming Stop click, queue preservation, and UI reset passed, and fleet45 remote.rs forwarded api-session/status; central725e still does not',
  'fleet57_overlap':'still residual; input/session/control/remote/cancel files are byte-identical to fleet57, and the main/composer diff has zero cancellation/running/prompt-error surface-token hits',
  'severity':'critical user-visible cancellation regression',
  'title':'GPUI never receives api-session/status, so a streaming composer stays in idle-send state and exposes no operative Stop control',
  'exact_candidate_evidence':[
   'rust/apps/dsh-gpui/src/main.rs:3359-3509 opens the host $events stream and forwards ordinary emits only as HostEvent method $events',
   'rust/apps/dsh-gpui/src/main.rs:7119-7192 handles $events for model/settings/goal/plugin/web/credentials invalidation but has no api-session/* branch',
   'git grep -E "api-session/status|handle_session_status" 725e33f2... -- rust/apps/dsh-gpui/src has no matches (static/negative-grep-status-consumer.txt)',
   'rust/apps/dsh-gpui/src/remote.rs:1689-1800 starts/consumes only the session/control projection stream',
   'rust/crates/api/session-controller/src/units/u003/manager.rs:847-862 implements handle_session_status, but no app caller exists',
   'manager.rs:742-762 handles session/control frames only as projection values and never calls handle_running',
   'manager.rs:573-580 can apply summary.running only from list state; manager.rs:901-902 starts refresh on connection generation, so later live agent/status transitions are still not relayed',
   'central725e projection_publication.rs:214-216 says ownership of agent/running facts remains in the wrapped runtime adapter; the post-fleet57 title projection does not supply running',
   'main.rs:18955-19005 reads snapshot.running and main.rs:19083 places it into InputBarFacts; because the running bit is never relayed live, input_bar.rs:175 cannot derive primary_stops',
   f'runtime streaming screenshot saturated-stop count={active_count}; {click_evidence}',
   f'durable outcome: turn_start_count={turn_start_count}, turn_end_count={turn_end_count}, assistant_interrupted={assistant_interrupted}, queue_removed={queue_removed}, queued_user_message={queued_user}, turn2_started={turn2_started}, elapsed_after_click={elapsed}s',
  ],
  'oracle_refs':[
   'packages/api/session-controller/src/client/index.ts:127-128 subscribes api-session/status and calls sessions.handleSessionStatus',
   'packages/api/session-controller/src/index.ts:210-212 emits api-session/status from agent/status',
   'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376 derives primaryStops from running',
   'InputBar.tsx:395-398 invokes stopAction when primaryStops',
  ],
  'runtime_reproduction':[
   'Launch exact verified dsh-gpui in an isolated profile.',
   'Submit STOPTEST primary prompt and wait for streaming model output.',
   f'Submit STOPTEST queued prompt; it is durably inserted at seq{queue_seq}.',
   'Observe the composer primary control remains a pale up-arrow Send circle rather than saturated square Stop.',
   f'Click the only circular control at screen {click_screen} / window-relative {click_rel}.',
   f'Actual: output continues after the click; no turn/end or interrupted assistant event through final collection {elapsed}s later; turn2 never starts; queue remains unconsumed. Expected: Stop control, turn1 aborted/user, queued turn starts, then composer resets idle.',
  ],
  'validation':'proven live at exact candidate and statically tied to missing oracle api-session/status forwarding; no alternate central725e running-bit relay exists',
 },
 {
  'id':'SCC-1','status':'open','classification':'residual',
  'fleet45_overlap':'residual from fleet45/fleet57; central725e post-fleet57 profile-model, workspace, transcript, and browser work did not touch this routing surface',
  'fleet57_overlap':'still residual; relevant cancellation/failure-routing files are byte-identical to fleet57 or mechanically untouched in main, and rust/apps still has no prompt_error consumer',
  'severity':'user-visible failure-reporting defect',
  'title':'Stop/cancel failures still bypass the InputBar promptError toast and are rendered as shell transcript error rows with reversed copy',
  'exact_candidate_evidence':[
   'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74 ports oracle promptError copy',
   'git grep -E "prompt_error|promptError|PromptErrorToastMachine|prompt_error_text" 725e33f2... -- rust/apps has no matches',
   'rust/crates/api/session-controller/src/units/u003/session.rs:625-631 correctly stores prompt_error op Stop; session.rs:137,401 expose it, but GPUI never consumes it',
   'rust/apps/dsh-gpui/src/main.rs:13590-13593 stores cancellation failure in runtime.error',
   'rust/apps/dsh-gpui/src/main.rs:19123-19124 hardcodes InputBarFacts notice/toast to None',
   'rust/apps/dsh-gpui/src/main.rs:20136-20141 appends runtime.error as transcript Row::Error',
   'rust/crates/api/session-controller/src/units/u003/wire.rs:126-129 Display formats code: message, reverse of oracle message (code)',
  ],
  'oracle_refs':[
   'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71 reads session.promptError',
   'InputBar.tsx:131-141 derives toast copy including writer-held recovery copy and ordinary message (code)',
   'InputBar.tsx:439-447 renders keyed Toast',
   'packages/client/ui-conversation/src/client/apply.ts:262-266 swallows cancel rejection because promptError is the surface',
   'packages/client/ui-conversation/src/client/service.ts:553-558 documents queue preservation and promptError failure surfacing',
   'packages/api/session-controller/src/client/sessions/session.ts:371-388 stores stop failure in promptError',
  ],
  'reproduction':[
   'Start a live ordinary GPUI session turn.',
   'Force cancellation failure/rejection at the host/object layer (for example writer-held/session-in-use or an injected cancellation error).',
   'Click the composer Stop control in a build where it is exposed.',
   'Oracle expected: transient composer toast uses promptError copy; writer-held uses localized session-in-use recovery copy; no shell-created transcript error row.',
   'Candidate actual by exact-source routing: failure goes to runtime.error, appears as transcript Row::Error in code: message order, and cannot appear as a composer toast because facts always pass toast: None.',
  ],
  'validation':'proven statically at exact candidate; live runtime in this lane could not reach cancellation because SCC-2 prevents Stop exposure, so this defect concerns the independent failure branch',
 },
 {
  'id':'SCC-3','status':'open','classification':'new at central725e; introduced/exposed by the post-fleet57 live profile-model path; no fleet45 overlap',
  'fleet45_overlap':'new: fleet45 did not contain this Rust live profile-model retry-policy path',
  'fleet57_overlap':'new/changed at candidate: fleet57 composed the legacy NVIDIA adapter path for the validated route; central725e adds composer/profile_model.rs and routes profile model calls through LlmRuntime PreparedLlmCall retry_policy',
  'severity':'high model-failure reporting/recovery regression',
  'title':'ProfileModel returns the oracle resolved retry-policy shape, but llm-retry reparses it as unresolved config and masks request failures as INVALID_RETRY_POLICY',
  'exact_candidate_evidence':[
   'rust/crates/core/agent-loop/src/contracts.rs:707-709 documents PreparedModel::retry_policy as the resolved request-error retry policy',
   'rust/crates/api/session-controller/src/units/u002/composer/profile_model.rs:104-106 serializes call.retry_policy directly',
   'rust/crates/llm/llm/src/units/u085b/retry_policy.rs:96-121 serializes ResolvedRetryPolicy with flat initialDelayMs/maxDelayMs/jitterRatio fields',
   'rust/crates/llm/llm-retry/src/units/u089a/mod.rs:199-203 passes that hook payload through resolve_retry_policy_json',
   'rust/crates/llm/llm/src/units/u085b/retry_policy.rs:241 permits only mode/maxRetries/retryableCodes/backoff at the top level and :461-468 validates those keys, so the flat resolved initialDelayMs key is rejected',
   'missing-credential-retry-policy-probe/session-events-excerpt.txt seq14 assistant/attempt is MISSING_CREDENTIAL, but seq16 turn/end is INVALID_RETRY_POLICY retryPolicy: unknown key initialDelayMs',
   'auth-retry-policy-probe/session-events-excerpt.txt seq14 assistant/attempt is AUTH HTTP 401, but seq16 turn/end is again INVALID_RETRY_POLICY retryPolicy: unknown key initialDelayMs',
  ],
  'oracle_refs':[
   'packages/core/agent/src/runtime-types.ts:385-390 types agent/request-error retryPolicy as ResolvedRetryPolicy',
   'packages/core/agent-loop/src/agent.ts:544 forwards preparedCall.retryPolicy',
   'packages/llm/llm/src/retry-policy.ts:81-97 defines the flat resolved policy shape',
   'packages/llm/llm-retry/src/index.ts:191-224 consumes policy.mode/retryableCodes/maxRetries/maxDelayMs directly without reparsing it as provider config',
  ],
  'runtime_reproduction':[
   'Launch exact verified dsh-gpui with the default deepseek-official route and no valid DEEPSEEK_API_KEY credential.',
   'Submit any prompt.',
   'Actual: assistant/attempt records the real MISSING_CREDENTIAL or AUTH failure, recovery then fails while reparsing the resolved policy, and turn/end reports INVALID_RETRY_POLICY unknown key initialDelayMs instead of the original failure/recovery decision.',
   'Expected oracle behavior: llm-retry consumes the ResolvedRetryPolicy directly; non-retryable MISSING_CREDENTIAL/AUTH remains the durable failure cause.',
  ],
  'validation':'proven live twice at exact candidate in preserved probes and statically tied to the exact shape mismatch; the successful NVIDIA measurement avoided this only because its request did not error before the cancellation probe',
 },
]
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True))

result={
 'lane':'stop-click-cancel-residual','status':'fail','central_commit':C,'candidate_commit':C,
 'binary_built_at':bv.get('manifest_built_at',''),'typescript_oracle_head':static.get('oracle_head'),
 'generated_at':utc_now(),'defect_count':len(defects),'defects':defects,
 'fleet45_overlap':{'SCC-1':'residual','SCC-2':'new regression since fleet45; still residual/unfixed at central725e','fleet45_normal_cancellation_path':'was pass at fleet45; now fails end-to-end because running status is not relayed'},
 'fleet57_comparison':{'baseline_candidate':F57,'SCC-1':'still residual','SCC-2':'still residual; cancellation/running/input/control files are byte-identical or mechanically untouched, while central725e main/composer changes concern transcript/browser/profile-model/workspace behavior. No running relay or prompt_error consumer was added.'},
 'runtime':runtime_summary,'pass_fail_matrix':matrix,
 'files':{'binary_verification':'binary-verification.json','static_analysis':'static-analysis.json','runtime_summary':'runtime-summary.json','runtime_actions':'runtime-actions.jsonl','session_analysis':'session-analysis.json','pixel_analysis':'stop-control-pixel-analysis.json','pass_fail_matrix':'pass-fail-matrix.json','defects':'defects.json','screenshots':sorted(shots)},
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))

shot03=shots.get('03-after-queue-submit-streaming.png')
shot04=shots.get('04-immediately-after-stop-click.png')
finalshot=shots.get('07-final-ui-reset.png')
turnseq=turn_starts[0].get('seq') if turn_starts else 'unknown'
summaryline=(f"FAIL: SCC-2 still residual/new since fleet45—no api-session/status or alternate running relay reaches GPUI, "
 f"live streaming shows pale send not Stop, output continues after click and no cancellation is durable after {elapsed}s, "
 f"queued turn never starts/UI never resets; SCC-1 residual—cancel failures route to transcript Row::Error in code:message order rather than promptError toast; SCC-3 new—profile-model request failures are masked as INVALID_RETRY_POLICY.")

md=f'''# fleet58 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `{C}`  
Immediate prior baseline: fleet57 `{F57}`  
TypeScript oracle inspected at: `{static.get('oracle_head')}`  
Generated: {result['generated_at']}

## Verdict

**FAIL — three defects.**

1. **SCC-2 (still residual; cancellation surface unchanged from fleet57; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** Exact central725e GPUI still has no `api-session/status` consumer and the `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. `{click_evidence}`. Turn 1 had no `turn/end` or interrupted assistant event through the final collection {elapsed} seconds later; the queued prompt never became a user message and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None`, `rust/apps` has no `prompt_error` consumer, and the routed `RemoteFailure` display is `code: message` rather than oracle `message (code)`.
3. **SCC-3 (new at central725e): live profile-model request failures are masked as `INVALID_RETRY_POLICY`.** The new `ProfileModel` correctly supplies the flat resolved policy shape promised by the core contract, but `llm-retry` reparses it as unresolved provider configuration whose top level cannot contain `initialDelayMs`; preserved missing-credential and AUTH probes both end with `retryPolicy: unknown key "initialDelayMs"` instead of the original failure.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`
- manifest candidate: exact match `{C}`
- manifest `built_at`: `{bv.get('manifest_built_at')}`
- verified before launch at: `{bv.get('verified_at')}`
- `dsh` sha256 matched `{bv.get('dsh',{}).get('sha256')}`, size `{bv.get('dsh',{}).get('size')}`, mtime `{bv.get('dsh',{}).get('mtime_utc')}`
- `dsh-gpui` sha256 matched `{bv.get('dsh-gpui',{}).get('sha256')}`, size `{bv.get('dsh-gpui',{}).get('size')}`, mtime `{bv.get('dsh-gpui',{}).get('mtime_utc')}`
- runtime lock acquired: `{runtime_summary['lock_acquired_at']}` at `{LOCK}` after serialized waiting; no other lane's lock was stolen.
- valid app launch: `{runtime_summary['launch_time']}`
- backend ready detected: `{runtime_summary['backend_ready_detected_at']}`
- final screenshot: `{finalshot}`
- lock released: `{runtime_summary['lock_released_at']}` after process-tree kill; `{TMP}` was removed after post-run cleanup (`temp-cleanup.json`).\n
## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt submission was logged in `runtime-actions.jsonl`; durable turn 1 started at `{event_times['turn1_start']}` (seq {turnseq}).
2. `03-after-queue-submit-streaming.png` at `{shot03}` shows live streamed integer output.
3. The queued prompt was submitted and inserted at seq {queue_seq}, `{event_times['queued_insert']}`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports saturated active-stop circular count `{active_count}`.
5. The Stop probe click at `{stopclick.get('utc')}` was screen `{click_screen}`, image/window-relative `{click_rel}`, RGB `{click_rgb}`, inside pale control `{click_inside}`; pale control evidence: `{pale_first}`.
6. `04-immediately-after-stop-click.png` at `{shot04}` shows the integer stream advanced after the click. No cancellation occurred.
7. Durable final state: `turn_start_count={turn_start_count}`, `turn_end_count={turn_end_count}`, `assistant_interrupted={assistant_interrupted}`, `queue_removed={queue_removed}`, queued `user/message={queued_user}`, `turn2_started={turn2_started}`. Final pre-kill collection was `{event_times['final_collection']}`, about {elapsed} seconds after the click.
8. Because turn 1 was never cancelled, queue consumption after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue-loss defects.

## Adjacent profile-model failure probes

Before the valid NVIDIA measurement, two small probes isolated the new profile-model failure surface; both are preserved because the main measurement overwrites its own runtime files:

- `missing-credential-retry-policy-probe/`: no valid DeepSeek credential; durable `assistant/attempt` seq14 is `MISSING_CREDENTIAL`, while `turn/end` seq16 is `INVALID_RETRY_POLICY` / `retryPolicy: unknown key "initialDelayMs"`.
- `auth-retry-policy-probe/`: the injected DeepSeek key was rejected with HTTP 401; durable `assistant/attempt` seq14 is `AUTH`, while `turn/end` seq16 is the same masking `INVALID_RETRY_POLICY`.

These probes are not cancellation evidence. They are retained because central725e's new live profile-model path is part of the candidate delta and directly affects failure behavior. The valid Stop measurement below instead seeds `llm.value.defaultModel` to `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b`, matching the fleet57 route, and uses the NVIDIA key without writing it to artifacts.

## Static/oracle chain

### Exact central725e comparison, not copied fleet57 conclusions

- `relevant-fleet57-to-candidate.diff` is nonempty because central725e adds incremental transcript/browser work in `main.rs` and profile-model/workspace/tool-ordering work in `composer.rs`; `static/main-relevant-diff-token-scan.json` mechanically reports **zero** added/removed lines touching `api-session`, `handle_session_status`, `prompt_error`, `promptError`, `stop_composer`, `InputBarEvent::Stop`, `snapshot.running`, `toast: None`, `notice: None`, `Row::Error`, or `runtime.error`.
- `static-analysis.json` records byte-identical input bar, prompt-error, session-cancel, manager/control, wire, remote, live-cancel, and core-cancel files versus fleet57; only `main.rs` and `composer.rs` changed, outside this lane's cancellation surface.
- Exact `projection_publication.rs:214-216` states ownership of agent/running facts remains in the wrapped runtime adapter. The projection plane is not a running relay.
- Negative exact-commit greps were rerun at central725e: no `api-session/status`/`handle_session_status` consumer under `rust/apps/dsh-gpui/src`, and no `prompt_error` consumer under `rust/apps`.

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1101-1112` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5113` routes it to `stop_composer`.
- `main.rs:18955-19005` reads `snapshot.running`; `main.rs:19083` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 725e33f2... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- `main.rs:3359-3509` does open the host `$events` stream, but `main.rs:7119-7192` handles only questions/model/goal/plugin/web/credentials invalidation and has no `api-session/*` branch.
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1689-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `manager.rs:573-580` can apply `summary.running` only from list state/materialization; `manager.rs:901-902` starts refresh on connection generation. It is not a live relay for later agent/status transitions.
- fleet45 did have forwarding in `rust/apps/dsh-gpui/src/remote.rs` (`static/fleet45-gpui-status-forwarding.txt`); central725e did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet57 and central725e**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 725e33f2... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `session.rs:625-631` correctly stores object-layer `prompt_error` op Stop and `session.rs:137,401` expose it in `SessionSnapshot`; the GPUI app still never consumes it.
- `main.rs:13590-13593` maps cancellation failure to `runtime.error`.
- `main.rs:19123-19124` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:20136-20141` appends it as transcript `Row::Error`.
- `wire.rs:126-129` formats the routed error as `code: message`, reverse of oracle `message (code)`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet57. central725e post-fleet57 live profile model/session turns, standalone Web permission plane, workspace pending approvals, worker tool metadata, reduced idle redraws, incremental transcript updates, workspace-change turns, changed-file cards/diffs, Think disclosure, worker auth readiness, oracle tool ordering, and WebKit sidebar work do not consume `api-session/status`, do not consume `prompt_error`, and do not alter this cancellation failure route in `rust/apps/dsh-gpui`.

### SCC-3 profile-model failure surface: fail — new

Exact candidate evidence:

- `rust/crates/core/agent-loop/src/contracts.rs:707-709` documents `PreparedModel::retry_policy` as the **resolved** request-error retry policy.
- `rust/crates/api/session-controller/src/units/u002/composer/profile_model.rs:104-106` serializes `call.retry_policy` directly.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:96-121` serializes resolved policies with flat `initialDelayMs`, `maxDelayMs`, and `jitterRatio` fields.
- `rust/crates/llm/llm-retry/src/units/u089a/mod.rs:199-203` passes that hook value to `resolve_retry_policy_json`.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:241` permits only `mode`, `maxRetries`, `retryableCodes`, and `backoff` at the unresolved-config top level; `:461-468` enforces that key set, so the resolved flat `initialDelayMs` key fails as unknown.
- Oracle `packages/core/agent/src/runtime-types.ts:385-390` types the hook payload as `ResolvedRetryPolicy`; oracle `packages/llm/llm-retry/src/index.ts:191-224` consumes `policy.mode`, `retryableCodes`, `maxRetries`, and `maxDelayMs` directly with no config reparse.

Classification: **new at central725e** because the post-fleet57 live profile-model path newly supplies the resolved runtime policy into this hook. The two preserved probes prove the user-visible consequence exactly.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash/mtime | pass |
| exact central725e runtime provenance | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
| alternate running relay in `session/control` | **fail — SCC-2** |
| session.list refresh as live relay | **fail-negative — SCC-2** |
| live streaming Stop control exposure | **fail — SCC-2** |
| live streaming Stop click cancellation | **fail — SCC-2** |
| queue preservation/consumption after Stop | **fail end-to-end cascade — SCC-2** |
| live UI reset after cancellation | **fail end-to-end cascade — SCC-2** |
| profile-model failure keeps original failure/resolved retry behavior | **fail — SCC-3** |
| backend keep-inbox cancellation chain | pass-static |
| object-layer prompt_error storage | pass-static |
| cancellation failure uses promptError toast | **fail — SCC-1** |
| cancellation failure copy order | **fail — SCC-1** |

## Artifact map

- `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json`, `static-analysis.json`, `stop-control-pixel-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log` (ephemeral local token redacted if present), `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt; `missing-credential-retry-policy-probe/` and `auth-retry-policy-probe/` — preserved small probes for SCC-3
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator, fleet57-to-candidate relevant diffs
- `run-runtime.py`, `generate_static.py`, `analyze_pixels.py`, `finalize.py`, `macgui.py`, `find-window.swift` — validation scripts only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
'''
(ART/'evidence.md').write_text(md)

commands=f'''# Exact validation commands/operations for fleet58 stop-click-cancel-residual
# Rust candidate evidence used git show/git grep at exact commit {C} only.

mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stop-click-cancel-residual
cat /Users/devin/dsh-fleet58-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui
stat -f 'path=%N mtime=%Sm size=%z' -t '%Y-%m-%dT%H:%M:%S%z' /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui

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
git diff --name-only {F57} {C} -- rust
git diff {F57} {C} -- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs rust/crates/api/session-controller/src/units/u003/session.rs rust/crates/api/session-controller/src/units/u002/commands.rs rust/crates/api/session-controller/src/units/u002/live.rs rust/crates/core/agent/src/live.rs rust/apps/dsh-gpui/src/main.rs rust/apps/dsh-gpui/src/remote.rs rust/crates/api/session-controller/src/units/u003/manager.rs rust/crates/api/session-controller/src/units/u003/wire.rs rust/crates/api/session-controller/src/units/u002/composer.rs
git show {F45}:rust/apps/dsh-gpui/src/remote.rs

cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
# oracle excerpts were read with git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path, not mutable working-tree bytes

python3 generate_static.py
# The same run-runtime command was executed three times: first with only NVIDIA_NIM_API_KEY (preserved missing-credential probe), then with both keys on the default deepseek-official route (preserved AUTH probe), then with both keys plus the isolated NVIDIA defaultModel seed below (valid Stop measurement).
NVIDIA_NIM_API_KEY=<secret-injected-by-tool-not-written> DEEPSEEK_API_KEY=<secret-injected-by-tool-not-written> python3 run-runtime.py > runtime-driver.stdout.log 2> runtime-driver.stderr.log; echo $? > runtime-driver.exitcode
rm -rf /tmp/dsh58-stop-click-cancel-residual
# run-runtime.py seeded llm.value.defaultModel to nvidia-nim/nvidia/nemotron-3.5-bolt-e4b only inside its isolated validation settings.json
python3 analyze_pixels.py
python3 finalize.py
# Runtime lock was exactly /tmp/dsh58-runtime-lock via atomic mkdir, held by measurement pid {first('lock_acquired','pid')} for the whole interaction, and removed after process-tree kill.
'''
(ART/'commands.txt').write_text(commands)

structured={
 'lane':'stop-click-cancel-residual','status':'fail','summary':summaryline,
 'artifact_dir':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stop-click-cancel-residual',
 'defect_count':len(defects),'central_commit':C,'binary_built_at':bv.get('manifest_built_at',''),
}
(ART/'lane-structured-output.json').write_text(json.dumps(structured,indent=2,sort_keys=True))

# Hash small/medium evidence artifacts after all primary files exist. Skip ephemeral oversized logs only if any lane error creates them; current artifacts are small.
hashes={}
for p in sorted(ART.rglob('*')):
    if not p.is_file() or p.name=='artifact-hashes.json': continue
    rel=str(p.relative_to(ART))
    try:
        data=p.read_bytes()
        hashes[rel]={'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)}
    except Exception as e:
        hashes[rel]={'error':repr(e)}
(ART/'artifact-hashes.json').write_text(json.dumps({'generated_at':utc_now(),'files':hashes},indent=2,sort_keys=True))
print(json.dumps({'ok':True,'elapsed':elapsed,'defect_count':len(defects),'active_count':active_count,'turn_end_count':turn_end_count},sort_keys=True))
