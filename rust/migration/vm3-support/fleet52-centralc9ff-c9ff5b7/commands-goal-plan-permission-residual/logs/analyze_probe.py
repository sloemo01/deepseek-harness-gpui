import json, datetime
base='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/commands-goal-plan-permission-residual'
d=json.load(open(base+'/runtime-probe.json'))
def value(x):
    try: return x['body']['result']['value']
    except Exception: return None
def result_ok(x):
    try: return x['body']['result']['ok']
    except Exception: return None
out={
 'analyzed_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'session_id':d.get('session_id'), 'host_pid':d.get('pid'), 'host_ready_url':d.get('url'),
 'commands_list_status':d.get('commands_list',{}).get('status'),
 'commands_list_names':[x.get('name') for x in (value(d.get('commands_list',{})) or []) if isinstance(x,dict)],
 'permission_presets_catalog':d.get('permission_presets_catalog'),
 'permission_presets_set':d.get('permission_presets_set'),
 'commands':{}
}
for key,res in (d.get('command_results') or {}).items():
    v=value(res) or {}
    rr=v.get('result') or {}
    out['commands'][key]={'http_status':res.get('status'),'ok':result_ok(res),'kind':rr.get('kind'),'text':rr.get('text')}
records=[]
try:
    records=d['session_events']['body']['result']['value']['records']
except Exception: pass
events=[]
for row in records:
    ev=row.get('event',{})
    data=ev.get('data') or {}
    item={'seq':ev.get('seq'),'type':ev.get('type'),'time':ev.get('time')}
    if ev.get('type')=='command/run':
        item.update(command=data.get('name'),args=data.get('args'),commandId=data.get('commandId'))
    elif ev.get('type')=='command/done':
        item.update(commandId=data.get('commandId'),kind=data.get('kind'),text=data.get('text'))
    elif ev.get('type')=='goal/change':
        item.update(operation=data.get('operation'),phase=(data.get('goal') or {}).get('phase'))
    elif ev.get('type') in ('permission/preset','sandbox/mode','plan/mode','approval/policy'):
        item['data']=data
    events.append(item)
out['events']=events
# Key compact sequences used in the pass/fail matrix.
def seqs(types):
    return [[e['seq'],e['type']] for e in events if e['type'] in types]
out['key_sequences']={
 'goal_create':seqs({'command/run','goal/change','command/done'})[:3],
 'plan_and_permission_state':seqs({'plan/mode','permission/preset','sandbox/mode','approval/policy','command/done'})
}
# Mechanical oracle-expectation probes used by the lane.
out['oracle_expectation_checks']={
 'permission_feff_should_be_status_not_unknown_preset':'U+FEFF trims empty in JavaScript, so /permission U+FEFF should display current preset',
 'goal_edit_feff_should_edit':'/^edit(?=\\s)/iu treats U+FEFF as whitespace, so edit\\uFEFFobjective should parse as edit',
 'permission_presets_set_should_not_404':'oracle exposes permissionPresets/set as a Remote endpoint'
}
open(base+'/runtime-analysis.json','w').write(json.dumps(out,indent=2,ensure_ascii=False))
print(json.dumps({'wrote':base+'/runtime-analysis.json','events':len(events),'permission_presets_set':out['permission_presets_set']},ensure_ascii=False))
