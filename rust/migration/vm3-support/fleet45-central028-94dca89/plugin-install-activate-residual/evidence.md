# plugin-install-activate-residual — fleet45 validation

Status: **fail**. Exact candidate `94dca89161d346718661593dcac0d0b06be36273`; TypeScript oracle `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

All **16** relevant fleet44 defects are **residual**. None was verified fixed, none became stale, and no new in-scope defect was counted. This is not copied forward: the exact candidate was mechanically diffed and grepped, and exact-candidate source was compared with the oracle line by line.

## Why fleet44 conclusions remain current

The decisive backend files are byte-identical between fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and this candidate (`file-drift.txt`):

- `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs` — unchanged blob `ca9b7a77cb27575a27cdd26b74c90b13cd96a624`
- `rust/crates/boot/plugin-manager/src/units/u094c/operations.rs` — unchanged blob `94efb3b0be6838b8f2c71b5044457ddeb0f8281a`
- `rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs` — unchanged blob `1f58e2980ad56c53ce987552bc374f3305bdc893`
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` — unchanged blob `84ce09db5fc945a2b1f76dc2b488202d5a201e1b`

The post-fleet44 plugin commits are `79dd3032d fix: match plugin oracle failure and artwork` and `d1362bb9c wire native composer model picker and plugin ids` (`relevant-log.txt`). Their relevant diffs are visual/presentation or unrelated composer model-picker work: plugin artwork kinds/descriptions in `ui-plugin-manager` and `ui-plugin-market`, plus two hard-coded plugin settings input ids. They do **not** compose Discover, emit install/update events, change cancellation, alter registry/target selection, add HMR production composition, or replace the hard-coded configuration ledger (`relevant-composition-diff.txt`, `wave26-plugin-commit-excerpt.txt`).

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` is present, complete, and exact: `candidate_commit=94dca89161d346718661593dcac0d0b06be36273`, `validation_head` identical, `central_commit=028c2cb85`, `built_at=2026-11-29T06:01:22.763363+00:00`.
- Both binary sha256 values and sizes match the manifest before any contemplated launch: `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688; `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464 (`freshness-runtime.log`).
- Runtime execution was **not performed**. `/tmp/dsh45-runtime-lock` was continuously owned by other active lanes during this lane's window: `commands-goal-plan-permission-residual` pid 8521 at 06:02Z, `prompt-error-cancel-surface` pid 29045 at 06:04:08Z, `memory-payload-node-attribution` pid 8597 at 06:05:31Z, and `memory-base-light` pid 13468 at the final 06:08:54Z check. The lock was never stolen. No `dsh`, `dsh-gpui`, or app process was launched; there is no launch or screenshot time. Actual relaunch persistence therefore remains unverified, but the sixteen static defects are decisive independently.

## Pass/fail matrix

| Surface | Result | Evidence/defect |
|---|---|---|
| binary manifest candidate/hash freshness | pass | manifest exact; both sha256/size values match |
| Discover tab composition | fail | PIM-001 |
| install progress/log events | fail | PIM-002 |
| install cancellation state machine | fail | PIM-003 |
| git/tarball install target resolution | fail | PIM-004 |
| registry inspection classification | fail | PIM-005 |
| removal lifecycle guards | fail | PIM-006 |
| version-list registry selection/classification | fail | PIM-007 |
| update target precheck | fail | PIM-008 |
| update progress/recovery | fail | PIM-009 |
| Git spec-host preflight | fail | PIM-010 |
| live HMR activation | fail | PAM-D1 |
| truthful overridden row result | fail | PAM-D2 |
| management bundle protection | fail | PAM-D3 |
| enable-time validation before persistence | fail | PAM-D4 |
| plugin-contributed settings visibility | fail | PAM-D5 |
| startup-only package publication | fail | PAM-D6 |
| bundle selection persistence write | static-pass | `manager.rs:936-947` writes selected bundles before `apply_reload`; relaunch unverified |
| row enablement persistent patch write | static-pass | `manager.rs:990-1009` invokes `write_plugin_enabled`; `patch.rs:347-429` validates then atomically writes; relaunch unverified |
| actual GUI launch/relaunch persistence/screenshot | blocked-not-run | runtime lock owned by other lanes; no runtime evidence claimed |

## Defect revalidation

### PIM-001 — GPUI still does not compose the plugin-market Discover surface (critical; residual)

- Oracle: `packages/client/ui-plugin-market/src/client/index.ts:35-60` contributes the plugins Discover tab.
- Candidate: `rust/apps/dsh-gpui/Cargo.toml:12-85` depends on `dsh-client-ui-plugin-manager` at line 45 but has no `dsh-client-ui-plugin-market` dependency. Exact-candidate grep for `dsh-client-ui-plugin-market`/`dsh_client_ui_plugin_market` across `rust/apps` and `rust/crates` finds only the market crate's own manifest (`market-composition-grep.txt`). `rust/apps/dsh-gpui/src/plugin_manager.rs:13-36` imports only manager units.
- Reproduction: open the GPUI Plugins page and enumerate tabs. Discover cannot be present because the application never composes the market crate. Wave26 changed market view artwork only, not composition.

### PIM-002 — Install log stream and oracle-shaped registry attempt/progress events are absent (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1258` announces each registry attempt and streams every output chunk.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043` emits only `{phase:"installing"}`; `manager.rs:1082-1123` loops registries without per-attempt event metadata. Exact grep finds `PLUGIN_MANAGER_INSTALL_LOG_EVENT` only at declaration `manager.rs:1783`. `operation_options()` (`manager.rs:207-216`) uses `PackageOperationOptions::default()`; the default sets `on_output: None` (`operations.rs:91,112`), so callbacks implemented in `operations.rs` cannot reach `plugin-manager/install-log` (`install-progress-cancel-grep.txt`).
- Reproduction: start any requestId install and subscribe to `plugin-manager/install-state` plus `plugin-manager/install-log`; no log events or oracle attempt sequence appear.

### PIM-003 — Cancellation cannot report too-late and confirms before settlement/restoration (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1135-1148` enters applying, returns too-late there, and otherwise waits for operation settlement/restoration before confirming cancellation.
- Candidate: `InstallControl.applying` is initialized false at `manager.rs:1047-1050`; exact grep finds no assignment setting it true. `cancel_install` returns TooLate only if that impossible flag is true, otherwise emits cancelling, sets a cancellation flag, and immediately returns Cancelled at `manager.rs:1269-1287`.
- Reproduction: cancel during post-pnpm apply (expected too-late; impossible in Rust), or cancel during pnpm (Rust confirms before process exit/file restoration).

### PIM-004 — Git/tarball installs can select the alphabetically last dependency when no expected package is supplied (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090` diffs before/after dependencies and throws ambiguous-install unless exactly one target changed.
- Candidate: `manager.rs:1127-1152` derives a name only for registry/path specs or caller-supplied `options.expected`, then falls back to `dependencies.keys().last()`. `operations.rs:927-970,1026-1034` validates expected packages only when `options.expected` exists; it does not implement oracle exactly-one-target inference when absent.
- Reproduction: with `zzz-existing` alphabetically last, install Git/tarball package `aaa-plugin` without an internal expected hint; Rust can select `zzz-existing`.

### PIM-005 — Registry inspection collapses network/unknown/not-found outcomes and drops transport errors (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:663-674,897-925` classifies not-found/network/unknown, records reasons, and falls back only for registry-attributed failure.
- Candidate: `manager.rs:799-814` continues on every `Err(view_profile_package)` without recording a classified attempt; `manager.rs:815-857` treats nonzero exits and malformed output uniformly; final output is always NotFound at `manager.rs:859-863`. `manager.rs:764` and `821-831` still use presence of `/dsh/bundle` rather than the oracle's non-null object requirement.
- Reproduction: configure an unreachable primary registry and inspect a package; Rust reports not-found/no registry names rather than network with accurate reasons.

### PIM-006 — Removal omits stop-profile and bundle-in-use guards and skips post-remove reload/publication (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1156-1187` refuses stop-profile without HMR, refuses bundle-in-use, and publishes/reloads after successful removal.
- Candidate: `manager.rs:1300-1360` disables then directly runs `pnpm remove`; no stop-profile or bundle-in-use branch exists. The `installed_from` removal-registry improvement remains, but no lifecycle safety or post-remove reload/publication was added.
- Reproduction: without HMR remove a running removable bundle; oracle returns stop-profile while Rust proceeds. Under HMR with fiber-active rows, oracle returns bundle-in-use while Rust has no equivalent check.

### PIM-007 — listVersions ignores original install registry, misclassifies failures, and can return partial details as success (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:692-724,883-925` uses the original registry and refuses the whole list if selected version-detail reads fail.
- Candidate: `manager.rs:1400-1407` builds the plan only from caller/configured registries; `installed_from` is never consulted. `manager.rs:1427-1434` drops transport errors and labels every nonzero exit NotFound. `manager.rs:1480-1483` breaks detail lookup on transport/parse failure then still returns Listed at `manager.rs:1509-1515`.
- Reproduction: install from a custom registry then call listVersions without explicit registry; Rust asks defaults. Make one detail read fail; Rust returns a truncated successful list.

### PIM-008 — Registry update target is not checked before destructive mutation (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:763-766,853-875` checks target existence, bundle declaration, and DSH compatibility before mutation.
- Candidate: `manager.rs:1527-1648` validates semver ordering and Git-pin shape then constructs `name@version`; no registry existence, bundle declaration, or runtime compatibility check occurs before install/remove.
- Reproduction: under HMR update to a nonexistent or non-bundle newer version; oracle fails at step=check before removal, while Rust removes the installed bundle before discovering install failure.

### PIM-009 — Update progress events, Git reachability precheck, enable-failure cleanup, and correct restore registry remain absent (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:746-807` emits checking/removing/installing/restoring, prechecks Git reachability, removes enable-failed targets, and restores through previousRegistry.
- Candidate: exact grep finds `PLUGIN_MANAGER_UPDATE_STATE_EVENT` only at declaration `manager.rs:1785`. `manager.rs:1665-1723` removes before install without checking unreachable Git hosts, does not remove an enable-failed target, and restores with `options.registry` at `manager.rs:1721` rather than installed_from/previousRegistry.
- Reproduction: update a Git bundle while its host is unreachable; oracle refuses before removal, Rust removes first. Subscribe to update-state; no events exist.

### PIM-010 — Oracle Git connection/transport preflight is absent from install (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1046` performs bounded GitHub connection checks, classifies spec-host failures, streams diagnostics, and chooses transport before `pnpm add`.
- Candidate: `u094a/git_transport.rs:52` exists, but exact grep shows manager neither imports nor invokes it; `manager.rs:1023-1123` proceeds directly to registry/`pnpm add` attempts.
- Reproduction: install a GitHub spec while github.com is blocked; oracle stops before pnpm with failedAt=spec-host, Rust proceeds to pnpm.

### PAM-D1 — Production HMR cannot be consumed by the Rust plugin manager, so activation changes are not live-applied (high; residual)

- Oracle: `packages/bundle/base/cordis.patch.yml:27-30` mounts `@deepseek-ai/dsh-hmr`; `packages/boot/plugin-manager/src/index.ts:1357-1366` dynamically gets hmr and reconciles.
- Candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:262-265` still legacy-admits `@deepseek-ai/dsh-hmr` pending native factory implementation. Production exact-tree grep finds no `HmrPlugin` composition in `rust/apps` or `rust/crates/boot/app-boot`; only tests/README/manifest references exist (`hmr-production-only-grep.txt`). Plugin manager requires concrete `dsh_boot_hmr::Hmr` at `manager.rs:2117-2133` while JS services remain opaque values.
- Reproduction: launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled; oracle can return applied after reconcile, Rust behaves as no-HMR.

### PAM-D2 — setPluginEnabled never reports overridden (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:937-946` rereads row state and returns overridden when live state differs under HMR.
- Candidate: `manager.rs:990-1010` writes/reloads/emits/returns without rereading row state. Exact grep finds no `ChangeApplication::Overridden` assignment in `u094b/manager.rs`.
- Reproduction: use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.

### PAM-D3 — Protected management bundles can still be disabled through mutation API (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317` refuses management-required disablement and computes bundle protection.
- Candidate: `manager.rs:868-960` contains no management-required refusal in `set_bundle_enabled`; `manager.rs:925-947` directly persists bundle removal when enabled=false. The row-level guard at `manager.rs:976-981` does not protect bundle mutations.
- Reproduction: call `pluginManager/setBundleEnabled enabled=false` for a bundle containing plugin-manager or hmr; oracle refuses, Rust persists removal.

### PAM-D4 — Enable-time platform/compatibility/bundle-patch validation remains missing (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1289` validates metadata/platform/compatibility/composed rows before persistence.
- Candidate: `manager.rs:887-923` checks only manifest readability and presence of `dsh.bundle.patch`; `manager.rs:936-947` writes selection before platform, compatibility, or composed-row validation.
- Reproduction: directly enable an unsupported-platform, incompatible, or malformed-patch bundle; oracle refuses before persistence, Rust can persist then fail/restart.

### PAM-D5 — Plugin-contributed settings/configuration visibility is not wired in GPUI (high; residual)

- Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88` projects `plugins.item`, `plugins.bundle.config`, `plugins.row.config`, `settings.section`; `PluginManagerPage.tsx:725-731,848-854` renders those slots.
- Candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:485` initializes `ConfigLedger::default`; `plugin_manager.rs:777-826` populates only `ledger.items` with four hard-coded official entries. Exact grep finds no `ledger.bundles`, `ledger.rows`, or `ledger.sections` assignment. `render_config_slots` at `plugin_manager.rs:1406-1510` renders only the four hard-coded official cards (`config-ledger-grep.txt`). The post-fleet44 change only renamed two hard-coded input ids.
- Reproduction: install/enable a bundle contributing `plugins.row.config`, `plugins.bundle.config`, or `settings.section`; the contribution is invisible in GPUI.

### PAM-D6 — Startup-only/no-HMR package-resolution publication remains missing (medium; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1330-1349` refreshes package resolution before reload when HMR is absent.
- Candidate: `apply_reload` at `manager.rs:248-270` either invokes HMR or validates composed rows; it never refreshes/publishes runtime package resolution. `set_bundle_enabled` reaches only `apply_reload` at `manager.rs:955`. Exact grep finds no `refresh_packages`/`pluginPackages` equivalent in manager.
- Reproduction: in a startup-only profile enable a bundle; oracle refreshes package resolution before reload, Rust only validates composition, and D1 makes production effectively no-HMR.

## Artifact files

- `result.json` — machine-readable verdict, matrix, defects, freshness, and classifications.
- `manager-key-excerpts.txt`, `rust-other-excerpts.txt`, `persistence-excerpts.txt` — line-numbered exact-candidate excerpts.
- `oracle-excerpts.txt` — line-numbered oracle excerpts and oracle commit.
- `mechanical-grep.txt`, `market-composition-grep.txt`, `install-progress-cancel-grep.txt`, `hmr-composition-grep.txt`, `hmr-production-only-grep.txt`, `config-ledger-grep.txt` — exact-commit mechanical checks.
- `file-drift.txt`, `relevant-diff-stat.txt`, `relevant-composition-diff.txt`, `relevant-log.txt`, `wave26-plugin-commit-excerpt.txt` — fleet44-to-fleet45 drift analysis.
- `commands.log`, `freshness-runtime.log` — exact commands, timestamps, hashes, and runtime lock observations.

No product source was edited; no commit/push/PR/branch switch; no cargo build/test/dependency install; no runtime process launch. No binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.
