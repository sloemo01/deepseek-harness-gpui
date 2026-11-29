# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust static evidence: immutable `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:...` blobs, not the mutable parent checkout.

## Verdict

**FAIL — the historical `commands/list` 404 is fixed, but the exact six-command oracle catalog is still not served.**

A fresh exact-candidate `/Users/devin/dsh-fleet51-runtime/dsh desktop-host` process was launched under `/tmp/dsh51-runtime-lock`. The lane created a real session and POSTed the GPUI-shaped unary envelope to `/api/commands/list`. The response was **HTTP 200 OK** with `result.ok=true`, so there is **no 404**. However, `result.value` was exactly `[]`, not the oracle's six rows. Defect count: **2** (one product-runtime defect, one regression-coverage defect).

Observed response body:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[]}}
```

## Expected oracle catalog and ordering

The TypeScript oracle's `commands.list` Remote returns effective descriptors name-sorted after scoped shadowing. Oracle authority:

- projection and optional metadata: `packages/interaction/commands/src/index.ts` lines 207, 218
- `list(agent)` and name sort: `packages/interaction/commands/src/index.ts` lines 315, 319

Expected exact order and metadata:

1. `compact` — `@deepseek-ai/dsh-command-compact`; `Compact older conversation history`; no `input` (`packages/compaction/command-compact/src/index.ts` lines 3, 104-105)
2. `export` — `@deepseek-ai/dsh-session-log-export`; `Download this Session log as a ZIP archive`; no `input` (`packages/session-query/session-log-export/src/index.ts` lines 82-84)
3. `feedback` — `@deepseek-ai/dsh-command-feedback`; `Record feedback about this session`; input hint `<text>` (`packages/feedback/command-feedback/src/index.ts` lines 8, 122-124)
4. `goal` — `@deepseek-ai/dsh-command-goal`; `Set or view the goal for a long-running task`; input hint `[<objective>|clear|edit <objective>|pause|resume]`; attachments true (`packages/goal/command-goal/src/index.ts` lines 3, 195-197)
5. `permission` — `@deepseek-ai/dsh-permission-presets`; `Switch the permission preset (sandbox mode + approval policy)`; input hint `<preset>` (`packages/interaction/permission-presets/src/index.ts` lines 264-267)
6. `plan` — `@deepseek-ai/dsh-plan-mode`; `Enter or leave plan mode`; input hint `[off|message]`; attachments true (`packages/plan/plan-mode/src/index.ts` lines 22, 252-254)

`oracle-catalog.expected.json` is the exact expected array. `commands-list-comparison.json` shows expected names `compact, export, feedback, goal, permission, plan` versus actual names `[]`.

## Freshness, timing, and serialization

- Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`
- Manifest `candidate_commit`: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- Manifest `built_at`: `2026-11-29T09:24:01.185045+00:00`
- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58126752`, matches manifest
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59335840`, matches manifest
- Runtime source `/Users/devin/dsh-central-baea` HEAD was exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and clean when checked
- Binary sha256/size prelaunch verification captured: `2026-11-29T09:27:02Z` (`binary-shasum.txt`, `binary-stat.txt`)
- Lock acquired: `2026-11-29T09:27:48Z`
- Launch: `2026-11-29T09:27:48.823116Z`
- Ready: `2026-11-29T09:27:49.942948Z`
- `commands/list` request: `2026-11-29T09:27:49.980460Z`
- `commands/list` response: `2026-11-29T09:27:49.980825Z`
- Controlled shutdown: return code `0`; lock released `2026-11-29T09:27:50Z`
- Screenshot time: not applicable; this lane validates HTTP/Remote transport, not GUI pixels

No lane `/tmp/dsh51-commands-catalog-*` temporary roots remain. No binary, `node_modules`, target directory, payload-cache tree, or large runtime state was copied into artifacts.

## Exact-candidate static root cause

The runtime result is independently explained by exact candidate control flow:

- `rust/apps/web/src/backend.rs` line 2546 constructs `command_runtime: Arc::new(CommandRuntime::new())` inside `BrowserBackend`.
- `rust/apps/web/src/backend.rs` line 5089 serves `commands/list` by reading exactly that backend-owned registry: `encode(backend.command_runtime().list(Some(&scope)))`.
- `backend-command-runtime-uses.txt` shows the accessor's only production use is that endpoint read; there is no production registration path into this instance.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` line 1013 constructs a second production `CommandRuntime` in `CommandsFactory`.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` line 993 provides that factory instance as the profile `commands` service.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs` line 161 registers mirrored command definitions into the mirror/factory runtime.
- `production-command-runtime-instances.txt` confirms the only non-test production constructors are the backend instance and factory instance.

Therefore even fully successful command registration cannot populate the registry read by `commands/list`; the endpoint is wired to the wrong instance. The observed empty array exactly matches this static prediction.

Route registration itself is present:

- `rust/apps/dsh/src/desktop_remote.rs` lines 779, 815, 820 capture the dispatcher unary inventory and register every endpoint on the desktop Host router.
- `rust/crates/host/src/rpc.rs` lines 251 and 254 show 404 is only the unregistered-endpoint fallback.
- Runtime confirms no 404: HTTP 200.

## Regression-coverage defect

`rust/apps/dsh/src/desktop_remote.rs` line 2379 starts `desktop_remote_commands_list_serves_the_session_command_catalog`, but line 2430 only asserts `listed["result"]["value"].is_array()`. The exact runtime value `[]` satisfies that assertion. No exact six-row equality or command names are pinned, so the coverage cannot catch the product defect.

## fleet45 / fleet50 overlap classification

- Historical missing-route/404 defect: **fixed, not residual**. Fresh exact-candidate runtime returned HTTP 200.
- fleet45 exact-catalog pass: **changed/regressed after fleet45**. fleet45's handwritten catalog file `rust/apps/web/src/command_handlers.rs` is absent at 43a8; its replacement live-registry composition is split as described above.
- fleet50 registry-split/empty-catalog defect: **residual** at 43a8. Decisive control-flow blobs remain split (`desktop_remote.rs`, runtime, types, host RPC, factories, and js_mirror are byte-identical to fleet50 where applicable), and fresh runtime still returns `[]`.

These conclusions were not copied: exact candidate blobs were mechanically reread with `git show`, and a fresh candidate-binary runtime measurement was performed.

## Environment note

`host.stderr.log` contains shared legacy-payload-cache path warnings from the first runtime run because the shared cache metadata referenced another lane's deleted temporary root. This does not weaken the product conclusion: the static exact-candidate wiring proves registration and endpoint read use disjoint `CommandRuntime` instances even when plugins activate successfully. The empty runtime response matches the independent static prediction. A second cleaner-cache rerun was prepared but intentionally abandoned before acquiring the runtime lock; it produced no measurement and is not evidence.

## Exact commands

See `commands.log`. In summary:

```sh
shasum -a 256 /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
stat -f '%N size=%z mtime=%Sm' /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
python3 static_validate.py
python3 run_when_locked.py
```

`run_when_locked.py` atomically acquired `/tmp/dsh51-runtime-lock`, invoked `validate_runtime.py`, and removed only its own lock. `validate_runtime.py` launched:

```text
/Users/devin/dsh-fleet51-runtime/dsh desktop-host /Users/devin/dsh-central-baea <temp-project>
```

then POSTed `session/create` and `commands/list` using the same unary envelope shape as the GPUI client.

## Artifact index

- `result.json` — final machine-readable verdict
- `defects.json` — exact defect records and reproduction steps
- `pass-fail-matrix.json` — pass/fail matrix
- `binary-verification.json`, `binary-shasum.txt`, `binary-stat.txt`, `build-manifest-copy.json` — freshness proof
- `runtime-evidence.jsonl`, `runtime-summary.json`, `session-create-response.json`, `commands-list-response.json`, `commands-list-comparison.json`, `host.stdout.log`, `host.stderr.log`, `lock.log` — runtime proof
- `static-analysis.json`, `oracle-catalog.expected.json`, `oracle-source-excerpts.txt`, `candidate-source-excerpts.txt` — oracle/candidate mechanical comparison
- `production-command-runtime-instances.txt`, `backend-command-runtime-uses.txt`, `fleet45-fleet50-relevant-blob-comparison.json` — control-flow and overlap evidence
- `validate_runtime.py`, `run_when_locked.py`, `static_validate.py`, `commands.log` — executable evidence method and commands
