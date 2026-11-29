# commands-catalog-residual evidence

Generated: 2026-11-29T11:15:14.505757Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `6839679c8d6163bd9a392e397c242a1b385b661f`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

FAIL. `commands/list` no longer 404s: the fresh exact-binary runtime returned HTTP 200 with `result.ok=true`. The same response returned `value=[]` rather than the exact six-command oracle catalog. This is a new regression relative to the passing fleet45/fleet47 catalog evidence and the fleet48 source shape, not a residual fleet45 defect.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`
- Manifest candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- Binary built at: `2026-11-29T10:56:56.692688+00:00`
- `dsh` sha256: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` (exact manifest match)
- `dsh-gpui` sha256: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed` (exact manifest match)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `6839679c8d6163bd9a392e397c242a1b385b661f`
- Lock acquired: `2026-11-29T11:11:59Z` by lane `commands-catalog-residual`, pid `73677`
- Launch: `2026-11-29T11:11:59.623600Z`
- Host ready: `2026-11-29T11:12:00.705765Z`
- `session/create` finished: `2026-11-29T11:12:00.714857Z`, HTTP 200
- `commands/list` request/response: `2026-11-29T11:12:00.715102Z` / `2026-11-29T11:12:00.715420Z`, HTTP 200
- Lock released: `2026-11-29T11:12:08Z`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the required evidence.
- Process/tree cleanup: pid 84723 verified absent; temp root `/tmp/dsh53-commands-catalog-u11uziil` verified removed.

Runner note: the first runtime runner inherited an artifact-path typo (`fleet53-central028-94dca89`) after both HTTP responses had been captured. The typo prevented only the in-process comparison/graceful shutdown step; the finally block killed the process tree. Raw response evidence was copied into this assigned artifact directory unchanged, the comparison was recomputed offline from those bytes, and the runner script path was corrected. The accidental output directory remains for parent cleanup because this lane is forbidden from deleting files outside its assigned artifact scope.

Runtime-environment note: `host.stderr.log` contains legacy-payload `package.json` warnings pointing at another lane's temporary payload parent. That is cross-lane shared-home cache contamination, not counted as a product defect in this lane. The catalog failure does not depend on those warnings: exact-source inspection proves the endpoint reads a disconnected, privately constructed empty `CommandRuntime`, so `commands/list` is empty even when the legacy payload is perfectly materialized.

## Runtime response

Raw response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[]}}
```

Measurements:

- HTTP status: 200 OK; `not_404=true`
- `result.ok`: `true`
- actual names: `[]`
- expected names: `["compact","export","feedback","goal","permission","plan"]`
- exact oracle catalog equality: `false`

See `commands-list-response.json`, `commands-list-comparison.json`, `session-create-response.json`, `runtime-evidence.jsonl`, and `runtime-summary.json`.

## Exact oracle catalog

The oracle expected catalog is in `oracle-catalog.expected.json`. Relevant oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:205-208`: input normalization serializes `attachments` only when exactly true.
- `packages/compaction/command-compact/src/index.ts:102-106`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:81-85`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:120-127`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, hint `<text>`.
- `packages/goal/command-goal/src/index.ts:193-198`: `goal`, definition id `@deepseek-ai/dsh-command-goal`, hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:263-268`: `permission`, definition id `@deepseek-ai/dsh-permission-presets`, hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:250-255`: `plan`, definition id `@deepseek-ai/dsh-plan-mode`, hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout (`candidate-oracle-file-comparison.json`, 9/9 exact). Metadata failure is therefore not caused by drift in those payload literals.

## Static root cause at exact candidate

Exact candidate source was inspected only through `git show 6839679c8d6163bd9a392e397c242a1b385b661f:...`; see `static-analysis.json` and `candidate-source-excerpts.txt`.

The defect is a disconnected registry seam:

1. `rust/apps/web/src/backend.rs:2672` constructs `command_runtime: Arc::new(CommandRuntime::new())`.
2. `rust/crates/interaction/commands/src/units/u007c/runtime.rs:563-584` shows `CommandRuntime::new()` starts with an empty global layer and empty scoped map.
3. `rust/apps/web/src/backend.rs:5408-5416` implements `commands/list` by reading `backend.command_runtime().list(...)`.
4. Exact tree grep for `command_runtime()` has only one call: `rust/apps/web/src/backend.rs:5415`, the endpoint read. No registration path reaches this backend-private runtime.
5. Production desktop composition at `rust/apps/dsh/src/desktop.rs:186-206` extracts `tools` and `agents` and passes only `Some((tools, (*agents).clone()))`; it never extracts the booted profile's `commands` service.
6. `rust/apps/dsh/src/desktop_remote.rs:757-766` has no command-runtime input, and `rust/apps/web/src/backend.rs:1855-1859` `ProfileTooling` has only `tools`, `presets`, and `agents`.
7. Separately, the booted profile does create a canonical commands runtime: `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1207-1213` provides it as service `commands` and binds `CommandRuntimeMirror` to the same runtime; `factories.rs:1225-1228` constructs that runtime. `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-150` registers captured legacy-JS command definitions into that separate runtime.

Therefore the runtime populated by composed command plugins is not the runtime read by the endpoint. The endpoint registry remains empty, exactly matching the measured `value=[]`.

## No-404 status

The old missing-route/404 defect remains fixed:

- `rust/apps/web/src/backend.rs:5408-5416` implements the dispatcher unary `commands/list`.
- `rust/apps/dsh/src/desktop_remote.rs:822-840` derives desktop router registrations from the dispatcher unary inventory instead of a handwritten partial route list.
- `rust/crates/host/src/rpc.rs:248-254` returns 404 only when the endpoint is absent from the router map.
- Fresh runtime measured HTTP 200, not 404.

## Regression classification

- Fleet45 lane `commands-catalog-residual` had passed with exact six rows; no fleet45 defect is residual here.
- `fleet47-regression-comparison.json` shows fleet47 `a70f8725...` and fleet48 `95f4830...` still populated the backend registry through `rust/apps/web/src/command_handlers.rs::register_oracle_command_catalog`.
- Candidate `6839679c...` removed that registration path but did not wire the live profile `commands` service into `BrowserBackend`. Classification: **new regression** at the candidate wave, not stale/residual.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status | Evidence |
| --- | --- | --- |
| Binary freshness | pass | exact manifest sha256/size and exact clean runtime source root |
| Embedded oracle payloads | pass | 9/9 relevant candidate files byte-identical to oracle |
| Oracle catalog metadata | pass | six exact registrations and name-sorted ordering |
| Candidate descriptor sort/wire shape | pass | name sort and optional-field omission present |
| commands/list no-404 control flow | pass | dispatcher implementation plus inventory-derived route registration |
| Profile command registration seam | pass | legacy captures register into profile commands runtime |
| commands/list exact six-command catalog | fail | disconnected empty backend registry |
| commands/list runtime no-404 | pass | measured HTTP 200 |
| runtime HTTP measurement | fail | measured `result.value=[]`, exact comparison false |

## Reproduction

1. Acquire `/tmp/dsh53-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet53-runtime/build-manifest.json` candidate and binary hashes.
3. Launch `/Users/devin/dsh-fleet53-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. POST `/api/session/create` with `{"request":{"cwd":"<temp workspace>"}}` under the desktop cookie.
5. POST `/api/commands/list` with `{"agentId":"<sessionId>"}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP 200, `result.ok=true`, `result.value=[]`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed. `__pycache__` in the artifact directory is a small Python bytecode cache produced by syntax validation.
