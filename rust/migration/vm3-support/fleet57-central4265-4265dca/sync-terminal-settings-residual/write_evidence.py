#!/usr/bin/env python3
import json
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/sync-terminal-settings-residual')
r=json.loads((ART/'result.json').read_text())
lines=[]
lines.append('# sync-terminal-settings-residual — fleet57 central4265 / 4265dcae\n')
lines.append('## Verdict\n')
lines.append(f"FAIL. Exact candidate `{r['central_commit']}` still carries {r['defect_count']} synchronization defects; one fleet45 terminal close/create overlap remains fixed. No new lane defect was found. The decisive evidence is exact-candidate static comparison plus the runtime measurement state recorded below.\n")
lines.append('## Provenance and freshness\n')
rt=r['runtime']; lines.append(f"- Candidate: `{r['central_commit']}`; immediate baseline: `{r['fleet56_baseline_commit']}`.\n")
lines.append(f"- Manifest build time: `{rt.get('manifest_built_at')}`; dsh sha256 `{rt.get('dsh_sha256')}`; dsh-gpui sha256 `{rt.get('dsh_gpui_sha256')}`. Exact manifest/hash verification is in `freshness.json`.\n")
lines.append(f"- Runtime status: `{rt.get('status')}` — {rt.get('note')}.\n")
lines.append('- Runtime serialization rule: no dsh/dsh-gpui process is launched except while `/tmp/dsh57-runtime-lock` is owned by this lane. Lock probes and any owner are in `logs/runtime-actions.jsonl`.\n')
lines.append('\n## Mechanical candidate-change assessment\n')
lines.append(r['candidate_change_assessment']['summary']+'\n')
lines.append('Reviewed post-fleet56 feature areas:\n')
for item in r['candidate_change_assessment']['post_fleet56_features_reviewed']: lines.append(f'- {item}\n')
lines.append('\n## Pass/fail matrix\n')
lines.append('| id | surface | result | classification | severity |\n|---|---|---|---|---|\n')
mat=json.loads((ART/'pass-fail-matrix.json').read_text())
for row in mat['rows']:
    lines.append(f"| {row['id']} | {row['surface']} | {row['result']} | {row['classification']} | {row['severity']} |\n")
lines.append('\n## Defects and reproduction\n')
for d in r['defects']:
    lines.append(f"\n### {d['id']} — {d['severity']} — {d['surface']} — {d['status']}\n")
    lines.append(f"Fleet45 overlap: `{d['fleet45_overlap']}`. Rust: `{d['rust']}`. Oracle: `{d['oracle']}`.\n\n")
    lines.append(d['defect']+'\n')
    if d.get('runtime_corroboration'): lines.append('\nRuntime corroboration: '+d['runtime_corroboration']+'\n')
    lines.append('\nReproduction:\n')
    for step in d['reproduction']: lines.append(f'1. {step}\n')
    lines.append('Evidence: '+', '.join(f'`{e}`' for e in d['evidence'])+'\n')
lines.append('\n## Fixed overlap still passing\n')
for d in r['passing_overlap']:
    lines.append(f"- {d['id']}: {d['finding']} Evidence: "+', '.join(f'`{e}`' for e in d['evidence'])+'\n')
lines.append('\n## Runtime measurement details\n')
summary=rt.get('summary') or {}
if summary:
    lines.append('```json\n'+json.dumps({k:v for k,v in summary.items() if k not in {'binaries','probe'}},indent=2,sort_keys=True)[:12000]+'\n```\n')
    if summary.get('probe'):
        lines.append('\nExternal event probe rows are in `logs/external-events-probe.stdout.jsonl`; summarized result: `'+json.dumps({k:v for k,v in summary['probe'].items() if k!='rows'},sort_keys=True)+'`.\n')
else:
    lines.append('Runtime validation did not complete; static evidence is decisive. The manifest-matched binary hashes were still verified before any launch attempt.\n')
analysis=rt.get('analysis') or {}
if analysis:
    lines.append('\nRuntime analysis:\n```json\n'+json.dumps(analysis,indent=2,sort_keys=True)+'\n```\n')
lines.append('\n## Exact oracle/reference index\n')
lines.append('Oracle worktree `/Users/devin/repos/deepseek-harness`, HEAD `'+r.get('oracle',{}).get('head','unknown')+'`, dirty='+str(r.get('oracle',{}).get('dirty'))+'. Numbered excerpts are under `excerpts/`; every Rust excerpt header names exact candidate `4265dcaee0524760e053106a80a1dab890e3831f` and every oracle excerpt names its file and line range. Important oracle references: `packages/api/gateway/src/client/remote-stream.ts:34-160`, `packages/api/gateway/src/client/journal-stream.ts:214-450`, `packages/api/session-controller/src/client/transport.ts:190-285`, `packages/api/gateway/src/client/remote-events.ts:72-260`, `packages/api/terminal-controller/src/client/model.ts:304-345`, `packages/api/terminal-controller/src/terminal.ts:93-125`, `packages/client/ui-model-selection/src/client/service.ts:43-75`, `packages/client/ui-settings-models/src/client/index.ts:58-64,121-139`, `packages/client/ui-user-questions/src/client/index.ts:213-281`.\n')
lines.append('\n## Commands\n')
lines.append('Exact command forms are in `commands.txt`; static generation stdout/stderr are in `static-generation.stdout.json` and `static-generation.stderr.log`. Runtime driver stdout/stderr/exit code are `run-validation.stdout.log`, `run-validation.stderr.log`, and `run-validation.exitcode` when present.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(ART/'evidence.md')
