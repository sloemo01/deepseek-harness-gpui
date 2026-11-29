#!/usr/bin/env python3
import datetime, hashlib, json, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/hero-session-list-visual')
C='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
BUILT='2026-11-29T13:44:49.602918+00:00'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sha(p):
 d=(ART/p).read_bytes(); return {'sha256':hashlib.sha256(d).hexdigest(),'bytes':len(d)}
def write(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
runtime=json.loads((ART/'logs/runtime-results.json').read_text()) if (ART/'logs/runtime-results.json').exists() else {}
static=json.loads((ART/'logs/static-mechanical-checks.json').read_text())
# Defects are exact source-proven. Runtime captures independently reconfirm the four visible hover/hero/menu failures.
defects=[
 {
  'id':'HSLG-001','severity':'critical','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Agent preset seat remains outside the horizontal hero workspace row',
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19711-19728','rust/crates/client/ui-conversation/src/units/u117c/hero.rs:160-194','rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127'],
  'oracle_refs':['packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147','packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700','packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-35'],
  'reproduction':'Open a blank hero with a ready preset. Oracle keeps WorkspaceChip, workspace slot, and conversation.hero.agentPreset inside one .heroWorkspaceRow. Candidate closes the row after workspace_chip/picker at main.rs:19727 and appends agent_preset_seat as the next vertical child at main.rs:19728. Fresh screenshots/01z-hero-center.png shows workspace-target on one line and Standard mode centered on the next line; oracle crop screenshots/oracle-hero-workspace-row-crop.png shows them adjacent. The exact hero integration block hash is unchanged from fleet56 in logs/hero-block-evolution.json.',
  'fresh_visual_evidence':'screenshots/01z-hero-center.png versus screenshots/oracle-hero-workspace-row-crop.png'
 },
 {
  'id':'HSLG-002','severity':'critical','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Session hover action strip cannot reveal; context trigger is oversized',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1435','rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678','packages/client/ui-workspace/src/client/rows/Rows.module.css:308-318','packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458'],
  'reproduction':'Hover a nonblank session row. Oracle display-switches .rowActions to inline-flex and hides resting time/pin. Candidate applies .hidden() (gpui Display::None) at view.rs:1394 and group hover only sets visibility=Visible at view.rs:1395, so the strip can never display; its ellipsis glyph is 16px at view.rs:1435 rather than the oracle effective 14px. Fresh screenshots/03-sidebar-hover-pinned-row.png shows resting trailing content removed but no More/archive/pin strip.',
  'fresh_visual_evidence':'screenshots/03-sidebar-hover-pinned-row.png'
 },
 {
  'id':'HSLG-003','severity':'major','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Running marker is the wrong spinner',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:3005-3040'],
  'oracle_refs':['packages/client/ui-primitives/src/StateDot.tsx:36-77','packages/client/ui-primitives/src/StateDot.module.css:34-83'],
  'reproduction':'Put a session in running state and compare the leading marker. Oracle uses a 14px StateDot track plus animated arc with synchronized 1.5s spin/dash; candidate rotates the whole 10px loading-outline glyph. Static exact-source proof; the seeded visual row was idle, so no fresh running-row screenshot is claimed.',
  'fresh_visual_evidence':'static only in this run'
 },
 {
  'id':'HSLG-004','severity':'minor','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Workspace triangle metrics/color/rotation/transition do not match',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2014'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233','packages/client/ui-workspace/src/client/rows/Rows.module.css:132-171'],
  'reproduction':'Hover/expand a workspace row in grouped mode. Oracle uses 14px triangle-right-fill in the tertiary slot color, rotates 90deg, and transitions for 150ms. Candidate uses 16px/caption, no transition, and radians(90) even though gpui radians() stores a raw radian value (sources/gpui-0.2.2-radians-semantics.txt), making the open rotation about 116.6 degrees modulo a turn.',
  'fresh_visual_evidence':'covered structurally by screenshots/02-sidebar-hover-workspace-row.png (no triangle appears at all)'
 },
 {
  'id':'HSLG-005','severity':'major','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Transparent paint-inset row geometry is absent',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312','rust/crates/client/ui-workspace/src/units/u165c/view.rs:1919-1922','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3124-3126','rust/crates/client/ui-core/src/layout/metrics.rs:51-69'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16','packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13'],
  'reproduction':'Select a session/workspace row and compare fill horizontal inset/content x-position. Oracle uses a 3px transparent inline border plus background-clip: padding-box. Candidate subtracts the 2px focus-ring width instead, so paint reaches too far outward and content shifts left.',
  'fresh_visual_evidence':'static geometry proof; selection captures are screenshots/04-sidebar-selected-row.png and 05-sidebar-resting-after-selection.png'
 },
 {
  'id':'HSLG-006','severity':'minor','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'First flat-list row has an extra 2px top margin',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1307','rust/crates/client/ui-workspace/src/units/u165c/view.rs:2755-2763'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400'],
  'reproduction':'Switch to flat ordering with at least one session. Oracle spacing is sibling-only .flatList > * + *; candidate unconditionally applies .mt(px(ROW_GAP)) to every row and the flat loop has no first-row exception.',
  'fresh_visual_evidence':'static only in this grouped-mode runtime capture'
 },
 {
  'id':'HSLG-007','severity':'critical','status_at_4265dcae':'residual','classification_vs_fleet45':'new_changed_regression_after_fleet45_still_residual',
  'title':'Workspace chevron and quick actions cannot reveal',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1980-2014','rust/crates/client/ui-workspace/src/units/u165c/view.rs:2038-2083'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162','packages/client/ui-workspace/src/client/rows/Rows.module.css:253-270','packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458'],
  'reproduction':'Hover a workspace/project row. Oracle replaces folder with a triangle and shows More/create controls. Candidate hides the folder, but replacement chevron and actions are .hidden() display-none nodes whose hover refinement only changes visibility, so nothing appears. Workspace More is also 16px rather than effective 14px. Fresh screenshots/02-sidebar-hover-workspace-row.png confirms the blank leading slot/no actions versus screenshots/oracle-reference-workspace-row.png.',
  'fresh_visual_evidence':'screenshots/02-sidebar-hover-workspace-row.png versus screenshots/oracle-reference-workspace-row.png'
 },
 {
  'id':'HSLG-008','severity':'minor','status_at_4265dcae':'residual','classification_vs_fleet45':'residual',
  'title':'Collapsed workspace active color ignores the expanded gate',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975-1979'],
  'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:194-205'],
  'reproduction':'Collapse a workspace containing the current session. Oracle active color is containsCurrentDescendant || (group.expanded && group.containsCurrent); candidate uses group.contains_current || contains_current_descendant with no expanded conjunct.',
  'fresh_visual_evidence':'static only in this run'
 },
 {
  'id':'HSLG-009','severity':'major','status_at_4265dcae':'residual','classification_vs_fleet45':'residual_newly_identified_in_fleet54_still_residual',
  'title':'Session and workspace context menus can coexist instead of replacement',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596','rust/crates/client/ui-workspace/src/units/u165c/view.rs:1960-1964','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3317-3339'],
  'oracle_refs':['packages/client/ui-context-menu/README.md:48','packages/client/ui-context-menu/src/client/index.ts:147-168'],
  'reproduction':'Right-click a nonblank session row, then right-click the workspace row. Oracle has one shared popup occurrence and a farther gesture replaces it. Candidate stores session_menu/workspace_menu independently; row secondary-click stops propagation before root dismissal, so both remain visible. Fresh screenshots/07-sidebar-workspace-context-menu.png shows the workspace menu overlapping the still-visible session menu when captured with the corrected row coordinate.',
  'fresh_visual_evidence':'screenshots/06-sidebar-session-context-menu.png and screenshots/07-sidebar-workspace-context-menu.png'
 },
 {
  'id':'HSLG-010','severity':'major','status_at_4265dcae':'residual','classification_vs_fleet45':'residual_newly_identified_in_fleet54_still_residual',
  'title':'Context menus have no Escape dismissal path',
  'candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1086-1094','rust/crates/client/ui-workspace/src/units/u165c/view.rs:2473-2650','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3317-3339','rust/apps/dsh-gpui/src/main.rs:9564-9573','rust/apps/dsh-gpui/src/main.rs:10665-10688'],
  'oracle_refs':['packages/client/ui-primitives/src/Menu.tsx:104-112','packages/client/ui-primitives/src/Menu.tsx:405-418','packages/client/ui-primitives/src/Menu.tsx:507-517'],
  'reproduction':'Open a session context menu and press Escape. Oracle Menu closes on Escape and returns focus; candidate workspace-menu state has no Escape handling (the only u165c Escape binding is the search pill at view.rs:1089). The shell-wide escape_key_down at main.rs:9564-9573 calls close_drawer_surface, whose terminal/settings/More/drawer branches at main.rs:10665-10688 never clear session_menu or workspace_menu. The fresh corrected capture presses Escape before workspace secondary click; screenshots/07-sidebar-workspace-context-menu.png still shows the prior session menu.',
  'fresh_visual_evidence':'screenshots/07-sidebar-workspace-context-menu.png'
 }
]
defect_doc={'candidate_commit':C,'generated_at':utc(),'defect_count':len(defects),'defects':defects,'fixed_fleet45_fleet53_fleet54_fleet55_fleet56_defects_in_this_lane':[],'new_relevant_regressions_at_candidate':[]}
write('logs/defects.json',defect_doc)
rows=[
 {'surface':'Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading','result':'pass','evidence':'logs/icon-comparison.json: 12/12 exact SVG string matches at candidate blob hashes'},
 {'surface':'Workspace chip internals','result':'pass','evidence':'candidate rust/crates/client/ui-conversation/src/units/u117c/hero.rs:22-80; oracle packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-60'},
 {'surface':'Agent preset seat internal resting geometry','result':'pass','evidence':'candidate rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43 and views.rs:474-503; oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:13-35'},
 {'surface':'Hero row/preset composition','result':'fail','defect':'HSLG-001','evidence':'candidate rust/apps/dsh-gpui/src/main.rs:19711-19728; oracle ConversationContent.tsx:123-147; screenshots/01z-hero-center.png vs oracle-hero-workspace-row-crop.png'},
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
 {'surface':'Context-menu replacement lifecycle','result':'fail','defect':'HSLG-009','evidence':'candidate view.rs:1591-1596,1960-1964,3317-3339; oracle ui-context-menu README.md:48 and index.ts:147-168; screenshots/07-sidebar-workspace-context-menu.png'},
 {'surface':'Context-menu Escape dismissal','result':'fail','defect':'HSLG-010','evidence':'candidate view.rs:1086-1094,2473-2650,3317-3339 plus shell main.rs:9564-9573,10665-10688; oracle ui-primitives Menu.tsx:104-112,405-418,507-517; screenshots/07-sidebar-workspace-context-menu.png'},
]
matrix={'candidate_commit':C,'oracle_head':ORACLE,'generated_at':utc(),'passed_surfaces':sum(r['result']=='pass' for r in rows),'failed_surfaces':sum(r['result']=='fail' for r in rows),'rows':rows}
write('logs/pass-fail-matrix.json',matrix)
# Screenshot hash inventory.
shotinv={p.name:sha(pathlib.Path('screenshots')/p.name) for p in sorted((ART/'screenshots').glob('*.png'))}
write('logs/screenshot-inventory.json',{'generated_at':utc(),'screenshots':shotinv})
result={
 'lane':'hero-session-list-visual','status':'fail','candidate_commit':C,'central_commit':C,'oracle_head':ORACLE,'binary_built_at':BUILT,
 'defect_count':len(defects),'fixed_count':0,'new_relevant_regression_count':0,
 'summary':'10 residual visual/behavioral defects; 8 scoped surfaces pass; no relevant fixed defects or new relevant regressions found at exact candidate 4265dcae. Relevant ui-workspace/ui-conversation/ui-agent-preset/dsh-gpui blobs are byte-identical to fleet56 central 71192adb; runtime captures independently reconfirm the visible failures.',
 'artifact_dir':str(ART),'evidence_md':'evidence.md','generated_at':utc(),'updated_at':utc(),
 'runtime':{k:runtime.get(k) for k in ['launch_timestamp','finished_utc','seed_status','workspaceId','sessionIds','steps','temp_removed']},
 'screenshot_inventory':shotinv,
}
write('result.json',result)
print(json.dumps({'defect_count':len(defects),'passes':matrix['passed_surfaces'],'failures':matrix['failed_surfaces'],'result':'fail'},indent=2))
