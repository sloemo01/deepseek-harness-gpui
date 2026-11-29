# commands-goal-plan-permission-residual — fleet55 central973e validation

Verdict: **fail**, with **5 defects** at exact candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`.

This lane was evidence-only: no product source edit, commit, push, PR, branch switch, or artifact-binary copy. Static candidate evidence used `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path` / exact `git grep` against that commit. The TypeScript oracle was read at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Freshness and serialization

- Manifest copied to `logs/build-manifest.json`; candidate is exactly `973e20525b92dc7cd03d9f693c4dac30531dc9eb` and `built_at` is `2026-11-29T12:16:25.255056+00:00`.
- `logs/binary-verification.log` was recorded at `2026-11-29T12:19:42Z`; both `dsh` and `dsh-gpui` sha256 values exactly match the manifest.
- `/tmp/dsh55-runtime-lock` was never stolen. This lane's first waiter acquired it at `2026-11-29T12:32:59Z` but the inherited probe script failed before spawning `dsh` because a lane-script string/path bug called `.write_text()` on a `str`; no `dsh`/GUI process launched. The script was corrected (`logs/desktop_probe.py`) and a new honest waiter was started, then stopped during final cleanup while foreign owners still held the lock. No runtime proof is claimed. See `logs/runtime-lock.log`.
- Static composition below is decisive for both the fixed and residual classifications. Runtime entries in `result.json` are marked blocked, not treated as proof.

## Mechanical oracle comparison

`src/oracle-equality.json` shows these candidate TypeScript payloads are byte-identical to the oracle: commands, command-goal, goal, plan-mode, permission-presets, and base/web-app bundle patches. Thus the oracle behavior compared here is exact, not hand-waved.

`src/fleet54-to-candidate-file-equality.json` shows the post-fleet54 change is real: `desktop.rs`, `desktop_remote.rs`, `backend.rs`, `permission_plane.rs`, and command runtime changed, while the decisive legacy mirror (`js_mirror.rs`, `node_worker.rs`), native parsers, inventory, and migration contract are byte-identical to fleet54.

## Fixed since fleet54

1. **`commands/execute` is now composed.** Candidate `rust/apps/web/src/backend.rs:5682-5705` registers the cancellable endpoint; `backend.rs:2896-2939` resolves a live agent and invokes `CommandRuntime.execute`; `rust/apps/dsh/src/desktop_remote.rs:871-889` exposes every dispatcher unary endpoint on the desktop Host router. Fleet54 GPPR-F54-001 is fixed statically.
2. **The desktop command registry is now shared with the booted profile.** `rust/apps/dsh/src/desktop.rs:197-218` obtains the booted profile `commands` service and passes that exact Arc; `desktop_remote.rs:792-798` passes it into `BrowserBackendOptions`; `backend.rs:2750-2753` uses it. Fleet54's disconnected permanently empty registry is fixed for live desktop composition.
3. **Live `/permission` state effects are now wired.** `desktop_remote.rs:695-700` resolves live sessions; `backend.rs:2880-2887` materializes `LivePermissionSession`; `rust/apps/web/src/permission_plane.rs:124-163` invokes the native permission command against the exact live agent/session, and `permission_plane.rs:192-213` registers `/permission` in the shared runtime. Ordinary ASCII preset switching is statically oracle-shaped.

## Defects

### GPPR-F55-001 — residual, high: legacy `/goal` and `/plan` still receive a shallow JSON-only agent

Oracle anchors: `packages/goal/goal/src/index.ts:471-475` requires exact live Agent object identity and `608-625` appends `goal/change` through `agent.session`; `packages/plan/plan-mode/src/index.ts:453-470` requires `agent.session.append`/`agent.inject`, and lines `277-285` use `agent.steer`; `packages/interaction/commands/src/index.ts:421-428` requires the exact receiving Agent.

Candidate facts:

- The new native `LiveSlashCommandAgent` (`backend.rs:1871-1916`) is real, but legacy JavaScript handlers do not receive it.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-89` fabricates a JSON object containing only `id`, `sessionId`, and `session.id`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6462-6470` passes that `commandFacts.agent` directly to the legacy handler.
- The richer bridge `mirrorAgent` exists separately (`node_worker.rs:2598-2653`), including constrained session append and host-backed followup/steer/inject, but the command invocation path does not rehydrate or use it.

Effect: `/goal` cannot pass oracle `assertLive`, so no create/edit/pause/resume/clear and no durable `goal/change`. `/plan` cannot call `session.append`, `agent.inject`, or `agent.steer`, so no durable `plan/mode` or oracle message side effect. `command/run` may be appended, but the domain state effect is absent; failures are command errors or thrown bridge failures rather than correct oracle outcomes.

Reproduction: inspect the cited exact lines; when runtime is available, create a session and POST `commands/execute` with `/goal runtime probe` and `/plan`, then inspect `session/events` for `goal/change`/`plan/mode`.

### GPPR-F55-002 — residual/partially changed, high: `permissionPresets/set` remains unregistered

Oracle anchor: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({name:'set'}) setPreset`; lines `364-369` resolve the exact live Session or reject.

Candidate facts:

- The fleet54 live-session half is fixed: `desktop_remote.rs:695-700` now returns `backend.live_permission_session(id)` and `service.rs:697-715` implements `set_preset`.
- But `desktop_remote.rs:862-868` explicitly registers only `permissionPresets/catalog`.
- `src/endpoint-registration-grep.txt` finds no production `PermissionSetEndpoint` or `permissionPresets/set` registration. `backend.rs` has no dispatcher implementation for it, so the dynamic dispatcher forwarding loop cannot expose it either.
- The GPUI consumer explicitly names it at `rust/apps/dsh-gpui/src/main.rs:3690`.

Effect: direct `permissionPresets/set` still cannot write `permission/preset`, `sandbox/mode`, or `approval/policy`; expected behavior is route 404/not-composed rather than the oracle Remote result. `/permission` command switching is a separate path and is fixed for ordinary inputs.

### GPPR-F55-003 — residual/changed, medium: U+FEFF whitespace semantics diverge; permission half is now live

Oracle: JavaScript `trim()` and `\s` treat U+FEFF as whitespace (`permission-presets/src/index.ts:271-277`; `command-goal/src/index.ts:37,44`).

Candidate: native permission uses Rust `raw_input.trim()` at `service.rs:639`; native goal uses Rust `trim`/`char::is_whitespace` at `command-goal/mod.rs:278-309`. `logs/js-whitespace-check.log` shows JavaScript `feffTrimLength=0`, `editRegex=true`, `permissionEmpty=true`; Rust `feff_trim_length=3`, `feff_is_whitespace=false`, `edit_feff_matches=false`.

Because `/permission` is now native production, `/permission \uFEFF` is an unknown-preset error instead of the oracle empty-input current-preset response. The native goal parser remains unintegrated/latent (`src/native-goal-wiring-grep.txt`), but the same semantic defect exists there.

### GPPR-F55-004 — new, medium: thrown command-handler failures use non-oracle `commands/execute-failed`

Oracle `packages/api/gateway/src/index.ts:1493-1505` preserves `RemoteError` codes and maps ordinary thrown errors to `gateway/internal`. The oracle command executor rethrows the original handler failure after writing `command/done` (`commands/src/index.ts:421-430`). No oracle occurrence of `commands/execute-failed` exists.

Candidate `backend.rs:2933-2938` maps every non-abort `CommandExecuteError` to wire code `commands/execute-failed`. This affects the currently throwing `/plan` path and any unexpected domain failure. Cancellation is correctly separated as `gateway/cancelled`, but ordinary typed error surfacing is not oracle-compatible.

### GPPR-F55-005 — residual, medium: `commands/list` does not resolve a live Agent

Oracle `list(agent: Agent)` (`commands/src/index.ts:314-319`) receives a lookup-resolved exact live Agent; lookup failure is resolved before invocation (`api/gateway/src/index.ts:1076-1095`). Candidate `backend.rs:5671-5678` treats the wire `agentId` string directly as a `ScopeKey` and merely optionalizes a live-agent lookup for preset scope; it returns a successful catalog even for a missing/stale id. `commands/execute` correctly performs live resolution at `backend.rs:2903-2910`, making the asymmetry explicit.

## Contract note

`rust/migration/validation/gpui-desktop-backend-contract.md:35` is stale: it still says `commands/execute` is not composed. Line 37 remains accurate for `permissionPresets/set`. This inconsistency is validation documentation evidence, not counted as a product defect.

## Artifact map

Machine details: `result.json`, `static-analysis.json`, `pass-fail-matrix.json`. Exact excerpts and greps are under `src/`; runtime/freshness logs and the corrected probe are under `logs/`. No binaries, node_modules, target directories, payload caches, or large runtime state were copied.
