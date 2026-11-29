# commands-catalog validation evidence

Lane: `commands-catalog`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`  
Oracle checkout used for comparison: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust source evidence: exact `git show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:...` blobs, not the parent checkout's `HEAD` (`57a22bc1c9747bb065bf72aa8a7435697f503641`).

## Verdict

**FAIL — one blocking defect is statically certain.** The central Rust desktop host does not register `commands/list` as a unary endpoint. The GPUI shell actively calls `/api/commands/list`; the router's miss branch returns HTTP 404. Therefore the exact six-command catalog cannot reach the native shell at this commit.

No product source was edited, no branch was switched, no commit/push/PR occurred, no cargo build or dependency install was run, and no UI lock or GUI process was used.

## Oracle catalog contract

`packages/interaction/commands/src/index.ts` in the TypeScript oracle is authoritative:

- lines 314–320: `@Remote list(agent)` returns descriptors sorted by `name`.
- lines 205–223: descriptor projection carries optional `definitionId`, `name`, `description`, and normalized optional `input`; `attachments` appears only when exactly `true`.

The exact expected array is stored in [`oracle-catalog.expected.json`](oracle-catalog.expected.json). Ordering is lexicographic and therefore:

1. `compact`
2. `export`
3. `feedback`
4. `goal`
5. `permission`
6. `plan`

Registration evidence:

| command | oracle reference | required metadata |
|---|---|---|
| `compact` | `packages/compaction/command-compact/src/index.ts:103-106` | id `@deepseek-ai/dsh-command-compact`; description `Compact older conversation history`; no `input` |
| `export` | `packages/session-query/session-log-export/src/index.ts:82-87` | id `@deepseek-ai/dsh-session-log-export`; description `Download this Session log as a ZIP archive`; no `input` |
| `feedback` | `packages/feedback/command-feedback/src/index.ts:121-126` | id `@deepseek-ai/dsh-command-feedback`; description `Record feedback about this session`; input hint `<text>` |
| `goal` | `packages/goal/command-goal/src/index.ts:194-198` | id `@deepseek-ai/dsh-command-goal`; description `Set or view the goal for a long-running task`; input hint `[<objective>\|clear\|edit <objective>\|pause\|resume]`; `attachments: true` |
| `permission` | `packages/interaction/permission-presets/src/index.ts:263-267` | id `@deepseek-ai/dsh-permission-presets`; description `Switch the permission preset (sandbox mode + approval policy)`; input hint `<preset>` |
| `plan` | `packages/plan/plan-mode/src/index.ts:251-255` | id `@deepseek-ai/dsh-plan-mode`; description `Enter or leave plan mode`; input hint `[off\|message]`; `attachments: true` |

The artifact-local `static_validate.py` mechanically checked these literals and ordering rules; see `static-analysis.json` and `static_validate.stdout.json`. All oracle checks passed. Note that a hand-written UI-menu fixture at `packages/client/ui-commands/tests/service.client.spec.ts:365` uses the shorter goal hint `<objective>`; it is test fixture data, not the actual Host registration. The authoritative registration at `packages/goal/command-goal/src/index.ts:197` is what `commands/list` projects.

## Rust central evidence chain

1. `rust/apps/dsh-gpui/src/main.rs:10055-10086` — `ensure_command_catalog` calls `unary_args::<Vec<NativeCommandDescriptor>>("commands/list", {"agentId": session_id})`. On error it inserts an empty vector and publishes the error.
2. `rust/apps/dsh-gpui/src/remote.rs:108-132` — `unary_args` posts the generated client-request envelope to `"{base}/api/{endpoint}"` and treats every non-success HTTP status as failure.
3. `rust/apps/dsh/src/desktop_remote.rs:707-756` — the explicit `ENDPOINTS` list contains 41 endpoints but **zero** `commands/*` endpoints. In particular, neither `commands/list` nor `commands/execute` is registered.
4. `rust/crates/host/src/rpc.rs:214-221` — the router looks up `state.remote.endpoints.get(endpoint)` and returns `StatusCode::NOT_FOUND` with body `not found` when no endpoint was registered.

This is a complete static control-flow chain from the shell call to the 404 response. It does not depend on visual similarity or an old binary.

## Defect and reproduction

### D1 — `commands/list` unregistered in desktop host (blocking)

**Expected:** HTTP success with a generated RPC server-response whose `result.ok` is `true` and whose `result.value` is the exact six-row array in `oracle-catalog.expected.json`.

**Actual at central commit:** HTTP 404 `not found` before any command catalog implementation can run.

Reproduction once a fresh central build exists:

```sh
curl -i -X POST "$HOST/api/commands/list" \
  -H "Cookie: $DSH_HOST_COOKIE" \
  -H 'content-type: application/json' \
  --data '{
    "type":"client-request",
    "rpcId":"00000000-0000-4000-8000-000000000001",
    "method":"commands/list",
    "payload":{"args":{"agentId":"<session-id>"}}
  }'
```

The same request is what `HostUnaryClient.unary_args` creates in `rust/apps/dsh-gpui/src/remote.rs:108-122`, with a random UUID. A simpler end-user reproduction is: launch the native GPUI shell, create/select a session, type `/` in the composer. `ensure_command_catalog` requests `commands/list`; the 404 is converted to an error and an empty catalog, so the six built-in rows cannot be displayed.

**Adjacent observation not counted in this lane:** `commands/execute` is also absent from `desktop_remote.rs`'s `ENDPOINTS`; that belongs to the slash-execution lane.

## Runtime freshness and scope

- `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at `2026-11-29T03:40:17Z` and again at `2026-11-29T03:43:22Z`.
- Builder evidence showed the release build still compiling at the second check.
- No stale binary was used. `binary_built_at` is empty in `result.json`; there are no launch or screenshot timestamps.
- This lane is not marked blocked because runtime evidence is unnecessary to establish the blocking 404 defect. Once the endpoint is fixed, a follow-up validation must still run the fresh binary and compare the decoded array byte-for-byte (after JSON parsing) against `oracle-catalog.expected.json`, including ordering and input metadata.

## Pass/fail matrix

| check | status | evidence |
|---|---|---|
| Oracle catalog exactly six first-party rows | pass | registration literals mechanically matched |
| Oracle ordering `compact/export/feedback/goal/permission/plan` | pass | `@Remote list` name sort at `commands/src/index.ts:314-320` |
| Oracle metadata exact | pass | table above and `oracle-catalog.expected.json` |
| Central Rust host registers `commands/list` | fail | absent from `desktop_remote.rs:707-756` |
| `commands/list` cannot 404 | fail | `rpc.rs:214-221` miss branch plus registration absence |
| Fresh runtime catalog equality | not run | no fresh manifest/binary; endpoint absence already decisive |

Machine-readable details: `result.json`, `static-analysis.json`, `oracle-catalog.expected.json`, `commands.log`.
