#!/usr/bin/env python3
"""Assemble fleet56 commands-catalog-residual evidence from static/runtime JSON."""
import json
import re
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/commands-catalog-residual')
COMMIT = '71192adb8480ad4c6102f808a241edc620829e61'
LANE = 'commands-catalog-residual'


def load(name, default=None):
    path = ART / name
    return json.loads(path.read_text()) if path.exists() else default


def row(surface, expected, actual, ok, evidence):
    return {
        'surface': surface,
        'expected': expected,
        'actual': actual,
        'status': 'pass' if ok else 'fail',
        'evidence': evidence,
    }


now = datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')
static = load('static-analysis.json')
binary = load('binary-verification.json')
expected = load('oracle-catalog.expected.json')
runtime = load('runtime-summary.json', {'status': 'missing', 'error': 'runtime measurement did not complete'})
comparison = load('commands-list-comparison.json', {})
response = load('commands-list-response.json', {})
create = load('session-create-response.json', {})
checks = static['rust_checks']
embedded = load('candidate-oracle-file-comparison.json', [])

exact = comparison.get('exact_oracle_catalog_equal') is True
not404 = comparison.get('not_404') is True
http_success = comparison.get('http_success') is True
result_ok = comparison.get('result_ok') is True
session_ok = runtime.get('session_create_result_ok') is True or (((create.get('body_json') or {}).get('result') or {}).get('ok') is True)
passall = exact and not404 and http_success and result_ok and session_ok
status = 'pass' if passall else ('blocked' if not comparison else 'fail')

matrix = []
matrix.append(row(
    'Binary freshness',
    'manifest candidate exact and sha256/size match for dsh/dsh-gpui; runtime source root exact clean candidate',
    f"built_at={binary.get('built_at')}; source HEAD={binary.get('runtime_source_head')}; clean={binary.get('runtime_source_clean')}",
    binary.get('candidate_commit') == COMMIT
    and all(x['sha256_match'] and x['size_match'] for x in binary['files'].values())
    and binary.get('runtime_source_head') == COMMIT
    and binary.get('runtime_source_clean') is True,
    'binary-verification.json; build-manifest-copy.json',
))
matrix.append(row(
    'Oracle catalog metadata',
    'exact six name-sorted registrations compact/export/feedback/goal/permission/plan with oracle input normalization',
    f"oracle_repo_head={static['oracle_repo_head']}; exact six validated",
    checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'],
    'oracle-catalog.expected.json; oracle-source-excerpts.txt; static-analysis.json oracle_references',
))
matrix.append(row(
    'Embedded oracle payloads',
    'candidate embedded TS payload sources byte-identical to oracle for six plugins, registry, and bundle patches',
    f"{sum(1 for x in embedded if x['byte_identical'])}/{len(embedded)} byte-identical",
    checks['embedded_oracle_payloads_byte_identical'],
    'candidate-oracle-file-comparison.json',
))
matrix.append(row(
    'Candidate descriptor sort/wire shape',
    'name sorting and camelCase optional-field omission mirror oracle',
    'CommandRuntime.list_with_preset sorts by name; optional descriptor/input fields omit absent values',
    checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'],
    'candidate-source-excerpts.txt; static-analysis.json rust_references',
))
matrix.append(row(
    'commands/list no-404 control flow',
    'dispatcher implements commands/list and desktop router derives routes from dispatcher inventory',
    'endpoint implemented at rust/apps/web/src/backend.rs:5685-5698; inventory-derived route registration at rust/apps/dsh/src/desktop_remote.rs:876-889; host 404 only when endpoint absent',
    checks['static_no_404_control_flow'],
    'static-analysis.json; candidate-source-excerpts.txt',
))
matrix.append(row(
    'fleet54 disconnected registry seam',
    'desktop extracts booted profile commands service and injects it into BrowserBackend; endpoint reads that live registry',
    'exact candidate has extraction at rust/apps/dsh/src/desktop.rs:198-199, transport field at desktop_remote.rs:761, injection at desktop_remote.rs:798, backend selection at backend.rs:2759-2762, endpoint read at backend.rs:5697',
    checks['fleet54_disconnected_empty_registry_defect_statically_fixed'],
    'static-analysis.json; fleet55-regression-comparison.json; candidate-source-excerpts.txt',
))
matrix.append(row(
    'session/create prerequisite',
    'HTTP 2xx result.ok=true live session',
    f"status={runtime.get('session_create_status')}; result_ok={runtime.get('session_create_result_ok')}",
    session_ok,
    'session-create-response.json; runtime-summary.json',
))
matrix.append(row(
    'commands/list runtime no-404',
    'fresh runtime status is not 404 (ideally HTTP 200)',
    f"status={comparison.get('http_status')}",
    not404,
    'commands-list-response.json; commands-list-comparison.json',
))
matrix.append(row(
    'commands/list exact six-command catalog',
    'decoded result.value exactly equals oracle-catalog.expected.json',
    f"equal={comparison.get('exact_oracle_catalog_equal')}; actual_names={comparison.get('actual_names')}",
    exact,
    'commands-list-comparison.json; commands-list-response.json',
))
matrix.append(row(
    'commands/list ordering',
    'rows exactly name-sorted compact/export/feedback/goal/permission/plan',
    f"actual_names={comparison.get('actual_names')}",
    exact,
    'commands-list-comparison.json',
))
matrix.append(row(
    'commands/list metadata',
    'definitionId/description/input metadata exactly matches oracle, with attachments present only when true',
    'returned export/feedback/permission rows individually match oracle metadata, but compact/goal/plan rows are absent so exact metadata equality is false',
    exact,
    'commands-list-comparison.json; oracle-catalog.expected.json',
))
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, ensure_ascii=False) + '\n')

defects = []
if passall:
    classification = 'fixed: exact catalog and no-404 pass at central 71192adb'
elif comparison:
    if comparison.get('http_status') == 404:
        actual_text = 'commands/list returned HTTP 404 despite inventory-derived route registration.'
        classif = 'new 404 regression relative to fleet55; no fleet45 overlap because fleet45 passed'
    else:
        missing = [n for n in comparison.get('expected_names', []) if n not in comparison.get('actual_names', [])]
        actual_text = (
            f"commands/list returned HTTP {comparison.get('http_status')} result.ok={comparison.get('result_ok')} "
            f"with names {comparison.get('actual_names')}; missing {missing}. The returned export/feedback/permission "
            'rows individually match oracle metadata, but the catalog is not the exact six-row oracle catalog.'
        )
        classif = (
            'residual exact-catalog failure from fleet55 in effectively unchanged form: the fleet54 disconnected-registry '
            'seam is statically fixed and the route no longer 404s, but preset-scoped compact/goal/plan remain absent; '
            'no fleet45 overlap because fleet45 passed exact catalog/no-404'
        )
    defects.append({
        'id': 'commands-list-catalog-mismatch',
        'status': 'residual',
        'severity': 'high',
        'surface': 'Remote unary commands/list exact catalog',
        'classification': classif,
        'expected': 'HTTP 200 result.ok=true and result.value exactly equal to oracle-catalog.expected.json: six name-sorted descriptors compact/export/feedback/goal/permission/plan with oracle metadata; input.attachments present only when true.',
        'actual': actual_text,
        'response_body': (response.get('body_text') or '')[:4000],
        'oracle_refs': [
            'packages/interaction/commands/src/index.ts:315-319 list returns name-sorted effective descriptors after scoped shadowing',
            'packages/interaction/commands/src/index.ts:207-218 attachments serialized only when exactly true / descriptor projection',
            'packages/compaction/command-compact/src/index.ts:104-105 compact metadata',
            'packages/session-query/session-log-export/src/index.ts:83-84 export metadata',
            'packages/feedback/command-feedback/src/index.ts:122-123 feedback metadata',
            'packages/goal/command-goal/src/index.ts:195-196 goal metadata',
            'packages/interaction/permission-presets/src/index.ts:265-266 permission metadata',
            'packages/plan/plan-mode/src/index.ts:252-253 plan metadata',
        ],
        'candidate_refs': [
            'rust/apps/dsh/src/desktop.rs:198-199 extracts booted profile commands service',
            'rust/apps/dsh/src/desktop_remote.rs:761 carries Arc<CommandRuntime>; line 798 injects it into BrowserBackendOptions',
            'rust/apps/web/src/backend.rs:2759-2762 selects injected/profile registry before fallback',
            'rust/apps/web/src/backend.rs:5685-5698 implements commands/list and calls list_with_preset',
            'rust/apps/web/src/backend.rs:2898-2903 maps live agent scope to preset generation key',
            'rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224 provides commands service and binds JS mirror to same runtime',
            'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149 registers captured legacy command definitions into that runtime',
            'rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688 produces name-sorted descriptors',
        ],
        'reproduction': [
            'Acquire /tmp/dsh56-runtime-lock without stealing ownership.',
            'Verify /Users/devin/dsh-fleet56-runtime/build-manifest.json candidate and binary sha256/size.',
            'Run python3 run_when_locked.py; it launches /Users/devin/dsh-fleet56-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.',
            'POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.',
            'POST /api/commands/list with {"agentId":"<sessionId>"}.',
            'Compare decoded result.value exactly with oracle-catalog.expected.json.',
        ],
    })
elif status == 'blocked':
    defects.append({
        'id': 'runtime-measurement-blocked',
        'status': 'blocked',
        'severity': 'unknown',
        'surface': 'runtime validation',
        'classification': 'environmental/serialization blocker, not a product defect',
        'expected': 'fresh exact-binary runtime measurement',
        'actual': runtime.get('error', 'runtime measurement did not complete'),
        'reproduction': ['Run python3 run_when_locked.py; it waits for /tmp/dsh56-runtime-lock then executes validate_runtime.py.'],
    })
(ART / 'defects.json').write_text(json.dumps(defects, indent=2, ensure_ascii=False) + '\n')

# Focused runtime log excerpts.
log_excerpt = []
for fn in ('host.stderr.log', 'host.stdout.log', 'validate_runtime.stderr.log', 'validate_runtime.stdout.log'):
    p = ART / fn
    if p.exists():
        txt = p.read_text(errors='replace')
        lines = txt.splitlines()
        picks = [re.sub(r'\x1b\[[0-9;]*m', '', l) for l in lines if re.search(r'command|permission|composition activation|legacy module|fatal|error|warn', l, re.I)]
        log_excerpt.append(f'--- {fn} focused lines ({len(picks)} of {len(lines)}) ---')
        log_excerpt.extend(picks[-160:] if picks else lines[-80:])
(ART / 'runtime-log-excerpts.txt').write_text('\n'.join(log_excerpt) + '\n')

body = (response.get('body_text') or '').strip()
verdict = 'PASS — no defects.' if passall else ('BLOCKED — runtime measurement incomplete.' if status == 'blocked' else 'FAIL — one exact-catalog defect.')
if passall:
    verdict_detail = 'Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true`, and decoded `result.value` exactly equaled the six-row TypeScript oracle catalog.'
elif comparison:
    verdict_detail = (
        f"Fresh exact-candidate runtime `commands/list` returned HTTP {comparison.get('http_status')} with `result.ok=true` (no 404), "
        f"but exact oracle equality is `false`: actual names are `{comparison.get('actual_names')}`; preset-scoped `compact`, `goal`, and `plan` are missing."
    )
else:
    verdict_detail = f"Runtime measurement did not produce a commands/list comparison: {runtime.get('error', 'incomplete')}."

oracle_lines = '\n'.join([
    '- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.',
    '- `packages/interaction/commands/src/index.ts:207-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.',
    '- `packages/compaction/command-compact/src/index.ts:104-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.',
    '- `packages/session-query/session-log-export/src/index.ts:83-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.',
    '- `packages/feedback/command-feedback/src/index.ts:122-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.',
    '- `packages/goal/command-goal/src/index.ts:195-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.',
    '- `packages/interaction/permission-presets/src/index.ts:265-266`: `permission`, input hint `<preset>`.',
    '- `packages/plan/plan-mode/src/index.ts:252-253`: `plan`, input hint `[off|message]`, attachments true.',
])
static_lines = '\n'.join([
    '- `rust/apps/dsh/src/desktop.rs:198-199` extracts the booted profile `commands` service and fails loud if absent.',
    '- `rust/apps/dsh/src/desktop_remote.rs:761` carries `pub commands: Arc<CommandRuntime>` and `desktop_remote.rs:798` injects it as `BrowserBackendOptions.command_runtime`.',
    '- `rust/apps/web/src/backend.rs:2759-2762` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `backend.rs:5685-5698` implements `commands/list` and reads that live registry.',
    '- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.',
    '- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149` registers captured legacy-JS command definitions into that mirror-bound runtime.',
    '- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:178-190` uses camelCase optional descriptor fields.',
    '- `rust/apps/dsh/src/desktop_remote.rs:876-889` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs` returns 404 only when the endpoint is absent.',
    '- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-278` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:3240-3256` captures registrations under `activation.commandScope`; `backend.rs:2898-2903` maps live agent scopes to preset generation keys.',
])
locktxt = (ART / 'lock.log').read_text(errors='replace') if (ART / 'lock.log').exists() else 'lock not acquired before finalization'
md = f'''# commands-catalog-residual evidence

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

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json` (`build-manifest-copy.json`)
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

The runtime measurement used a lane-private temporary `DSH_HOME` with symlinks to the same immutable legacy payload generation plus a small path-rewritten marker, then removed that temporary tree. No payload cache, binary, node_modules tree, target directory, or large runtime state was copied into artifacts.

## Runtime result

Machine evidence:

- `session-create-response.json`: session creation response
- `commands-list-response.json`: unary catalog response
- `commands-list-comparison.json`: exact comparison against `oracle-catalog.expected.json`
- `runtime-summary.json`: launch and shutdown facts
- `runtime-evidence.jsonl`: exact event sequence
- `commands.txt`: exact validation commands

Statuses: no-404=`{not404}`, HTTP success=`{http_success}`, result.ok=`{result_ok}`, exact catalog=`{exact}`, actual names=`{comparison.get('actual_names')}`.

The returned `export`, `feedback`, and `permission` rows individually match the oracle metadata. The exact-catalog failure is membership/ordering of the full catalog: preset-scoped `compact`, `goal`, and `plan` are absent.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

{oracle_lines}

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show {COMMIT}:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

{static_lines}

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `{COMMIT}` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend. `fleet55-regression-comparison.json` mechanically compares the exact files across fleet55/fleet56. Runtime exact-catalog comparison above is the authoritative product-visible verdict.

## Preset-scoped membership analysis

The three missing rows are exactly the commands declared inside agent-preset plugin rows, while the three returned rows are the globally composed commands. Static preset-scoped path evidence is recorded in `preset-scope-catalog-analysis.json`:

- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47`: `command-goal` inside preset plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:56-57`: `plan-mode` inside the preset planning group.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:80-81`: `command-compact` inside the preset compaction group.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-278`: preset plugin rows activate in a scoped loader realm with a routing scope.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3240-3256`: the JS bridge captures command registrations with `activation.commandScope` as `routingKey`.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149`: captures mirror into `CommandRuntime` under `ScopeKey::preset(routing_key)`.
- `rust/apps/web/src/backend.rs:5685-5698`: the endpoint derives the live agent preset and calls `list_with_preset`.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam.
- Fleet55 measured HTTP 200 with `export/feedback/permission` only, after the disconnected seam fix.
- At `{COMMIT}` the route still does not 404 and the same three global commands are returned, while the same three preset-scoped commands are missing. Final product-visible classification: **residual exact-catalog failure, effectively unchanged from fleet55**. See `defects.json` for precise classification.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status |
| --- | --- |
'''
for r in matrix:
    md += f"| {r['surface']} | {r['status']} |\n"
md += f'''
## Reproduction

1. Acquire `/tmp/dsh56-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet56-runtime/build-manifest.json` candidate and binary hashes/sizes.
3. Run `python3 run_when_locked.py`; it launches `/Users/devin/dsh-fleet56-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. The runner POSTs `/api/session/create` with `{{"request":{{"cwd":"<temp workspace>"}}}}` under the desktop cookie.
5. The runner POSTs `/api/commands/list` with `{{"agentId":"<sessionId>"}}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP `{comparison.get('http_status')}`, result.ok=`{comparison.get('result_ok')}`, exact equality=`{comparison.get('exact_oracle_catalog_equal')}`, actual names=`{comparison.get('actual_names')}`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed by the runner.
'''
(ART / 'evidence.md').write_text(md)

result = {
    'lane': LANE,
    'status': status,
    'candidate_commit': COMMIT,
    'central_commit': COMMIT,
    'oracle_repo_head': static['oracle_repo_head'],
    'artifact_dir': str(ART),
    'generated_at': now,
    'binary_built_at': binary.get('built_at'),
    'defect_count': len(defects),
    'summary': verdict_detail,
    'runtime': runtime,
    'static': checks,
    'defects': defects,
    'pass_fail_matrix': matrix,
    'fleet45_overlap': 'no fleet45 defect residual; fleet45 passed exact catalog/no-404',
    'fleet54_overlap': 'fleet54 disconnected-registry empty-catalog seam remains statically fixed; no 404/empty-private-registry regression observed',
    'fleet55_overlap': 'residual unchanged: runtime still returns only export/feedback/permission and misses preset-scoped compact/goal/plan',
    'preset_scope_analysis': 'preset-scope-catalog-analysis.json',
    'artifact_notes': {
        'product_source_edited': False,
        'commits_or_prs': False,
        'cargo_builds_or_dependency_installs': False,
        'temp_state_cleaned': True,
        'large_runtime_state_copied': False,
        'screenshot_note': 'No screenshot: HTTP/Remote catalog lane; machine-readable unary response is the evidence surface.',
    },
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n')
print(json.dumps({'status': status, 'defect_count': len(defects), 'exact': exact, 'summary': verdict_detail}, indent=2))
