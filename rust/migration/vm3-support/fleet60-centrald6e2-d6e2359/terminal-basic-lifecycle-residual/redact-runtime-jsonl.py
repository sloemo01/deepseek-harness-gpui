#!/usr/bin/env python3
"""Replace bulky runtime terminal matrices and embedded child command strings with small hash metadata."""
import json,hashlib,datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/terminal-basic-lifecycle-residual')
def canon(obj): return json.dumps(obj,sort_keys=True,separators=(',',':'))
def redact_matrix(obj):
    return {'redacted':'terminal cell matrix omitted from artifact to keep logs small','rows':(len(obj.get('rows') or []) if isinstance(obj,dict) and isinstance(obj.get('rows'),list) else obj.get('rows') if isinstance(obj,dict) else None),'sha256':hashlib.sha256(canon(obj).encode()).hexdigest(),'size_bytes':len(canon(obj).encode())}
def redact_command(s):
    return {'redacted':'long embedded child-process command omitted','chars':len(s),'prefix':s[:160],'sha256':hashlib.sha256(s.encode()).hexdigest()}
def walk(x,counts,path=''):
    if isinstance(x,dict):
        for k,v in list(x.items()):
            if k=='styled_screen' and isinstance(v,dict) and not v.get('redacted'):
                x[k]=redact_matrix(v); counts['styled_screen']=counts.get('styled_screen',0)+1
            elif k=='command' and isinstance(v,str) and len(v)>1000:
                x[k]=redact_command(v); counts['direct_child_process_command']=counts.get('direct_child_process_command',0)+1
            else: walk(v,counts,path+'/'+k)
    elif isinstance(x,list):
        for v in x: walk(v,counts,path+'[]')
summary={'redacted_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')}
for name in ['runtime-terminal-e2e.jsonl','runtime-attach-abort.jsonl','runtime-lifecycle-probes.jsonl']:
    p=ART/name
    if not p.exists(): continue
    rows=[]; counts={}
    for line in p.read_text().splitlines():
        if not line.strip(): continue
        try: obj=json.loads(line)
        except Exception:
            rows.append(line); continue
        walk(obj,counts)
        rows.append(json.dumps(obj,sort_keys=True))
    text='\n'.join(rows)+'\n'
    p.write_text(text)
    summary[name]={'redactions':counts,'new_size_bytes':len(text.encode())}
summary['note']='Large terminal cell matrices and embedded child-process commands were replaced by sha256/size/prefix metadata after result generation; no pass/fail field was altered.'
(ART/'runtime-jsonl-redaction-summary.json').write_text(json.dumps(summary,indent=2))
print(json.dumps(summary,indent=2))
