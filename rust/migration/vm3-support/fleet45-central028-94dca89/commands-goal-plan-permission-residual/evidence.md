# Lane `commands-goal-plan-permission-residual` evidence

## Verdict

**FAIL — 3 residual defects at exact candidate `94dca89161d346718661593dcac0d0b06be36273`.**

The fleet45/central028 candidate keeps the fleet44 improvement to `commands/list` and `commands/execute`: both are registered and executable, and `/goal`, `/plan`, and `/permission` produce durable state effects in the tested no-open-turn paths. The three fleet44 lane defects remain residual:

1. `permissionPresets/set` is still HTTP 404.
2. `/goal` activation still bypasses the oracle goal service/round driver through a private command-handler `HashMap`.
3. JavaScript U+FEFF whitespace semantics still diverge in `/goal` and `/permission` parsing.

No new defect was confirmed in this lane.

## Freshness, serialization, provenance

- Candidate commit: `94dca89161d346718661593dcac0d0b06be36273`; static reads used `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` only. The parent checkout was not switched.
- Manifest copied to `logs/build-manifest.json`; manifest candidate matches exactly.
- Binary build time: `2026-11-29T06:01:22.763363+00:00`.
- SHA256 verification at `2026-11-29T06:02:40Z` in `logs/binary-verification.log`:
  - `dsh`: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`
  - `dsh-gpui`: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`
- Runtime lock: `mkdir /tmp/dsh45-runtime-lock` acquired at `2026-11-29T06:02:06Z` before the first `dsh` launch; owner/pid file written. The measurement ended at `2026-11-29T06:04:26Z`. Another fleet lane acquired the lock immediately afterward, so this lane did not remove a live foreign lock.
- First direct host launch at `2026-11-29T06:02:46Z` was a harness setup failure only: the temporary desktop profile had not yet been initialized. The probe then initialized only temp files by mirroring `rust/crates/host/src/desktop_runtime.rs:130-150` and reran. No product defect is counted for that setup iteration.
- Successful exact-binary host launch: `2026-11-29T06:04:02Z`; ready `2026-11-29T06:04:24Z`; probe end `2026-11-29T06:04:26Z`.
- Session: `session-686d8afd-7dbf-443d-81bb-0203674c8844`; host pid `33147`; ready URL `http://127.0.0.1:58370`.
- No GUI screenshot time is claimed: validation used the deterministic authenticated desktop-host Remote API rather than coordinate-driven GUI interaction.
- Lane temp state `/tmp/dsh45-gpp-home`, `/tmp/dsh45-gpp-runtime-workspace`, and `/tmp/dsh45-desktop-host.stderr` was removed after the host exited. No product source was edited and no commit/push/PR occurred.

## Exact runtime commands

The runnable probe is preserved as `logs/desktop_probe.py`; exact shell-level commands are in `commands.txt`. Representative operations:

```sh
mkdir /tmp/dsh45-runtime-lock
printf 'lane=commands-goal-plan-permission-residual\npid=...\n' > /tmp/dsh45-runtime-lock/owner
python3 logs/desktop_probe.py
# inside the probe:
/Users/devin/dsh-fleet45-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh45-gpp-home/profiles/desktop
POST /api/session/create          args={"request":{"cwd":"/tmp/dsh45-gpp-runtime-workspace"}}
POST /api/commands/list           args={"agentId":sid}
POST /api/commands/execute        args={"agentId":sid,"line":"/goal runtime probe","submittedAttachments":[]}
POST /api/commands/execute        args={"agentId":sid,"line":"/plan","submittedAttachments":[]}
POST /api/commands/execute        args={"agentId":sid,"line":"/permission read-only","submittedAttachments":[]}
POST /api/permissionPresets/set   args={"request":{"sessionId":sid,"preset":"read-only"}}
POST /api/session/events          args={"request":{"address":{"sessionId":sid},"maxMessages":300}}
```

The probe parent generated the desktop cookie secret, delivered it as the oracle-shaped `desktop-auth` frame over the private parent/child control socket, then used authenticated unary `/api` calls.

## Runtime pass evidence

`runtime-probe.json` and normalized `runtime-analysis.json` record:

- `commands/list` HTTP 200 with exactly `compact`, `export`, `feedback`, `goal`, `permission`, `plan`.
- `/goal runtime probe` success text includes `Activation: armed`; `/goal pause`, `/goal resume`, and `/goal clear` return oracle-shaped success text.
- `/plan` and `/plan off` return success text.
- `/permission` returns current `workspace-write`; `/permission read-only` returns `preset read-only`.
- Unknown preset produces `kind:error` in the command result rather than a transport failure.
- Unknown slash command returns an absent value, matching the oracle `undefined` contract for client-side unknown-command handling.
- Durable order in the tested paths:
  - `command/run` seq 0 → `goal/change` seq 1 → `command/done` seq 2.
  - `command/run` seq 16 → `plan/mode {active:true}` seq 17 → `agent/inbox/spliced` plan-mode user notice seq 18 → `command/done` seq 19.
  - `command/run` seq 20 → `plan/mode {active:false}` seq 21 → `agent/inbox/spliced` default-mode user notice seq 22 → `command/done` seq 23.
  - `command/run` seq 26 → `permission/preset` seq 27 → `sandbox/mode` seq 28 → `command/done` seq 29.
  - Error-only permission probes seq 30-33 write no permission/sandbox/approval state events.

## Defects

### GPPR-001 — `permissionPresets/set` remains unregistered/404 (high; residual)

Runtime evidence: `runtime-probe.json` key `permission_presets_set` is exactly:

```json
{"status":404,"body":"not found"}
```

The oracle exposes `@Remote({ name: 'set' }) setPreset` at `packages/interaction/permission-presets/src/index.ts:325-327`, resolving the live session and writing state at `:343-355`. The Rust service has a corresponding `set_preset` implementation at `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:693-718`, but desktop composition registers only `permissionPresets/catalog` specially (`rust/apps/dsh/src/desktop_remote.rs:699-707`) and then registers only endpoints implemented by the dispatcher inventory (`:709-724`). No production `permissionPresets/set` implementation is in that inventory, and the separately constructed service uses `CatalogLiveSessions`, whose `get` always returns `None` (`:606-611`, `:637-664`). Therefore the direct Remote state effect is absent even though `/permission` command execution works.

### GPPR-002 — `/goal` activation is disconnected from the oracle goal service/round driver (critical; residual)

Oracle `/goal` delegates mutation to `ctx.goals` (`packages/goal/command-goal/src/index.ts:136-174`). The oracle goal service owns process-local activation with `pendingActivation` (`packages/goal/goal/src/index.ts:180-186`), observes `session/event` and disarms externally observed `goal/change` except the matching local commit (`:256-270`), and commits through the append boundary at `:608-618`.

The exact candidate production command path instead:

- stores activation in `NativeCommandHandlerContext.goal_activation`, a private `HashMap` (`rust/apps/web/src/command_handlers.rs:83-89`);
- reads/writes that map directly in `BackendGoalDomain` (`:281-305`);
- appends `goal/change` directly and then sets only this private map (`:421-425`);
- creates/resumes with `CmdActivation::Armed` (`:489-499`, `:556-562`);
- invokes the command parser through this substitute domain (`:677-687`).

Meanwhile composition still admits `@deepseek-ai/dsh-goal` and `@deepseek-ai/dsh-goal-round-driver` as legacy modules (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:242-249`; `logs/desktop-host.stderr.log` confirms both). The round driver disarms through its goals service (`rust/crates/goal/goal-round-driver/src/units/u029b/driver.rs:391-396`). There is no production path copying the command HashMap bit into that service, nor the oracle `session/event` pending-commit boundary. Runtime output reporting `Activation: armed` is therefore only self-report from the slash-command facade, not oracle continuation authority.

Mechanical staleness check: `src/fleet44-to-fleet45-diff.txt` shows zero changes in the relevant command-handler, desktop-remote, goal-command, permission-service, goal-round-driver, and inventory files between fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and exact fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273`.

### GPPR-003 — JavaScript U+FEFF whitespace semantics remain divergent (medium; residual, runtime-confirmed)

Oracle parse uses JavaScript `trim` and `/^edit(?=\s)/iu` (`packages/goal/command-goal/src/index.ts:35-45`); `/permission` uses JavaScript `rawInput.trim()` (`packages/interaction/permission-presets/src/index.ts:271-280`). `logs/js-whitespace-check.log`:

```json
{"js_feff_trim_length":0,"oracle_edit_regex":true,"permission_trim":"","rust_unicode_white_space_includes_feff":false}
```

Candidate Rust uses Unicode `str::trim`/`char::is_whitespace` at `rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-315` and `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655`; these do not include U+FEFF. Runtime confirms:

- `/permission ﻿` → `unknown preset "﻿"` instead of current-status empty input.
- `/goal edit﻿objective` after an active goal → create-objective error `A goal is already active...` instead of an edit.

## Fleet44 classification

| fleet44 item | fleet45 classification |
|---|---|
| `commands/list` / `commands/execute` integration fixed in fleet44 | **still fixed/passing** |
| GPPR-001 `permissionPresets/set` 404 | **residual** |
| GPPR-002 goal activation service bypass | **residual** |
| GPPR-003 JS U+FEFF whitespace semantics | **residual** |

## Artifact index

- `result.json` — machine-readable verdict/matrix/defects.
- `runtime-probe.json` — complete authenticated unary runtime probe and durable events.
- `runtime-analysis.json` — normalized command/event summary.
- `src/rust-excerpts.txt` — line-numbered exact-candidate excerpts from `git show`.
- `src/oracle-excerpts.txt` — line-numbered TypeScript oracle excerpts.
- `src/fleet44-to-fleet45-diff.txt` — mechanical relevant-file staleness check.
- `logs/desktop_probe.py` — exact probe harness.
- `logs/runtime-driver.log`, `logs/runtime-driver.stderr.log`, `logs/desktop-host.stderr.log` — launch/probe/composition evidence.
- `logs/build-manifest.json`, `logs/binary-verification.log` — freshness evidence.
- `logs/js-whitespace-check.log` — oracle JavaScript whitespace probe.
- `commands.txt` — exact command narrative.
