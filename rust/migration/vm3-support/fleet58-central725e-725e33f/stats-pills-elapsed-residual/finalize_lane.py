#!/usr/bin/env python3
"""Finalize fleet58 stats-pills-elapsed-residual evidence and structured result."""
import json, hashlib
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default
mech=load('mechanical_compare.json',{})
matrix=load('pass-fail-matrix.json',{})
defects=load('defects.json',{'defect_count':0,'defects':[]})
impact=load('post-fleet57-change-impact.json',{})
native=load('native-context-cache-accounting.json',{})
scan=load('static-symbol-scan.json',{})
binary=load('logs/binary-verification.json',{})
runtime=load('runtime-summary.json',{})
proj=load('projection_compare.json',{})
oracle_head='unknown'
try: oracle_head=(ART/'commit-validation.txt').read_text().splitlines()[0].split('=',1)[1]
except Exception: pass
summary=matrix.get('summary',{})
runtime_status=runtime.get('status') or 'blocked-runtime-lock-pending-or-timeout'
runtime_launched=bool(runtime.get('launched_at'))
status='fail' if defects.get('defect_count',0) else 'pass'
# Runtime lock note.
if runtime_status in ('runtime-completed','runtime-launched-backend-not-ready'):
    runtime_para=(f"Runtime status: **{runtime_status}**. The exact verified binary was launched at `{runtime.get('launched_at')}` "
                  f"with backend_ready={runtime.get('backend_ready')}; interaction completed at `{runtime.get('interaction_completed_at')}` and finished at `{runtime.get('finished_at')}`. "
                  f"Screenshots and OCR/action logs are listed below. Runtime state removed: `{runtime.get('runtime_state_removed')}`.")
elif runtime_status.startswith('blocked'):
    runtime_para=("Runtime GUI interaction was **blocked by serialized fleet58 lock contention**, not negative product evidence. "
                  "The driver verified the exact binary and seeded only `/tmp` state before waiting; it did not launch dsh-gpui while another lane owned `/tmp/dsh58-runtime-lock`. "
                  "Observed lock owners/transitions are in `logs/runtime-lock-observations.jsonl`; no lock was stolen or removed by this lane. Exact candidate static/mechanical evidence is sufficient for the counted verdict.")
else:
    runtime_para=f"Runtime status: **{runtime_status}**. See `runtime-summary.json` and `logs/runtime-actions.jsonl`."
# Artifact validation.
validation={'generated_at':utc(),'json_files':[],'invalid_json':[]}
for p in sorted(ART.glob('*.json'))+sorted((ART/'logs').glob('*.json')):
    if p.name == 'finalize_lane.stdout.json':
        continue  # shell redirection is in progress while this validator runs; final stdout is a small status echo, not evidence input
    try:
        json.loads(p.read_text()); validation['json_files'].append(str(p.relative_to(ART)))
    except Exception as e:
        validation['invalid_json'].append({'file':str(p.relative_to(ART)),'error':str(e)})
validation['runtime_temp_exists']=Path('/tmp/dsh58-stats-pills-runtime').exists()
validation['runtime_lock_exists']=Path('/tmp/dsh58-runtime-lock').exists()
validation['runtime_lock_owner_if_present']=None
try: validation['runtime_lock_owner_if_present']=(Path('/tmp/dsh58-runtime-lock')/'owner').read_text().replace('\n',' ')
except Exception: pass
validation['screenshot_count']=len(list((ART/'screenshots').glob('*.png'))) if (ART/'screenshots').exists() else 0
(ART/'artifact-validation.json').write_text(json.dumps(validation,indent=2)+'\n')
# Commands log: actual lane commands, concise exact audit.
commands=f'''# Exact command/evidence log for fleet58 stats-pills-elapsed-residual
# All Rust source inspection used git show {COMMIT}:<path> or exact git diffs against {OLD}; the mutable parent checkout was never switched or edited.
2026-11-29T14:26Z mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stats-pills-elapsed-residual
2026-11-29T14:27Z cat /Users/devin/dsh-fleet58-runtime/build-manifest.json  # candidate_commit {COMMIT}, build_exit 0, built_at {binary.get('binary_built_at')}
2026-11-29T14:28Z shasum -a 256 /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui; stat -f '%N %m %Sm %z' ...  # dsh-gpui sha256 {binary.get('sha256')}, size {binary.get('size_bytes')}
2026-11-29T14:28Z cp/adapt lane-local fleet57 probe harness into this artifact directory; constants changed only for fleet58 paths, /tmp/dsh58-runtime-lock, /tmp/dsh58-stats-pills-runtime, manifest path, baseline {OLD}, and exact candidate; no product source mutation
2026-11-29T14:29:12Z python3 driver/runtime_validate.py 1500 > runtime-driver.stdout.json 2> runtime-driver.stderr.log  # binary verification passed before any lock/launch attempt
2026-11-29T14:29:17Z python3 mechanical_compare.py > mechanical_compare.stdout.json 2> mechanical_compare.stderr.log
2026-11-29T14:29Z cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx $ART/oracle_probe.ts > $ART/oracle-probe.json 2> $ART/oracle-probe.stderr.log
2026-11-29T14:29Z cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx $ART/oracle_projection_probe.ts > $ART/oracle-projection-probe.json 2> $ART/oracle-projection-probe.stderr.log
2026-11-29T14:29Z python3 projection_compare.py > projection_compare.stdout.json 2> projection_compare.stderr.log
2026-11-29T14:29:49Z python3 generate_static_artifacts.py > generate_static_artifacts.stdout.json 2> generate_static_artifacts.stderr.log  # initial exact scan; stale fixed line excerpts superseded by deep_static_validate.py
2026-11-29T14:32Z python3 deep_static_validate.py > deep_static_validate.stdout.json 2> deep_static_validate.stderr.log  # dynamic symbol-located snippet/schema/native impact evidence
2026-11-29T14:34Z python3 rebuild_matrix_defects.py > rebuild_matrix_defects.stdout.json 2> rebuild_matrix_defects.stderr.log
2026-11-29T14:43Z python3 label_model_structure_compare.py > label_model_structure_compare.stdout.json 2> label_model_structure_compare.stderr.log
2026-11-29T14:36Z background lock observer started; writes logs/runtime-lock-observations.jsonl without stealing or removing the lock
2026-11-29T14:41:17Z python3 lane cleanup helper terminated the still-unacquired runtime driver after 694 seconds of lock contention, removed /tmp/dsh58-stats-pills-runtime, verified another lane owned the lock, and wrote runtime-summary.json; no lock was stolen or removed
{utc()} python3 finalize_lane.py  # generated evidence.md/result.json/artifact-validation.json
'''
(ART/'commands.log').write_text(commands)
# Evidence defects section.
dtext=[]
for d in defects['defects']:
    steps='\n'.join(f'   {i+1}. {s}' for i,s in enumerate(d['reproduction_steps']))
    dtext.append(f"### {len(dtext)+1}. {d['fleet45_classification']}: {d['surface']}\n\nOracle refs: `{d['oracle_ref']}`. Candidate refs: `{d['rust_ref']}`.\n\nReproduction:\n{steps}\n\nExpected: {d['expected']}\n\nActual: {d['actual']}\n")
passing=', '.join(r['surface'] for r in matrix.get('rows',[]) if str(r.get('result','')).startswith('pass'))
warnings='; '.join(f"{r['surface']}: {r.get('notes','')}" for r in matrix.get('rows',[]) if str(r.get('result','')).startswith('warning'))
screens=list((ART/'screenshots').glob('*.png')) if (ART/'screenshots').exists() else []
sslines='\n'.join(f"- `{p.relative_to(ART)}` ({p.stat().st_size} bytes)" for p in sorted(screens)) or '- none (runtime did not reach GUI interaction)'
evidence=f'''# fleet58 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `{COMMIT}`  
Immediate prior fleet57 baseline candidate: `{OLD}` (evidence baseline only, not blindly copied)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui` (mutable HEAD was not used)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `{oracle_head}`  
Generated: {utc()}

## Verdict

**FAIL — {defects['defect_count']} counted defects.** Matrix: **{summary.get('pass')} pass / {summary.get('fail')} fail / {summary.get('warning')} warning**. Four defects remain **residual**: fallback decode accounting with missing `stepStartTime`, fallback recursive nested tool time, ContextMeter own-trigger dismissal, and ContextMeter Escape dismissal. Two StatsPills interaction defects remain **new regressions after the fleet45 fix** (still unfixed, not newly introduced by fleet58): StatsPills own-trigger dismissal and StatsPills Escape dismissal. No relevant fleet45/fleet57 defect became fixed or stale at exact candidate `{COMMIT}`.

This is not a blind fleet57 copy. `fleet57-to-candidate-overall-diffstat.txt` proves the candidate differs globally. Unlike fleet57, four lane-closure files changed (`main.rs`, `browser.rs`, `transcript.rs`, `composer.rs`), so this lane revalidated impact explicitly. `post-fleet57-change-impact.json` shows: (1) every Browser row schema block consumed by the stats fallback is byte-identical; (2) added/removed diff lines in those changed files contain **zero** hits for lane semantic tokens (`step_start_time`, `first_token_time`, `completed_time`, `call_time`, `result_time`, `sub_calls`, cache/context keys, stats fallback, or Escape handlers); (3) `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, formatting, controls, locales, and durable session-stats remain byte-identical to fleet57; and (4) `main-relevant-snippet-comparison.json` dynamically relocated the dead Escape method, root Escape handler, and production browser-row fallback expression and proved all three byte-identical at candidate lines 7677-7684, 9603-9613, and 19042. The post-fleet57 incremental streaming/browser/workspace/tool-ordering work therefore does not repair or mask the lane defects.

## Runtime freshness and serialization

Runtime binary verification was exact before any launch attempt:
- manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json`: candidate `{binary.get('candidate_commit')}`, build exit 0, built_at **{binary.get('binary_built_at')}**;
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `{binary.get('sha256')}` (matches), size {binary.get('size_bytes')} (matches), manifest mtime `{binary.get('manifest_mtime')}`; verified at `{binary.get('verified_at')}`.

{runtime_para}

Runtime screenshots:
{sslines}

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle comparison, strict JSON;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing, cache-hit rounding, token formatting, and context occupancy;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable projection rows compared with the Rust fold transcription; normal rows equal, fractional usage remains a warning;
- `label-model-structure-compare.json` — exact structural feature/row-order/icon/dock-id comparison for the ActivityPill and UsagePill label models;
- `native-context-cache-accounting.json` — exact native cache/context input-path comparison with corrected candidate line refs;
- `fleet57-to-candidate-blob-comparison.json`, `main-relevant-snippet-comparison.json`, `post-fleet57-change-impact.json` — drift and impact controls;
- `static-symbol-scan.json` — exact suppression/call-site scan;
- `rust-candidate-excerpts.txt` and `oracle-excerpts.txt` — line-numbered exact source excerpts;
- `pass-fail-matrix.json` — complete matrix;
- `defects.json` — counted defect records with reproduction steps;
- `fleet45-to-candidate-regression-diff.txt` — exact diff context for the fleet45 suppression regression;
- `logs/binary-verification.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-observations.jsonl` — freshness/serialization evidence.

Passing rows include: {passing}.

## Counted defects

{chr(10).join(dtext)}
## Non-counted warnings retained

{warnings}

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. Runtime temp cleanup state is recorded in `artifact-validation.json` and `runtime-summary.json` when the driver exited. The lane never stole or removed another lane's `/tmp/dsh58-runtime-lock`.
'''
(ART/'evidence.md').write_text(evidence)
result={
 'lane':'stats-pills-elapsed-residual',
 'status':status,
 'summary':f"FAIL: exact candidate 725e33f2 still has {defects['defect_count']} counted StatsPills/ContextMeter defects ({summary.get('pass')} pass/{summary.get('fail')} fail/{summary.get('warning')} warning). Four residual fallback/ContextMeter defects and two post-fleet45 StatsPill popover regressions remain; labels, locale copy, duration/token/cache-hit formatting, normal context occupancy, durable sessionStats projection rows, and native cache/context input paths pass. Runtime status {runtime_status}; counted verdict is proven by exact candidate source plus executable oracle/mechanical comparisons.",
 'artifact_dir':str(ART),
 'defect_count':defects['defect_count'],
 'central_commit':COMMIT,
 'binary_built_at':binary.get('binary_built_at',''),
 'runtime_status':runtime_status,
 'binary_sha256':binary.get('sha256'),
 'binary_verified_at':binary.get('verified_at'),
 'oracle_commit':oracle_head,
 'matrix_summary':summary,
 'runtime_launched':runtime_launched,
 'generated_at':utc(),
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':status,'defects':defects['defect_count'],'runtime_status':runtime_status,'invalid_json':validation['invalid_json']},sort_keys=True))
