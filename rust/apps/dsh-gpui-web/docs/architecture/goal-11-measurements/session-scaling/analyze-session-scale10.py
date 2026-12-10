#!/usr/bin/env python3
import json,glob,os,statistics,re
root='/Users/devin/session-scale10-results'
rows=[]
for path in sorted(glob.glob(root+'/*.jsonl'), key=lambda p: (os.path.basename(p).split("-s")[0], int(os.path.basename(p).removesuffix(".jsonl").split("-s")[-1]))):
 cell=os.path.basename(path).removesuffix('.jsonl')
 data=[json.loads(x) for x in open(path)]
 samples=[r for r in data if r.get('kind')=='sample']
 cond=next((r for r in data if r.get('kind')=='conditioning'),{})
 def med(pathfn):
  vals=[pathfn(r) for r in samples if pathfn(r) is not None]
  return statistics.median(vals) if vals else None,vals
 inp,_=med(lambda r:r.get('elapsed_ms',{}).get('input.ready'))
 foc,_=med(lambda r:r.get('elapsed_ms',{}).get('focus.ready'))
 shell,_=med(lambda r:r.get('elapsed_ms',{}).get('shell.live'))
 client,_=med(lambda r:r.get('rss_kib',{}).get('client'))
 worker,_=med(lambda r:r.get('rss_kib',{}).get('worker'))
 total,_=med(lambda r:r.get('rss_kib',{}).get('total'))
 settled=sum(1 for r in samples if r.get('sample_reason')=='settled')
 rows.append(dict(cell=cell,input_ms=inp,focus_ms=foc,shell_ms=shell,client_mib=client/1024 if client else None,worker_mib=worker/1024 if worker else None,total_mib=total/1024 if total else None,settled=settled,n=len(samples),index_entries=cond.get('session_index_entries'),store_dirs=cond.get('session_store_dirs')))
print('cell,input_ms,focus_ms,shell_ms,client_mib,worker_mib,total_mib,settled,n,index_entries,store_dirs')
for r in rows:
 print(','.join(str(round(r[k],1)) if isinstance(r.get(k),float) else str(r.get(k)) for k in ['cell','input_ms','focus_ms','shell_ms','client_mib','worker_mib','total_mib','settled','n','index_entries','store_dirs']))
print('\nmarkdown')
print('| plugins | sessions | input.ready ms | focus.ready ms | shell.live ms | client RSS MiB | worker RSS MiB | total RSS MiB | settled |')
print('|---|---:|---:|---:|---:|---:|---:|---:|---:|')
for r in rows:
 label,count=r['cell'].split('-s')
 print(f"| {label} | {count} | {r['input_ms']:.0f} | {r['focus_ms']:.0f} | {r['shell_ms']:.0f} | {r['client_mib']:.1f} | {r['worker_mib']:.1f} | {r['total_mib']:.1f} | {r['settled']}/{r['n']} |")
