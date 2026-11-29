# commands-catalog-residual evidence

Generated: 2026-11-29T13:13:45.285825Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `71192adb8480ad4c6102f808a241edc620829e61`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — one exact-catalog defect.** Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true` (no 404), but exact oracle equality is `false`: actual names are `['export', 'feedback', 'permission']`; preset-scoped `compact`, `goal`, and `plan` are missing.

Measured response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[{"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},{"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},{"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}}]}}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- Binary built at: `2026-11-29T13:05:31.842708+00:00`
- `dsh` sha256: `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649` (exact manifest match: `True`)
- `dsh-gpui` sha256: `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461` (exact manifest match: `True`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `71192adb8480ad4c6102f808a241edc620829e61`; clean=True
- Lock evidence:

```text
2026-11-29T13:09:05.061740Z acquired runtime lock pid=15869
2026-11-29T13:09:08.666038Z validation rc=2; releasing lock if still owned
```

- Launch: `2026-11-29T13:09:05.352999Z`
- Host ready: `2026-11-29T13:09:08.495960Z`
- `session/create`: HTTP `200`, result.ok=`True`
- `commands/list`: request `2026-11-29T13:09:08.541880Z`, response `2026-11-29T13:09:08.542226Z`, HTTP `200`
- Shutdown return code: `0`; finished `2026-11-29T13:09:08.647960Z`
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

Statuses: no-404=`True`, HTTP success=`True`, result.ok=`True`, exact catalog=`False`, actual names=`['export', 'feedback', 'permission']`.

The returned `export`, `feedback`, and `permission` rows individually match the oracle metadata. The exact-catalog failure is membership/ordering of the full catalog: preset-scoped `compact`, `goal`, and `plan` are absent.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:207-218`: input normalization serializes `attachments` only when exactly true and projects descriptors.
- `packages/compaction/command-compact/src/index.ts:104-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:83-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:122-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.
- `packages/goal/command-goal/src/index.ts:195-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:265-266`: `permission`, input hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:252-253`: `plan`, input hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show 71192adb8480ad4c6102f808a241edc620829e61:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

- `rust/apps/dsh/src/desktop.rs:198-199` extracts the booted profile `commands` service and fails loud if absent.
- `rust/apps/dsh/src/desktop_remote.rs:761` carries `pub commands: Arc<CommandRuntime>` and `desktop_remote.rs:798` injects it as `BrowserBackendOptions.command_runtime`.
- `rust/apps/web/src/backend.rs:2759-2762` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `backend.rs:5685-5698` implements `commands/list` and reads that live registry.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149` registers captured legacy-JS command definitions into that mirror-bound runtime.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:178-190` uses camelCase optional descriptor fields.
- `rust/apps/dsh/src/desktop_remote.rs:876-889` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs` returns 404 only when the endpoint is absent.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:269-278` creates a preset routing scope; `rust/crates/cordis/src/js_bridge/node_worker.rs:3240-3256` captures registrations under `activation.commandScope`; `backend.rs:2898-2903` maps live agent scopes to preset generation keys.

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `71192adb8480ad4c6102f808a241edc620829e61` that seam remains statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend. `fleet55-regression-comparison.json` mechanically compares the exact files across fleet55/fleet56. Runtime exact-catalog comparison above is the authoritative product-visible verdict.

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
- At `71192adb8480ad4c6102f808a241edc620829e61` the route still does not 404 and the same three global commands are returned, while the same three preset-scoped commands are missing. Final product-visible classification: **residual exact-catalog failure, effectively unchanged from fleet55**. See `defects.json` for precise classification.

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
| session/create prerequisite | pass |
| commands/list runtime no-404 | pass |
| commands/list exact six-command catalog | fail |
| commands/list ordering | fail |
| commands/list metadata | fail |

## Reproduction

1. Acquire `/tmp/dsh56-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet56-runtime/build-manifest.json` candidate and binary hashes/sizes.
3. Run `python3 run_when_locked.py`; it launches `/Users/devin/dsh-fleet56-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. The runner POSTs `/api/session/create` with `{"request":{"cwd":"<temp workspace>"}}` under the desktop cookie.
5. The runner POSTs `/api/commands/list` with `{"agentId":"<sessionId>"}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP `200`, result.ok=`True`, exact equality=`False`, actual names=`['export', 'feedback', 'permission']`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed by the runner.
