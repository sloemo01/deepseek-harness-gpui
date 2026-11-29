# commands-catalog-residual evidence

Generated: 2026-11-29T14:45:39.884999Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `725e33f29b3c3e336fa9aade145c7de68d95701b`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — one exact-catalog defect.** Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true` (no 404), but exact oracle equality is `false`: actual names are `['export', 'feedback', 'permission']`; preset-scoped `compact`, `goal`, and `plan` are missing.

Measured response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[{"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},{"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},{"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}}]}}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Binary built at: `2026-11-29T14:26:27.184922+00:00`
- `dsh` sha256: `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd` (exact manifest match: `True`)
- `dsh-gpui` sha256: `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda` (exact manifest match: `True`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`; clean=True
- Payload-generation evidence: `payload-generation-hash-check.json` (171 entries -> `d1d6fde956ba7769e3b77646`, packages=614); see runtime note below; no payload content was copied into artifacts.
- Lock evidence:

```text
2026-11-29T14:38:19.355723Z acquired runtime lock pid=34800
2026-11-29T14:38:38.225815Z validation rc=2; releasing lock if still owned
```

- Launch: `2026-11-29T14:38:20.033719Z`
- Host ready: `2026-11-29T14:38:31.934328Z`
- `session/create`: HTTP `200`, result.ok=`True`, agentPreset=`standard`
- Canonical `commands/list`: request `2026-11-29T14:38:31.942132Z`, response `2026-11-29T14:38:31.942479Z`, HTTP `200`
- Shutdown return code: `0`; finished `2026-11-29T14:38:34.558168Z`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the evidence surface.

The runtime measurement uses a lane-private temporary `DSH_HOME` and removes that temporary tree. It found no complete shared immutable payload generation at launch, so the production binary performed its normal first-launch legacy-payload materialization inside the lane-private temporary home. No payload cache, binary, node_modules tree, target directory, or large runtime state is copied into artifacts. `legacy-payload-materializer.config.snapshot.json`, when present, is a small config snapshot only.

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

Statuses: no-404=`True`, HTTP success=`True`, result.ok=`True`, exact catalog=`False`, ordering exact=`False`, metadata exact=`False`, actual names=`['export', 'feedback', 'permission']`.

Additional probes (canonical verdict remains the first response):

- `commands-catalog-list-probe-500ms` at `2026-11-29T14:38:32.448361Z`: HTTP `200`, result.ok=`True`, exact=`False`, names=`['export', 'feedback', 'permission']`
- `commands-catalog-list-probe-2s` at `2026-11-29T14:38:34.455510Z`: HTTP `200`, result.ok=`True`, exact=`False`, names=`['export', 'feedback', 'permission']`

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:195-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.
- `packages/compaction/command-compact/src/index.ts:104-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:83-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:122-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.
- `packages/goal/command-goal/src/index.ts:195-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:265-266`: `permission`, input hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:252-253`: `plan`, input hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

- `rust/apps/dsh/src/desktop.rs:203-204` extracts the booted profile `commands` service and fails loud if absent.
- `rust/apps/dsh/src/desktop_remote.rs:813 carries the profile runtime and line 851 injects it` as `BrowserBackendOptions.command_runtime`.
- `rust/apps/web/src/backend.rs:2788-2790` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `rust/apps/web/src/backend.rs:5812-5825` implements `commands/list` and reads that live registry.
- `rust/apps/web/src/backend.rs:2945-2950` maps the live agent scope to the preset generation key.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1221` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-151` registers captured legacy-JS command definitions into that mirror-bound runtime.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:179` uses camelCase optional descriptor fields.
- `rust/apps/dsh/src/desktop_remote.rs:930-938` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:251-254` returns 404 only when the endpoint is absent.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-280` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:5722` maps `agentPresetRoutingScope` to `activation.commandScope`; `node_worker.rs:3296-3320` captures scoped command registrations.

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `725e33f29b3c3e336fa9aade145c7de68d95701b` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend.

## Mechanical fleet57→fleet58 comparison

Immediate-baseline commit: `4265dcaee0524760e053106a80a1dab890e3831f`. `fleet57-to-fleet58-relevant-file-comparison.json` covers 16 command-relevant files: 11 byte-identical, changed files `['rust/apps/web/src/backend.rs', 'rust/apps/dsh/src/desktop_remote.rs', 'rust/apps/dsh-gpui/src/main.rs', 'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs', 'rust/crates/cordis/src/js_bridge/node_worker.rs']`. Focused snippet comparison (`fleet57-to-fleet58-command-seam-snippet-comparison.json`) has 11/12 byte-identical windows. The one non-identical focused window is the desktop backend-options block because adjacent LLM/default-model fields changed; the exact `command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),` injection line remains present at current `rust/apps/dsh/src/desktop_remote.rs:851`. Backend command-runtime selection, endpoint implementation, preset-scope mapping, mirror registration, runtime sorting, worker command capture, and preset-scope creation snippets are byte-identical where compared. Full diff: `fleet57-to-fleet58-relevant.diff`.

## Preset-scoped membership analysis

The missing rows in the fleet57 failure mode are exactly the commands declared inside agent-preset plugin rows, while the returned rows are the globally composed commands. Static preset-scoped path evidence is recorded in `preset-scope-catalog-analysis.json`:

- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47`: `command-goal` inside preset plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:56-57`: `plan-mode` inside the preset planning group.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:80-81`: `command-compact` inside the preset compaction group.
- `rust/crates/bundle/web-app/oracle/cordis.patch.yml:597-617`: host-plane `command-goal`, `plan-mode`, and `command-compact` rows disabled because presets own those commands.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-280`: preset plugin rows activate in a scoped loader realm with a routing scope.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3296-3320`: the JS bridge captures command registrations with `activation.commandScope` as `routingKey`.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149`: captures mirror into `CommandRuntime` under `ScopeKey::preset(routing_key)`.
- `rust/apps/web/src/backend.rs:2945-2950` and `rust/apps/web/src/backend.rs:5812-5825`: the endpoint derives the live agent preset and calls `list_with_preset`.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam.
- Fleet55/fleet56/fleet57 measured HTTP 200 with `export/feedback/permission` only after the disconnected seam fix.
- At `725e33f29b3c3e336fa9aade145c7de68d95701b`: residual exact-catalog failure from fleet57 (and fleet55/fleet56) in effectively unchanged form: the fleet54 disconnected-registry seam is statically fixed and the route no longer 404s, but preset-scoped compact/goal/plan remain absent; no fleet45 overlap because fleet45 passed exact catalog/no-404

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status |
| --- | --- |
| Binary freshness | pass |
| Oracle catalog metadata | pass |
| Embedded oracle payloads | pass |
| Candidate descriptor sort/wire shape | pass |
| commands/list no-404 control flow | pass |
| fleet54 disconnected registry seam | pass |
| fleet57 command-seam drift review | pass |
| session/create prerequisite | pass |
| commands/list runtime no-404 | pass |
| commands/list exact six-command catalog | fail |
| commands/list ordering | fail |
| commands/list metadata | fail |

## Reproduction

1. Acquire /tmp/dsh58-runtime-lock without stealing ownership.
2. Verify /Users/devin/dsh-fleet58-runtime/build-manifest.json candidate and binary sha256/size.
3. Run python3 run_when_locked.py; it launches /Users/devin/dsh-fleet58-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.
4. POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.
5. POST /api/commands/list with {"agentId":"<sessionId>"}.
6. Compare decoded result.value exactly with oracle-catalog.expected.json.

Observed: HTTP `200`, result.ok=`True`, exact equality=`False`, actual names=`['export', 'feedback', 'permission']`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, and no manual cargo build/test suite/dependency-install command/worktree was run. Runtime validation found no complete shared immutable payload generation at launch, so the production binary performed its normal first-launch legacy-payload materialization inside the lane-private temporary home; that temporary home was deleted after measurement. No binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, small diffs, and JSON only. Temporary runtime state was removed by the runner.
