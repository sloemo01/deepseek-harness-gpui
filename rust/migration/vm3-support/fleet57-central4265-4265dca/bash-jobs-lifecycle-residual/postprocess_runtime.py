#!/usr/bin/env python3
"""Enrich lane runtime artifacts without launching processes."""
import json
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/bash-jobs-lifecycle-residual')
def load(name):
 p=ART/name
 return json.loads(p.read_text()) if p.exists() else None
def events_from_desktop(result):
 evs=[]; seen=set()
 for page in (result or {}).get('event_pages') or []:
  value=(((page.get('body_json') or {}).get('result') or {}).get('value') or {})
  for rec in value.get('records') or []:
   ev=rec.get('event') if isinstance(rec,dict) else None
   if not ev: continue
   key=(ev.get('seq'),ev.get('type'))
   if key in seen: continue
   seen.add(key); evs.append(ev)
 return evs
def text(message):
 return ''.join(p.get('text','') for p in ((message or {}).get('content') or []) if isinstance(p,dict) and p.get('type')=='text')
def main():
 out={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z')}
 out['binary_verification']=load('binary-verification.json')
 out['runner']=load('runtime-probe-run.json')
 headless=load('headless-analysis.json')
 out['headless']=headless
 result=load('desktop-lifecycle-result.json')
 analysis=load('desktop-lifecycle-analysis.json')
 evs=events_from_desktop(result)
 headers=[ev for ev in evs if ev.get('type')=='request/header']
 bash_schema=None; bash_params=None
 if headers:
  header=(headers[0].get('data') or {}).get('header') or {}
  for tool in header.get('tools') or []:
   if tool.get('name')=='bash':
    bash_schema=tool; bash_params=tool.get('parameters') or {}
    break
 calls=[]; results=[]; notices=[]
 for ev in evs:
  d=ev.get('data') or {}
  if ev.get('type')=='tool/call':
   args=d.get('arguments')
   try: args=json.loads(args) if isinstance(args,str) else args
   except Exception: pass
   calls.append({'seq':ev.get('seq'),'callId':d.get('callId'),'name':d.get('name'),'arguments':args})
  elif ev.get('type')=='tool/result':
   msg=d.get('message') or {}
   results.append({'seq':ev.get('seq'),'toolCallId':msg.get('toolCallId') or ((msg.get('source') or {}).get('callId')),'isError':msg.get('isError'),'text':text(msg),'error':d.get('error')})
  elif ev.get('type')=='user/message':
   src=((d.get('message') or {}).get('source') or {})
   if src.get('kind')=='tool-jobs' and src.get('form')=='notice': notices.append(ev)
 out['desktop']={
  'analysis_file_present':analysis is not None,
  'analysis':analysis,
  'event_count':len(evs),
  'request_header_count':len(headers),
  'bash_tool_schema':bash_schema,
  'bash_parameter_root_keys':sorted((bash_params or {}).keys()),
  'bash_parameter_additionalProperties_present':'additionalProperties' in (bash_params or {}),
  'bash_timeout_description':(((bash_params or {}).get('properties') or {}).get('timeoutMs') or {}).get('description'),
  'bash_run_in_background_description':(((bash_params or {}).get('properties') or {}).get('run_in_background') or {}).get('description'),
  'tool_calls':calls,
  'tool_results':results,
  'completion_notice_count':len(notices),
  'completion_notices':notices,
  'owner_not_live_results':[r for r in results if 'JOB_OWNER_NOT_LIVE' in json.dumps(r) or 'has no live agent' in r.get('text','')],
  'unknown_job_results':[r for r in results if 'unknown job' in r.get('text','')],
  'process_tree_probe_before_shutdown':(result or {}).get('process_tree_probe_before_shutdown'),
 }
 (ART/'runtime-summary.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
 print(json.dumps({'written':'runtime-summary.json','desktop_events':len(evs),'headless_present':headless is not None},indent=2))
if __name__=='__main__': main()
