#!/usr/bin/env python3
"""Create exact right-sidebar crops for fleet58 quick-probe screenshots."""
import hashlib,json,pathlib,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/right-sidebar-panels-residual')
SHOTS=ART/'screenshots'; LOGS=ART/'logs'
summary=json.loads((ART/'runtime-quick-summary.json').read_text())
m=summary.get('window_metrics') or {}
x,y,w,h=m.get('x',160),m.get('y',190),m.get('width',1280),m.get('height',820)
rx=x+w-576
pairs=[
 ('10-quick-start-guide.png','10a-quick-start-guide-right576.png'),
 ('11-quick-more-tools-menu.png','11a-quick-more-menu-right576.png'),
 ('12-quick-first-terminal.png','12a-quick-first-terminal-right576.png'),
 ('13-quick-cmd-t-after-5s.png','13a-quick-cmd-t-blank-right576.png'),
]
entries=[]
for srcname,outname in pairs:
 src=SHOTS/srcname; out=SHOTS/outname
 if not src.exists(): continue
 subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(src),'-vf',f'crop=576:{h}:{rx}:{y}',str(out)],check=True)
 data=out.read_bytes()
 entries.append({'file':'screenshots/'+outname,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'crop':[rx,y,rx+576,y+h],'created_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())})
(LOGS/'runtime-quick-crops.json').write_text(json.dumps({'window_metrics':m,'right_x':rx,'entries':entries},indent=2))
print(json.dumps({'quick_crops':len(entries),'right_x':rx,'window':m},sort_keys=True))
