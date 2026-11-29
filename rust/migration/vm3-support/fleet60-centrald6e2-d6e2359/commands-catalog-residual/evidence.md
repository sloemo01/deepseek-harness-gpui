# commands-catalog-residual evidence

Generated: 2026-11-29T15:35:00.429538Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — one exact-catalog defect.** Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true` (no 404), but exact oracle equality is `false`: actual names are `['export', 'feedback', 'permission']`; preset-scoped `compact`, `goal`, and `plan` are missing.

Measured response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[{"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},{"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},{"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}}]}}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Binary built at: `2026-11-29T15:20:18.665153+00:00`
- `dsh` sha256: `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` (exact manifest match: `True`)
- `dsh-gpui` sha256: `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` (exact manifest match: `True`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`; clean=True
- Payload-generation evidence: `payload-generation-hash-check.json` (171 entries -> `fca1598b06715c9272f37d16`, packages=614, scannedFiles=1306); no payload content was copied into artifacts.
- Lock evidence:

```text
2026-11-29T15:29:16.729495Z acquired runtime lock pid=24269
2026-11-29T15:29:22.398902Z validation rc=2; releasing lock if still owned
```

- Launch: `2026-11-29T15:29:17.154057Z`
- Host ready: `2026-11-29T15:29:19.767637Z`
- `session/create`: HTTP `200`, result.ok=`True`, agentPreset=`standard`
- Canonical `commands/list`: request `2026-11-29T15:29:19.775358Z`, response `2026-11-29T15:29:19.775756Z`, HTTP `200`
- Shutdown return code: `0`; finished `2026-11-29T15:29:22.390267Z`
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

Statuses: no-404=`True`, HTTP success=`True`, result.ok=`True`, exact catalog=`False`, ordering exact=`False`, metadata exact=`False`, present-row metadata exact=`True`, actual names=`['export', 'feedback', 'permission']`.

Additional probes (canonical verdict remains the first response):

- `commands-catalog-list-probe-500ms` at `2026-11-29T15:29:20.285792Z`: HTTP `200`, result.ok=`True`, exact=`False`, names=`['export', 'feedback', 'permission']`
- `commands-catalog-list-probe-2s` at `2026-11-29T15:29:22.288325Z`: HTTP `200`, result.ok=`True`, exact=`False`, names=`['export', 'feedback', 'permission']`

## Browser host and raw HTTP/JSON-RPC comparison

The oracle browser RPC client posts unary envelopes shaped as `{type:"client-request",rpcId,method,payload}` to `/api/<endpoint>` and requires a matching `server-response` rpcId (`packages/client/connection/src/client/rpc.ts:30-58`; host envelope handling `packages/client/connection/src/rpc-host.ts`). The measured candidate request in `commands-list-response.json` used exactly `POST /api/commands/list`, method `commands/list`, `payload.args.agentId`, echoed rpcId `commands-catalog-list-1`, HTTP 200, and `type:"server-response"`.

The oracle browser command directory awaits `ctx.remote.commands.list(sessionId)` at `packages/client/ui-commands/src/client/service.ts:110` and then applies menu grouping/usage ordering (`presentation.ts:18-22,66-85`): file/goal/plan/feedback in Add, then compact/permission/model/export and other rows in Commands. The native GPUI consumer at `rust/apps/dsh-gpui/src/main.rs:12113-12142` calls unary `commands/list` with `{"agentId": session_id}`; `main.rs:12824-12890` applies the corresponding built-in menu ordering. Thus custom menu ordering is intentional and separate from the authoritative backend catalog ordering, which remains oracle name-sort order. See `browser-native-host-behavior-comparison.json`.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:195-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.
- `packages/compaction/command-compact/src/index.ts:102-107`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:81-88`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:120-127`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.
- `packages/goal/command-goal/src/index.ts:193-199`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:263-268`: `permission`, input hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:250-255`: `plan`, input hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

- `rust/apps/dsh/src/desktop.rs:203-204` extracts the booted profile `commands` service and fails loud if absent.
- `rust/apps/dsh/src/desktop_remote.rs:813` carries the profile runtime and line 851 injects it as `BrowserBackendOptions.command_runtime`.
- `rust/apps/web/src/backend.rs:2788-2790` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `rust/apps/web/src/backend.rs:5812-5825` implements `commands/list` and reads that live registry.
- `rust/apps/web/src/backend.rs:2945-2950` maps the live agent scope to the preset generation key.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1221` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-151` registers captured legacy-JS command definitions into that mirror-bound runtime.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:179` uses camelCase optional descriptor fields.
- `rust/apps/dsh/src/desktop_remote.rs:930-938` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:251-254` returns 404 only when the endpoint is absent.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-287` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:5734` maps `agentPresetRoutingScope` to `activation.commandScope`; `node_worker.rs:3307-3320` captures scoped command registrations.

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `d6e23593aa48c69ef4e823a842eaddb61d2ad200` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend.

## Mechanical fleet58→fleet60 comparison

Immediate prior complete baseline: `725e33f29b3c3e336fa9aade145c7de68d95701b`. `fleet58-to-fleet60-relevant-file-comparison.json` covers 16 command-relevant files: 11 byte-identical, changed files `['rust/apps/web/src/backend.rs', 'rust/apps/dsh/src/desktop_remote.rs', 'rust/apps/dsh-gpui/src/main.rs', 'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs', 'rust/crates/cordis/src/js_bridge/node_worker.rs']`. Focused snippet comparison (`fleet58-to-fleet60-command-seam-snippet-comparison.json`) has 12/12 byte-identical windows, including command-runtime injection/selection, endpoint implementation, preset-scope mapping, mirror registration, runtime sorting, worker command capture, and preset-scope creation. The changed files carry the post-fleet58 permission/runtime-context and adjacent native work, but the focused command seams did not drift. Full diff: `fleet58-to-fleet60-relevant.diff`.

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
- At `d6e23593aa48c69ef4e823a842eaddb61d2ad200`: residual exact-catalog failure in effectively unchanged form: the route no longer 404s and the disconnected-registry seam remains fixed, but preset-scoped compact/goal/plan remain absent. No new command-catalog defect beyond this residual was identified.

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
| fleet58→fleet60 command-seam drift | pass |
| Browser/native wire behavior | pass |
| session/create prerequisite | pass |
| commands/list runtime no-404 | pass |
| commands/list exact six-command catalog | fail |
| commands/list ordering | fail |
| commands/list metadata | fail |

## Reproduction

1. Acquire /tmp/dsh60-runtime-lock without stealing ownership.
2. Verify /Users/devin/dsh-fleet60-runtime/build-manifest.json candidate and binary sha256/size.
3. Run python3 run_when_locked.py; it launches /Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project> through validate_runtime.py with fd-3 control socket.
4. POST /api/session/create with {"request":{"cwd":"<temp workspace>"}}.
5. POST /api/commands/list with {"agentId":"<sessionId>"} using the oracle client-request envelope.
6. Compare decoded result.value exactly with oracle-catalog.expected.json.

Observed: HTTP `200`, result.ok=`True`, exact equality=`False`, actual names=`['export', 'feedback', 'permission']`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no branch was switched, and no manual cargo build/test suite/dependency-install command/worktree was run. The runtime lock was acquired without stealing ownership and released after process-tree shutdown. Lane temporary payload/keyprobe state was removed (`temp-cleanup.txt`). Artifacts are scripts, text logs, source excerpts, small diffs, and JSON only. The ephemeral lane host URL token in copied logs is redacted.
