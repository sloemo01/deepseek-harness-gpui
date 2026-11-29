#!/usr/bin/env python3
import json, os, datetime, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/hero-session-list-visual')
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
BUILD='2026-11-29T09:24:01.185045+00:00'
NOW=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
static=json.loads((ART/'logs/static-checks.json').read_text())
pre=json.loads((ART/'logs/runtime-preflight.json').read_text())
runtime_results_path=ART/'logs/runtime-results.json'
runtime_results=json.loads(runtime_results_path.read_text()) if runtime_results_path.exists() else None
actions=(ART/'logs/runtime-actions.jsonl').read_text() if (ART/'logs/runtime-actions.jsonl').exists() else ''
lock_acquired='runtime_lock_acquired' in actions
lock_timeout='runtime_lock_timeout' in actions
controlled_status='not-started'
if runtime_results:
    controlled_status=runtime_results.get('status') or ('completed' if runtime_results.get('steps',{}).get('completed_interactions') else 'failed-before-completion')
elif lock_timeout:
    controlled_status='blocked-lock-timeout'
elif lock_acquired:
    controlled_status='in-progress-or-interrupted'
else:
    controlled_status='blocked-lock-contention'
matrix=[
 {'surface':'Workspace-chip internal composition and metrics (folder/label/chevron, 28px height, 4px gap, 8px padding, 8px radius)','result':'pass','evidence':'oracle EmptyHero.tsx:38-60 and HeroShell.module.css:152-200; candidate ui-conversation/u117c/hero.rs:24-80'},
 {'surface':'Base scoped SVG artwork for folder, pin, archive, ellipsis, triangle, agent preset, chevron','result':'pass','evidence':'logs/icon-comparison.json: ten regular-weight SVG strings exactly match oracle ICON_ARTWORK at strokeWidth 1'},
 {'surface':'Agent-preset seat resting chip geometry/icon/chevron','result':'static-pass','evidence':'oracle AgentPresetSeat.module.css:18-62; candidate u154a/style.rs:33-47 and views.rs:474-503'},
 {'surface':'Hero workspace row gap/margins/padding','result':'partial/fail','evidence':'candidate row has flex/2px/4px/20+16 padding at main.rs:19733-19741 but no min-width:0; placement defect HSLG-001 remains'},
 {'surface':'Agent-preset placement beside workspace picker','result':'fail','evidence':'HSLG-001; oracle ConversationContent.tsx:123-147 versus candidate main.rs:19732-19749'},
 {'surface':'Compact timestamp bucketing','result':'pass','evidence':'oracle relative-time.ts:25-36; candidate ui-workspace/u165c/view.rs:273-294'},
 {'surface':'Resting timestamp plus one passive pin','result':'pass','evidence':'oracle Rows.tsx:650-662 and Rows.module.css:219-236; candidate view.rs:1347-1381'},
 {'surface':'Session-row hover quick-action reveal and context trigger','result':'fail','evidence':'HSLG-002; candidate view.rs:1386-1435 uses unreachable display:none plus visibility-only hover and a 16px ellipsis'},
 {'surface':'Activity priority (pending/running before unread completion)','result':'pass','evidence':'oracle Rows.tsx:294-351; candidate view.rs:2980-2994'},
 {'surface':'Running/ongoing marker artwork and size','result':'fail','evidence':'HSLG-003; candidate view.rs:3005-3029 is 10px loading-outline instead of 14px StateDot track-plus-arc'},
 {'surface':'Workspace folder-to-triangle hover replacement','result':'fail, worsened since fleet45','evidence':'HSLG-004; candidate view.rs:1989-2013 hides folder but triangle itself remains display:none and is 16px'},
 {'surface':'Workspace-row hover actions/context trigger','result':'fail, post-fleet45 regression remains','evidence':'HSLG-007; candidate view.rs:2038-2083'},
 {'surface':'Session row height/radius','result':'pass','evidence':'candidate ROW_HEIGHT=32 at view.rs:245 and radius::MD=12 at metrics.rs:7, matching oracle'},
 {'surface':'Transparent paint inset/content x-position','result':'fail','evidence':'HSLG-005; candidate uses 2px focus-ring compensation, never uses PAINT_INSET=3 in view.rs'},
 {'surface':'Flat-list first-row spacing','result':'fail','evidence':'HSLG-006; unconditional mt(ROW_GAP) at view.rs:1306 and flat loop view.rs:2755-2764'},
]
defects=[
 {'id':'HSLG-001','severity':'critical','classification':'residual-unchanged','surface':'hero row/preset seat','summary':'Agent preset seat remains outside the horizontal hero workspace row; the row also lacks min-width:0.','candidate_refs':['rust/apps/dsh-gpui/src/main.rs:19732-19749','rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194','rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127'],'oracle_refs':['packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147','packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700','packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-2'],'reproduction':'Open a blank hero with presets available. Oracle renders Default workspace and Standard mode as adjacent children of one .heroWorkspaceRow; candidate closes the row after the workspace picker and appends agent_preset_seat as the next vertical-stack child before the composer.','verification':'The exact row-to-composer chain is byte-identical to fleet50 even though main.rs changed elsewhere (logs/static-checks.json hero.row_to_composer_chain_exactly_equal_to_fleet50=true).'},
 {'id':'HSLG-002','severity':'critical','classification':'residual-unchanged','surface':'session row hover actions/context trigger','summary':'Session row quick actions are initialized display:none and hover only writes visibility, so they cannot reveal; More remains 16px rather than row-effective 14px.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1347-1435','rust/crates/client/ui-workspace/src/units/u165c/view.rs:1588-1600'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678','packages/client/ui-workspace/src/client/rows/Rows.module.css:253-324','packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458'],'reproduction':'Hover a nonblank session row. Oracle replaces timestamp/pin with More/archive/pin controls; candidate hides resting content but cannot reveal the replacement strip. Right-click menu construction exists but does not repair hover quick actions.','verification':'ui-workspace view.rs blob is unchanged since fleet50; gpui 0.2.2 .hidden() sets Display::None (sources/gpui-0.2.2-hidden-semantics.txt).'},
 {'id':'HSLG-003','severity':'major','classification':'residual-unchanged','surface':'activity/status glyph','summary':'Running/ongoing marker is a 10px generic loading-outline spinner instead of the oracle 14px StateDot track-plus-arc artwork; precedence itself passes.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:2980-3041'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:294-351','packages/client/ui-primitives/src/StateDot.tsx:36-77','packages/client/ui-primitives/src/StateDot.module.css:34-83'],'reproduction':'Put a session in running state and compare the leading marker. Candidate rotates a 10px loading-outline glyph; oracle uses a 14px quiet ring with track and breathing arc over 1.5s.','verification':'Exact candidate activity precedence lines remain pending 2981, running 2983, completed 2985; rendering mismatch is lines 3015-3016.'},
 {'id':'HSLG-004','severity':'major','classification':'residual-worsened-since-fleet45','surface':'workspace expand/collapse glyph','summary':'Workspace triangle remains 16px and now cannot appear at all on hover because the triangle is display:none with only visibility restored.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1989-2013'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233','packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162','packages/client/ui-primitives/src/icons/artwork.ts:42'],'reproduction':'Hover a workspace/project row in grouped mode. Oracle hides folder and reveals a 14px triangle; candidate hides folder but leaves the triangle display:none, so the leading slot goes blank. If display were repaired it would still be oversized at 16px.','verification':'logs/ui-workspace-view-fleet45-to-candidate.diff shows removal of durable hovered_workspace_row behavior and replacement with the unreachable group-hover visibility refinement.'},
 {'id':'HSLG-005','severity':'major','classification':'residual-unchanged','surface':'session row selection paint geometry','summary':'Transparent paint-inset geometry remains wrong: candidate compensates by the 2px focus ring rather than oracle 3px transparent inline border plus padding-box paint.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1312','rust/crates/client/ui-workspace/src/units/u165c/view.rs:3122-3126','rust/crates/client/ui-core/src/layout/metrics.rs:61-69'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16','packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-18'],'reproduction':'Select a session row and compare fill edge and leading status/title x-position with oracle. Radius/height are correct, but paint begins too far outward and content too far left.','verification':'static checks: PAINT_INSET=3.0 exists in metrics but paint_inset_used_in_view=false; left padding subtracts view_ring_inset() (2.0).'},
 {'id':'HSLG-006','severity':'minor','classification':'residual-unchanged','surface':'flat list first-row spacing','summary':'First flat-list session row still receives an unconditional 2px top margin instead of sibling-only spacing.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:1306','rust/crates/client/ui-workspace/src/units/u165c/view.rs:2741-2765'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400'],'reproduction':'Switch ordering to Flat with at least one session. Oracle first row starts flush because margin is only on sibling rows; candidate first row starts 2px lower.','verification':'flat_loop_has_index_or_first_suppression=false in logs/static-checks.json.'},
 {'id':'HSLG-007','severity':'critical','classification':'residual-new-since-fleet45','surface':'workspace row hover actions/context trigger','summary':'Workspace/project hover actions still cannot render: the action strip is display:none with only visibility changed on hover; the workspace More glyph is 16px rather than row-effective 14px.','candidate_refs':['rust/crates/client/ui-workspace/src/units/u165c/view.rs:2035-2083'],'oracle_refs':['packages/client/ui-workspace/src/client/rows/Rows.tsx:237-258','packages/client/ui-workspace/src/client/rows/Rows.module.css:253-275','packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458'],'reproduction':'Hover a workspace/project row. Oracle shows More then New Session quick actions; candidate cannot reveal them. Right-click menu construction at view.rs:1958-1968 does not restore hover quick actions.','verification':'This regression was introduced after fleet45 and remains byte-identical to fleet50 in ui-workspace view.rs.'},
]
runtime={
 'controlled_status':controlled_status,
 'manifest_candidate_matches':pre['manifest_candidate_matches'],
 'preflight':pre['binaries'],
 'binary_built_at':BUILD,
 'manual_exact_binary_smoke':{
   'launched_at_observed':'2026-11-29T09:24:50Z or earlier (process start observed in the 01:24 local minute; log mtime 2026-11-29T01:24:50-0800)',
   'screenshot_taken_at':'2026-11-29T09:25:35Z (mtime 2026-11-29T01:25:35-0800)',
   'note':'This smoke used the exact verified dsh-gpui binary but default user state and a preview notice; it is not counted as controlled visual proof.'
 },
 'lock':{
   'path':'/tmp/dsh51-runtime-lock',
   'acquired':lock_acquired,
   'timeout':lock_timeout,
   'observed_contention_excerpt':'; '.join(actions.strip().splitlines()[-3:]) if actions.strip() else ''
 }
}
if runtime_results:
    runtime['runtime_results']=runtime_results
result={
 'lane':'hero-session-list-visual',
 'status':'fail',
 'central_commit':C,
 'oracle_head':ORACLE,
 'validated_at':NOW,
 'artifact_dir':str(ART),
 'binary_built_at':BUILD,
 'binary':{'built_at':BUILD,'preverified_sha256_size_mtime':True,'controlled_launch_status':controlled_status},
 'runtime':runtime,
 'static_method':'exact candidate source read with git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>; oracle read-only tree at listed head; no mutable-parent Rust source used',
 'fleet45_comparison':{
   'ui_workspace_candidate_blob':static['blobs']['rust/crates/client/ui-workspace/src/units/u165c/view.rs']['candidate'],
   'ui_workspace_unchanged_since_fleet50':static['blobs']['rust/crates/client/ui-workspace/src/units/u165c/view.rs']['unchanged_since_fleet50'],
   'hero_row_to_composer_chain_exactly_equal_to_fleet50':static['hero']['row_to_composer_chain_exactly_equal_to_fleet50'],
   'summary':'All six fleet45 defect surfaces remain; HSLG-004 remains worsened, and the post-fleet45 HSLG-007 workspace-action regression remains. No relevant defect is fixed at 43a8b500.'
 },
 'pass_fail_matrix':matrix,
 'defect_count':len(defects),
 'defects':defects,
 'additional_non_counted_observation':'Preset-seat introduce cue remains mechanically incomplete: oracle AgentPresetSeat.module.css:64-83 animates opacity plus scale(0.5→1), while candidate u154a/views.rs:463-470 applies only opacity(t). Not counted because the oracle reference is a resting screenshot, but it is a visual-parity follow-up risk.',
}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True)+'\n')
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
# Evidence markdown.
def reflist(xs): return '\n'.join(f'  - `{x}`' for x in xs)
md=[]
md.append(f'''# hero-session-list-visual validation — central 43a8b50

Lane: `hero-session-list-visual`  
Candidate: `{C}`  
Oracle: TypeScript tree `{ORACLE}` (`/Users/devin/repos/deepseek-harness`)  
Verdict: **FAIL — {len(defects)} counted visual-parity defects**  
Generated: `{NOW}`

## Binary/runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names exact candidate `{C}` and `built_at` `{BUILD}`.
- Preflight (`logs/runtime-preflight.json`, started `{pre['started_utc']}`) verified `dsh` sha256 `{pre['binaries']['dsh']['sha256']}`, size `{pre['binaries']['dsh']['size']}`, mtime match; and `dsh-gpui` sha256 `{pre['binaries']['dsh-gpui']['sha256']}`, size `{pre['binaries']['dsh-gpui']['size']}`, mtime match.
- Exact-binary smoke: `dsh-gpui` was launched after hash verification; backend-ready output is in `logs/manual-initial-launch.log`. The process start was observed in the 01:24 local minute and the log mtime is `2026-11-29T01:24:50-0800`; `screenshots/manual-initial-preview-notice.png` was taken at `2026-11-29T01:25:35-0800` (`2026-11-29T09:25:35Z`). That smoke used default user state and is not counted as controlled proof.
- Controlled seeded runtime status: **{controlled_status}**. The validation driver preverified the manifest, then waited fairly for `/tmp/dsh51-runtime-lock`; it did not steal a foreign lock. Lock observations are in `logs/runtime-actions.jsonl`. If no controlled screenshots are present, hover/visual runtime claims in this report rest on exact-source mechanics plus the oracle reference, not stale runtime output.

## Oracle reference

`screenshots/oracle-reference-workspace-row.png` shows the oracle baseline: hero workspace chip and `Standard mode` preset seat adjacent in one row; workspace hover replacing the folder with a triangle; workspace context/new-session actions; compact resting session timestamp. Oracle head is unchanged at `{ORACLE}`.

## Mechanical pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
''')
for row in matrix:
    md.append(f"| {row['surface']} | **{row['result']}** | {row['evidence']} |\n")
md.append('\n## Defects at exact candidate\n')
for d in defects:
    md.append(f'''
### {d['id']} — {d['classification']}, {d['severity']}: {d['summary']}

Surface: {d['surface']}

Oracle refs:
{reflist(d['oracle_refs'])}

Candidate refs:
{reflist(d['candidate_refs'])}

Reproduction: {d['reproduction']}

Candidate verification: {d['verification']}
''')
md.append(f'''
## Additional non-counted observation

{result['additional_non_counted_observation']}

## Artifact index

- `result.json` — machine-readable verdict, classifications, runtime freshness, and matrix.
- `defects.json`, `pass-fail-matrix.json` — machine-readable defect and surface matrices.
- `logs/static-checks.json` — exact candidate pattern/line checks and blob comparisons.
- `logs/icon-comparison.json` — exact SVG comparison for ten relevant glyphs; all matched.
- `logs/runtime-preflight.json`, `logs/runtime-actions.jsonl`, `logs/runtime-results.json` when present — binary freshness, lock serialization, launch/screenshot evidence.
- `logs/ui-workspace-view-fleet45-to-candidate.diff`, `logs/main-fleet50-to-candidate.diff`, `logs/relevant-diffstat.log` — exact-change evidence.
- `sources/` — exact line-numbered candidate and oracle excerpts, including gpui `.hidden()` semantics.
- `screenshots/oracle-reference-workspace-row.png` — oracle visual reference.
- `screenshots/manual-initial-preview-notice.png` — exact-binary smoke capture, not controlled visual proof.
- `extract-static-evidence.py`, `static_validate.py`, `runtime_validate.py`, `macgui.py`, `seed-settings.json`, `finalize_report.py`, `commands.log` — reproduction materials.
''')
(ART/'evidence.md').write_text(''.join(md))
commands='''# Commands executed (validation lane hero-session-list-visual)
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/hero-session-list-visual
cat /Users/devin/dsh-fleet51-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
stat -f '%Sm %N' -t '%Y-%m-%dT%H:%M:%S%z' /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
mkdir /tmp/dsh51-runtime-lock  # initial smoke lock, owned by this lane, then removed after killing only this lane's process tree
/Users/devin/dsh-fleet51-runtime/dsh-gpui --help > /tmp/dsh51-gpui-help.txt 2>&1  # binary does not implement CLI help; it launched the GUI backend smoke
screencapture -x <artifact>/screenshots/manual-initial-preview-notice.png
kill <only this lane's smoke process ids>; rm -rf /tmp/dsh51-runtime-lock
git -C /Users/devin/repos/deepseek-harness-gpui show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>  # exact candidate source inspection; no branch switch
python3 extract-static-evidence.py
python3 static_validate.py
python3 runtime_validate.py  # preverified hashes then waited fairly for /tmp/dsh51-runtime-lock; no foreign lock stolen
git diff 94dca89161d346718661593dcac0d0b06be36273 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- rust/crates/client/ui-workspace/src/units/u165c/view.rs
git diff 2af33fae601a4cfcadca2582fa313f4737286564 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- rust/apps/dsh-gpui/src/main.rs
python3 finalize_report.py
'''
(ART/'commands.log').write_text(commands)
print(json.dumps({'result':str(ART/'result.json'),'controlled_status':controlled_status,'defect_count':len(defects)},indent=2))
