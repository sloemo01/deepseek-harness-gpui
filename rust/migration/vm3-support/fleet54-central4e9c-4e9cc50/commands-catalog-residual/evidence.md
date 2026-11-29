# commands-catalog-residual evidence

Generated: 2026-11-29T11:55:30.984441Z
Lane: `commands-catalog-residual`
Exact candidate/central commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — one residual defect.** The old missing-route/404 defect is fixed: fresh exact-binary runtime `commands/list` returned HTTP 200 with `result.ok=true`. However the same live-session response returned `value=[]` rather than the exact six-command TypeScript oracle catalog. This is the same disconnected-registry defect found in fleet53, still residual at `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; it is not a fleet45 residual because fleet45 passed the exact catalog check.

Measured response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[]}}
```

Expected decoded `result.value`: exactly `oracle-catalog.expected.json`, six name-sorted rows `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with the oracle `definitionId`, `description`, and normalized `input` metadata.

## Runtime freshness, launch, and serialization

- Manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json` (`build-manifest-copy.json`)
- Manifest candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Binary built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256: `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58` (exact manifest match)
- `dsh-gpui` sha256: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0` (exact manifest match)
- Runtime source root `/Users/devin/dsh-central-baea`: exact clean candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- First attempt lock: acquired `2026-11-29T11:41:27Z`, released `2026-11-29T11:41:37Z`; it exposed cross-lane stale payload-marker contamination before `commands/list` was called. Raw evidence is preserved as `first-attempt-*` and is not counted as a product defect.
- Final measurement lock: acquired `2026-11-29T11:52:44Z` by lane `commands-catalog-residual`, pid `58993`; released `2026-11-29T11:52:48Z` (`lock.log`). `/tmp/dsh54-runtime-lock` ownership was never stolen.
- Final launch: `2026-11-29T11:52:45.044328Z`
- Host ready: `2026-11-29T11:52:48.119058Z`
- `session/create`: `2026-11-29T11:52:48.119150Z` to `2026-11-29T11:52:48.127353Z`, HTTP 200, `result.ok=true`, live session id returned
- `commands/list`: request `2026-11-29T11:52:48.127714Z`, response `2026-11-29T11:52:48.128166Z`, HTTP 200
- Shutdown return code: 0; temp root `/tmp/dsh54-commands-catalog-fv2yscbt` was removed; pid `25960` exited
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane and the machine-readable unary response is the evidence surface.

To avoid the cross-lane poisoned shared cache without copying ~700 MB, the final runner used a lane-private temporary `DSH_HOME` and seeded immutable generation `0fbfbaab0731e7a9442e6a3a` with symlinks to the already materialized shared payload plus a small path-rewritten completion marker. That temporary state was deleted. This is a measurement-isolation workaround, not a product source change. It did not bypass the command plane: `session/create` succeeded, and `host.stderr.log`/`runtime-log-excerpts.txt` records `profile composition activation diff composed_rows=215 native=46 groups=0 intentional_legacy=125 unexpected_legacy=0 inactive=44` before the host became ready.

## Runtime result

Machine evidence:

- `session-create-response.json`: HTTP 200, `result.ok=true`, live `sessionId`
- `commands-list-response.json`: HTTP 200, content length 92, body `result.ok=true`, `value=[]`
- `commands-list-comparison.json`: `not_404=true`, `http_success=true`, `result_ok=true`, `exact_oracle_catalog_equal=false`, `actual_names=[]`
- `runtime-summary.json`: final status `fail` solely because the exact catalog comparison is false

Thus:

- **No 404:** pass (measured HTTP 200)
- **Exact six-command catalog:** fail (measured empty array)
- **Ordering:** fail (required ordering absent because no rows)
- **Metadata:** fail (no oracle metadata rows returned)

## Exact TypeScript oracle catalog and ordering

`oracle-catalog.expected.json` is the machine-readable expected value. Oracle references:

- `packages/interaction/commands/src/index.ts:315-319`: `list` returns name-sorted effective descriptors after scoped shadowing.
- `packages/interaction/commands/src/index.ts:205-208`: input normalization serializes `attachments` only when exactly true.
- `packages/compaction/command-compact/src/index.ts:103-105`: `compact`, definition id `@deepseek-ai/dsh-command-compact`, description `Compact older conversation history`, no input.
- `packages/session-query/session-log-export/src/index.ts:82-84`: `export`, definition id `@deepseek-ai/dsh-session-log-export`, description `Download this Session log as a ZIP archive`, no input.
- `packages/feedback/command-feedback/src/index.ts:121-123`: `feedback`, definition id `@deepseek-ai/dsh-command-feedback`, description `Record feedback about this session`, input hint `<text>`.
- `packages/goal/command-goal/src/index.ts:194-196`: `goal`, definition id `@deepseek-ai/dsh-command-goal`, input hint `[<objective>|clear|edit <objective>|pause|resume]`, attachments true.
- `packages/interaction/permission-presets/src/index.ts:264-266`: `permission`, definition id `@deepseek-ai/dsh-permission-presets`, input hint `<preset>`.
- `packages/plan/plan-mode/src/index.ts:251-253`: `plan`, definition id `@deepseek-ai/dsh-plan-mode`, input hint `[off|message]`, attachments true.

The candidate's embedded TypeScript oracle payload files for all six command plugins, the command registry, and both bundle patches are byte-identical to the oracle checkout: `candidate-oracle-file-comparison.json`, 9/9 exact. Catalog loss is therefore not caused by payload literal drift.

## Static root cause at exact candidate

Exact candidate source was inspected only through `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:...`; see `static-analysis.json`, `candidate-source-excerpts.txt`, and `static_validate.stdout.json`.

The defect is a disconnected registry seam:

1. `rust/apps/web/src/backend.rs:2678` constructs `command_runtime: Arc::new(CommandRuntime::new())` privately inside `BrowserBackend`.
2. `rust/crates/interaction/commands/src/units/u007c/runtime.rs:563-584` shows `CommandRuntime::new()` starts with empty global/scoped maps.
3. `rust/apps/web/src/backend.rs:5426-5434` implements `commands/list`; line 5433 reads `backend.command_runtime().list(Some(&scope))`.
4. Exact-tree grep for production `command_runtime()` calls finds only that endpoint read (`static-analysis.json` `tree_command_runtime_getter_calls`). No registration path reaches this backend-private runtime.
5. `rust/apps/dsh/src/desktop.rs:186-206` extracts `tools` and `agents` and passes only `Some((tools, (*agents).clone()))`; it never extracts the booted profile's `commands` service.
6. `rust/apps/dsh/src/desktop_remote.rs:757-766` accepts only `profile_tools: Option<(Arc<ToolRegistry>, LiveAgentRegistry)>`, and `rust/apps/web/src/backend.rs:1855-1859` `ProfileTooling` contains only `tools`, `presets`, and `agents`.
7. Separately, the booted profile does create a canonical commands runtime: `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1207-1213` provides service `commands` and binds `CommandRuntimeMirror` to that same runtime; `factories.rs:1227` constructs it.
8. `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:149` registers captured legacy-JS command definitions into that separate mirror-bound runtime.

Therefore any commands captured or natively registered in the profile runtime cannot reach the endpoint: the endpoint reads a different, private, empty runtime. This exactly predicts and explains the measured `value=[]`, independent of how completely the profile runtime itself was populated.

### Downstream registration caveat

The disconnected endpoint makes downstream profile-registry membership unobservable through `commands/list`; it is not needed to prove this lane's defect. The final host log does show command-feedback and session-log-export legacy modules starting, and it also shows the legacy permission plugin failing during apply because the mounted bash executor has no `sandboxMode` (`runtime-log-excerpts.txt`). That permission warning is not counted as a separate commands-catalog defect in this lane because the measured empty response is already fully explained by the disconnected registry and because permission/executor composition is owned by other lanes. After the registry seam is wired, exact-catalog validation must be rerun and should check downstream preset-scoped registration completeness, including permission.

A secondary test weakness visible at `rust/apps/dsh/src/desktop_remote.rs:2609-2664` is that the regression test only asserts the returned value is an array, not the exact six-row oracle catalog, so the empty array passes that test. This is evidence of why the defect escaped, not an additional product defect counted in this lane.

## No-404 status

The missing-route/404 defect remains fixed:

- `rust/apps/web/src/backend.rs:5426` implements dispatcher unary `commands/list`.
- `rust/apps/dsh/src/desktop_remote.rs:831-840` derives desktop router registrations from the dispatcher unary inventory rather than a handwritten partial route list.
- `rust/crates/host/src/rpc.rs:251-254` returns 404 only when the endpoint is absent from the router map.
- Fresh runtime measured HTTP 200, not 404, with `result.ok=true`.

## Fleet classification

- Fleet45 exact-catalog/no-404 lane had passed; no fleet45 defect is residual.
- Fleet53 exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f` measured the same HTTP 200 / `value=[]` failure and proved the same disconnected seam.
- `fleet53-regression-comparison.json` shows the seam is unchanged at fleet54: `desktop.rs`, `desktop_remote.rs`, command runtime, JS mirror, and factories are byte-identical; `backend.rs` changed elsewhere but still contains the same private construction and endpoint read.
- Classification: **residual fleet53 defect**, not fixed by the post-fleet53 native agent-plane sharing or other candidate changes.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Status | Evidence |
| --- | --- | --- |
| Binary freshness | pass | exact manifest candidate, sha256, size; both binaries |
| Oracle catalog metadata | pass | six exact registrations and name-sorted ordering |
| Embedded oracle payloads | pass | 9/9 relevant files byte-identical |
| Candidate descriptor sort/wire shape | pass | name sort and optional-field omission present |
| commands/list no-404 control flow | pass | dispatcher implementation plus inventory-derived route registration |
| commands/list runtime no-404 | pass | measured HTTP 200 |
| Profile command composition seam | pass | structural seam exists: legacy captures register into profile runtime; live composition intentional_legacy=125 |
| session/create prerequisite | pass | measured HTTP 200 result.ok=true live session |
| commands/list exact six-command catalog | **fail** | measured `value=[]`; exact comparison false |
| commands/list ordering | **fail** | required six-row ordering absent |
| commands/list metadata | **fail** | no oracle metadata rows returned |

## Reproduction

1. Acquire `/tmp/dsh54-runtime-lock` without stealing another lane's lock.
2. Verify `/Users/devin/dsh-fleet54-runtime/build-manifest.json` candidate and binary hashes/sizes.
3. Launch `/Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>` with the inherited fd-3 control socket and private Desktop credential.
4. POST `/api/session/create` with `{"request":{"cwd":"<temp workspace>"}}` under the desktop cookie.
5. POST `/api/commands/list` with `{"agentId":"<sessionId>"}`.
6. Compare decoded `result.value` exactly with `oracle-catalog.expected.json`.

Observed: HTTP 200, `result.ok=true`, `result.value=[]`.
Expected: HTTP 200, `result.ok=true`, exact six rows in `oracle-catalog.expected.json`.

## Artifact notes

No product source was edited, no commit/push/PR was made, no cargo build/test suite/dependency install/worktree was created, and no binary/node_modules/target/payload cache was copied into artifacts. Artifacts are scripts, text logs, source excerpts, and JSON only. Temporary runtime state was removed. The first attempt's shared-cache failure is documented as cross-lane environment contamination and is not counted as a product defect; the final lane-private measurement succeeded cleanly.
