# Lane `commands-goal-plan-permission` evidence

## Verdict

**FAIL — 3 defects/residuals found by mechanical static oracle comparison.** No runtime pass is claimed: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at the initial and final checks, so there was no verified binary for central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`. No screenshots were captured and no UI lock was acquired.

## Provenance and freshness

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`2026-11-28T19:33:28-08:00`, present in the Rust clone object database).
- Rust checkout was **not switched**: `git show <central>:...` was used because the parent checkout remained at `57a22bc1c9747bb065bf72aa8a7435697f503641` and was behind `origin/gpui-rust-rewrite`.
- TypeScript oracle checkout commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Artifact/static analysis timestamps: see `logs/environment.log` and `logs/final-static-timestamp.log` (final static timestamp `2026-11-29T03:45:19Z`; result JSON written about `2026-11-29T03:46:03Z`).
- Binary build timestamp: none (static-only; manifest absent).
- Binary launch timestamp: none.
- Screenshot timestamp: none.

## Exact validation commands (representative)

Full command output is in `logs/`:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>
git -C /Users/devin/repos/deepseek-harness-gpui grep -nE 'handle_plan_command|execute_goal_command|handle_permission_command' b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/crates rust/apps
git -C /Users/devin/repos/deepseek-harness-gpui grep -nE 'register\(router,\s*"(commands/(list|execute)|permissionPresets/set)"|"commands/(list|execute)"' b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/apps/dsh/src rust/apps/web/src rust/crates/api
node -e 'const x="edit\uFEFFobjective"; console.log(JSON.stringify({js_feff_trim_length:"\uFEFF".trim().length,oracle_edit_regex:/^edit(?=\s)/iu.test(x)}))'
```

No cargo builds, broad test suites, dependency installs, worktrees, product-source edits, commits, pushes, or PRs were performed.

## Pass/fail matrix

| Surface | Oracle reference | Rust reference | Result |
|---|---|---|---|
| Generic command parse/list/execute lifecycle (`command/run` before handler; `command/done` settlement) | `packages/interaction/commands/src/index.ts:125-132`, `:360-431` | `rust/crates/interaction/commands/src/units/u007c/runtime.rs:403-425`, `:738-880` | **Mostly pass at unit-source level**, but **production integration fails** (GPP-001). |
| `/goal` grammar, exact result copy, state dispatch, attachment followup ordering | `packages/goal/command-goal/src/index.ts:35-46`, `:78-110`, `:118-188` | `rust/crates/goal/command-goal/src/units/u035b/mod.rs:290-315`, `:348-390`, `:418-519` | **Mostly pass at unit-source level**; whitespace divergence (GPP-003), production unwired (GPP-001). |
| Goal durable create/edit/pause/resume/clear shape and projection fold | `packages/goal/goal/src/index.ts:306-449`; `packages/goal/goal/src/fold.ts:273-334` | `rust/crates/goal/goal/src/units/u039b/service.rs:328-623`; `rust/crates/goal/goal/src/units/u039b/fold.rs:361-472` | Mutation/fold shapes mostly match; activation boundary incomplete (GPP-002). |
| `/plan` command, queued/deferred `plan/mode` effects, projection pending bit | `packages/plan/plan-mode/src/index.ts:136-165`, `:249-294`, `:453-488` | `rust/crates/plan/plan-mode/src/units/u032b/projection.rs:119-180`; `rust/crates/plan/plan-mode/src/units/u032b/controller.rs:401-479`, `:531-587` | **Pass at unit-source level**; production unwired (GPP-001). |
| `exit_plan_mode` validation, review answer handling, silent exit selection | `packages/plan/plan-mode/src/index.ts:297-400` | `rust/crates/plan/plan-mode/src/units/u032b/controller.rs:589-686` | **Pass at unit-source level**; production unwired (GPP-001). |
| `/permission` command, preset event before changed knob events, initial pinning | `packages/interaction/permission-presets/src/index.ts:259-283`, `:470-490`, `:501-529` | `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:619-691`, `:720-775` | **Mostly pass at unit-source level**; whitespace divergence (GPP-003), production unwired/incomplete endpoint coverage (GPP-001). |
| Permission projection fold | `packages/interaction/permission-presets/src/index.ts:96-152` | `rust/crates/interaction/permission-presets/src/units/u006b/projection.rs:18-117` | Basic event mapping matches; runtime not evaluated. |
| GPUI runtime behavior and visual evidence | TypeScript/React oracle runtime | Rust/GPUI binary at exact central commit | **Not evaluated**: no fresh manifest/binary. |

## Defects

### GPP-001 — Production command execution path is unwired/404-bound (critical)

The GPUI client fetches `commands/list` (`rust/apps/dsh-gpui/src/main.rs:10055-10084`) and executes slash commands through `commands/execute` (`rust/apps/dsh-gpui/src/main.rs:10150-10170`, `rust/apps/dsh-gpui/src/remote.rs:315-384`). The host RPC contract says unary endpoints remain explicit registrations (`rust/crates/host/src/rpc.rs:132-136`) and unregistered endpoints return not found (`rust/crates/host/src/rpc.rs:179-190`). Yet `install_desktop_remote` registers only `agentPresets/list`, `permissionPresets/catalog`, and the fixed endpoint list at `rust/apps/dsh/src/desktop_remote.rs:690-755`; neither `commands/list`, `commands/execute`, nor `permissionPresets/set` appears.

Independently, `execute_goal_command`, `handle_plan_command`, and `handle_permission_command` are referenced only by their own crates/tests (`logs/integration-grep.log`). The composition inventory still marks `@deepseek-ai/dsh-commands`, `@deepseek-ai/dsh-command-goal`, `@deepseek-ai/dsh-permission-presets`, and `@deepseek-ai/dsh-plan-mode` as legacy admissions “pending native factory implementation” (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:350-356`, `:478-485`). `rust/apps/dsh/Cargo.toml` depends only on the permission crate among these native command/domain crates; `rust/apps/dsh-gpui/Cargo.toml` depends on none of the host behavior crates.

**Effect:** no reliable production path exists for `/goal`, `/plan`, or `/permission` command execution or their state effects in the native GPUI/desktop surface. A runtime reproduction once a binary exists: open a session, enter `/goal test` or `/permission danger-full-access`; the command POST fails before `command/run`, `goal/change`, `plan/mode`, `permission/preset`, `sandbox/mode`, or `approval/policy` can be appended.

### GPP-002 — Goal activation commit boundary is not ported (high)

The oracle keeps `pendingActivation` with the pre-append log offset (`packages/goal/goal/src/index.ts:180-186`), uses `session/event` to arm only the matching local commit and disarm every other observed `goal/change` (`:256-270`), and clears the pending marker in `finally` after `session.append` (`:608-618`). The Rust port instead defines `GoalAgent::append_goal_change` as an infallible `u64` return (`rust/crates/goal/goal/src/units/u039b/service.rs:16-22`) and `commit` discards that seq then unconditionally calls `set_activation` (`:271-279`). There is no `pendingActivation` or session-event disarming path in the Rust goal crate.

**Effect:** resume/fork/replayed or externally produced goal changes do not deterministically reset process-local continuation authority as they do in the oracle. Append failure semantics are also unrepresentable. This is especially important because activation is explicitly process-local rather than durable.

### GPP-003 — JavaScript whitespace semantics are not preserved in goal/permission parsing (medium)

Oracle `/goal` uses JavaScript `String.trim` and `/^edit(?=\s)/iu` (`packages/goal/command-goal/src/index.ts:35-46`); oracle `/permission` uses `rawInput.trim()` (`packages/interaction/permission-presets/src/index.ts:271-280`). JavaScript `\s`/trim includes U+FEFF. The Rust goal port uses `str::trim` and `char::is_whitespace` (`rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-315`), and permission uses `raw_input.trim()` (`rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-656`); Rust Unicode White_Space does not include U+FEFF. The plan port explicitly implements the missing JS semantics including `\u{feff}` (`rust/crates/plan/plan-mode/src/units/u032b/controller.rs:1023-1030`), proving the required distinction was known.

Measured oracle check in `logs/js-whitespace-check.log`:

```json
{"js_feff_trim_length":0,"oracle_edit_regex":true}
```

**Reproduction:** `/goal edit\uFEFFobjective` is an edit in the oracle but a create-objective input in Rust; `/permission \uFEFF` is an empty/current-status invocation in the oracle but an unknown preset in Rust.

## Oracle comparison notes (passing surfaces)

- `/goal` command copy, command hints, attachment rejection, create/edit/pause/resume/clear dispatch order, compare-and-set refs, and attachment-before-fixed-text followup are mechanically mirrored in `rust/crates/goal/command-goal/src/units/u035b/mod.rs:348-519` against `packages/goal/command-goal/src/index.ts:78-188`.
- `/plan` command outcomes, attachment rejection for `off`, steering content ordering, pending-vs-committed state transitions, projection state version 5, and pending wire bit match `packages/plan/plan-mode/src/index.ts:136-165`, `:249-294`, `:453-488` in `rust/crates/plan/plan-mode/src/units/u032b/{projection.rs,controller.rs}`.
- `exit_plan_mode` validates committed active state and markdown shape, asks the exact review question, treats dismissal as a concluded unapproved turn, rejects revision/custom answers with oracle copy, and queues silent exit on approval (`packages/plan/plan-mode/src/index.ts:318-388`; Rust `controller.rs:592-686`).
- `/permission` names/catalog ordering, current/unknown/success text, auto admission before writes, preset append before changed knob appends, no-op suppression, and initial pin logic match `packages/interaction/permission-presets/src/index.ts:286-306`, `:415-490`, `:501-529` in `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:381-428`, `:430-516`, `:619-775` subject to GPP-003.

## Artifact contents

- `result.json` — machine-readable verdict, defects, matrix, timestamps.
- `oracle-src/` — exact oracle files copied for line-stable local comparison.
- `rust-src/` — exact `git show` output for central-commit Rust files.
- `logs/environment.log` — commit/manifest/environment facts.
- `logs/integration-excerpts.log` — numbered central-commit integration excerpts.
- `logs/integration-grep.log` — endpoint/handler/dependency grep evidence.
- `logs/rpc-router-excerpt.log` — numbered unary router excerpt.
- `logs/js-whitespace-check.log` — oracle JavaScript whitespace probe.
- `logs/final-manifest-check.log` — final manifest absence check.
