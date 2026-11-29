#!/usr/bin/env python3
import json,os,re,datetime
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-session-multiclient-residual'
raw=json.load(open(ART+'/runtime-result.json'))
checks=raw.get('checks',{})
text=json.dumps(raw)
m=re.search(r'smc-rid-\d+',text)
rid=m.group(0) if m else None
ids=[]; id_seqs=[]
if rid:
    for rec in (checks.get('events_page_after_prompt') or {}).get('records',[]):
        ev=rec.get('event') or {}; typ=ev.get('type'); data=ev.get('data') or {}
        if typ=='agent/inbox/spliced':
            for msg in data.get('inserted') or []:
                if ((msg.get('source') or {}).get('rpcId')==rid):
                    ids.append(msg.get('id')); id_seqs.append((msg.get('id'),ev.get('seq'),typ))
        elif typ=='user/message' and ((data.get('source') or {}).get('rpcId')==rid):
            ids.append(data.get('id')); id_seqs.append((data.get('id'),ev.get('seq'),typ))
distinct=sorted(set(x for x in ids if x))
def positive_control(key):
    x=checks.get(key) or {}
    return {
      'correct_session_frames_client1':x.get('correct_session_frames_client1'),
      'wrong_session_frames_client1':x.get('wrong_session_frames_client1'),
      'no_wrong_session_frames':x.get('wrong_session_frames_client1')==0,
      'has_correct_session_frame':(x.get('correct_session_frames_client1') or 0)>=1,
    }
cold=checks.get('cold_projection_collision') or {}
expected=cold.get('expected_b_workingDirectory')
actual=cold.get('cold_b_workingDirectory')
canonical_expected=os.path.realpath(expected) if isinstance(expected,str) else expected
cold_correct={
 'wrongly_inherits_live_a_title':cold.get('wrongly_inherits_live_a_title'),
 'wrongly_inherits_live_a_workingDirectory':cold.get('wrongly_inherits_live_a_workingDirectory'),
 'correct_b_title':cold.get('correct_b_title'),
 'expected_b_workingDirectory':expected,
 'canonical_expected_b_workingDirectory':canonical_expected,
 'actual_b_workingDirectory':actual,
 'canonical_working_directory_correct':actual==canonical_expected,
 'raw_correct_b_workingDirectory':cold.get('correct_b_workingDirectory'),
}
rename=checks.get('rename_follow_events') or {}
out={
 'analyzed_at':datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z'),
 'runtime_status':raw.get('status'),
 'duplicate_prompt_corrected':{
   'request_id':rid,
   'message_id_occurrences':ids,
   'message_id_seq_type_occurrences':id_seqs,
   'distinct_message_ids':distinct,
   'distinct_message_id_count':len(distinct),
   'exactly_one_logical_prompt':len(distinct)==1,
   'raw_durable_check':checks.get('duplicate_prompt_durable'),
   'why_raw_script_may_flag_false':'the same admitted user message appears first inside agent/inbox/spliced and later as user/message, so raw request-id/string or carrier-seq counts can double-count one logical prompt'
 },
 'cold_projection_corrected':cold_correct,
 'positive_runtime_results':{
   'two_control_baselines':(checks.get('control_baselines') or {}).get('both_baseline'),
   'two_follow_snapshots':(checks.get('follow_snapshots') or {}).get('both_snapshot'),
   'rename_exactly_once_each_follow':rename.get('exactly_once_each'),
   'rename_seq':rename.get('expected_seq'),
   'rename_client1_seqs':rename.get('client1_seqs'),
   'rename_client2_seqs':rename.get('client2_seqs'),
   'control_projection_after_rename':positive_control('control_projection_after_rename'),
   'control_projection_after_prompt':positive_control('control_projection_after_prompt'),
   'malformed_rename_oracle_normalized':(checks.get('rename_malformed') or {}).get('returned_oracle_normalized'),
   'cold_projection_no_collision':cold_correct['wrongly_inherits_live_a_title'] is False and cold_correct['wrongly_inherits_live_a_workingDirectory'] is False and cold_correct['correct_b_title'] is True and cold_correct['canonical_working_directory_correct'] is True,
   'duplicate_prompt_both_accepted':isinstance(checks.get('duplicate_prompt_responses'),list) and len(checks.get('duplicate_prompt_responses'))==2 and all(isinstance(v,dict) and v.get('accepted') is True for v in checks.get('duplicate_prompt_responses',[])),
 },
 'launch':raw.get('launch'),
 'second_host_launch':checks.get('second_host_launch'),
 'finished_at':raw.get('finished_at'),
 'errors':raw.get('errors'),
}
open(ART+'/runtime-analysis.json','w').write(json.dumps(out,indent=2))
print(json.dumps(out,indent=2))
