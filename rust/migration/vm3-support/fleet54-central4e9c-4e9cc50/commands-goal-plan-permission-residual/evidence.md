# commands-goal-plan-permission-residual — fleet54 central4e9c validation

Verdict: **fail**, with **5 defects**. Exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` still cannot execute or enumerate goal/plan/permission slash commands in the GPUI desktop backend, `permissionPresets/set` remains absent and live-session-less, the legacy-command mirror still cannot supply the exact live Agent/Session needed by those handlers, and the native Rust goal/permission parsers still diverge from the TypeScript oracle for U+FEFF.

This lane is evidence-only. No product source was edited, committed, pushed, or PR'd. The parent checkout was never switched. Static Rust evidence used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path` or exact `git grep` against that commit.

## Runtime freshness and serialization

- Fleet54 manifest: `logs/build-manifest.json`.
- Manifest candidate: exactly `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`.
- Manifest `built_at`: `2026-11-29T11:33:17.537254+00:00`.
- Verified before any launch at `2026-11-29T11:34:03Z` (`logs/binary-verification.log`):
  - `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`, mtime `2026-11-29T11:33:17.313430Z`.
  - `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`, mtime `2026-11-29T11:33:17.409582Z`.
  - both exactly match the manifest.
- **No current runtime was launched.** `/tmp/dsh54-runtime-lock` was acquired at `2026-11-29T11:42:15Z` by foreign lane `bash-jobs-lifecycle-residual` pid `29721`. Its `/tmp/dsh54-lock-waiter-bash-jobs.sh` enters `while true; do sleep 3600; done` immediately after `mkdir` and never removes the lock. This lane did not steal or remove that lock and did not launch any `dsh`/GUI process. Evidence: `runtime-blocked.json`, `logs/runtime-blocked.log`.
- A corrected current-candidate authenticated desktop-host probe was prepared at `logs/desktop_probe.py`, with posix-spawn fd-3 handling, but was not executed because the lock never became honestly available.
- Therefore no fleet53 runtime response is treated as current proof. The fail verdict below rests on exact-candidate static/propositional evidence; fleet53 artifacts were used only as prior-candidate comparison context.

## Mechanical oracle/candidate comparison

`src/oracle-equality.json` shows the exact candidate's TypeScript payloads for this lane are byte-identical to oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` for:

- `packages/interaction/commands/src/index.ts`
- `packages/goal/command-goal/src/index.ts`
- `packages/goal/goal/src/index.ts`
- `packages/plan/plan-mode/src/index.ts`
- `packages/interaction/permission-presets/src/index.ts`
- base and web-app bundle patches

Thus the oracle behavior is not in doubt: the oracle profile really registers `compact`, `export`, `feedback`, `goal`, `permission`, and `plan`, and the goal/plan/permission handlers are the oracle handlers.

`src/file-equality.txt` shows the decisive fleet53 Rust files are byte-identical at fleet54: `desktop_remote.rs`, `factories.rs`, native `command-goal`, native `permission-presets`, `js_mirror.rs`, and `gpui-desktop-backend-contract.md`. `rust/apps/web/src/backend.rs` changed for other fleet54 work, but its command-runtime ownership lines are unchanged: exact occurrences are only the field, constructor, accessor, and `commands/list` read.

## Defects

### GPPR-F54-001 — residual, critical: `commands/execute` remains absent

Oracle anchor: `packages/interaction/commands/src/index.ts:360-430` declares `@Remote execute`; it resolves a known command, appends `command/run`, invokes the exact handler, and appends `command/done`.

Candidate evidence:

- `rust/apps/dsh-gpui/src/remote.rs:350-391` posts slash execution to `commands/execute` and expects a JSON Remote envelope.
- Exact-candidate production grep (`src/fleet53-to-fleet54-diff.txt`) finds `register_unary` only for `commands/list`, never for `commands/execute`.
- `rust/migration/validation/gpui-desktop-backend-contract.md:35` still explicitly states `commands/execute` is consumed but **not composed**; residual gap `GPUI-BC-004`.
- Exact grep finds no production implementation of the interaction `CommandAgent` adapter; only test implementations exist.

Effect: `/goal`, `/plan`, `/permission`, unknown commands, and plain text cannot enter the oracle command lifecycle. No `command/run`, `command/done`, `goal/change`, `plan/mode`, `permission/preset`, sandbox, or approval effect is possible through this shell path. Error surfacing is necessarily degraded to transport 404/plain text rather than oracle domain results because `remote.rs:375-391` requires a JSON envelope.

Reproduction: inspect the exact grep and migration contract. When runtime serialization is repaired, run `logs/desktop_probe.py`; statically determined behavior is HTTP 404 for every `commands/execute` POST.

### GPPR-F54-002 — residual, critical: `commands/list` reads a disconnected permanently empty registry

Oracle anchor: `packages/interaction/commands/src/index.ts:314-319` returns the receiving agent's effective name-sorted descriptors after scoped shadowing. The byte-identical oracle registrations include goal, permission, and plan.

Candidate evidence:

- `rust/apps/web/src/backend.rs:2678` constructs `BrowserBackend.command_runtime` as an independent `Arc::new(CommandRuntime::new())`.
- Exact backend grep has only these `command_runtime` occurrences: field `2282`, constructor `2678`, accessor `2779-2780`, and list read `5433`. There is no registration path.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1225-1228` constructs a separate profile `CommandsPlugin` runtime.
- `factories.rs:1206-1213` provides that profile runtime plus the JS command mirror to the composed profile.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:147-150` commits captured legacy JS registrations into the mirror-owned runtime, not the backend runtime.
- `backend.rs:5426-5434` serves `commands/list` only from `backend.command_runtime()`.

Effect: even though the route exists, the live catalog has no production registrations. The shell cannot enumerate `/goal`, `/plan`, or `/permission`; fixing only the execute transport would not fix the catalog.

Additional mismatch: `backend.rs:5431-5433` treats the wire `agentId` string as a `ScopeKey` and performs no live-Agent lookup. The oracle parameter is the resolved exact live Agent; mirrored scoped registrations use `preset:{routing_key}` (`js_mirror.rs:149`), so this is not a faithful scoped view either.

### GPPR-F54-003 — residual-latent, high: mirrored invocation does not supply the exact live Agent/Session

Fleet45 overlap: `GPPR-002-goal-command-activation-is-not-connected-to-oracle-goal-service-or-round-driver` — **residual-latent**, reclassified from fleet53's `changed/subsumed`.

Oracle anchors:

- `packages/interaction/commands/src/index.ts:333-358,421-428` requires `invocation.agent` to be the exact receiving Agent and passes it to the handler.
- `packages/goal/goal/src/index.ts:472-475` requires object identity in `ctx.agents`; `608-625` appends durable `goal/change` through `agent.session`.
- `packages/plan/plan-mode/src/index.ts:255-292` uses the real agent/session/inbox methods to commit or queue plan state.
- `packages/interaction/permission-presets/src/index.ts:271-281` reads and mutates `agent.session`.

Candidate evidence:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-89` fabricates a JSON-only agent with `id`, `sessionId`, and `session.id`; it has no live object identity, `ctx`, `session.append`, inbox, steering, or other oracle methods.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6462-6470` passes `commandFacts.agent` directly into the legacy handler. It does not call `mirrorAgent`, does not resolve the live registered Agent, and installs no command invocation context.
- `node_worker.rs:2626-2632` shows even the real mirror session's `append` is only available during a mirrored pre-step; `handleInvokeCommand` is not such a context.
- Post-fleet53 native agent-plane sharing does not repair this command-invocation boundary.

Effect: even if GPPR-F54-001/002 were fixed, `/goal` would fail live identity (`GOAL_AGENT_NOT_LIVE`) or lack `session.append`; `/plan` and `/permission` cannot read/mutate the real Session. Oracle state effects and goal round-driver continuity remain impossible through the mirror as written. This is latent today only because the transport/registry failures occur first.

### GPPR-F54-004 — residual, high: `permissionPresets/set` remains unregistered and live-session-less

Fleet45 overlap: `GPPR-001-permissionPresets-set-remains-unregistered-404` — **residual**.

Oracle anchor: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({name:'set'}) setPreset`; `364-369` resolves the exact live Session or raises typed `gateway/bad-request`; `488-521` appends `permission/preset` and knob state.

Candidate evidence:

- `rust/apps/dsh/src/desktop_remote.rs:812-819` registers only `permissionPresets/catalog`.
- `rust/migration/validation/gpui-desktop-backend-contract.md:37` still explicitly states `permissionPresets/set` is consumed but **not composed**; residual gap `GPUI-BC-005`.
- `desktop_remote.rs:693-699` defines `CatalogLiveSessions.get` as always `None`.
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:697-701` implements `set_preset`, but no production live-session bridge exposes it.

Effect: no preset, sandbox-mode, or approval-policy state mutation can be written through this Remote API.

### GPPR-F54-005 — residual-latent, medium: U+FEFF whitespace divergence remains in native parsers

Fleet45 overlap: `GPPR-003-javascript-whitespace-u-feff-semantics-still-diverge-in-goal-and-permission-parsing` — **residual-latent**.

Oracle anchors:

- `packages/goal/command-goal/src/index.ts:37,44` uses JavaScript `trim()` and `/^edit(?=\s)/iu`; JavaScript treats U+FEFF as whitespace.
- `packages/interaction/permission-presets/src/index.ts:271-277` uses JavaScript `rawInput.trim()` to select empty/current/unknown behavior.

Candidate anchors:

- `rust/crates/goal/command-goal/src/units/u035b/mod.rs:278-309` uses `char::is_whitespace`/`trim`.
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:639` uses `raw_input.trim()`.
- `logs/js-whitespace-check.log` records:
  - JavaScript `feffTrimLength=0`, oracle edit regex `true`.
  - rustc `feff_trim_length=1`, `feff_is_whitespace=false`, `edit_feff_matches=false`.

Concrete divergence: oracle `/goal edit\ufeffobjective` is an edit objective; Rust treats it as a create objective containing U+FEFF. Oracle `/permission \ufeff` trims to empty/current preset; Rust looks up literal U+FEFF and reports unknown preset. These native implementations remain latent because the production packages are still intentional legacy-JS admissions (`inventory.rs:351-356,479-484`) and the command plane is broken upstream.

## Fleet53 revalidation classification

| fleet53 item | fleet54 classification | current defect |
|---|---|---|
| `GPPR-F53-001` execute endpoint absent | **still residual** | `GPPR-F54-001` |
| `GPPR-F53-002` disconnected empty list registry | **still residual** | `GPPR-F54-002` |
| `GPPR-F53-003` permission set absent | **still residual** | `GPPR-F54-004` |
| `GPPR-F53-004` U+FEFF parser divergence | **still residual-latent** | `GPPR-F54-005` |
| fleet53 note that fleet45 `GPPR-002` was changed/subsumed | **reclassified residual-latent** | `GPPR-F54-003` |

## Pass/fail matrix

Machine-readable matrix is `result.json:pass_fail_matrix`. Summary:

- PASS: exact-candidate static inspection; oracle byte comparison; binary hash freshness; no lock violation.
- BLOCKED: current runtime probe, because the foreign runtime lock is wedged. No current runtime claim is made.
- FAIL static/propositional: command catalog, command execution, goal/plan/permission state effects, lifecycle events, `permissionPresets/set`, typed error surfacing, U+FEFF parser parity.

## Artifact guide

- `result.json` — machine-readable verdict, defects, matrix, timestamps.
- `runtime-blocked.json` — exact reason no current runtime was launched.
- `src/rust-excerpts.txt` — exact candidate source excerpts with line numbers.
- `src/oracle-excerpts.txt` — oracle source excerpts with line numbers.
- `src/oracle-equality.json` — byte-equality evidence for lane-relevant TS payloads.
- `src/fleet53-to-fleet54-diff.txt` — mechanical exact-candidate grep/diff evidence.
- `src/file-equality.txt` — file-level fleet53/fleet54 equality hashes.
- `logs/binary-verification.log`, `logs/build-manifest.json` — freshness evidence.
- `logs/js-whitespace-check.log` — U+FEFF oracle/rustc probe.
- `logs/desktop_probe.py` and `run-probe-when-lock-free.sh` — prepared but unexecuted current-runtime probe.
- `commands.txt` — exact commands and disclosures.
- No screenshots: this lane concerns Remote composition/state effects, and no GUI pixel fact was needed.
