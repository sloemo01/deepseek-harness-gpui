#!/usr/bin/env python3
import json, sys
from pathlib import Path
from collections import defaultdict
art=Path(sys.argv[1])
samples=[]
for line in (art/'rss-samples.jsonl').read_text().splitlines():
    if line.strip(): samples.append(json.loads(line))
byclass=defaultdict(lambda:{'first':None,'last':None,'peak':0,'pids':set(),'series':[]})
tree_peak=0; tree_peak_rec=None; tree_first=None; tree_last=None
for rec in samples:
    if tree_first is None: tree_first=rec['total_rss_kb']
    tree_last=rec['total_rss_kb']
    if rec['total_rss_kb']>tree_peak:
        tree_peak=rec['total_rss_kb']; tree_peak_rec=rec
    agg=defaultdict(int); pids=defaultdict(set)
    for p in rec['processes']:
        agg[p['class']]+=p['rss_kb']; pids[p['class']].add(p['pid'])
    for cls in set(list(agg)+list(byclass)):
        val=agg.get(cls,0)
        e=byclass[cls]
        if e['first'] is None and val: e['first']=val
        if val: e['last']=val
        e['peak']=max(e['peak'],val)
        e['pids'].update(pids.get(cls,set()))
        e['series'].append((rec['ts'],val))
# quiescent final 45 seconds growth, excluding absent startup transients
final=samples[-45:] if len(samples)>=45 else samples
qgrowth=(final[-1]['total_rss_kb']-final[0]['total_rss_kb']) if final else 0
node_classes=['node-worker','node-materializer','npm-install']
analysis={
 'samples':len(samples),
 'tree':{'first_kb':tree_first,'last_kb':tree_last,'peak_kb':tree_peak,'peak_at':tree_peak_rec['ts'] if tree_peak_rec else None,'peak_processes':tree_peak_rec['processes'] if tree_peak_rec else [],'final45_growth_kb':qgrowth},
 'classes':{k:{'first_kb':v['first'],'last_kb':v['last'],'peak_kb':v['peak'],'pid_count':len(v['pids']),'pids':sorted(v['pids'])} for k,v in byclass.items()},
 'node_related':{cls:{'pid_count':len(byclass[cls]['pids']),'pids':sorted(byclass[cls]['pids']),'peak_kb':byclass[cls]['peak'],'last_kb':byclass[cls]['last']} for cls in node_classes},
}
# count nodes that are bridge workers separately from materializer; npm may execute through node but classified npm first.
analysis['worker_restart_observation']={
 'node_worker_pid_count':len(byclass['node-worker']['pids']),
 'node_worker_pids':sorted(byclass['node-worker']['pids']),
 'simultaneous_node_worker_peak':max((sum(1 for p in rec['processes'] if p['class']=='node-worker') for rec in samples), default=0),
 'simultaneous_node_related_peak':max((sum(1 for p in rec['processes'] if p['class'] in node_classes) for rec in samples), default=0),
}
(art/'analysis.json').write_text(json.dumps(analysis,indent=2))
print(json.dumps(analysis,indent=2))
