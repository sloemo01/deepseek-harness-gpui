#!/usr/bin/env python3
import json,pathlib,datetime,os,hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/stop-click-cancel-residual')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read_json(p,default=None):
    try:return json.loads(p.read_text())
    except Exception:return default
def read_actions():
    out=[]
    p=ART/'runtime-actions.jsonl'
    if not p.exists():return out
    for line in p.read_text(errors='replace').splitlines():
        try:out.append(json.loads(line))
        except Exception:pass
    return out
def ms_iso(v):
    if isinstance(v,(int,float)) and v>0:
        return datetime.datetime.fromtimestamp(v/1000,datetime.UTC).isoformat().replace('+00:00','Z')
    return None
def nested_reason(reason):
    if isinstance(reason,dict):
        if reason.get('kind')=='aborted' and isinstance(reason.get('reason'),dict):
            return reason.get('kind')+'/'+str(reason['reason'].get('kind'))
        return str(reason.get('kind'))
    return str(reason)
def main():
    actions=read_actions(); by={}
    for a in actions: by.setdefault(a.get('action'),[]).append(a)
    binary=read_json(ART/'binary-verification.json',{})
    static=read_json(ART/'static-analysis.json',{})
    session=read_json(ART/'session-analysis.json',{}) or {}
    exitcode=(ART/'runtime-driver.exitcode').read_text().strip() if (ART/'runtime-driver.exitcode').exists() else None
    shots=[]
    for a in by.get('screenshot',[]):
        shots.append({'file':a.get('file'),'utc':a.get('utc'),'sha256':a.get('sha256'),'bytes':a.get('bytes')})
    stopclicks=[]
    for a in by.get('click',[]):
        if 'stop' in str(a.get('label')): stopclicks.append(a)
    reasons=session.get('turn_end_reasons') or []
    reason_text=[nested_reason(x) for x in reasons]
    first_seq=session.get('first_turn_end_seq'); qseq=session.get('queue_insert_seq')
    queue_before_end=isinstance(first_seq,int) and isinstance(qseq,int) and qseq<first_seq
    turn1_aborted=bool(reason_text) and reason_text[0]=='aborted/user'
    stream_proven=session.get('assistant_stream_time0') is not None
    runtime_events_complete=bool(session.get('primary_inserted') and session.get('queued_inserted') and session.get('first_turn_end_seq') is not None)
    cancel_pass=bool(stream_proven and session.get('assistant_interrupted') and turn1_aborted)
    queue_pass=bool(queue_before_end and session.get('queued_removed') and session.get('queued_user_message') and session.get('turn2_start'))
    blue_before=(by.get('blue_detection_before_stop') or [{}])[-1]
    blue_final=(by.get('blue_detection_final') or [{}])[-1]
    before_circ=len(blue_before.get('circular') or [])
    final_circ=session.get('final_saturated_blue_circular_count')
    if final_circ is None: final_circ=len(blue_final.get('circular') or [])
    ui_reset_pass=bool(before_circ>0 and final_circ==0)
    manifest_exact=bool(binary.get('exact_commit_matches') and binary.get('dsh',{}).get('sha256_matches') and binary.get('dsh-gpui',{}).get('sha256_matches'))
    runtime_valid=bool(manifest_exact and by.get('lock_acquired') and by.get('launched') and (by.get('runtime_done') or runtime_events_complete))
    # Matrix: static facts are exact-commit evidence; runtime rows are pass only with a valid serialized measurement.
    matrix=[
      {'check':'runtime binary manifest exactness and sha256/mtime freshness','result':'pass' if manifest_exact else 'blocked','evidence':f"binary-verification.json; exact={binary.get('exact_commit_matches')}; built_at={binary.get('manifest_built_at')}; verified_at={binary.get('verified_at')}"},
      {'check':'Rust InputBar primary-stop derivation mechanically matches oracle shape','result':'pass-static','evidence':'candidate input_bar.rs:152-240 vs oracle InputBar.tsx:366-407; exact excerpts in static/candidate-input-bar.txt and static/oracle-inputbar.txt'},
      {'check':'Rust primary click emits Stop and reaches session.cancel','result':'pass-static','evidence':'input_bar.rs:635-641 emits InputBarEvent::Stop; main.rs:5068 routes to stop_composer; main.rs:13512-13525 awaits session.cancel'},
      {'check':'Cancel operation is specified/implemented to preserve queued inbox work','result':'pass-static','evidence':'u002/commands.rs:837-860 -> u002/live.rs:268-272 -> core agent live.rs:995-1023; oracle commands.ts:523-541 and agent.ts:189-199'},
      {'check':'Live streaming Stop click cancellation','result':'pass' if runtime_valid and cancel_pass else ('blocked' if not runtime_valid else 'fail'),'evidence':f"stream_time0={ms_iso(session.get('assistant_stream_time0')) or session.get('assistant_stream_time0')}; interrupted={session.get('assistant_interrupted')}; turn1_reason={reason_text[0] if reason_text else None}; stop_clicks={len(stopclicks)}; runtime_valid={runtime_valid}"},
      {'check':'Live queue preservation after Stop','result':'pass' if runtime_valid and queue_pass else ('blocked' if not runtime_valid else 'fail'),'evidence':f"queue_insert_seq={qseq}; turn1_end_seq={first_seq}; queue_inserted_before_turn1_end={queue_before_end}; queue_remove_seq={session.get('queue_remove_seq')}; queued_user_message={session.get('queued_user_message')}; turn2_start={session.get('turn2_start')}"},
      {'check':'Live UI reset after cancellation/queued completion','result':'pass' if runtime_valid and ui_reset_pass else ('blocked' if not runtime_valid else 'fail'),'evidence':f"active blue circular count before={before_circ}, final={final_circ}; final screenshot={shots[-1] if shots else None}"},
      {'check':'Cancellation failure uses composer promptError toast rather than shell transcript error row','result':'fail','defect':'SCC-1','evidence':'main.rs:13518-13521 writes cancellation failure to runtime.error; main.rs:18843-18844 hardcodes notice/toast None; main.rs:19745-19750 renders runtime.error as transcript Row::Error; exact grep shows zero prompt_error references in rust/apps'},
    ]
    defect={
      'id':'SCC-1','status':'open','classification':'residual from fleet45/fleet47; central2af left the failure-surface routing unchanged','fleet45_overlap':'residual','severity':'user-visible failure-reporting defect',
      'title':'Stop/cancel failures bypass the composer promptError toast and are rendered as shell transcript error rows',
      'exact_candidate_evidence':[
        'rust/crates/api/session-controller/src/units/u003/session.rs:625-631 records object-state prompt_error on cancellation failure',
        'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:52-74 ports the oracle promptError copy',
        'exact git grep at 2af33fae finds no prompt_error or prompt_error_toast_text consumer under rust/apps',
        'rust/apps/dsh-gpui/src/main.rs:13518-13521 stores cancellation failure in runtime.error',
        'rust/apps/dsh-gpui/src/main.rs:18843-18844 hardcodes InputBarFacts notice/toast to None',
        'rust/apps/dsh-gpui/src/main.rs:19745-19750 appends runtime.error as transcript Row::Error'],
      'oracle_refs':static.get('oracle_refs',[]),
      'reproduction':['Open a live ordinary GPUI session and start a turn.','Make session cancellation fail or be rejected (for example writer-held/session-in-use or an injected host cancellation failure).','Click the composer square Stop control.','Oracle expectation: transient composer promptError toast, with session-in-use copy for writer-held; no shell-created transcript error row.','Candidate actual by exact-source routing: failure text is assigned to runtime.error and rendered as Row::Error in the transcript; InputBarFacts.toast is always None so the ported promptError surface cannot appear.'],
      'validation':'proven statically at exact candidate; normal-cancellation live path assessed separately in this lane when runtime measurement is valid'
    }
    event_times={
      'assistant_stream_time0':ms_iso(session.get('assistant_stream_time0')),
      'queue_insert':ms_iso(session.get('queue_insert_time')),
      'turn1_end':ms_iso(session.get('turn1_end_time')),
      'turn2_end':ms_iso(session.get('turn2_end_time')),
    }
    runtime={
      'valid_measurement':runtime_valid,'driver_exitcode':exitcode,
      'binary_built_at':binary.get('manifest_built_at',''),'binary_verified_at':binary.get('verified_at'),
      'lock_acquired_at':(by.get('lock_acquired') or [{}])[-1].get('utc'),
      'launch_time':(by.get('launch') or [{}])[-1].get('launch_utc') or (by.get('launch') or [{}])[-1].get('utc'),
      'backend_ready_wait':(by.get('backend_ready_wait') or [{}])[-1],
      'process_id':(by.get('launched') or [{}])[-1].get('pid'),
      'screenshots':shots,'event_times_utc':event_times,
      'stop_clicks':stopclicks,
      'blue_circular_before_stop':before_circ,'blue_circular_final':final_circ,
      'queue':{'insert_seq':qseq,'insert_before_turn1_end':queue_before_end,'turn1_end_seq':first_seq,'remove_seq':session.get('queue_remove_seq'),'queued_user_message':session.get('queued_user_message'),'turn2_start':session.get('turn2_start'),'turn2_completed':session.get('turn2_completed')},
      'turn_end_reasons':reason_text,
      'cleanup':'run-runtime.py kills its process tree, releases only its own mkdir lock, and removes /tmp/dsh50-stop-click-cancel-residual in finally',
    }
    summary=(
      'Exact-candidate static proof: SCC-1 remains residual (cancel failures route to runtime.error transcript Row::Error; InputBar promptError toast is unwired). '
      + (f"Runtime valid: streaming Stop cancellation {'passed' if cancel_pass else 'did not pass'}, queue preservation {'passed' if queue_pass else 'did not pass'}, UI reset {'passed' if ui_reset_pass else 'not proven'}. " if runtime_valid else 'Runtime measurement blocked/incomplete; see runtime rows. ')
      + 'Lane remains fail because the failure behavior defect is exact-source proven.'
    )
    result={
      'lane':'stop-click-cancel-residual','status':'fail','summary':summary,'artifact_dir':str(ART),'defect_count':1,'central_commit':COMMIT,'candidate_commit':COMMIT,'binary_built_at':binary.get('manifest_built_at','') if manifest_exact else '',
      'typescript_oracle_head':ORACLE,'generated_at':utc(),'defects':[defect],'pass_fail_matrix':matrix,'runtime':runtime,
      'fleet45_overlap':{'SCC-1':'residual','live streaming/queue/UI-reset':'revalidated at exact candidate when runtime valid; older runtime evidence otherwise treated stale'},
      'files':{'static_analysis':'static-analysis.json','binary_verification':'binary-verification.json','runtime_actions':'runtime-actions.jsonl','session_analysis':'session-analysis.json','pass_fail_matrix':'pass-fail-matrix.json','screenshots':[s['file'] for s in shots]},
    }
    (ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2,sort_keys=True))
    (ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True))
    (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    # Evidence markdown, concise but exact.
    lines=[]
    lines += ['# stop-click-cancel-residual — fleet50 central2af evidence','',f'Candidate: `{COMMIT}`. TypeScript oracle: `{ORACLE}` (read-only).',f'Generated: `{result["generated_at"]}`.','']
    lines += ['## Verdict','',summary,'']
    lines += ['## Runtime measurement','']
    if runtime_valid:
      lines += [f"- Manifest/binary: exact candidate, built `{runtime['binary_built_at']}`, verified `{runtime['binary_verified_at']}`."]
      lines += [f"- Lock acquired `{runtime['lock_acquired_at']}`; launched pid `{runtime['process_id']}` at `{runtime['launch_time']}`."]
      lines += [f"- Stop clicks: `{len(stopclicks)}`; first at `{(stopclicks[0].get('utc') if stopclicks else None)}`."]
      lines += [f"- Stream time0 `{event_times['assistant_stream_time0']}`; turn1 end `{event_times['turn1_end']}` reason `{reason_text[0] if reason_text else None}`; interrupted=`{session.get('assistant_interrupted')}`."]
      lines += [f"- Queue insert seq `{qseq}` before turn1 end seq `{first_seq}`: `{queue_before_end}`; removal seq `{session.get('queue_remove_seq')}`; queued user message=`{session.get('queued_user_message')}`; turn2 start=`{session.get('turn2_start')}`."]
      lines += [f"- Active blue circular control count before `{before_circ}`, final `{final_circ}`."]
    else:
      lines += ['- Runtime measurement was blocked or incomplete; inspect `runtime-actions.jsonl`, driver logs, and `manifest-poll.jsonl`. No stale binary was used.']
    lines += ['','## Exact-candidate static findings','']
    lines += ['- Normal Stop path: `input_bar.rs:175` derives primary-stop; `:640-641` emits `InputBarEvent::Stop`; `main.rs:5068` routes to `stop_composer`; `main.rs:13512-13525` invokes `session.cancel()`.']
    lines += ['- Queue preservation: `u002/commands.rs:837-860` -> `u002/live.rs:268-272` -> `core/agent/live.rs:995-1023`; bool `true` is `keep_inbox`, matching oracle `commands.ts:523-541` and `agent-loop/src/agent.ts:189-199`.']
    lines += ['- UI reset mechanism: `main.rs:18675-18699` projects `session.snapshot().running` into InputBar facts; `u003/session.rs:1007-1028` owns running-bit updates.']
    lines += ['- SCC-1 residual: `u003/session.rs:625-631` writes object-state `prompt_error`, but `rust/apps` has zero consumers. `main.rs:13518-13521` instead writes cancellation failure to `runtime.error`; `main.rs:18843-18844` hardcodes composer `notice`/`toast` to `None`; `main.rs:19745-19750` renders `runtime.error` as transcript `Row::Error`. Oracle surface: `InputBar.tsx:71`, `:123-141`, `:437-447`; rejection intentionally swallowed at `apply.ts:262-266`.']
    lines += ['','## Pass/fail matrix','','See `pass-fail-matrix.json` (machine-readable) and `result.json`.','','## Artifact map','']
    lines += ['- `static-analysis.json`, `static/`: exact commit/oracle excerpts and grep output.','- `binary-verification.json`: sha256/size/mtime comparison against fleet50 manifest.','- `runtime-actions.jsonl`, `gpui-stdout.log`, `gpui-stderr.log`, screenshots: serialized GUI measurement.','- `session-analysis.json`, `session-events-excerpt.txt`: durable event evidence.','- `run-runtime.py`, `macgui.py`, `find-window.swift`: exact evidence tooling used.','- `commands.txt`: command inventory.']
    (ART/'evidence.md').write_text('\n'.join(lines)+'\n')
    print(json.dumps({'result':str(ART/'result.json'),'runtime_valid':runtime_valid,'cancel_pass':cancel_pass,'queue_pass':queue_pass,'ui_reset_pass':ui_reset_pass},indent=2))
if __name__=='__main__':main()
