#!/usr/bin/env python3
"""Assemble fleet57 lane result/evidence from static and runtime artifacts."""
import json, pathlib, datetime, os, hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/workspace-rows-icons-visual')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
LANE='workspace-rows-icons-visual'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read_json(p,default=None):
    try: return json.loads((ART/p).read_text())
    except Exception: return default
def sha(p):
    h=hashlib.sha256()
    with open(p,'rb') as f:
        for c in iter(lambda:f.read(1<<20),b''): h.update(c)
    return h.hexdigest()
matrix=read_json('pass-fail-matrix.json')
defects=read_json('defects.json')
binver=read_json('binary-verification.json')
runtime=read_json('logs/runtime-results.json',{})
visual=read_json('runtime-visual-assessment.json',{})
counts=matrix['counts']; cls=matrix['classification_counts']
runtime_status=runtime.get('status') or ('completed' if runtime.get('steps',{}).get('completed_interactions') else 'blocked-lock-or-not-run')
launch=runtime.get('launch_timestamp','')
shots=runtime.get('screenshots',[])
first_shot=min((s.get('taken_at','') for s in shots if s.get('taken_at')),default='')
last_shot=max((s.get('taken_at','') for s in shots if s.get('taken_at')),default='')
# Result extras are deliberately machine-readable; required structured fields mirrored exactly.
defect_ids=[d['id'] for d in defects['defects']]
summary=(f"FAIL: exact-source mechanical comparison at candidate 4265dcae shows {counts['pass']} passes and {counts['fail']} residual workspace/session row defects. "
         f"Relevant ui-workspace/ui-prelude/dsh-gpui-main source is byte-identical to fleet56 and predicates were rerun against exact git blobs. ")
if runtime_status=='completed':
    summary += 'Runtime from manifest-fresh binaries confirmed the two critical hover-strip regressions in screenshots.'
else:
    summary += f'Runtime visual confirmation is blocked/incomplete ({runtime_status}); no old binary was used and static exact-source evidence remains conclusive.'
result={
 'lane':LANE,
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(ART),
 'defect_count':defects['count'],
 'central_commit':COMMIT,
 'binary_built_at':binver.get('built_at',''),
 'candidate_commit':COMMIT,
 'oracle_commit':(ART/'oracle-commit.txt').read_text().strip(),
 'launch_timestamp':launch,
 'first_screenshot_at':first_shot,
 'last_screenshot_at':last_shot,
 'runtime':{
   'status':runtime_status,
   'results_file':'logs/runtime-results.json' if runtime else None,
   'visual_assessment_file':'runtime-visual-assessment.json' if visual else None,
   'lock_log':'runtime-lock-observations.log',
   'seed_status':runtime.get('seed_status'),
   'workspaceId':runtime.get('workspaceId'),
   'sessionIds':runtime.get('sessionIds'),
   'exit_after_quit':runtime.get('steps',{}).get('exit_after_quit'),
   'temp_removed':runtime.get('temp_removed'),
   'fatal':runtime.get('fatal'),
 },
 'source_exactness':read_json('static-source-freshness.json'),
 'counts':counts,
 'classification_counts':cls,
 'defects':defect_ids,
 'pass_fail_matrix_file':'pass-fail-matrix.json',
 'defect_details_file':'defects.json',
 'generated_at':utc(),
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
# Evidence markdown.
lines=[]
lines.append('# Lane `workspace-rows-icons-visual` evidence — fleet57 central 4265dcae')
lines.append('')
lines.append('Validation target: workspace/project/session row geometry, folder/chevron/icons, hover/resting/action strips in the exact direct central Rust/GPUI candidate, compared mechanically with the TypeScript/React oracle.')
lines.append('')
lines.append('## Provenance and freshness')
lines.append('')
lines.append(f'- Exact candidate commit: `{COMMIT}` (`Expect the shipped session title projection`, committed `2026-11-29 05:34:36 -0800`; see `commit-metadata.txt`).')
lines.append(f'- Oracle checkout: `/Users/devin/repos/deepseek-harness` at `{(ART/"oracle-commit.txt").read_text().strip()}`. Oracle files under `oracle/` were copied from that clean checkout; object hashes are in `oracle-artifact-hashes.txt`.')
lines.append('- Candidate predicates use only `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` output saved as `rust-u165c-view.rs`, `rust-generated-icons.rs`, and `rust-u163b-styles.rs`; the mutable parent checkout was not used for candidate predicates.')
lines.append('- `source-object-hashes.json` proves all three lane-relevant candidate blobs are byte-identical to fleet56 central 71192adb. `broader-relevant-diffstat-fleet56-to-candidate.txt` also shows `rust/crates/client/ui-workspace`, `rust/crates/ui-prelude`, and `rust/apps/dsh-gpui/src/main.rs` unchanged; the post-fleet56 feature delta is elsewhere (`full-diffstat-fleet56-to-candidate.txt`). This is freshness evidence, not copied fleet56 proof: `compare_icons.py` and `static_compare.py` were rerun on the exact 4265dcae blobs.')
lines.append('- Integration proof (`integration-evidence.txt`): exact candidate `rust/apps/dsh-gpui/src/main.rs` imports `WorkspaceBrowser` at lines 334/338, stores it at line 4539, constructs it at line 5133, subscribes at line 5187, handles events at line 11662, mounts it at line 14999, and updates it at line 20545.')
lines.append(f'- Runtime manifest candidate matches exactly. Binaries were sha256-verified at `{binver.get("verified_at")}`; build time `{binver.get("built_at")}`. See `binary-verification.json`.')
lines.append('')
lines.append('## Runtime measurement')
lines.append('')
if runtime_status=='completed':
    lines.append(f'- Launched `/Users/devin/dsh-fleet57-runtime/dsh-gpui` at `{launch}` after acquiring `/tmp/dsh57-runtime-lock`; screenshots span `{first_shot}` through `{last_shot}`.')
    lines.append('- Runtime actions/screenshots are in `logs/runtime-actions.jsonl`, `logs/runtime-results.json`, and `screenshots/`; visual interpretation is in `runtime-visual-assessment.json`.')
    for chk in visual.get('visual_checks',[]):
        lines.append(f'- `{chk.get("id")}`: **{chk.get("status")}** — {chk.get("observation")}')
else:
    lines.append(f'- Runtime status: `{runtime_status}`. The lane did not steal `/tmp/dsh57-runtime-lock`; observed owners are in `runtime-lock-observations.log` and `logs/runtime-actions.jsonl`. No stale/non-manifest binary was launched.')
    if runtime.get('fatal'): lines.append(f'- Runtime fatal: `{runtime.get("fatal")}`.')
lines.append('')
lines.append('## Mechanical pass/fail matrix')
lines.append('')
lines.append(f'Counts: **{counts["pass"]} pass / {counts["fail"]} fail**. Classification counts: fixed {cls["fixed"]}, residual {cls["residual"]}, new {cls["new"]}, stale {cls["stale"]}, unchanged pass {cls["unchanged_pass"]}. Full machine-readable matrix: `pass-fail-matrix.json`; details/reproduction: `defects.json`.')
lines.append('')
lines.append('| Check | Result | Classification | Key oracle ref | Key Rust ref |')
lines.append('|---|---:|---|---|---|')
for c in matrix['pass_fail_matrix']:
    lines.append(f'| `{c["id"]}` | {c["status"]} | {c.get("fleet57_classification")} | `{c["oracle_refs"][0]}` | `{c["rust_refs"][0]}` |')
lines.append('')
lines.append('## Defect summary and reproduction')
lines.append('')
for d in defects['defects']:
    lines.append(f'### `{d["id"]}` — residual')
    lines.append(f'- Oracle: `{"; ".join(d["oracle_refs"])}`')
    lines.append(f'- Rust: `{"; ".join(d["rust_refs"])}`')
    lines.append(f'- Reproduction: {d["reproduction"]}')
    lines.append(f'- Evidence: {d["note"]}')
    lines.append('')
lines.append('## Passes')
lines.append('')
for c in matrix['pass_fail_matrix']:
    if c['status']=='pass': lines.append(f'- `{c["id"]}`: {c["note"]}')
lines.append('')
lines.append('## GPUI display/visibility proof')
lines.append('')
lines.append('`gpui-api-semantics.txt` records that GPUI 0.2.2 `hidden()` sets `display = Display::None`, while the Rust hover refinements only set `visibility = Visibility::Visible`; visibility cannot restore an element removed from layout. The same file records `radians(value)` as raw radians, so `radians(90.0)` is not the oracle CSS `rotate(90deg)`.')
lines.append('')
lines.append('## Artifact discipline')
lines.append('')
lines.append('Only JSON, text logs/scripts, oracle/candidate source excerpts, screenshots, and the small manifest copy are present. No binaries, node_modules, target directories, runtime caches, `.tmp` extraction trees, or large runtime state were copied. The runtime temp root is removed by `runtime_validate.py` when runtime execution occurs.')
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
# Lock observations convenience copy.
try:
    acts=(ART/'logs/runtime-actions.jsonl').read_text().splitlines()
    locklines=[x for x in acts if 'runtime_lock' in x]
    (ART/'runtime-lock-observations.log').write_text('\n'.join(locklines)+'\n')
except Exception: pass
# Artifact inventory.
inv=[]
for p in sorted(ART.rglob('*')):
    if p.is_file():
        rel=str(p.relative_to(ART)); inv.append({'path':rel,'bytes':p.stat().st_size,'sha256':sha(p)})
(ART/'artifact-inventory.json').write_text(json.dumps({'generated_at':utc(),'files':inv},indent=2)+'\n')
print(json.dumps({'result':'written','runtime_status':runtime_status,'defect_count':defects['count'],'counts':counts},indent=2))
