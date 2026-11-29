#!/usr/bin/env python3
import subprocess,hashlib,json,re
from pathlib import Path
from datetime import datetime,timezone
R='/Users/devin/repos/deepseek-harness-gpui'
OLD='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'; NEW='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
paths=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/workspace_files.rs','rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs','rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs','rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs','rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs','rust/crates/api/workspace-files/src/units/u008b/mod.rs']
def show(c,p): return subprocess.check_output(['git','-C',R,'show',f'{c}:{p}'])
def sha(b): return hashlib.sha256(b).hexdigest()
def extract_fn(text,name):
    m=re.search(r'(?m)^\s*fn '+re.escape(name)+r'\b',text)
    if not m: return None
    i=text.find('{',m.end()); depth=0; ins=False; esc=False; start=i
    while i<len(text):
        ch=text[i]
        if ins:
            if esc: esc=False
            elif ch=='\\': esc=True
            elif ch=='"': ins=False
        else:
            if ch=='"': ins=True
            elif ch=='{': depth+=1
            elif ch=='}':
                depth-=1
                if depth==0: return text[m.start():i+1]
        i+=1
    return text[m.start():]
out={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'old_commit':OLD,'candidate_commit':NEW,'files':{},'main_functions':{}}
texts={}
for p in paths:
    a=show(OLD,p); b=show(NEW,p); texts[p]=b.decode()
    out['files'][p]={'identical_to_fleet54_candidate':a==b,'fleet54_sha256':sha(a),'candidate_sha256':sha(b)}
oldmain=show(OLD,paths[0]).decode(); newmain=texts[paths[0]]
for fn in ['apply_file_entries','handle_workspace_watch_event','navigator_changed','refresh_workspace','spawn_workspace_search','sync_workspace_watch']:
    a=extract_fn(oldmain,fn); b=extract_fn(newmain,fn)
    out['main_functions'][fn]={'same_as_fleet54_candidate':a==b,'candidate_sha256':sha((b or '').encode()),'fleet54_sha256':sha((a or '').encode()),'candidate_lines':len((b or '').splitlines())}
print(json.dumps(out,indent=2,sort_keys=True))
