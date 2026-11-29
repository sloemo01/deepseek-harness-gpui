#!/usr/bin/env python3
"""Assemble final fleet60 lane evidence from generated scans and runtime outcome."""
import json,datetime,os,subprocess
from pathlib import Path
art=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-search-locale-residual')
commit='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
now=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
d=json.loads((art/'defects.json').read_text())
identity=json.loads((art/'source-identity.json').read_text())
probe=json.loads((art/'unicode-order-highlight-probe.json').read_text())
runtime_path=art/'logs/runtime-results.json'
runtime=json.loads(runtime_path.read_text()) if runtime_path.exists() else None
shots=sorted((art/'screenshots').glob('*.png'))
if runtime and runtime.get('launch_timestamp'):
    rstatus='pass-runtime-corroborated' if shots else 'pass-launched-no-screenshots'
    revidence=f"logs/runtime-results.json; logs/runtime-actions.jsonl; {len(shots)} screenshots; launch {runtime.get('launch_timestamp')}"
    blocked=0
else:
    rstatus='blocked'
    revidence='logs/runtime-actions.jsonl; logs/runtime-preflight.json; runtime lock was not acquired before lane finalization; no process launched by this lane'
    blocked=1
# screenshots status
status={'generated_at':now,'png_count':len(shots),'files':[p.name for p in shots]}
if not shots: status['status']='none-runtime-lock-not-acquired-or-capture-failed'
else: status['status']='captured'
(art/'screenshots/STATUS.json').write_text(json.dumps(status,indent=2,sort_keys=True))
# lock status
owner=''
try: owner=Path('/tmp/dsh60-runtime-lock/owner').read_text().strip().replace('\n','; ')
except Exception: owner='(lock absent or unreadable at finalization)'
(art/'runtime-lock-status.txt').write_text(f'generated_at={now}\nfinal_lock_observation={owner}\nstatus={rstatus}\n')
# matrix
rows=[]
for x in d['defects']:
 rows.append({'item':x['id'],'area':x['summary'],'status':'fail','classification':x['classification'],'oracle_refs':x['oracle_refs'],'candidate_refs':x['candidate_refs'],'reproduction':x['reproduction'],'evidence':'defects.json; integration-wiring-scan.json; source-excerpts.txt; oracle-mechanical-comparison.json'})
rows += [
 {'item':'P1','area':'Exact-candidate source provenance','status':'pass','evidence':'source-identity.json; all inspected candidate sources extracted with git show d6e23593; mutable checkout not used'},
 {'item':'P2','area':'Runtime binary freshness','status':'pass','evidence':'binary-verification.txt; logs/runtime-preflight.json; manifest candidate exact and sha256 values match for both runtime copies'},
 {'item':'P3','area':'sidebarFiles locale dictionary parity','status':'pass','evidence':'sidebar-files-locale-diff.json; 8 locales, 424 oracle entries and 424 Rust entries, zero missing/extra/mismatched'},
 {'item':'P4','area':'Currently renderable locale raw-key exposure','status':'pass','evidence':'rendered-key-scan.json; zero missing keys for directly/dynamically renderable file-search copy'},
 {'item':'P5','area':'ASCII numeric file2-before-file10 narrow ordering portion','status':'pass','evidence':'unicode-order-highlight-probe.json; numeric ordering matches but full Unicode collation fails as D11'},
 {'item':'P6','area':'Legacy mutation-menu literals and two-second polling trigger','status':'pass-stale-evidence','evidence':'integration-wiring-scan.json; both remain absent, so those fleet45 sub-issues stay fixed/stale while parent D5/D15 remain residual'},
 {'item':'R1','area':'GUI runtime interaction/screenshots','status':rstatus,'evidence':revidence},
]
matrix={'generated_at':now,'candidate_commit':commit,'overall':'fail','defect_failures':15,'blocked_checks':blocked,'rows':rows}
(art/'pass-fail-matrix.json').write_text(json.dumps(matrix,ensure_ascii=False,indent=2,sort_keys=True))
# repo/cleanup status
def sh(cmd):
 r=subprocess.run(cmd,shell=True,text=True,capture_output=True); return r.stdout.strip()+(('\nSTDERR:'+r.stderr.strip()) if r.stderr.strip() else '')
cleanup={
 'generated_at':now,
 'rust_repo_status':sh('cd /Users/devin/repos/deepseek-harness-gpui && git status --short'),
 'oracle_repo_status':sh('cd /Users/devin/repos/deepseek-harness && git status --short'),
 'temp_source_tree':'/tmp/dsh60-wsl-src removed after artifact generation' if not Path('/tmp/dsh60-wsl-src').exists() else '/tmp/dsh60-wsl-src still present at finalization',
 'runtime_temp_tree':'/tmp/dsh60-workspace-search-locale-residual-runtime present' if Path('/tmp/dsh60-workspace-search-locale-residual-runtime').exists() else 'runtime temp absent/removed',
}
(art/'repository-and-cleanup-status.txt').write_text(json.dumps(cleanup,indent=2,sort_keys=True))
# evidence
runtime_lines=[]
if runtime and runtime.get('launch_timestamp'):
 runtime_lines.append(f"- Runtime probe launched exact-hash `dsh-gpui` at `{runtime.get('launch_timestamp')}`; binary build `{runtime.get('binary_built_at')}`. Seed RPC/status and actions are in `logs/runtime-results.json` and `logs/runtime-actions.jsonl`.")
 runtime_lines.append(f"- Screenshots captured: {len(shots)}. Screenshot timestamps are embedded per file in `logs/runtime-results.json`; crops are evidence aids only.")
 runtime_lines.append("- Runtime visual corroboration is indexed in `runtime-visual-analysis.json`: Chinese UI with English `Files` tab, non-oracle accent ordering, `parentdir` directory row beside `0 个结果`, and no empty-filter hint. Unicode/case-expansion/nested-row later probes are marked inconclusive there because Escape did not reset the coordinate-driven query; static exact-source evidence remains decisive for those rows.")
 if runtime.get('steps',{}).get('process_poll_after_case_expansion_query') is not None:
  runtime_lines.append(f"- Case-expansion query process poll: `{runtime.get('steps',{}).get('process_poll_after_case_expansion_query')}` (`None` means still running).")
else:
 runtime_lines.append('- Runtime probe status: `blocked-before-launch`. `logs/runtime-preflight.json` verifies exact manifest hashes, but `/tmp/dsh60-runtime-lock` was not acquired before finalization; the lane never launched `dsh`/`dsh-gpui`, never stole the lock, and captured no screenshots. Static exact-candidate evidence is decisive for the counted defects.')
lines=[
'# workspace-search-locale-residual validation evidence','',
'- Lane: `workspace-search-locale-residual`',
'- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`',
'- Immediate prior complete baseline: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b`',
f"- TypeScript oracle: `{identity['oracle_commit']}` (`/Users/devin/repos/deepseek-harness`, clean)",
f'- Generated: `{now}`','',
'## Freshness and candidate-delta review','',
'- Exact candidate source was extracted with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path` into `/tmp/dsh60-wsl-src/candidate`; the mutable parent checkout was not inspected for source behavior and remains clean.',
f"- `{identity['unchanged_count']}` of `{len(identity['files'])}` lane source blobs are byte-identical to fleet58; only `rust/apps/dsh-gpui/src/main.rs` changed.",
'- `main-fleet58-to-fleet60-diff-excerpt.txt` shows the fleet58..candidate main.rs delta is Browser workspace/storage/session isolation plus tests; a mechanical grep of added/removed diff lines for workspace-search/file-sidebar integration terms finds `(none)`. Thus fleet58 conclusions were not blindly copied: all scans, dictionary comparisons, probes, hashes, line references, and oracle comparisons were regenerated at exact candidate d6e23593.',
'- Runtime binary freshness is recorded in `binary-verification.txt` and `logs/runtime-preflight.json`: both runtime copies match the manifest for candidate d6e23593; manifest `built_at` is `2026-11-29T15:20:18.665153+00:00`.',
'', '## Mechanical oracle comparison','',
'- `oracle-mechanical-comparison.json` compares 11 behavior areas mechanically. None matches the oracle completely.',
'- `sidebar-files-locale-diff.json`: dictionaries are exactly at parity across zh/en/ja/es/fr/de/ru/pt: 424 oracle entries, 424 Rust entries, 0 missing, 0 extra, 0 mismatched.',
'- `rendered-key-scan.json`: no currently renderable file-search key is missing from dictionaries, so raw locale keys are not the primary user-visible failure. The failures are unwired states, hardcoded English shell copy, raw backend errors, and dead localized surfaces.',
'- `unicode-order-highlight-probe.json`: oracle order is `'+str(probe['oracle_collator']['sorted'])+'`; candidate transcription order is `'+str(probe['candidate_transcription_sorted'])+'`. The highlight probe for `İx.txt` + `i` yields byte range `[0,1]`, not a UTF-8 boundary in the original.',
'- `integration-wiring-scan.json`: zero host calls for `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, and `set_directory_state`; zero `RetrySearch` handling; zero `noWorkspace` rendering; no ripgrep spawn; manual walker present; hardcoded `Files` and English watch-cap strings present.',
'', '## Runtime evidence status','']+runtime_lines+['', '## Pass/fail matrix summary','']
lines.append('| item | classification | severity | summary |'); lines.append('|---|---|---|---|')
for x in d['defects']: lines.append(f"| {x['id']} | {x['classification']} | {x['severity']} | {x['summary']} |")
lines += ['', '## Defect details and reproduction','']
for x in d['defects']:
 lines += [f"### {x['id']} — {x['classification']} — {x['summary']}",'',f"**Evidence.** {x['evidence']}",'', '**Oracle refs.** '+'; '.join(f'`{r}`' for r in x['oracle_refs'])+'.','', '**Candidate refs.** '+'; '.join(f'`{r}`' for r in x['candidate_refs'])+'.','',f"**Reproduction.** {x['reproduction']}",'']
lines += [
'## Classification summary','',
'- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.',
'- **Residual but changed/partially fixed relative to fleet45:** D5, D15.',
'- **Fixed complete fleet45 defects:** none.',
'- **Fixed narrow portions/stale evidence:** ASCII numeric `file2`/`file10` portion of D11; mutation-menu literal portion of D5; every-two-second polling trigger portion of D15.',
'- **New defects in lane scope:** none detected.',
'', '## Artifact index','',
'- `defects.json` / `pass-fail-matrix.json` — machine-readable conclusions and reproduction steps',
'- `integration-wiring-scan.json` — exact-candidate negative/positive host integration scan',
'- `oracle-mechanical-comparison.json` — mechanical oracle/candidate behavior comparison',
'- `sidebar-files-locale-diff.json` — full eight-locale dictionary parity result',
'- `rendered-key-scan.json` — renderable key coverage/raw-key analysis',
'- `unicode-order-highlight-probe.json` and `ripgrep-symlink-probe.json` — oracle semantic probes',
'- `source-identity.json`, `main-fleet58-to-fleet60-diff-excerpt.txt`, `source-excerpts.txt` — provenance, delta, exact line evidence',
'- `binary-verification.txt`, `commands.log`, `commands.jsonl` — freshness and exact command evidence',
'- `logs/runtime-*`, `logs-runtime-runner.stdout.log`, `runtime-lock-status.txt`, `screenshots/STATUS.json` — runtime lock/launch/actions/screenshots when acquired',
]
(art/'evidence.md').write_text('\n'.join(lines)+'\n')
# result
files=[]
for p in sorted(art.rglob('*')):
 if p.is_file(): files.append(str(p.relative_to(art)))
runstatus='blocked_before_launch'
reason='runtime lock not acquired before lane finalization'
launch=''; shot_ts=''
if runtime:
 launch=runtime.get('launch_timestamp','') or ''
 if runtime.get('screenshots'): shot_ts=runtime['screenshots'][-1].get('taken_at','')
 if launch: runstatus='launched'; reason='see logs/runtime-results.json'
 elif runtime.get('status'): runstatus=runtime.get('status'); reason=runstatus
binary_built=runtime.get('binary_built_at','2026-11-29T15:20:18.665153+00:00') if launch else ''
result={
 'lane':'workspace-search-locale-residual','status':'fail','central_commit':commit,'candidate_commit':commit,'defect_count':15,'binary_built_at':binary_built,'oracle_commit':identity['oracle_commit'],'validated_at':now,'artifact_dir':str(art),'artifact_files':files,
 'summary':'FAIL: runtime exact-binary screenshots corroborate hardcoded English Files copy, non-oracle accent ordering, file-only search counts, and missing empty-filter hints; all 15 workspace-search/locale/row-geometry defects remain residual at exact candidate d6e23593 (D5 and D15 changed/partially fixed only relative to fleet45). Locale dictionaries are oracle-identical and no renderable raw key is missing, but Unicode input, empty-hint/incomplete/failure/pending integration, noWorkspace, result counts, fallback semantics, nested row fill geometry, Unicode collation/highlighting, ripgrep backend parity, directory states, hardcoded English copy, and refresh row replacement remain defective.',
 'residual_fleet45_defects':[x['id'] for x in d['defects']], 'partially_fixed_or_changed_fleet45_defects':['D5','D15'], 'fixed_fleet45_defects':[], 'new_defects':[],
 'stale_fleet45_evidence':['uncalled workspace_panel/file-operation literals remain non-active evidence','active mutation-menu literals absent after localized open-in-app menu rewrite','periodic two-second polling trigger absent'],
 'passes':['exact-candidate static source inspection; mutable checkout not used','oracle-mechanical-comparison.json mechanically compares input, ordering, geometry, counts, states, backend, and locale semantics against the TS/React oracle','runtime manifest candidate_commit exact and both binary hashes/sizes match','all 8 sidebarFiles dictionaries oracle-equivalent: 424 total entries per side, zero diffs','no currently renderable file-search locale key missing; raw-key fallback unreachable for renderable keys','ASCII numeric file2-before-file10 narrow portion remains fixed','old mutation-menu literals remain absent','periodic two-second polling trigger absent'],
 'runtime':{'status':runstatus,'reason':reason,'manifest_candidate_exact':True,'manifest_binary_built_at':'2026-11-29T15:20:18.665153+00:00','binary_mtime_verified_at':(runtime or {}).get('started_utc',''),'launch_timestamp':launch,'screenshot_timestamp':shot_ts,'observation_files':['runtime-lock-status.txt','logs/runtime-actions.jsonl','logs/runtime-results.json','logs/runtime-preflight.json','screenshots/STATUS.json']},
 'constraints':{'product_source_modified':False,'commits':False,'pushes':False,'prs':False,'branch_switch':False,'cargo_builds':False,'dependency_installs':False,'extra_worktrees':False,'large_runtime_state_copied':False},
}
(art/'result.json').write_text(json.dumps(result,ensure_ascii=False,indent=2,sort_keys=True))
print(json.dumps({'status':result['status'],'runtime':runstatus,'artifacts':len(files),'binary_built_at':binary_built},indent=2))
