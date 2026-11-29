# plugin-install-activate-residual — fleet44 validation

Status: **fail**. Exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; oracle `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

All 16 relevant fleet40 defects are **residual**; four are marked residual-changed because partial implementation landed without closing the oracle mismatch. No fleet40 defect in this lane was verified fixed. No new defect is counted.

## Runtime freshness and serialization

- Manifest present and exact candidate; binary build `2026-11-29T05:19:43.209565+00:00`. Both sha256 values matched (`freshness-runtime.log`).

- No binary was launched and no screenshot was taken because `/tmp/dsh44-runtime-lock` was already owned by active lane `commands-goal-plan-permission-residual` (`dsh web` pid 17066 plus payload pid 17075). The lock was not stolen; a 05:23:25Z recheck found it transferred to `right-sidebar-panels-residual`. Therefore actual GUI/relaunch persistence remains unverified, but static defects are decisive independently.

## Pass/fail matrix

| Surface | Result | Evidence/defect |
|---|---|---|
| binary manifest candidate/hash freshness | pass | manifest candidate matches exact candidate; sha256 values match both runtime binaries |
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
| bundle selection persistence write | static-pass | manager.rs:936-947 writes selected bundle list before apply_reload; runtime relaunch unverified |
| row enablement persistent patch write | static-pass | manager.rs:990-1009 invokes write_plugin_enabled; prior extracted patch implementation validates/atomically writes; runtime relaunch unverified |
| actual GUI launch/relaunch persistence/screenshot | blocked-not-run | runtime serialization lock owned by another active lane; no GUI evidence claimed |

## Defect revalidation


### PIM-001 — GPUI still does not compose the plugin-market Discover surface (critical; residual-changed)

- Oracle: `packages/client/ui-plugin-market/src/client/index.ts:35-60`
- Rust exact candidate: `rust/apps/dsh-gpui/Cargo.toml:12-70; rust/apps/dsh-gpui/src/plugin_manager.rs:13-36`
- Reproduction: Open the GPUI Plugins page and enumerate tabs. Discover cannot be present because the app does not depend on or compose the native market crate. Static repro: exact-commit git grep for market symbols under rust/apps/dsh-gpui is empty.
- Evidence:
  - rust/apps/dsh-gpui/Cargo.toml:12-70 depends on dsh-client-ui-plugin-manager at line 44 but has no dsh-client-ui-plugin-market dependency
  - exact-commit git grep for ui_plugin_market/ui-plugin-market/DiscoverController/pluginMarket under rust/apps/dsh-gpui returned no matches
  - rust/crates/client/ui-plugin-market now exists, so implementation partially landed, but no app composition/reference exists
  - oracle packages/client/ui-plugin-market/src/client/index.ts:35-60 contributes the plugins.tab discover tab

### PIM-002 — Install log stream and oracle-shaped registry attempt/progress events are still absent (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1258`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043,1082-1123,1783; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:91,875-877`
- Reproduction: Start any requestId install and subscribe to plugin-manager/install-state plus plugin-manager/install-log. Rust emits no install-log events and no oracle per-registry attempt sequence.
- Evidence:
  - rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043 emits only {phase:installing} before registry attempts
  - manager.rs:1082-1123 performs registry attempts without per-attempt event metadata
  - exact-commit git grep finds PLUGIN_MANAGER_INSTALL_LOG_EVENT only at its declaration manager.rs:1783; no emitter use exists
  - manager operation options never set on_output, so operations.rs output callbacks cannot reach plugin-manager/install-log
  - oracle packages/boot/plugin-manager/src/index.ts:1039-1046 announces each registry attempt and 1223-1258 streams every output chunk

### PIM-003 — Cancellation still cannot report too-late and still confirms before process settlement/restoration (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1135-1148`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1047-1050,1269-1287`
- Reproduction: Cancel during the post-pnpm apply step: expected too-late, but Rust can never observe applying=true. Cancel during pnpm: Rust returns cancelled immediately rather than after exit and file restoration.
- Evidence:
  - InstallControl.applying is initialized false at manager.rs:1049
  - exact-commit grep finds no assignment setting applying=true anywhere in manager.rs
  - cancel_install returns TooLate only if applying at manager.rs:1269-1280, otherwise emits cancelling, sets a flag, and immediately returns Cancelled at 1281-1287
  - oracle index.ts:1104-1105 enters/announces applying and 1135-1148 returns too-late or waits for control.result before confirming cancellation

### PIM-004 — Git/tarball installs can still select the alphabetically last dependency when no expected package is supplied (critical; residual-changed)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1127-1152; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-970,1026-1034`
- Reproduction: With zzz-existing alphabetically last, install a Git/tarball package aaa-plugin without an internal expected hint. Rust still chooses zzz-existing as the installed bundle.
- Evidence:
  - manager.rs:1127-1152 derives a name only for registry/path specs or caller-supplied options.expected and still falls back to dependencies.keys().last()
  - operations.rs:945-970 has new expected-package validation, but it is conditional on options.expected and does not implement the oracle before/after exactly-one-target inference when expected is absent
  - oracle index.ts:1081-1090 diffs before/after dependencies and throws ambiguous-install unless exactly one target changed

### PIM-005 — Registry inspection still collapses network/unknown/not-found outcomes and silently drops transport errors (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:663-674,897-925`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:764,799-863`
- Reproduction: Configure an unreachable primary registry and inspect a package. Rust reports not-found/no registry names rather than network with accurate attempt reasons.
- Evidence:
  - manager.rs:799-814 continues on every Err(view_profile_package) without recording a classified attempt
  - manager.rs:815-857 treats nonzero exits and malformed output uniformly; final result is always NotFound at 859-863
  - manager.rs:764 and 821-831 still treat presence of /dsh/bundle rather than requiring a non-null object as the oracle does
  - oracle index.ts:663-674 delegates to askRegistries; 897-925 classifies not-found/network/unknown, records reasons, and only falls back for registry-attributed failure

### PIM-006 — Removal still omits stop-profile and bundle-in-use guards and skips post-remove reload/publication (critical; residual-changed)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1156-1187`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1300-1360`
- Reproduction: Without HMR, remove a running removable bundle: oracle returns stop-profile; Rust proceeds to disable/delete. With fiber-active rows under HMR, oracle returns bundle-in-use; Rust has no equivalent check.
- Evidence:
  - manager.rs:1300-1360 disables then directly runs pnpm remove; no stop-profile or bundle-in-use branch exists
  - installed_from is now consulted for the remove registry at 1328-1337, a partial change, but no lifecycle safety or post-remove reload was added
  - oracle index.ts:1156-1187 refuses stop-profile without HMR, refuses bundle-in-use, and publishes/reloads after successful removal

### PIM-007 — listVersions still ignores original install registry, misclassifies failures, and can return partial details as success (high; residual-changed)

- Oracle: `packages/boot/plugin-manager/src/index.ts:692-724,883-925`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1400-1515`
- Reproduction: Install from a custom registry then call listVersions without explicit registry: Rust asks defaults, not the original registry. Make one detail read fail: Rust returns a truncated successful list.
- Evidence:
  - manager.rs:1400-1407 builds plan only from caller/configured registries; installed_from is never consulted even though the map exists
  - manager.rs:1427-1434 silently drops transport errors and labels every nonzero exit NotFound
  - manager.rs:1480-1483 breaks detail lookup on transport/parse failure then still returns Listed at 1509-1515
  - oracle index.ts:692-724 uses registryFor and refuses the whole list if selected version-detail reads fail; 883-925 defines classified fallback semantics

### PIM-008 — Registry update target still is not checked in the registry before destructive mutation (critical; residual-changed)

- Oracle: `packages/boot/plugin-manager/src/index.ts:763-766,853-875`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1527-1648`
- Reproduction: Under HMR update to a nonexistent or non-bundle newer version. Oracle fails at step=check before removal; Rust removes the installed bundle before discovering install failure.
- Evidence:
  - manager.rs:1527-1648 validates semver ordering and Git-pin shape, then constructs name@version; no registry existence, bundle declaration, or runtime compatibility check occurs before install/remove
  - the source comment now claims registry targets are checked, but the implementation contains no check_registry_update equivalent
  - oracle index.ts:763-766 invokes checkRegistryUpdate before mutation; 853-875 requires target existence, bundle declaration, and DSH compatibility

### PIM-009 — Update progress events, Git reachability precheck, enable-failure cleanup, and correct restore registry remain absent (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:746-807`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1527-1735,1785`
- Reproduction: Update a Git bundle while its host is unreachable: oracle refuses before removal; Rust removes first. Subscribe to update-state: no Rust events exist.
- Evidence:
  - exact-commit git grep finds PLUGIN_MANAGER_UPDATE_STATE_EVENT only at declaration manager.rs:1785
  - manager.rs:1665-1723 removes before install without checking unreachable Git hosts, does not remove an enable-failed target, and restores with options.registry at 1721 rather than installed_from/previousRegistry
  - oracle index.ts:746-807 emits checking/removing/installing/restoring, prechecks Git reachability, removes enable-failed targets, and restores through previousRegistry

### PIM-010 — Oracle Git connection/transport preflight is still absent from the install path (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1046`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1023-1123; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:52`
- Reproduction: Install a GitHub spec while github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and streamed diagnostics; Rust proceeds directly to pnpm.
- Evidence:
  - exact-commit grep of manager.rs finds no checkGithubConnection/check_git/chooseGitTransport/choose_git_transport integration
  - u094a/git_transport.rs exists but manager.rs neither imports nor invokes it
  - oracle index.ts:1006-1046 performs bounded GitHub connection checks, classifies spec-host failures, streams diagnostics, and chooses transport before pnpm add

### PAM-D1 — Production HMR still cannot be consumed by the Rust plugin manager, so activation changes are not live-applied (high; residual)

- Oracle: `packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366`
- Rust exact candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:262-265; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2117-2133`
- Reproduction: Launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled. Oracle returns applied after reconcile; Rust statically cannot downcast the legacy service to concrete Hmr and behaves as no-HMR.
- Evidence:
  - inventory.rs:262-265 still legacy-admits @deepseek-ai/dsh-hmr pending native factory implementation
  - exact-commit git grep finds HmrPlugin only in the hmr crate README/tests/implementation, not production app composition
  - JS services remain JsServiceValue values, while plugin manager requires concrete dsh_boot_hmr::Hmr at manager.rs:2117-2133
  - oracle base cordis.patch.yml mounts @deepseek-ai/dsh-hmr and oracle manager index.ts:1357-1366 dynamically gets hmr and reconciles

### PAM-D2 — setPluginEnabled still never reports overridden (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:937-946`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:990-1010`
- Reproduction: Use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.
- Evidence:
  - manager.rs:990-1010 writes/reloads/emits/returns without rereading row state
  - exact-commit grep finds no ChangeApplication::Overridden assignment in u094b/manager.rs
  - oracle index.ts:937-946 rereads row state and returns overridden when live state differs under HMR

### PAM-D3 — Protected management bundles can still be disabled through mutation API (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:868-960`
- Reproduction: Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager or hmr. Oracle refuses; Rust persists removal.
- Evidence:
  - manager.rs:868-960 contains no management-required refusal in set_bundle_enabled
  - manager.rs:925-947 directly persists bundle removal when enabled=false
  - protected_plugins remains display/row-level protection, not bundle mutation enforcement
  - oracle index.ts:1291-1293 refuses management-required disablement; 1308-1317 computes protection

### PAM-D4 — Enable-time platform/compatibility/bundle-patch validation remains missing (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1289`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:887-947`
- Reproduction: Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. Oracle refuses before persistence; Rust can persist then fail/restart.
- Evidence:
  - manager.rs:887-923 checks only manifest readability and presence of dsh.bundle.patch
  - manager.rs:936-947 writes selection before platform, compatibility, or composed-row validation
  - oracle index.ts:1278-1289 validates metadata/platform/compatibility/rows before persistence

### PAM-D5 — Plugin-contributed settings/configuration visibility is still not wired in GPUI (high; residual)

- Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88; packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx:725-731,848-854`
- Rust exact candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-826,1406-1510`
- Reproduction: Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. GPUI composition has no generic ledger population, so the contribution is invisible.
- Evidence:
  - plugin_manager.rs:485 initializes ConfigLedger::default
  - plugin_manager.rs:777-826 populates only ledger.items with four hard-coded official entries
  - exact file grep finds no ledger.bundles, ledger.rows, or ledger.sections assignment
  - render_config_slots at plugin_manager.rs:1406-1510 explicitly renders only four hard-coded official cards
  - oracle config-ledger.ts:52-88 projects plugins.item, plugins.bundle.config, plugins.row.config, settings.section; PluginManagerPage.tsx:725-731,848-854 renders those slots

### PAM-D6 — Startup-only/no-HMR package-resolution publication remains missing (medium; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1330-1349`
- Rust exact candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:248-270,955`
- Reproduction: In a startup-only profile enable a bundle. Oracle refreshes package resolution before reload; Rust only validates composition, and D1 makes production effectively no-HMR.
- Evidence:
  - apply_reload manager.rs:248-270 either invokes HMR or validates composed rows; it never refreshes/publishes runtime package resolution
  - set_bundle_enabled manager.rs:955 only calls apply_reload
  - exact-commit grep finds no refresh_packages/pluginPackages equivalent in manager.rs
  - oracle index.ts:1330-1349 refreshes packages before reload when HMR is absent

## Artifact files

- `result.json` — machine-readable verdict, matrix, defects, freshness.
- `manager-key-excerpts.txt`, `inspect-excerpt.txt`, `operations-target-excerpt.txt` — line-numbered exact-candidate excerpts.
- `oracle-excerpts.txt` — line-numbered oracle excerpts and oracle commit.
- Exact-commit source was read with `git show`/`git grep`; retained evidence is limited to line-numbered excerpts, not full source copies.
- `commands.log`, `freshness-runtime.log` — exact command and runtime serialization/freshness record.

No product source was edited; no commit/push/PR/branch switch; no cargo build/test/dependency install; no runtime process launch. Temporary state was confined to this artifact directory.
