#!/usr/bin/env python3
"""Extract wire/events/results/durable-effect evidence from this lane's serialized runtime run."""
import json,sys,time,os
from pathlib import Path
ART=Path(sys.argv[1] if len(sys.argv)>1 else '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/file-rwe-tools-residual')
events=[]
for line in (ART/'runtime-events.jsonl').read_text().splitlines():
    if line.strip(): events.append(json.loads(line))
page=next((e['data'] for e in reversed(events) if e.get('kind')=='session-events-page'),{})
records=page.get('records',[])
evs=[r.get('event',r) for r in records]
launch=next((e['data'] for e in events if e.get('kind')=='launch'),{})
ready=next((e for e in events if e.get('kind')=='ready'),{})
settled=next((e for e in reversed(events) if e.get('kind')=='settled'),{})
probe=next((e['data'] for e in reversed(events) if e.get('kind')=='probe-complete'),{})
# Extract model wire.
system_messages=[]; headers=[]
for ev in evs:
    if ev.get('type')=='system/message': system_messages.append(ev.get('data',{}).get('message',{}))
    if ev.get('type')=='request/header': headers.append(ev.get('data',{}).get('header',{}))
header=headers[0] if headers else {}
tools={t.get('name'):t for t in header.get('tools',[])}
file_schemas={k:tools.get(k) for k in ('read','write','edit') if k in tools}
# Tool calls/results, normalizing durable shape.
calls=[]; results=[]
for ev in evs:
    data=ev.get('data') or {}
    if ev.get('type')=='tool/call':
        calls.append({'seq':ev.get('seq'),'time':ev.get('time'),'name':data.get('name'),'callId':data.get('callId'),'arguments':data.get('arguments')})
    elif ev.get('type')=='tool/result':
        msg=data.get('message') or {}
        text='\n'.join(c.get('text','') for c in msg.get('content',[]) if isinstance(c,dict) and c.get('type')=='text')
        results.append({'seq':ev.get('seq'),'time':ev.get('time'),'callId':msg.get('toolCallId'),'isError':msg.get('isError'),'meta':data.get('meta'),'error':data.get('error'),'text':text})
# associate names
byid={c['callId']:c for c in calls}
for r in results: r['name']=byid.get(r['callId'],{}).get('name')
# Focused confirmations.
big=[r for r in results if r['name']=='read' and 'big.txt' in json.dumps(byid.get(r['callId'],{}).get('arguments',''))]
capped=[]
for r in results:
    args=byid.get(r['callId'],{}).get('arguments') or ''
    if r['name']=='read' and 'capped.txt' in args: capped.append(r)
metas=[{'name':r['name'],'meta':r['meta'],'isError':r['isError']} for r in results if r['name'] in ('read','write','edit')]
wire_absent={name:{'sandbox_permissions': name in file_schemas and 'sandbox_permissions' not in json.dumps(file_schemas[name].get('parameters',{})), 'justification': name in file_schemas and 'justification' not in json.dumps(file_schemas[name].get('parameters',{}))} for name in ('write','edit')}
analysis={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'binary':{'path':launch.get('binary'),'launch_timestamp':launch.get('launch_timestamp'),'pid':launch.get('pid')},
 'timestamps':{
   'host_launch_at':launch.get('launch_timestamp'),
   'host_ready_log_at':ready.get('t'),
   'turn_wait_log_at':settled.get('t'),
   'driver_probe_log_at':next((e.get('t') for e in reversed(events) if e.get('kind')=='probe-complete'),None),
   'screenshot_at':None,
   'screenshot_note':'No GUI screenshot: unary RPC backend validation; presentation checked through exact GPUI card derivation and durable metadata.'
 },
 'host':{'url':(ready.get('data') or {}).get('url')},
 'model_wire':{
   'system_message_count':len(system_messages),
   'system_prompt_sources':[m.get('source') for m in system_messages[:3]],
   'system_prompt_content_counts':[len(m.get('content') or []) for m in system_messages[:3]],
   'tool_names':list(tools),
   'file_tool_schemas':file_schemas,
   'write_edit_escalation_fields_absent':wire_absent,
 },
 'events':{
   'total_records':len(evs),
   'tool_call_count':len(calls),
   'tool_result_count':len(results),
   'turn_end_count':sum(1 for e in evs if e.get('type')=='turn/end'),
   'tool_sequence':[c['name'] for c in calls],
 },
 'tool_calls':calls,
 'tool_results':results,
 'ordinary_file_effect':probe,
 'focused':{
   'big_read_results':big,
   'capped_read_results':capped,
   'metadata_keys':[{**m,'keys':sorted((m.get('meta') or {}).keys())} for m in metas],
   'big_read_returned_too_large':any('FS_TOO_LARGE' in r['text'] or 'exceeds the' in r['text'] or r['isError'] for r in big),
   'capped_read_output_capped_footer':any('(Output capped.' in r['text'] for r in capped),
   'read_meta_missing_lang':[r for r in metas if r['name']=='read' and r.get('meta') and 'lang' not in r['meta']],
   'mutation_meta_missing_diffs':[r for r in metas if r['name'] in ('write','edit') and r.get('meta') and 'diffs' not in r['meta']],
   'system_prompt_empty':bool(system_messages) and all(not (m.get('content') or []) for m in system_messages[:1]),
 }
}
(ART/'runtime-analysis.json').write_text(json.dumps(analysis,indent=2)+'\n')
print(json.dumps({'tool_calls':len(calls),'tool_results':len(results),'big_too_large':analysis['focused']['big_read_returned_too_large'],'output_capped_footer':analysis['focused']['capped_read_output_capped_footer'],'metas':analysis['focused']['metadata_keys']},indent=2))
