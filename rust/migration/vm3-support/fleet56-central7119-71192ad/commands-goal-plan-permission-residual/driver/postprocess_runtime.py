#!/usr/bin/env python3
import json, pathlib, datetime
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/commands-goal-plan-permission-residual')
raw=json.loads((ART/'runtime-probe.json').read_text())

def body(resp):
    if not isinstance(resp,dict): return None
    b=resp.get('body')
    if isinstance(b,dict): return b
    if isinstance(b,str):
        try: return json.loads(b)
        except Exception: return None
    return None

def result(resp):
    b=body(resp) or {}
    return b.get('result') if isinstance(b.get('result'),dict) else {}

def summarize_rpc(resp):
    r=result(resp)
    value=r.get('value')
    error=r.get('error') if isinstance(r.get('error'),dict) else None
    command_result=value.get('result') if isinstance(value,dict) and isinstance(value.get('result'),dict) else None
    return {
        'http_status':resp.get('status') if isinstance(resp,dict) else None,
        'ok':r.get('ok'),
        'error_code':error.get('code') if error else None,
        'error_message':error.get('message') if error else None,
        'command_kind':command_result.get('kind') if command_result else None,
        'command_text':command_result.get('text') if command_result else None,
        'value_shape':sorted(value.keys()) if isinstance(value,dict) else type(value).__name__,
    }

def command_names(resp):
    r=result(resp); v=r.get('value')
    if isinstance(v,list): return [x.get('name') for x in v if isinstance(x,dict)]
    return None

out={
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'launch_at':raw.get('launch_at'),'ready_at':raw.get('ready_at'),'probe_end_at':raw.get('probe_end_at'),
 'payload_seed':raw.get('payload_seed'),'host_events':raw.get('events'),
 'session_create':summarize_rpc(raw.get('session_create',{})),
 'commands_list_initial':{**summarize_rpc(raw.get('commands_list',{})),'names':command_names(raw.get('commands_list',{}))},
 'commands_list_missing_agent':{**summarize_rpc(raw.get('commands_list_missing_agent',{})),'names':command_names(raw.get('commands_list_missing_agent',{}))},
 'commands_execute_missing_agent':summarize_rpc(raw.get('commands_execute_missing_agent',{})),
 'commands_list_after_execute':{**summarize_rpc(raw.get('commands_list_after_execute',{})),'names':command_names(raw.get('commands_list_after_execute',{}))},
 'permission_catalog':summarize_rpc(raw.get('permission_catalog',{})),
 'permission_presets_set':summarize_rpc(raw.get('permission_presets_set',{})),
 'permission_presets_set_missing_session':summarize_rpc(raw.get('permission_presets_set_missing_session',{})),
 'commands':{},
}
for key,resp in (raw.get('command_results') or {}).items():
    out['commands'][key]=summarize_rpc(resp)
# Extract durable event kinds and the lane-relevant payloads.
events=[]
b=body(raw.get('session_events',{})) or {}
records=(((b.get('result') or {}).get('value') or {}).get('records') or [])
for rec in records:
    ev=rec.get('event') if isinstance(rec,dict) else None
    if isinstance(ev,dict):
        events.append({'seq':ev.get('seq'),'kind':ev.get('kind'),'data':ev.get('data')})
out['event_kind_counts']={}
for ev in events:
    out['event_kind_counts'][ev.get('kind')]=out['event_kind_counts'].get(ev.get('kind'),0)+1
out['lane_events']=[ev for ev in events if ev.get('kind') in {'goal/change','plan/mode','permission/preset','sandbox/mode','approval/policy','command/run','command/done','agent-preset/selected'}]
out['durable_domain_events_present']={
    'goal/change':any(ev.get('kind')=='goal/change' for ev in events),
    'plan/mode':any(ev.get('kind')=='plan/mode' for ev in events),
    'permission/preset':any(ev.get('kind')=='permission/preset' for ev in events),
    'sandbox/mode':any(ev.get('kind')=='sandbox/mode' for ev in events),
    'approval/policy':any(ev.get('kind')=='approval/policy' for ev in events),
}
(ART/'runtime-analysis.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'wrote':'runtime-analysis.json','commands':len(out['commands']),'events':len(events)},indent=2))
