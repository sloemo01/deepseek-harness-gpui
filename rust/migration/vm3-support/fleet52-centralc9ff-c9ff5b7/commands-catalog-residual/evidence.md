# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust static evidence: immutable `git show c9ff5b7565c004d124b2c523119c712b01256938:...` blobs, not the mutable parent checkout.

## Verdict

**FAIL — `commands/list` does not 404, but it returns an empty catalog instead of the exact six-command oracle catalog.**

A fresh exact-manifest `/Users/devin/dsh-fleet52-runtime/dsh desktop-host` process was launched under `/tmp/dsh52-runtime-lock`. The lane created a real session and POSTed the GPUI-shaped unary envelope to `/api/commands/list`. The response at `2026-11-29T10:12:36.951641Z` was **HTTP 200 OK** with:

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[]}}
```

Expected `result.value` is exactly `oracle-catalog.expected.json`: six rows in lexical name order `compact`, `export`, `feedback`, `goal`, `permission`, `plan`, with exact `definitionId`, descriptions, input hints, optional-field omission, and attachment flags. Actual value: `[]`. Defect count: **1**.

The older missing-route/404 defect remains **fixed**: the status was 200, not 404. The fleet45 exact-catalog pass is **stale** at this candidate; the empty catalog is a **new/changed candidate defect** relative to fleet45/fleet48 evidence.

## Freshness and serialization

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` `candidate_commit`: `c9ff5b7565c004d124b2c523119c712b01256938`
- Manifest `built_at`: `2026-11-29T09:59:45.796335+00:00`
- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` exactly matches manifest; size `58411904`; mtime `2026-11-29T09:59:45.547286+00:00`
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746` exactly matches manifest
- Runtime source root `/Users/devin/dsh-central-baea` HEAD is exactly the candidate and `git status --porcelain` is empty (`source-freshness.json`)
- Runtime lock acquired `2026-11-29T10:12:35.992154Z` by lane `commands-catalog-residual`, pid `44288`; launch `2026-11-29T10:12:35.993297Z`; host ready `2026-11-29T10:12:36.941716Z`; request `2026-11-29T10:12:36.951342Z`; response `2026-11-29T10:12:36.951641Z`; controlled shutdown rc `0`; lock released `2026-11-29T10:12:36.967888Z`
- Screenshot time: not applicable; this is an HTTP/Remote catalog lane rather than a GUI pixel lane
- Temporary `/tmp/dsh52-commands-catalog-*` state was removed. No binaries, payload caches, target dirs, node_modules, or large runtime state were copied.

## Oracle catalog authority

The oracle catalog was mechanically derived from registration literals by `static_validate.py`; the derived value exactly equals `oracle-catalog.expected.json`. Oracle ordering is the `CommandRuntime.list` lexical name sort in `packages/interaction/commands/src/index.ts` lines 310-319, with descriptor projection at lines 218-223.

Expected order and metadata:

1. `compact` — `@deepseek-ai/dsh-command-compact`; `Compact older conversation history`; no `input` (`packages/compaction/command-compact/src/index.ts` lines 103-105)
2. `export` — `@deepseek-ai/dsh-session-log-export`; `Download this Session log as a ZIP archive`; no `input` (`packages/session-query/session-log-export/src/index.ts` lines 82-84)
3. `feedback` — `@deepseek-ai/dsh-command-feedback`; `Record feedback about this session`; input hint `<text>` (`packages/feedback/command-feedback/src/index.ts` lines 121-124)
4. `goal` — `@deepseek-ai/dsh-command-goal`; `Set or view the goal for a long-running task`; input hint `[<objective>|clear|edit <objective>|pause|resume]`; attachments true (`packages/goal/command-goal/src/index.ts` lines 194-197)
5. `permission` — `@deepseek-ai/dsh-permission-presets`; `Switch the permission preset (sandbox mode + approval policy)`; input hint `<preset>` (`packages/interaction/permission-presets/src/index.ts` lines 264-267)
6. `plan` — `@deepseek-ai/dsh-plan-mode`; `Enter or leave plan mode`; input hint `[off|message]`; attachments true (`packages/plan/plan-mode/src/index.ts` lines 251-254)

## Candidate root cause

The exact candidate still implements and routes `commands/list`, so no 404 occurs:

- `rust/apps/web/src/backend.rs` lines 5317-5324 register `commands/list` and read `backend.command_runtime().list(Some(&scope))`
- `rust/apps/dsh/src/desktop_remote.rs` lines 815-820 registers every dispatcher unary endpoint, closing the old missing-route/404 class
- `rust/apps/dsh-gpui/src/main.rs` line 12216 names `commands/list`

But exact-source inspection proves the registry read by that endpoint cannot receive the oracle catalog:

- `rust/apps/web/src/backend.rs` line 2600 constructs `command_runtime: Arc::new(CommandRuntime::new())` as a BrowserBackend-private object; lines 2700-2701 return that exact object
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` lines 1111-1119 construct a **separate** `CommandRuntime` inside the Cordis `CommandsFactory`
- `rust/apps/dsh/src/desktop.rs` lines 168-190 extract llm/default-model/agent-preset/permission/plugin-manager services before `install_desktop_remote`, but never extract or pass a commands service/runtime
- `rust/apps/dsh/src/desktop_remote.rs` lines 760-775 open `BrowserBackend` internally and provide no command-runtime binding/input path
- Exact-commit `git grep` finds no `install_command_runtime`, `set_command_runtime`, `command_runtime().register`, or `command_runtime.register` production reference. The complete grep output is recorded in `static-analysis.json`.
- `rust/apps/web/src/command_handlers.rs`, the fleet45/fleet48 exact-catalog registration owner, exists at both prior commits but is absent at `c9ff5b75` (`fleet45-relevant-blob-comparison.json`, `fleet48-relevant-blob-comparison.json`).

The candidate runtime unit regression at `rust/apps/dsh/src/desktop_remote.rs` lines 2377-2432 only asserts that the returned value is an array. An empty array satisfies it, so it does not pin the oracle six-row catalog.

## Reproduction

1. Verify `/Users/devin/dsh-fleet52-runtime/dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` against the fleet52 manifest.
2. Acquire `/tmp/dsh52-runtime-lock` by `mkdir`, write owner/pid, and launch:
   `/Users/devin/dsh-fleet52-runtime/dsh desktop-host /Users/devin/dsh-central-baea <initialized-project>` with the fd-3 desktop-auth control channel.
3. POST `/api/session/create` with `{"request":{"cwd":"<workspace>"}}`; observed HTTP 200 and session id `session-5e6a7563-18c1-4f13-8665-a82036023ed0`.
4. POST `/api/commands/list` with `{"agentId":"session-5e6a7563-18c1-4f13-8665-a82036023ed0"}`.
5. Observed HTTP 200 and `result.value=[]`; expected the six-row array in `oracle-catalog.expected.json`.

Exact request envelopes are in `commands-list-response.json`, `session-create-response.json`, and `commands.log`.

## Environmental note

`host.stderr.log` contains missing legacy-plugin-payload warnings because the shared cache refers to another lane's removed `/tmp` home. That cache pollution is a validation-environment confounder for whether legacy plugins activated in this particular launch and is **not** counted as a candidate defect in this lane. It does not explain away the catalog defect: immutable exact-source control flow proves that even perfectly activated command plugins would register into the separate Cordis `CommandRuntime`, not the BrowserBackend-private registry read by `commands/list`.

## Artifact index

- `result.json` — machine-readable verdict and references
- `defects.json` — one exact defect with reproduction and classification
- `pass-fail-matrix.json` — pass/fail matrix
- `oracle-catalog.expected.json` — canonical six-row expected array
- `commands-list-response.json` / `commands-list-comparison.json` — runtime response and exact comparison
- `runtime-evidence.jsonl`, `runtime-summary.json`, `host.stderr.log` — launch/control/HTTP evidence
- `static-analysis.json`, `oracle-source-excerpts.txt`, `candidate-source-excerpts.txt` — mechanical oracle/candidate comparison
- `binary-verification.json`, `build-manifest-copy.json`, `source-freshness.json` — freshness evidence
- `fleet45-relevant-blob-comparison.json`, `fleet48-relevant-blob-comparison.json` — staleness evidence
- `commands.log` — exact commands and launch/request shapes
