# commands-goal-plan-permission-residual — fleet53 central6839 validation

Verdict: **fail**. Exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f` still cannot execute or even enumerate goal/plan/permission slash commands in the GPUI desktop backend, `permissionPresets/set` remains absent, and the native Rust goal/permission parsers still mechanically diverge from the TypeScript oracle for U+FEFF. Four defects are counted in `result.json`.

This lane is evidence-only. No product source was edited, committed, pushed, or PR'd. Static Rust evidence was read with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path`; the parent checkout was not switched.

## Binary and runtime facts

- Fleet53 manifest: `logs/build-manifest.json`.
- `binary_built_at`: `2026-11-29T10:56:56.692688+00:00`.
- Verified at `2026-11-29T10:59:28Z` before launch (`logs/binary-verification.log`):
  - `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
  - `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
  - both exactly match the fleet53 manifest.
- Runtime method: deterministic authenticated desktop-host unary API probe, not a visual GUI screenshot. The probe used the private fd-3 `desktop-auth` control frame, then authenticated unary POSTs. `logs/desktop_probe.py` contains the exact driver; full payloads/responses are in `runtime-probe.json`.
- Host launch: `2026-11-29T10:59:50Z`; ready `2026-11-29T11:00:08Z`; probe end `2026-11-29T11:00:09Z`; host pid `98392`; session `session-8de471a1-715a-4516-9330-86f25bc9720f`.
- Lock facts and disclosures are in `logs/runtime-lock.log` and `commands.txt`.

### Runtime-root caveat

The first live probe inherited `/Users/devin/dsh41-integrated-build` as the runtime repository instead of `/Users/devin/dsh-central-baea`. That is disclosed as a harness mismatch. I did not hide or overwrite the original evidence; it is preserved as `runtime-probe-dsh41-runtime-dir.json` and `logs/desktop-host-dsh41-runtime-dir.stderr.log`.

Mitigating mechanical check (`logs/runtime-root-equivalence.log`): all lane-relevant runtime inputs are byte-identical between the two roots: `packages/goal`, `packages/interaction/commands`, `packages/interaction/permission-presets`, `packages/plan`, `packages/bundle`, `packages/boot`, `apps/cli`, `apps/web`, and `vendor/cordis`. More importantly, the decisive omissions are inside the exact-candidate Rust binary: independent `CommandRuntime` construction and missing route registration. A corrected central-root probe script was prepared, but `/tmp/dsh53-runtime-lock` remained continuously owned by live foreign lanes; the waiter was stopped without launching or stealing the lock.

## Runtime reproduction

Representative request shape used by `logs/desktop_probe.py`:

```json
{
  "type": "client-request",
  "rpcId": "probe-goal-create",
  "method": "commands/execute",
  "payload": {
    "args": {
      "agentId": "session-8de471a1-715a-4516-9330-86f25bc9720f",
      "line": "/goal investigate validation",
      "submittedAttachments": []
    }
  }
}
```

Posted to `/api/commands/execute` with the temporary desktop-auth cookie. Observed response: HTTP `404`, body `not found`. The same status was observed for:

- `/goal investigate validation`, `/goal`, `/goal pause`, `/goal resume`, malformed/unknown edit forms, `/goal clear`
- `/plan on`, `/plan off`
- `/permission`, `/permission read-only`, `/permission \ufeff`, `/permission unknown`
- `/notacommand` and plain text

`POST /api/commands/list` returned HTTP `200` but value `[]`.

`POST /api/permissionPresets/set` with the live session id and preset `read-only` returned HTTP `404`, body `not found`.

`POST /api/session/events` after all probes returned HTTP `200` with `records: []`. Therefore no `command/run`, `command/done`, `goal/change`, plan-mode, permission-preset, sandbox-mode, or approval state effect was observed. See `runtime-analysis.json`.

## Defects

### GPPR-F53-001 — new, critical: `commands/execute` endpoint absent

Oracle anchor: `packages/interaction/commands/src/index.ts:360-430` declares `@Remote execute`, resolves the parsed command, appends `command/run`, invokes the handler, and appends `command/done`.

Candidate evidence:

- `rust/apps/dsh-gpui/src/remote.rs:350-391` posts to `commands/execute`; the shell expects the endpoint.
- Exact-candidate grep finds no production `register_unary(..., "commands", "execute", ...)`.
- `rust/migration/validation/gpui-desktop-backend-contract.md:35` explicitly states `commands/execute` is consumed but **not composed**; residual gap `GPUI-BC-004`.
- Runtime: every `commands/execute` probe was HTTP 404.

Effect: all goal/plan/permission execution and state effects are unreachable. Error surfacing is also degraded: the 404 is plain text, while `remote.rs:375-391` expects a JSON Remote envelope and otherwise falls into `gateway/internal`/transport failure rather than an oracle command/domain result.

### GPPR-F53-002 — new, critical: `commands/list` uses a disconnected empty registry

Oracle anchor: `packages/interaction/commands/src/index.ts:314-319` returns the receiving agent's effective registered commands. Fleet45 runtime observed `compact`, `export`, `feedback`, `goal`, `permission`, `plan`.

Candidate evidence:

- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1225-1228` creates the profile `CommandsPlugin` with one `CommandRuntime::new()`.
- `factories.rs:1206-1213` provides that runtime plus `JS_COMMAND_MIRROR_SERVICE_KEY` to the composed profile.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:1-14,136-150` shows captured legacy JS command registrations commit into the mirror-owned runtime.
- `rust/apps/web/src/backend.rs:2672` independently constructs another `CommandRuntime::new()` inside `BrowserBackend`.
- `backend.rs:5413-5415` serves `commands/list` only from `backend.command_runtime()`.
- No production registration into that backend runtime was found.

Runtime confirms the static split: HTTP 200 with `[]` for a live session. Thus even adding only the missing execute transport would not restore oracle behavior; the backend is not reading the booted profile registry that receives mirrored `/goal`, `/plan`, and `/permission` registrations.

### GPPR-F53-003 — residual, high: `permissionPresets/set` remains unregistered

Fleet45 overlap: `GPPR-001-permissionPresets-set-remains-unregistered-404` — **residual**.

Oracle anchor: `packages/interaction/permission-presets/src/index.ts:325-355` exposes `@Remote({ name: 'set' }) setPreset`; `364-369` resolves the live session or raises typed `gateway/bad-request`.

Candidate evidence:

- `rust/apps/dsh/src/desktop_remote.rs:812-816` registers only `permissionPresets/catalog`.
- `rust/migration/validation/gpui-desktop-backend-contract.md:37` explicitly says `permissionPresets/set` is consumed but **not composed**; residual gap `GPUI-BC-005`.
- `desktop_remote.rs:693-699` defines `CatalogLiveSessions.get` as always `None`.
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:697-701` does implement `set_preset`, but it is not exposed and this composition cannot resolve a live session.

Runtime: HTTP 404 `not found` for `permissionPresets/set`; no preset/sandbox/approval state effect.

### GPPR-F53-004 — residual-latent, medium: U+FEFF whitespace divergence remains in native Rust parsers

Fleet45 overlap: `GPPR-003-javascript-whitespace-u-feff-semantics-still-diverge-in-goal-and-permission-parsing` — **residual in the native implementations, latent on the current production path**.

Oracle anchors:

- `packages/goal/command-goal/src/index.ts:37,44`: JavaScript `trim()` and `/^edit(?=\s)/iu`; JavaScript treats U+FEFF as whitespace.
- `packages/interaction/permission-presets/src/index.ts:271-277`: JavaScript `rawInput.trim()` controls empty/current/unknown preset behavior.

Candidate anchors:

- `rust/crates/goal/command-goal/src/units/u035b/mod.rs:278-309`: Rust `char::is_whitespace`/`trim` parsing.
- `rust/crates/interaction/permission-presets/src/units/u006b/service.rs:639`: Rust `raw_input.trim()`.
- `logs/js-whitespace-check.log`: JavaScript `"\ufeff".trim().length === 0` and the oracle edit regex matches `edit\ufeffobjective`; Rust Unicode `White_Space` does not include U+FEFF.

The command-goal and permission-presets packages are still intentional legacy-JS admissions in the exact candidate (`inventory.rs:351-356,479-484`), so this is not independently reachable in today's desktop runtime; it is a latent parity defect in the native replacement implementations. It remains counted because the exact candidate code still mechanically diverges from the oracle and fleet45's underlying parser defect was not fixed.

## Fleet45 overlap classification

| Fleet45 defect | fleet53 classification | Notes |
|---|---|---|
| `GPPR-001-permissionPresets-set-remains-unregistered-404` | **residual** | Counted as GPPR-F53-003. |
| `GPPR-002-goal-command-activation-is-not-connected-to-oracle-goal-service-or-round-driver` | **changed/subsumed** | The private Rust `command_handlers.rs` bypass was deleted. Current architecture intentionally admits oracle JS goal plugins and mirrors command registrations, but the desktop backend reads the wrong registry and lacks execute. User-visible goal execution remains impossible due to GPPR-F53-001/002; not double-counted. Positive oracle activation parity remains unproven. |
| `GPPR-003-javascript-whitespace-u-feff-semantics-still-diverge-in-goal-and-permission-parsing` | **residual-latent** | Counted as GPPR-F53-004 because exact native parser code still diverges, although current production command handlers are legacy JS and command execution is blocked upstream. |

## Pass/fail matrix

The machine-readable matrix is in `result.json`. Summary:

- PASS: exact-candidate static inspection; binary hash freshness; runtime lock held during measurement (with disclosures).
- FAIL: command catalog nonempty; execute endpoint exists; goal/plan/permission slash execution; lifecycle events; durable state effects; `permissionPresets/set`; U+FEFF parser parity.
- NOT REACHED because of upstream transport failure: oracle typed command error behavior and goal activation behavior.

## Artifact guide

- `result.json` — machine-readable verdict, defects, matrix, timestamps.
- `runtime-probe.json` / `runtime-analysis.json` — full runtime request/response evidence and condensed analysis.
- `runtime-probe-dsh41-runtime-dir.json` — preserved copy explicitly labeling the original runtime-root mismatch.
- `src/rust-excerpts.txt`, `src/oracle-excerpts.txt` — exact source excerpts with line numbers.
- `src/fleet45-to-fleet53-diff.txt` — mechanical diff summary against fleet45 candidate.
- `logs/binary-verification.log`, `logs/build-manifest.json` — binary freshness evidence.
- `logs/runtime-lock.log`, `commands.txt` — serialization, exact commands, mistakes/disclosures.
- `logs/runtime-root-equivalence.log` — byte-equality check for lane-relevant runtime inputs.
- `logs/js-whitespace-check.log` — JavaScript whitespace oracle check.
- No screenshots: this lane used deterministic authenticated API probing; no visual pixel fact was needed.
