#!/usr/bin/env python3
import json,glob,os,re,statistics,subprocess
from pathlib import Path
OUT=Path('/Users/devin/soak-results')

def rows(path):
 if not path.exists():return []
 return [json.loads(x) for x in path.read_text().splitlines() if x.strip()]

def lin(x,y):
 n=len(x)
 if n<2:return None
 mx=sum(x)/n;my=sum(y)/n;den=sum((v-mx)**2 for v in x)
 return sum((a-mx)*(b-my) for a,b in zip(x,y))/den if den else 0

def active_ms(t,start,pauses):
 d=t-start
 for p in pauses:
  a,b=p['start_epoch_ms'],p.get('end_epoch_ms',t)
  d-=max(0,min(t,b)-max(start,a))
 return d

def main():
 samples=[r for r in rows(OUT/'soak-samples.jsonl') if r.get('kind')=='sample']
 startrow=next((r for r in rows(OUT/'soak-samples.jsonl') if r.get('kind')=='start'),{})
 endrow=next((r for r in rows(OUT/'soak-samples.jsonl') if r.get('kind')=='end'),{})
 pauses=rows(Path('/Users/devin/soak-pauses.jsonl'))
 start=samples[0]['epoch_ms'] if samples else 0
 enriched=[]
 for s in samples:
  enriched.append({**s,'active_hours':active_ms(s['epoch_ms'],start,pauses)/3600000})
 post=[s for s in enriched if s['active_hours']>=10/60]
 # Remove duplicate constant samples produced while app/worker were SIGSTOPped.
 active_post=[]
 last_key=None
 for s in post:
  key=round(s['active_hours'],6)
  if key!=last_key:active_post.append(s)
  last_key=key
 rss={}
 for role in ('client_rss_kib','worker_rss_kib','total_rss_kib'):
  vals=[s[role]/1024 for s in active_post if role in s]
  hours=[s['active_hours'] for s in active_post if role in s]
  rss[role]= {'n':len(vals),'first_mib':vals[0] if vals else None,'last_mib':vals[-1] if vals else None,'min_mib':min(vals) if vals else None,'max_mib':max(vals) if vals else None,'median_mib':statistics.median(vals) if vals else None,'naive_slope_mib_per_active_hour':lin(hours,vals) if vals else None}
 fp=[r for r in rows(OUT/'footprint-bytes-samples.jsonl') if r.get('kind')=='footprint_bytes' and r.get('client_bytes') and r.get('worker_bytes')]
 fps={}
 if fp:
  base=fp[0]['epoch_ms'];hours=[(r['epoch_ms']-base)/3600000 for r in fp]
  for prefix in ('client','worker'):
   vals=[r[f'{prefix}_bytes']/1048576 for r in fp]
   sw=[r[f'{prefix}_swapped_bytes']/1048576 for r in fp]
   fps[prefix]={'n':len(vals),'first_mib':vals[0],'last_mib':vals[-1],'min_mib':min(vals),'max_mib':max(vals),'slope_mib_per_hour':lin(hours,vals),'first_swapped_mib':sw[0],'last_swapped_mib':sw[-1]}
  vals=[(r['client_bytes']+r['worker_bytes'])/1048576 for r in fp]
  fps['total']={'n':len(vals),'first_mib':vals[0],'last_mib':vals[-1],'min_mib':min(vals),'max_mib':max(vals),'slope_mib_per_hour':lin(hours,vals)}
 session_files=glob.glob(str(OUT/'soak-home-*/web-backend/sessions/*/session-*/session.v4.jsonl.zstd'))
 completed=0;turn_ends=0;errors=0
 for f in session_files:
  try:
   text=subprocess.run(['zstd','-dc',f],capture_output=True,text=True,timeout=5).stdout
   if '"type":"turn/end"' in text and '"kind":"completed"' in text:completed+=1
   turn_ends+=text.count('"type":"turn/end"')
   errors+=len(re.findall(r'"type":"[^"]*(?:error|failure)',text))
  except Exception:pass
 stderr=(OUT/'soak-app.stderr.log').read_text(errors='replace') if (OUT/'soak-app.stderr.log').exists() else ''
 panics=len(re.findall(r'panic|fatal runtime error|SIGSEGV|SIGBUS',stderr,re.I))
 pids=[]
 for s in samples:
  for p in s.get('processes',[]):
   if p['pid'] not in pids:pids.append(p['pid'])
 result={
  'samples':len(samples),
  'wall_hours':samples[-1]['elapsed_seconds']/3600 if samples else 0,
  'active_hours':enriched[-1]['active_hours'] if enriched else 0,
  'paused_hours':sum((p.get('end_epoch_ms',0)-p['start_epoch_ms'])/3600000 for p in pauses),
  'session_files':len(session_files),
  'sessions_with_completed_turn':completed,
  'turn_end_events':turn_ends,
  'session_error_events':errors,
  'stderr_panic_like_lines':panics,
  'distinct_sampled_pids':pids,
  'end':endrow,
  'rss':rss,
  'footprint':fps,
 }
 print(json.dumps(result,indent=2,sort_keys=True))
 (OUT/'soak-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True))
if __name__=='__main__':main()
