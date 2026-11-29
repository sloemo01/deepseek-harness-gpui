#!/usr/bin/env python3
"""Re-derive decisive-block byte equality at fleet57/candidate commits using git show only."""
import hashlib, json, subprocess
from pathlib import Path
REPO='/Users/devin/repos/deepseek-harness-gpui'
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-goal-plan-permission-residual/src/mechanical-equality.json')
old=json.loads(OUT.read_text())
def blob(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
def extract(data,start,size):
    lines=data.splitlines(keepends=True)
    acc=b''
    for line in lines[start-1:]:
        acc+=line
        if len(acc)>=size: break
    return acc[:size]
for name,entry in old['comparisons'].items():
    for label,commit in [('old',old['old_commit']),('candidate',old['candidate_commit'])]:
        data=blob(commit,entry['file'])
        got=extract(data,entry[label]['line_start'],entry[label]['bytes'])
        h=hashlib.sha256(got).hexdigest()
        entry[label]['revalidated_sha256']=h
        entry[label]['revalidated_bytes']=len(got)
        entry[label]['revalidated_exact_match']=(h==entry[label]['sha256'] and len(got)==entry[label]['bytes'])
    entry['revalidated_byte_identical']=(extract(blob(old['old_commit'],entry['file']),entry['old']['line_start'],entry['old']['bytes'])==extract(blob(old['candidate_commit'],entry['file']),entry['candidate']['line_start'],entry['candidate']['bytes']))
old['revalidated_at']='2026-11-29T14:38:00Z'
OUT.write_text(json.dumps(old,indent=2)+'\n')
print(json.dumps({k:v.get('revalidated_byte_identical') for k,v in old['comparisons'].items()},indent=2))
