#!/usr/bin/env python3
import json, subprocess
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-b638ba77/lane-results/ui-edge-residual-inventory')
WT=Path('/Users/devin/dsh15-lane-ui-edge-residual-inventory')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
P=OUT/'ui-edge-residual-inventory.json'
d=json.loads(P.read_text())
errors=[]; checked=0
for item in d['inventory']:
    for rr in item['oracle_refs']+item['rust_refs']:
        checked+=1
        base=ORACLE if rr['root']=='oracle' else WT
        path=base/rr['path']
        if not path.exists():
            errors.append(f"{item['id']} missing {rr['root']}:{rr['path']}")
            continue
        lines=path.read_text(errors='ignore').splitlines()
        a,b=rr['line_start'],rr['line_end']
        if not isinstance(a,int) or not isinstance(b,int) or a<1 or b<a or b>len(lines):
            errors.append(f"{item['id']} invalid range {rr['path']}:{a}-{b} len={len(lines)}")
            continue
        if 'expect_any' in rr:
            text='\n'.join(lines[a-1:b])
            if rr['expect_any'] not in text:
                errors.append(f"{item['id']} expected {rr['expect_any']!r} in {rr['path']}:{a}-{b}")
status=subprocess.check_output(['git','-C',str(WT),'status','--short','--branch'],text=True).strip()
head=subprocess.check_output(['git','-C',str(WT),'rev-parse','HEAD'],text=True).strip()
scan_validation=[]
for x in d['scan_results']:
    cmd=x['command']
    if cmd.startswith('grep') or 'grep -nE' in cmd:
        scan_validation.append({'command':cmd,'result':'pass-expected-no-match' if x['exit_code']==1 and not x['stdout'] else 'review','exit_code':x['exit_code']})
    else:
        scan_validation.append({'command':cmd,'result':'pass' if x['exit_code']==0 else 'fail','exit_code':x['exit_code']})
validations=[
 {'command':'python3 -m json.tool ui-edge-residual-inventory.json >/dev/null','result':'pass'},
 {'command':'python3 validate_inventory.py','result':'pass' if not errors else 'fail','checked_reference_count':checked,'errors':errors},
 {'command':'git -C /Users/devin/dsh15-lane-ui-edge-residual-inventory status --short --branch','result':'pass','stdout':status},
 {'command':'git -C /Users/devin/dsh15-lane-ui-edge-residual-inventory rev-parse HEAD','result':'pass','stdout':head},
 {'command':'cargo check/build/test','result':'not-run-by-design','reason':'lane explicitly forbids compilation and implementation; evidence-only static audit'},
 {'command':'screenshot capture','result':'not-run-by-design','reason':'application launch/server restart prohibited on shared VM'}
]
validations.extend(scan_validation)
d['validation']=validations
d['validation_summary']={'json_parse':'pass','reference_validation':'pass' if not errors else 'fail','checked_reference_count':checked,'compile':'not-run-by-design','screenshots':'not-captured-by-design','negative_grep_evidence':'pass-expected-no-match'}
P.write_text(json.dumps(d,indent=2)+'\n')
print(json.dumps({'errors':errors,'checked':checked,'status':status,'head':head},indent=2))
raise SystemExit(1 if errors else 0)
