#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/sync-terminal-settings-residual')
r=json.loads((ART/'result.json').read_text())
fresh=json.loads((ART/'freshness.json').read_text())
actions=(ART/'logs/runtime-actions.jsonl').read_text(errors='replace').splitlines() if (ART/'logs/runtime-actions.jsonl').exists() else []
first=json.loads(actions[0]) if actions else {}
last=json.loads(actions[-1]) if actions else {}
lines=[]
lines += [
'# fleet58 sync-terminal-settings-residual validation evidence','',
'Lane: `sync-terminal-settings-residual`  ',
'Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  ',
'Immediate baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`  ',
'Overall: **fail — 11 active residual defects, 1 fixed overlap still passing**  ',
'',
'## Freshness and runtime serialization','',
f"- Build manifest candidate matches exactly: `{fresh.get('candidate_commit_matches')}`; manifest built at `{(fresh.get('manifest') or {}).get('built_at')}`.",
]
for name in ['dsh','dsh-gpui']:
 f=(fresh.get('files') or {}).get(name,{})
 lines.append(f"- `{name}` sha256 `{f.get('sha256')}`, size `{f.get('size')}`, manifest sha/size match `{f.get('sha256_match')}`/`{f.get('size_match')}`, manifest mtime `{f.get('manifest_mtime')}`.")
lines += [
 f"- Runtime driver started at `{first.get('utc')}` and waited for `/tmp/dsh58-runtime-lock` until `{last.get('utc')}`; the lock changed owners but was never free. No lock was stolen, no GUI/app process was launched, and no screenshot time exists. Runtime result: `{r['runtime']['status']}` — {r['runtime']['note']}.",
 '- Binary verification is in `freshness.json` and `binary-verification.json`; lock traffic is in `logs/runtime-actions.jsonl`.','',
'## Mechanical candidate-delta review (not copied from fleet57)','',
r['candidate_change_assessment']['summary'],'',
'Mechanical evidence files: `source-object-hashes.json`, `blob-comparison-fleet57-to-candidate.txt`, `diff-fleet57-to-candidate-main.txt`, `diff-fleet57-to-candidate-event-window.txt`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, and `build-models-store-usage.txt`.','',
'Post-fleet57 feature review:'
]
for x in r['candidate_change_assessment']['post_fleet57_features_reviewed']:
 lines.append(f'- {x}')
lines += ['','## Pass/fail matrix summary','']
m=json.loads((ART/'pass-fail-matrix.json').read_text())
for row in m['rows']:
 lines.append(f"- `{row['id']}` — **{row['result']}** ({row['classification']}): {row['surface']}")
lines += ['','## Defect details','']
for d in r['defects']:
 lines += [
  f"### {d['id']} — {d['severity']} — {d['surface']} — {d['status']}", '',
  f"Fleet45 overlap: `{d['fleet45_overlap']}`. Rust: `{d['rust']}`. Oracle: `{d['oracle']}`.", '',
  d['defect'], '',
  'Reproduction:'
 ]
 for step in d.get('reproduction',[]): lines.append(f'1. {step}')
 lines += ['Evidence: '+', '.join(f'`{x}`' for x in d.get('evidence',[])),f"fleet57→fleet58 assessment: {d.get('fleet57_to_fleet58_assessment')}",'']
lines += ['## Fixed overlap still passing','']
for d in r['passing_overlap']:
 lines += [f"- `{d['id']}`: {d.get('defect', d.get('finding',''))} Assessment: {d.get('fleet57_to_fleet58_assessment')} Evidence: "+', '.join(f'`{x}`' for x in d.get('evidence',[]))]
lines += ['','## Exact oracle/reference index','']
oracle=r.get('oracle',{})
lines += [f"Oracle worktree `/Users/devin/repos/deepseek-harness`, HEAD `{oracle.get('head')}`, dirty=`{oracle.get('dirty')}`. Numbered excerpts are under `excerpts/`; every Rust excerpt header names exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b` and every oracle excerpt names its file and line range. Important oracle references: `packages/api/gateway/src/client/remote-stream.ts:1-170`, `packages/api/gateway/src/client/journal-stream.ts:214-450`, `packages/api/session-controller/src/client/transport.ts:190-285`, `packages/api/gateway/src/client/remote-events.ts:72-260`, `packages/api/terminal-controller/src/client/model.ts:304-345`, `packages/api/terminal-controller/src/terminal.ts:93-125`, `packages/client/ui-model-selection/src/client/service.ts:43-75`, `packages/client/ui-settings-models/src/client/index.ts:58-139`, `packages/client/ui-user-questions/src/client/index.ts:213-281`.",'', '## Commands','', 'Exact command forms are in `commands.txt`; static generation stdout/stderr are in `static-generation.stdout.json` and `static-generation.stderr.log`. Runtime driver stdout/stderr are `run-validation.stdout.log` and `run-validation.stderr.log`; `runtime-summary.json` records the serialized-lock block. No product source was edited, no commit/push/PR action was taken, and no runtime temp tree remains because no app launch occurred.']
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print(str(ART/'evidence.md'))
