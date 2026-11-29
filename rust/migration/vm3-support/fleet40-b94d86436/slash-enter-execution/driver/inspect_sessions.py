#!/usr/bin/env python3
import json, pathlib, subprocess, sys
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/slash-enter-execution')
root=OUT/'runtime-state/isolated-home/profiles/desktop/desktop-backend/sessions'
files=sorted(root.glob('**/session.v4.jsonl.zstd'),key=lambda p:p.stat().st_mtime) if root.exists() else []
if not files:
 print(json.dumps({'sessions':0,'command_runs':[],'command_dones':[],'user_messages':[],'path':None})); raise SystemExit
src=files[-1]
r=subprocess.run(['zstd','-dc',str(src)],capture_output=True)
if r.returncode: raise SystemExit(r.stderr.decode())
lines=r.stdout.decode(errors='replace').splitlines()
(OUT/'logs/latest-session.jsonl').write_text('\n'.join(lines)+'\n')
runs=[]; dones=[]; users=[]; others=[]
for i,line in enumerate(lines,1):
 try: ev=json.loads(line)
 except: continue
 typ=ev.get('type'); data=ev.get('data') or {}
 if typ=='command/run': runs.append({'line':i,'name':data.get('name'),'args':data.get('args'),'commandId':data.get('commandId'),'source':data.get('source')})
 elif typ=='command/done': dones.append({'line':i,'commandId':data.get('commandId'),'status':data.get('status'),'error':data.get('error'),'result':data.get('result')})
 elif typ=='agent/inbox/spliced':
  for item in ((data.get('inserted') or [])):
   if item.get('role')=='user':
    text=''.join(part.get('text','') for part in item.get('content') or [] if isinstance(part,dict))
    users.append({'line':i,'text':text,'source':item.get('source')})
print(json.dumps({'sessions':len(files),'path':str(src),'events':len(lines),'command_runs':runs,'command_dones':dones,'user_messages':users},indent=2))
