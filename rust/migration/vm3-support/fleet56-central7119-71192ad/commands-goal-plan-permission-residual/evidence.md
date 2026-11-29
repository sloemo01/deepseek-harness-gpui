# commands-goal-plan-permission-residual — fleet56 central 71192adb

Verdict: **fail**. Five fleet55 lane defects are still residual at exact candidate `71192adb8480ad4c6102f808a241edc620829e61`. No lane-relevant post-fleet55 fix was found; the decisive command/permission blocks are mechanically byte-identical to fleet55. No new lane defect is counted.

## Freshness and runtime boundary

- Candidate object verified as a commit; subject: `Align standalone system prompt and Plugins action presentation` (`logs/revision-verification.log`).
- Exact runtime source checkout `/Users/devin/dsh-central-baea` is the same commit and clean.
- Oracle checkout is `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `/Users/devin/dsh-fleet56-runtime/dsh` and `dsh-gpui` match the fleet56 manifest sha256/size/mtime exactly (`logs/binary-verification.log`). Manifest build time: `2026-11-29T13:05:31.842708+00:00`.
- This lane's own desktop-host probe waited for `/tmp/dsh56-runtime-lock` from 13:11:36Z to 13:23:09Z but never acquired it; the waiter was stopped without touching foreign owners (`logs/runtime-lock.log`). Therefore this lane claims no new self-launched runtime proof.
- Corroborating exact-candidate runtime evidence was copied from the serialized `plugin-invoke-registry-residual` lane into `cross-lane-runtime/`: that lane verified the same binary hash, launched at 13:10:07Z, received ready at 13:10:10Z, and released the lock. It proves the initial command catalog omission and the live `/goal` failure shape described below. It does not cover `/plan`, `/permission`, or `permissionPresets/set`; those conclusions here are static/decisive.

## Mechanical comparison summary

- All lane-relevant TypeScript payload files and bundle patches are byte-identical between the candidate and oracle (`src/oracle-equality.json`).
- `packages/`, `vendor/`, `native/`, `python/`, `apps/`, `docs/`, `scripts/`, and `snapshots/` have zero fleet55-to-candidate path differences (`src/typescript-tree-diff-fleet55-to-candidate.txt`).
- `js_mirror.rs`, `node_worker.rs`, permission service/parser, native goal/plan crates, inventory, bundle patches, and GPUI command client are byte-identical to fleet55 (`src/fleet55-to-candidate-file-equality.json`).
- Although `backend.rs`, `desktop_remote.rs`, and `main.rs` changed for other lanes, the decisive command/permission blocks are byte-identical (`src/command-block-equality.json`, `src/permission-block-equality.json`).

## Fixed aspects that remain fixed

1. `commands/execute` is composed as a cancellable production endpoint: `rust/apps/web/src/backend.rs:5701-5724`; it resolves the live agent and invokes `CommandRuntime.execute` at `backend.rs:2905-2948`.
2. The command catalog is backed by the shared command runtime for live desktop composition rather than a permanently disconnected empty registry: `backend.rs:5682-5700` and `rust/apps/dsh/src/desktop_remote.rs` dispatcher forwarding loop.
3. Ordinary `/permission` execution uses the live session plane: `desktop_remote.rs:695-700`, `backend.rs:2888-2896`, `rust/apps/web/src/permission_plane.rs:124-163`, with native command registration at `permission_plane.rs:192-213`. ASCII preset switching is therefore still a fixed area; the U+FEFF and direct-Remote defects below remain.

## Defects

### GPPR-F56-001 — residual, high: legacy `/goal` and `/plan` receive a shallow JSON-only agent, preventing oracle state effects

Oracle anchors:

- `packages/goal/goal/src/index.ts:471-475` requires exact live `Agent` object identity; `608-625` appends `goal/change` through `agent.session`.
- `packages/plan/plan-mode/src/index.ts:453-470` reads `agent.session`, appends `plan/mode`, and calls `agent.inject`; `277-285` calls `agent.steer`.
- `packages/interaction/commands/src/index.ts:421-428` requires the invocation agent to be the exact receiving agent.
- `packages/goal/command-goal/src/index.ts:126-199` and `packages/plan/plan-mode/src/index.ts:248-294` are the exact legacy handlers being mirrored.

Candidate facts:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-89` fabricates an object containing only `id`, `sessionId`, and `session.id`.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6462-6470` passes `commandFacts.agent` directly to the legacy handler; it does not rehydrate the richer mirror agent.
- `rust/apps/web/src/backend.rs:1873-1890` has only the native `CommandAgent` facade; it is not the exact legacy JS `Agent` object.
- Inventory still admits `@deepseek-ai/dsh-command-goal`, `@deepseek-ai/dsh-goal`, and `@deepseek-ai/dsh-plan-mode` as legacy (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:350-353,414-417,482-485`), and preset patches compose `command-goal`/`plan-mode` (`src/composition-inventory-excerpts.txt`).
- Native Rust goal/plan implementations exist only inside their own crates/tests; no production registration glue was found (`src/native-goal-plan-wiring-grep.txt`).

Exact-candidate runtime corroboration copied from `plugin-invoke-registry-residual`: after execute-triggered activation the catalog contains `goal` and `plan`, but bare `/goal` returns the generic command error `The goal command is not valid for the current state. Run /goal to view available commands.` rather than the oracle no-goal usage response (`cross-lane-runtime/commands-execute-response.json`). That is the observable consequence of `GOAL_AGENT_NOT_LIVE` being caught by the command-goal handler.

State effect: `/goal` cannot create/edit/pause/resume/clear or append `goal/change`; `/plan` cannot append `plan/mode`, inject the notice, or steer command-carried user content. `command/run`/`command/done` can exist without the oracle domain mutation.

Reproduction: create a session, activate the agent, execute `/goal runtime probe` and `/plan`, then inspect `session/events` for `goal/change` and `plan/mode`. Static object-identity evidence is decisive; cross-lane runtime confirms the `/goal` failure surface.

### GPPR-F56-002 — residual, high: `permissionPresets/set` is still not registered

Oracle anchor: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({ name: 'set' }) setPreset`; lines `364-369` resolve the exact live Session or throw `gateway/bad-request`.

Candidate facts:

- The live-session resolver half remains fixed: `rust/apps/dsh/src/desktop_remote.rs:695-700` and `rust/apps/web/src/backend.rs:2888-2896`.
- `PermissionPresetService.set_preset` exists at `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:697-718`.
- Only `permissionPresets/catalog` is explicitly registered at `desktop_remote.rs:863-869`.
- Exact production grep finds no `PermissionSetEndpoint`/`permissionPresets/set` registration; occurrences are only the GPUI wire-name projection, liveshare classifier, service implementation, and tests (`src/endpoint-registration-grep.txt`).

State effect: a direct `permissionPresets/set` call cannot write `permission/preset`, `sandbox/mode`, or `approval/policy`; expected behavior is HTTP 404/not-composed rather than the oracle Remote result. The GPUI session picker currently uses `/permission <preset>` (`rust/apps/dsh-gpui/src/main.rs:6902-6934`), so this is an API/contract defect even though that picker path avoids the missing Remote.

Reproduction: POST `permissionPresets/set` with `{request:{sessionId:<live>,preset:"workspace-write"}}` and inspect the route result/session events.

### GPPR-F56-003 — residual, medium: U+FEFF whitespace semantics diverge in live `/permission`

Oracle: JavaScript `trim()` and `\s` treat U+FEFF as whitespace (`permission-presets/src/index.ts:271-277`; `command-goal/src/index.ts:37,44`).

Candidate: native permission uses Rust `raw_input.trim()` at `service.rs:639`; native goal parsing uses Rust `trim`/`char::is_whitespace` at `command-goal/mod.rs:278-309` but is not production-wired. `logs/js-whitespace-check.log` shows JavaScript `feffTrimLength=0`, `editRegex=true`, `permissionEmpty=true`; Rust `feff_trim_length=3`, `feff_is_whitespace=false`, `edit_feff_matches=false`.

State effect: `/permission` followed by space+U+FEFF is an unknown-preset error instead of the oracle empty-input current-preset response. The same parser mismatch remains latent in the unwired native goal implementation.

### GPPR-F56-004 — residual, medium: thrown command failures use non-oracle `commands/execute-failed`

Oracle `packages/api/gateway/src/index.ts:1493-1505` preserves `RemoteError` codes and maps ordinary thrown errors to `gateway/internal`. The oracle command runtime rethrows the original handler failure after writing `command/done` (`commands/src/index.ts:421-430`). No oracle occurrence of `commands/execute-failed` exists.

Candidate `rust/apps/web/src/backend.rs:2942-2947` maps every non-abort `CommandExecuteError` to wire code `commands/execute-failed`. Cancellation is correctly separated as `gateway/cancelled`, but ordinary typed error surfacing is not oracle-compatible. The current `/plan` shallow-agent failure is one reproduction path.

### GPPR-F56-005 — residual, medium: `commands/list` does not resolve a live Agent and can hide scoped catalog state

Oracle `list(agent: Agent)` (`packages/interaction/commands/src/index.ts:314-319`) receives a lookup-resolved exact live Agent; lookup failure is resolved before invocation (`api/gateway/src/index.ts:1076-1095`).

Candidate `rust/apps/web/src/backend.rs:5685-5698` treats the wire `agentId` string directly as a `ScopeKey` and merely optionalizes a live-agent lookup for preset scope; it never errors when the agent is absent. `commands/execute` correctly performs live resolution at `backend.rs:2912-2919`.

Exact-candidate runtime corroboration: immediately after `session/create`, `commands/list` succeeds but contains only `export`, `feedback`, and `permission`; after `commands/execute` activates the live agent/preset, the same catalog exactly matches the oracle names `compact/export/feedback/goal/permission/plan` (`cross-lane-runtime/commands-list-comparison.json`, `commands-list-after-execute-comparison.json`). A definitely missing agent id likewise receives a successful global catalog rather than oracle lookup failure by static construction.

## Contract documentation note

`rust/migration/validation/gpui-desktop-backend-contract.md:35` is stale: it still says `commands/execute` is not composed. Line 37 still correctly says `permissionPresets/set` is not composed, although its live-session rationale is stale. This is validation-documentation evidence, not counted as a product defect.

## Artifact map

- Machine verdicts: `result.json`, `static-analysis.json`, `pass-fail-matrix.json`.
- Source/oracle evidence: `src/*.txt`, `src/*.json`.
- Runtime freshness/lock: `logs/build-manifest.json`, `logs/binary-verification.log`, `logs/revision-verification.log`, `logs/runtime-lock.log`, `logs/js-whitespace-check.log`.
- Exact-candidate cross-lane runtime corroboration: `cross-lane-runtime/*.json` with launch/ready/response timestamps inside the JSON.
- Probe driver retained for reproduction: `driver/desktop_probe.py`, `driver/run-probe-when-lock-free.sh`, `driver/postprocess_runtime.py`.
- No binaries, node_modules, target directories, payload caches, or large runtime state were copied. Lane temp paths `/tmp/dsh56-gpp-*` do not exist because the lane probe never launched.
