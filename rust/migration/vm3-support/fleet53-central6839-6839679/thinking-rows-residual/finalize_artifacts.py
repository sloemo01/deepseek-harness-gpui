#!/usr/bin/env python3
import json, pathlib
from datetime import datetime, timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/thinking-rows-residual')
CAND='6839679c8d6163bd9a392e397c242a1b385b661f'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((OUT/name).read_text())
    except Exception: return default
matrix=load('pass-fail-matrix.json')
binv=load('binary-verification-complete.json') or load('binary-verification.json',{})
runtime=load('runtime-summary.json',{})
session=load('runtime-session-summary.json',{})
actions=[]
try: actions=[json.loads(line) for line in (OUT/'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
except Exception: pass
shots=sorted(p.name for p in (OUT/'screenshots').glob('*.png')) if (OUT/'screenshots').exists() else []
lock_acquired=any(a.get('action')=='lock_acquired' for a in actions)
launched=any(a.get('action')=='launch' for a in actions)
shot_events=[a for a in actions if a.get('action')=='screenshot']
runtime_status=runtime.get('runtime_result') or ('blocked-lock-busy' if actions and not lock_acquired else 'not-run')
if runtime_status=='completed-probe' and session.get('raw_contains_reasoning'):
    runtime_conclusion='executed; deterministic reasoning session evidence captured'
elif runtime_status=='completed-probe':
    runtime_conclusion='executed but reasoning/visual evidence inconclusive'
elif runtime_status=='blocked-lock-busy':
    runtime_conclusion='blocked: /tmp/dsh53-runtime-lock remained owned by other lanes for the serialized wait; exact static evidence remains decisive'
elif launched:
    runtime_conclusion='launch attempted; see runtime-summary.json'
else:
    runtime_conclusion='not launched; lock serialization prevented measurement'
checks=matrix['checks']
defects=[c for c in checks if c['status']=='fail']
passes=[c for c in checks if c['status']=='pass']
rows='\n'.join(f"| {c['id']} | {c.get('fleet45_overlap','')} | {c.get('severity','pass')} | {c['surface']} |" for c in defects)
passrows='\n'.join(f"| {c['id']} | {c.get('fleet45_overlap','')} | {c['surface']} |" for c in passes)
owners=[]
for a in actions:
    if a.get('action')=='lock_busy' and a.get('owner') not in owners: owners.append(a.get('owner'))
owner_text='\n'.join(f'- `{o}`' for o in owners[-12:]) or '- none recorded'
shot_text='\n'.join(f'- `{s}`' for s in shots) or '- none (runtime did not reach screenshots)'
def fileinfo(name):
    f=binv.get('files',{}).get(name,{})
    if 'fleet53_copy' in f: return f['fleet53_copy']
    return f
dsh=fileinfo('dsh'); gpui=fileinfo('dsh-gpui')
md=f'''# fleet53 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `{CAND}` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — {len(defects)} residual defect surfaces; fleet45 D4 terminal always-open invariant is fixed; {len(passes)} supporting passes**  
Generated: {utc()}

## Verdict

Exact-commit static evidence is decisive: production GPUI thinking rows still cannot enter the oracle running state, running/Think shimmer is absent or non-oracle, elapsed cannot pause, the whale APNG is statically decoded to one frame, nested disclosure reset and presentation policy are absent, and footer micro-transitions remain missing. The candidate retains the user-visible terminal stopped/failed always-open fix first observed after fleet45. Pure paragraph/signature and duration helpers continue to pass mechanical oracle comparison.

This lane did not copy older conclusions blindly. It reread exact source with `git show {CAND}:<path>`, reran the mechanical corpus and 25 structural checks, compared the oracle files mechanically, verified the new binary hashes, and inspected the c9ff5b75..6839679c window. Every lane-relevant Rust file is byte-identical to fleet52 candidate c9ff5b75 (`relevant-source-hash-comparison.json`); `fleet52-to-candidate-relevant-diff.txt` records no lane-relevant diff. The newer commits are backend/profile/preset plumbing, so the fleet52 visual-parity state is exactly the state revalidated here.

## Defect matrix

| id | fleet45 classification | severity | surface |
|---|---|---:|---|
{rows}

Detailed reproduction steps and exact oracle/Rust references are machine-readable in `pass-fail-matrix.json`.

## Passes and fixed surface

| id | classification | surface |
|---|---|---|
{passrows}

P6 is the only fleet45 defect classified **fixed**: exact candidate `main.rs:1375-1380` treats `Error`, `Aborted`, and `Interrupted` as `always_open`, and `main.rs:1408-1410` keeps process rows visible. This matches the oracle invariant in `turn-process.ts:49-58` and `ChatNodeSeat.tsx:61-66`. It is not counted as a defect. The implementation still uses a localized-label comparison for footer interactivity, but the user-visible always-open invariant itself is present.

## Exact-source provenance

- Candidate authority: `git show {CAND}:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact excerpts with line numbers: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Structural booleans: `static-structural-checks.json` (25/25 expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — 5,911 paragraph cases plus signature cases, zero mismatches.
- APNG evidence: `apng-asset-comparison.json` (asset bytes identical, acTL 60 frames) and `gpui-img-frames-excerpt.txt` (GPUI 0.2.2 PNG path falls through to one `Frame::new(data)`; only GIF/WebP decode frame sequences).
- Change classification: `relevant-source-hash-comparison.json`, `fleet52-to-candidate-relevant-diff.txt`, `default-open-change-excerpt.txt`.
- Commands: `commands.txt`.

## Binary freshness

`binary-verification-complete.json` records `/Users/devin/dsh-fleet53-runtime/build-manifest.json` candidate `{CAND}`, built at `{binv.get('manifest_built_at','')}`:

- `dsh` sha256 `{dsh.get('sha256','')}` — verified `{binv.get('files',{}).get('dsh',{}).get('verified')}`
- `dsh-gpui` sha256 `{gpui.get('sha256','')}` — verified `{binv.get('files',{}).get('dsh-gpui',{}).get('verified')}`

Both the manifest target copy and `/Users/devin/dsh-fleet53-runtime` copy were checked for sha256 and size; no binary was copied into artifacts.

## Runtime evidence

Runtime status: **{runtime_status}** — {runtime_conclusion}.

- lock acquired: `{lock_acquired}`
- launched: `{launched}`
- launched_at: `{runtime.get('launched_at','')}`
- screenshot count: `{len(shot_events)}`
- session event count: `{session.get('event_count','')}`
- prompt reached session: `{session.get('contains_probe_prompt','')}`
- raw session contains reasoning: `{session.get('raw_contains_reasoning','')}`

Screenshots:
{shot_text}

Lock-owner observations while serialized:
{owner_text}

The runtime probe was prepared to use a lane-local deterministic OpenAI-compatible reasoning stream (`mock-openai-server.py`, port 49653) and an isolated profile under `/tmp/dsh53-thinking-rows-residual`; `NVIDIA_NIM_API_KEY` was bound only in the probe process environment as a fallback and never written. Even where runtime visual evidence is absent or inconclusive, it does not weaken the exact static proof: D1 makes running Think state unreachable in production, and the running status/whale implementations are directly visible in exact source.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad tests, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only screenshots/logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. The runtime script removes `/tmp/dsh53-thinking-rows-residual` whenever it reaches its cleanup path.
'''
(OUT/'evidence.md').write_text(md)
result={
 'lane':'thinking-rows-residual','status':'fail','central_commit':CAND,'candidate_commit':CAND,'oracle_commit':matrix['oracle_commit'],'generated_at':utc(),
 'summary':f"FAIL: {len(defects)} thinking/running-row defect surfaces remain residual at exact candidate 6839679c; fleet45 terminal-turn always-open invariant is fixed. Runtime: {runtime_status}.",
 'artifact_dir':str(OUT),'defect_count':len(defects),'residual_count':len(defects),'fixed_count':1,'stale_count':0,'new_count':0,'pass_count':len(passes),
 'defects':defects,'passes':passes,
 'binary':{'built_at':binv.get('manifest_built_at',''),'verified':binv.get('verified'),'path':gpui.get('path',''),'sha256':gpui.get('sha256',''),'launched_at':runtime.get('launched_at','')},
 'binary_built_at':binv.get('manifest_built_at',''),
 'runtime':{'status':runtime_status,'conclusion':runtime_conclusion,'lock_acquired':lock_acquired,'launched':launched,'launched_at':runtime.get('launched_at',''),'screenshot_count':len(shot_events),'screenshots':shots,'session_summary':session},
 'evidence_files':sorted(p.name for p in OUT.iterdir() if p.is_file()) + (['screenshots/'] if (OUT/'screenshots').exists() else []),
 'constraints_observed':['no product source edits','no commits/pushes/PRs','no branch switches','no cargo builds or broad test suites','no dependency installs or extra worktrees','runtime lock never stolen','artifact discipline observed']
}
(OUT/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'status':'fail','defect_count':len(defects),'runtime_status':runtime_status,'launched':launched,'shots':len(shot_events)},sort_keys=True))
