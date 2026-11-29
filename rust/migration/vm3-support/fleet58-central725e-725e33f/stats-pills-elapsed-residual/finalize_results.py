#!/usr/bin/env python3
"""Finalize lane evidence/result after the runtime lock attempt exits."""
import json, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path(__file__).resolve().parent
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
OLD='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE=subprocess.check_output(['git','-C','/Users/devin/repos/deepseek-harness','rev-parse','HEAD'],text=True).strip()
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(p,default=None):
    try:return json.loads((ART/p).read_text())
    except FileNotFoundError:return default
mech=load('mechanical_compare.json')
matrix=load('pass-fail-matrix.json')
defects=load('defects.json')
blob=load('fleet57-to-candidate-blob-comparison.json')
binary=load('logs/binary-verification-detail.json')
runtime=load('runtime-summary.json',{})
scan=load('static-symbol-scan.json')
proj=load('projection_compare.json')
summary=matrix['summary']
runtime_status=runtime.get('status','blocked-runtime-lock-no-summary')
launched=bool(runtime.get('launched_at'))
# Refresh artifact validation after every JSON exists.
validation={'generated_at':utc(),'json_files':[],'invalid_json':[]}
for p in sorted(ART.glob('*.json'))+sorted((ART/'logs').glob('*.json')):
    if p.name=='artifact-validation.json': continue
    try:
        json.loads(p.read_text()); validation['json_files'].append(str(p.relative_to(ART)))
    except Exception as e: validation['invalid_json'].append({'file':str(p.relative_to(ART)),'error':str(e)})
validation['runtime_temp_exists']=Path('/tmp/dsh58-stats-pills-runtime').exists()
validation['runtime_lock_exists']=Path('/tmp/dsh58-runtime-lock').exists()
validation['artifact_scope']='small JSON/text/screenshots/logs only; no binaries, node_modules, target dirs, payload caches, or extraction trees'
(ART/'artifact-validation.json').write_text(json.dumps(validation,indent=2)+'\n')

commands=f'''# Exact command/evidence log for fleet58 stats-pills-elapsed-residual
# All Rust source inspection used git show {COMMIT}:<path>; the mutable parent checkout was never switched or edited.
2026-11-29T13:45:45Z mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stats-pills-elapsed-residual
2026-11-29T13:45:50Z python3 - <<'PY'  # read /Users/devin/dsh-fleet58-runtime/build-manifest.json; candidate_commit {COMMIT}, build_exit 0, built_at 2026-11-29T13:44:49.602918+00:00
2026-11-29T13:45:55Z shasum -a 256 /tmp/dshcentralrel-target/release/dsh /tmp/dshcentralrel-target/release/dsh-gpui; stat -f '%N %m %Sm %z' ...  # paths initially corrected to release/ before binary verification
2026-11-29T13:45:58Z cp/adapt lane-local fleet57 probe harness into this artifact directory; constants changed only for fleet58 paths, /tmp/dsh58-runtime-lock, /tmp/dsh58-stats-pills-runtime, manifest path, and exact candidate; no product source mutation
2026-11-29T13:46:05Z cd /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/stats-pills-elapsed-residual && python3 mechanical_compare.py > mechanical_compare.stdout.json 2> mechanical_compare.stderr.log
2026-11-29T13:46:10Z cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx $ART/oracle_probe.ts > $ART/oracle-probe.json 2> $ART/oracle-probe.stderr.log
2026-11-29T13:46:10Z cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx $ART/oracle_projection_probe.ts > $ART/oracle-projection-probe.json 2> $ART/oracle-projection-probe.stderr.log
2026-11-29T13:46:10Z python3 projection_compare.py > projection_compare.stdout.json 2> projection_compare.stderr.log
2026-11-29T13:46:28Z python3 driver/runtime_validate.py 600 > runtime-driver.stdout.json 2> runtime-driver.stderr.log  # binary verification passed before any lock/launch attempt
2026-11-29T13:48:10Z python3 generate_static_artifacts.py > generate_static_artifacts.stdout.json 2> generate_static_artifacts.stderr.log  # exact git-show blob/snippet/symbol/oracle/native comparisons
2026-11-29T13:49:01Z python3 - <<'PY'  # wrote logs/binary-verification-detail.json; dsh-gpui sha256 7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0, size 60595840, exact candidate
2026-11-29T13:49:20Z git diff 4265dcaee0524760e053106a80a1dab890e3831f 725e33f29b3c3e336fa9aade145c7de68d95701b --stat  # saved as fleet57-to-candidate-overall-diffstat.txt by generator
2026-11-29T13:50:30Z python3 post-fleet57 impact inspection; wrote post-fleet57-change-impact.json proving Web browser_transcript changes do not reach native GPUI StatsPills fallback
2026-11-29T13:52:09Z observed /tmp/dsh58-runtime-lock owner transitions recorded in logs/runtime-lock-observations.jsonl; no lock stealing or removal by this lane
{utc()} python3 finalize_results.py  # wrote evidence.md, result.json, refreshed artifact-validation.json
'''
(ART/'commands.log').write_text(commands)

binsec='Runtime binary verification was exact before any launch attempt:\n'
if binary:
    gp=binary['binaries']['dsh-gpui']
    binsec+=f"- manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json`: candidate `{binary['manifest_candidate_commit']}`, build exit {binary['build_exit']}, built_at **{binary['manifest_built_at']}**;\n"
    binsec+=f"- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `{gp['sha256']}` (matches), size {gp['size']:,} (matches), file mtime `{gp['mtime_iso']}`, manifest mtime `{gp['manifest_mtime']}`; verified again at `{binary['generated_at']}`.\n"
else:
    binsec+='- binary detail artifact missing; see logs/binary-verification.json.\n'
if launched:
    runtime_text=f"Runtime launched at `{runtime.get('launched_at')}` with pid `{runtime.get('pid')}`; backend_ready={runtime.get('backend_ready')}; interaction_completed_at=`{runtime.get('interaction_completed_at')}`. Screenshots: "+', '.join(s['file'] for s in runtime.get('screenshots',[]))
else:
    runtime_text=("Runtime GUI interaction was **blocked by serialized fleet58 lock contention**, not negative product evidence. "
      "The driver verified the exact binary and seeded only `/tmp` state before waiting; it never launched dsh/dsh-gpui unless `runtime-summary.json` says otherwise. "
      "Observed owners included file-rwe-tools-residual, commands-compact-export-feedback-residual, and memory-payload-node-attribution (`logs/runtime-lock-observations.jsonl`). "
      "No lock was stolen or removed by this lane. Because the lane dependency closure is byte-identical to fleet57 and the oracle checkout is unchanged, the exact static/mechanical evidence is sufficient for the counted verdict; runtime would have been confirmation only.")

passing=', '.join(r['surface'] for r in matrix['rows'] if str(r['result']).startswith('pass'))
warnings='; '.join(f"{r['surface']}: {r['notes']}" for r in matrix['rows'] if str(r['result']).startswith('warning'))
evidence=f'''# fleet58 stats-pills-elapsed-residual evidence

Lane: `stats-pills-elapsed-residual`  
Exact central candidate: `{COMMIT}`  
Prior fleet57 baseline candidate: `{OLD}` (evidence baseline only, not blindly copied)  
Rust clone inspected read-only through `git show`: `/Users/devin/repos/deepseek-harness-gpui`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at clean commit `{ORACLE}`  
Generated: {utc()}

## Verdict

**FAIL — {defects['defect_count']} counted defects.** Matrix: **{summary['pass']} pass / {summary['fail']} fail / {summary['warning']} warning**. Four defects remain **residual**: fallback decode accounting with missing `stepStartTime`, fallback recursive nested tool time, ContextMeter own-trigger dismissal, and ContextMeter Escape dismissal. Two StatsPills interaction defects remain **new regressions after the fleet45 fix** (still unfixed, not newly introduced by fleet58): StatsPills own-trigger dismissal and StatsPills Escape dismissal. No relevant fleet45/fleet57 defect became fixed or stale at exact candidate `{COMMIT}`.

This is mechanically not a blind fleet57 copy. `fleet57-to-candidate-overall-diffstat.txt` proves the candidate differs from fleet57 in post-fleet57 central work. However `fleet57-to-candidate-blob-comparison.json` proves every file in this lane's native GPUI dependency closure is byte-identical: `stats_pills.rs`, `context_meter.rs`, `input_bar.rs`, `main.rs`, `browser.rs`, `leptos.rs`, `transcript.rs`, `controls.rs`, `format.rs`, generated locales, durable `session-stats`, and native cache/context accounting files. `main-relevant-snippet-comparison.json` proves the dead Escape method, root Escape handler, and production browser-row fallback snippets are byte-identical at the same lines. `post-fleet57-change-impact.json` specifically checks the post-fleet57 Web failed-turn/context-error ordering change: it affects `ui-core` `BrowserChatRow` consumed by `rust/crates/client/web`, while native StatsPills consumes `crate::browser::BrowserTranscriptRow` (`stats_pills.rs:24`, defined in byte-identical `ui-chat/src/browser.rs:435`), so it does not alter this lane.

## Runtime freshness and serialization

{binsec}
Runtime status: **{runtime_status}**. {runtime_text}

## Machine artifacts

- `mechanical_compare.json` — exact candidate/oracle comparison, strict JSON;
- `oracle-probe.json` — executable TypeScript oracle outputs for assistant timing, cache-hit rounding, token formatting, and context occupancy;
- `oracle-projection-probe.json` + `projection_compare.json` — executable oracle durable projection rows compared with the Rust fold transcription; normal rows equal, fractional usage remains a warning;
- `native-context-cache-accounting.json` — exact native cache/context input-path comparison;
- `fleet57-to-candidate-blob-comparison.json`, `main-relevant-snippet-comparison.json`, `post-fleet57-change-impact.json` — drift and impact controls;
- `static-symbol-scan.json` — exact suppression/call-site scan;
- `rust-candidate-excerpts.txt` and `oracle-excerpts.txt` — line-numbered exact source excerpts;
- `pass-fail-matrix.json` — complete matrix;
- `defects.json` — counted defect records with reproduction steps;
- `fleet45-to-candidate-regression-diff.txt` — exact diff context for the fleet45 suppression regression;
- `logs/binary-verification*.json`, `logs/runtime-actions.jsonl`, `logs/runtime-lock-observations.jsonl` — freshness/serialization evidence.

Passing rows include: {passing}.

## Counted defects

### 1. Residual: browser-row fallback drops decode accounting inputs when `stepStartTime` is absent

Oracle refs: `packages/client/ui-chat/src/client/contract/turn-metrics.ts:34-42` computes decode from `firstTokenTime` alone; `packages/client/ui-chat/src/client/chat/StatsPills.tsx:73-81` merges that accounting. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:219-228` nests decode inside `(step_start_time, first_token_time)` and production fallback selects the browser-row implementation at `rust/apps/dsh-gpui/src/main.rs:18841-18844`.

Reproduction: make durable `sessionStats` unavailable; use a settled assistant browser row with `stepStartTime=null`, `firstTokenTime=1800`, `completedTime=4800`, `outputTokens=60`. Expected oracle result is `decodeMs=3000, outputTokens=60` (`oracle-probe.json`); candidate fallback yields `decodeMs=0, decodeTokens=0` (`mechanical_compare.json`).

### 2. Residual: browser-row fallback recursively counts nested tool time

Oracle ref: `packages/client/ui-chat/src/client/chat/StatsPills.tsx:62-65` counts only direct compatibility `tool-result` nodes. Candidate refs: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs:197-205` recursively walks `sub_calls`, and line 232 adds that recursive total for every browser tool row.

Reproduction: force the browser-row fallback; use root call 4000→7000 with nested child 5000→5500. Expected oracle tool time is 3000 ms; candidate computes 3500 ms (`mechanical_compare.json`).

### 3. New regression after fleet45 fix, still unfixed: StatsPill popover does not stay closed after its own trigger is pressed

Oracle refs: `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31` treats the trigger as inside the root, while `packages/client/ui-chat/src/client/chat/StatsPills.tsx:206-218` toggles the open state on the trigger. Candidate refs: `stats_pills.rs:564-575` plain-toggle reducer, `stats_pills.rs:703` panel-only outside close, and `stats_pills.rs:786` plain trigger toggle.

Exact candidate scan finds zero occurrences of `ToggleAt`, `CloseOutside`, `suppressed_toggle`, `click_mouse_down_position`, and `begin_pointer_sequence` (`static-symbol-scan.json`). Thus pointerdown on the trigger is outside the panel, closes the popover, and the following click toggles it open again. Reproduction: open the activity or usage statistics popover, then press the same pill once more. Expected final state: closed. Candidate final state by event ordering: open.

### 4. Residual: ContextMeter popover does not stay closed after its own trigger is pressed

Oracle refs: `useDismissOnOutsidePointer.ts:24-31` and explicit oracle test `packages/client/ui-conversation/tests/context-meter.client.spec.tsx:65-67` (“Clicking the trigger again toggles the panel shut”). Candidate refs: `context_meter.rs:324` plain trigger Toggle and `context_meter.rs:479` panel-only `on_mouse_down_out` Close.

The same capture-close/click-reopen ordering applies. Reproduction: open the ContextMeter popover, then press the same context trigger once more. Expected final state: closed. Candidate final state by event ordering: open.

### 5. New regression after fleet45 fix, still unfixed: StatsPill Escape close is trigger-local only after focus leaves the pill

Oracle ref: `packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-51` installs a document-level `keydown` listener while open and closes on every Escape. Candidate refs: dead method `rust/apps/dsh-gpui/src/main.rs:7638-7645`, root Escape handler `main.rs:9564-9574` closing only drawer surfaces, trigger-local handler `stats_pills.rs:787-790`, root registration not referencing the dead method.

Exact grep evidence: `close_stats_popover_on_escape` occurs only at its definition ({scan['close_stats_popover_on_escape_lines']}), while `escape_key_down` occurs at its definition and root registration. Reproduction: open an interactive stats dialog, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: no document-level close path exists, so it remains open.

### 6. Residual: ContextMeter Escape close is trigger-local only

Oracle ref: `packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:73-80` installs a document-level Escape listener while open. Candidate refs: trigger-local `context_meter.rs:325-328` and InputBar reducer `input_bar.rs:1195-1203`, with no global ContextMeter Escape path; the dead shell stats method does not handle `context_meter` and is never invoked.

Reproduction: open the ContextMeter popover, press Tab to move focus away without pointer dismissal, then press Escape. Expected: closed. Candidate: remains open.

## Non-counted warnings retained

{warnings}

Additional informational out-of-lane warning: `native-context-cache-accounting.json` records that `request/context` drops `systemPromptUpdate`; this does not affect ContextMeter occupancy because the occupancy consumer uses provider/model/contextWindow only.

## Artifact integrity / cleanup

No product source was edited; no branch was switched; no commit/push/PR occurred. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into artifacts. Runtime temp cleanup state is recorded in `artifact-validation.json` and `runtime-summary.json` when the driver exited. The lane never stole or removed another lane's `/tmp/dsh58-runtime-lock`.
'''
(ART/'evidence.md').write_text(evidence)

status='fail'
sumtxt=(f"FAIL: exact candidate 725e33f2 still has {defects['defect_count']} counted StatsPills/ContextMeter defects "
        f"({summary['pass']} pass/{summary['fail']} fail/{summary['warning']} warning). Four residual fallback/ContextMeter defects and two post-fleet45 StatsPill popover regressions remain; "
        "labels, locale copy, duration/token/cache-hit formatting, normal context occupancy, durable sessionStats projection rows, and native cache/context input paths pass. "
        f"Runtime status {runtime_status}; counted verdict is proven by exact candidate source plus executable oracle/mechanical comparisons.")
result={
 'lane':'stats-pills-elapsed-residual',
 'status':status,
 'summary':sumtxt,
 'artifact_dir':str(ART),
 'defect_count':defects['defect_count'],
 'central_commit':COMMIT,
 'binary_built_at':(binary or {}).get('manifest_built_at',''),
 'runtime_status':runtime_status,
 'binary_sha256':((binary or {}).get('binaries',{}).get('dsh-gpui',{}) or {}).get('sha256'),
 'binary_verified_at':(binary or {}).get('generated_at'),
 'oracle_commit':ORACLE,
 'matrix_summary':summary,
 'runtime_launched':launched,
 'generated_at':utc(),
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':status,'defect_count':defects['defect_count'],'runtime_status':runtime_status,'matrix':summary}))
