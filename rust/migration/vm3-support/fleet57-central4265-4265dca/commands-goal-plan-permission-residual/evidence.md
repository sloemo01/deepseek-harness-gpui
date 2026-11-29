# commands-goal-plan-permission-residual — fleet57 central 4265dcae

Verdict: **fail**. Five fleet56 lane defects remain **residual** at exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`. No new lane defect is counted. This is not copied fleet56 proof: every decisive candidate file/block was re-read with `git show` at the exact commit and mechanically compared with fleet56 and the TypeScript oracle.

## Freshness and runtime boundary

- Candidate object verified as commit `4265dcaee0524760e053106a80a1dab890e3831f`, subject `Expect the shipped session title projection` (`logs/revision-verification.log`).
- Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names the exact candidate and build time `2026-11-29T13:44:49.602918+00:00` (`logs/build-manifest.json`).
- Binary verification at `2026-11-29T13:45:42Z`: both sha256 values and sizes match the manifest exactly (`logs/binary-verification.log`).
- No runtime process was launched by this lane. `/tmp/dsh57-runtime-lock` was foreign-owned by `file-rwe-tools-residual` pid `91684` when checked at `2026-11-29T13:49:14Z` then rotated through other lanes; this lane’s own waiter pid `19601` waited from `2026-11-29T13:55:30Z` to about `2026-11-29T13:57Z`, never acquired it, and was stopped without launching a process. This lane did not steal the lock, touch foreign processes, or use a stale binary (`logs/runtime-lock.log`). There is therefore no launch time or screenshot time. The fail verdict is static and decisive, not runtime-dependent.

## Mechanical candidate delta since fleet56

`lane-relevant-diff-names.txt` and `src/relevant.diff` show these post-fleet56 changes in the searched lane surface:

- `rust/apps/dsh/src/desktop_remote.rs`: native remote-connection status/pairing endpoints were added.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`: the client remote-connection legacy admission was removed.
- `rust/crates/cordis/src/js_bridge/node_worker.rs`: sandbox-policy snapshots were threaded through tool invocation.

Those changes do not touch the decisive lane blocks. `src/changed-file-lane-block-equality.json` proves byte equality for:

- `handleInvokeCommand` in `node_worker.rs`
- desktop permission registration in `desktop_remote.rs`
- goal and plan legacy admissions in `inventory.rs`

`src/mechanical-equality.json` additionally proves byte equality for `backend.rs`, `permission_plane.rs`, `js_mirror.rs`, the permission service, native goal/plan crates, and the standard preset patch. The six lane-relevant embedded TypeScript oracle files are byte-identical to oracle `4b399c39`.

## Defects

### GPPR-F57-001 — residual high: shallow JSON-only agent prevents oracle `/goal` and `/plan` state effects

Oracle:

- `packages/goal/goal/src/index.ts:471-475` requires exact live-agent object identity (`this.ctx.agents.get(agent.id) !== agent` throws).
- `packages/goal/goal/src/index.ts:608-625` commits `goal/change` through `agent.session.append`.
- `packages/plan/plan-mode/src/index.ts:453-471` reads `agent.session`, appends `plan/mode`, and calls `agent.inject`; `277-285` calls `agent.steer`.
- `packages/interaction/commands/src/index.ts:421-428` invokes handlers with the exact receiving agent.

Candidate:

- `rust/apps/web/src/backend.rs:1873-1890` keeps the real live Agent behind the narrow native `CommandAgent` facade.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-89` fabricates only `{id, sessionId, session:{id}}` for legacy command invocation.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6505` passes `commandFacts.agent` directly into the legacy handler.
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:347-349,411-413,479-481` still admits `command-goal`, `goal`, and `plan-mode` as legacy.
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:46-57` still composes `command-goal` and `plan-mode`.
- `src/candidate-grep.txt` shows native Rust goal/plan implementations only inside their crates/tests, with no production registration glue.

Effect: `/goal` cannot pass exact identity and cannot write `goal/change`; `/plan` receives a plain object without the live `session.append`, `agent.inject`, and `agent.steer` behavior and cannot write `plan/mode` or steer. `command/run` may exist, but oracle domain state does not.

Reproduction: create a session, execute `/goal runtime probe`, `/goal`, `/plan`, and inspect durable events for `goal/change` and `plan/mode`; statically, follow the object-identity/method chain above.

### GPPR-F57-002 — residual high: `permissionPresets/set` is unregistered

Oracle: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({name:"set"}) setPreset`; `364-369` resolves the live Session or throws `gateway/bad-request`.

Candidate:

- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:693-718` implements `set_preset`.
- `rust/apps/dsh/src/desktop_remote.rs:915-921` registers only `permissionPresets/catalog` explicitly.
- `desktop_remote.rs:933-941` forwards only endpoints already in the dispatcher inventory.
- `src/candidate-grep.txt` finds `permissionPresets/set` in the GPUI consumer and liveshare classifier but no production endpoint registration.
- `src/changed-file-lane-block-equality.json` proves this registration block is unchanged since fleet56.

Effect: a direct `permissionPresets/set` call cannot write `permission/preset`, `sandbox/mode`, or `approval/policy`; the expected observable is route 404/not-composed rather than the oracle Remote result.

Reproduction: create a session and POST `permissionPresets/set` with `{request:{sessionId,preset:"workspace-write"}}`; inspect route result and session events.

### GPPR-F57-003 — residual medium: U+FEFF whitespace semantics diverge in live `/permission`

Oracle: `packages/interaction/permission-presets/src/index.ts:271-277` uses JavaScript `rawInput.trim()`; JavaScript treats U+FEFF as whitespace. The oracle goal parser likewise uses JavaScript trim/`\s` behavior (`packages/goal/command-goal/src/index.ts:37,44`).

Candidate:

- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655` uses Rust `raw_input.trim()` in the native production `/permission` handler.
- `rust/apps/web/src/permission_plane.rs:124-158` invokes that native handler against the live session.
- `rust/crates/goal/command-goal/src/units/u035b/mod.rs:277-309` has the same latent `char::is_whitespace`/`trim` mismatch but remains unwired in production.
- `logs/js-whitespace-check.log` at `2026-11-29T13:48:04Z`: JavaScript `feffTrimLength=0/editRegex=true/permissionEmpty=true`; Rust `feff_trim_length=1/feff_is_whitespace=false/edit_feff_matches=false`.

Effect: `/permission` followed by one U+FEFF is an unknown-preset error instead of the oracle empty-input current-preset response.

Reproduction: execute `/permission \uFEFF` and compare with empty `/permission`.

### GPPR-F57-004 — residual medium: thrown command errors use non-oracle `commands/execute-failed`

Oracle:

- `packages/interaction/commands/src/index.ts:421-430` rethrows the original handler failure after `command/done` settlement.
- `packages/api/gateway/src/index.ts:1493-1505` preserves `RemoteError` codes and maps ordinary thrown errors to `gateway/internal`.

Candidate: `rust/apps/web/src/backend.rs:2942-2947` maps every non-abort command execution error to `commands/execute-failed`. `backend.rs` is byte-identical to fleet56 (`src/mechanical-equality.json`).

Effect: typed wire discrimination diverges even when the human-readable message survives.

Reproduction: force any command handler/domain throw (the shallow `/plan` object is enough) and inspect the RPC error code.

### GPPR-F57-005 — residual medium: `commands/list` does not resolve a live Agent

Oracle: `packages/interaction/commands/src/index.ts:309-320` declares `@Remote list(agent: Agent)`; `packages/core/agent/src/index.ts:273-280` maps wire `agentId` through the exact live-agent lookup (`resolve: sessionId => this.get(sessionId)`), not a free-floating scope string.

Candidate: `rust/apps/web/src/backend.rs:5685-5698` treats the wire `agentId` string directly as `ScopeKey` and only optionally looks up a live agent for preset scope. It never errors when the agent is absent. By contrast `commands/execute` at `backend.rs:2912-2919` resolves the live agent and returns `session/not-found` when missing.

Effect: a stale/missing agent id receives a successful global command catalog rather than the oracle lookup/session failure.

Reproduction: call `commands/list` with `agentId: "session-definitely-missing"` and compare with `commands/execute` for the same id.

## Pass/fail matrix

The machine-readable matrix is `pass-fail-matrix.json`; the complete structured result is `result.json`.

## Artifact discipline

Only small source excerpts, logs, diffs, and JSON were written here. No binaries, payload caches, `node_modules`, target directories, extraction trees, or large runtime state were copied. No product source was edited; no commit/push/PR/branch operation was performed.
