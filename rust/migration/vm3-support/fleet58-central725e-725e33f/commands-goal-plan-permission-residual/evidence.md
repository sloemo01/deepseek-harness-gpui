# commands-goal-plan-permission-residual — fleet58 central725e evidence

Lane: `commands-goal-plan-permission-residual`  
Exact candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`Embed WebKit in the native Browser sidebar`)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Immediate baseline revalidated, not copied: fleet57 central `4265dcaee0524760e053106a80a1dab890e3831f`.

## Verdict

**Fail.** The same five decisive goal/plan/permission defects are residual at exact candidate `725e33f2`:

1. Legacy `/goal` and `/plan` still execute through a shallow JSON-only `agent`, so oracle live-Agent state effects are impossible.
2. `permissionPresets/set` is still not composed/registered even though the native service method exists.
3. Rust whitespace semantics still diverge for U+FEFF; the live `/permission` implementation uses Rust `trim()`.
4. Thrown command handler failures still use non-oracle wire code `commands/execute-failed`.
5. `commands/list` still treats the wire id as a scope and returns a successful catalog for a missing live agent rather than resolving the exact receiving Agent.

No additional lane defect was proven from the post-fleet57 diff. The post-fleet57 changes are real but do not alter the decisive blocks: `src/mechanical-equality.json` records eight byte-identical decisive blocks, and `src/agents-projection-equality.json` records a ninth byte-identical agents-projection block that still lacks `turnBoundaryOf`. In particular, `permission_plane.rs` gained a live-session adapter and `backend.rs` changed around model/runtime composition, but the `permissionPresets` registration block, shallow-agent mirror, `handleInvokeCommand`, error mapping, and `commands/list` block are byte-identical to fleet57.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`
- Manifest candidate: exact `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Manifest build time: `2026-11-29T14:26:27.184922+00:00`
- Verification time: `2026-11-29T14:27:09Z`
- `/Users/devin/dsh-fleet58-runtime/dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, exact manifest match.
- `/Users/devin/dsh-fleet58-runtime/dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, exact manifest match.
- Evidence: `logs/binary-verification.log`.

A non-stealing runtime waiter (`run_when_lock_free.py`) was started. The fleet instruction's one-per-minute ceiling applies to absent/stale build-manifest polling; because the manifest was already fresh, lock acquisition is a mutex race rather than manifest polling. The initial once-per-minute waiter made these observations before being replaced by a throttled short-interval non-stealing waiter:
- 2026-11-29T14:33:05Z `workspace-relaunch-autoselect-rpc` pid 50708
- 2026-11-29T14:34:05Z `commands-compact-export-feedback-residual` pid 51904
- 2026-11-29T14:35:05Z `plugin-install-activate-residual` pid 54591
- 2026-11-29T14:36:05Z `right-sidebar-panels-residual` pid 57308
The short-interval waiter logs owner changes/throttled samples only, never steals or removes a foreign lock, writes owner/pid only after successful `mkdir`, and releases only its own ownership after process-tree teardown.

Runtime was acquired and measured twice. The final direct probe is `runtime-results.json`: exact binary verified at `2026-11-29T14:43:26.551932Z`, launched at `14:43:26.574482Z`, ready at `14:43:39.835325Z`, finished at `14:43:39.851202Z`, clean shutdown return code 0, and the second runner released `/tmp/dsh58-runtime-lock` cleanly at `14:43:42Z`. `runtime-results-first.json` is the first completed corroborating probe. No GUI screenshot is applicable to this backend unary/state lane. First-run runner remediation is documented transparently in `logs/runtime-lock.log`: its measurement completed and its host process exited, but the parent runner was mistakenly killed while adjusting a duplicate waiter; the stale lock was verified self-owned and processless before removal. No foreign lock or process was touched. No stale binary was launched. No lane temp tree or lane host/validate process remains.

**Cross-lane exact-candidate corroboration:** the sibling `commands-compact-export-feedback-residual` lane independently acquired the same lock, launched the same exact manifest binary at `2026-11-29T14:33:55.675478Z`, became ready at `14:34:12.176967Z`, and exited cleanly. Its `/feedback fleet58 validation feedback` call failed with `JS bridge transport error: command invocation failed: session.append is not a function`, and the wire error code was `commands/execute-failed`. This is not a substitute for direct `/goal`, `/plan`, and `/permission` probes, but it independently corroborates the shallow legacy command invocation facade behind GPPR-F58-001 and the exact error mapper behind GPPR-F58-004. Distilled evidence: `cross-lane-runtime-evidence.json`.


## Direct runtime confirmation at exact candidate

The final direct probe (`runtime-results.json`, raw event stream `logs/runtime-evidence.jsonl`; first probe retained as `runtime-results-first.json`) confirms the fail verdict:

| probe | observed exact-candidate result | oracle consequence |
|---|---|---|
| `/goal fleet58 runtime objective` | command error `The goal command is not valid for the current state. Run /goal to view available commands.`; no `goal/change` event | exact live-Agent identity/state mutation failed |
| `/plan` | wire error `commands/execute-failed`, message `JS bridge transport error: command invocation failed: this.ctx.agents.turnBoundaryOf is not a function`; no `plan/mode` event | legacy service-context capability missing before activation; invocation facade remains independently incapable of live plan state effects |
| `/plan off` | success `Plan mode is already inactive.` | consistent with no activation state, not a positive activation pass |
| `/permission` | success `current preset workspace-write (available: read-only, workspace-write, danger-full-access)` | ordinary empty-query behavior passes |
| `/permission \ufeff` | error `unknown preset "\ufeff"` | runtime-confirms U+FEFF divergence; oracle treats input as empty |
| `/permission read-only` then `/permission workspace-write` | both success; `permission/preset` and `sandbox/mode` appended at seq 8/9 and 12/13; final projection `workspace-write` | ordinary positive transition behavior passes |
| `permissionPresets/set` | HTTP 404 body `not found` | runtime-confirms endpoint absence |
| `commands/list` with missing id `session-00000000-0000-0000-0000-000000000000` | `ok=true` with catalog `[export, feedback, permission]` | runtime-confirms missing live-agent bypass |
| session domain events | initial seeded permission facts plus correct ordinary transition facts at seq 8/9 and 12/13; no `goal/change` or `plan/mode` anywhere | goal/plan state-effect failure; ordinary permission transition pass |

The second/final probe also found the post-execution command catalog exactly populated as `[compact, export, feedback, goal, permission, plan]`; initial startup listing was still the smaller early catalog, but that catalog-timing question belongs to the slash-catalog lane and is not counted as an additional defect here.

## Mechanical post-fleet57 delta

Lane-relevant files changed since fleet57 (`lane-relevant-diff-names.txt`):

```text
M rust/apps/dsh/src/desktop_remote.rs
M rust/apps/web/src/backend.rs
M rust/apps/web/src/permission_plane.rs
M rust/crates/cordis/src/js_bridge/node_worker.rs
```

The decisive blocks did **not** change (`src/mechanical-equality.json`):

| block | old line -> candidate line | byte identical |
|---|---:|---|
| shallow agent construction in `js_mirror.rs` | 71 -> 71 | yes |
| `handleInvokeCommand` in `node_worker.rs` | 6483 -> 6611 | yes |
| `makeAgentsProjection` in `node_worker.rs` | 2844 -> 2888 | yes; still no `turnBoundaryOf` |
| `LiveSlashCommandAgent` in `backend.rs` | 1873 -> 1876 | yes |
| execute error mapping in `backend.rs` | 2942 -> 2989 | yes |
| `commands/list` in `backend.rs` | 5685 -> 5812 | yes |
| desktop permission registration in `desktop_remote.rs` | 898 -> 895 | yes |
| `/permission` trim handler in `service.rs` | 633 -> 633 | yes |
| `set_preset` implementation in `service.rs` | 697 -> 697 | yes |

## Defect evidence

### GPPR-F58-001 / fleet57 GPPR-F57-001 — residual, high

**Legacy `/goal` and `/plan` execute through incomplete host/invocation facades, so oracle state effects cannot occur.**

Oracle requirements:
- `packages/goal/goal/src/index.ts:471-475` enforces exact live-Agent identity: `this.ctx.agents.get(agent.id) !== agent` throws `GOAL_AGENT_NOT_LIVE`.
- `packages/goal/goal/src/index.ts:608-625` commits durable `goal/change` through `agent.session.append` and emits the live event.
- `packages/plan/plan-mode/src/index.ts:405-420` requires the service context capability `ctx.agents.turnBoundaryOf(session)`; `lines 453-471` read `agent.session`, append `plan/mode`, and call `agent.inject`; `lines 277-285` call `agent.steer` for attached/message input.
- `packages/interaction/commands/src/index.ts:421-428` invokes the handler with the exact receiving `agent` and rethrows handler failure.

Exact candidate behavior:
- `rust/apps/web/src/backend.rs:1876-1893` has only the narrow native `LiveSlashCommandAgent` facade exposing scope/preset/log.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-98` fabricates a JSON object with only `id`, `sessionId`, and `session.id`; it has no live `session.append`, `inject`, `steer`, or object identity in the oracle agent registry.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6611-6637` passes `commandFacts.agent` directly into the legacy JS handler.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:2888-2901` projects `ctx.agents` with only `list`, `get`, and `currentInitiator`; there is no oracle `turnBoundaryOf` capability (`src/node-worker-agents-projection.txt`).
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:347-349,411-413,479-481` still admits `command-goal`, `goal`, and `plan-mode` as legacy compatibility plugins.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-57` composes `command-goal` and `plan-mode`.
- `src/native-registration-grep.txt`: native `PlanModeController::new` occurs only in tests; no production `GoalService::new` or native goal/plan registration glue appears in app/boot/bundle production paths.

State consequence: `/goal` cannot pass oracle `assertLive` and cannot create/edit/pause/resume/clear or append `goal/change`. `/plan` has two independent facade failures: the runtime exposes missing service-context `ctx.agents.turnBoundaryOf`, and the invocation object is still a plain object lacking live `session`/`inject`/`steer`. It therefore cannot append `plan/mode`, inject narration, or steer the user message. `command/run` may be logged, but oracle domain state effects are absent.

Reproduction shape: create a session, execute `/goal fleet58 runtime objective` or `/plan`, then inspect session events/projections. Oracle requires domain events/state; candidate either errors through the shallow object or produces no domain mutation.

### GPPR-F58-002 / fleet57 GPPR-F57-002 — residual, high

**`permissionPresets/set` remains unregistered despite the live `PermissionPresetService.set_preset` implementation.**

Oracle requirement:
- `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({ name: 'set' }) setPreset`, resolves the live session, applies preset/sandbox/approval writes, and returns `{currentValue}`.
- `packages/interaction/permission-presets/src/index.ts:364-368` throws `gateway/bad-request` when no live session exists.

Exact candidate behavior:
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:697-718` implements `set_preset` against `LiveSessions`.
- `rust/apps/dsh/src/desktop_remote.rs:912-918` explicitly registers only `permissionPresets/catalog`.
- `rust/apps/web/src/backend.rs:5225-5231` likewise registers only `permissionPresets/catalog` in the composed web dispatcher.
- `rust/apps/dsh/src/desktop_remote.rs:930-938` forwards only endpoints already present in dispatcher inventory; no `PermissionSetEndpoint` or dispatcher registration exists. `git grep` evidence is in `src/candidate-grep-and-diff.txt`.
- The candidate's own migration contract still says `permissionPresets/set` is consumed but **not composed** (`rust/migration/validation/gpui-desktop-backend-contract.md:37,66`), although adjacent statements about `commands/execute` are stale and were not used as proof.

State consequence: a direct `permissionPresets/set` call cannot append `permission/preset`, `sandbox/mode`, or `approval/policy`; it is a route absence/404 rather than the oracle Remote result or structured `gateway/bad-request`.

Changed but not fixed: `rust/apps/web/src/permission_plane.rs:27-33` now includes `BackendLiveSessions`, and the service constructor receives it at `backend.rs:5215-5223`. That removes one implementation obstacle but no route is exposed.

### GPPR-F58-003 / fleet57 GPPR-F57-003 — residual, medium

**U+FEFF whitespace semantics diverge; the permission half is live production behavior.**

Oracle behavior:
- `packages/interaction/permission-presets/src/index.ts:271-280` uses JavaScript `rawInput.trim()`.
- `packages/goal/command-goal/src/index.ts:37,44` uses JavaScript `trim()` and `/^edit(?=\s)/iu`.
- JavaScript probe (`logs/js-whitespace-check.log`) confirms `{feffTrimLength:0,editRegex:true,permissionEmpty:true}`.

Exact candidate behavior:
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655` uses Rust `raw_input.trim()` in production `/permission`.
- `rust/apps/web/src/permission_plane.rs:145-161` resolves the live agent/session and invokes this native handler.
- `rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-310` uses Rust `char::is_whitespace()`/`str::trim()` in the native parser. That parser remains unwired in production, so this half is latent rather than live.

State consequence: `/permission <U+FEFF>` is an unknown-preset error in candidate instead of the oracle empty-input current-preset success. The Unicode literal reproduction is `/permission \ufeff` after the slash command name.

### GPPR-F58-004 / fleet57 GPPR-F57-004 — residual, medium

**Thrown command-handler failures are surfaced with non-oracle code `commands/execute-failed`.**

Oracle behavior:
- `packages/interaction/commands/src/index.ts:421-428` rethrows the original handler error after appending `command/done`.
- `packages/api/gateway/src/index.ts:1493-1505` preserves `RemoteError` codes or maps ordinary throws to `gateway/internal`.

Exact candidate behavior:
- `rust/apps/web/src/backend.rs:2989-2994` maps every non-abort `CommandExecuteError` to wire code `commands/execute-failed`.
- This block is byte-identical to fleet57 (`src/mechanical-equality.json`).

State consequence: unexpected `/plan` or domain failures carry a wire code the oracle never emits, breaking typed error discrimination even when the human-readable message survives.

### GPPR-F58-005 / fleet57 GPPR-F57-005 — residual, medium

**`commands/list` bypasses exact live-Agent resolution for its wire `agentId`.**

Oracle behavior:
- `packages/interaction/commands/src/index.ts:309-320` declares `list(agent: Agent)`; the parameter is the exact receiving agent/scoped-layer key, resolved through the gateway lookup plane before invocation.
- `packages/api/session-controller/src/agent.ts:128-139` configures the `agent` lookup to call `resolveAgent` and throw its structured error; `lines 152-153,165-189` resolve or resume the ordinary session and return `session/not-found`/ownership failures rather than manufacturing a scope.

Exact candidate behavior:
- `rust/apps/web/src/backend.rs:5812-5825` constructs `ScopeKey::new(agent_id)` directly, optionally looks up a live agent only for preset scope, and always returns `command_runtime().list_with_preset(...)`; absence of the live agent is not an error.
- `commands/execute` at `backend.rs:2959-2966` does resolve the live agent and returns `session/not-found` if resolution fails, demonstrating the asymmetry.

State consequence: a missing/stale `agentId` receives a successful global command catalog rather than the oracle lookup/session failure, hiding dead-session UI state and weakening scoped-catalog fidelity.

## Positive static observation

Ordinary `/permission <preset>` is materially closer than goal/plan: `rust/apps/web/src/permission_plane.rs:145-169` resolves a live agent/session, calls the native service, and routes approval through `ApprovalService`. `service.rs:665-690` appends preset/sandbox/approval changes. The candidate unit test at `rust/apps/dsh/src/desktop_remote.rs:1841-1855` asserts projection movement from `read-only` to `workspace-write`. This does not excuse GPPR-F58-002/003.

## Artifact index

- `result.json` — machine-readable lane result and defects
- `pass-fail-matrix.json` — matrix
- `commands.txt` — exact command record
- `logs/binary-verification.log` — manifest/hash/mtime verification
- `runtime-results.json`, `runtime-results-first.json` — final and first direct exact-binary probe results
- `logs/runtime-evidence.jsonl`, `logs/runtime-evidence-first.jsonl` — exact control/HTTP runtime event streams
- `logs/runtime-lock.log` — serialized-lock acquisition/release/remediation observations
- `logs/js-whitespace-check.log` — JavaScript U+FEFF semantics probe
- `src/mechanical-equality.json`, `revalidate_mechanical.py`, `src/agents-projection-equality.json` — byte-level fleet57/candidate decisive-block comparisons and exact reproducible extractor
- `src/typescript-oracle-equality.json`, `compare_oracle_ts.py` — byte-level candidate/oracle TypeScript comparison
- `src/candidate-decisive-excerpts.txt` — exact candidate excerpts with line numbers
- `src/oracle-decisive-excerpts.txt` — oracle excerpts with line numbers
- `src/candidate-grep-and-diff.txt`, `src/native-registration-grep.txt` — registration/production-wiring negative evidence
- `src/permission-desktop.diff`, `src/backend.diff` — lane-relevant post-fleet57 diffs
- `validate_runtime.py`, `run_when_lock_free.py` — exact runtime probe/waiter scripts
- `cross-lane-runtime-evidence.json` — distilled exact-candidate sibling corroboration for shallow legacy command agents/error mapping
- `screenshots/README.txt` — why no GUI screenshot is applicable
