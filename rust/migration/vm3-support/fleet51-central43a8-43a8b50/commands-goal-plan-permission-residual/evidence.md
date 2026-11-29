# commands-goal-plan-permission-residual evidence

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (exact immutable `git show` inspection). Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Generated: `2026-11-29T09:37:54Z`.

## Verdict

**FAIL.** Exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` still cannot execute oracle-compatible `/goal`, `/plan`, or `/permission` commands in the production desktop/GPUI path. Command execution is uncomposed, command listing reads a disconnected empty registry, permission preset setting is uncomposed and has no live-session bridge, direct goal endpoints are absent, and one latent parser whitespace mismatch remains.

## Binary freshness

`/Users/devin/dsh-fleet51-runtime/build-manifest.json` matches the exact candidate and was built at `2026-11-29T09:24:01.185045+00:00`; `dsh` and `dsh-gpui` sha256/size match (`binary-verification.json`). Runtime launch remains serialized through `/tmp/dsh51-runtime-lock`; see Runtime section for final status.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| commands/list endpoint registration | **fail** | endpoint registered but reads backend-private empty registry |
| commands/execute endpoint registration | **fail** | no production remote endpoint registration found; GPUI shell consumes it |
| /goal execution and state effects | **fail** | no executable production command path and no direct goals/* host endpoints |
| /plan execution and state effects | **fail** | no executable production command path; no plan-mode command descriptor can reach UI catalog |
| /permission execution and permissionPresets/set | **fail** | set route absent; direct composition CatalogLiveSessions always returns None |
| goal command parser whitespace | **fail** | Rust trim()/char::is_whitespace does not; mechanically divergent but latent behind missing execution path |
| goal activation commit boundary | **fail** | fleet45 private-HashMap mechanism deleted, but no replacement executable production command path validates the boundary |

## Defects

### GPPR51-001 — commands/execute is consumed by GPUI but has no production host composition
- Severity/status/classification: **critical / residual / new-regression-relative-to-fleet45**
- Oracle refs: `packages/interaction/commands/src/index.ts:314-319`; `packages/interaction/commands/src/index.ts:360-430`
- Candidate refs: `rust/apps/dsh-gpui/src/remote.rs:349-358`; `rust/apps/web/src/backend.rs:5082-5090`; `rust/migration/validation/gpui-desktop-backend-contract.md:34-37,65-66`
- Expected oracle: POST-like remote execution dispatches the slash command, appends command/run, and emits command/done or a structured failure.
- Actual candidate: The GPUI slash transport calls commands/execute, but the desktop host has no such route, so command execution cannot start.
- State effects: No command/run, command/done, goal/change, plan/mode, or permission mutation can occur through slash execution.
- Error surfacing: The only possible user-visible outcome is a host transport/404 error rather than oracle command lifecycle errors.
- Mechanical evidence: Exact-candidate production host/backend grep for commands/execute has no hit. backend.rs registers only commands/list in this command surface. The migration contract itself says commands/execute is consumed but not composed (GPUI-BC-004).

### GPPR51-002 — commands/list reads an isolated backend-private registry that starts empty and has no production registration bridge
- Severity/status/classification: **critical / residual / new-regression-relative-to-fleet45**
- Oracle refs: `packages/interaction/commands/src/index.ts:314-319`
- Candidate refs: `rust/apps/web/src/backend.rs:2546`; `rust/apps/web/src/backend.rs:2636-2637`; `rust/apps/web/src/backend.rs:5082-5090`; `rust/crates/interaction/commands/src/units/u007c/runtime.rs:559-574`; `rust/crates/boot/app-boot/src/units/u093a/factories.rs:992-1014`; `rust/apps/dsh/src/desktop.rs:166-209`
- Expected oracle: Registered command descriptors including goal/plan/permission are visible per agent/scope.
- Actual candidate: The exposed list endpoint reads an empty disconnected registry, so the UI command catalog is structurally empty.
- State effects: Slash input is not recognized as a command; main.rs falls through to ordinary composer submission when no catalog command exists.
- Error surfacing: No oracle unknown-command error is produced because execution is never reached.
- Mechanical evidence: BrowserBackend constructs Arc::new(CommandRuntime::new()). CommandRuntime::new starts with empty global/scoped maps. Cordis CommandsPlugin separately constructs/mirrors another CommandRuntime. install_desktop_remote receives neither registry; commands/list invokes only backend.command_runtime().

### GPPR51-003 — permissionPresets/set remains uncomposed and the direct service has no live-session lookup
- Severity/status/classification: **high / residual / residual from fleet45 at exact candidate**
- Oracle refs: `packages/interaction/permission-presets/src/index.ts:271-280`; `packages/interaction/permission-presets/src/index.ts:325-327`; `packages/interaction/permission-presets/src/index.ts:343-355`
- Candidate refs: `rust/apps/dsh/src/desktop_remote.rs:687-694`; `rust/apps/dsh/src/desktop_remote.rs:718-745`; `rust/apps/dsh/src/desktop_remote.rs:796-804`; `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655,697-718`; `rust/migration/validation/gpui-desktop-backend-contract.md:37,66`; `rust/apps/dsh-gpui/src/main.rs:3839`
- Expected oracle: setPreset resolves a live session, applies the requested preset, emits permission state effects, and returns PermissionSelection.
- Actual candidate: UI can shape and call the endpoint, but host routing cannot reach the service; even if routed, the current composition cannot resolve a live session.
- State effects: No session permission selection changes.
- Error surfacing: Expected oracle errors such as unknown session/preset are replaced by route absence/transport failure.
- Mechanical evidence: CatalogLiveSessions.get always returns None. desktop_remote registers permissionPresets/catalog but not permissionPresets/set; exact-candidate production grep has no set route. The migration contract labels this residual GPUI-BC-005.

### GPPR51-004 — Direct goals/get/edit/pause/resume/clear remote endpoints are consumed by GPUI but not composed on desktop host
- Severity/status/classification: **high / new / newly classified surface at exact candidate (not a fleet45 overlap defect)**
- Oracle refs: `packages/goal/command-goal/src/index.ts:136-174`; `packages/goal/goal/src/index.ts:180-186,256-270,608-626`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:2671-2770`; `rust/apps/dsh/src/desktop.rs:166-209`; `rust/apps/dsh/src/desktop_remote.rs:796-821`
- Expected oracle: Goal mutations commit through goal service methods and the activation boundary with durable goal/change events.
- Actual candidate: Direct goal UI actions cannot reach any host implementation.
- State effects: No goal create/edit/pause/resume/clear state effect through direct remotes.
- Error surfacing: UI receives transport/route absence instead of typed goal revision/not-found/domain errors.
- Mechanical evidence: Exact-candidate gpui main calls goals/get/edit/pause/resume/clear. install_desktop_remote is passed no goal service and desktop_remote registers no goals/* endpoints; exact production grep for those route literals is absent.

### GPPR51-005 — Goal command parser whitespace differs from JavaScript for U+FEFF
- Severity/status/classification: **medium / residual / residual latent oracle divergence; exact implementation byte-identical to fleet45**
- Oracle refs: `packages/goal/command-goal/src/index.ts:35-45`
- Candidate refs: `rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-315`
- Expected oracle: JavaScript trim and /\s/ treat U+FEFF as whitespace.
- Actual candidate: Rust trim/is_whitespace do not treat U+FEFF as whitespace.
- State effects: If command execution is restored, `edit<FEFF>objective` would not enter the edit branch unlike oracle.
- Error surfacing: Latent behind GPPR51-001/002; not independently user-visible in current production candidate.
- Mechanical evidence: Node probe: edit\uFEFFx parses as edit and raw \uFEFF trims away. Exact rustc probe output: {"rust_feff_trim_len":1,"rust_feff_is_whitespace":false,"rust_edit_feff_matches":false}. Rust edit_rest uses char::is_whitespace, which excludes U+FEFF.

## Oracle comparison highlights

- Oracle `packages/interaction/commands/src/index.ts:314-319` exposes `list(agent)`; `:360-430` exposes `execute`, appends `command/run`, then `command/done` or structured failure.
- Oracle `packages/goal/command-goal/src/index.ts:35-45` parses with JavaScript `trim()` and `/^edit(?=\s)/iu`; `:136-174` delegates create/edit/pause/resume/clear to `ctx.goals`.
- Oracle `packages/goal/goal/src/index.ts:180-186,256-270,608-626` uses process-local pending activation across the synchronous append boundary and observes it in `session/event`.
- Oracle `packages/plan/plan-mode/src/index.ts:248-295` registers `/plan`; `:460-490` commits durable `plan/mode` state.
- Oracle `packages/interaction/permission-presets/src/index.ts:271-280` parses `/permission`; `:325-355` exposes remote `setPreset` and applies it to a live session.

## Candidate comparison highlights

- `rust/apps/dsh-gpui/src/remote.rs:349-358` sends slash lines to `commands/execute`, but exact production host/backend sources have no such route; candidate migration contract `rust/migration/validation/gpui-desktop-backend-contract.md:34-37,65-66` explicitly labels it GPUI-BC-004.
- `rust/apps/web/src/backend.rs:2546` creates a new `CommandRuntime`; `rust/crates/interaction/commands/src/units/u007c/runtime.rs:559-574` initializes it empty. `rust/crates/boot/app-boot/src/units/u093a/factories.rs:992-1014` mirrors JavaScript commands into a separate runtime. `rust/apps/web/src/backend.rs:5082-5090` exposes only the backend-private runtime through `commands/list`.
- `rust/apps/dsh/src/desktop_remote.rs:687-694` defines `CatalogLiveSessions.get` returning `None`; `:796-804` registers only `permissionPresets/catalog`. Contract lines `:37,66` label `permissionPresets/set` GPUI-BC-005.
- `rust/apps/dsh-gpui/src/main.rs:2671-2770` calls direct `goals/get/edit/pause/resume/clear`, but `rust/apps/dsh/src/desktop.rs:166-209` passes no goal service into desktop remote composition and no production `goals/*` registration was found.
- `rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-315` uses Rust `trim`/`char::is_whitespace`. Probe `rust-whitespace-check.log` shows U+FEFF is not whitespace in Rust, while `js-whitespace-check.log` shows it is in JavaScript.

## Fleet45-overlap classification

- Fleet45 GPPR-002 private activation HashMap implementation is gone because rust/apps/web/src/command_handlers.rs is deleted in the candidate. It is therefore superseded rather than literally residual, but activation is not validated as fixed because no production command execution replacement exists.
- Rust direct goal service append/commit logic may be internally close to oracle, but exact direct desktop composition does not expose it; internal unit quality does not repair product behavior.
- permissionPresets/catalog registration exists and is not itself counted as a defect.

## Runtime

Runtime probe **completed** under the serialized lock. Manifest binary build time: `2026-11-29T09:24:01.185045+00:00`. Lock acquired `2026-11-29T09:45:23Z`; exact verified `dsh` desktop-host process PID `13570` launched at `2026-11-29T09:45:35Z`; probe finished `09:45:36Z`; lock released and lane-owned temp state cleanup completed by `09:45:39Z`. No screenshot was taken because validation used deterministic owner-authenticated host HTTP API probes.

Observed exact-candidate runtime results (`runtime-probe.json`, normalized in `runtime-analysis.json`):

- `session/create`: HTTP 200, created `session-20feea09-a4af-4ae4-aa0f-4ab4f5d0a87b`.
- `commands/list`: HTTP 200, `ok=true`, `value=[]` — zero command descriptors for the live session.
- `commands/execute` shape probe `/goal`: HTTP 404, body `not found`.
- Every `/goal`, `/plan`, `/permission`, whitespace-variant, unknown-command, and plain-text slash transport probe: HTTP 404, body `not found`.
- `goals/get`: HTTP 404, body `not found`; `goals/pause`: HTTP 404, body `not found`.
- `permissionPresets/set`: HTTP 404, body `not found`.
- `session/events`: HTTP 200 with `records=[]`; there were no `command/run`, `command/done`, `goal/change`, `plan/mode`, or permission mutation events.

This runtime evidence confirms the static composition defects rather than replacing them: endpoint absence is structural in the exact source, and the empty command registry is structurally disconnected.

## Artifact inventory

- `result.json` — machine-readable verdict and defects.
- `commands.txt` — exact command families and binary launch invocation.
- `binary-verification.json`, `binary-verification.log`, `build-manifest.json` — exact candidate binary freshness evidence.
- `static-analysis.json` — exact blob hashes, route grep exits, and a note that the unavailable fleet50 commit was not used.
- `src/rust-excerpts.txt`, `src/oracle-excerpts.txt` — line-numbered source excerpts.
- `js-whitespace-check.log`, `rust-whitespace-check.log` — parser whitespace probes.
- `logs/runtime-driver.sh`, `logs/desktop_probe.py`, `logs/analyze_runtime.py`, runtime logs — runtime harness plus completed `runtime-probe.json` and normalized `runtime-analysis.json`.

No product source was edited, committed, pushed, or branch-switched. No screenshots were produced because this lane uses deterministic host API/static composition validation rather than visual GUI validation.
