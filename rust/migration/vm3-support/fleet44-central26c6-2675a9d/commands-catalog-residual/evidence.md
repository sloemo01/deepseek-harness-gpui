# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
Integrated central baseline named by the manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust static evidence: immutable `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:...` blobs, not mutable parent checkout `57a22bc1c9747bb065bf72aa8a7435697f503641`.

## Verdict

**PASS — the fleet40 `commands/list` 404 defect is fixed at the exact candidate, with fresh-runtime proof.**

A production-mode `dsh desktop-host` process built at `2026-11-29T05:19:43.209565+00:00` was launched under the mandatory runtime lock. Through the inherited fd-3 control channel it reported ready at `http://127.0.0.1:51309`; the lane created a real session and then POSTed the GPUI-shaped unary envelope to `/api/commands/list`. The response was **HTTP 200 OK**, `result.ok=true`, and `result.value` was exactly the six-row oracle catalog after JSON decoding, including ordering, `definitionId`, descriptions, input hints, and attachment flags. No defects were found in this lane's contracted surface.

## Runtime freshness, serialization, and cleanup

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`
- Manifest `candidate_commit` and `validation_head`: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `/Users/devin/dsh-fleet44-runtime/dsh` sha256: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` — exact manifest match
- `/Users/devin/dsh-fleet44-runtime/dsh-gpui` sha256 was also checked against the manifest: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`
- Binary size/mtime: 59,587,392 bytes; mtime corresponds to manifest `2026-11-29T05:19:42.987199+00:00`
- Runtime lock: `/tmp/dsh44-runtime-lock` acquired at `2026-11-29T05:33:33Z`, released at `2026-11-29T05:33:41Z`; never stolen. Prior first harness attempt acquired/released `05:32:41-05:32:49Z` and failed before product boot because the lane had not mirrored GPUI's project-profile initialization; see the harness-note below.
- Runtime source root: `/Users/devin/dsh41-integrated-build`, an existing worktree whose `git rev-parse HEAD` is exactly `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Launch time: `2026-11-29T05:33:34.132014Z`
- Host ready time: `2026-11-29T05:33:41.017888Z`
- `commands/list` request time: `2026-11-29T05:33:41.070421Z`
- `commands/list` response time: `2026-11-29T05:33:41.070886Z`
- Shutdown: production control `{"type":"shutdown"}`; process exit code 0 at `2026-11-29T05:33:41.174232Z`
- Screenshot time: not applicable. This is an HTTP/Remote transport lane, not a GUI pixel lane; machine-readable response evidence is the relevant artifact.
- Temporary state: `/tmp/dsh44-commands-catalog-*` removed after the run. No binary, `node_modules`, payload cache, target directory, or large runtime state was copied into artifacts.

Exact runtime launcher evidence is in `runtime-evidence.jsonl`; the command was:

```text
/Users/devin/dsh-fleet44-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh44-commands-catalog-nibfk2_o/project
```

The launcher used the production desktop control socket contract: fd 3, newline-delimited JSON, a redacted canonical 43-character Desktop credential, then HTTP requests with the `dsh-desktop-session` cookie. `validate_runtime.py` is artifact-local and records the exact implementation.

## Runtime request and response

`session/create` request:

```json
{"type":"client-request","rpcId":"commands-catalog-create-1","method":"session/create","payload":{"args":{"request":{"cwd":"/tmp/dsh44-commands-catalog-nibfk2_o/workspace"}}}}
```

Result: HTTP 200, `result.ok=true`, session id `session-1f39d4a0-95d8-4088-86dd-51b0d56c612a` (`session-create-response.json`).

`commands/list` request:

```json
{"type":"client-request","rpcId":"commands-catalog-list-1","method":"commands/list","payload":{"args":{"agentId":"session-1f39d4a0-95d8-4088-86dd-51b0d56c612a"}}}
```

Result (`commands-list-response.json`): HTTP 200 OK, content length 1035, server-response envelope, `result.ok=true`. The decoded `result.value` is byte-for-byte equal after JSON parsing to `oracle-catalog.expected.json`; see `commands-list-comparison.json`.

Observed ordering:

1. `compact`
2. `export`
3. `feedback`
4. `goal`
5. `permission`
6. `plan`

No row was missing, added, reordered, or metadata-mutated. In particular, optional `input` was absent for `compact` and `export`; `attachments` appeared only for `goal` and `plan`, matching oracle normalization.

## Oracle contract with file/line authority

The exact expected array is in `oracle-catalog.expected.json` and `oracle-source-excerpts.txt`.

| command | oracle registration evidence | required metadata |
|---|---|---|
| `compact` | `packages/compaction/command-compact/src/index.ts:102-107` | `@deepseek-ai/dsh-command-compact`; description `Compact older conversation history`; no `input` |
| `export` | `packages/session-query/session-log-export/src/index.ts:81-88` | `@deepseek-ai/dsh-session-log-export`; description `Download this Session log as a ZIP archive`; no `input` |
| `feedback` | `packages/feedback/command-feedback/src/index.ts:120-127` | `@deepseek-ai/dsh-command-feedback`; description `Record feedback about this session`; hint `<text>` |
| `goal` | `packages/goal/command-goal/src/index.ts:193-199` | `@deepseek-ai/dsh-command-goal`; description `Set or view the goal for a long-running task`; hint `[<objective>\|clear\|edit <objective>\|pause\|resume]`; `attachments: true` |
| `permission` | `packages/interaction/permission-presets/src/index.ts:263-268` | `@deepseek-ai/dsh-permission-presets`; description `Switch the permission preset (sandbox mode + approval policy)`; hint `<preset>` |
| `plan` | `packages/plan/plan-mode/src/index.ts:250-255` | `@deepseek-ai/dsh-plan-mode`; description `Enter or leave plan mode`; hint `[off\|message]`; `attachments: true` |

Oracle normalization/order:

- `packages/interaction/commands/src/index.ts:205-224` projects only `definitionId`, `name`, `description`, and normalized `input`; `attachments` survives only when exactly `true`.
- `packages/interaction/commands/src/index.ts:314-320` implements `@Remote list(agent)` as name-sorted effective descriptors after scoped shadowing.

## Candidate static evidence at exact commit

Full excerpts are in `candidate-source-excerpts.txt`; mechanical comparison output is in `static-analysis.json`.

- `rust/apps/web/src/command_handlers.rs:763-823` registers all six first-party commands with literals matching the oracle table exactly.
- `rust/apps/web/src/backend.rs:5405-5418` registers the `commands/list` unary dispatcher and reads the live backend-owned command registry.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:684-692` lists effective descriptors and sorts by `name`.
- `rust/crates/interaction/commands/src/units/u007c/types.rs:133-143` and `:176-191` serialize the oracle wire shape and omit absent optional fields.
- `rust/apps/dsh/src/desktop_remote.rs:684-690` captures `dispatcher.unary_endpoints()`.
- `rust/apps/dsh/src/desktop_remote.rs:709-724` explicitly describes and implements the durable missing-route fix: every dispatcher-implemented unary endpoint is registered on the desktop Host router. This directly covers `commands/list`.
- `rust/crates/host/src/rpc.rs:221-228` is still the 404 fallback for unregistered endpoints, but `commands/list` no longer reaches that branch because it is implemented and inventory-registered.
- `rust/apps/dsh-gpui/src/main.rs:11974-11994` remains the GPUI caller that fetches `commands/list` per session.

The candidate's own source-level regression expectation at `rust/apps/web/src/backend.rs:6511-6556` was mechanically extracted by `static_validate.py` and equals the oracle array exactly. All static checks passed (`static_validate.stdout.json`).

## Fleet40 overlap classification

| fleet40 defect | classification at 2675a9d | evidence |
|---|---|---|
| `commands-list-unregistered-desktop-host` — `commands/list` omitted from handwritten desktop ENDPOINTS, causing router HTTP 404 | **fixed** | exact-candidate dispatcher inventory registration (`desktop_remote.rs:689,718-723`) plus fresh HTTP 200 runtime response |

No stale, residual, or new defect was found in this lane. Adjacent concerns visible in Host startup logs (legacy plugin composition warnings, command execution behavior, slash-menu caching/presentation) are outside this lane's contracted question and belong to their dedicated lanes; they do not alter the measured six-row `commands/list` response.

## Harness note: first attempt transparency

The first runtime attempt at `05:32:41Z` exited before product boot because the lane harness passed an uninitialized project directory. That is not product evidence: the production GPUI launcher initializes the project profile first (`rust/apps/dsh-gpui/src/launch.rs:173-203`; `rust/crates/host/src/desktop_runtime.rs:130-149`). The harness was corrected to mirror those three files exactly, the lock was reacquired without stealing it, and the successful evidence above comes entirely from the second run. First-attempt logs are retained as `attempt1-*` for auditability.

## Pass/fail matrix

| check | status | evidence |
|---|---|---|
| Binary manifest exact candidate and sha256 freshness | pass | `runtime-summary.json`, `runtime-evidence.jsonl` |
| Runtime serialization lock acquired/released without stealing | pass | `lock.log` |
| Desktop host launches and reaches ready | pass | ready at `2026-11-29T05:33:41.017888Z` |
| Real session creation | pass | `session-create-response.json` HTTP 200 |
| `commands/list` is not 404 | pass | HTTP 200 in `commands-list-response.json` |
| `commands/list` envelope success | pass | `result.ok=true` |
| Exactly six rows | pass | six decoded rows |
| Exact ordering `compact/export/feedback/goal/permission/plan` | pass | `commands-list-comparison.json` |
| Exact ids/descriptions/input/attachment metadata | pass | decoded equality with `oracle-catalog.expected.json` |
| Static oracle/candidate metadata mechanical comparison | pass | `static-analysis.json` |
| Desktop host route registration no longer handwritten/stale | pass | `candidate-source-excerpts.txt` |
| Process/tree cleanup and temp deletion | pass | exit 0; no `/tmp/dsh44-commands-catalog-*` remains |

Machine-readable result: `result.json`.
