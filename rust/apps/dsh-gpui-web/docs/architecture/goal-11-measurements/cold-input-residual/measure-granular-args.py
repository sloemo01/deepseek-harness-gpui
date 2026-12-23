#!/usr/bin/env python3
import subprocess,time,statistics,sys,json
cases=[('normal',[]),('defer-yes',['d']),('reorder',['r'])]
for name,args in cases:
 rows=[]
 for i in range(6):
  subprocess.run(['sudo','-n','/usr/sbin/purge'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  start=time.time_ns()//1_000_000
  out=subprocess.check_output(['/Users/devin/cold-results/nswin-granular-test-param']+args,text=True).strip()
  end=time.time_ns()//1_000_000
  vals={}
  for part in out.split():
   k,v=part.split('=');vals[k]=int(v)
  vals['wall']=end-start;vals['pre_main']=vals['wall']-vals['total'];rows.append(vals)
 print(name)
 for k in ('pre_main','app','finish','create','view','front','postpos','total','wall'):
  xs=sorted(r[k] for r in rows);print(k,statistics.median(xs),xs)
 print(json.dumps(rows))
