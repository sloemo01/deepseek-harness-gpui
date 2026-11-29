# commands-goal-plan-permission-residual — fleet60 centrald6e2 evidence

Lane: `commands-goal-plan-permission-residual`  
Exact candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`docs: readme progress — fusion wave-2`)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Immediate prior complete baseline revalidated, not copied: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b`.

## Verdict

**Fail.** The same five decisive goal/plan/permission defects are residual at exact candidate `d6e23593` and are directly runtime-confirmed on the fresh exact binary:

1. Legacy `/goal` and `/plan` still execute through shallow/incomplete host invocation facades, so oracle live-Agent state effects cannot occur.
2. `permissionPresets/set` is still not composed/registered even though the native service method exists.
3. Rust whitespace semantics still diverge for U+FEFF; live `/permission` uses Rust `trim()`.
4. Thrown command-handler failures still use non-oracle wire code `commands/execute-failed`.
5. `commands/list` still manufactures a scope and returns success for a missing live agent rather than resolving the exact receiving Agent.

No additional lane defect is counted. In particular, the initial command catalog was lazy/incomplete before execution (`export`, `feedback`, `permission`) and became complete after command execution; that catalog defect is owned by the catalog/plugin lanes, not double-counted here. Ordinary `/permission read-only` and `/permission workspace-write` passed and produced the expected permission/sandbox events.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`
- Manifest candidate: exact `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Manifest build time: `2026-11-29T15:20:18.665153+00:00`
- `/Users/devin/dsh-fleet60-runtime/dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, exact manifest match.
- `/Users/devin/dsh-fleet60-runtime/dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, exact manifest match.
- Runtime source worktree `/Users/devin/dsh-central-baea` head: exact `d6e23593aa48c69ef4e823a842eaddb61d2ad200`.
- Evidence: `logs/binary-verification.log` and `runtime-results.json`.

The non-stealing mkdir waiter contended with foreign lane owners from `15:22:53Z` through `15:29:22Z`, never removed or stole a foreign lock, then acquired `/tmp/dsh60-runtime-lock`. It wrote owner/pid, launched the host only while owning the lock, measured, shut the process down, and released its own lock at `15:29:39Z` with runner/validator rc=0 (`logs/runtime-lock.log`). Final direct probe timing:

- binary verified: `2026-11-29T15:29:22.465460Z`
- launch: `2026-11-29T15:29:22.483307Z`
- ready: `2026-11-29T15:29:34.632672Z`
- probe finished: `2026-11-29T15:29:34.647312Z`
- host shutdown return code: `0`

No GUI screenshot is applicable because this is a backend unary/state lane (`screenshots/README.txt`). No `/tmp/dsh60-gpp-runtime-*` lane temp tree remains and no lane validate/host process remains.

## Direct runtime confirmation at exact candidate

Raw exchange/control stream: `logs/runtime-evidence.jsonl`; distilled output: `runtime-results.json`.

| probe | observed exact-candidate result | oracle consequence |
|---|---|---|
| `/goal fleet60 runtime objective` | command error `The goal command is not valid for the current state. Run /goal to view available commands.`; no `goal/change` event | exact live-Agent identity/state mutation failed |
| `/plan` | wire error `commands/execute-failed`, message `JS bridge transport error: command invocation failed: this.ctx.agents.turnBoundaryOf is not a function`; no `plan/mode` event | oracle service-context capability missing before activation; live plan state effects impossible |
| `/plan off` | success `Plan mode is already inactive.` | consistent with no activation state, not a positive activation pass |
| `/permission` | success `current preset workspace-write ...` | positive control |
| `/permission \ufeff` | error `unknown preset "﻿" ...` | oracle JavaScript trim treats input as empty and should report current preset |
| `/permission read-only` | success `preset read-only`; `permission/preset` seq 8 and `sandbox/mode` seq 9 | positive pass |
| `/permission workspace-write` | success `preset workspace-write`; `permission/preset` seq 12 and `sandbox/mode` seq 13 | positive pass |
| `permissionPresets/set` | HTTP 404 body `not found` | oracle Remote is absent, so no state write or oracle bad-request taxonomy |
| `commands/list` with missing session-shaped id | `ok=true` catalog (`export`, `feedback`, `permission`) | oracle exact receiving-Agent lookup fails before list |

Initial durable domain state included `permission/preset` seq 0, `sandbox/mode` seq 1, and `approval/policy` seq 2. Ordinary `/permission` transitions appended permission/sandbox events; no `goal/change` or `plan/mode` ever appeared. Final permission projection remained `workspace-write`.

## Mechanical revalidation since fleet58

Lane-relevant files changed since fleet58 (`lane-relevant-diff-names.txt`):

```text
M rust/apps/dsh/src/desktop_remote.rs
M rust/apps/web/src/backend.rs
M rust/crates/cordis/src/js_bridge/node_worker.rs
```

The production diffs do not alter decisive lane behavior. `backend.rs` and `desktop_remote.rs` diffs in the lane-relevant hunks are test-only; `node_worker.rs` adds native permission/runtime-context plumbing for pre-step prompts, but the decisive command invocation and agents-projection blocks are unchanged. `src/mechanical-equality.json` records byte-identical fleet58/candidate blocks for:

- shallow agent construction in `js_mirror.rs` (candidate line 72)
- `handleInvokeCommand` in `node_worker.rs` (candidate line 6623)
- `makeAgentsProjection` in `node_worker.rs` (candidate line 2898; still no `turnBoundaryOf`)
- `LiveSlashCommandAgent` in `backend.rs` (candidate line 1876)
- execute error mapping in `backend.rs` (candidate line 2989)
- `commands/list` in `backend.rs` (candidate line 5812)
- desktop permission registration in `desktop_remote.rs` (candidate line 910)
- `/permission` trim handler in `service.rs` (candidate line 633)
- `set_preset` implementation in `service.rs` (candidate line 697)

Lane-relevant oracle TypeScript files embedded at exact candidate are byte-identical to the TypeScript oracle checkout for all six decisive files (`src/typescript-oracle-equality.json`).

## Defect evidence

### GPPR-F60-001 / fleet58 GPPR-F58-001 — residual, high

**Legacy `/goal` and `/plan` execute through incomplete host/invocation facades, so oracle state effects cannot occur.**

Oracle requirements:

- `packages/goal/goal/src/index.ts:471-475` enforces exact live-Agent identity: `this.ctx.agents.get(agent.id) !== agent` throws `GOAL_AGENT_NOT_LIVE`.
- `packages/goal/goal/src/index.ts:608-625` commits durable `goal/change` through `agent.session.append` and emits the live event.
- `packages/plan/plan-mode/src/index.ts:405-420` requires service-context capability `ctx.agents.turnBoundaryOf(session)`; lines 453-471 read `agent.session`, append `plan/mode`, and call `agent.inject`; lines 277-285 call `agent.steer` for attached/message input.
- `packages/interaction/commands/src/index.ts:421-428` invokes the handler with the exact receiving `agent` and rethrows handler failure.

Exact candidate behavior:

- `rust/apps/web/src/backend.rs:1876-1893` has only the narrow native `LiveSlashCommandAgent` facade exposing scope/preset/log.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:72-102` fabricates JSON with only `id`, `sessionId`, and `session.id`; it has no live `session.append`, `inject`, `steer`, `followup`, or oracle object identity in the agent registry.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6623-6645` passes `commandFacts.agent` directly into the legacy JS handler.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:2898-2911` projects `ctx.agents` with only `list`, `get`, and `currentInitiator`; there is no oracle `turnBoundaryOf` capability (`src/mechanical-equality.json`).
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:347,411,479` still admits `command-goal`, `goal`, and `plan-mode` as legacy compatibility plugins; `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-57` composes `command-goal` and `plan-mode`.
- `src/native-registration-grep.txt`: no production `GoalService::new` or `PlanModeController::new` registration glue appears in app/boot/bundle production paths.

Runtime confirmation: `/goal fleet60 runtime objective` returned the generic invalid-state command error and no `goal/change`; `/plan` failed before activation because `this.ctx.agents.turnBoundaryOf is not a function` and no `plan/mode` exists. Cross-lane exact-candidate `/feedback` failure `session.append is not a function` (`cross-lane-runtime-evidence.json`) independently corroborates the shared shallow JSON-only legacy command object.

### GPPR-F60-002 / fleet58 GPPR-F58-002 — residual, high

**`permissionPresets/set` remains unregistered despite the live `PermissionPresetService.set_preset` implementation.**

Oracle requirement: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({ name: 'set' }) setPreset`, resolves the live session, applies preset/sandbox/approval writes, and returns `{currentValue}`; lines 364-368 throw `gateway/bad-request` when no live session exists.

Exact candidate behavior:

- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:697-718` implements `set_preset` against `LiveSessions`.
- `rust/apps/dsh/src/desktop_remote.rs:908-918` explicitly registers only `permissionPresets/catalog` in the permission-specific block.
- `rust/apps/web/src/backend.rs:5217-5231` likewise registers only `permissionPresets/catalog` in the composed web dispatcher.
- No backend production registration for `permissionPresets/set` exists (`src/native-registration-grep.txt`). The UI naming entry in `dsh-gpui` is a consumer, not composition.
- The candidate's own contract still lists `permissionPresets/set` as an implementation requirement at `rust/migration/validation/gpui-desktop-backend-contract.md:37,66`.

Runtime confirmation: exact-binary unary `permissionPresets/set` returned HTTP 404 body `not found`; no permission/sandbox/approval write came through that endpoint.

### GPPR-F60-003 / fleet58 GPPR-F58-003 — residual, medium

**U+FEFF whitespace semantics diverge; the permission half is live production behavior.**

Oracle behavior: `packages/interaction/permission-presets/src/index.ts:271-280` uses JavaScript `rawInput.trim()`; `packages/goal/command-goal/src/index.ts:37,44` uses JavaScript `trim()` and `/^edit(?=\s)/iu`. The JavaScript probe (`logs/js-whitespace-check.log`) confirms `{feffTrimLength:0,editRegex:true,permissionEmpty:true}`.

Exact candidate behavior: `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655` uses Rust `raw_input.trim()` in production `/permission`, reached through `rust/apps/web/src/permission_plane.rs:145-169`. `rust/crates/goal/command-goal/src/units/u035b/mod.rs:290-310` uses the same Rust semantics in the native parser; that parser remains unwired, so the goal half is latent rather than live.

Runtime confirmation: `/permission \ufeff` returned `unknown preset "﻿"` instead of the oracle empty-input current-preset success.

### GPPR-F60-004 / fleet58 GPPR-F58-004 — residual, medium

**Thrown command-handler failures are surfaced with non-oracle code `commands/execute-failed`.**

Oracle behavior: `packages/interaction/commands/src/index.ts:421-428` rethrows the original handler error after appending `command/done`; `packages/api/gateway/src/index.ts:1493-1505` preserves `RemoteError` codes or maps ordinary throws to `gateway/internal`.

Exact candidate behavior: `rust/apps/web/src/backend.rs:2989-2994` maps every non-abort `CommandExecuteError` to wire code `commands/execute-failed`. The block is byte-identical to fleet58 (`src/mechanical-equality.json`).

Runtime confirmation: `/plan` returned wire error `commands/execute-failed`. Cross-lane exact-candidate `/feedback` also returned `commands/execute-failed` for `session.append is not a function`, independently confirming the mapper (`cross-lane-runtime-evidence.json`).

### GPPR-F60-005 / fleet58 GPPR-F58-005 — residual, medium

**`commands/list` bypasses exact live-Agent resolution for its wire `agentId`.**

Oracle behavior: `packages/interaction/commands/src/index.ts:309-320` declares `list(agent: Agent)`; the parameter is the exact receiving agent/scoped-layer key resolved through the gateway lookup plane. `packages/api/session-controller/src/agent.ts:128-139,152-153,165-189` resolves or resumes the ordinary session and returns structured session/ownership failures rather than manufacturing a scope.

Exact candidate behavior: `rust/apps/web/src/backend.rs:5812-5825` constructs `ScopeKey::new(agent_id)` directly, optionally looks up a live agent only for preset scope, and always returns `command_runtime().list_with_preset(...)`; absence of the live agent is not an error. `commands/execute` at `backend.rs:2959-2966` does resolve the live agent first, demonstrating the asymmetry.

Runtime confirmation: a syntactically valid but missing session id returned `ok=true` with a global catalog (`export`, `feedback`, `permission`).

## Positive static/runtime observation

Ordinary `/permission <preset>` is materially closer than goal/plan: `rust/apps/web/src/permission_plane.rs:145-169` resolves a live agent/session, invokes the native service, and routes approval through `ApprovalService`; `service.rs:665-690` appends preset/sandbox/approval changes. Runtime confirmed two successful transitions and matching permission/sandbox durable events. This does not excuse GPPR-F60-002/003.

## Artifact index

- `result.json` — machine-readable lane result and defects
- `pass-fail-matrix.json` — pass/fail matrix
- `commands.txt` — exact command/probe record
- `logs/binary-verification.log` — manifest/hash/mtime verification
- `runtime-results.json` — direct exact-binary probe results
- `logs/runtime-evidence.jsonl` — raw control/HTTP runtime event stream
- `logs/runtime-lock.log` — serialized-lock acquisition/release observations
- `logs/js-whitespace-check.log` — JavaScript U+FEFF semantics probe
- `src/mechanical-equality.json`, `mechanical_compare.py` — byte-level fleet58/candidate decisive-block comparison
- `src/typescript-oracle-equality.json`, `compare_oracle_ts.py` — byte-level candidate/oracle TypeScript comparison
- `src/candidate-decisive-excerpts.txt` — exact candidate excerpts with line numbers
- `src/oracle-decisive-excerpts.txt` — oracle excerpts with line numbers
- `src/native-registration-grep.txt` — registration/production-wiring negative evidence
- `src/backend-post-fleet58.diff`, `src/desktop-remote-post-fleet58.diff`, `src/node-worker-post-fleet58.diff` — lane-relevant post-fleet58 diffs
- `validate_runtime.py`, `run_when_lock_free.py` — exact runtime probe/waiter scripts
- `cross-lane-runtime-evidence.json` — distilled exact-candidate sibling corroboration for `/goal`, shallow-agent failure, and error mapping
- `screenshots/README.txt` — why no GUI screenshot is applicable
