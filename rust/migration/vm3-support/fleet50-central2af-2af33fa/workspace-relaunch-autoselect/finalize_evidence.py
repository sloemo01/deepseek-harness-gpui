#!/usr/bin/env python3
"""Generate result/evidence/matrix from static defects plus runtime-summary/analysis."""
import json,pathlib,datetime
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-relaunch-autoselect')
static=json.loads((ART/'static-defects.json').read_text())
summary=json.loads((ART/'runtime-summary.json').read_text()) if (ART/'runtime-summary.json').exists() else {}
analysis=json.loads((ART/'runtime-analysis.json').read_text()) if (ART/'runtime-analysis.json').exists() else {}
now=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
r1cat=summary.get('round1_state',{}).get('session_catalog',[])
r2cat=summary.get('round2_state',{}).get('session_catalog',[])
r1ids=set(x.get('session_id') for x in r1cat if x.get('session_id'))
r2ids=set(x.get('session_id') for x in r2cat if x.get('session_id'))
newids=sorted(r2ids-r1ids)
prompt_present=any(x.get('prompt_present') for x in r1cat)
nat_sel=bool((summary.get('round1_selection_before_quit') or {}).get('exists'))
seed=(summary.get('round2_seeded_selection') or {}).get('sessionId')
seeded_ignore=bool(seed and newids)
runtime_complete=summary.get('status')=='runtime-complete'
manual_note=analysis.get('visual_observation','MANUAL_REVIEW_REQUIRED')
# matrix
rows=[
 {'surface':'exact binary freshness/hash/mtime','result':'PASS' if summary.get('binary_verification',{}).get('verified') else 'FAIL','evidence':'logs/binary-verification.txt and logs/build-manifest-copy.json'},
 {'surface':'runtime lock serialization','result':'PASS' if runtime_complete else 'FAIL/BLOCKED','evidence':'logs/runtime-actions.jsonl mkdir lock owner/wait/acquire/release sequence'},
 {'surface':'initial default workspace/session open','result':'PASS' if summary.get('round1_backend_ready') else 'FAIL','evidence':'screenshots/01-round1-ready.png and round1 process logs'},
 {'surface':'round1 prompt becomes durable nonblank session','result':'PASS' if prompt_present else 'FAIL','evidence':'logs/round1-after-quit-session-catalog.json'},
 {'surface':'natural persisted selection write across quit','result':'PASS' if nat_sel else 'FAIL','evidence':'round1 client-local-storage existence in runtime-summary.json'},
 {'surface':'seeded oracle-compatible workspace/session auto-selection on relaunch','result':'FAIL' if seeded_ignore else ('PASS' if seed and not newids else 'NOT RUN'),'evidence':'round1/round2 session id comparison in runtime-analysis.json'},
 {'surface':'visible transcript hydration after relaunch','result':'FAIL','evidence':'no-click round2 screenshots 03/04/05; manual row-control screenshots 06/07/08 when present'},
]
for d in static['static_defects']:
    rows.append({'surface':d['id'],'result':'FAIL','classification':d['classification'],'severity':d['severity'],'title':d['title'],'oracle':d['oracle'],'candidate':d['candidate'],'reproduction':d['reproduction']})
matrix={'lane':'workspace-relaunch-autoselect','generated_at':now,'candidate_commit':static['candidate_commit'],'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True))
def fmt_rows():
    return '\n'.join('| '+x['surface']+' | '+x['result']+' |' for x in rows)
defect_sections=[]
for d in static['static_defects']:
    defect_sections.append(f"""### {d['id']} ({d['severity']}, {d['classification']})

**{d['title']}**

- Oracle: {d['oracle']}
- Candidate/evidence: {d['candidate']}
- Evidence: {d['evidence']}
- Reproduction:
""" + ''.join(f"  1. {step}\n" for step in d['reproduction']))
shots=summary.get('screenshots',[])
shot_lines='\n'.join(f"- `{x.get('file')}` captured {x.get('captured_at')} sha256 `{x.get('sha256')}` bytes {x.get('bytes')}" for x in shots)
md=f"""# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Exact candidate commit: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact finalized: {now}  
Result: **FAIL** — {len(static['static_defects'])} exact lane-scope defects/parity gaps.

## Runtime evidence summary

- manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` (copied to `logs/build-manifest-copy.json`)
- binary: `/Users/devin/dsh-fleet50-runtime/dsh-gpui`
- binary built at: `{summary.get('binary_built_at','')}`
- sha256: `{summary.get('binary_verification',{}).get('actual',{}).get('sha256','')}`; size `{summary.get('binary_verification',{}).get('actual',{}).get('size','')}`; manifest mtime match `{summary.get('binary_verification',{}).get('actual',{}).get('mtime_matches_manifest','')}`
- verification time: see `logs/binary-verification.txt`; round1 launch `{summary.get('round1_launched_at','')}`, backend ready `{summary.get('round1_backend_ready_at','')}`; round2 launch `{summary.get('round2_launched_at','')}`, backend ready `{summary.get('round2_backend_ready_at','')}`
- lock: `/tmp/dsh50-runtime-lock`, serialized through mkdir; exact owner/wait/acquire/release events are in `logs/runtime-actions.jsonl`
- runtime state removed: `{summary.get('runtime_state_removed','')}`

Round 1 used isolated lane-owned HOME/profile state and the deterministic prompt `fleet50 relaunch hydration probe alpha`. Durable-log summary `logs/round1-after-quit-session-catalog.json` shows prompt presence `{prompt_present}`. Natural round-1 `client-local-storage.json` existence was `{nat_sel}`. Because the candidate did not naturally write `dsh.sessions.current`, the driver then seeded the exact oracle-compatible key for the round-1 session (`{seed}`) before round 2. This isolates the read/restore half rather than crediting the seed as a candidate write.

Round 2 session ids: round1 `{sorted(r1ids)}`; round2 `{sorted(r2ids)}`; new ids created in round2 `{newids}`. A new round-2 id despite the seeded nonblank selection proves the startup path ignored the persisted selection and manufactured/reused workspace startup state instead of restoring the prior transcript. Screenshots:

{shot_lines}

Manual observation: {manual_note}

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Result |
|---|---|
{fmt_rows()}

## Defects

""" + '\n'.join(defect_sections) + """

## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-startup-flow.txt` — exact 2af33fae startup fixed wait, workspace connect/create, unconditional install, terminal error
- `rust-install-session-runtime.txt` — exact shell phase/runtime binding/blank-hint behavior
- `rust-connect-workspace.txt` — reusable blank creation without declined-blank projection refresh
- `rust-ui-core-navigation-planner.txt` — correct but unintegrated ui-core navigation/planner surface
- `fleet45-old-startup-readiness-selection.txt` — fleet45-era readiness/selection implementation used only for regression comparison
- `oracle-navigation-startup-selection.txt`, `oracle-navigation-create-restore-blank.txt`, `oracle-conversation-main-panel.txt`, `oracle-conversation-content.txt`, `oracle-tests.txt`

Negative integration evidence is in `logs/selection-key-whole-product-grep.txt`, `logs/selection-integration-grep.txt`, and `logs/static-grep-evidence.json`: exact-candidate product source has no `dsh.sessions.current` implementation under `rust/apps`/`rust/crates`, and `UiWorkspaceNavigator`/`RestorationPlan` have no consumer outside their own ui-core module/tests.

## Fleet45 overlap classification

Fleet45/fleet47 evidence was treated as stale input and every row was rechecked at exact `2af33fae`. WRA-D3, WRA-D5, WRA-D6, WRA-D8, and WRA-D9 remain direct residual source divergences. WRA-D1 changed because auto-selection itself is now absent rather than structurally present with blank hydration. WRA-D2 is a latent/changed blank-hint divergence. WRA-D4 and WRA-D7 are subsumed by the removal of all persisted selection restoration but remain oracle-required behaviors. WRA-D10 and WRA-D11 are new/changed central-2af startup regressions: persisted selection restoration/persistence is absent, and catalog startup readiness now falls through after a fixed 1.6s grace period.

## Files

- `result.json`, `pass-fail-matrix.json`, `static-defects.json`, `runtime-summary.json`, `runtime-analysis.json`
- `logs/runtime-actions.jsonl`, `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, grep evidence, process stdout/stderr, tiny state/session summaries
- `screenshots/` runtime visual evidence
- `commands.txt`, `watch_and_run.sh`, `relaunch_runtime.py`, `analyze_runtime.py`, `macgui.py`, `find-window.swift`

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. Temporary runtime state was removed by the driver and the lock was released.
"""
(ART/'evidence.md').write_text(md)
result={
 'lane':'workspace-relaunch-autoselect','status':'fail','artifact_dir':str(ART),'defect_count':len(static['static_defects']),'central_commit':'2af33fae601a4cfcadca2582fa313f4737286564','binary_built_at':summary.get('binary_built_at',''),
 'summary':'FAIL: exact-binary runtime shows the candidate neither writes nor reads oracle persisted session selection; a seeded nonblank selection is ignored and round2 creates a new session. Static exact-source comparison confirms residual startup cancellation/create/retry/blank/error parity defects plus a new fixed 1.6s unready-catalog regression.',
 'generated_at':now,'matrix_file':'pass-fail-matrix.json','runtime_status':summary.get('status'),'defect_ids':[d['id'] for d in static['static_defects']]}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
print(json.dumps(result,sort_keys=True))
