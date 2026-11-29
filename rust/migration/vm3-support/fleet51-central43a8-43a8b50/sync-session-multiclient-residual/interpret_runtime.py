#!/usr/bin/env python3
import json, os, datetime
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/sync-session-multiclient-residual'
r=json.load(open(ART+'/runtime-result.json'))
c=r.get('checks',{})
page=c.get('events_page_after_prompt') or {}
records=page.get('records') or page.get('events') or []
# Wire shape is normally {'records':[{'event':...}], 'hasMore':...}; tolerate value nesting.
if isinstance(page,dict) and 'records' in page: records=page.get('records') or []
events=[]
for rec in records:
 ev=rec.get('event') if isinstance(rec,dict) else None
 if isinstance(ev,dict): events.append(ev)
user=[e for e in events if e.get('type')=='user/message']
rid=None
for e in events:
 txt=json.dumps(e)
 if 'smc-rid-' in txt:
  # requestId can be at data.requestId or nested rpcId depending on event type.
  data=e.get('data') or {}
  rid=data.get('requestId') or data.get('rpcId') or rid
if rid is None:
 # fallback extract from duplicate prompt responses/raw durable text
 import re
 m=re.search(r'smc-rid-[0-9]+',json.dumps(page))
 rid=m.group(0) if m else ''
bytype={}
for e in events:
 if rid and rid in json.dumps(e): bytype[e.get('type','?')]=bytype.get(e.get('type','?'),0)+1
ids=[]
for e in user:
 data=e.get('data') or {}
 ids.append(data.get('id') or data.get('messageId') or data.get('eventId') or json.dumps(data,sort_keys=True)[:80])
cp=c.get('control_projection_after_prompt',{})
cr=c.get('control_projection_after_rename',{})
rm=c.get('rename_malformed',{})
out={
 'interpreted_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),
 'durable_event_count':len(events),
 'durable_user_message_count':len(user),
 'durable_user_message_ids':ids,
 'distinct_durable_user_message_ids':sorted(set(ids)),
 'request_id_occurrences_by_event_type':bytype,
 'single_logical_prompt_admitted_once':len(user)==1,
 'rename_exactly_once_each':(c.get('rename_follow_events') or {}).get('exactly_once_each'),
 'rename_follow_seqs_client1':(c.get('rename_follow_events') or {}).get('client1_seqs'),
 'rename_follow_seqs_client2':(c.get('rename_follow_events') or {}).get('client2_seqs'),
 'control_after_prompt_correct_client1':cp.get('correct_session_frames_client1'),
 'control_after_prompt_wrong_client1':cp.get('wrong_session_frames_client1'),
 'control_after_rename_frame_count_client1':len(cr.get('client1') or []),
 'control_after_rename_frame_count_client2':len(cr.get('client2') or []),
 'events_page_available':bool(events),
 'rename_malformed_returned_raw_input':rm.get('returned_raw_input'),
 'rename_malformed_returned_oracle_normalized':rm.get('returned_oracle_normalized'),
 'cold_projection_collision':c.get('cold_projection_collision'),
 'cold_projection_b_after_restart':c.get('cold_projection_b_after_restart'),
 'launch':r.get('launch'),
 'finished_at':r.get('finished_at'),
 'note':'Duplicate-prompt ownership is judged by one admitted logical user message; rpcId may legitimately appear in both agent/inbox/spliced and user/message.'
}
json.dump(out,open(ART+'/runtime-interpretation.json','w'),indent=2)
print(json.dumps(out,indent=2))
