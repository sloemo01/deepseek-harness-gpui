# Integration readiness: apps/shell

Lane: `integration-apps-shell`. This directory contains read-only integration analysis for the CLI, desktop shell, desktop host, web startup, Python SDK/runtime, packaging, boot/profile, Cordis, bundle, and vendor-loader surfaces. It does not implement production Rust code and does not edit manifests or ownership files.

## Inputs and method

Verified inputs:

- Rewrite checkout: `/Users/devin/repos/deepseek-harness-gpui`, main commit `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`.
- Lane ref inspected without checkout: `origin/devin/lane-plugin-apps-shell` at `90d254a557b00b3730e5567374975e2349ba5d28`.
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness`.
- Ownership copies under `../ownership/`; JSON is authoritative per `../ownership/dsh-ownership-report.md:4-6`.
- Integration plan: `rust/migration/fusion/rust-gpui-integration-plan.md`, especially assembly order at lines 76-84 and risk statement at lines 99-105.

No `cargo check --workspace`, workspace build, desktop smoke, package build, or runtime test was run. Cargo conclusions are static manifest/source analysis, not compile success. One tiny rustc language probe was run only to verify whether `matches!(state, BackendState::Ready { .. })` is valid Rust for a unit variant; it is valid.

## Machine-readable artifacts

| Artifact | Contents |
| --- | --- |
| `validate_integration_static.py` | Read-only static validator for the filesystem checkout: workspace members, targets, path dependencies, feature `dep:` references, lock coverage, unit/module mismatch, app surfaces, and Cargo focus graph. |
| `static-validation-report.json` | Main-checkout report. Exit 0, `blocker_count: 0`, all workspace packages present in lock. Warnings are mostly generated placeholder units, not manifest errors. |
| `validate_git_branch_static.py` | Read-only validator for a git ref using `git archive`; no checkout, no implementation copies, no compilation. |
| `branch-static-validation-report.json` | Lane-branch report. `problem_count: 0`, lock missing 0, no detected Cargo cycles, 385 workspace placeholder-unit members, 18 focus placeholder members / 47 focus placeholder units. |
| `source-import-validation.json` | Heuristic scan of branch `dsh_*::` source references. No member had a missing direct dependency key. This is not rustc resolution. |
| `analyze_integration_order.py` | TypeScript-oracle dependency ordering script. Runtime dependencies drive order; peer dependencies are treated as compatibility constraints and dev dependencies are excluded. |
| `integration-order.json` | 38 focus packages, 92 internal runtime edges, acyclic provider-first order, unresolved runtime dependencies none, duplicate package names none. |
| `ownership-manifest-coverage.json` | Comparison of migration target scopes with copied flat ownership rows, plus interpretation caveats. |
| `integration-critical-findings.json` | Final fact/inference/risk matrix and recommended integration order. |

## Verified integration facts

### 1. Static manifests are internally consistent, but compilation is unproven

The static validators found no missing workspace members, missing package targets, duplicate package names, missing lock entries, invalid `dep:` feature references, or focus-graph cycles on either main or the lane branch. No compile blocker was proven.

Important correction: `BackendState::Ready { .. }` at branch `rust/apps/desktop/src/units/u012a/mod.rs:73,104,109` looks suspicious because `BackendState::Ready` is a unit variant at branch `rust/crates/host/src/supervisor.rs:614-620`, but a direct rustc probe shows this struct-pattern syntax is accepted for unit variants. Treat it as style noise, not a compile blocker.

### 2. Migration libraries are not composition roots

On the lane branch, the actual executables still do not depend on the migration application libraries:

- `rust/apps/dsh/Cargo.toml:12-16`: `dsh` depends on `dsh-host`, `dsh-prelude`, `tokio`, and support crates, but not `dsh-app-cli`.
- `rust/apps/dsh-gpui/Cargo.toml:12-16`: `dsh-gpui` depends on `dsh-ui-prelude`, `gpui`, `dsh-host`, and `tokio`, but not `dsh-app-desktop` or `dsh-app-desktop-host`.
- Library surfaces exist separately in `rust/apps/cli/Cargo.toml:8-13`, `rust/apps/desktop/Cargo.toml:8-12`, `rust/apps/desktop-host/Cargo.toml:8-10`, `rust/python/sdk/Cargo.toml:8-14`, and `rust/python/sdk-runtime/Cargo.toml:8-12`.

Consequence: even correct implementations in `apps/cli`, `apps/desktop`, `apps/desktop-host`, and `python/*` remain unreachable until deliberately wired into the real `dsh`/`dsh-gpui` composition roots or a documented launcher crate. This matches the migration-plan warning that migration libraries are not alternative launchers (`rust/migration/fusion/rust-gpui-integration-plan.md:19-23`).

### 3. CLI/profile boot is substantial but unwired

The branch CLI library implements:

- argv/profile/patch/dump/plugin-mode parsing in `rust/apps/cli/src/units/u019a/mod.rs`, symbol `parse`.
- profile template initialization, composition, root `cordis.yml` writing, dump rendering, launch environment construction, and launcher readiness/exit handling in `rust/apps/cli/src/units/u019a/launch.rs`, symbol `boot_profile`.

The real `dsh` binary does not yet depend on or call that library. The older main-checkout `rust/apps/dsh/src/config.rs:69-72` accepts only the `web` profile and rejects others; this is not feature parity with the TypeScript boot lifecycle in `apps/cli/src/profile-boot.ts:279-363`.

### 4. Desktop launch has a readiness race

Main-checkout executable behavior:

- `rust/apps/dsh-gpui/src/main.rs:912-913` calls `launch.start_backend()` and immediately `open_main_window(cx)`.
- `rust/apps/dsh-gpui/src/launch.rs:85-91` starts backend work and discards the result with `let _`.
- `rust/apps/dsh-gpui/src/launch.rs:42-57` prints claim/backend errors but does not expose a durable shell state.

This opens UI before authenticated host readiness and can hide startup failure. The branch contains a generation-aware host controller (`rust/crates/host/src/supervisor.rs:665-735`) and ready control abstractions, but integration must explicitly gate window/navigation or present persistent startup failure.

### 5. Desktop lifecycle logic exists as library decisions, not proven shell behavior

Branch `rust/apps/desktop/src/units/u012a/window.rs` implements:

- quit inspection to prompt mapping at lines 37-58;
- generation/ticketed quit confirmation at lines 88-147;
- close-to-tray/background notice decisions at lines 149-225.

These are pure decision/state-machine pieces. Current executable wiring in `rust/apps/dsh-gpui/src/main.rs:883-913` does not evidence use of `QuitConfirmation` or `BackgroundNotice`, nor the TypeScript cancellable quit behavior in `apps/desktop/src/main.ts:1535-1557` and close-hide behavior in `apps/desktop/src/main.ts:1337-1347`.

### 6. Single-instance/deep-link support is Unix-only

Branch `rust/apps/desktop/src/units/u012a/mod.rs:57-63` returns `Unsupported` for `claim_instance` off Unix. Host instance claiming itself is Unix-specific (`rust/crates/host/src/instance.rs:105-144`), while the TypeScript oracle claims a single instance before app readiness (`apps/desktop/src/main.ts:1618-1620`). Deep links are narrow: only `dsh://open` and `dsh://open/` activate in `rust/crates/host/src/instance.rs:24-28`.

Windows needs either a real native single-instance/control transport or an explicitly accepted parity gap.

### 7. Desktop-host control loop is strong but still service-dependent

Branch `rust/apps/desktop-host/src/units/u019a/control_loop.rs` verifies:

- malformed/unsupported frames ignored while reading valid shell messages, lines 17-28;
- authenticated-channel assumption stated at lines 32-34;
- signals win before replies at lines 46-68;
- EOF and shutdown become natural triggers at lines 69-72;
- quit inspection, update admission, and cancellable file-drag replies are correlated at lines 73-120;
- test coverage demonstrates a partial frame can be interleaved with out-of-order replies and a lock waiting for admitted requests, lines 162-247.

The remaining integration risk is service binding: `DesktopServices` at branch `rust/apps/desktop-host/src/units/u019a/mod.rs:16-23` still needs real active-task, scheduled-task, and drag-resource providers. Main `rust/apps/dsh/src/desktop.rs:129-146` currently answers no native task registry and no file-drag support.

### 8. Remote stream mux is still absent

`rust/crates/host/src/rpc.rs:19` defines `REMOTE_STREAM_MUX_PATH`, but lines 143-240 implement unary POST JSON handling. `rust/crates/host/src/lib.rs:95-99` routes only `/health` and `/api/{*endpoint}`. The integration plan explicitly calls mux/protocol and shell-child lifecycle a required port at `rust/migration/fusion/rust-gpui-integration-plan.md:40-44`. This blocks CLI/desktop/web parity for streamed remote behavior.

### 9. Python runtime packaging contract is unresolved

Branch `rust/python/sdk-runtime/src/units/u018c/mod.rs` expects:

- `deepseek-harness-runtime.json`, a target-named executable, and a ripgrep sidecar at lines 91-119;
- an Office cache containing `node/bin/node` and `@deepseek-ai/libreoffice-kit/lib/cli.js` at lines 180-220.

That is still the TypeScript/Node packaging shape: the oracle `python/sdk` packages a Node-based runtime executable plus sidecars through `python/sdk-runtime/hatch_build.py`. No current Rust packaging composition root produces this carrier. Python packaging therefore cannot integrate merely by compiling the Rust SDK crates.

Positive verified behavior: the branch SDK process refuses an implicit `~/.dsh` and requires explicit non-empty `dsh_home`/`DSH_HOME` (`rust/python/sdk/src/units/u018b/process.rs:49-81`). Close escalation is implemented at lines 123-156, but needs end-to-end validation against the real runtime.

### 10. Ownership metadata is inconsistent or under-specified

`ownership/dsh-ownership-report.md:4-6` says zero implementation scopes are unowned. However, direct comparison in `ownership-manifest-coverage.json` found 235 `migration/manifest.json` target scopes absent from `flat_scope_ownership`, including 31 plugin/apps-shell focus scopes such as desktop `u012b`-`u018a`, app-boot `u093b`-`u093d`, plugin-manager `u094b`-`u094c`, and Cordis runner splits.

This is a verified data mismatch, not proof that the scopes are actually unowned: copied `lanes.json` has `plugin-apps-shell.unit_ids` containing split IDs such as `u012b` and `u093b`. The likely explanation is report flattening/package-level aggregation, but the hard ownership language is target-scope based. The orchestrator must define whether a package entry target scope owns every split target scope in `unit_ids`; until then, parallel agents cannot rely on the “zero unowned” claim.

## Manifest conflict assessment

Verified:

- No static Cargo workspace conflicts were detected on main or the lane branch.
- All workspace packages are represented in `Cargo.lock`.
- Branch `url = "2"` in `rust/apps/desktop/Cargo.toml:12` and `url = "2.5"` in `rust/crates/host/Cargo.toml:28` are semver-compatible and not by themselves a duplicate-version conflict.
- `tempfile` is a normal dependency of `dsh-app-cli`, so branch tests using it do not imply a missing dev-dependency.
- `nix` is correctly target-scoped to Unix in `rust/python/sdk/Cargo.toml:13-14`.

Conflict risks:

1. The lane branch adds `rust/migration/lanes.json`, a shared ownership metadata file that support lanes are forbidden to edit. Multiple lane branches carrying generated copies can conflict textually or semantically. Resolve this centrally as generated orchestrator metadata.
2. The ownership flattening issue above is a semantic manifest/ownership conflict.
3. App integration will require edits to real executable manifests (`apps/dsh`, `apps/dsh-gpui`) and crate composition roots. Those files are outside implementation `src/units` ownership and must be sequenced by the orchestrator, not by independent unit agents.

## Recommended integration order

This is an inference from the TypeScript runtime dependency order, Cargo focus graph, and launch lifecycle dependencies; it is not a claim that lower layers are complete.

1. Vendor/foundation primitives: Cordis, Cosmokit, Group, HMR, logger, schemastery, timer, loader support.
2. Boot primitives: `boot/cmdline`, `boot/config-editor`, then `boot/app-boot`; include `bundle/web-app` startup parsing/registration.
3. Host lifecycle/protocol: supervisor, authenticated fd-3 control channel, update admission, shutdown escalation, then remote stream mux.
4. CLI: wire `dsh-app-cli` profile boot into the real `dsh` binary and validate profile boot/dump/patch behavior against TypeScript.
5. Desktop host: integrate `dsh-app-desktop-host` behind the authenticated control channel with real `DesktopServices` providers.
6. Desktop shell: integrate `dsh-app-desktop` into `dsh-gpui` for single instance, deep links, backend readiness, close-to-tray, cancellable quit, updates, and installer handoff.
7. Native packaging carrier: define and produce the executable/resource layout before Python/runtime validation.
8. Python runtime then Python SDK: integrate target-specific carrier discovery, download identity, Office resource contract, JSON-RPC process lifecycle.
9. Web, plugin-market generator, and desktop publisher surfaces last; they depend on the launch/profile/packaging contracts settling.

`integration-order.json` gives the more granular TypeScript runtime provider-first order. Notable tail positions there are `apps/cli`, `apps/desktop-host`, and `python/sdk-runtime`, reflecting their dependency on many other packages.

## Launch lifecycle risks requiring integration tests

Highest priority:

1. CLI boot readiness and exit propagation (`boot_profile`) against real profile composition.
2. Desktop shell window open versus authenticated backend readiness.
3. Host generation invalidation during update/install and restart.
4. Shutdown escalation: graceful request, locked update admission, in-flight request drain, signal, EOF, kill.
5. File-drag cancellation and partial-frame interleaving over fd 3.
6. Single-instance/deep-link forwarding on Unix and explicit Windows behavior.
7. Remote stream mux protocol parity.
8. Python JSON-RPC initialize/shutdown timeout and stderr diagnostics against the packaged carrier.
9. Native package resource identity and platform executable naming.

## Validation gaps

- No broad or crate compilation was run; compile blockers remain unknown despite static validation.
- No desktop/GPUI runtime smoke was run.
- No packaging/signing/notarization artifact was produced.
- Heuristic source-import validation is not type checking.
- The packaging parity harness in `rust/migration/validation/platform-packaging-harness/src/lib.rs:527-611` uses narrow string probes and is stale about some single-instance/deep-link code now present outside `main.rs`; do not treat its absence reports as ground truth without checking current source.
