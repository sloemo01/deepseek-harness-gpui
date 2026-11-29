import json, datetime
base='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/commands-goal-plan-permission-residual/'
p=json.load(open(base+'runtime-probe.json'))
out={
 'analyzed_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'session_id':p.get('session_id'), 'host_pid':p.get('pid'), 'host_ready_url':p.get('url'),
 'commands_list_status':p.get('commands_list',{}).get('status'),
 'permission_presets_set':p.get('permission_presets_set'),
}
try:
 out['commands_list_names']=[x.get('name') for x in p['commands_list']['body']['result']['value']]
except Exception as e: out['commands_list_names_error']=repr(e)
out['commands']={}
for k,v in p.get('command_results',{}).items():
 row={'http_status':v.get('status')}
 try:
  result=v['body']['result']
  row['ok']=result.get('ok')
  val=result.get('value')
  if isinstance(val,dict):
   row['kind']=val.get('kind'); row['text']=val.get('text')
  else:
   row['kind']=None; row['text']=None; row['value_type']=type(val).__name__
 except Exception as e: row['parse_error']=repr(e)
 out['commands'][k]=row
# events body shape: result.value.messages or result.value/events depending endpoint
msgs=[]
try:
 val=p['session_events']['body']['result']['value']
 if isinstance(val,dict): msgs=val.get('messages') or val.get('events') or []
 elif isinstance(val,list): msgs=val
except Exception: pass
events=[]
for m in msgs:
 data=m.get('data') or m.get('payload') or {}
 row={'seq':m.get('seq'), 'type':m.get('type') or m.get('kind'), 'time':m.get('time') or m.get('timestamp')}
 if row['type'] in ('command/run','command/done'):
  for key in ('command','args','commandId','kind','text'):
   if key in data: row[key]=data[key]
   elif key in m: row[key]=m[key]
 elif row['type']=='goal/change':
  row['operation']=data.get('operation'); row['phase']=(data.get('goal') or {}).get('phase') if isinstance(data.get('goal'),dict) else None
 elif row['type'] in ('permission/preset','sandbox/mode','plan/mode'):
  row['data']=data
 events.append(row)
out['events']=events
# compact key sequences by type/seq
out['key_sequences']={
 'goal_create':[[e['seq'],e['type']] for e in events[:3]],
 'plan_on':[[e['seq'],e['type']] for e in events if e['seq'] in range(16,22)],
 'permission_read_only':[[e['seq'],e['type']] for e in events if e['seq'] in range(26,30)],
}
json.dump(out,open(base+'runtime-analysis.json','w'),indent=2,ensure_ascii=False)
print(json.dumps({'wrote':base+'runtime-analysis.json','events':len(events),'commands':len(out['commands'])}))
