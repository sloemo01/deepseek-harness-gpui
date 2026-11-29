#!/usr/bin/env python3
import json, pathlib, datetime, hashlib, os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/prompt-error-cancel-surface')
COMMIT='71192adb8480ad4c6102f808a241edc620829e61'
BUILT='2026-11-29T13:05:31.842708+00:00'
now=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
actions=[]
if (ART/'runtime-actions.jsonl').exists():
    for line in (ART/'runtime-actions.jsonl').read_text().splitlines():
        try: actions.append(json.loads(line))
        except Exception: pass
by={}
for a in actions: by.setdefault(a.get('action'),[]).append(a)
lock_acquired=(by.get('lock_acquired') or [None])[-1]
launch=(by.get('launch') or [None])[-1]
launched=(by.get('launched') or [None])[-1]
ready=(by.get('backend_ready_wait') or [None])[-1]
shots=by.get('screenshot',[])
blue=by.get('blue_detection_before_host_kill',[])
hostkill=by.get('host_child_killed',[])
clicks=by.get('click',[])
exception=(by.get('runtime_exception') or [None])[-1]
lock_timeout=bool(by.get('lock_timeout'))
lock_release=(by.get('lock_release') or [None])[-1]
runtime_done=bool(by.get('runtime_done'))
start=(by.get('runtime_script_start') or [{}])[0].get('utc')
verified=(by.get('binary_verified') or [{}])[0].get('utc')
active_stop_detected=any(x.get('circular') for x in blue)
cancel_lines=(by.get('cancel_trace_lines') or [{}])[-1].get('lines',[])
shot_times=[x.get('utc') for x in shots]
shot_files=[x.get('file') for x in shots]
shot_hashes={x.get('file'):x.get('sha256') for x in shots}
shot34_same=shot_hashes.get('03-immediately-after-failed-stop.png') is not None and shot_hashes.get('03-immediately-after-failed-stop.png')==shot_hashes.get('04-after-toast-window.png')
if runtime_done and active_stop_detected:
    cancel_result='corroborating-stop-click'
    reason=('Exact binary launched under the serialized lock; an active saturated-blue circular stop control was detected before host failure injection, the supervised host child was killed, and the detected control was clicked. '
            'Post-failure screenshots corroborate the runtime.error transcript-row/no-composer-toast surface. There is no cancel RPC trace in the product log, so exact-source wiring remains the decisive cancel-specific evidence.')
elif runtime_done:
    cancel_result='inconclusive-corroborating'
    reason=('Exact binary launched under the serialized lock and failure injection completed, but no active circular stop control was proven before the fallback click. '
            'Screenshots may corroborate the generic runtime.error transcript surface, not a proven cancel failure; exact-source wiring remains decisive.')
elif lock_timeout or not lock_acquired:
    cancel_result='blocked-lock-contention'
    reason=('The exact fresh binaries were hash-verified, but the lane did not acquire /tmp/dsh56-runtime-lock within the serialized runtime attempt window; no dsh/dsh-gui process was launched. '
            'This does not weaken the exact-source defect proof because the relevant implementation is byte-identical to the fleet55 residual path.')
else:
    cancel_result='incomplete'
    reason=(exception or {}).get('error','runtime incomplete')
runtime={
 'attempted': True,
 'script_started_at': start,
 'binary_verified_at': verified,
 'lock': {
   'path':'/tmp/dsh56-runtime-lock',
   'acquired': bool(lock_acquired),
   'acquired_at': (lock_acquired or {}).get('utc'),
   'owner_pid': (lock_acquired or {}).get('pid'),
   'released_at': (lock_release or {}).get('utc'),
   'timeout': lock_timeout,
 },
 'launched_at': (launch or {}).get('launch_utc'),
 'app_pid': (launched or {}).get('pid'),
 'backend_ready': (ready or {}).get('ready'),
 'active_stop_detected': active_stop_detected,
 'blue_probe_count': len(blue),
 'host_children_killed': len(hostkill),
 'stop_click_events': [x for x in clicks if 'stop' in str(x.get('label'))],
 'screenshot_times': shot_times,
 'screenshot_files': shot_files,
 'post_failure_screenshots_byte_identical': shot34_same,
 'cancel_trace_lines': cancel_lines,
 'cancel_specific_result': cancel_result,
 'reason': reason,
 'driver_exitcode': (ART/'runtime-driver.exitcode').read_text().strip() if (ART/'runtime-driver.exitcode').exists() else None,
}
(ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2,sort_keys=True))

defect={
 'id':'PE-CANCEL-1',
 'title':'promptError composer surface is unwired and cancel failures are misrouted to transcript rows',
 'severity':'major',
 'classification':'residual',
 'fleet45_overlap':'residual',
 'fleet54_overlap':'residual',
 'fleet55_overlap':'residual; focused implementation byte-identical at 71192adb',
 'oracle_refs':{
  'cancel_publication':'packages/api/session-controller/src/client/sessions/session.ts:371-388',
  'composer_subscription':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71',
  'toast_copy':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141',
  'toast_render':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:437-447; packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,73-101',
  'no_transcript_surface':'packages/client/ui-conversation/src/client/apply.ts:262-265',
  'tests':'packages/api/session-controller/tests/session.client.spec.ts:918-927,1151-1156,1312-1319; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:2123-2134',
 },
 'exact_candidate_refs':{
  'object_pass':'rust/crates/api/session-controller/src/units/u003/session.rs:608-633; snapshot field at 137 and projection at 401',
  'apps_absence':'zero exact-commit grep hits for prompt_error/PromptError/promptError under rust/apps at 71192adb',
  'composer_projection_omission':'rust/apps/dsh-gpui/src/main.rs:930-957 composer projection values omit promptError',
  'facts_unwired':'rust/apps/dsh-gpui/src/main.rs:18925-18926 hardcode notice: None, toast: None',
  'cancel_misroute':'rust/apps/dsh-gpui/src/main.rs:13530-13543',
  'transcript_row':'rust/apps/dsh-gpui/src/main.rs:19262-19282 and 19935-19940',
  'dead_correct_helpers':'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74; rust/crates/client/ui-core/src/states.rs:439-456',
  'static_toast_renderer':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:787-805',
  'wrong_copy_order':'rust/crates/api/session-controller/src/units/u003/wire.rs:126-129',
 },
 'reproduction':[
  'Open a GPUI session with a running turn.',
  'Force session/cancel or subagents/interruptByUser to return a business/transport failure.',
  'Press the composer Stop control.',
  'Oracle: transient composer toast `<message> (<code>)`; no transcript error row.',
  'Candidate exact-source behavior: no composer toast can appear because rust/apps never reads prompt_error and production InputBarFacts hardcode toast None; the failure is written to runtime.error and rendered as transcript Row::Error in `code: message` order.',
 ],
}
checks=[
 {'id':'object-cancel-failure-publication','result':'pass','oracle':'session.ts:371-388; session.client.spec.ts:918-927,1151-1156','candidate':'rust/crates/api/session-controller/src/units/u003/session.rs:608-633','evidence':'cancel Err stores PromptError { op: Stop, error } and marks dirty; snapshot exposes prompt_error at session.rs:137,401'},
 {'id':'gpui-reads-prompt-error','result':'fail','oracle':'InputBar.tsx:71 subscribes useSession(s => s.promptError)','candidate':'rust/apps exact-commit grep','evidence':'zero hits for prompt_error/PromptError/promptError under rust/apps; static-grep.log'},
 {'id':'composer-facts-carry-toast','result':'fail','oracle':'InputBar.tsx:437-447 renders keyed Toast when toast non-null','candidate':'rust/apps/dsh-gpui/src/main.rs:18925-18926','evidence':'production InputBarFacts hardcode notice: None and toast: None; ComposerProjectionValues at main.rs:930-957 also omits promptError'},
 {'id':'ordinary-copy-order','result':'fail','oracle':'InputBar.tsx:138-140 and input-bar.client.spec.tsx:2123-2134 expect boom (session/agent-busy)','candidate':'main.rs:13536-13539 plus wire.rs:126-129','evidence':'actual path uses RemoteFailure Display formatted `code: message`; correct `message (code)` helpers exist but have no production app caller'},
 {'id':'transient-toast-lifecycle','result':'fail-latent','oracle':'Toast.tsx:7-20,46-60,73-101: 3s hold + 1s fade then onDone; body portal role=alert','candidate':'ui-conversation input_bar.rs:787-805','evidence':'native facts.toast branch is a static inline row with no timer/fade/onDone; latent because production facts.toast is always None'},
 {'id':'cancel-failure-transcript-routing','result':'fail','oracle':'apply.ts:262-265 swallows stop rejection because failure is published through Session promptError; no transcript row','candidate':'main.rs:13530-13543 and 19935-19940','evidence':'cancel Err assigns runtime.error = Some(error.to_string()); conversation appends runtime_error as transcript_rows Row::Error seq 0'},
 {'id':'fleet45-fleet54-fleet55-overlap','result':'residual','oracle':'n/a','candidate':'focused-comparison.json','evidence':'session.rs/wire.rs/prompt_error.rs/ui-core states.rs whole files byte-identical to fleet55 973e2052; stop_composer, facts tail, runtime-error row, and toast renderer focused regions byte-identical'},
 {'id':'binary-freshness','result':'pass','oracle':'n/a','candidate':'/Users/devin/dsh-fleet56-runtime/build-manifest.json','evidence':'manifest candidate exact; sha256 and size match for dsh and dsh-gpui; binary-verification.json; built_at 2026-11-29T13:05:31.842708+00:00'},
 {'id':'runtime-cancel-failure-reproduction','result':cancel_result,'oracle':'transient composer toast, absent after 4s','candidate':'run-runtime.py','evidence':reason},
]
matrix={'lane':'prompt-error-cancel-surface','candidate_commit':COMMIT,'oracle_head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96','generated_at':now,'checks':checks,'defects':[defect]}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True))
# Evidence markdown from draft template.
draft=(ART/'evidence-draft.md').read_text()
if runtime['lock']['acquired']:
    rs=(f"Binary verification is in [`binary-verification.json`](binary-verification.json): manifest candidate exact, built at `{BUILT}`, sha256/size matched for both binaries at `{verified}`. "
        f"The driver acquired `/tmp/dsh56-runtime-lock` at `{runtime['lock']['acquired_at']}` (owner pid `{runtime['lock']['owner_pid']}`), launched exact `/Users/devin/dsh-fleet56-runtime/dsh-gpui` at `{runtime['launched_at']}` (pid `{runtime['app_pid']}`), and released the lock at `{runtime['lock']['released_at']}`. "
        f"Screenshot times: `{', '.join(str(x) for x in shot_times)}`. Active-stop detection: `{active_stop_detected}`; host children killed: `{len(hostkill)}`. Runtime result: **{cancel_result}** — {reason} Machine details are in [`runtime-summary.json`](runtime-summary.json) and [`runtime-actions.jsonl`](runtime-actions.jsonl).")
else:
    foreign=(ART/'foreign-lock-owner-at-block.txt').read_text().strip().replace('\n','; ') if (ART/'foreign-lock-owner-at-block.txt').exists() else 'foreign lane lock present'
    rs=(f"Binary verification is in [`binary-verification.json`](binary-verification.json): manifest candidate exact, built at `{BUILT}`, sha256/size matched for both binaries at `{verified}`. "
        f"No candidate process was launched because `/tmp/dsh56-runtime-lock` remained owned by other fleet lanes during the serialized attempt window (example owner: `{foreign}`); the lane never stole the lock. Runtime result: **{cancel_result}** — {reason} "
        "The verdict does not depend on runtime because exact immutable candidate source mechanically proves the routing mismatch and the focused implementation is byte-identical to the fleet55 residual path.")
evidence=draft.replace('GENERATED_AT',now).replace('RUNTIME_SECTION',rs)
evidence=evidence.replace('`rust/apps/dsh-gpui/src/main.rs:18925-18926` still says `notice: None, toast: None`.','`rust/apps/dsh-gpui/src/main.rs:18925-18926` still says `notice: None, toast: None`. The retained typed composer projection struct at `main.rs:930-957` likewise contains stats/token/context fields only, with no promptError seat.')
(ART/'evidence.md').write_text(evidence)
summary=('FAIL: fleet45/fleet54/fleet55 PE-CANCEL-1 is residual at exact candidate 71192adb. Object-layer cancel failures correctly land in SessionSnapshot.prompt_error op=Stop, but rust/apps never reads prompt_error, production composer facts hardcode toast=None, and stop_composer instead writes failures to runtime.error rendered as transcript Row::Error in `code: message` order. Focused implementation is byte-identical to fleet55; oracle expects a transient composer toast `message (code)` and no transcript row. Runtime: '+cancel_result+'.')
result={
 'lane':'prompt-error-cancel-surface',
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(ART),
 'defect_count':1,
 'central_commit':COMMIT,
 'binary_built_at':BUILT if runtime['lock']['acquired'] else '',
 'candidate_commit_timestamp':'2026-11-29T04:54:52-08:00',
 'oracle':'/Users/devin/repos/deepseek-harness',
 'oracle_head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'binary':{
   'manifest':'/Users/devin/dsh-fleet56-runtime/build-manifest.json',
   'built_at':BUILT,
   'freshness':'pass',
   'verified_at':verified,
   'dsh_sha256':'961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649',
   'dsh_gpui_sha256':'965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461',
 },
 'runtime':runtime,
 'defects':[defect],
 'evidence_files':sorted(p.name for p in ART.iterdir() if p.is_file() and p.name not in {'artifact-hashes.json','result.json'}),
 'generated_at':now,
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
# small artifact hashes after writing result; excludes screenshots? include all small files and screenshot hashes too, no binaries copied.
h={}
for p in sorted(ART.iterdir()):
 if p.is_file() and p.name!='artifact-hashes.json':
  h[p.name]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'bytes':p.stat().st_size}
(ART/'artifact-hashes.json').write_text(json.dumps(h,indent=2,sort_keys=True))
print(json.dumps({'status':'fail','runtime':cancel_result,'active_stop_detected':active_stop_detected,'lock_acquired':bool(lock_acquired),'result':str(ART/'result.json')},indent=2))
