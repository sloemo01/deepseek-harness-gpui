#!/usr/bin/env python3
import json, time
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/hero-session-list-visual')
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def load(p,default=None):
    try: return json.loads((ART/p).read_text())
    except Exception: return default
runtime_results=load('logs/runtime-results.json',{})
runtime_actions=[]
try:
    runtime_actions=[json.loads(x) for x in (ART/'logs/runtime-actions.jsonl').read_text().splitlines() if x.strip()]
except Exception: pass
launched=any(x.get('action')=='launch' for x in runtime_actions)
shots=[x for x in runtime_actions if x.get('action')=='screenshot']
lock_events=[x for x in runtime_actions if str(x.get('action','')).startswith('runtime_lock')]
own_runtime_captured=launched and bool(shots)
if own_runtime_captured:
    runtime_status='captured'
    blocked=None
elif launched:
    runtime_status='launched-incomplete'
    blocked='process launched but capture did not complete; see logs/runtime-actions.jsonl'
else:
    runtime_status='blocked-lock'
    blocked='/tmp/dsh47-runtime-lock remained owned by other fleet47 lanes throughout this lane\'s acquisition window; lock never stolen'
result={
 'lane':'hero-session-list-visual',
 'status':'fail',
 'central_commit':'a70f8725f89a66a9ba425bb05e98adaf4003fe28',
 'central_integration_commit':'eb495ec3979117df7d370d80f43a2c73436b5b92',
 'candidate_commit':'a70f8725f89a66a9ba425bb05e98adaf4003fe28',
 'binary_built_at':'2026-11-29T06:54:46.166035+00:00',
 'artifact_dir':str(ART),
 'defect_count':6,
 'summary':'Fail at exact candidate a70f8725. Mechanical exact-commit comparison shows all six fleet45 defect surfaces residual unchanged: preset remains outside the horizontal hero row; hover actions cannot reveal and More is oversized; running spinner remains wrong; triangle remains 16px; paint inset geometry remains wrong; flat first row still has unconditional top margin. ui-workspace/view.rs, ui-core metrics, and ui-conversation hero.rs are byte-identical to fleet45, and the integrated hero placement chain in changed main.rs is normalized-byte-identical. Supplemental exact-candidate runtime screenshots corroborate the hero row; this lane\'s own serialized runtime capture was blocked by continuous external lock ownership.',
 'oracle':{
   'repo':'/Users/devin/repos/deepseek-harness',
   'head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
   'reference_screenshot':{'path':'screenshots/oracle-reference-workspace-row.png','sha256':'0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909','width':1440,'height':900}
 },
 'runtime':{
   'captured':own_runtime_captured,
   'status':runtime_status,
   'blocked':blocked,
   'manifest_present':True,
   'manifest_candidate_commit':'a70f8725f89a66a9ba425bb05e98adaf4003fe28',
   'manifest_built_at':'2026-11-29T06:54:46.166035+00:00',
   'binary_verified_at':'2026-11-29T07:02:37Z',
   'dsh_sha256':'7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0',
   'dsh_gpui_sha256':'4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d',
   'lock_events_file':'logs/runtime-actions.jsonl',
   'processes_launched':1 if launched else 0,
   'lock_stolen':False,
   'launched_at':runtime_results.get('launch_timestamp'),
   'screenshot_times':[x.get('taken_at') or x.get('utc') for x in shots],
   'binary_built_at':'2026-11-29T06:54:46.166035+00:00',
   'supplemental_exact_candidate_screenshots':'logs/corroborating-runtime-provenance.json'
 },
 'pass_fail_matrix':[
   {'surface':'workspace chip internal metrics/icons','result':'pass'},
   {'surface':'base scoped SVG artwork','result':'pass'},
   {'surface':'agent preset seat internal metrics/icon','result':'pass'},
   {'surface':'hero workspace row metrics','result':'partial/fail HSLG-001'},
   {'surface':'agent preset placement','result':'fail HSLG-001'},
   {'surface':'resting timestamp/pin','result':'static-pass'},
   {'surface':'hover actions/context trigger','result':'fail HSLG-002'},
   {'surface':'activity precedence','result':'pass'},
   {'surface':'ongoing spinner geometry','result':'fail HSLG-003'},
   {'surface':'triangle replacement behavior','result':'pass'},
   {'surface':'triangle size','result':'fail HSLG-004'},
   {'surface':'session row height/radius','result':'pass'},
   {'surface':'paint inset/content x geometry','result':'fail HSLG-005'},
   {'surface':'flat first row spacing','result':'fail HSLG-006'}
 ],
 'fleet45_classification':{f'HSLG-00{i}':'residual-unchanged' for i in range(1,7)},
 'fixed_aspects':[
   'compact relative timestamp bucketing remains aligned with oracle',
   'resting pinned row has one passive 14px pin rather than duplicate pin glyphs',
   'activity priority keeps pending/running ahead of unread completion',
   'session rows keep radius::MD=12px and 32px height',
   'ten scoped base SVG assets exactly match oracle artwork',
   'workspace folder-to-triangle replacement behavior remains implemented',
   'workspace chip and agent-preset seat internal metrics remain oracle-aligned'
 ],
 'defects':[
   {'id':'HSLG-001','fleet45_classification':'residual-unchanged','severity':'critical','summary':'Agent preset seat remains outside the horizontal hero workspace row','oracle_refs':['packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147','packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700','packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-2'],'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19855-19873','rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194'],'reproduction':'Blank hero with presets: oracle has workspace chip and Standard mode adjacent in one row; candidate appends the seat as a separate centered vertical child before the composer.'},
   {'id':'HSLG-002','fleet45_classification':'residual-unchanged','severity':'critical','summary':'Resting timestamp/pin is implemented, but hover actions cannot reveal because display:none is only paired with a visibility change; context trigger is 16px rather than row-effective 14px','oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678','packages/client/ui-workspace/src/client/rows/Rows.module.css:253-324','packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458'],'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1363-1451','rust/crates/client/ui-workspace/src/units/u165c/view.rs:1453-1551'],'reproduction':'Hover a nonblank session row. Oracle replaces time/pin with More/archive/pin controls; candidate hides resting content but cannot reveal actions because gpui display:none remains.'},
   {'id':'HSLG-003','fleet45_classification':'residual-unchanged','severity':'major','summary':'Activity precedence remains fixed, but running activity marker is still a 10px loading-outline glyph rather than oracle 14px StateDot track-plus-arc spinner','oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:294-351','packages/client/ui-primitives/src/StateDot.tsx:36-77','packages/client/ui-primitives/src/StateDot.module.css:34-83'],'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:317-386','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3023-3047'],'reproduction':'Put a session in running state and compare the leading marker with the oracle StateDot ongoing spinner.'},
   {'id':'HSLG-004','fleet45_classification':'residual-unchanged','severity':'minor','summary':'Workspace expand triangle is 16px instead of oracle default 14px','oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233','packages/client/ui-primitives/src/icons/artwork.ts:42'],'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2033'],'reproduction':'Hover a workspace/project row in grouped mode; replacement triangle is oversized by 2px.'},
   {'id':'HSLG-005','fleet45_classification':'residual-unchanged','severity':'major','summary':'Session row radius is fixed, but transparent paint-inset geometry remains wrong: 2px focus-ring compensation substitutes for oracle 3px transparent border/padding-box model','oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16','packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13'],'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1322-1328','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3140-3144','rust/crates/client/ui-core/src/layout/metrics.rs:51-69'],'reproduction':'Select a session row and compare fill edge/content x-position with oracle; fill begins too far outward and content too far left.'},
   {'id':'HSLG-006','fleet45_classification':'residual-unchanged','severity':'minor','summary':'First flat-list session row still receives an unconditional 2px top margin','oracle_refs':['packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400'],'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1322','rust/crates/client/ui-workspace/src/units/u165c/view.rs:2759-2784'],'reproduction':'Switch ordering to Flat with at least one session; first row starts 2px lower than oracle.'}
 ],
 'evidence':{
   'static_checks':'logs/static-checks.json',
   'icon_comparison':'logs/icon-comparison.json',
   'relevant_diffstat':'logs/relevant-diffstat.log',
   'hero_placement_equal':'logs/hero-placement-normalized-equal.txt',
   'binary_verification':'logs/binary-verification.log',
   'runtime_preflight':'logs/runtime-preflight.json',
   'runtime_results':'logs/runtime-results.json',
   'corroborating_runtime':'logs/corroborating-runtime-provenance.json',
   'sources_dir':'sources/',
   'commands':'commands.log'
 },
 'timestamps':{
   'lane_started_utc':'2026-11-29T06:58:30Z',
   'static_extraction_utc':'2026-11-29T06:58:52Z',
   'binary_verified_utc':'2026-11-29T07:02:37Z',
   'result_written_utc':utc()
 },
 'constraints':'No product source edit, no branch switch, no commit/push/PR, no cargo build/test, no dependency install, no lock stealing, no large runtime state copied.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=False)+'\n')
print(json.dumps({'status':result['status'],'runtime':runtime_status,'defects':6}))
