#!/usr/bin/env python3
import json,sys,statistics
p=sys.argv[1] if len(sys.argv)>1 else '/Users/devin/cold-copy-artifact-v3-results.jsonl'
rows=[json.loads(x) for x in open(p) if x.strip()]
by={}
for r in rows:
 if r.get('kind')=='sample':by.setdefault(r['run'],{})[r['mode']]=r
pairs=[]
for run,pair in sorted(by.items()):
 if len(pair)==2:
  pairs.append((run,pair['fresh-copy']['elapsed_ms']['input.ready']-pair['same-file']['elapsed_ms']['input.ready'],pair['fresh-copy']['elapsed_ms']['process.start']-pair['same-file']['elapsed_ms']['process.start']))
print('run,input_delta_ms,process_start_delta_ms')
for x in pairs:print(*x,sep=',')
if pairs:
 print('median_input_delta',statistics.median(x[1] for x in pairs))
 print('median_process_delta',statistics.median(x[2] for x in pairs))
 print('positive_input_deltas',sum(1 for x in pairs if x[1]>0),'of',len(pairs))
summary=next((r for r in rows if r.get('kind')=='summary'),{})
for mode in ('same-file','fresh-copy'):
 if mode in summary:print(mode,'input median',summary[mode]['input.ready']['median_ms'],'values',summary[mode]['input.ready']['values'])
