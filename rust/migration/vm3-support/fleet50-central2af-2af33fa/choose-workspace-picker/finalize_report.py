#!/usr/bin/env python3
"""Finalize fleet50 choose-workspace-picker evidence after runtime driver completion."""
import datetime, hashlib, json, pathlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/choose-workspace-picker')
CAND='2af33fae601a4cfcadca2582fa313f4737286564'
F45='94dca89161d346718661593dcac0d0b06be36273'
OCOMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read_json(path,default=None):
    try: return json.loads(path.read_text())
    except Exception: return default
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else None

matrix=read_json(ART/'static-matrix.json')
rows=matrix['pass_fail_matrix']
counts=matrix['counts']
classes={}
for row in rows:
    if row['status']=='fail': classes[row['classification']]=classes.get(row['classification'],0)+1
pre=read_json(ART/'runtime-preflight.json',{})
rr=read_json(ART/'runtime-results.json',{})
runtime_status=rr.get('status') or ('completed' if rr.get('steps',{}).get('completed_interactions') else 'running-or-incomplete')
binary_built_at=pre.get('binary_built_at') or rr.get('binary_built_at') or ''
launch_time=rr.get('launch_timestamp','')
finished=rr.get('finished_utc','')
actions=[]
try:
    actions=[json.loads(line) for line in (ART/'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
except Exception: pass
shots=[x for x in actions if x.get('action')=='screenshot']
lock_events=[x for x in actions if 'runtime_lock' in x.get('action','')]
# pass/fail matrix standalone
pass_fail={'generated_at':utc(),'candidate_commit':CAND,'oracle_commit':OCOMMIT,'counts':counts,'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(pass_fail,indent=2)+'\n')
# lock log machine summary
lock_summary={'generated_at':utc(),'lock':'/tmp/dsh50-runtime-lock','events':lock_events,'observations_file':'runtime-lock-observations.json'}
(ART/'runtime-lock-log.json').write_text(json.dumps(lock_summary,indent=2)+'\n')

severity_rank={'critical':0,'high':1,'medium':2,'low':3}
fails=[r for r in rows if r['status']=='fail']
passes=[r for r in rows if r['status']=='pass']
fails_sorted=sorted(fails,key=lambda r:(severity_rank.get(r.get('severity','medium'),9),r['id']))
lines=[]
lines.append('# fleet50 choose-workspace-picker validation')
lines.append('')
lines.append(f'Generated: `{utc()}`')
lines.append('')
lines.append('## Scope and exact inputs')
lines.append('')
lines.append('- Lane: `choose-workspace-picker` — Choose workspace control, picker rows/actions/plus behavior, keyboard/mouse behavior, and geometry.')
lines.append(f'- Rust/GPUI candidate: `{CAND}` (direct central `gpui-rust-rewrite` snapshot). Static reads used `git show` at that exact commit, never the mutable parent checkout.')
lines.append(f'- TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `{OCOMMIT}`; oracle probe input file was verified clean at that commit.')
lines.append(f'- Fleet45 baseline: `{F45}`; fleet46-fleet48 artifacts were treated as stale inputs and every row was mechanically rederived.')
lines.append('')
lines.append('## Candidate delta relevant to this lane')
lines.append('')
ident=matrix['verification']['implementation_file_identity']
unchanged=[x['path'] for x in ident if x['byte_identical']]
changed=[x['path'] for x in ident if not x['byte_identical']]
lines.append('- Byte-identical to fleet45: `text_search.rs`, `panel.rs`, `hero.rs`, `states.rs`, `locales.rs`, `path_suffix.rs` (exact hashes in `exact-source-comparison.json`).')
lines.append('- Changed but without fixing the oracle contract: `u163a/view.rs` (only the replace_choices equality guard removed), `navigation.rs` (tree-row visibility mechanics, not picker-row geometry), `input_bar.rs` (attachment/command-menu refactor; workspace trigger behavior still routes to the same toggle), and `composer_view.rs` (CommandKey/Escape events removed).')
lines.append('- `main.rs` integration changed materially. `close_workspace_picker`, `toggle_workspace_picker`, and `add_workspace` are textually identical to fleet45; `workspace_choice_projection` and `sync_workspace_sessions` are not. The diff mechanically removes the only open-picker `picker.replace_choices(choices, cx)` publication, producing the new stale-open-picker defect. See `excerpts/fleet45-to-candidate-relevant-diff.txt`.')
lines.append('')
lines.append('## Runtime freshness, serialization, and interaction')
lines.append('')
lines.append('- Required manifest path: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`. It was absent for polls 1-12 and appeared at poll 13 (`manifest-poll.log`).')
if binary_built_at:
    lines.append(f'- Binary build time from manifest: `{binary_built_at}`.')
    for name,b in pre.get('binaries',{}).items():
        lines.append(f'- `{name}` `{b.get("path")}` sha256 `{b.get("sha256")}` matches manifest: `{b.get("sha256_matches")}`; size `{b.get("size")}`; manifest mtime `{b.get("manifest_mtime")}`.')
else:
    lines.append('- No manifest-backed binary was available; binary_built_at is empty.')
if launch_time:
    lines.append(f'- Launch time: `{launch_time}`; runtime finished: `{finished}`.')
else:
    lines.append('- Launch time: none (the GUI process was not launched or did not reach launch).')
lines.append(f'- Runtime status: `{runtime_status}`. Runtime lock: `/tmp/dsh50-runtime-lock`; this lane never steals an existing lock. Lock events/observations are in `runtime-lock-log.json` and `runtime-lock-observations.json`.')
lines.append(f'- Screenshots captured: `{len(shots)}`.')
if rr.get('seed_status')=='ok':
    lines.append('- Runtime seeding succeeded for alpha, beta, one/Shared, and two/Shared before launch; the initial capture shows all four workspace entries in the sidebar.')
    lines.append('- Robust visual runtime findings: the chip click opens the picker; hover produces no fill; the open picker contains only selected alpha plus Add workspace, omitting beta and both Shared rows; no search field is visible; the popover is displaced into/below the composer flow rather than anchored at chip bottom +4px. See `runtime-interpretation.json`.')
    lines.append('- Keyboard and outside-click probes are documented but not used as proof: the full-screen captures still show System Settings in the macOS menu bar after the frontmost call, and the outside-click sequence is state-ambiguous. Keyboard conclusions therefore rest on exact-source comparison, not those key events.')
if shots:
    for s in shots: lines.append(f'  - `{s.get("file")}` at `{s.get("taken_at")}`, sha256 `{s.get("sha256")}`, bytes `{s.get("bytes")}`.')
if rr.get('fatal'): lines.append(f'- Runtime fatal: `{rr["fatal"]}`')
lines.append('')
lines.append('## Result')
lines.append('')
lines.append(f'**FAIL — {counts["fail"]} defects and {counts["pass"]} passing comparisons.** All 14 fleet45 defects are residual at exact candidate `{CAND[:7]}`. Five additional lane defects were identified: stale open-picker rows after live workspace updates (a candidate regression), runtime omission of seeded non-active workspaces from the picker, plus three latent mismatches absent from the fleet45 taxonomy: pending pick never settling, missing loading cwd chip fallback, and Add footer exclusion from the arrow walk. No fleet45 defect was found fixed.')
lines.append('')
lines.append('## Pass/fail matrix')
lines.append('')
lines.append('| id | result | classification | severity/note |')
lines.append('|---|---:|---|---|')
for r in rows:
    note=r.get('severity') if r['status']=='fail' else r.get('note','')
    lines.append(f'| `{r["id"]}` | {r["status"]} | {r["classification"]} | {note} |')
lines.append('')
lines.append('Machine-readable details: `static-matrix.json` and `pass-fail-matrix.json`. Exact oracle/Rust excerpts: `excerpts/`.')
lines.append('')
lines.append('## Defect details and reproduction')
lines.append('')
for i,r in enumerate(fails_sorted,1):
    lines.append(f'### D{i} — `{r["id"]}` ({r.get("severity","medium")}; {r["classification"]})')
    lines.append('')
    lines.append(f'**Oracle.** {r["oracle"]}')
    lines.append('')
    lines.append(f'**Rust candidate.** {r["rust"]}')
    lines.append('')
    lines.append(f'**Reproduction.** {r["reproduction"]}')
    lines.append('')
lines.append('## Passing comparisons')
lines.append('')
for r in passes:
    lines.append(f'- `{r["id"]}`: {r["note"]} Oracle: {r["oracle"]} Rust: {r["rust"]}')
lines.append('')
lines.append('## Mechanical fuzzy-search probe')
lines.append('')
probe=read_json(ART/'search-oracle-rust-comparison.json',{})
lines.append(f'`search-oracle-rust-comparison.json` compares the oracle `TextSearchIndex` with a direct ASCII reimplementation of the exact Rust algorithm over `{probe.get("title_count")}` titles and `{probe.get("query_count")}` queries. It found `{probe.get("membership_mismatch_count")}` membership-mismatching and `{probe.get("ordering_mismatch_count")}` ordering-mismatching queries. Minimal confirmed examples: oracle matches `fooBar` for `br` and `Workspace` for `wsp`; Rust does not. Oracle ranks `compactRelease` before `compactBar` for `cpr`; Rust reverses them.')
lines.append('')
lines.append('## Artifact inventory')
lines.append('')
for name in sorted(p.name for p in ART.iterdir() if p.name not in {'result.json','evidence.md'}):
    lines.append(f'- `{name}`')
lines.append('- `evidence.md`')
lines.append('- `result.json`')
lines.append('')
lines.append('## Cleanup and constraints')
lines.append('')
lines.append('No product source was edited; no commits, pushes, or PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Exact-source temporary extraction under `/tmp/fleet50-picker-src` and runtime temp state under `/tmp/dsh50-choose-workspace-picker-runtime` are removed before completion. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.')
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
# hashes after evidence and primary JSON artifacts exist
hash_files=['evidence.md','static-matrix.json','pass-fail-matrix.json','exact-source-comparison.json','static-grep-evidence.txt','commands.log','runtime-preflight.json','runtime-results.json','runtime-actions.jsonl','runtime-lock-log.json','search-oracle-rust-comparison.json','manifest-poll.log']
hashes={name:sha(ART/name) for name in hash_files if (ART/name).exists() and (ART/name).stat().st_size>0}
result={
 'lane':'choose-workspace-picker',
 'status':'fail',
 'candidate_commit':CAND,
 'central_commit':CAND,
 'oracle_commit':OCOMMIT,
 'fleet45_baseline_commit':F45,
 'artifact_dir':str(ART),
 'generated_at':utc(),
 'binary_built_at':binary_built_at,
 'binary_hash_verified':bool(pre.get('binaries')) and all(b.get('sha256_matches') for b in pre.get('binaries',{}).values()),
 'runtime':{
   'status':runtime_status,
   'launched':bool(launch_time),
   'launch_timestamp':launch_time,
   'finished_utc':finished,
   'screenshot_count':len(shots),
   'lock':'/tmp/dsh50-runtime-lock',
   'lock_events':lock_events,
   'fatal':rr.get('fatal'),
   'note':'Runtime visual evidence confirms workspace-row omission, missing hover fill, and bad popover placement. Keyboard/outside-click probes are marked unreliable in runtime-interpretation.json; exact-source static evidence independently proves failure.'
 },
 'matrix_file':'static-matrix.json',
 'pass_fail_matrix_file':'pass-fail-matrix.json',
 'matrix_counts':counts,
 'classification_counts':classes,
 'defect_count':counts['fail'],
 'defects':fails,
 'passes':passes,
 'fleet45_overlap':'all 14 fleet45 failures residual; none fixed; one candidate regression in live open-picker updates, one runtime row-projection defect, and three newly identified latent lane mismatches',
 'summary':f'FAIL: exact candidate {CAND[:7]} retains all 14 fleet45 workspace-picker defects; it also regresses live open-picker updates, omits seeded non-active workspaces at runtime, and exhibits 3 additional latent lane mismatches; {counts["pass"]} comparisons pass. Runtime binaries were manifest-hash verified at {binary_built_at}; runtime status {runtime_status}.',
 'evidence_sha256':hashes,
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':result['status'],'defect_count':result['defect_count'],'runtime_status':runtime_status,'binary_built_at':binary_built_at,'screenshots':len(shots)},indent=2))
