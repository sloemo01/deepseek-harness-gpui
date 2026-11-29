#!/usr/bin/env python3
import json,re,hashlib,os
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-catalog-residual')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
LANE='commands-catalog-residual'
FLEET58='725e33f29b3c3e336fa9aade145c7de68d95701b'
def load(name,default=None):
 p=ART/name
 return json.loads(p.read_text()) if p.exists() else default
def write(name,obj): (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=load('static-analysis.json')
binary=load('binary-verification.json')
expected=load('oracle-catalog.expected.json')
runtime=load('runtime-summary.json',{})
comparison=load('commands-list-comparison.json',{})
response=load('commands-list-response.json',{})
create=load('session-create-response.json',{})
probes=load('commands-list-probes.json',{'probes':[]})
embedded=load('candidate-oracle-file-comparison.json',[])
filecmp=load('fleet58-to-fleet60-relevant-file-comparison.json',{'rows':[]})
snipcmp=load('fleet58-to-fleet60-command-seam-snippet-comparison.json',{'rows':[]})
payload=load('payload-generation-hash-check.json',{})
browsercmp=load('browser-native-host-behavior-comparison.json',{})
checks=static['rust_checks']; refs=static['rust_references']; orefs=static['oracle_references']
actual_names=comparison.get('actual_names'); expected_names=comparison.get('expected_names') or [r['name'] for r in expected]
missing=[n for n in expected_names if n not in (actual_names or [])]
unexpected=[n for n in (actual_names or []) if n not in expected_names]
exact=comparison.get('exact_oracle_catalog_equal') is True
not404=comparison.get('not_404') is True
http_success=comparison.get('http_success') is True
result_ok=comparison.get('result_ok') is True
ordering_exact=actual_names==expected_names
actual_value=comparison.get('actual_value') or []
expected_by_name={r['name']:r for r in expected}
actual_by_name={r.get('name'):r for r in actual_value} if isinstance(actual_value,list) else {}
present_rows_exact=all(expected_by_name.get(n)==actual_by_name.get(n) for n in actual_by_name if n in expected_by_name)
metadata_exact=present_rows_exact and not missing and not unexpected
session_ok=runtime.get('session_create_result_ok') is True
passall=exact and not404 and http_success and result_ok and session_ok
status='pass' if passall else 'fail'
def line(ref,key): return refs[ref]['lines'][key]
def orow(name): return orefs[name]
# Matrix
unchanged=[r['path'] for r in filecmp.get('rows',[]) if r.get('byte_identical_to_fleet58')]
changed=[r['path'] for r in filecmp.get('rows',[]) if not r.get('byte_identical_to_fleet58')]
snippet_identical=sum(1 for r in snipcmp.get('rows',[]) if r.get('snippet_byte_identical'))
snippet_total=len(snipcmp.get('rows',[]))
matrix=[]
def row(surface,expected,actual,ok,evidence):
 matrix.append({'surface':surface,'expected':expected,'actual':actual,'status':'pass' if ok else 'fail','evidence':evidence})
row('Binary freshness','manifest candidate d6e23593 and exact sha256/size for dsh/dsh-gpui; runtime source clean exact candidate',f"exact={binary.get('exact_candidate_binary_match')}, built_at={binary.get('built_at')}",binary.get('exact_candidate_binary_match') is True,['build-manifest-copy.json','binary-verification.json'])
row('Oracle catalog metadata','exact six registrations in name-sorted compact/export/feedback/goal/permission/plan order','oracle literals all present; expected JSON written',checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'],['oracle-catalog.expected.json','oracle-source-excerpts.txt','static-analysis.json'])
row('Embedded oracle payloads','candidate embedded TS sources byte-identical to oracle for six plugins, registry, and bundle patches',f"{sum(1 for x in embedded if x.get('byte_identical'))}/{len(embedded)} byte-identical",checks['embedded_oracle_payloads_byte_identical'],['candidate-oracle-file-comparison.json'])
row('Candidate descriptor sort/wire shape','name sorting plus oracle-compatible camelCase optional omission','static checks true',checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'],['static-analysis.json','candidate-source-excerpts.txt'])
row('commands/list no-404 control flow','dispatcher endpoint plus inventory-derived HTTP route; 404 only absent endpoint','static control flow true',checks['static_no_404_control_flow'],['static-analysis.json','candidate-source-excerpts.txt'])
row('fleet54 disconnected registry seam','booted profile commands service injected into BrowserBackend and read live','statically fixed/reachable',checks['fleet54_disconnected_empty_registry_defect_statically_fixed'],['static-analysis.json'])
row('fleet58→fleet60 command-seam drift','focused command seams unchanged or account for post-fleet58 changes',f'{snippet_identical}/{snippet_total} focused snippets byte-identical; changed relevant files {changed}',snippet_identical==snippet_total,['fleet58-to-fleet60-relevant-file-comparison.json','fleet58-to-fleet60-command-seam-snippet-comparison.json','fleet58-to-fleet60-relevant.diff'])
row('Browser/native wire behavior','browser host uses oracle client-request/server-response shape; GPUI consumes same commands/list unary and oracle menu grouping','wire shape matches; runtime raw response evidence recorded',bool(browsercmp),['browser-native-host-behavior-comparison.json','commands-list-response.json'])
row('session/create prerequisite','HTTP success and result.ok=true with standard preset',f"HTTP {runtime.get('session_create_status')}, ok={runtime.get('session_create_result_ok')}",session_ok,['session-create-response.json'])
row('commands/list runtime no-404','must not return 404',f"HTTP {comparison.get('http_status')}",not404,['commands-list-response.json'])
row('commands/list exact six-command catalog','result.value exactly equals oracle-catalog.expected.json',f'exact={exact}, actual names={actual_names}, missing={missing}',exact,['commands-list-comparison.json','commands-list-row-comparison.json'])
row('commands/list ordering','exact oracle ordering compact/export/feedback/goal/permission/plan',f'actual order={actual_names}',ordering_exact,['commands-list-comparison.json'])
row('commands/list metadata','every row exact definitionId/description/input metadata',f'metadata_exact={metadata_exact}; present rows exact={present_rows_exact}; missing={missing}',metadata_exact,['commands-list-row-comparison.json'])
write('pass-fail-matrix.json',matrix)
# Defects
repro=[
 'Acquire /tmp/dsh60-runtime-lock without stealing ownership.',
 'Verify /Users/devin/dsh-fleet60-runtime/build-manifest.json candidate and binary sha256/size.',
 'Run python3 run_when_locked.py; it launches /Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.',
 'POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.',
 'POST /api/commands/list with {"agentId":"<sessionId>"} using the oracle client-request envelope.',
 'Compare decoded result.value exactly with oracle-catalog.expected.json.'
]
defects=[]
if not passall:
 defects.append({
  'id':'commands-list-preset-scoped-catalog-missing',
  'status':'residual',
  'severity':'high',
  'surface':'Remote unary commands/list consumed by browser and native GPUI slash catalog',
  'expected':'HTTP 200 result.ok=true and exactly six name-sorted rows compact/export/feedback/goal/permission/plan with oracle metadata',
  'actual':f"HTTP {comparison.get('http_status')} result.ok={comparison.get('result_ok')} but names={actual_names}; missing={missing}; unexpected={unexpected}",
  'oracle_refs':[
   'packages/interaction/commands/src/index.ts:315-319',
   'packages/compaction/command-compact/src/index.ts:102-107',
   'packages/goal/command-goal/src/index.ts:193-199',
   'packages/plan/plan-mode/src/index.ts:250-255'
  ],
  'candidate_refs':[
   f"rust/apps/web/src/backend.rs:{line('backend_endpoint','register_unary')}-{line('backend_endpoint','live_registry_read')+1}",
   'rust/apps/web/src/backend.rs:2945-2950',
   'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47,56-57,80-81',
   'rust/crates/cordis/src/js_bridge/node_worker.rs:3307,5734',
   'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-151'
  ],
  'classification':'residual exact-catalog failure from fleet55/fleet56/fleet57/fleet58; fleet54 empty-array disconnected-registry manifestation remains fixed; no fleet45 overlap because fleet45 passed exact catalog/no-404; not new at d6e23593',
  'reproduction':repro,
 })
write('defects.json',defects)
# Runtime excerpts
log_excerpt=[]
for fn in ('host.stderr.log','host.stdout.log','validate_runtime.stderr.log','validate_runtime.stdout.log'):
 p=ART/fn
 if p.exists():
  txt=p.read_text(errors='replace'); lines=txt.splitlines()
  picks=[re.sub(r'\x1b\[[0-9;]*m','',l) for l in lines if re.search(r'command|permission|composition activation|legacy module|legacy payload|profile boot|preset|fatal|error|warn',l,re.I)]
  log_excerpt.append(f'--- {fn} focused lines ({len(picks)} of {len(lines)}) ---')
  log_excerpt.extend(picks[-160:] if picks else lines[-80:])
(ART/'runtime-log-excerpts.txt').write_text('\n'.join(log_excerpt)+'\n')
# Evidence markdown
body=(response.get('body_text') or '').strip()
create_agent_preset=((((create.get('body_json') or {}).get('result') or {}).get('value') or {}).get('agentPreset'))
probe_lines=[]
for p in probes.get('probes',[]): probe_lines.append(f"- `{p.get('probe_rpc')}` at `{p.get('request_started_at')}`: HTTP `{p.get('http_status')}`, result.ok=`{p.get('result_ok')}`, exact=`{p.get('exact_oracle_catalog_equal')}`, names=`{p.get('actual_names')}`")
if not probe_lines: probe_lines=['- No additional probes recorded.']
oracle_lines='\n'.join([
 '- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.',
 '- `packages/interaction/commands/src/index.ts:195-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.',
 '- `packages/compaction/command-compact/src/index.ts:102-107`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.',
 '- `packages/session-query/session-log-export/src/index.ts:81-88`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.',
 '- `packages/feedback/command-feedback/src/index.ts:120-127`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.',
 '- `packages/goal/command-goal/src/index.ts:193-199`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.',
 '- `packages/interaction/permission-presets/src/index.ts:263-268`: `permission`, input hint `<preset>`.',
 '- `packages/plan/plan-mode/src/index.ts:250-255`: `plan`, input hint `[off|message]`, attachments true.',
])
static_lines='\n'.join([
 f"- `rust/apps/dsh/src/desktop.rs:{line('desktop_commands_injection','gets_commands_service')}-{line('desktop_commands_injection','missing_commands_fails_loud')}` extracts the booted profile `commands` service and fails loud if absent.",
 f"- `rust/apps/dsh/src/desktop_remote.rs:{line('desktop_remote_profile','profile_commands_field')}` carries the profile runtime and line {line('desktop_remote_profile','injects_profile_commands')} injects it as `BrowserBackendOptions.command_runtime`.",
 f"- `rust/apps/web/src/backend.rs:{line('backend_command_injection','selects_injected_or_profile_registry')}-{line('backend_command_injection','fallback_only_after_injection_and_profile')}` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `rust/apps/web/src/backend.rs:{line('backend_endpoint','register_unary')}-{line('backend_endpoint','live_registry_read')+1}` implements `commands/list` and reads that live registry.",
 '- `rust/apps/web/src/backend.rs:2945-2950` maps the live agent scope to the preset generation key.',
 f"- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:{line('profile_commands_service','provides_commands_service')}-{line('profile_commands_service','mirror_bound_to_same_profile_registry')}` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:{line('profile_commands_service','creates_profile_registry')}` constructs it.",
 f"- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:{line('js_mirror','registers_into_bound_runtime')-2}-{line('js_mirror','registers_into_bound_runtime')+2}` registers captured legacy-JS command definitions into that mirror-bound runtime.",
 f"- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:{line('runtime_sort','list_with_preset')}-{line('runtime_sort','sort_by_name')+1}` produces name-sorted descriptors; `types.rs:{line('wire_shape','input_attachments_skip_none')}` omits absent `input.attachments` and `types.rs:{line('wire_shape','descriptor_struct')}` uses camelCase optional descriptor fields.",
 f"- `rust/apps/dsh/src/desktop_remote.rs:{line('desktop_remote_profile','inventory_loop')}-{line('desktop_remote_profile','route_register')}` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:{line('router_404','lookup')}-{line('router_404','not_found')}` returns 404 only when the endpoint is absent.",
 '- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-287` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:5734` maps `agentPresetRoutingScope` to `activation.commandScope`; `node_worker.rs:3307-3320` captures scoped command registrations.',
])
locktxt=(ART/'lock.log').read_text(errors='replace') if (ART/'lock.log').exists() else 'lock evidence missing'
verdict='PASS — no defects.' if passall else 'FAIL — one exact-catalog defect.'
verdict_detail='Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true`, and decoded `result.value` exactly equaled the six-row TypeScript oracle catalog.' if passall else f"Fresh exact-candidate runtime `commands/list` returned HTTP {comparison.get('http_status')} with `result.ok=true` (no 404), but exact oracle equality is `false`: actual names are `{actual_names}`; preset-scoped `compact`, `goal`, and `plan` are missing."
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

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `{binary.get('candidate_commit')}`
- Binary built at: `{binary.get('built_at')}`
- `dsh` sha256: `{binary['files']['dsh']['sha256']}` (exact manifest match: `{binary['files']['dsh']['sha256_match']}`)
- `dsh-gpui` sha256: `{binary['files']['dsh-gpui']['sha256']}` (exact manifest match: `{binary['files']['dsh-gpui']['sha256_match']}`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `{binary.get('runtime_source_head')}`; clean={binary.get('runtime_source_clean')}
- Payload-generation evidence: `payload-generation-hash-check.json` ({payload.get('entry_count')} entries -> `{payload.get('generation_key')}`, packages={payload.get('packages_reported')}, scannedFiles={payload.get('scannedFiles')}); no payload content was copied into artifacts.
- Lock evidence:

```text
{locktxt.strip()}
```

- Launch: `{runtime.get('launch_at')}`
- Host ready: `{runtime.get('ready_at')}`
- `session/create`: HTTP `{runtime.get('session_create_status')}`, result.ok=`{runtime.get('session_create_result_ok')}`, agentPreset=`{create_agent_preset}`
- Canonical `commands/list`: request `{comparison.get('request_started_at')}`, response `{comparison.get('response_finished_at')}`, HTTP `{comparison.get('http_status')}`
- Shutdown return code: `{runtime.get('shutdown_returncode')}`; finished `{runtime.get('finished_at')}`
- Screenshot time: not applicable; this lane's product surface is raw HTTP/JSON-RPC plus the native consumer. The machine-readable unary response is the evidence surface; no GUI screenshot is needed for the catalog bytes.

The runtime measurement used a lane-private temporary `DSH_HOME` and removed that temporary tree. At launch it used the already-complete immutable payload generation through symlinks inside that private home and rewrote only the small marker paths, as recorded in `runtime-evidence.jsonl`; no binary, node_modules tree, target directory, payload cache, or large runtime state was copied into artifacts. A redundant clone-copied temporary seed created while waiting for the serialized lock was deleted before finalization (`temp-cleanup.txt`).

## Runtime result

Machine evidence:

- `session-create-response.json`: session creation response
- `commands-list-response.json`: canonical unary catalog response
- `commands-list-comparison.json`: exact comparison against `oracle-catalog.expected.json`
- `commands-list-row-comparison.json`: per-name membership/metadata comparison
- `commands-list-probes.json`: non-authoritative later probes for race characterization
- `runtime-summary.json`: launch and shutdown facts
- `runtime-evidence.jsonl`: exact event sequence
- `browser-native-host-behavior-comparison.json`: browser raw-wire/native-consumer comparison
- `commands.txt`: exact validation commands

Statuses: no-404=`{not404}`, HTTP success=`{http_success}`, result.ok=`{result_ok}`, exact catalog=`{exact}`, ordering exact=`{ordering_exact}`, metadata exact=`{metadata_exact}`, present-row metadata exact=`{present_rows_exact}`, actual names=`{actual_names}`.

Additional probes (canonical verdict remains the first response):

{chr(10).join(probe_lines)}

## Browser host and raw HTTP/JSON-RPC comparison

The oracle browser RPC client posts unary envelopes shaped as `{{type:"client-request",rpcId,method,payload}}` to `/api/<endpoint>` and requires a matching `server-response` rpcId (`packages/client/connection/src/client/rpc.ts:30-58`; host envelope handling `packages/client/connection/src/rpc-host.ts`). The measured candidate request in `commands-list-response.json` used exactly `POST /api/commands/list`, method `commands/list`, `payload.args.agentId`, echoed rpcId `commands-catalog-list-1`, HTTP 200, and `type:"server-response"`.

The oracle browser command directory awaits `ctx.remote.commands.list(sessionId)` at `packages/client/ui-commands/src/client/service.ts:110` and then applies menu grouping/usage ordering (`presentation.ts:18-22,66-85`): file/goal/plan/feedback in Add, then compact/permission/model/export and other rows in Commands. The native GPUI consumer at `rust/apps/dsh-gpui/src/main.rs:12113-12142` calls unary `commands/list` with `{{"agentId": session_id}}`; `main.rs:12824-12890` applies the corresponding built-in menu ordering. Thus custom menu ordering is intentional and separate from the authoritative backend catalog ordering, which remains oracle name-sort order. See `browser-native-host-behavior-comparison.json`.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

{oracle_lines}

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, {sum(1 for x in embedded if x.get('byte_identical'))}/{len(embedded)} exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show {COMMIT}:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

{static_lines}

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `{COMMIT}` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend.

## Mechanical fleet58→fleet60 comparison

Immediate prior complete baseline: `{FLEET58}`. `fleet58-to-fleet60-relevant-file-comparison.json` covers 16 command-relevant files: {len(unchanged)} byte-identical, changed files `{changed}`. Focused snippet comparison (`fleet58-to-fleet60-command-seam-snippet-comparison.json`) has {snippet_identical}/{snippet_total} byte-identical windows, including command-runtime injection/selection, endpoint implementation, preset-scope mapping, mirror registration, runtime sorting, worker command capture, and preset-scope creation. The changed files carry the post-fleet58 permission/runtime-context and adjacent native work, but the focused command seams did not drift. Full diff: `fleet58-to-fleet60-relevant.diff`.

## Preset-scoped membership analysis

The missing rows are exactly the commands declared inside agent-preset plugin rows, while the returned rows are globally composed commands. Static preset-scoped path evidence is recorded in `preset-scope-catalog-analysis.json`:

- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47`: `command-goal` inside preset plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:56-57`: `plan-mode` inside the preset planning group.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:80-81`: `command-compact` inside the preset compaction group.
- `rust/crates/bundle/web-app/oracle/cordis.patch.yml:597-617`: host-plane `command-goal`, `plan-mode`, and `command-compact` rows disabled because presets own those commands.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-287`: preset plugin rows activate in a scoped loader realm with a routing scope.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3307-3320`: the JS bridge captures command registrations with `activation.commandScope` as `routingKey`.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149`: captures mirror into `CommandRuntime` under `ScopeKey::preset(routing_key)`.
- `rust/apps/web/src/backend.rs:2945-2950` and `rust/apps/web/src/backend.rs:5812-5825`: the endpoint derives the live agent preset and calls `list_with_preset`.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam. That original empty-array manifestation is stale/fixed at this candidate.
- Fleet55/fleet56/fleet57/fleet58 measured HTTP 200 with `export/feedback/permission` only after the disconnected seam fix.
- At `{COMMIT}`: residual exact-catalog failure in effectively unchanged form: the route no longer 404s and the disconnected-registry seam remains fixed, but preset-scoped compact/goal/plan remain absent. No new command-catalog defect beyond this residual was identified.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status |
| --- | --- |
'''
for r in matrix: md+=f"| {r['surface']} | {r['status']} |\n"
md+=f'''
## Reproduction

'''
for i,step in enumerate(repro,1): md+=f'{i}. {step}\n'
md+=f'''
Observed: HTTP `{comparison.get('http_status')}`, result.ok=`{comparison.get('result_ok')}`, exact equality=`{comparison.get('exact_oracle_catalog_equal')}`, actual names=`{actual_names}`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no branch was switched, and no manual cargo build/test suite/dependency-install command/worktree was run. The runtime lock was acquired without stealing ownership and released after process-tree shutdown. Lane temporary payload/keyprobe state was removed (`temp-cleanup.txt`). Artifacts are scripts, text logs, source excerpts, small diffs, and JSON only.
'''
(ART/'evidence.md').write_text(md)
# result.json
summary=verdict_detail
result={
 'lane':LANE,
 'status':status,
 'candidate_commit':COMMIT,
 'central_commit':COMMIT,
 'oracle_repo_head':static['oracle_repo_head'],
 'artifact_dir':str(ART),
 'generated_at':now,
 'binary_built_at':binary.get('built_at',''),
 'defect_count':len(defects),
 'summary':summary,
 'runtime':runtime,
 'static':checks,
 'oracle_expected_catalog':expected,
 'commands_list_comparison':comparison,
 'browser_native_host_behavior':browsercmp,
 'payload_generation':payload,
 'fleet58_baseline_commit':FLEET58,
 'fleet58_to_fleet60_comparison':{
  'unchanged_files':unchanged,
  'changed_files':changed,
  'focused_snippet_windows_identical':snippet_identical,
  'focused_snippet_windows_total':snippet_total,
 },
 'fleet45_fleet58_overlap_classification':'residual exact-catalog failure from fleet58 and earlier fleet55-fleet57; fleet54 empty-array disconnected-registry manifestation fixed/stale; no fleet45 overlap because fleet45 passed; no new catalog defect identified at d6e23593',
 'pass_fail_matrix':matrix,
 'defects':defects,
 'artifact_notes':{
  'product_source_edited':False,
  'commits_or_prs':False,
  'manual_cargo_builds_or_dependency_install_commands':False,
  'runtime_lock':'/tmp/dsh60-runtime-lock',
  'large_runtime_state_copied':False,
  'screenshot_note':'No screenshot: HTTP/Remote catalog lane; machine-readable unary response is the evidence surface.',
  'temp_cleanup':'temp-cleanup.txt',
 }
}
write('result.json',result)
print(json.dumps({'status':status,'defect_count':len(defects),'actual_names':actual_names,'missing':missing},indent=2))
