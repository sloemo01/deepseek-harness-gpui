# commands-goal-plan-permission-residual evidence

Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust clone: `/Users/devin/repos/deepseek-harness-gpui`  
Runtime binary directory: `/Users/devin/dsh-fleet52-runtime` (`built_at=2026-11-29T09:59:45.796335+00:00`; sha256 values in `logs/binary-verification.log`)

## Runtime locking

`/tmp/dsh52-runtime-lock` was occupied continuously by other fleet52 lanes when this lane began. This lane started its own atomic `mkdir` waiter at `2026-11-29T10:08:39Z` (`pid=5843`) and did not steal another lane's lock. Final acquisition/run facts are recorded in `logs/lock-acquisition.log`, `logs/runtime-driver.log`, and `runtime-analysis.json` when available.

## Static exact-candidate findings

1. The exact candidate composes `commands/list` at `rust/apps/web/src/backend.rs:5317` by decoding `{agentId}` and calling `backend.command_runtime().list(Some(&ScopeKey::new(agent_id)))` (`src/rust-excerpts.txt`). The backend creates that runtime independently at `rust/apps/web/src/backend.rs:2600`.
2. The boot `CommandsFactory` creates a separate `CommandRuntime::new()` at `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1116-1119`; no exact-candidate production use of `Backend::command_runtime()` registers commands into the same runtime. Therefore the command catalog is architecturally disconnected even if `commands/list` returns HTTP 200.
3. Exact-candidate registration inventory has no backend `commands/execute` registration. The candidate migration contract states this explicitly: `rust/migration/validation/gpui-desktop-backend-contract.md:34-37` says `commands/execute` is consumed but **not composed** (GPUI-BC-004), and `permissionPresets/set` is consumed but **not composed** (GPUI-BC-005); implementation requirements are repeated at lines 65-66.
4. `rust/apps/dsh-gpui/src/remote.rs:350` nevertheless posts to `commands/execute`; it expects a JSON envelope, while `rust/crates/host/src/rpc.rs` returns plain 404 for unregistered unary endpoints. This means goal/plan/permission slash commands cannot execute or produce command/session state effects through the GPUI runtime.
5. `permissionPresets/catalog` is explicitly registered at `rust/apps/dsh/src/desktop_remote.rs:796-803`, but `CatalogLiveSessions.get()` returns `None` at lines 690-692 and only catalog is manually registered; unary routes are otherwise derived only from the dispatcher inventory at lines 806-820. Hence `permissionPresets/set` remains absent.
6. The old fleet45 GPPR-002 mechanism is gone rather than simply repeated: `rust/apps/web/src/command_handlers.rs` does not exist at this commit, and native `execute_goal_command` is only unit-test referenced (`src/static-grep.txt`). Goal activation is thus superseded/masked by the command-plane composition outage, not evidence that oracle goal activation is correctly integrated.
7. U+FEFF parsing remains mechanically divergent in the Rust port: oracle JavaScript `trim()`/`\s` treat U+FEFF as whitespace (`packages/goal/command-goal/src/index.ts:36-45`, `packages/interaction/permission-presets/src/index.ts:271-280`), while Rust `str::trim`/`char::is_whitespace` do not (`rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-314`, `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655`). `logs/js-rust-whitespace-check.log` gives direct witnesses: JS U+FEFF trim length 0 and regex true; Rust U+FEFF `is_whitespace=false`, trim length 3.

## Oracle anchors

- `packages/interaction/commands/src/index.ts:360-430`: `CommandRuntime.execute` is `@Remote`, emits `command/run`, invokes the handler, and settles `command/done`.
- `packages/interaction/commands/src/index.ts:314-320`: remote `list` returns effective name-sorted descriptors for the receiving agent scope.
- `packages/goal/command-goal/src/index.ts:136-174`: `/goal` calls `ctx.goals` create/edit/pause/resume/clear.
- `packages/goal/goal/src/index.ts:180-186,608-625`: goal activation is process-local `pendingActivation` committed as `goal/change`.
- `packages/goal/goal-round-driver/src/index.ts:383`: round driver requires `phase === 'active' && activation === 'armed'`.
- `packages/interaction/permission-presets/src/index.ts:325-327`: `setPreset` is a remote endpoint and applies policy through `setApprovalPolicy`.

## Serialized runtime result

The lane won `/tmp/dsh52-runtime-lock` at `2026-11-29T10:15:45Z` (`pid=69614`), launched exact manifest binary `/Users/devin/dsh-fleet52-runtime/dsh` as host pid `72070`, and released the lock at `2026-11-29T10:15:47Z` after clean shutdown. The authenticated host URL was `http://127.0.0.1:55237`; no GUI screenshot was taken because this is a deterministic unary API lane (`screenshot_at=null`).

Measured results:

- `session/create`: HTTP 200, `result.ok=true`, session `session-4f851bc9-8c60-401d-abea-890d72aa0a4a`.
- `commands/list`: HTTP 200, `result.ok=true`, `value=[]`; oracle expectation is exactly `compact/export/feedback/goal/permission/plan`.
- All 14 `commands/execute` probes (`/goal` create/status/pause/resume/edit/clear, `/plan` on/off, `/permission` status/read-only/U+FEFF/unknown, unknown command, plain text): HTTP 404, plain body `not found`.
- `permissionPresets/catalog`: HTTP 200, options `read-only`, `workspace-write`, `danger-full-access`, default `workspace-write`.
- `permissionPresets/set`: HTTP 404, plain body `not found`.
- `session/events`: HTTP 200 but zero records; no `command/run`, `command/done`, `goal/change`, `plan/mode`, `permission/preset`, sandbox, or approval events.

The runtime used a fresh minimal install anchor (`/tmp/dsh52-gpp-runtime-install`) and consequently logged unresolved legacy-plugin payload warnings. Those warnings are environmental, but they do not explain the counted failures: the exact candidate source proves `commands/execute` and `permissionPresets/set` are unregistered, and proves the catalog endpoint reads a separate backend-owned empty `CommandRuntime` even if all command plugins activate. The probe script preserved in `logs/desktop_probe.py` is the exact minimal-install script used for the measured run. A redundant full-poll waiter for a second probe was killed before it acquired the lock; it did not launch a process.

Final machine-readable matrix and defects are in `result.json`; raw request/response data is in `runtime-probe.json`; compact event extraction is in `runtime-analysis.json`.
