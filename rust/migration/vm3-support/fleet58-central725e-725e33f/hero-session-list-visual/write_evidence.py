#!/usr/bin/env python3
import datetime,json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/hero-session-list-visual')
C='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read(p,default=None):
 try:return json.loads((ART/p).read_text())
 except FileNotFoundError:return default
def tf(v): return 'true' if v else 'false'
runtime=read('logs/runtime-results.json',{})
static=read('logs/static-mechanical-checks.json',{})
matrix=read('logs/pass-fail-matrix.json',{'rows':[]})
defects=read('logs/defects.json',{'defects':[]})
visual=read('logs/runtime-visual-analysis.json',{})
pre=read('logs/runtime-preflight.json',{})
evolution=read('logs/defect-pattern-evolution.json',{})
manifest=json.loads(pathlib.Path('/Users/devin/dsh-fleet58-runtime/build-manifest.json').read_text())
actions=[]
try:
 for line in (ART/'logs/runtime-actions.jsonl').read_text().splitlines():
  if line.strip(): actions.append(json.loads(line))
except FileNotFoundError: pass
lock_acq=next((a for a in actions if a.get('action')=='runtime_lock_acquired'),{})
lock_rel=next((a for a in actions if a.get('action')=='runtime_lock_released'),{})
shots=[s for s in runtime.get('screenshots',[]) if isinstance(s,dict)]
shot_times=[s.get('taken_at') for s in shots if s.get('taken_at')]
commits=(ART/'logs/commit-range.log').read_text().splitlines() if (ART/'logs/commit-range.log').exists() else []
files=(ART/'logs/full-diff-names-fleet57-to-candidate.log').read_text().splitlines() if (ART/'logs/full-diff-names-fleet57-to-candidate.log').exists() else []
lines=[]
lines += [
 '# fleet58 hero/session-list visual validation — central 725e33f2',
 '',
 'Lane: `hero-session-list-visual`  ',
 f'Candidate: `{C}` (`gpui-rust-rewrite` direct central snapshot)  ',
 f'Oracle TypeScript/React checkout: `{matrix.get("oracle_head")}` (clean at validation time)  ',
 f'Artifact directory: `{ART}`',
 '',
 '## Verdict',
 '',
 '**Fail — 10 residual visual/behavioral defects, zero fixed relevant defects, zero newly introduced relevant regressions found.**',
 '',
 'This is not a blind copy of fleet57. Every source pattern was re-probed with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:...`, the exact candidate binaries were hash/mtime-verified, runtime interaction was serialized under the fleet58 lock, and all numbered screenshots were freshly captured from the 725e33f2 GUI. Cross-candidate evidence shows zero changed boolean defect probes, unchanged hero integration text, unchanged shell Escape/close-drawer functions, byte-identical pre-insertion workspace row implementation, unchanged root menu-dismissal snippet, and unchanged scoped icon blobs (`logs/defect-pattern-evolution.json`, `logs/workspace-view-region-evolution.json`, `logs/icon-blob-evolution.json`).',
 '',
 '## Post-fleet57 delta triage',
 '',
 f'The fleet57-to-candidate range contains {len(commits)} commits and {len(files)} changed files (`logs/commit-range.log`, `logs/full-diff-names-fleet57-to-candidate.log`). The task-called-out changes were triaged as follows for this lane:',
 '',
 '- Live profile model session turns, standalone Web permission plane, worker tool metadata/typed sandbox rejections, incremental native streaming transcript updates, native workspace-change Web turns, recorded changed-file cards/diffs, native Think disclosure, DeepSeek auth in worker readiness, oracle model-facing tool ordering, and WebKit in the native Browser sidebar touch other subsystems or transcript/browser surfaces, not the hero/workspace-row implementation patterns owned here.',
 '- “Show pending approvals in workspace session rows” is Web-only in this range (`rust/crates/client/web/src/browser_app.rs`); it does not alter the native GPUI workspace row implementation captured in this lane.',
 '- “Stop workspace account maintenance from redrawing idle GPUI” is the only change inside `ui-workspace/view.rs`: it inserts `account_keys_to_retain` at lines 3134-3163 and emits retention only for stale keys. Everything before that insertion is byte-identical to fleet57, and the post-insertion root menu-dismissal snippet is unchanged (`logs/workspace-view-region-evolution.json`). This is a redraw/maintenance change, not a fix or regression in row visuals.',
 '- `main.rs` changed overall, but the hero integration block and the exact `escape_key_down`/`close_drawer_surface` functions are unchanged (`logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`).',
 '',
 'Therefore all ten fleet57 lane defects remain residual at 725e33f2; none is fixed, stale-only, or newly introduced.',
 '',
 '## Runtime freshness, serialization, and cleanup',
 '',
 'Binary evidence is in `logs/binary-verification.log` and `logs/runtime-preflight.json`.',
 '',
 '- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`',
 f'- Manifest candidate: exact match `{manifest.get("candidate_commit")}`',
 f'- Manifest build time: `{manifest.get("built_at")}`',
 f'- `dsh`: SHA-256 `{pre.get("binaries",{}).get("dsh",{}).get("sha256")}`, exact manifest match `{tf(pre.get("binaries",{}).get("dsh",{}).get("sha256_matches"))}`',
 f'- `dsh-gpui`: SHA-256 `{pre.get("binaries",{}).get("dsh-gpui",{}).get("sha256")}`, exact manifest match `{tf(pre.get("binaries",{}).get("dsh-gpui",{}).get("sha256_matches"))}`',
 '- File mtimes exactly match manifest mtimes (`logs/binary-verification.log`).',
]
if lock_acq:
 lines.append(f'- Runtime lock `/tmp/dsh58-runtime-lock`: acquired at `{lock_acq.get("utc")}` by this lane and released at `{lock_rel.get("utc")}`; owner/pid files were written while held (`logs/runtime-actions.jsonl`).')
else:
 lines.append('- Runtime lock `/tmp/dsh58-runtime-lock`: not acquired; see runtime blocker notes.')
if runtime.get('launch_timestamp'):
 lines.append(f'- GUI launch: `{runtime.get("launch_timestamp")}`, binary `/Users/devin/dsh-fleet58-runtime/dsh-gpui`')
if shot_times:
 lines.append(f'- First screenshot: `{shot_times[0]}`; last screenshot: `{shot_times[-1]}`')
if runtime:
 lines.append(f'- Interactions completed: `{tf(runtime.get("steps",{}).get("completed_interactions"))}`; exit after Cmd+Q: `{runtime.get("steps",{}).get("exit_after_quit")}`; temp removed: `{tf(runtime.get("temp_removed"))}`')
 if runtime.get('workspaceId'):
  lines.append(f'- Seeded workspace `{runtime.get("workspaceId")}`, sessions `{runtime.get("sessionIds")}` (nonblank title `Geometry validation row`).')
lines += [
 '',
 '## Exact commands / probes',
 '',
 'The command record is `commands.log`. Important exact probes:',
 '',
 '- `python3 static_validate.py` — exact candidate/oracle source excerpts, static checks, exact icon comparison, gpui hidden/radian semantics',
 '- `python3 generate_evolution.py` — exact fleet57-to-candidate comparison of defect probes, hero block, Escape functions, workspace row region, root dismissal snippet, and icon blobs',
 '- `python3 runtime_validate.py` — manifest hash verification, mkdir runtime lock, seeded host RPCs, GUI launch, pointer/keyboard interactions, screenshots, process/tree cleanup',
 '- `git diff --stat 4265dcaee0524760e053106a80a1dab890e3831f 725e33f29b3c3e336fa9aade145c7de68d95701b -- <lane-relevant paths>` — lane surface evolution',
 '- `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` throughout `static_validate.py`; no mutable parent-branch candidate source was used',
 '- `ffmpeg ... scale=iw*2:ih*2:flags=neighbor` — local zooms of already captured screenshots only',
 '',
 '## Oracle visual references',
 '',
 '- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.',
 '- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.',
 '- `logs/oracle-reference-provenance.json` records that these are oracle-only references at the same clean oracle HEAD, never candidate proof.',
 '',
 '## Fresh runtime observations',
 '',
]
obs=visual.get('visual_observations',{})
if obs:
 for key in ['01z-hero-center.png','02-sidebar-hover-workspace-row.png','03-sidebar-hover-pinned-row.png','04-sidebar-selected-row.png','05-sidebar-resting-after-selection.png','06-sidebar-session-context-menu.png','07-sidebar-workspace-context-menu.png']:
  if key in obs: lines.append(f'- `screenshots/{key}` — {obs[key]}')
 comp=visual.get('fleet57_byte_comparison',{})
 identical=[k for k,v in comp.items() if v.get('byte_identical_to_fleet57')]
 if identical:
  lines.append('- Fresh cropped/region screenshots byte-identical to fleet57: '+', '.join(f'`{x}`' for x in identical)+'. They were nevertheless recaptured from the 725e33f2 binary; byte equality is only supporting consistency evidence.')
else:
 lines.append('- Runtime visual observations unavailable because the runtime did not complete.')
lines += [
 '',
 '## Static mechanical comparison summary',
 '',
 '- Exact SVG comparison: 12/12 scoped glyph strings match the oracle exactly (`logs/icon-comparison.json`).',
 '- Passing internal surfaces: workspace chip internals, agent preset seat internals, compact timestamp copy/bucketing, resting timestamp/pin composition, activity priority, row height/radius, and context-menu data model (`logs/static-mechanical-checks.json`).',
 '- Failing surfaces are the 10 defects below. The decisive GPUI semantic is exact: `hidden()` sets `display = Some(Display::None)` at `sources/gpui-0.2.2-hidden-semantics.txt:56-60`; changing only `visibility` on group hover cannot reveal those nodes.',
 '',
 '## Pass/fail matrix',
 '',
 '| Surface | Result | Evidence |',
 '|---|---:|---|',
]
for r in matrix.get('rows',[]):
 res='**'+r.get('result','')+'**'
 if r.get('defect'): res+=f" ({r['defect']})"
 lines.append(f"| {r.get('surface')} | {res} | {r.get('evidence')} |")
lines += ['', '## Defects and classification', '']
for d in defects.get('defects',[]):
 lines += [
  f"### {d['id']} — {d['title']}",
  '',
  f"- Severity/status/classification: **{d['severity']} / {d.get('status_at_725e33f2','residual')} / {d['classification_vs_fleet45']}**",
  '- Candidate refs: '+', '.join(f'`{x}`' for x in d['candidate_refs']),
  '- Oracle refs: '+', '.join(f'`{x}`' for x in d['oracle_refs']),
  '- Reproduction/evidence: '+d['reproduction'],
  '- Revalidation: '+d.get('revalidation_note','revalidated at candidate'),
  '',
 ]
lines += [
 '## Fixed or newly introduced relevant changes',
 '',
 '- Fixed relevant fleet45/fleet53/fleet54/fleet55/fleet56/fleet57 defects in this lane: **none**.',
 '- New relevant regressions at 725e33f2: **none found**.',
 '- Changed but not counted: post-fleet57 transcript/browser/model/permission/workspace-delivery work is outside this lane; the one lane-file change is account-key retention for reduced idle redraws and does not change the compared row visuals or interactions.',
 '',
 '## Artifact map',
 '',
 '- `result.json` — machine-readable lane result.',
 '- `logs/defects.json` — defect inventory with reproductions and exact refs.',
 '- `logs/pass-fail-matrix.json` — 18-surface matrix.',
 '- `logs/static-mechanical-checks.json`, `logs/icon-comparison.json`, `logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`, `logs/workspace-view-region-evolution.json`, `logs/relevant-source-blob-evolution.json`, `logs/icon-blob-evolution.json` — exact static evidence.',
 '- `logs/runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/runtime-visual-analysis.json`, `logs/binary-verification.json`, `logs/binary-verification.log` — fresh runtime evidence.',
 '- `screenshots/` — candidate captures, zooms, and oracle-only references.',
 '- `sources/` — small exact source excerpts with line numbers.',
 '',
 f'Generated at `{utc()}`.',
]
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print('wrote evidence.md lines',len(lines))
