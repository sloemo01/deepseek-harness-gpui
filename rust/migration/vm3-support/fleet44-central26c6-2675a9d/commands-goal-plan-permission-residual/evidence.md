# Lane `commands-goal-plan-permission-residual` evidence

## Verdict

**FAIL — 3 defects at exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.**

The central26c6 candidate materially improves fleet40 GPP-001: the exact binary now serves `commands/list` and `commands/execute`, and runtime probes show `/goal`, `/plan`, and `/permission` command execution plus durable state effects. It is not fully fixed: `permissionPresets/set` remains HTTP 404. fleet40 GPP-002 is residual and broader in the production path; fleet40 GPP-003 is residual and was reproduced at runtime.

## Freshness, serialization, provenance

- Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; static reads used `git show 2675a9d:<path>` only. The parent checkout was not switched.
- Manifest: `logs/build-manifest.json`; candidate matches exactly.
- Binary build time: `2026-11-29T05:19:43.209565+00:00`.
- SHA256 verification: `logs/binary-verification.log` (`dsh` `a37345d3…ce53`, `dsh-gpui` `da3cb785…88f8`).
- Runtime lock: `/tmp/dsh44-runtime-lock` acquired before the first `dsh`/`dsh-gpui` launch and held through measurement; owner/pid file written.
- GPUI launch: `2026-11-29T05:23:41Z`; screenshots initial/draft/submit attempt at about `05:23:46Z`, `05:26:21Z`, `05:26:22Z`.
- Deterministic API runtime: exact `dsh` binary launched as `desktop-host` at `2026-11-29T05:30:16Z`; ready `05:30:19Z`; probe driver/result in `logs/runtime-driver.log` and `runtime-probe.json`.
- The desktop host was driven through the real private parent/child control socket. The probe parent generated the desktop cookie secret, delivered it as the oracle-shaped `desktop-auth` frame, then used normal authenticated unary `/api` calls. No product source was edited and no commit/push/PR occurred.

## Exact runtime commands

The complete runnable probe is preserved as `logs/desktop_probe.py`. Representative shell commands:

```sh
mkdir /tmp/dsh44-runtime-lock
printf 'lane=commands-goal-plan-permission-residual
pid=...
' > /tmp/dsh44-runtime-lock/owner
DSH_HOME=/tmp/dsh44-gpp-home /Users/devin/dsh-fleet44-runtime/dsh-gpui
python3 /tmp/dsh44_desktop_probe.py
# inside the probe:
/Users/devin/dsh-fleet44-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh44-gpp-home/profiles/desktop
POST /api/session/create          args={"request":{"cwd":"/tmp/dsh44-gpp-runtime-workspace"}}
POST /api/commands/list           args={"agentId":sid}
POST /api/commands/execute        args={"agentId":sid,"line":"/goal runtime probe","submittedAttachments":[]}
POST /api/commands/execute        args={"agentId":sid,"line":"/plan","submittedAttachments":[]}
POST /api/commands/execute        args={"agentId":sid,"line":"/permission read-only","submittedAttachments":[]}
POST /api/permissionPresets/set   args={"request":{"sessionId":sid,"preset":"read-only"}}
POST /api/session/events          args={"request":{"address":{"sessionId":sid},"maxMessages":300}}
```

## Runtime pass evidence

`runtime-probe.json` records:

- `commands/list` OK with exactly `compact`, `export`, `feedback`, `goal`, `permission`, `plan`.
- `/goal runtime probe` success text includes `Activation: armed`; `/goal pause`, `/goal resume`, `/goal clear` all return oracle-shaped success text.
- `/plan` and `/plan off` return success text.
- `/permission` returns current `workspace-write`; `/permission read-only` returns `preset read-only`.
- Unknown preset produces `kind:error` in the command result rather than a transport failure.
- Unknown slash command returns an absent value, matching the oracle `undefined` contract for client-side unknown-command handling.
- Durable order is correct in the tested paths:
  - `command/run` seq 0 → `goal/change` seq 1 → `command/done` seq 2.
  - `command/run` seq 16 → `plan/mode` seq 17 → `user/message`-write event seq 18 → `command/done` seq 19.
  - `command/run` seq 26 → `permission/preset` seq 27 → `sandbox/mode` seq 28 → `command/done` seq 29.
  - Error-only permission probes seq 30-33 write no permission/sandbox/approval state events.

The raw event wire uses field `type` for the event kind; the abbreviated matrix in `result.json` refers to those types.

## Defects

### GPPR-001 — `permissionPresets/set` remains unregistered/404 (high; residual subset of fleet40 GPP-001)

Runtime evidence: `runtime-probe.json` key `permission_presets_set` is exactly:

```json
{"status":404,"body":"not found"}
```

The oracle exposes `@Remote({ name: 'set' }) setPreset` at `packages/interaction/permission-presets/src/index.ts:325-327`, resolving the live session and writing state at `:343-350`. The Rust service has a corresponding `set_preset` implementation at `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:693-718`, but desktop composition registers only `permissionPresets/catalog` specially and then registers only endpoints implemented by the dispatcher inventory (`rust/apps/dsh/src/desktop_remote.rs:699-724`). No production `permissionPresets/set` implementation is in that inventory. Therefore the direct Remote state effect is absent even though `/permission` command execution works.

### GPPR-002 — `/goal` activation is disconnected from the oracle goal service/round driver (critical; residual and broadened fleet40 GPP-002)

Oracle `/goal` explicitly delegates every mutation to `ctx.goals` (`packages/goal/command-goal/src/index.ts:136-174`). The oracle goal service owns process-local activation with `pendingActivation` (`packages/goal/goal/src/index.ts:180-186`), observes `session/event` and disarms every externally observed `goal/change` except the matching local commit (`:256-270`), and commits through the append boundary at `:608-618`.

The candidate production command path instead:

- stores activation in `NativeCommandHandlerContext.goal_activation`, a private `HashMap` (`rust/apps/web/src/command_handlers.rs:83-89`);
- reads/writes that map directly in `BackendGoalDomain` (`:281-305`);
- appends `goal/change` directly and then sets only this private map (`:421-425`);
- creates/resumes with `CmdActivation::Armed` (`:489-499`, `:556-562`);
- invokes the command parser through this substitute domain (`:677-687`).

Meanwhile the composition still admits `@deepseek-ai/dsh-goal` and `@deepseek-ai/dsh-goal-round-driver` as legacy modules (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:242-249`; runtime log confirms both modules). The round driver can drive only `active + armed` (`rust/crates/goal/goal-round-driver/src/units/u029b/driver.rs:250-252`) and calls its goals service to disarm (`:391-396`). There is no production path copying the command HashMap bit into that service, nor a `session/event` observer disarming the HashMap for external changes. Runtime output reporting `Activation: armed` is therefore only self-report from the slash-command facade, not oracle continuation authority.

### GPPR-003 — JavaScript U+FEFF whitespace semantics remain divergent (medium; residual fleet40 GPP-003)

Oracle parse uses JavaScript `trim` and `/^edit(?=\s)/iu` (`packages/goal/command-goal/src/index.ts:35-45`); `/permission` uses JavaScript `rawInput.trim()` (`packages/interaction/permission-presets/src/index.ts:271-280`). Node oracle probe in `logs/js-whitespace-check.log`:

```json
{"js_feff_trim_length":0,"oracle_edit_regex":true,"permission_trim":""}
```

Candidate Rust uses Unicode `str::trim`/`char::is_whitespace` at `rust/crates/goal/command-goal/src/units/u035b/mod.rs:263-315` and `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:633-655`; these do not include U+FEFF. Runtime confirms the divergence:

- `/permission ﻿` → `unknown preset "﻿"` instead of current-status empty input.
- `/goal edit﻿objective` after an active goal → create-objective error `A goal is already active...` instead of an edit.

## Fleet40 classification

| fleet40 defect | candidate classification |
|---|---|
| GPP-001 production endpoints/handlers unwired | **Partly fixed/changed.** `commands/list` and `commands/execute` now work. `permissionPresets/set` remains residual as GPPR-001. |
| GPP-002 goal activation commit boundary | **Residual and broadened** as GPPR-002. The old service deficiency remains conceptually, and the production handler now bypasses the service boundary entirely. |
| GPP-003 JS whitespace semantics | **Residual**, now runtime-confirmed as GPPR-003. |

## Artifact index

- `result.json` — machine-readable verdict/matrix/defects.
- `runtime-probe.json` — complete authenticated unary runtime probe and durable events.
- `src/rust-excerpts.txt`, `src/oracle-excerpts.txt` — line-numbered exact-source excerpts.
- `logs/desktop_probe.py` — exact probe harness.
- `logs/runtime-driver.log`, `logs/desktop-host.stderr.log` — launch and composition evidence.
- `logs/build-manifest.json`, `logs/binary-verification.log` — freshness evidence.
- `logs/js-whitespace-check.log` — oracle JS whitespace probe.
- `screen-initial.png`, `screen-goal-draft.png`, `screen-goal-submitted.png`, `screen-goal-clicksend.png` — exact GPUI shell smoke screenshots; deterministic state evidence is API-level because coordinate-driven terminal/sidebar state made manual submission unreliable.
