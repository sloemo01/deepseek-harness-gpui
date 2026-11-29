import json, sys, os
art='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-goal-plan-permission-residual'
path=os.path.join(art,'runtime-probe.json')
if not os.path.exists(path):
    raise SystemExit('runtime-probe.json absent')
x=json.load(open(path))
def status(obj):
    if not isinstance(obj,dict): return None
    if 'status' in obj: return obj.get('status')
    return 'exception' if 'exception' in obj else None
def result(obj):
    try: return obj['body']['result']
    except Exception: return None
def ok(obj):
    r=result(obj); return isinstance(r,dict) and r.get('ok')
def value(obj):
    r=result(obj); return r.get('value') if isinstance(r,dict) else None
def err(obj):
    r=result(obj); return r.get('error') if isinstance(r,dict) else obj.get('body') if isinstance(obj,dict) else None
out={'session_id':x.get('session_id'),'launched_at':x.get('launched_at'),'url':x.get('url'),'pid':x.get('pid')}
for key in ['session_create','workspace_create_fallback','session_create_workspace_fallback','commands_list','commands_execute_shape_probe','goals_get_shape_probe','goals_pause_shape_probe','permission_presets_set']:
    obj=x.get(key)
    if obj is not None:
        out[key]={'http':status(obj),'ok':ok(obj),'value':value(obj),'error':err(obj)}
cr=x.get('command_results') or {}
out['command_results']={k:{'http':status(v),'ok':ok(v),'value':value(v),'error':err(v)} for k,v in cr.items()}
# summarize durable event kinds/seqs if available
events=value(x.get('session_events') or {})
if isinstance(events,dict):
    msgs=events.get('events') or events.get('messages') or events.get('items') or []
elif isinstance(events,list): msgs=events
else: msgs=[]
rows=[]
for e in msgs:
    if not isinstance(e,dict): continue
    ev=e.get('event') if isinstance(e.get('event'),dict) else e
    rows.append({'seq':ev.get('seq'),'type':ev.get('type') or ev.get('kind'),'data':ev.get('data')})
out['event_count']=len(rows); out['events']=rows
out['headline']={
 'commands_list_names':[row.get('name') for row in (value(x.get('commands_list') or {}) or []) if isinstance(row,dict)] if isinstance(value(x.get('commands_list') or {}),list) else None,
 'execute_http':status(x.get('commands_execute_shape_probe') or {}),
 'permission_set_http':status(x.get('permission_presets_set') or {}),
 'goals_get_http':status(x.get('goals_get_shape_probe') or {}),
}
open(os.path.join(art,'runtime-analysis.json'),'w').write(json.dumps(out,indent=2,ensure_ascii=False))
print(json.dumps(out['headline'],ensure_ascii=False))
