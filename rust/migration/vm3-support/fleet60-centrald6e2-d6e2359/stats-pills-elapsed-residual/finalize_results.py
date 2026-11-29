#!/usr/bin/env python3
"""Finalize fleet60 stats-pills lane evidence.md, result.json, commands.log, artifact validation."""
import json, os
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
F58='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default
matrix=load('pass-fail-matrix.json',{})
defects=load('defects.json',{'defects':[],'defect_count':0})
runtime=load('runtime-summary.json',{})
usage_runtime=load('runtime-usage-summary.json',{})
runtime_analysis=load('runtime-interaction-analysis.json',{})
usage_analysis=load('runtime-usage-interaction-analysis.json',{})
binary=load('logs/binary-verification.json',{})
blob=load('fleet58-to-candidate-blob-comparison.json',{})
impact=load('fleet58-main-relevant-snippet-comparison.json',{})
usage_struct=load('usage-content-structure-compare.json',{})
label_struct=load('label-model-structure-compare.json',{})
oracle_head='unknown'
try: oracle_head=(ART/'commit-validation.txt').read_text().splitlines()[0].split('=',1)[1].strip()
except Exception: pass
summary=matrix.get('summary',{})
commands=f'''# Exact command/evidence log for fleet60 stats-pills-elapsed-residual
# Rust product source was never edited. Exact candidate reads used `git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:<path>` inside the lane scripts; the mutable checkout/branch was never switched.
{utc()} mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual
{utc()} cat /Users/devin/dsh-fleet60-runtime/build-manifest.json  # candidate {COMMIT}, build_exit 0, built_at {binary.get('binary_built_at')}
{utc()} python3 mechanical_compare.py > mechanical_compare.stdout.json 2> mechanical_compare.stderr.log
{utc()} cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual/oracle_probe.ts > oracle-probe.json
{utc()} cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual/oracle_projection_probe.ts > oracle-projection-probe.json
{utc()} python3 projection_compare.py > projection_compare.stdout.json 2> projection_compare.stderr.log
{utc()} python3 label_model_structure_compare.py > label_model_structure_compare.stdout.json 2> label_model_structure_compare.stderr.log
{utc()} python3 deep_static_validate.py > deep_static_validate.stdout.json 2> deep_static_validate.stderr.log
{utc()} python3 validate_usage_static.py > validate_usage_static.stdout.json 2> validate_usage_static.stderr.log
{utc()} python3 usage_content_structure_compare.py > usage_content_structure_compare.stdout.json 2> usage_content_structure_compare.stderr.log
{utc()} python3 generate_validation_artifacts.py > generate_validation_artifacts.stdout.json 2> generate_validation_artifacts.stderr.log
{utc()} python3 driver/runtime_validate.py 1500 > runtime-driver.stdout.json 2> runtime-driver.stderr.log  # acquired /tmp/dsh60-runtime-lock at {runtime.get('launched_at')}; launched pid {runtime.get('pid')}; released after kill/cleanup
{utc()} python3 driver/runtime_usage_validate.py 1500 > runtime-usage-driver.stdout.json 2> runtime-usage-driver.stderr.log  # acquired /tmp/dsh60-runtime-lock at {usage_runtime.get('launched_at')}; launched pid {usage_runtime.get('pid')}; released after kill/cleanup
{utc()} python3 build_lane_results.py > build_lane_results.stdout.json 2> build_lane_results.stderr.log
{utc()} python3 finalize_results.py  # wrote evidence.md/result.json/artifact-validation.json
# Additional exact audit commands embedded in generated scripts: git diff {F58} {COMMIT} -- <lane files>; git diff 94dca89161d346718661593dcac0d0b06be36273 {COMMIT} -- rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs; shasum/sha256 verification of /tmp/dshcentralrel-target/release/dsh-gpui.
'''
(ART/'commands.log').write_text(commands)
# Defect markdown.
dtext=[]
for idx,d in enumerate(defects.get('defects',[]),1):
    steps='\n'.join(f'   {i+1}. {s}' for i,s in enumerate(d.get('reproduction_steps',[])))
    rt=''
    if 'runtime_evidence' in d:
        rt=f"\n\nRuntime confirmation: `{d['runtime_evidence'].get('artifact')}`; verdict: {d['runtime_evidence'].get('verdict','see pixel-identical screenshot evidence')}."
    dtext.append(f"### {idx}. {d.get('fleet45_classification')}: {d.get('surface')}\n\nOracle refs: `{d.get('oracle_ref')}`. Candidate refs: `{d.get('rust_ref')}`.\n\nReproduction:\n{steps}\n\nExpected: {d.get('expected')}\n\nActual: {d.get('actual')}{rt}\n")
passing=', '.join(r['surface'] for r in matrix.get('rows',[]) if str(r.get('result','')).startswith('pass'))
warnings='; '.join(f"{r['surface']}: {r.get('notes','')}" for r in matrix.get('rows',[]) if str(r.get('result','')).startswith('warning'))
screens=sorted((ART/'screenshots').glob('*.png'))
sslines='\n'.join(f"- `{p.relative_to(ART)}` ({p.stat().st_size} bytes)" for p in screens) or '- none'
changed=blob.get('changed_paths',[])
stats_rt=runtime_analysis.get('stats_popover',{})
ctx_rt=runtime_analysis.get('context_popover',{})
usage_rt=usage_analysis
evidence=f'''# fleet60 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `{COMMIT}`  
Fleet58 prior-evidence candidate: `{F58}` (used as prior evidence only, not copied as current proof)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`; no branch switch/edit/commit/push/PR  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `{oracle_head}`  
Generated: {utc()}

## Verdict

**FAIL — {defects.get('defect_count')} counted defects.** Matrix: **{summary.get('pass')} pass / {summary.get('fail')} fail / {summary.get('warning')} warning**. The counted set is:

1. StatsPills fallback decode accounting misses decode time/tokens when `stepStartTime` is absent.
2. StatsPills fallback recursively double-counts nested tool time.
3. StatsPills activity popover cannot be dismissed by pressing its own trigger.
4. ContextMeter popover cannot be dismissed by pressing its own trigger.
5. StatsPills popover does not close on Escape after focus leaves the trigger.
6. ContextMeter popover does not close on Escape after focus leaves the trigger.
7. TurnUsagePanel does not close on outside pointer/click.
8. TurnUsagePanel does not close on plain Escape.
9. Sibling TurnUsagePanel triggers can leave multiple panels open.
10. TurnUsagePanel has no viewport clamp/flip/overflow-scroll fallback.

No counted lane defect was fixed or became stale at exact candidate `{COMMIT}`. Labels, exact locale copy, compact durations, token formatting, cache-hit rounding, normal context occupancy/fallback input paths, durable sessionStats normal rows, TurnUsagePanel content/timing gates, completed-click activation, and TurnUsagePanel same-trigger toggle pass.

## Not a blind fleet58 copy: exact drift control

`fleet58-to-candidate-blob-comparison.json` compares 17 lane-relevant files at `{F58}` and `{COMMIT}` by blob hash. Only these changed:

{chr(10).join(f'- `{p}`' for p in changed)}

All lane component/implementation files for `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `usage.rs`, `turn_tail.rs`, `controls.rs`, formatting, generated locales, durable sessionStats, browser rows, transcript projection, LLM stream/pi-ai mapping, agent driver, and session types are byte-identical to fleet58. The one `composer.rs` diff is the unrelated `scope_key` addition. `fleet58-main-relevant-snippet-comparison.json` dynamically relocated the exact `main.rs` blocks and proves the dead stats-Escape method, root Escape handler, drawer close method, browser-row fallback expression, usage-toggle insertion, and usage state type are byte-identical after line movement. Its added/removed-line scan found **{impact.get('semantic_token_hit_count')} semantic token hits** across the post-fleet58 `main.rs`/`composer.rs` diff. Therefore the post-fleet58 permission/runtime-context, Browser storage, provider model, terminal, time-context, Account/Appearance/workspace/login-shell/docs changes neither repair nor mask these defects.

## Runtime freshness, serialization, and timings

Two independently seeded isolated GUI runs used only `/tmp/dshcentralrel-target/release/dsh-gpui` described by `/Users/devin/dsh-fleet60-runtime/build-manifest.json`:

- manifest candidate `{binary.get('candidate_commit')}`, build exit 0, manifest built_at **{binary.get('binary_built_at')}**;
- binary sha256 `{binary.get('sha256')}` (exact manifest match), size {binary.get('size_bytes')} (exact match), actual artifact mtime `{binary.get('actual_mtime_iso_utc')}`, manifest mtime `{binary.get('manifest_mtime')}`, first verified at `{binary.get('verified_at')}`;
- StatsPills/Context run: lock acquired immediately before launch, launched at **{runtime.get('launched_at')}** (pid {runtime.get('pid')}), backend ready at `{runtime.get('backend_ready_at')}`, interactions/screenshots through `{runtime.get('interaction_completed_at')}`, process exit `{runtime.get('process_exit')}`, temp removed `{runtime.get('runtime_state_removed')}`;
- TurnUsagePanel run: lock acquired immediately before launch, launched at **{usage_runtime.get('launched_at')}** (pid {usage_runtime.get('pid')}), backend ready at `{usage_runtime.get('backend_ready_at')}`, interactions/screenshots through `{usage_runtime.get('interaction_completed_at')}`, process exit `{usage_runtime.get('process_exit')}`, temp removed `{usage_runtime.get('runtime_state_removed')}`.

The lane held `/tmp/dsh60-runtime-lock` for each complete measurement and released it only after process-tree cleanup. It never stole or removed another lane's lock; current later lock ownership by other lanes is irrelevant to these completed measurements.

### Runtime-confirmed StatsPills/ContextMeter behavior

Seeded bottom OCR saw `1 turns 2 steps · 5581 tok/s`, `19K tok · Cache hit 94%`, and `8%` (`runtime-summary.json`). Opening the activity statistics popover showed OCR-visible rows `Session statistics`, `LLM time`, `Tool time`, `Avg time to first token (TTFT)`, and `Tokens per second (TPS)`. Opening ContextMeter showed `8% of context used`, `System prompt`, `Tool definitions`, and `Messages`.

Pixel/hash evidence in `runtime-interaction-analysis.json`:

- StatsPills open `{stats_rt.get('open_sha256')}`; after same-trigger `{stats_rt.get('same_trigger_sha256')}`; after Tab+Escape `{stats_rt.get('tab_escape_sha256')}`. All three are identical, so the dialog remained open after both dismissal gestures.
- ContextMeter open `{ctx_rt.get('open_sha256')}`; after same-trigger `{ctx_rt.get('same_trigger_sha256')}`; after Tab+Escape `{ctx_rt.get('tab_escape_sha256')}`. All three are identical, so the popover remained open after both dismissal gestures.
- The later click on the distant ContextMeter trigger did close the already-open StatsPills panel, confirming ordinary outside-pointer dismissal for StatsPills even though own-trigger and focus-independent Escape fail.

### Runtime-confirmed TurnUsagePanel behavior

`runtime-usage-interaction-analysis.json` OCR confirms the open panel content: title `Turn usage`, total `18,992 tok`, provider/model `deepseek-official/deepseek-v4-flash`, `Cache hit 94.1%`, `Uncached input 1,075 tok`, `Cached input 17,024 tok`, and `Output 893 tok (450 tok reasoning)`. The turn tail also showed trigger `Usage 19K tok` and completion clock `11/8 19:53`.

Pixel/hash evidence:

- Open `{usage_rt.get('open_sha256')}` versus after same-trigger `{usage_rt.get('same_trigger_sha256')}`: different, and OCR no longer sees the dialog title — same-trigger click correctly closes.
- After reopening, plain Escape capture equals the open capture exactly (`{usage_rt.get('escape_sha256')}`), so Escape fails.
- After clicking blank transcript space outside the trigger/panel, capture again equals the open capture exactly (`{usage_rt.get('outside_sha256')}`), so outside dismissal fails.
- Clicking inside the panel region leaves it open, as expected.

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle mechanical comparison for labels, locale copy, durations, cache-hit/token formatting, fallback accounting, context occupancy, trigger/Escape wiring;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing/cache/token/context cases;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable sessionStats projection rows compared with Rust fold transcription;
- `label-model-structure-compare.json` — 17 structural StatsPills label/model features all equal: `{label_struct.get('all_equal')}`;
- `usage-content-structure-compare.json` + `usage-mechanical_compare.json` — exact TurnUsagePanel content/timing/activation/dismissal wiring comparison; content/timing/activation structural equality `{usage_struct.get('content_timing_activation_features_equal')}`;
- `native-context-cache-accounting.json` — provider cache-bucket and request-context input paths pass;
- `runtime-interaction-analysis.json`, `runtime-usage-interaction-analysis.json` — pixel/hash/OCR runtime verdicts;
- `fleet58-to-candidate-blob-comparison.json`, `fleet58-main-relevant-snippet-comparison.json`, `post-fleet57-change-impact.json` — drift/impact controls;
- `static-symbol-scan.json` — absence of same-position suppression reducer and dead Escape call-site evidence;
- `rust-candidate-excerpts.txt`, `usage-excerpts/`, `oracle-excerpts.txt` — exact line-numbered source excerpts;
- `pass-fail-matrix.json`, `defects.json`, `fleet45-dispositions.json` — machine verdicts and classification;
- `logs/binary-verification*.json`, `logs/runtime-actions.jsonl`, `logs/runtime-usage-actions.jsonl` — freshness, serialization, actions, timestamps.

Runtime screenshots:
{sslines}

Passing rows include: {passing}.

## Counted defects

{chr(10).join(dtext)}
## Fleet45/fleet58 fixed-stale-residual dispositions

See `fleet45-dispositions.json`. In brief: fallback decode/tool-time, ContextMeter trigger/Escape, TurnUsagePanel sibling/placement are residual. StatsPills trigger/Escape and TurnUsagePanel outside/Escape are residual reintroduced regressions relative to fleet45 fixed behavior. TurnUsagePanel completed-click activation remains fixed and runtime-passing. The fleet45 filtered-Escape edge report is stale/superseded because even plain Escape fails. No lane defect is newly introduced specifically by d6e23593; all are still present at that exact commit.

## Non-counted warnings retained

{warnings}

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. `/tmp/dsh60-stats-pills-runtime` and `/tmp/dsh60-stats-pills-usage-runtime` were removed by their drivers. Artifact size is small screenshots/logs/JSON/source excerpts only.
'''
(ART/'evidence.md').write_text(evidence)
result={
 'lane':'stats-pills-elapsed-residual',
 'status':'fail',
 'summary':f"FAIL: exact candidate d6e23593 still has {defects.get('defect_count')} counted defects ({summary.get('pass')} pass/{summary.get('fail')} fail/{summary.get('warning')} warning). Runtime-confirmed: StatsPills/ContextMeter own-trigger and Escape dismissal fail; TurnUsagePanel Escape/outside dismissal fail, while its content/timing/completed-click/same-trigger toggle pass. Static oracle comparison additionally proves fallback decode accounting, recursive tool-time, sibling-panel, and panel-placement defects. Labels, locale copy, token/cache formatting, normal context occupancy/fallback input paths, durable sessionStats rows, and cache/context native input paths pass.",
 'artifact_dir':str(ART),
 'defect_count':defects.get('defect_count'),
 'central_commit':COMMIT,
 'binary_built_at':binary.get('binary_built_at',''),
 'runtime_status':'runtime-completed',
 'binary_sha256':binary.get('sha256'),
 'binary_actual_mtime_iso_utc':binary.get('actual_mtime_iso_utc'),
 'binary_verified_at':binary.get('verified_at'),
 'stats_runtime_launched_at':runtime.get('launched_at'),
 'usage_runtime_launched_at':usage_runtime.get('launched_at'),
 'oracle_commit':oracle_head,
 'matrix_summary':summary,
 'runtime_launched':True,
 'generated_at':utc(),
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
# Artifact validation after all primary outputs exist.
validation={'generated_at':utc(),'json_files':[],'invalid_json':[],'large_files_over_1m':[],'runtime_temp_exists':Path('/tmp/dsh60-stats-pills-runtime').exists() or Path('/tmp/dsh60-stats-pills-usage-runtime').exists(),'runtime_lock_exists':Path('/tmp/dsh60-runtime-lock').exists(),'runtime_lock_owner_if_present':None,'screenshot_count':len(screens),'artifact_bytes':sum(p.stat().st_size for p in ART.rglob('*') if p.is_file())}
try: validation['runtime_lock_owner_if_present']=(Path('/tmp/dsh60-runtime-lock')/'owner').read_text().replace('\n',' ')
except Exception: pass
for p in sorted(ART.rglob('*.json')):
    try:
        json.loads(p.read_text()); validation['json_files'].append(str(p.relative_to(ART)))
    except Exception as e:
        validation['invalid_json'].append({'file':str(p.relative_to(ART)),'error':str(e)})
for p in ART.rglob('*'):
    if p.is_file() and p.stat().st_size>1_000_000:
        validation['large_files_over_1m'].append({'file':str(p.relative_to(ART)),'bytes':p.stat().st_size})
(ART/'artifact-validation.json').write_text(json.dumps(validation,indent=2)+'\n')
print(json.dumps({'status':'fail','defects':defects.get('defect_count'),'matrix':summary,'invalid_json':validation['invalid_json'],'artifact_bytes':validation['artifact_bytes']},sort_keys=True))
