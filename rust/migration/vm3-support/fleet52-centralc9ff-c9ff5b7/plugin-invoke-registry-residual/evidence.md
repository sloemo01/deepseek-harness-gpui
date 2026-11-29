# plugin-invoke-registry-residual evidence

Candidate under validation: `c9ff5b7565c004d124b2c523119c712b01256938` (`gpui-rust-rewrite` direct central snapshot). Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Rust evidence was read with `git show` / `git grep` at the exact candidate. The parent checkout was not switched; no product source was edited, built, committed, pushed, or deleted.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` names candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`. Both binaries match the manifest SHA-256 and size (`logs/binary-verification.json`):

- `dsh`: `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`
- `dsh-gpui`: `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`

Verification/extraction time: `2026-11-29T10:08:07Z` through `2026-11-29T10:09:59Z`.

No `dsh`/`dsh-gpui` process was launched. Four atomic `mkdir /tmp/dsh52-runtime-lock` attempts found the lock owned by other fleet52 lanes (`logs/runtime-lock-contention.json`): approximately `10:00Z` `slash-catalog-residual` pid 16669, `10:04Z` `sync-session-multiclient-residual` pid 20994, `10:08:30Z` `memory-base-light` pid 61369, and `10:10:56Z` `double-escape-cancel-residual` pid 33269. Therefore launch and screenshot times are empty and this lane makes no runtime pass claim. The defects below are decisive negative-composition or exact live-wiring defects that do not require model traffic.

## Mechanical matrix

Machine-readable matrix: `pass-fail-matrix.json`. Mechanical facts: `static-analysis.json`; exact grep evidence: `mechanical-grep.txt`.

| Surface | Result | Classification |
|---|---:|---|
| `commands/list` route registration | pass | route still composed |
| `commands/list` first-party catalog content | **fail** | new regression PIR-D6 |
| `commands/execute` route registration | **fail** | new regression PIR-D6 |
| JS `ctx.commands.register` capture/mirror implementation | partial pass | narrow seam fixed; end-to-end still broken |
| installed-plugin command visibility/invocation in GPUI | **fail** | changed residual PIR-D1 |
| installed/legacy plugin `ctx.tools.register` model visibility | **fail** | residual PIR-D2 |
| `plugin_manager` in active GPUI model registry | **fail** | residual PIR-D3 |
| `plugin_manager` authorization adapter | **fail** | residual PIR-D4 |
| `pluginManager/*` UI Remote namespace | pass | all 15 methods exact-order equal |
| command running/ok/error model state | partial pass | state shape exists |
| command multiline disclosure/chat-visible behavior | **fail** | residual PIR-D5 |

## Counted defects

### PIR-D1 — changed residual: plugin command mirroring exists but cannot reach production GPUI (blocker)

Fleet45's narrow claim “there is no JS command capture/mirror implementation” is now fixed in isolation. Exact candidate evidence:

- the embedded JS worker validates and captures `ctx.commands.register` (`excerpts/rust_node_worker_command_capture.txt`, especially `node_worker.rs:2915-2974`);
- activation mirrors `command_captures` when `cordis.jsCommandMirror` exists (`excerpts/rust_js_bridge_activation_mirror.txt`, `js_bridge/mod.rs:1472-1515`);
- `CommandRuntimeMirror` converts captures to native `CommandDefinition`s and invokes the captured JS callback (`excerpts/rust_command_js_mirror.txt`, `js_mirror.rs:121-152`);
- the booted `@deepseek-ai/dsh-commands` native plugin mounts that mirror (`excerpts/rust_boot_command_mirror_mount.txt`, `factories.rs:1087-1105`).

However production GPUI does not consume that booted registry. `BrowserBackend` constructs a separate `command_runtime: Arc::new(CommandRuntime::new())` at `rust/apps/web/src/backend.rs:2600`. Exact rust-wide grep finds `command_runtime()` only in the `commands/list` read at `backend.rs:5324`; there is no production registration call or bridge from the booted runtime. Desktop extracts llm/default-model/presets/permission/plugin-manager but not the booted commands runtime (`rust/apps/dsh/src/desktop.rs:168-193`; `desktop_remote.rs:760-778`). An installed plugin command therefore cannot appear in the GPUI catalog, and PIR-D6 means it cannot execute either.

Reproduction: install/compose a legacy JS plugin registering `ctx.commands.register({ name: "probe", ... })`, open a production GPUI session, call `commands/list`, and submit `/probe`. Expected oracle behavior is shared registration/list/execute (`packages/interaction/commands/src/index.ts:285-320,360-366`); candidate registration never enters the backend registry used by GPUI.

### PIR-D2 — residual: plugin tools cannot reach the production GPUI model registry (blocker)

`BrowserBackend` creates a fresh `ToolRegistry` at `rust/apps/web/src/backend.rs:2523`, registers native bash at `2524`, and activates legacy tooling only when `options.legacy_tools` is `Some` (`2525-2530`). The default is `None` (`backend.rs:1845`), and desktop opens with that default (`desktop_remote.rs:760-765`). Desktop extracts llm/default-model/presets/permission/plugin-manager but never the booted `tools` registry (`desktop.rs:168-193`). `AgentTurnComposer` consumes exactly `services.tool_registry` (`composer.rs:2286-2289`).

Thus even though a booted-runtime `JsToolMirror` now exists, installed/legacy plugin tools remain invisible to production GPUI model turns.

### PIR-D3 — residual: `plugin_manager` absent from active GPUI model registry (blocker)

The oracle standard preset includes `@deepseek-ai/dsh-plugin-manager/tools` (`packages/bundle/web-app/presets/standard.patch.yml:134-135`). Candidate `runtime_boot` registers `PluginManagerToolNativeFactory` only in the separate booted Cordis runtime (`rust/apps/dsh/src/runtime_boot.rs:1062-1065`). Exact grep over `rust/apps/web/src/backend.rs`, `rust/crates/api/session-controller`, and `rust/crates/core/tools` finds zero `PluginManagerToolPlugin`/`tool-plugin-manager` registrations. The active registry contains native bash and whatever explicit `legacy_tools` supplies; production desktop supplies neither the booted registry nor legacy tooling. The model cannot see or invoke `plugin_manager`.

### PIR-D4 — residual: `plugin_manager` authorization adapter missing (blocker)

`PluginManagerToolPlugin` reads `pluginManagerAuthorization` at `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:513-516`. Exact grep finds the trait/wrapper/key/consumption only in `u094c/tools.rs`; no provider implementation exists under `rust/`. The executor takes the `None` branch at `tools.rs:445-448` and returns `APPROVAL_UNAVAILABLE` before even read-only listing. Oracle behavior resolves sandbox policy and calls `approveEscalation` before every action (`packages/boot/plugin-manager/src/tools.ts:105-112`).

### PIR-D5 — residual: live chat command cards bypass oracle disclosure rendering (major)

Oracle `GenericCommandCard` moves multiline outcome text to `body` (`GenericCommandCard.tsx:18-27`); `CommandStatusRow` starts `expanded=false` and `DisclosureRow` renders children only when open (`CommandStatusRow.tsx:24-57`; `DisclosureRow.tsx:114-122`).

Candidate has an oracle-shaped implementation in `u126a/commands.rs:180-229` and `render_command_node_view` at `372-389`, but exact grep finds only the declaration. Production GPUI calls `render_row_with_interactions` at `rust/apps/dsh-gpui/src/main.rs:20192`; `Row::Command` dispatches to the legacy renderer at `u115a/transcript.rs:2017-2023`, which appends body unconditionally at `1189-1197`. Multiline command output is visibly expanded by default and cannot be collapsed through the oracle disclosure behavior.

### PIR-D6 — new at c9: first-party command catalog and `commands/execute` regressed out of production backend (blocker)

At fleet45 candidate `94dca891`, `backend.rs` constructed `NativeCommandHandlerContext`, called `register_oracle_command_catalog`, and contained a `commands/execute` registration. Exact grep comparison is preserved in `fleet45-to-c9-command-plane-diff-grep.txt`.

At exact candidate c9:

- `BrowserBackend` constructs an empty registry at `backend.rs:2600`;
- `CommandRuntime::new()` initializes empty global/scoped maps at `runtime.rs:571-578`;
- exact rust-wide grep finds `command_runtime()` only in the `commands/list` read, so no production code populates the registry;
- exact grep finds zero `commands/execute` composition in `backend.rs`/`desktop_remote.rs`;
- GPUI still posts to `commands/execute` (`rust/apps/dsh-gpui/src/remote.rs:350-390`);
- the candidate's own contract document admits `commands/execute` is not composed (`rust/migration/validation/gpui-desktop-backend-contract.md:34-35,65`).

Consequently `commands/list` can return only an empty array in production composition, and any slash command submission fails before first-party or plugin handlers can run. This also makes the fleet45 “commands endpoints/catalog pass” evidence stale at c9.

## Passing surfaces

1. The narrow JS capture/mirror implementation for commands now exists in the booted Cordis runtime (but see PIR-D1 end-to-end failure).
2. `commands/list` remains a composed route (`backend.rs:5317-5325`), though it reads an empty registry.
3. All 15 `pluginManager` Remote method names match the oracle in exact order (`static-analysis.json.plugin_manager_remote_method_comparison.exact_order_equal = true`).
4. The command model can represent running/ok/error states; PIR-D5 is about the live renderer/disclosure behavior, not existence of those states.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `static-analysis.json`, `pass-fail-matrix.json` — mechanical comparison and matrix.
- `mechanical-grep.txt` — exact presence/absence grep evidence.
- `fleet45-to-c9-command-plane-diff-grep.txt` — regression comparison against fleet45 candidate.
- `excerpts/` — exact-candidate and oracle line-numbered source excerpts.
- `logs/binary-verification.json` — freshness/hash evidence.
- `logs/runtime-lock-contention.json` — serialization blockage evidence.
- `COMMANDS_AND_TIMESTAMPS.txt` — command/timestamp summary.

Generated: `2026-11-29T10:09:59Z`; final lock attempt appended `2026-11-29T10:10:56Z`.
