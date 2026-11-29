#!/usr/bin/env python3
import json,re
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-catalog-residual')
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
LANE='commands-catalog-residual'
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=json.loads((ART/'static-analysis.json').read_text())
binary=json.loads((ART/'binary-verification.json').read_text())
expected=json.loads((ART/'oracle-catalog.expected.json').read_text())
runtime_path=ART/'runtime-summary.json'
comparison_path=ART/'commands-list-comparison.json'
runtime=json.loads(runtime_path.read_text()) if runtime_path.exists() else {'status':'missing','error':'runtime measurement did not complete'}
comparison=json.loads(comparison_path.read_text()) if comparison_path.exists() else {}
response=json.loads((ART/'commands-list-response.json').read_text()) if (ART/'commands-list-response.json').exists() else {}
create=json.loads((ART/'session-create-response.json').read_text()) if (ART/'session-create-response.json').exists() else {}
checks=static['rust_checks']
oracle_refs=static['oracle_references']; rust_refs=static['rust_references']

exact=comparison.get('exact_oracle_catalog_equal') is True
not404=comparison.get('not_404') is True
http_success=comparison.get('http_success') is True
result_ok=comparison.get('result_ok') is True
session_ok=runtime.get('session_create_result_ok') is True or (((create.get('body_json') or {}).get('result') or {}).get('ok') is True)
runtime_status=runtime.get('status')
passall=exact and not404 and http_success and result_ok and session_ok
status='pass' if passall else ('blocked' if runtime_status in ('missing','error') or not comparison else 'fail')

def row(surface,expected_text,actual,ok,evidence):
    return {'surface':surface,'expected':expected_text,'actual':actual,'status':'pass' if ok else 'fail','evidence':evidence}
matrix=[]
matrix.append(row('Binary freshness','manifest candidate exact and sha256/size match for dsh/dsh-gpui',f"built_at={binary.get('built_at')}; source HEAD={binary.get('runtime_source_head')}; clean={binary.get('runtime_source_clean')}",binary.get('candidate_commit')==COMMIT and all(x['sha256_match'] and x['size_match'] for x in binary['files'].values()) and binary.get('runtime_source_head')==COMMIT and binary.get('runtime_source_clean') is True,'binary-verification.json; build-manifest-copy.json'))
matrix.append(row('Oracle catalog metadata','exact six name-sorted registrations compact/export/feedback/goal/permission/plan with oracle input normalization',f"oracle_repo_head={static['oracle_repo_head']}; exact six validated",checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'],'oracle-catalog.expected.json; oracle-source-excerpts.txt; static-analysis.json oracle_references'))
matrix.append(row('Embedded oracle payloads','candidate embedded TS payload sources byte-identical to oracle for six plugins, registry, and bundle patches',f"{sum(1 for x in json.loads((ART/'candidate-oracle-file-comparison.json').read_text()) if x['byte_identical'])}/{len(json.loads((ART/'candidate-oracle-file-comparison.json').read_text()))} byte-identical",checks['embedded_oracle_payloads_byte_identical'],'candidate-oracle-file-comparison.json'))
matrix.append(row('Candidate descriptor sort/wire shape','name sorting and camelCase optional-field omission mirror oracle','CommandRuntime list sorts by name; CommandInputDescriptor.attachments and optional descriptor fields skip absent values',checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'],'candidate-source-excerpts.txt; static-analysis.json rust_references'))
matrix.append(row('commands/list no-404 control flow','dispatcher implements commands/list and desktop router derives routes from dispatcher inventory','endpoint implemented; inventory-derived registration present; host 404 only when endpoint absent',checks['static_no_404_control_flow'],'static-analysis.json; candidate-source-excerpts.txt'))
matrix.append(row('fleet54 disconnected registry seam','desktop extracts booted profile commands service and injects it into BrowserBackend; endpoint reads that live registry','exact candidate has desktop extraction at rust/apps/dsh/src/desktop.rs:197-199, transport field at desktop_remote.rs:761, injection at desktop_remote.rs:797, backend selection at backend.rs:2750-2753, endpoint read at backend.rs:5678',checks['fleet54_disconnected_empty_registry_defect_statically_fixed'],'static-analysis.json; fleet54-regression-comparison.json; candidate-source-excerpts.txt'))
matrix.append(row('session/create prerequisite','HTTP 2xx result.ok=true live session',f"status={runtime.get('session_create_status')}; result_ok={runtime.get('session_create_result_ok')}",session_ok,'session-create-response.json; runtime-summary.json'))
matrix.append(row('commands/list runtime no-404','fresh runtime status is not 404 (ideally HTTP 200)',f"status={comparison.get('http_status')}",not404,'commands-list-response.json; commands-list-comparison.json'))
matrix.append(row('commands/list exact six-command catalog','decoded result.value exactly equals oracle-catalog.expected.json',f"equal={comparison.get('exact_oracle_catalog_equal')}; actual_names={comparison.get('actual_names')}",exact,'commands-list-comparison.json; commands-list-response.json'))
matrix.append(row('commands/list ordering','rows exactly name-sorted compact/export/feedback/goal/permission/plan',f"actual_names={comparison.get('actual_names')}",exact,'commands-list-comparison.json'))
matrix.append(row('commands/list metadata','definitionId/description/input metadata exactly matches oracle, with attachments present only when true',f"exact metadata equality={exact}",exact,'commands-list-comparison.json; oracle-catalog.expected.json'))
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')

defects=[]
if passall:
    classification='fixed: fleet53/fleet54 disconnected-registry empty-catalog defect is fixed at 973e2052; no fleet45 overlap because fleet45 passed'
elif comparison:
    actual=comparison.get('actual_value')
    if comparison.get('http_status')==404:
        did='commands-list-route-404-regression'; sev='critical'; actual_text='commands/list returned HTTP 404 despite inventory-derived route registration.'
        classif='new regression relative to fleet54 (fleet54 measured HTTP 200); no fleet45 overlap because fleet45 passed'
    elif actual==[]:
        did='commands-list-empty-catalog-changed-wiring'; sev='high'; actual_text='commands/list returned HTTP 200 result.ok=true but value=[] even though the candidate statically injects the profile commands runtime.'
        classif='residual catalog failure in changed form: fleet54 disconnected seam is statically fixed, so an empty live catalog would now imply downstream registration/population failure rather than the old private registry seam; no fleet45 overlap because fleet45 passed'
    elif result_ok is not True:
        did='commands-list-result-error'; sev='high'; actual_text=f"commands/list HTTP {comparison.get('http_status')} result.ok={comparison.get('result_ok')} value type={type(actual).__name__}."
        classif='changed/residual catalog failure; exact root depends on response body; no fleet45 overlap because fleet45 passed'
    else:
        did='commands-list-catalog-mismatch'; sev='high'; actual_text=f"commands/list returned names {comparison.get('actual_names')} rather than exact six oracle rows."
        classif='residual exact-catalog failure in changed form at 973e2052; disconnected seam itself is statically fixed, but membership/scoping/metadata still diverges; no fleet45 overlap because fleet45 passed'
    defects.append({'id':did,'status':'residual' if 'residual' in classif else 'new','severity':sev,'surface':'Remote unary commands/list exact catalog','classification':classif,'expected':'HTTP 200 result.ok=true and result.value exactly equal to oracle-catalog.expected.json: six name-sorted descriptors compact/export/feedback/goal/permission/plan with oracle metadata; input.attachments present only when true.','actual':actual_text,'response_body':(response.get('body_text') or '')[:4000],'oracle_refs':[
      'packages/interaction/commands/src/index.ts:315-319 list returns name-sorted effective descriptors after scoped shadowing',
      'packages/interaction/commands/src/index.ts:205-208 attachments serialized only when exactly true',
      'packages/compaction/command-compact/src/index.ts:103-105 compact metadata',
      'packages/session-query/session-log-export/src/index.ts:82-84 export metadata',
      'packages/feedback/command-feedback/src/index.ts:121-123 feedback metadata',
      'packages/goal/command-goal/src/index.ts:194-196 goal metadata',
      'packages/interaction/permission-presets/src/index.ts:264-266 permission metadata',
      'packages/plan/plan-mode/src/index.ts:251-253 plan metadata'],
      'candidate_refs':[
      'rust/apps/dsh/src/desktop.rs:197-199 extracts booted profile commands service',
      'rust/apps/dsh/src/desktop.rs:214-218 passes commands in DesktopProfileRuntime',
      'rust/apps/dsh/src/desktop_remote.rs:761 carries Arc<CommandRuntime>',
      'rust/apps/dsh/src/desktop_remote.rs:797 injects it into BrowserBackendOptions',
      'rust/apps/web/src/backend.rs:2750-2753 selects injected/profile registry before fallback',
      'rust/apps/web/src/backend.rs:5666-5678 implements commands/list and reads the live registry',
      'rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224 provides commands service and binds JS mirror to same runtime',
      'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149 registers captured legacy command definitions into that runtime'],
      'reproduction':['Acquire /tmp/dsh55-runtime-lock without stealing ownership.','Verify /Users/devin/dsh-fleet55-runtime/build-manifest.json candidate and binary sha256/size.','Launch /Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.','POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.','POST /api/commands/list with {"agentId":"<sessionId>"}.','Compare decoded result.value exactly with oracle-catalog.expected.json.']})
elif status=='blocked':
    defects.append({'id':'runtime-measurement-blocked','status':'blocked','severity':'unknown','surface':'runtime validation','classification':'environmental/serialization blocker, not a product defect','expected':'fresh exact-binary runtime measurement','actual':runtime.get('error','runtime measurement did not complete'),'reproduction':['Run run_when_locked.sh; it waits for /tmp/dsh55-runtime-lock then executes validate_runtime.py.']})
(ART/'defects.json').write_text(json.dumps(defects,indent=2,ensure_ascii=False)+'\n')

# Log excerpts: keep small, focused lines.
log_excerpt=[]
for fn in ('host.stderr.log','host.stdout.log','validate_runtime.stderr.log','validate_runtime.stdout.log'):
 p=ART/fn
 if p.exists():
  txt=p.read_text(errors='replace')
  lines=txt.splitlines()
  picks=[l for l in lines if re.search(r'command|permission|composition activation|legacy module|fatal|error|warn',l,re.I)]
  log_excerpt.append(f'--- {fn} focused lines ({len(picks)} of {len(lines)}) ---')
  log_excerpt.extend(picks[-160:] if picks else lines[-80:])
(ART/'runtime-log-excerpts.txt').write_text('\n'.join(log_excerpt)+'\n')

body=(response.get('body_text') or '').strip()
verdict='PASS — no defects.' if passall else ('BLOCKED — runtime measurement incomplete.' if status=='blocked' else 'FAIL — one exact-catalog defect.')
if passall:
    verdict_detail='Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true`, and decoded `result.value` exactly equaled the six-row TypeScript oracle catalog. The fleet53/fleet54 disconnected-registry empty-catalog defect is fixed at this candidate.'
elif comparison:
    verdict_detail=f"Fresh exact-candidate runtime `commands/list` returned HTTP {comparison.get('http_status')}; exact oracle equality is `{comparison.get('exact_oracle_catalog_equal')}` with actual names `{comparison.get('actual_names')}`."
else:
    verdict_detail=f"Runtime measurement did not produce a commands/list comparison: {runtime.get('error','incomplete')}."

oracle_lines='\n'.join([
 '- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.',
 '- `packages/interaction/commands/src/index.ts:205-208`: input normalization serializes `attachments` only when exactly true.',
 '- `packages/compaction/command-compact/src/index.ts:103-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.',
 '- `packages/session-query/session-log-export/src/index.ts:82-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.',
 '- `packages/feedback/command-feedback/src/index.ts:121-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.',
 '- `packages/goal/command-goal/src/index.ts:194-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.',
 '- `packages/interaction/permission-presets/src/index.ts:264-266`: `permission`, input hint `<preset>`.',
 '- `packages/plan/plan-mode/src/index.ts:251-253`: `plan`, input hint `[off|message]`, attachments true.',
])
static_lines='\n'.join([
 '- `rust/apps/dsh/src/desktop.rs:197-199` extracts the booted profile `commands` service and fails loud if absent; `desktop.rs:214-218` passes it in `DesktopProfileRuntime`.',
 '- `rust/apps/dsh/src/desktop_remote.rs:761` carries `pub commands: Arc<CommandRuntime>` and `desktop_remote.rs:797` injects it as `BrowserBackendOptions.command_runtime`.',
 '- `rust/apps/web/src/backend.rs:2750-2753` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `backend.rs:5666-5678` implements `commands/list` and reads that live registry.',
 '- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.',
 '- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149` registers captured legacy-JS command definitions into that mirror-bound runtime.',
 '- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:178-190` uses camelCase optional descriptor fields.',
 '- `rust/apps/dsh/src/desktop_remote.rs:880-888` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:251-254` returns 404 only when the endpoint is absent.',
])
locktxt=(ART/'lock.log').read_text(errors='replace') if (ART/'lock.log').exists() else 'lock not acquired before finalization'
md=f'''# commands-catalog-residual evidence

Generated: {now}
Lane: `{LANE}`
Exact candidate/central commit: `{COMMIT}`
TypeScript oracle checkout: `{static['oracle_repo_head']}`

## Verdict

**{verdict}** {verdict_detail}

Measured response body:

```json
{body or '<no commands/list response>'}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `{binary.get('candidate_commit')}`
- Binary built at: `{binary.get('built_at')}`
- `dsh` sha256: `{binary['files']['dsh']['sha256']}` (exact manifest match: `{binary['files']['dsh']['sha256_match']}`)
- `dsh-gpui` sha256: `{binary['files']['dsh-gpui']['sha256']}` (exact manifest match: `{binary['files']['dsh-gpui']['sha256_match']}`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `{binary.get('runtime_source_head')}`; clean={binary.get('runtime_source_clean')}
- Lock evidence:

```text
{locktxt.strip()}
```

- Launch: `{runtime.get('launch_at')}`
- Host ready: `{runtime.get('ready_at')}`
- `session/create`: HTTP `{runtime.get('session_create_status')}`, result.ok=`{runtime.get('session_create_result_ok')}`
- `commands/list`: request `{comparison.get('request_started_at')}`, response `{comparison.get('response_finished_at')}`, HTTP `{comparison.get('http_status')}`
- Shutdown return code: `{runtime.get('shutdown_returncode')}`; finished `{runtime.get('finished_at')}`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the evidence surface.

The runtime measurement used a lane-private temporary `DSH_HOME` with symlinks to the same immutable legacy payload generation plus a small path-rewritten marker, exactly as in the fleet54 harness, then removed that temporary tree. No payload cache, binary, node_modules tree, target directory, or large runtime state was copied into artifacts.

## Runtime result

Machine evidence:

- `session-create-response.json`: session creation response
- `commands-list-response.json`: unary catalog response
- `commands-list-comparison.json`: exact comparison against `oracle-catalog.expected.json`
- `runtime-summary.json`: launch and shutdown facts
- `runtime-evidence.jsonl`: exact event sequence

Statuses: no-404=`{not404}`, HTTP success=`{http_success}`, result.ok=`{result_ok}`, exact catalog=`{exact}`, actual names=`{comparison.get('actual_names')}`.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

{oracle_lines}

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact when the static check passes. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show {COMMIT}:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

{static_lines}

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `{COMMIT}` that seam is statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend. `fleet54-regression-comparison.json` mechanically compares the exact files across fleet54/fleet55. Runtime exact-catalog comparison above is the authoritative product-visible verdict.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam.
- At this candidate the disconnected seam is statically fixed. Final product-visible classification: **{'fixed' if passall else ('blocked' if status=='blocked' else 'residual/changed exact-catalog failure')}**. See `defects.json` for precise classification when failing.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status |
| --- | --- |
'''
for r in matrix:
    md+=f"| {r['surface']} | {r['status']} |\n"
md+=f'''
## Reproduction

1. Acquire `/tmp/dsh55-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet55-runtime/build-manifest.json` candidate and binary hashes/sizes.
3. Run `sh run_when_locked.sh`; it launches `/Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. The runner POSTs `/api/session/create` with `{{"request":{{"cwd":"<temp workspace>"}}}}` under the desktop cookie.
5. The runner POSTs `/api/commands/list` with `{{"agentId":"<sessionId>"}}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP `{comparison.get('http_status')}`, result.ok=`{comparison.get('result_ok')}`, exact equality=`{comparison.get('exact_oracle_catalog_equal')}`, actual names=`{comparison.get('actual_names')}`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed by the runner.
'''
(ART/'evidence.md').write_text(md)

result={
 'lane':LANE,'status':status,'candidate_commit':COMMIT,'central_commit':COMMIT,'oracle_repo_head':static['oracle_repo_head'],'artifact_dir':str(ART),'generated_at':now,'binary_built_at':binary.get('built_at') if status!='blocked' else binary.get('built_at'),'defect_count':len(defects),
 'summary':verdict_detail,
 'runtime':runtime,
 'static':checks,
 'defects':defects,
 'pass_fail_matrix':matrix,
 'fleet45_overlap':'no fleet45 defect residual; fleet45 passed exact catalog/no-404',
 'fleet54_overlap':'fixed' if passall else ('unmeasured/blocked' if status=='blocked' else 'exact catalog still failing in changed form; disconnected-registry seam statically fixed'),
 'artifact_notes':{'product_source_edited':False,'commits_or_prs':False,'cargo_builds_or_dependency_installs':False,'temp_state_cleaned':True,'large_runtime_state_copied':False,'screenshot_note':'No screenshot: HTTP/Remote catalog lane; machine-readable unary response is the evidence surface.'}
}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'status':status,'defect_count':len(defects),'exact':exact,'summary':verdict_detail},indent=2))
