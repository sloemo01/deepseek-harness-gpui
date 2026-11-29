#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-rwe-tools-residual')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
def load(name,default=None):
 p=ART/name
 return json.loads(p.read_text()) if p.exists() else default
def text_of(data):
 return ''.join(b.get('text','') for b in ((data.get('message') or {}).get('content') or []) if isinstance(b,dict) and b.get('type')=='text')
def shape_read_meta(meta):
 if not isinstance(meta,dict): return {'valid':False,'reason':'meta absent/not object'}
 lines=meta.get('lines')
 return {'valid':isinstance(meta.get('path'),str) and isinstance(meta.get('offset'),(int,float)) and isinstance(lines,list) and isinstance(meta.get('totalLines'),(int,float)),'keys':sorted(meta.keys()),'path':meta.get('path'),'offset':meta.get('offset'),'totalLines':meta.get('totalLines'),'line_count':len(lines) if isinstance(lines,list) else None,'lang':meta.get('lang')}
def shape_diff_meta(meta,write=False):
 if not isinstance(meta,dict): return {'valid':False,'reason':'meta absent/not object'}
 diffs=meta.get('diffs')
 valid=isinstance(meta.get('path'),str) and isinstance(diffs,list) and all(isinstance(x,dict) and isinstance(x.get('path'),str) and 'newText' in x for x in diffs)
 if write: valid=valid and isinstance(meta.get('operation'),str)
 return {'valid':valid,'keys':sorted(meta.keys()),'path':meta.get('path'),'operation':meta.get('operation'),'diff_count':len(diffs) if isinstance(diffs,list) else None,'first_diff':diffs[0] if isinstance(diffs,list) and diffs else None}
def main():
 events=load('runtime-rwe-durable-events.json',[])
 summary=load('runtime-summary.json',{})
 analysis=(summary.get('analysis') or load('runtime-event-analysis.json',{}))
 headers=[e for e in events if e.get('type')=='request/header']
 tools=[]; schemas={}; names=[]
 if headers:
  tools=(((headers[0].get('data') or {}).get('header') or {}).get('tools') or [])
  names=[t.get('name') for t in tools]
  schemas={t.get('name'):t for t in tools if t.get('name') in ('read','write','edit','apply_patch','bash')}
 wire={'candidate_commit':COMMIT,'source':'runtime-rwe-durable-events.json first request/header','tool_count':len(tools),'ordered_names':names,'tools':schemas}
 (ART/'runtime-wire-schemas.json').write_text(json.dumps(wire,indent=2,ensure_ascii=False)+'\n')
 results=[]; calls=[]
 for e in events:
  d=e.get('data') or {}
  if e.get('type')=='tool/call' and d.get('name') in ('read','write','edit'):
   try: args=json.loads(d.get('arguments','{}')) if isinstance(d.get('arguments'),str) else d.get('arguments')
   except Exception: args={'unparsed':d.get('arguments')}
   calls.append({'seq':e.get('seq'),'callId':d.get('callId'),'name':d.get('name'),'arguments':args})
  elif e.get('type')=='tool/result':
   msg=d.get('message') or {}; cid=msg.get('toolCallId') or (d.get('source') or {}).get('callId')
   results.append({'seq':e.get('seq'),'callId':cid,'meta':d.get('meta'),'error':d.get('error'),'isError':msg.get('isError'),'text':text_of(d),'keys':sorted(d.keys())})
 bycall={r['callId']:r for r in results if r.get('callId')}
 pairs=[]
 for c in calls:
  r=bycall.get(c.get('callId'))
  row={'call':c,'result':r}
  if r and not r.get('isError'):
   if c['name']=='read': row['meta_shape']=shape_read_meta(r.get('meta'))
   elif c['name']=='write': row['meta_shape']=shape_diff_meta(r.get('meta'),write=True)
   elif c['name']=='edit': row['meta_shape']=shape_diff_meta(r.get('meta'),write=False)
  pairs.append(row)
 successful=[p for p in pairs if p.get('result') and not p['result'].get('isError')]
 failed=[p for p in pairs if p.get('result') and p['result'].get('isError')]
 meta_success=[p for p in successful if (p.get('meta_shape') or {}).get('valid')]
 missing_meta=[{'seq':p['result']['seq'],'name':p['call']['name'],'keys':p['result']['keys']} for p in successful if not (p.get('meta_shape') or {}).get('valid')]
 first_system=analysis.get('first_system')
 astral=analysis.get('astral_read_result') or {}
 bridge_wrapped=[]
 for p in failed:
  txt=(p['result'] or {}).get('text','')
  if 'invalid escalation:' in txt or 'invalid justification:' in txt:
   bridge_wrapped.append({'seq':p['result']['seq'],'name':p['call']['name'],'text_prefix':txt[:220],'error':p['result'].get('error'),'bridge_wrapped':txt.startswith('Error: JS bridge transport error:') or 'JS bridge transport error:' in txt,'oracle_identity_preserved':(p['result'].get('error') or {}).get('name')=='SandboxEscalationError' and (p['result'].get('error') or {}).get('code')=='SANDBOX_ESCALATION_INVALID_ARGUMENT'})
 out={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':COMMIT,'runtime_status':summary.get('status'),'facts':{
  'rwe_call_counts':analysis.get('rwe_call_counts'),'rwe_result_count':analysis.get('rwe_result_count'),'successful_rwe_pairs':len(successful),'failed_rwe_pairs':len(failed),
  'filesystem_effect_matches':analysis.get('filesystem_effect_matches'),'probe_file_content':analysis.get('probe_file_content'),
  'first_system':first_system,'wire_schema_properties':analysis.get('wire_schema_properties'),
  'valid_success_meta_count':len(meta_success),'missing_or_invalid_success_meta':missing_meta,
  'all_success_meta_valid':len(successful)>0 and len(missing_meta)==0,
  'astral_read_result':astral,'capped_read_result':analysis.get('capped_read_result'),'big_read_result':analysis.get('big_read_result'),
  'invalid_escalation_errors':bridge_wrapped,'outside_write_result':analysis.get('outside_write_result'),
  'terminal_main_observed':analysis.get('terminal_main_observed'),'terminal_outside_observed':analysis.get('terminal_outside_observed'),
  'ordered_tool_names':names,
 },'pairs':pairs}
 out.update(out['facts'])
 (ART/'runtime-postprocess.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
 print(json.dumps(out['facts'],indent=2,ensure_ascii=False))
if __name__=='__main__': main()
