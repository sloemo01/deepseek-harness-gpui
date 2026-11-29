#!/usr/bin/env python3
"""Machine screenshot/behavior analysis for fleet60 runtime-smoke-version-preview."""
import hashlib, json, pathlib, sys
from collections import defaultdict
ART=pathlib.Path(__file__).resolve().parent
sys.path.insert(0,str(ART))
import run_validation as rv

def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest() if p.exists() else None

def png_pixels(path, points):
    try:
        w,h,rows=rv.read_png_rgba(path)
    except Exception as e:
        return {'error':str(e)}
    out={'width':w,'height':h,'points':{}}
    for x,y in points:
        if 0 <= x < w and 0 <= y < h:
            i=x*4; out['points'][f'{x},{y}']=list(rows[y][i:i+4])
    return out

def info(name):
    p=ART/'screenshots'/name
    d={'exists':p.exists(),'sha256':sha(p),'bytes':p.stat().st_size if p.exists() else 0}
    if p.exists():
        d['mask_fraction']=rv.modal_mask_fraction(p)
        d['primary_button_detection']=rv.detect_primary_button(p)
        d['sidebar_probe']=png_pixels(p,[(20,500),(80,500),(150,500),(210,500),(400,700),(80,300),(150,300)])
    return d

actions=[]
p=ART/'logs/runtime-actions.jsonl'
if p.exists():
    for line in p.read_text().splitlines():
        try: actions.append(json.loads(line))
        except json.JSONDecodeError: pass
shots=[a for a in actions if a.get('action')=='screenshot']
byhash=defaultdict(list)
for s in shots: byhash[s.get('sha256')].append(s.get('file'))
summary=json.loads((ART/'runtime-summary.json').read_text()) if (ART/'runtime-summary.json').exists() else {}
names=['04-settled-preview-modal.png','05-after-escape.png','06-after-backdrop-click.png','07-after-tab.png','08-after-enter.png','09-after-modal-scroll.png','10-after-continue-click.png','11-after-composer-probe.png']
images={n:info(n) for n in names}
base=json.loads((ART/'fleet58-baseline-screenshot-hashes.json').read_text()) if (ART/'fleet58-baseline-screenshot-hashes.json').exists() else {}
for n,d in images.items():
    d['fleet58_same_sha256']=bool(d.get('sha256')) and base.get(n,{}).get('sha256')==d.get('sha256')
    d['fleet58_baseline_sha256']=base.get(n,{}).get('sha256')

def dark_at(d,x,y):
    try: return d['sidebar_probe']['points'][f'{x},{y}'][:3] in ([128,129,135],[127,129,135])
    except Exception: return False

def maskish_at(d,x,y):
    try:
        rgb=d['sidebar_probe']['points'][f'{x},{y}'][:3]
        return rgb in ([194,194,194],[193,193,193])
    except Exception: return False
s04=images['04-settled-preview-modal.png']; s05=images['05-after-escape.png']; s06=images['06-after-backdrop-click.png']; s08=images['08-after-enter.png']; s09=images['09-after-modal-scroll.png']; s10=images['10-after-continue-click.png']
derived={
 'modal_present_initial': s04.get('mask_fraction',0) > .2,
 'implicit_escape_blocked': bool(s04.get('sha256')) and s04.get('sha256')==s05.get('sha256') or s05.get('mask_fraction',0)>.2,
 'implicit_backdrop_blocked': bool(s04.get('sha256')) and s04.get('sha256')==s06.get('sha256') or s06.get('mask_fraction',0)>.2,
 'initial_primary_button_detected': bool(s04.get('primary_button_detection',{}).get('detected')),
 'after_scroll_primary_button_detected': bool(s09.get('primary_button_detection',{}).get('detected')),
 'initial_content_incomplete_inferred': (not s04.get('primary_button_detection',{}).get('detected')) and bool(s09.get('primary_button_detection',{}).get('detected')),
 'modal_still_present_after_enter': s08.get('mask_fraction',0)>.2,
 'enter_changed_underlay_sidebar': dark_at(s04,80,500) and dark_at(s04,150,500) and maskish_at(s08,80,500) and maskish_at(s08,150,500),
 'modal_gone_after_continue_click': s10.get('exists') and s10.get('mask_fraction',1)==0,
}
cli=summary.get('cli_version_probes',{})
cli_results={}
for k,v in cli.items():
    cli_results[k]={'exit_code':v.get('exit_code'),'stdout':v.get('stdout'),'stderr':v.get('stderr'),'exact_expected':v.get('stdout')==v.get('expected_stdout_exact') and v.get('exit_code')==v.get('oracle_expected_exit') and v.get('stderr','')==''}
out={
 'screenshot_count':len(shots),
 'screenshots':[{k:s.get(k) for k in ['file','utc','sha256','bytes','mode']} for s in shots],
 'identical_capture_groups':[v for v in byhash.values() if len(v)>1],
 'images':images,
 'derived':derived,
 'cli_results':cli_results,
 'gui':{k:summary.get('gui',{}).get(k) for k in ['launched_at','pid','backend_ready','backend_wait_ended_at','window_metrics','process_alive_after_interactions','panic_in_stderr','final_exit','preview_modal_detected_from','primary_button_detection_after_scroll']},
 'manifest':summary.get('manifest'),
 'binaries':summary.get('binaries'),
 'runtime_state_removed':summary.get('runtime_state_removed'),
 'finished_at':summary.get('finished_at'),
}
(ART/'runtime-behavior-analysis.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps(out['derived'],indent=2,sort_keys=True))
