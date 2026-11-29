#!/usr/bin/env python3
"""Measure the resident set of a dsh-gpui process tree on macOS."""
import json, subprocess, sys, time
from pathlib import Path

def rows():
    out = subprocess.check_output(['ps','-axo','pid=,ppid=,rss=,comm=,args='], text=True)
    result=[]
    for line in out.splitlines():
        parts=line.strip().split(None,4)
        if len(parts)<5: continue
        pid,ppid,rss,comm,args=parts
        try: result.append({'pid':int(pid),'ppid':int(ppid),'rss_kib':int(rss),'comm':comm,'args':args})
        except ValueError: pass
    return result

def measure(root_pid):
    all_rows=rows()
    by_parent={}
    for row in all_rows: by_parent.setdefault(row['ppid'],[]).append(row)
    root=next((r for r in all_rows if r['pid']==root_pid),None)
    if root is None: raise SystemExit(f'pid {root_pid} not found')
    tree=[]; stack=[root]
    while stack:
        row=stack.pop()
        tree.append(row)
        stack.extend(by_parent.get(row['pid'],[]))
    total=sum(r['rss_kib'] for r in tree)
    return {
      'captured_at_epoch':time.time(),
      'root_pid':root_pid,
      'process_count':len(tree),
      'total_rss_kib':total,
      'total_rss_mib':round(total/1024,2),
      'target_mib':150,
      'under_150_mib': total/1024 < 150,
      'processes':sorted(tree,key=lambda r:r['pid']),
    }

def find_root():
    candidates=[r for r in rows() if r['comm'].endswith('/dsh-gpui') or r['comm']=='dsh-gpui']
    if not candidates: raise SystemExit('no dsh-gpui process found')
    return min(candidates,key=lambda r:r['pid'])['pid']

if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser()
    p.add_argument('--pid',type=int)
    p.add_argument('output')
    ns=p.parse_args()
    data=measure(ns.pid or find_root())
    path=Path(ns.output); path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(data,indent=2)+'\n')
    print(json.dumps({k:data[k] for k in ('root_pid','process_count','total_rss_mib','under_150_mib')}))
