# Lane `commands-goal-plan-permission-residual` evidence

## Verdict

**FAIL — 5 static-confirmed defects at exact candidate `2af33fae601a4cfcadca2582fa313f4737286564`. Runtime probing is blocked because `/Users/devin/dsh-fleet50-runtime/build-manifest.json` does not exist.**

No old fleet binary was used. No `dsh`/GUI process was launched, so the runtime lock was not acquired and no screenshot is claimed. The static evidence is nevertheless decisive for the route/composition defects: the candidate itself documents two of them as uncomposed, the consumed endpoints have no production registration, and the backend-owned command registry is structurally empty.

## Freshness and serialization

- Exact static source: `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` only; parent checkout was not switched.
- Candidate commit date/subject: `2026-11-29T00:37:51-08:00`, `Keep browser resize observers safe across session navigation`.
- Manifest probes: absent at `2026-11-29T08:40:49Z`, `08:43:52Z`, `08:47:55Z`, and `08:50:56Z`.
- Binary build time: none (no manifest). Launch/screenshot times: none.
- Runtime lock: not acquired because no runtime process was launched.
- No source edits, commits, pushes, PRs, dependency installs, cargo builds, or extra worktrees. One tiny temporary rustc whitespace probe was compiled outside the product tree and removed.

## Mechanical source facts

- `rust/apps/web/src/command_handlers.rs`, the 828-line fleet45 substitute command plane, is deleted between fleet45 and this candidate (`logs/fleet45-to-candidate-diffstat.txt`).
- `rust/apps/dsh-gpui/src/remote.rs:350` still sends `Session.command()` to `commands/execute`.
- `rust/apps/web/src/backend.rs:5063` registers `commands/list`; `logs/static-absence.json` records that neither `backend.rs` nor `desktop_remote.rs` contains a `commands/execute` implementation literal.
- The candidate’s own contract document still says `commands/execute` is consumed but **not composed** (`rust/migration/validation/gpui-desktop-backend-contract.md:35`, table `:65`).
- `backend.rs:2544` creates `Arc<CommandRuntime::new()`; `CommandRuntime::new` initializes empty global/scoped maps (`runtime.rs:559-576`). Backend references are only field/constructor/accessor/list, so no production registration path connects `/goal`, `/plan`, or `/permission`.
- `desktop_remote.rs:687-694` has `CatalogLiveSessions.get() -> None`; `:793-807` registers only `permissionPresets/catalog` specially; `:815-824` otherwise uses dispatcher inventory. The inventory has no `permissionPresets/set` implementation.
- The same contract document says `permissionPresets/set` is consumed but **not composed** (`:39`, `:65`).
- The GPUI shell reads/writes goal state through `goals/get/edit/pause/resume/clear` (`main.rs:2591`, `:2675`, `:2682`, `:2686`, `:2690`), but no backend/desktop production registration exists.
- Native connection/gateway code does not rescue those through a legacy `/api` interceptor: `host_factories.rs:115-125` only provides a `TypertGateway` object; `connection/src/host.rs:329-349` installs only webserver admission, not the oracle `/api` RPC channel/interceptor.

## Oracle comparison anchors

- Oracle `commands.execute` is a real `@Remote` and owns `command/run`, `command/done`, attachment admission, cancellation, thrown-handler error settlement, and unknown-command `undefined` behavior: `packages/interaction/commands/src/index.ts:360-430`.
- Oracle `/goal` registers into `ctx.commands` and delegates all mutation to `ctx.goals`: `packages/goal/command-goal/src/index.ts:126-200`.
- Oracle goal service owns process-local activation across the append boundary: `packages/goal/goal/src/index.ts:180-270`, commit `:608-626`.
- Oracle `/permission` registration and parsing: `packages/interaction/permission-presets/src/index.ts:259-283`; direct `@Remote({ name: 'set' })`: `:325-328`, live-session mutation `:343-355`.
- Oracle `/plan` registration and state commit: `packages/plan/plan-mode/src/index.ts:248-295`, `:453-488`.

## Defects

### GPPR50-001 — critical, new regression: `commands/execute` is consumed but not composed

The shell calls `commands/execute` (`gpui remote :350`), but the candidate registers no production implementation. The candidate contract document explicitly labels this GPUI-BC-004/not composed. Since the fleet45 `command_handlers.rs` implementation is deleted, the fleet45 passing execution path regressed. Consequence: `/goal`, `/plan`, and `/permission` cannot produce durable state effects or oracle command error results through `Session.command()`.

### GPPR50-002 — critical, new regression: command catalog runtime is isolated and empty

`commands/list` is routed, but it reads a `CommandRuntime` constructed empty inside `BrowserBackend`; no production registration path connects the command plugins. GPUI command execution is additionally catalog-gated (`main.rs:5010-5054`): if the catalog is empty, a typed slash line falls through to prompt submission instead of command execution. Even adding the missing execute route would not make the catalog oracle-correct without wiring the same registry.

### GPPR50-003 — high, residual: `permissionPresets/set` remains absent

The Rust service method exists (`service.rs:697-718`), but composition still has only `CatalogLiveSessions` returning `None` and registers only `permissionPresets/catalog`. The candidate document carries GPUI-BC-005/not composed. Oracle requires a live-session mutation with durable preset/sandbox/approval effects.

### GPPR50-004 — high, new: GPUI goal strip endpoints are unserved

The shell uses direct `goals/get/edit/pause/resume/clear` remotes for the goal strip. No production desktop/backend route exists for them, and native connection/gateway composition does not expose legacy Typert services over direct unary HTTP. Goal strip state effects/error surfacing therefore cannot be oracle-correct even independently of slash-command execution.

### GPPR50-005 — medium, residual but currently latent: U+FEFF parsing mismatch

Mechanical probe:

```json
{"rust_feff_trim_len":1,"rust_feff_is_whitespace":false,"rust_edit_feff_matches":false}
{"js_feff_trim_length":0,"oracle_edit_regex":true}
```

Rust `/goal` uses Unicode `trim`/`char::is_whitespace`; `/permission` uses Unicode `trim`. JavaScript treats U+FEFF as whitespace. Therefore `/permission <U+FEFF>` and `/goal edit<U+FEFF>objective` diverge if the command plane is connected. It is latent behind GPPR50-001 at this candidate.

## Fleet45 overlap classification

| fleet45 result | exact-2af classification |
|---|---|
| `commands/list`/`commands/execute` passing | **regressed/new** as GPPR50-001/GPPR50-002 |
| GPPR-001 `permissionPresets/set` 404 | **residual** as GPPR50-003 |
| GPPR-002 private goal-activation HashMap bypass | **changed/superseded, not proven fixed**: the private implementation file is deleted, but no replacement production command path exists |
| GPPR-003 U+FEFF whitespace mismatch | **residual latent** as GPPR50-005 |

## Pass/fail matrix

| surface | result | evidence |
|---|---|---|
| `commands/execute` route | fail | GPPR50-001 |
| `commands/list` catalog contents | fail | GPPR50-002 |
| `/goal` durable effects | blocked by composition failure | GPPR50-001/GPPR50-004 |
| `/plan` durable effects | blocked by composition failure | GPPR50-001 + `plan-mode` README `:35` registration glue gap |
| `/permission` durable effects | blocked by composition failure | GPPR50-001 |
| `permissionPresets/set` direct remote | fail | GPPR50-003 |
| goal strip direct remotes | fail | GPPR50-004 |
| command error surfacing | not runtime-probed | runtime blocked |
| U+FEFF parity | fail | GPPR50-005 |

## Artifact index

- `result.json` — machine-readable verdict/defects/matrix.
- `commands.txt` — exact command narrative and runtime-lock statement.
- `logs/static-absence.json` — mechanical literal-absence and source-index evidence.
- `logs/fleet45-to-candidate-diffstat.txt` — relevant mechanical diff stat.
- `logs/rust-whitespace.json`, `logs/js-whitespace.json` — whitespace oracle divergence.
- `src/*.excerpt.txt` — line-numbered exact-candidate and oracle excerpts.
