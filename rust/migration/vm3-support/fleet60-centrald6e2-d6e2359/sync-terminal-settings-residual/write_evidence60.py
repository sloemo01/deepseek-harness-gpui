#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-terminal-settings-residual')
r=json.loads((ART/'result.json').read_text())
fresh=json.loads((ART/'freshness.json').read_text())
matrix=json.loads((ART/'pass-fail-matrix.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
lines=[]
lines += [
'# fleet60 sync-terminal-settings-residual evidence','',
f"Generated: `{now}`",
f"Lane: `{r['lane']}`",
f"Candidate: `{r['central_commit']}`",
f"Prior complete baseline used only as overlap checklist: `{r['fleet58_baseline_commit']}` (fleet58)",
f"Overall: **{r['status'].upper()}** with {r['defect_count']} active defects and {r['passing_overlap_count']} fixed overlap still passing.",'',
'## Scope and method','',
'Validated multi-client terminal/settings/event synchronization, reconnect/stale-client behavior, forwarded event/waterfall ownership, model picker/settings invalidation, and terminal attachment cleanup at exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`. Rust evidence was read only with `git show <candidate>:<path>` or read-only `git diff`/`git grep`; the mutable parent checkout content was not used as product evidence. TypeScript oracle excerpts were read read-only from `/Users/devin/repos/deepseek-harness` at HEAD `'+r['oracle'].get('head','unknown')+'` (dirty=`'+str(r['oracle'].get('dirty'))+'`).','',
'Mechanical evidence files: `source-object-hashes.json`, `blob-comparison-fleet58-to-candidate.txt`, `diff-fleet58-to-candidate-main.txt`, `diff-fleet58-to-candidate-event-window.txt`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `build-models-store-usage.txt`, and `post-fleet58-commit-log.txt`.','',
'## Binary freshness and runtime serialization','',
f"Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` candidate matches: `{fresh.get('candidate_commit_matches')}`. Manifest built at `{fresh.get('manifest',{}).get('built_at')}`.",
]
for name in ['dsh','dsh-gpui']:
 f=fresh['files'][name]
 lines.append(f"- `{name}` sha256 `{f['sha256']}` / size `{f['size']}` / mtime `{f['mtime_local']}`; manifest sha256 match `{f['sha256_match']}`, size match `{f['size_match']}`.")
lines += [
'',f"Runtime driver started under the mandatory serialization protocol but did **not** launch any app: `/tmp/dsh60-runtime-lock` was continuously owned by other fleet60 lanes for the driver's 240-second wait. Final recorded owner: `{r['runtime']['summary'].get('owner','unrecorded')}`; blocked at `{r['runtime']['summary'].get('utc','unrecorded')}`. No lock was stolen, no screenshots exist for this lane, and no runtime temp tree remains. Binary verification time is in `freshness.json`; launch/screenshot times are absent because launch was blocked.",'',
'## Candidate delta review (not blindly copied)','',
r['candidate_change_assessment']['summary'],'',
'Post-fleet58 commit log reviewed exactly:',
]
for line in (ART/'post-fleet58-commit-log.txt').read_text().splitlines(): lines.append(f'- `{line}`')
lines += ['','Feature-specific review:']
for x in r['candidate_change_assessment']['post_fleet58_features_reviewed']: lines.append(f'- {x}')
lines += ['','Key mechanical facts:','',
'- Direct non-main implicated blobs are byte-identical from fleet58 to candidate (`blob-comparison-fleet58-to-candidate.txt`).',
'- `post-fleet58-diff-line-overlap.json` records zero added lines containing lane repair terms (`resetConnected`, `resetGeneration`, GPUI `approval/request`, `attachWait`, session/follow repair, terminal synchronization repair, settings forwarding repair).',
'- `relevant-region-diff-overlap.json` records no main.rs diff hunks overlapping the exact host-event/model/settings regions implicated here; the main.rs delta is Browser workspace storage plus tests/presentation.',
'- Exact grep in candidate `main.rs`: `resetConnected` 0, `resetGeneration` 0, `build_models_store` 0; `reasoningEffort` remains at line 6939.',
'- Exact grep in candidate `questions.rs`: `attachWait`/`attach_wait`/`timed`/`approval/request` all 0; top-level `event.request["callId"]` remains at line 76.',
'- Exact grep in candidate `models_settings.rs`: settings/credentials/llm invalidation and connection/reset subscriptions all 0.',
'',
'## Pass/fail matrix','',
'| ID | Surface | Result | Classification | Severity | fleet45 overlap |','|---|---|---|---|---|---|']
for row in matrix['rows']:
 lines.append(f"| `{row['id']}` | {row['surface']} | **{row['result']}** | {row['classification']} | {row['severity']} | {row.get('fleet45_overlap','')} |")
lines += ['','## Active defects','']
for d in r['defects']:
 lines += [f"### {d['id']} — {d['severity']} — {d['surface']} — {d['status']}",'',f"Fleet45 overlap: `{d['fleet45_overlap']}`.",'',f"Rust: `{d['rust']}`.",f"Oracle: `{d['oracle']}`.",'',d['defect'],'','Reproduction:']
 for step in d['reproduction']: lines.append(f"1. {step}")
 lines += ['',f"fleet58→fleet60 assessment: {d['fleet58_to_fleet60_assessment']}",'Evidence: '+', '.join(f'`{x}`' for x in d['evidence']),'']
lines += ['## Fixed overlap still passing','']
for d in r['passing_overlap']:
 lines += [f"- `{d['id']}`: {d['finding']} Assessment: {d['fleet58_to_fleet60_assessment']} Evidence: "+', '.join(f'`{x}`' for x in d['evidence'])]
lines += ['','## Exact oracle/reference index','',
'Important oracle references: `packages/api/gateway/src/client/remote-stream.ts:1-170`, `packages/api/gateway/src/client/journal-stream.ts:214-450`, `packages/api/session-controller/src/client/transport.ts:190-285`, `packages/api/gateway/src/client/remote-events.ts:72-260`, `packages/api/terminal-controller/src/client/model.ts:304-345`, `packages/api/terminal-controller/src/terminal.ts:93-125`, `packages/client/ui-model-selection/src/client/service.ts:43-75`, `packages/client/ui-settings-models/src/client/index.ts:58-139`, `packages/client/ui-user-questions/src/client/index.ts:213-281`. Numbered excerpts with exact line prefixes are under `excerpts/`; each Rust excerpt header names candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`.','',
'## Commands and logs','',
'Exact command forms are in `commands.txt`; additional artifact-generation commands are embedded in `generate_static.py`, `write_results60.py`, and `write_evidence60.py`. Static stdout/stderr are `static-generation.stdout.json` and `static-generation.stderr.log`; result stderr/stdout are `write-results.stdout.json` and `write-results.stderr.log`. Runtime stdout/stderr are `run-validation.stdout.log` and `run-validation.stderr.log`; lock waiting evidence is `logs/runtime-actions.jsonl`. No product source was edited, no commit/push/PR action was taken, and no large runtime state was copied into artifacts.','']
(ART/'evidence.md').write_text('\n'.join(lines))
print(json.dumps({'wrote':str(ART/'evidence.md'),'bytes':(ART/'evidence.md').stat().st_size},indent=2))
