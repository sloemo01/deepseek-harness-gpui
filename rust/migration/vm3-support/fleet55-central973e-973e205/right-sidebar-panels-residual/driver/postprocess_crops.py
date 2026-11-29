#!/usr/bin/env python3
"""Create right-sidebar crops and hashes for fleet55 runtime screenshots."""
import hashlib,json,pathlib,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/right-sidebar-panels-residual')
SHOTS=ART/'screenshots'; LOGS=ART/'logs'
summary=json.loads((ART/'runtime-summary.json').read_text())
m=summary.get('window_metrics_after_open') or {}
x,y,w,h=m.get('x',160),m.get('y',190),m.get('width',1280),m.get('height',820)
rx=x+w-576
pairs=[
 ('02-more-tools-menu.png','02a-more-menu-right576.png'),
 ('03-shell-menu.png','03a-shell-menu-right576.png'),
 ('06-terminal-after-owner-wait.png','06a-terminal-blank-right576.png'),
 ('07-shell-prompt-echo.png','07a-shell-echo-right576.png'),
 ('08-cmd-t-effect.png','08a-cmd-t-readonly-right576.png'),
]
entries=[]
for srcname,outname in pairs:
 src=SHOTS/srcname; out=SHOTS/outname
 if not src.exists(): continue
 subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(src),'-vf',f'crop=576:{h}:{rx}:{y}',str(out)],check=True)
 data=out.read_bytes()
 entries.append({'file':'screenshots/'+outname,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'crop':[rx,y,rx+576,y+h],'created_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())})
# include driver-created crops
for name in ['01a-start-guide-right576.png','01b-guide-cards-zoom.png']:
 p=SHOTS/name
 if p.exists():
  data=p.read_bytes(); entries.append({'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)})
(LOGS/'runtime-crop-sha256.txt').write_text(''.join(f"{e['sha256']}  {e['file']}\n" for e in entries))
(LOGS/'runtime-crops.json').write_text(json.dumps({'window_metrics':m,'right_x':rx,'entries':entries},indent=2))
print(json.dumps({'crops':len(entries),'right_x':rx,'window':m},sort_keys=True))
