#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/hero-session-list-visual')
BASE=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/hero-session-list-visual')
C='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE=subprocess.check_output(['git','-C','/Users/devin/repos/deepseek-harness','rev-parse','HEAD'],text=True).strip()
BUILT=json.loads(pathlib.Path('/Users/devin/dsh-fleet58-runtime/build-manifest.json').read_text())['built_at']
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sha(p):
 d=(ART/p).read_bytes(); return {'sha256':hashlib.sha256(d).hexdigest(),'bytes':len(d)}
def write(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
runtime=json.loads((ART/'logs/runtime-results.json').read_text())
# Start from the fleet57 defect inventory, then apply only mechanically verified line/reference updates.
defects=json.loads((BASE/'logs/defects.json').read_text())['defects']
for d in defects:
    d['status_at_725e33f2']=d.pop('status_at_4265dcae')
    d['candidate_refs']=[x.replace('rust/apps/dsh-gpui/src/main.rs:19711-19728','rust/apps/dsh-gpui/src/main.rs:19912-19929')
                          .replace('rust/crates/client/ui-workspace/src/units/u165c/view.rs:3317-3339','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3339-3361')
                          .replace('rust/apps/dsh-gpui/src/main.rs:9564-9573','rust/apps/dsh-gpui/src/main.rs:9603-9612')
                          .replace('rust/apps/dsh-gpui/src/main.rs:10665-10688','rust/apps/dsh-gpui/src/main.rs:10719-10742') for x in d['candidate_refs']]
    d['reproduction']=d['reproduction'].replace('main.rs:19727','main.rs:19928').replace('main.rs:19728','main.rs:19929')
    d['reproduction']=d['reproduction'].replace('fleet56 in logs/hero-block-evolution.json','fleet57 in logs/hero-block-evolution.json')
    d['reproduction']=d['reproduction'].replace('view.rs:3317-3339','view.rs:3339-3361')
    d['reproduction']=d['reproduction'].replace('main.rs:9564-9573','main.rs:9603-9612').replace('main.rs:10665-10688','main.rs:10719-10742')
    d['revalidation_note']='Re-probed at exact candidate 725e33f2 with static_validate.py; boolean probe unchanged in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described 725e33f2 binary.'
defect_doc={'candidate_commit':C,'generated_at':utc(),'defect_count':len(defects),'defects':defects,'fixed_fleet45_fleet53_fleet54_fleet55_fleet56_fleet57_defects_in_this_lane':[],'new_relevant_regressions_at_candidate':[]}
write('logs/defects.json',defect_doc)
rows=[
 {'surface':'Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading','result':'pass','evidence':'logs/icon-comparison.json: 12/12 exact SVG string matches at candidate blob hashes; logs/icon-blob-evolution.json all unchanged from fleet57'},
 {'surface':'Workspace chip internals','result':'pass','evidence':'candidate rust/crates/client/ui-conversation/src/units/u117c/hero.rs:22-80; oracle packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-60'},
 {'surface':'Agent preset seat internal resting geometry','result':'pass','evidence':'candidate rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43 and views.rs:474-503; oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:13-35'},
 {'surface':'Hero row/preset composition','result':'fail','defect':'HSLG-001','evidence':'candidate rust/apps/dsh-gpui/src/main.rs:19912-19929; oracle ConversationContent.tsx:123-147; screenshots/01z-hero-center.png vs oracle-hero-workspace-row-crop.png'},
 {'surface':'Compact timestamp bucketing/copy','result':'pass','evidence':'candidate view.rs:273-294 plus generated u163a locales; oracle relative-time.ts:25-36 and ui-workspace locales.ts en; logs/static-mechanical-checks.json en_time_copy_matches_oracle=true'},
 {'surface':'Resting timestamp/pin composition','result':'pass','evidence':'candidate view.rs:1347-1380; oracle Rows.tsx:650-662 and Rows.module.css:287-297; screenshots/05-sidebar-resting-after-selection.png'},
 {'surface':'Session hover actions/context trigger','result':'fail','defect':'HSLG-002','evidence':'candidate view.rs:1386-1435 and 1591-1596; oracle Rows.tsx:664-678 and Rows.module.css:308-318,438-458; screenshots/03-sidebar-hover-pinned-row.png'},
 {'surface':'Activity priority','result':'pass','evidence':'candidate view.rs:313-381; oracle Rows.tsx:294-351'},
 {'surface':'Running marker','result':'fail','defect':'HSLG-003','evidence':'candidate view.rs:3005-3040; oracle StateDot.tsx:36-77 and StateDot.module.css:34-83'},
 {'surface':'Workspace triangle replacement behavior','result':'fail','defect':'HSLG-007','evidence':'candidate view.rs:1980-2014 and 2038-2083; gpui hidden semantics sources/gpui-0.2.2-hidden-semantics.txt; oracle Rows.module.css:156-162,253-270; screenshots/02-sidebar-hover-workspace-row.png vs oracle-reference-workspace-row.png'},
 {'surface':'Triangle size/color/rotation/transition','result':'fail','defect':'HSLG-004','evidence':'candidate view.rs:2001-2014; oracle Rows.module.css:132-171; sources/gpui-0.2.2-radians-semantics.txt'},
 {'surface':'Session/workspace row height/radius','result':'pass','evidence':'candidate view.rs:1303-1307,1914-1918; oracle Rows.module.css:1-16,111-124'},
 {'surface':'Paint inset/content x geometry','result':'fail','defect':'HSLG-005','evidence':'candidate view.rs:1309-1312,1919-1922,3124-3126; metrics.rs:51-69; oracle Rows.module.css:1-16 and SidebarRoot.module.css:9-13'},
 {'surface':'First flat row spacing','result':'fail','defect':'HSLG-006','evidence':'candidate view.rs:1306 and 2755-2763; oracle WorkspaceBrowser.module.css:396-400'},
 {'surface':'Context-menu data model and pin/unpin entries','result':'pass','evidence':'candidate view.rs:1591-1607,1960-1964,2473-2650; oracle Rows.tsx:228-244,668-678; screenshots/06-sidebar-session-context-menu.png'},
 {'surface':'Collapsed workspace active color','result':'fail','defect':'HSLG-008','evidence':'candidate view.rs:1975-1979; oracle Rows.tsx:194-205'},
 {'surface':'Context-menu replacement lifecycle','result':'fail','defect':'HSLG-009','evidence':'candidate view.rs:1591-1596,1960-1964,3339-3361; oracle ui-context-menu README.md:48 and index.ts:147-168; screenshots/07-sidebar-workspace-context-menu.png'},
 {'surface':'Context-menu Escape dismissal','result':'fail','defect':'HSLG-010','evidence':'candidate view.rs:1086-1094,2473-2650,3339-3361 plus shell main.rs:9603-9612,10719-10742; oracle ui-primitives Menu.tsx:104-112,405-418,507-517; screenshots/07-sidebar-workspace-context-menu.png'},
]
matrix={'candidate_commit':C,'oracle_head':ORACLE,'generated_at':utc(),'passed_surfaces':sum(r['result']=='pass' for r in rows),'failed_surfaces':sum(r['result']=='fail' for r in rows),'rows':rows}
write('logs/pass-fail-matrix.json',matrix)
shotinv={p.name:sha(pathlib.Path('screenshots')/p.name) for p in sorted((ART/'screenshots').glob('*.png'))}
write('logs/screenshot-inventory.json',{'generated_at':utc(),'screenshots':shotinv})
result={
 'lane':'hero-session-list-visual','status':'fail','candidate_commit':C,'central_commit':C,'oracle_head':ORACLE,'binary_built_at':BUILT,
 'defect_count':len(defects),'fixed_count':0,'new_relevant_regression_count':0,
 'summary':'10 residual visual/behavioral defects; 8 scoped surfaces pass; no relevant fixed defects or new relevant regressions found at exact candidate 725e33f2. Post-fleet57 main.rs/view.rs changes are outside the lane-owned defect patterns or limited to account-key retention; all boolean probes, hero integration, shell Escape functions, row-region implementation, root dismissal snippet, and scoped icons are unchanged. Fresh runtime captures reconfirm the visible failures.',
 'artifact_dir':str(ART),'evidence_md':'evidence.md','generated_at':utc(),'updated_at':utc(),
 'runtime':{k:runtime.get(k) for k in ['launch_timestamp','finished_utc','seed_status','workspaceId','sessionIds','steps','temp_removed']},
 'screenshot_inventory':shotinv,
}
write('result.json',result)
print(json.dumps({'defect_count':len(defects),'passes':matrix['passed_surfaces'],'failures':matrix['failed_surfaces'],'result':'fail'},indent=2))
