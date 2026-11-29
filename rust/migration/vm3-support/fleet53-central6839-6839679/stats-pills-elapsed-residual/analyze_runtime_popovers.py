#!/usr/bin/env python3
"""OCR final runtime screenshots and classify shared StatsPill popover visibility."""
import json, subprocess
from pathlib import Path
ART=Path(__file__).resolve().parent
TERMS=['token usage','llm time','tool time','tokens per second','session statistics','avg time to first token']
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
 rr=rows(p); hits=[]
 for term in TERMS:
  found=[row for row in rr if term in row['lower']]
  if found: hits.append({'term':term,'count':len(found),'first':found[0]})
 result[p.name]={'popover_visible':bool(hits),'hits':hits,'all_bottom_text':[row['text'] for row in rr if row['y']>1400]}
obs={
 'usage_open_visible':result.get('02-activity-open.png',{}).get('popover_visible'),
 'after_same_trigger_visible':result.get('03-activity-after-same-trigger.png',{}).get('popover_visible'),
 'after_tab_escape_visible':result.get('04-activity-after-tab-escape.png',{}).get('popover_visible'),
 'note':'02/03/04 are usage-pill interactions when activity was absent; the same StatsPill dialog component and trigger/Escape wiring are shared.',
 'screenshots':result,
}
if obs['usage_open_visible'] is True and obs['after_same_trigger_visible'] is True:
 obs['same_trigger_runtime_classification']='confirms-reopen-or-never-closed-after-own-trigger-click'
if obs['usage_open_visible'] is True and obs['after_tab_escape_visible'] is True:
 obs['escape_runtime_classification']='confirms-no-document-level-escape-close-after-tab-focus-away'
(ART/'runtime-popover-ocr-analysis.json').write_text(json.dumps(obs,indent=2)+'\n')
print(json.dumps({k:obs.get(k) for k in ['usage_open_visible','after_same_trigger_visible','after_tab_escape_visible','same_trigger_runtime_classification','escape_runtime_classification']}))
