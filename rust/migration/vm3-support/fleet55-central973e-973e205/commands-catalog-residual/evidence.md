# commands-catalog-residual evidence

Generated: 2026-11-29T12:37:06.058871Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — one exact-catalog defect.** Fresh exact-candidate runtime `commands/list` returned HTTP 200 with `result.ok=true` (no 404), but exact oracle equality is false: actual names are `export`, `feedback`, `permission`; preset-scoped `compact`, `goal`, and `plan` are missing.

Measured response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[{"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},{"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},{"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}}]}}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Binary built at: `2026-11-29T12:16:25.255056+00:00`
- `dsh` sha256: `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b` (exact manifest match: `true`)
- `dsh-gpui` sha256: `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a` (exact manifest match: `true`)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; clean=true
- Lock evidence:

```text
2026-11-29T12:31:32.524493Z acquired runtime lock pid=31097
2026-11-29T12:31:36.073300Z validation rc=2; releasing lock if still owned
```

- Launch: `2026-11-29T12:31:33.368954Z`
- Host ready: `2026-11-29T12:31:35.902335Z`
- `session/create`: HTTP `200`, result.ok=`true`
- `commands/list`: request `2026-11-29T12:31:35.943622Z`, response `2026-11-29T12:31:35.943956Z`, HTTP `200`
- Shutdown return code: `0`; finished `2026-11-29T12:31:36.054474Z`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the evidence surface.

The runtime measurement used a lane-private temporary `DSH_HOME` with symlinks to the same immutable legacy payload generation plus a small path-rewritten marker, exactly as in the fleet54 harness, then removed that temporary tree. No payload cache, binary, node_modules tree, target directory, or large runtime state was copied into artifacts.

## Runtime result

Machine evidence:

- `session-create-response.json`: session creation response
- `commands-list-response.json`: unary catalog response
- `commands-list-comparison.json`: exact comparison against `oracle-catalog.expected.json`
- `runtime-summary.json`: launch and shutdown facts
- `runtime-evidence.jsonl`: exact event sequence

Statuses: no-404=`true`, HTTP success=`true`, result.ok=`true`, exact catalog=`false`, actual names=`['export', 'feedback', 'permission']`.

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:205-208`: input normalization serializes `attachments` only when exactly true.
- `packages/compaction/command-compact/src/index.ts:103-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:82-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:121-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, input hint `<text>`.
- `packages/goal/command-goal/src/index.ts:194-196`: `goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:264-266`: `permission`, input hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:251-253`: `plan`, input hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact when the static check passes. Catalog behavior is therefore not attributable to payload literal drift.

## Exact-candidate static seam status

Exact candidate source was inspected only through `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

- `rust/apps/dsh/src/desktop.rs:197-199` extracts the booted profile `commands` service and fails loud if absent; `desktop.rs:214-218` passes it in `DesktopProfileRuntime`.
- `rust/apps/dsh/src/desktop_remote.rs:761` carries `pub commands: Arc<CommandRuntime>` and `desktop_remote.rs:797` injects it as `BrowserBackendOptions.command_runtime`.
- `rust/apps/web/src/backend.rs:2750-2753` selects the injected runtime, then a directly supplied profile runtime, and only then an empty default; `backend.rs:5666-5678` implements `commands/list` and reads that live registry.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1219-1224` provides service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1239` constructs it.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149` registers captured legacy-JS command definitions into that mirror-bound runtime.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:676-688` produces name-sorted descriptors; `types.rs:141` omits absent `input.attachments` and `types.rs:178-190` uses camelCase optional descriptor fields.
- `rust/apps/dsh/src/desktop_remote.rs:880-888` registers router routes from the dispatcher unary inventory; `rust/crates/host/src/rpc.rs:251-254` returns 404 only when the endpoint is absent.

The fleet54 defect was a disconnected registry seam: BrowserBackend constructed a private empty `CommandRuntime`, production composition never passed the booted profile `commands` service, and the endpoint read that private empty registry. At `973e20525b92dc7cd03d9f693c4dac30531dc9eb` that seam is statically fixed: desktop composition extracts the booted `commands` service and injects it into the backend. `fleet54-regression-comparison.json` mechanically compares the exact files across fleet54/fleet55. Runtime exact-catalog comparison above is the authoritative product-visible verdict.

## Preset-scoped membership analysis

The three missing rows are exactly the commands declared inside agent-preset plugin rows, while the three returned rows are the globally composed commands. Static preset-scoped path evidence:

- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-47`: `command-goal` inside preset plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:56-57`: `plan-mode` inside the preset planning group.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:80-81`: `command-compact` inside the preset compaction group.
- `rust/crates/boot/app-boot/src/units/u093a/presets.rs:264-282`: preset plugin rows activate in a scoped loader realm with an `agentPresetRoutingScope`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3239-3265`: the JS bridge captures command registrations with `activation.commandScope` as `routingKey`.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-149`: captures mirror into `CommandRuntime` under `ScopeKey::preset(routing_key)`.
- `rust/apps/web/src/backend.rs:5673-5678`: the endpoint derives the live agent preset and calls `list_with_preset`.

`preset-scope-catalog-analysis.json` records this path. The fleet55 `commands-compact-export-feedback-residual` lane independently observed the same three-name catalog and then resolved `/compact` moments later, corroborating a preset-scoped catalog/execution inconsistency; that adjacent observation is corroborating context only, while this lane's own response above is the primary verdict evidence.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53/fleet54 measured HTTP 200 with `value=[]` and proved the disconnected endpoint registry seam.
- At this candidate the disconnected seam is statically fixed and globally registered commands now reach the endpoint. Final product-visible classification: **residual exact-catalog failure in changed form**, because preset-scoped `compact`/`goal`/`plan` are still absent. See `defects.json` for precise classification.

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

1. Acquire `/tmp/dsh55-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet55-runtime/build-manifest.json` candidate and binary hashes/sizes.
3. Run `sh run_when_locked.sh`; it launches `/Users/devin/dsh-fleet55-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. The runner POSTs `/api/session/create` with `{"request":{"cwd":"<temp workspace>"}}` under the desktop cookie.
5. The runner POSTs `/api/commands/list` with `{"agentId":"<sessionId>"}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP `200`, result.ok=`true`, exact equality=`false`, actual names=`['export', 'feedback', 'permission']`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed by the runner.
