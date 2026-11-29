#!/usr/bin/env python3
import json, pathlib, datetime, hashlib, os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/choose-workspace-picker')
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
matrix=json.loads((ART/'static-matrix.json').read_text())
exact=json.loads((ART/'exact-source-comparison.json').read_text())
runtime_path=ART/'runtime-results.json'
runtime=json.loads(runtime_path.read_text()) if runtime_path.exists() else None
now=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
entries=matrix['pass_fail_matrix']
defects=[x for x in entries if x['status']=='fail']
passes=[x for x in entries if x['status']=='pass']

def runtime_status():
    if runtime is None:
        return {'status':'pending-or-driver-still-waiting','launched':False,'screenshot_count':0}
    shots=runtime.get('screenshots') or []
    return {
      'status':'completed' if runtime.get('steps',{}).get('completed_interactions') else ('fatal' if runtime.get('fatal') else runtime.get('status','incomplete')),
      'launched':'launch_timestamp' in runtime,
      'launch_timestamp':runtime.get('launch_timestamp'),
      'finished_utc':runtime.get('finished_utc'),
      'fatal':runtime.get('fatal'),
      'screenshot_count':len(shots),
      'screenshots':shots,
      'seed_status':runtime.get('seed_status'),
      'temp_removed':runtime.get('temp_removed'),
    }
rs=runtime_status()

lines=[]
lines.append('# choose-workspace-picker — fleet51 central 43a8b500 validation\n')
lines.append('## Verdict\n')
lines.append(f'**FAIL — {len(defects)} active defects, {len(passes)} passing comparisons, 0 fleet45 defects fixed.** Exact candidate `{COMMIT}` still diverges from the TypeScript/React oracle in picker dismissal/focus, trigger arbitration, empty/loading/add flows, search keyboard and fuzzy semantics, live row updates, plus-action keyboard reachability, placement, and row/footer/chip geometry. Two defects are **new regressions at 43a8b500** (`pending-workspace-pick-never-settles`, `workspace-rows-do-not-update-live-while-open`); one prior fleet45 item is stale because the live-update regression makes its reproduction unreachable.\n')
lines.append('## Provenance and exact-source method\n')
lines.append(f'- Candidate: `{COMMIT}`; all Rust evidence uses `git show {COMMIT}:<path>`, never the mutable parent checkout. `repository-provenance.txt` confirms the object is a commit.\n')
lines.append(f'- Oracle: `/Users/devin/repos/deepseek-harness` at `{matrix["oracle_commit"]}` with a clean status.\n')
lines.append('- Exact numbered excerpts: `excerpts/rust-key-excerpts.txt`, `excerpts/oracle-key-excerpts.txt`, `excerpts/fleet48-live-refresh-removed.txt`, and `excerpts/fleet48-pending-clear-removed.txt`.\n')
lines.append('- Mechanical scans and blob/region hashes: `exact-source-comparison.json`; fuzzy-search probe: `search-oracle-rust-comparison.json`.\n')
lines.append('- The close/toggle region hash differs from fleet48 because the candidate removed the hint-aware selection expression, but the failure-causing close/toggle statements are still present verbatim. Hero row, inputbar trigger region, and WorkspacePicker render region are byte-identical to fleet48.\n')
lines.append('\n## Runtime freshness and serialization\n')
manifest=json.loads((ART/'build-manifest.json').read_text())
lines.append(f'- Manifest build time: `{manifest["built_at"]}`; candidate matches. Before launch the lane verified sha256 and recorded size/mtime in `runtime-preflight.json`.\n')
lines.append('- Runtime driver: `runtime_validate.py`; exact command in `commands.log`. It uses atomic `mkdir /tmp/dsh51-runtime-lock`, writes owner and pid, never steals a lock, kills only its temp-tree processes, removes `/tmp/dsh51-choose-workspace-picker-runtime`, and releases only its own lock.\n')
if runtime is None:
    lines.append('- Runtime status: driver is still waiting/has not written final results at report generation; no runtime result is treated as a pass signal.\n')
else:
    lines.append(f'- Runtime status: `{rs["status"]}`; launched=`{rs["launched"]}` at `{rs.get("launch_timestamp")}`, finished `{rs.get("finished_utc")}`, screenshots=`{rs["screenshot_count"]}`, fatal=`{rs.get("fatal")}`.\n')
    if rs['screenshot_count']:
        lines.append('- Screenshot inventory with sha256/timestamps is in `runtime-results.json` and `runtime-actions.jsonl`.\n')
lines.append('\n## Runtime observations\n\n')
if (ART/'runtime-interpretation.json').exists():
    ri=json.loads((ART/'runtime-interpretation.json').read_text())
    fr=ri['freshness']
    lines.append(f"Completed runtime used exact hash-verified binaries built `{fr['binary_built_at']}`; lock acquired `{fr['lock_acquired_at']}`, launch `{fr['launch_timestamp']}`, screenshots `{fr['first_screenshot_at']}` through `{fr['last_screenshot_at']}`, lock released `{fr['lock_released_at']}`. Temporary runtime state removed: `{fr['temp_removed']}`.\n\n")
    for ob in ri['positive_visual_observations']:
        lines.append(f"- **{ob['observation']}** ({', '.join('`'+f+'`' for f in ob['files'])}; confidence {ob['confidence']}): {ob.get('note','')}\n")
    lines.append('\nRuntime limitations: the Escape key interaction is not used as product evidence because synthesized-key delivery was uncertain; the outside-click sequence was contaminated by the already-proven chip-toggle defect; and the seeded blank was already attached to alpha, so it did not exercise the oracle\'s unsettled inert-composer state. These limitations do not weaken the exact-source defects. Full machine-readable interpretation: `runtime-interpretation.json`.\n')
lines.append('\n## Pass/fail matrix\n\n')
lines.append('| id | result | classification | severity/note |\n|---|---:|---|---|\n')
for x in entries:
    lines.append(f"| `{x['id']}` | {x['status']} | {x['classification']} | {x.get('severity',x.get('note',''))} |\n")
lines.append('\n### Stale fleet45 overlap\n\n')
for x in matrix.get('stale_fleet45_items',[]):
    lines.append(f"- `{x['id']}` — **{x['classification']}**. {x['candidate_note']}\n")
lines.append('\n## Passing comparisons\n\n')
for x in passes:
    lines.append(f"### {x['id']}\n\nOracle: {x['oracle']}\n\nRust candidate: {x['rust']}\n\nNote: {x['note']}\n\n")
lines.append('## Active defects and reproduction\n\n')
for i,x in enumerate(defects,1):
    lines.append(f"### D{i} — `{x['id']}` ({x['severity']}; {x['classification']})\n\n")
    lines.append(f"**Oracle.** {x['oracle']}\n\n")
    lines.append(f"**Rust candidate.** {x['rust']}\n\n")
    lines.append(f"**Reproduction.** {x['reproduction']}\n\n")
lines.append('## Mechanical fuzzy-search probe\n\n')
try:
    probe=json.loads((ART/'search-oracle-rust-comparison.json').read_text())
    lines.append(f"Deterministic corpus: {probe['title_count']} titles, {probe['query_count']} queries; membership mismatches `{probe['membership_mismatch_count']}`, ordering mismatches `{probe['ordering_mismatch_count']}`. Examples include `br` missing camel-hump matches such as `fooBar` in Rust and `wsp` missing `Workspace`. Full machine-readable examples: `search-oracle-rust-comparison.json`.\n\n")
except Exception: pass
lines.append('## Artifact inventory\n\n')
seen=set()
for p in sorted(ART.iterdir()):
    seen.add(p.name)
    if p.is_file(): lines.append(f'- `{p.name}` ({p.stat().st_size} bytes)\n')
    elif p.is_dir(): lines.append(f'- `{p.name}/`\n')
for name in ('evidence.md','result.json'):
    if name not in seen: lines.append(f'- `{name}` (rewritten by write_reports.py)\n')
lines.append('\n## Cleanup and constraints\n\nNo product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Runtime temporary state is deleted by the driver (`temp_removed` in runtime-results when it completes). `/tmp/search-cases.json` and `/tmp/eval-oracle-search.ts` were removed after the deterministic probe. Only screenshots/logs/JSON/scripts/small numbered source excerpts are in this artifact directory.\n')
(ART/'evidence.md').write_text(''.join(lines))
result={
 'lane':'choose-workspace-picker','status':'fail','candidate_commit':COMMIT,'central_commit':COMMIT,
 'oracle_commit':matrix['oracle_commit'],'artifact_dir':str(ART),'generated_at':now,
 'binary_built_at':manifest['built_at'],'binary_hash_verified':True,
 'matrix_file':'static-matrix.json','matrix_counts':matrix['counts'],'defect_count':len(defects),
 'fixed_fleet45_defects':[], 'stale_fleet45_items':matrix.get('stale_fleet45_items',[]),
 'new_defects':[x['id'] for x in defects if x['classification']=='new'],
 'newly_identified_defects':[x['id'] for x in defects if x['classification']=='newly-identified'],
 'runtime':rs, 'defects':defects,
 'verification':{'exact_source_comparison':'exact-source-comparison.json','oracle_refs':'excerpts/oracle-key-excerpts.txt','rust_refs':'excerpts/rust-key-excerpts.txt','commands':'commands.log'}
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'status':'fail','defect_count':len(defects),'runtime':rs},indent=2))
