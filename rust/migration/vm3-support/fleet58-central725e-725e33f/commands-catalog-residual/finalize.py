#!/usr/bin/env python3
"""Assemble fleet58 commands-catalog-residual evidence from exact static/runtime JSON."""
import json, re
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-catalog-residual')
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
LANE='commands-catalog-residual'
FLEET57='4265dcaee0524760e053106a80a1dab890e3831f'

def load(name, default=None):
    p=ART/name
    return json.loads(p.read_text()) if p.exists() else default

def write(name,obj):
    (ART/name).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')

def row(surface, expected, actual, ok, evidence, status=None):
    return {'surface':surface,'expected':expected,'actual':actual,'status':status or ('pass' if ok else 'fail'),'evidence':evidence}

now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=load('static-analysis.json')
binary=load('binary-verification.json')
expected=load('oracle-catalog.expected.json')
runtime=load('runtime-summary.json',{'status':'missing','error':'runtime measurement did not complete'})
comparison=load('commands-list-comparison.json',{})
response=load('commands-list-response.json',{})
create=load('session-create-response.json',{})
probes=load('commands-list-probes.json',{'probes':[]})
checks=static['rust_checks']
embedded=load('candidate-oracle-file-comparison.json',[])
filecmp=load('fleet57-to-fleet58-relevant-file-comparison.json',{'rows':[]})
snipcmp=load('fleet57-to-fleet58-command-seam-snippet-comparison.json',{'rows':[]})
payload=load('payload-generation-hash-check.json',{})
launch_seed_notes=[]
if (ART/'runtime-evidence.jsonl').exists():
    for _line in (ART/'runtime-evidence.jsonl').read_text(errors='replace').splitlines():
        try:
            _event=json.loads(_line)
        except Exception:
            continue
        if _event.get('type')=='launch':
            launch_seed_notes=_event.get('legacy_payload_seed') or []
            break
payload_seeded=bool(launch_seed_notes)
payload_runtime_note=('used the already-complete immutable fleet58 payload seed by symlink inside the lane-private temporary home' if payload_seeded else 'found no complete shared immutable payload generation at launch, so the production binary performed its normal first-launch legacy-payload materialization inside the lane-private temporary home')
refs=static['rust_references']

exact=comparison.get('exact_oracle_catalog_equal') is True
not404=comparison.get('not_404') is True
http_success=comparison.get('http_success') is True
result_ok=comparison.get('result_ok') is True
session_ok=runtime.get('session_create_result_ok') is True or (((create.get('body_json') or {}).get('result') or {}).get('ok') is True)
create_agent_preset=((((create.get('body_json') or {}).get('result') or {}).get('value') or {}).get('agentPreset'))
passall=exact and not404 and http_success and result_ok and session_ok
status='pass' if passall else ('blocked' if not comparison else 'fail')
actual_names=comparison.get('actual_names')
expected_names=comparison.get('expected_names') or [r['name'] for r in expected]
missing=[n for n in expected_names if n not in (actual_names or [])] if isinstance(actual_names,list) else expected_names
unexpected=[n for n in (actual_names or []) if n not in expected_names] if isinstance(actual_names,list) else []
ordering_exact=actual_names==expected_names
actual_value=comparison.get('actual_value') or []
expected_by_name={r['name']:r for r in expected}
actual_by_name={r.get('name'):r for r in actual_value} if isinstance(actual_value,list) else {}
metadata_exact=bool(actual_by_name) and all(expected_by_name.get(name)==row for name,row in actual_by_name.items() if name in expected_by_name) and not unexpected and not missing

# Ensure per-row comparison exists even if an older runtime script produced the response.
rowcmp={'rows':[],'all_expected_rows_exact':metadata_exact and ordering_exact}
for name in sorted(set(expected_by_name)|set(actual_by_name)):
    rowcmp['rows'].append({'name':name,'expected':expected_by_name.get(name),'actual':actual_by_name.get(name),'present_in_expected':name in expected_by_name,'present_in_actual':name in actual_by_name,'exact_row_equal':expected_by_name.get(name)==actual_by_name.get(name)})
write('commands-list-row-comparison.json',rowcmp)

def line(ref,key): return refs[ref]['lines'][key]
backend_endpoint=f"rust/apps/web/src/backend.rs:{line('backend_endpoint','register_unary')}-{line('backend_endpoint','live_registry_read')+1}"
backend_scope=f"rust/apps/web/src/backend.rs:{line('backend_command_injection','selects_injected_or_profile_registry')}-{line('backend_command_injection','fallback_only_after_injection_and_profile')}"
desktop_extract=f"rust/apps/dsh/src/desktop.rs:{line('desktop_commands_injection','gets_commands_service')}-{line('desktop_commands_injection','missing_commands_fails_loud')}"
desktop_remote=f"rust/apps/dsh/src/desktop_remote.rs:{line('desktop_remote_profile','profile_commands_field')} carries the profile runtime and line {line('desktop_remote_profile','injects_profile_commands')} injects it"
route_lines=f"rust/apps/dsh/src/desktop_remote.rs:{line('desktop_remote_profile','inventory_loop')}-{line('desktop_remote_profile','route_register')}"
factory_lines=f"rust/crates/boot/app-boot/src/units/u093a/factories.rs:{line('profile_commands_service','provides_commands_service')}-{line('profile_commands_service','mirror_bound_to_same_profile_registry')}"
mirror_lines=f"rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:{line('js_mirror','registers_into_bound_runtime')-2}-{line('js_mirror','registers_into_bound_runtime')+2}"
sort_lines=f"rust/crates/interaction/commands/src/units/u007c/runtime.rs:{line('runtime_sort','list_with_preset')}-{line('runtime_sort','sort_by_name')+1}"

binary_ok=(binary.get('candidate_commit')==COMMIT and all(x.get('sha256_match') and x.get('size_match') for x in binary.get('files',{}).values()) and binary.get('runtime_source_head')==COMMIT and binary.get('runtime_source_clean') is True)
unchanged=[r['path'] for r in filecmp.get('rows',[]) if r.get('byte_identical_to_fleet57')]
changed=[r['path'] for r in filecmp.get('rows',[]) if r.get('candidate_present') and not r.get('byte_identical_to_fleet57')]
snippet_identical=sum(1 for r in snipcmp.get('rows',[]) if r.get('snippet_byte_identical'))
snippet_total=len(snipcmp.get('rows',[]))
needles_present=all(bool(r.get('candidate_lines')) for r in snipcmp.get('rows',[]))

matrix=[
 row('Binary freshness','manifest candidate exact and sha256/size match for dsh/dsh-gpui; runtime source root exact clean candidate',f"built_at={binary.get('built_at')}; source HEAD={binary.get('runtime_source_head')}; clean={binary.get('runtime_source_clean')}",binary_ok,'binary-verification.json; build-manifest-copy.json'),
 row('Oracle catalog metadata','exact six name-sorted registrations compact/export/feedback/goal/permission/plan with oracle input normalization',f"oracle_repo_head={static['oracle_repo_head']}; exact six validated",checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'],'oracle-catalog.expected.json; oracle-source-excerpts.txt; static-analysis.json oracle_references'),
 row('Embedded oracle payloads','candidate embedded TS payload sources byte-identical to oracle for six plugins, registry, and bundle patches',f"{sum(1 for x in embedded if x['byte_identical'])}/{len(embedded)} byte-identical",checks['embedded_oracle_payloads_byte_identical'],'candidate-oracle-file-comparison.json'),
 row('Candidate descriptor sort/wire shape','name sorting and camelCase optional-field omission mirror oracle','CommandRuntime.list_with_preset sorts by name; optional descriptor/input fields omit absent values',checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'],'candidate-source-excerpts.txt; static-analysis.json rust_references'),
 row('commands/list no-404 control flow','dispatcher implements commands/list and desktop router derives routes from dispatcher inventory',f"endpoint implemented at {backend_endpoint}; inventory-derived route registration at {route_lines}; host 404 only when endpoint absent",checks['static_no_404_control_flow'],'static-analysis.json; candidate-source-excerpts.txt'),
 row('fleet54 disconnected registry seam','desktop extracts booted profile commands service and injects it into BrowserBackend; endpoint reads that live registry',f"exact candidate has extraction at {desktop_extract}, {desktop_remote}, backend selection at {backend_scope}, endpoint read at {backend_endpoint}",checks['fleet54_disconnected_empty_registry_defect_statically_fixed'],'static-analysis.json; candidate-source-excerpts.txt'),
 row('fleet57 command-seam drift review','post-fleet57 changes must not alter command capture, scoping, endpoint, sorting, injection, or inventory route snippets',f"{len(unchanged)}/{len(filecmp.get('rows',[]))} relevant files byte-identical; {snippet_identical}/{snippet_total} focused windows byte-identical; all decisive needles present={needles_present}; changed files={changed}",needles_present and checks['fleet54_disconnected_empty_registry_defect_statically_fixed'],'fleet57-to-fleet58-relevant-file-comparison.json; fleet57-to-fleet58-command-seam-snippet-comparison.json; fleet57-to-fleet58-relevant.diff'),
 row('session/create prerequisite','HTTP 2xx result.ok=true live session',f"status={runtime.get('session_create_status')}; result_ok={runtime.get('session_create_result_ok')}; agentPreset={create_agent_preset}; id_source={runtime.get('session_id_source')}",session_ok,'session-create-response.json; runtime-summary.json'),
 row('commands/list runtime no-404','fresh runtime status is not 404 (ideally HTTP 200)',f"status={comparison.get('http_status')}",not404,'commands-list-response.json; commands-list-comparison.json'),
 row('commands/list exact six-command catalog','decoded result.value exactly equals oracle-catalog.expected.json',f"equal={comparison.get('exact_oracle_catalog_equal')}; actual_names={actual_names}; missing={missing}; unexpected={unexpected}",exact,'commands-list-comparison.json; commands-list-response.json'),
 row('commands/list ordering','rows exactly name-sorted compact/export/feedback/goal/permission/plan',f"actual_names={actual_names}",ordering_exact,'commands-list-comparison.json'),
 row('commands/list metadata','definitionId/description/input metadata exactly matches oracle, with attachments present only when true',f"exact row metadata equality={metadata_exact}; missing={missing}; unexpected={unexpected}",metadata_exact,'commands-list-comparison.json; commands-list-row-comparison.json; oracle-catalog.expected.json'),
]
write('pass-fail-matrix.json',matrix)

repro=[
 'Acquire /tmp/dsh58-runtime-lock without stealing ownership.',
 'Verify /Users/devin/dsh-fleet58-runtime/build-manifest.json candidate and binary sha256/size.',
 'Run python3 run_when_locked.py; it launches /Users/devin/dsh-fleet58-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.',
 'POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.',
 'POST /api/commands/list with {"agentId":"<sessionId>"}.',
 'Compare decoded result.value exactly with oracle-catalog.expected.json.',
]
oracle_refs=[
 'packages/interaction/commands/src/index.ts:315-319 list returns name-sorted effective descriptors after scoped shadowing',
 'packages/interaction/commands/src/index.ts:195-218 input normalization serializes attachments only when exactly true / descriptor projection',
 'packages/compaction/command-compact/src/index.ts:104-105 compact metadata',
 'packages/session-query/session-log-export/src/index.ts:83-84 export metadata',
 'packages/feedback/command-feedback/src/index.ts:122-123 feedback metadata',
 'packages/goal/command-goal/src/index.ts:195-196 goal metadata',
 'packages/interaction/permission-presets/src/index.ts:265-266 permission metadata',
 'packages/plan/plan-mode/src/index.ts:252-253 plan metadata',
]
candidate_refs=[
 f'{desktop_extract} extracts booted profile commands service',
 f'{desktop_remote} into BrowserBackendOptions',
 f'{backend_scope} selects injected/profile registry before fallback',
 f'{backend_endpoint} implements commands/list and calls list_with_preset',
 'rust/apps/web/src/backend.rs:2945-2950 maps the live agent scope to its preset generation key',
 f'{factory_lines} provides commands service and binds JS mirror to same runtime',
 f'{mirror_lines} registers captured legacy command definitions into that runtime',
 f'{sort_lines} produces name-sorted descriptors',
 'rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-280 creates the preset routing scope',
 'rust/crates/cordis/src/js_bridge/node_worker.rs:5722 reads agentPresetRoutingScope into activation.commandScope and lines 3296-3320 capture command registrations with that routing key',
]

defects=[]
product_defects=[]
if passall:
    fleet_classification='fixed at exact central 725e33f2: the fleet57 residual exact-catalog failure no longer reproduces; no fleet45 overlap because fleet45 passed exact catalog/no-404'
elif comparison:
    if comparison.get('http_status')==404:
        actual_text='commands/list returned HTTP 404 despite inventory-derived route registration.'
        classif='new 404 regression relative to fleet57 (fleet57 returned HTTP 200); no fleet45 overlap because fleet45 passed exact catalog/no-404'
        defect_status='new'
    else:
        actual_text=(f"commands/list returned HTTP {comparison.get('http_status')} result.ok={comparison.get('result_ok')} "
                     f"with names {actual_names}; missing {missing}; unexpected {unexpected}. session/create returned agentPreset={create_agent_preset}.")
        if actual_names==['export','feedback','permission']:
            actual_text += ' The returned export/feedback/permission rows individually match oracle metadata, but the catalog is not the exact six-row oracle catalog.'
            classif=('residual exact-catalog failure from fleet57 (and fleet55/fleet56) in effectively unchanged form: the fleet54 disconnected-registry '
                     'seam is statically fixed and the route no longer 404s, but preset-scoped compact/goal/plan remain absent; '
                     'no fleet45 overlap because fleet45 passed exact catalog/no-404')
            defect_status='residual'
        else:
            classif='changed exact-catalog failure relative to fleet57; requires product triage; no fleet45 overlap because fleet45 passed exact catalog/no-404'
            defect_status='changed'
    defect={'id':'commands-list-catalog-mismatch','status':defect_status,'severity':'high','surface':'Remote unary commands/list exact catalog','classification':classif,'expected':'HTTP 200 result.ok=true and result.value exactly equal to oracle-catalog.expected.json: six name-sorted descriptors compact/export/feedback/goal/permission/plan with oracle metadata; input.attachments present only when true.','actual':actual_text,'response_body':(response.get('body_text') or '')[:4000],'oracle_refs':oracle_refs,'candidate_refs':candidate_refs,'reproduction':repro}
    defects.append(defect); product_defects.append(defect)
    fleet_classification=classif
else:
    defects.append({'id':'runtime-measurement-blocked','status':'blocked','severity':'unknown','surface':'runtime validation','classification':'environmental/serialization blocker, not a product defect','expected':'fresh exact-binary runtime measurement','actual':runtime.get('error') or runtime.get('blocked_reason') or 'runtime measurement did not complete','reproduction':['Run python3 run_when_locked.py; it waits for /tmp/dsh58-runtime-lock then executes validate_runtime.py.']})
    fleet_classification='blocked: no current runtime verdict; static exact-candidate analysis passes no-404/reachability checks but is not final product-visible proof'
write('defects.json',defects)

# Focused runtime log excerpts.
log_excerpt=[]
for fn in ('host.stderr.log','host.stdout.log','validate_runtime.stderr.log','validate_runtime.stdout.log'):
    p=ART/fn
    if p.exists():
        txt=p.read_text(errors='replace'); lines=txt.splitlines()
        picks=[re.sub(r'\x1b\[[0-9;]*m','',l) for l in lines if re.search(r'command|permission|composition activation|legacy module|legacy payload|fatal|error|warn',l,re.I)]
        log_excerpt.append(f'--- {fn} focused lines ({len(picks)} of {len(lines)}) ---')
        log_excerpt.extend(picks[-160:] if picks else lines[-80:])
(ART/'runtime-log-excerpts.txt').write_text('\n'.join(log_excerpt)+'\n')

body=(response.get('body_text') or '').strip()
if passall:
    verdict='PASS — no defects.'
    verdict_detail='Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true`, and decoded `result.value` exactly equaled the six-row TypeScript oracle catalog.'
elif comparison:
    verdict='FAIL — one exact-catalog defect.'
    if actual_names==['export','feedback','permission']:
        verdict_detail=(f"Fresh exact-candidate runtime `commands/list` returned HTTP {comparison.get('http_status')} with `result.ok=true` (no 404), "
                        f"but exact oracle equality is `false`: actual names are `{actual_names}`; preset-scoped `compact`, `goal`, and `plan` are missing.")
    else:
        verdict_detail=(f"Fresh exact-candidate runtime `commands/list` returned HTTP {comparison.get('http_status')}; exact oracle equality is false: "
                        f"actual names `{actual_names}`, missing `{missing}`, unexpected `{unexpected}`.")
else:
    verdict='BLOCKED — runtime measurement incomplete.'
    verdict_detail=f"Runtime measurement did not produce a commands/list comparison: {runtime.get('error') or runtime.get('blocked_reason') or 'incomplete'}. Static exact-candidate analysis passes the no-404 control-flow checks, but this lane does not claim current runtime confirmation."

probe_lines=[]
for p in probes.get('probes',[]):
    probe_lines.append(f"- `{p.get('probe_rpc')}` at `{p.get('request_started_at')}`: HTTP `{p.get('http_status')}`, result.ok=`{p.get('result_ok')}`, exact=`{p.get('exact_oracle_catalog_equal')}`, names=`{p.get('actual_names')}`")
if not probe_lines: probe_lines=['- No additional probes recorded.']

oracle_lines='\n'.join([
 '- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.',
 '- `packages/interaction/commands/src/index.ts:195-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.',
 '- `packages/compaction/command-compact/src/index.ts:104-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.',
 '- `packages/session-query/session-log-export/src/index.ts:83-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.',
 '- `packages/feedback/command-feedback/src/index.ts:122-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.',
 '- `packages/goal/command-goal/src/index.ts:195-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.',
 '- `packages/interaction/permission-presets/src/index.ts:265-266`: `permission`, input hint `<preset>`.',
 '- `packages/plan/plan-mode/src/index.ts:252-253`: `plan`, input hint `[off|message]`, attachments true.',
])
static_lines='\n'.join([
 f'- `{desktop_extract}` extracts the booted profile `commands` service and fails loud if absent.',
 f'- `{desktop_remote}` as `BrowserBackendOptions.command_runtime`.',
 f'- `{backend_scope}` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `{backend_endpoint}` implements `commands/list` and reads that live registry.',
 '- `rust/apps/web/src/backend.rs:2945-2950` maps the live agent scope to the preset generation key.',
 f'- `{factory_lines}` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:{line("profile_commands_service","creates_profile_registry")}` constructs it.',
 f'- `{mirror_lines}` registers captured legacy-JS command definitions into that mirror-bound runtime.',
 f'- `{sort_lines}` produces name-sorted descriptors; `types.rs:{line("wire_shape","input_attachments_skip_none")}` omits absent `input.attachments` and `types.rs:{line("wire_shape","descriptor_struct")}` uses camelCase optional descriptor fields.',
 f'- `{route_lines}` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:{line("router_404","lookup")}-{line("router_404","not_found")}` returns 404 only when the endpoint is absent.',
 '- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-280` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:5722` maps `agentPresetRoutingScope` to `activation.commandScope`; `node_worker.rs:3296-3320` captures scoped command registrations.',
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

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `{binary.get('candidate_commit')}`
- Binary built at: `{binary.get('built_at')}`
- `dsh` sha256: `{binary['files']['dsh']['sha256']}` (exact manifest match: `{binary['files']['dsh']['sha256_match']}`)
- `dsh-gpui` sha256: `{binary['files']['dsh-gpui']['sha256']}` (exact manifest match: `{binary['files']['dsh-gpui']['sha256_match']}`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `{binary.get('runtime_source_head')}`; clean={binary.get('runtime_source_clean')}
- Payload-generation evidence: `payload-generation-hash-check.json` ({payload.get('entry_count')} entries -> `{payload.get('generation_key')}`, packages={payload.get('packages_reported')}); see runtime note below; no payload content was copied into artifacts.
- Lock evidence:

```text
{locktxt.strip()}
```

- Launch: `{runtime.get('launch_at')}`
- Host ready: `{runtime.get('ready_at')}`
- `session/create`: HTTP `{runtime.get('session_create_status')}`, result.ok=`{runtime.get('session_create_result_ok')}`, agentPreset=`{create_agent_preset}`
- Canonical `commands/list`: request `{comparison.get('request_started_at')}`, response `{comparison.get('response_finished_at')}`, HTTP `{comparison.get('http_status')}`
- Shutdown return code: `{runtime.get('shutdown_returncode')}`; finished `{runtime.get('finished_at')}`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the evidence surface.

The runtime measurement uses a lane-private temporary `DSH_HOME` and removes that temporary tree. It {payload_runtime_note}. No payload cache, binary, node_modules tree, target directory, or large runtime state is copied into artifacts. `legacy-payload-materializer.config.snapshot.json`, when present, is a small config snapshot only.

## Runtime result

Machine evidence:

- `session-create-response.json`: session creation response
- `commands-list-response.json`: canonical unary catalog response
- `commands-list-comparison.json`: exact comparison against `oracle-catalog.expected.json`
- `commands-list-row-comparison.json`: per-name membership/metadata comparison
- `commands-list-probes.json`: non-authoritative later probes for race characterization
- `runtime-summary.json`: launch and shutdown facts
- `runtime-evidence.jsonl`: exact event sequence
- `commands.txt`: exact validation commands

Statuses: no-404=`{not404}`, HTTP success=`{http_success}`, result.ok=`{result_ok}`, exact catalog=`{exact}`, ordering exact=`{ordering_exact}`, metadata exact=`{metadata_exact}`, actual names=`{actual_names}`.

Additional probes (canonical verdict remains the first response):

{chr(10).join(probe_lines)}

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

{oracle_lines}

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, {sum(1 for x in embedded if x['byte_identical'])}/{len(embedded)} exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show {COMMIT}:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

{static_lines}

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `{COMMIT}` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend.

## Mechanical fleet57→fleet58 comparison

Immediate-baseline commit: `{FLEET57}`. `fleet57-to-fleet58-relevant-file-comparison.json` covers 16 command-relevant files: {len(unchanged)} byte-identical, changed files `{changed}`. Focused snippet comparison (`fleet57-to-fleet58-command-seam-snippet-comparison.json`) has {snippet_identical}/{snippet_total} byte-identical windows. The one non-identical focused window is the desktop backend-options block because adjacent LLM/default-model fields changed; the exact `command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),` injection line remains present at current `rust/apps/dsh/src/desktop_remote.rs:{line('desktop_remote_profile','injects_profile_commands')}`. Backend command-runtime selection, endpoint implementation, preset-scope mapping, mirror registration, runtime sorting, worker command capture, and preset-scope creation snippets are byte-identical where compared. Full diff: `fleet57-to-fleet58-relevant.diff`.

## Preset-scoped membership analysis

The missing rows in the fleet57 failure mode are exactly the commands declared inside agent-preset plugin rows, while the returned rows are the globally composed commands. Static preset-scoped path evidence is recorded in `preset-scope-catalog-analysis.json`:

- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47`: `command-goal` inside preset plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:56-57`: `plan-mode` inside the preset planning group.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:80-81`: `command-compact` inside the preset compaction group.
- `rust/crates/bundle/web-app/oracle/cordis.patch.yml:597-617`: host-plane `command-goal`, `plan-mode`, and `command-compact` rows disabled because presets own those commands.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-280`: preset plugin rows activate in a scoped loader realm with a routing scope.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3296-3320`: the JS bridge captures command registrations with `activation.commandScope` as `routingKey`.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149`: captures mirror into `CommandRuntime` under `ScopeKey::preset(routing_key)`.
- `rust/apps/web/src/backend.rs:2945-2950` and `{backend_endpoint}`: the endpoint derives the live agent preset and calls `list_with_preset`.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam.
- Fleet55/fleet56/fleet57 measured HTTP 200 with `export/feedback/permission` only after the disconnected seam fix.
- At `{COMMIT}`: {fleet_classification}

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

No product source was edited, no commit/push/PR was made, and no manual cargo build/test suite/dependency-install command/worktree was run. Runtime validation {payload_runtime_note}; that temporary home was deleted after measurement. No binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, small diffs, and JSON only. Temporary runtime state was removed by the runner.
'''
(ART/'evidence.md').write_text(md)

result={
 'lane':LANE,
 'status':status,
 'candidate_commit':COMMIT,
 'central_commit':COMMIT,
 'oracle_repo_head':static['oracle_repo_head'],
 'artifact_dir':str(ART),
 'generated_at':now,
 'binary_built_at':binary.get('built_at'),
 'defect_count':len(product_defects),
 'summary':verdict_detail,
 'runtime':runtime,
 'static':checks,
 'oracle_expected_catalog':expected,
 'commands_list_comparison':comparison,
 'commands_list_probes':probes,
 'pass_fail_matrix':matrix,
 'defects':defects,
 'fleet57_baseline_commit':FLEET57,
 'fleet57_to_fleet58_comparison':{'unchanged_files':unchanged,'changed_files':changed,'focused_snippet_windows_identical':snippet_identical,'focused_snippet_windows_total':snippet_total},
 'fleet45_fleet57_overlap_classification':fleet_classification,
 'artifact_notes':{'product_source_edited':False,'commits_or_prs':False,'manual_cargo_builds_or_dependency_install_commands':False,'runtime_lock':'/tmp/dsh58-runtime-lock','large_runtime_state_copied':False,'payload_runtime_note':payload_runtime_note,'screenshot_note':'No screenshot: HTTP/Remote catalog lane; machine-readable unary response is the evidence surface.'}
}
write('result.json',result)
print(json.dumps({'status':status,'defect_count':len(product_defects),'exact':exact,'not404':not404,'actual_names':actual_names},indent=2))
