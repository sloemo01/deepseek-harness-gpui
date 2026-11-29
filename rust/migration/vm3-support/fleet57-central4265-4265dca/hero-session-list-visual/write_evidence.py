#!/usr/bin/env python3
import datetime,json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/hero-session-list-visual')
C='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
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
manifest=json.loads(pathlib.Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json').read_text())
# Collect lock/screen times from runtime action log.
actions=[]
try:
 for line in (ART/'logs/runtime-actions.jsonl').read_text().splitlines():
  if line.strip(): actions.append(json.loads(line))
except FileNotFoundError: pass
lock_acq=next((a for a in actions if a.get('action')=='runtime_lock_acquired'),{})
lock_rel=next((a for a in actions if a.get('action')=='runtime_lock_released'),{})
shots=[]
for s in runtime.get('screenshots',[]):
 if isinstance(s,dict): shots.append(s)
shot_times=[s.get('taken_at') for s in shots if s.get('taken_at')]
lines=[]
lines += [
 '# fleet57 hero/session-list visual validation — central 4265dcae',
 f'Lane: `hero-session-list-visual`  ',
 f'Candidate: `{C}` (`gpui-rust-rewrite` direct central snapshot)  ',
 f'Oracle TypeScript/React checkout: `{ORACLE}` (clean at validation time)  ',
 f'Artifact directory: `{ART}`',
 '',
 '## Verdict',
 '',
 '**Fail — 10 residual visual/behavioral defects, zero fixed relevant defects, zero newly introduced relevant regressions found.**',
 '',
 'This is not a blind copy of fleet56. Every source pattern was re-probed with `git show 4265dcaee0524760e053106a80a1dab890e3831f:...`, the exact candidate binaries were hash-verified, and runtime capture/serialization status is reported below. Mechanically, all lane-owned visual implementation blobs are byte-identical to fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`: `dsh-gpui/main.rs` `bd5a11265314dd28a65e25232b4d83d58767f31b`, workspace view `cd08d0ce1d0138d73a76ee8ac199e155eeeb4aad`, hero/seat/metrics/locale files unchanged (`logs/relevant-source-blob-evolution.json`), and all 12 scoped icon asset blobs unchanged (`logs/icon-blob-evolution.json`). All boolean defect probes are unchanged (`logs/defect-pattern-evolution.json`).',
 '',
 '## Post-fleet56 delta triage',
 '',
 'The fleet56-to-candidate range contains the nine commits listed in `logs/commit-range.log` and 27 changed files in `logs/full-diff-names-fleet56-to-candidate.log`. Those changes are Web transcript/layout, browser timezone/context, Bash schema, subagent descriptions, file-address parsing, remote-connection/pairing, sandbox approval forwarding, and a session-title projection test expectation. None touches `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs`, `ui-conversation` hero files, `ui-agent-preset` seat files, `ui-core/layout/metrics.rs`, or the scoped SVG assets; the relevant diff is empty (`logs/relevant-diffstat.log`, `logs/post-fleet56-scope-analysis.log`). The final `Expect the shipped session title projection` commit is inside `#[cfg(test)] mod tests` at `rust/crates/api/session-controller/src/units/u002/projection_publication.rs:439-495`, so it is not a runtime visual behavior change. Therefore the fleet56 defects remain residual rather than fixed or changed by the post-fleet56 work.',
 '',
 '## Runtime freshness, serialization, and cleanup',
 '',
 'Binary evidence is in `logs/binary-verification.log` and `logs/runtime-preflight.json`.',
 '',
 '- Manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`',
 f'- Manifest candidate: exact match `{manifest.get("candidate_commit")}`',
 f'- Manifest build time: `{manifest.get("built_at")}`',
 f'- `dsh`: SHA-256 `{pre.get("binaries",{}).get("dsh",{}).get("sha256")}`, exact manifest match `{tf(pre.get("binaries",{}).get("dsh",{}).get("sha256_matches"))}`',
 f'- `dsh-gpui`: SHA-256 `{pre.get("binaries",{}).get("dsh-gpui",{}).get("sha256")}`, exact manifest match `{tf(pre.get("binaries",{}).get("dsh-gpui",{}).get("sha256_matches"))}`',
]
if lock_acq:
 lines.append(f'- Runtime lock `/tmp/dsh57-runtime-lock`: acquired at `{lock_acq.get("utc")}` by this lane; released at `{lock_rel.get("utc")}` (`logs/runtime-actions.jsonl`). The lock owner file includes lane and pid, and the current script also writes a separate pid file while held.')
else:
 lines.append('- Runtime lock `/tmp/dsh57-runtime-lock`: not acquired; see runtime blocker note in `logs/runtime-results.json`/runner logs.')
if runtime.get('launch_timestamp'):
 lines.append(f'- GUI launch: `{runtime.get("launch_timestamp")}`, binary `/Users/devin/dsh-fleet57-runtime/dsh-gpui`')
if shot_times:
 lines.append(f'- First screenshot: `{shot_times[0]}`; last screenshot: `{shot_times[-1]}`')
if runtime:
 lines.append(f'- Interactions completed: `{tf(runtime.get("steps",{}).get("completed_interactions"))}`; exit after Cmd+Q: `{runtime.get("steps",{}).get("exit_after_quit")}`; temp removed: `{tf(runtime.get("temp_removed"))}`')
 if runtime.get('workspaceId'):
  lines.append(f'- Seeded workspace `{runtime.get("workspaceId")}`, sessions `{runtime.get("sessionIds")}` (nonblank title `Geometry validation row`).')
lines.append('- A first runtime pass at 14:04 used the fleet56 post-selection coordinate before the hover-card dwell was cleared; the hover card intercepted selection and the blank row did not shift, so its context click missed the intended nonblank row. Those raw captures/results are preserved as `screenshots/first-miss-*` and `logs/runtime-results-first-hovercard-coordinate-miss.json` and are not used as proof. The final numbered captures are from the corrected 14:08 run, which clears the hover card before selection.')
lines += [
 '',
 '## Exact commands / probes',
 '',
 'The command record is `commands.log`. Important exact probes:',
 '',
 '- `python3 static_validate.py` — exact candidate/oracle source excerpts, static checks, exact icon comparison, gpui hidden/radian semantics',
 '- `python3 runtime_validate.py` — manifest hash verification, mkdir runtime lock, seeded host RPCs, GUI launch, pointer/keyboard interactions, screenshots, process/tree cleanup',
 '- `git diff --stat 71192adb8480ad4c6102f808a241edc620829e61 4265dcaee0524760e053106a80a1dab890e3831f -- <lane-relevant paths>` — lane surface evolution (empty)',
 '- `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` throughout `static_validate.py`; no mutable parent-branch candidate source was used',
 '- `ffmpeg ... scale=iw*2:ih*2:flags=neighbor` — local zooms of already captured screenshots only',
 '',
 '## Oracle visual references',
 '',
 '- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.',
 '- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.',
 '- `logs/oracle-reference-provenance.json` records that these are oracle-only references at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, never candidate proof.',
 '',
 '## Fresh runtime observations',
 '',
]
obs=visual.get('visual_observations',{})
if obs:
 for key in ['01z-hero-center.png','02-sidebar-hover-workspace-row.png','03-sidebar-hover-pinned-row.png','05-sidebar-resting-after-selection.png','06-sidebar-session-context-menu.png','07-sidebar-workspace-context-menu.png']:
  if key in obs: lines.append(f'- `screenshots/{key}` — {obs[key]}')
 comp=visual.get('fleet56_byte_comparison',{})
 if comp.get('01z-hero-center.png',{}).get('byte_identical_to_fleet56'):
  lines.append('- The fresh hero crop is byte-identical to fleet56, but it was recaptured from the 4265dcae binary; this is supporting consistency evidence, not reused proof.')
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
  f"- Severity/status/classification: **{d['severity']} / {d.get('status_at_4265dcae','residual')} / {d['classification_vs_fleet45']}**",
  '- Candidate refs: '+', '.join(f'`{x}`' for x in d['candidate_refs']),
  '- Oracle refs: '+', '.join(f'`{x}`' for x in d['oracle_refs']),
  '- Reproduction/evidence: '+d['reproduction'],
  '',
 ]
lines += [
 '## Fixed or newly introduced relevant changes',
 '',
 '- Fixed relevant fleet45/fleet53/fleet54/fleet55/fleet56 defects in this lane: **none**.',
 '- New relevant regressions at 4265dcae: **none found**.',
 '- Changed but not counted: post-fleet56 rooted file-address parsing, remote pairing/status, Web context/error/time-zone/injected-context behavior, Bash schema, subagent descriptions, sandbox approval forwarding, and session-title projection test expectation are outside or non-runtime for this hero/session-list visual lane; they did not alter lane-owned visual implementation blobs.',
 '',
 '## Artifact map',
 '',
 '- `result.json` — machine-readable lane result.',
 '- `logs/defects.json` — defect inventory with reproductions and exact refs.',
 '- `logs/pass-fail-matrix.json` — 18-surface matrix.',
 '- `logs/static-mechanical-checks.json`, `logs/icon-comparison.json`, `logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`, `logs/relevant-source-blob-evolution.json`, `logs/icon-blob-evolution.json` — exact static evidence.',
 '- `logs/runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/runtime-visual-analysis.json`, `logs/binary-verification.log` — fresh runtime evidence.',
 '- `screenshots/` — candidate captures, zooms, and oracle-only references.',
 '- `sources/` — small exact source excerpts with line numbers.',
 '',
 f'Generated at `{utc()}`.',
]
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print('wrote evidence.md lines',len(lines))
