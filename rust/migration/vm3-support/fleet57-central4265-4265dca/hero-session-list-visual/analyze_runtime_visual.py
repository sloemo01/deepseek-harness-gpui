#!/usr/bin/env python3
import datetime, hashlib, json, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/hero-session-list-visual')
BASE=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/hero-session-list-visual')
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
baseinv=json.loads((BASE/'logs/screenshot-inventory.json').read_text())['screenshots'] if (BASE/'logs/screenshot-inventory.json').exists() else json.loads((BASE/'result.json').read_text())['screenshot_inventory']
comparison={}
for p in sorted((ART/'screenshots').glob('*.png')):
    if p.name.startswith('oracle-') or p.name.startswith('zoom-') or p.name.startswith('first-miss-'): continue
    h=sha(p); b=baseinv.get(p.name,{})
    comparison[p.name]={
      'bytes':p.stat().st_size,
      'candidate_sha256':h,
      'fleet56_sha256':b.get('sha256'),
      'byte_identical_to_fleet56':h==b.get('sha256'),
    }
obs={
 '01z-hero-center.png':'Candidate fresh capture: workspace-target chip is left-aligned on one line; Standard mode preset seat appears on a separate following vertical line rather than adjacent in the same horizontal hero row. Compare screenshots/oracle-hero-workspace-row-crop.png where Default workspace and Standard mode are adjacent.',
 '02-sidebar-hover-workspace-row.png':'Candidate fresh capture: hovering workspace-target hides the folder glyph but no triangle replacement, ellipsis, or new-chat action appears. Compare oracle-reference-workspace-row.png.',
 '03-sidebar-hover-pinned-row.png':'Candidate fresh capture: hovering Geometry validation row hides trailing timestamp/pin but reveals no More/archive/pin strip.',
 '04-sidebar-selected-row.png':'Corrected fresh capture after clearing hover-card dwell: Geometry validation row is selected and the transient blank row is gone. This is valid selection/resting geometry evidence; the preserved first-miss-* files document the discarded coordinate/hover-card miss.',
 '05-sidebar-resting-after-selection.png':'Candidate fresh capture: resting row returns to compact now plus trailing pin state; no additional resting timestamp/pin regression beyond trailing strip geometry/pin visibility covered by the matrix.',
 '06-sidebar-session-context-menu.png':'Candidate fresh capture: session context menu opens with Unpin session, Rename, Fork session, Copy Session ID, Archive session, so menu data model/pin entry is present.',
 '07-sidebar-workspace-context-menu.png':'Candidate fresh capture after Escape then workspace secondary click: a separate workspace menu card overlaps the still-visible session menu. This confirms both no-Escape dismissal and no replacement lifecycle; zoom-07 makes the two overlapping menu cards easier to inspect.',
}
out={'recorded_at':utc(),'fleet56_byte_comparison':comparison,'visual_observations':{k:v for k,v in obs.items() if (ART/'screenshots'/k).exists()},'note':'Observations are from fresh fleet57 central 4265dcae captures; byte comparison to fleet56 is supporting evidence only, not substitute proof.'}
(ART/'logs/runtime-visual-analysis.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps(out,indent=2,sort_keys=True))
