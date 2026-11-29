#!/usr/bin/env python3
"""Generate backend terminal-RPC byte-stability evidence comparing fleet57 baseline to exact fleet58 candidate."""
import subprocess,json,hashlib,datetime
from pathlib import Path
REPO='/Users/devin/repos/deepseek-harness-gpui'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual')
def show(c): return subprocess.check_output(['git','-C',REPO,'show',c+':rust/apps/web/src/backend.rs'],text=True)
def extract_fn(text, marker):
    pos=text.index(marker); start=text.find('{',pos); i=start; depth=0; state='code'
    while i<len(text):
        c=text[i]; n=text[i+1] if i+1<len(text) else ''
        if state=='line':
            if c=='\n': state='code'
        elif state=='str':
            if c=='\\': i+=1
            elif c=='"': state='code'
        else:
            if c=='/' and n=='/': state='line'; i+=1
            elif c=='"': state='str'
            elif c=='{': depth+=1
            elif c=='}':
                depth-=1
                if depth==0: return text[pos:i+1]
        i+=1
    raise ValueError(marker)
a,b=show(OLD),show(NEW)
out={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),'path':'rust/apps/web/src/backend.rs','old_commit':OLD,'candidate_commit':NEW,'functions':{}}
for marker in ['async fn terminal_environment','async fn terminal_shells','async fn terminal_list','async fn terminal_create','async fn terminal_rename','async fn terminal_close','fn terminal_watch_stream','fn terminal_retain_stream','async fn terminal_attach_stream']:
    x,y=extract_fn(a,marker),extract_fn(b,marker)
    lines=[i+1 for i,l in enumerate(b.splitlines()) if marker in l]
    out['functions'][marker]={'fleet57_sha256':hashlib.sha256(x.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(y.encode()).hexdigest(),'byte_identical_after_line_shift':x==y,'fleet57_lines':len(x.splitlines()),'candidate_lines':len(y.splitlines()),'candidate_start_line':lines[0] if lines else None}
(ART/'backend-terminal-function-stability.json').write_text(json.dumps(out,indent=2))
print(json.dumps({k:v['byte_identical_after_line_shift'] for k,v in out['functions'].items()},indent=2))
