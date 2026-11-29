#!/usr/bin/env python3
"""OCR final runtime screenshots and classify StatsPill/ContextMeter popover visibility."""
import json, subprocess, hashlib
from pathlib import Path
ART=Path(__file__).resolve().parent
STATS_TERMS=['token usage','llm time','tool time','tokens per second','session statistics','avg time to first token']
CONTEXT_TERMS=['of context used','system prompt','tool definitions','messages']
def rows(p):
 r=subprocess.run(['swift',str(ART/'driver/ocr.swift'),str(p)],capture_output=True,text=True,timeout=30)
 out=[]
 for line in r.stdout.splitlines():
  try:
   text,geom=line.rsplit('\t',1); x,y,w,h=[float(v) for v in geom.split(',')]
   out.append({'text':text,'lower':text.lower(),'x':x,'y':y,'w':w,'h':h})
  except ValueError: pass
 return out
result={}
for p in sorted((ART/'screenshots').glob('0*.png')):
 rr=rows(p)
 entry={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'bytes':p.stat().st_size,'ocr_text':[row['text'] for row in rr]}
 for group,terms in [('stats',STATS_TERMS),('context',CONTEXT_TERMS)]:
  hits=[]
  for term in terms:
   found=[row for row in rr if term in row['lower']]
   if found: hits.append({'term':term,'count':len(found),'first':found[0]})
  entry[group+'_popover_visible']=bool(hits)
  entry[group+'_hits']=hits
 result[p.name]=entry
obs={
 'stats_open_visible':result.get('02-activity-open.png',{}).get('stats_popover_visible'),
 'stats_after_same_trigger_visible':result.get('03-activity-after-same-trigger.png',{}).get('stats_popover_visible'),
 'stats_after_tab_escape_visible':result.get('04-activity-after-tab-escape.png',{}).get('stats_popover_visible'),
 'context_open_visible':result.get('05-context-open.png',{}).get('context_popover_visible'),
 'context_after_same_trigger_visible':result.get('06-context-after-same-trigger.png',{}).get('context_popover_visible'),
 'context_after_tab_escape_visible':result.get('07-context-after-tab-escape.png',{}).get('context_popover_visible'),
 'screenshots':result,
}
if obs['stats_open_visible'] is True and obs['stats_after_same_trigger_visible'] is True:
 obs['stats_same_trigger_runtime_classification']='confirms-reopen-or-never-closed-after-own-trigger-click'
if obs['stats_open_visible'] is True and obs['stats_after_tab_escape_visible'] is True:
 obs['stats_escape_runtime_classification']='confirms-no-document-level-escape-close-after-tab-focus-away'
if obs['context_open_visible'] is True and obs['context_after_same_trigger_visible'] is True:
 obs['context_same_trigger_runtime_classification']='confirms-reopen-or-never-closed-after-own-trigger-click'
if obs['context_open_visible'] is True and obs['context_after_tab_escape_visible'] is True:
 obs['context_escape_runtime_classification']='confirms-no-document-level-escape-close-after-tab-focus-away'
(ART/'runtime-popover-ocr-analysis.json').write_text(json.dumps(obs,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({k:obs.get(k) for k in obs if k.endswith('visible') or k.endswith('classification')}))
