# fleet54 plugin install/activation persistence validation

- Lane: `plugin-install-activate-residual`
- Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T11:51:00.530684Z`
- Verdict: **fail** — 17 defects remain open.
- Runtime state: `blocked-lock-contention`
- Manifest build time: `2026-11-29T11:33:17.537254+00:00`
- Binary verification: exact manifest match `True`, sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`

## Method and serialization

- Candidate inspection used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path`; the mutable parent checkout was not treated as candidate evidence.
- Oracle comparison used the checked-out oracle commit recorded above plus exact file/line excerpts under `excerpts/`.
- No product source was edited, no commit/push/PR occurred, no cargo build or broad test/dependency installation was run.
- Runtime launch was gated on atomic `mkdir /tmp/dsh54-runtime-lock`; the waiter never removed or overwrote another lane's lock. Acquisition/release timestamps, when present, are in `runtime-lock-acquired.txt` and `runtime-lock-released.txt`.
- Temporary runtime profiles/workspaces were removed by the runtime script; no binaries, `node_modules`, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.

## Runtime evidence

- No host process was launched because the serialized runtime lock remained occupied by other lanes. This is recorded as runtime blocked, not as evidence of product behavior.
- Static evidence remains decisive because every defect below is proven by exact candidate implementation facts mechanically compared with oracle behavior.

## Exact-candidate drift facts

- `unchanged_core_manager_since_fleet53`: `True`
- `gpui_market_not_composed`: `True`
- `install_log_never_emitted`: `True`
- `update_state_never_emitted`: `True`
- `cancellation_applying_never_becomes_true`: `True`
- `service_install_does_not_suppress_cli_autoactivation`: `True`
- `management_bundle_guard_absent_from_set_bundle_enabled`: `True`
- `prewrite_enable_validation_absent`: `True`
- `overridden_application_never_produced`: `True`

Core manager/object drift: plugin-manager `manager.rs`, `operations.rs`, `patch.rs`, GPUI `plugin_manager.rs`, config ledger, and market integration are byte-identical to fleet53 objects. `app_boot_mod` changed after fleet53, but exact inspection shows the post-fleet53 registrations still omit an HMR factory. See `static-analysis.json` and `file-drift.json`.

## Persistence positive controls (static)

- Bundle activation selection is durably written through `write_profile_bundles` before reload (`profile_plugins.rs:107-115`).
- Plugin row enablement is written to `cordis.patch.yml` through a validated atomic write before reload (`patch.rs:422-439`).
- These correct write paths do not close the defects below: the failures concern incorrect autoactivation, missing guards/validation/reload publication, and absent composition/event semantics. Runtime relaunch positive controls were planned but remain lock-blocked in this run.

## Defects

### PIM-001 — Discover tab composition after enabling Custom plugin indexes (critical, residual)

**Reproduction.** Install/enable the official Custom plugin indexes bundle (the oracle experimental plugin-market bundle), then open GPUI Plugins. Oracle inserts pluginMarket host service plus ui-plugin-market browser row and shows Installed/Discover. In the exact candidate dsh-gpui has no ui-plugin-market dependency and its tab vector is initialized empty and never mutated, so Discover cannot appear even when the bundle row is enabled.

**Oracle reference.** `packages/experimental/plugin-market-bundle/cordis.patch.yml:5-10; packages/client/ui-plugin-market/src/client/index.ts:55-57; packages/experimental/plugin-market-bundle/README.md:27,37`  
**Candidate reference.** `rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16`  
**Evidence.** Exact grep: no dsh-client-ui-plugin-market dependency/import in dsh-gpui; tabs: Vec::new() at line 486, only read at line 2170, no self.tabs mutation. The slots crate defines plugins.tab architecturally but no contribution reaches the GPUI shell.

### PIM-002 — Install log stream and oracle-shaped registry attempt/progress events (high, residual)

**Reproduction.** Start any requestId install and subscribe to plugin-manager/install-state plus plugin-manager/install-log. Rust emits only initial installing/cancelling state; no per-registry attempt metadata and no output chunks.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1238`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1088-1091,1130-1141,1906`  
**Evidence.** PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only at declaration; operation_options leaves on_output unset (manager contains no on_output mention).

### PIM-003 — Cancellation state machine (high, residual)

**Reproduction.** Cancel during post-pnpm apply: TooLate is unreachable because applying is never assigned true. Cancel during pnpm: cancel_install returns before process exit/file restoration instead of awaiting the install result.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1092-1099,1317-1334`  
**Evidence.** applying initialized false at line 1097 and no true assignment exists; cancel_install synchronously calls cancellation.cancel() and returns Cancelled.

### PIM-004 — Git/tarball install target resolution (critical, residual)

**Reproduction.** With zzz-existing alphabetically last, install Git/tarball package aaa-plugin without an internal expected hint. Rust still falls back to zzz-existing as the result bundle/target instead of requiring exactly one before/after dependency delta.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1081-1090`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1205; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034`  
**Evidence.** manager uses options.expected or registry/path parsed name, then dependencies.keys().last() at line 1200; operations validates exact target only when caller supplied expected (lines 945,1026).

### PIM-005 — Registry inspection classification (high, residual)

**Reproduction.** Configure an unreachable primary registry and inspect a package. Rust reports not-found/no registry names rather than network with accurate attempt reasons.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:663-674,897-925`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-978`  
**Evidence.** Transport errors are dropped by continue at line 929; terminal result collapses to NotFound/no-registry-names at line 976 without oracle network classification.

### PIM-006 — Removal lifecycle guards and post-remove reload/publication (critical, residual)

**Reproduction.** The fleet45 stop-profile and bundle-in-use reproductions are implemented, but startup-only removal still does not refresh/publish pluginPackages before reload, so package-resolution state remains stale in the overlapping no-HMR path.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1156-1187,1326-1349`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1359-1480`  
**Evidence.** Partial fix remains present: StopProfile guard lines 1401-1414, BundleInUse guard lines 1427-1435, second apply_reload. Residual gap: apply_reload lacks refreshPackages/pluginPackages.refresh.

### PIM-007 — listVersions registry selection/classification (high, residual)

**Reproduction.** Install from a custom registry then call listVersions without explicit registry: Rust asks configured defaults, not original registry. Make one detail read fail: Rust returns a truncated successful list.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:692-724,883-925`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1523-1644`  
**Evidence.** installed_from is written but never consulted in list_versions; detail lookup errors break at line 1603 and still return Listed.

### PIM-008 — Registry update target precheck (critical, residual)

**Reproduction.** Under HMR update to a nonexistent or non-bundle newer version. Oracle fails at step=check before removal; Rust removes the installed bundle before the install path can discover the target problem.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:763-766,853-875`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1686-1788`  
**Evidence.** Only semver/Git-pin shape is validated before mutation; no registry existence, bundle declaration, or compatibility check occurs before remove_bundle at line 1788.

### PIM-009 — Update progress/recovery semantics (critical, residual)

**Reproduction.** Update a Git bundle while its host is unreachable: oracle refuses before removal; Rust has no host precheck. Subscribe to update-state: no Rust events exist.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:746-807`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908`  
**Evidence.** PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at declaration line 1908; restore-on-failure exists but progress events and Git reachability precheck remain absent.

### PIM-010 — Git spec-host preflight (high, residual)

**Reproduction.** Install a GitHub spec while github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and diagnostics; Rust proceeds directly to pnpm.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1000-1046`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1070-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:1-95`  
**Evidence.** git_transport exists but neither manager nor operations invokes choose_git_transport/checks before pnpm add.

### PIM-011 — Install enabled=false is ignored by service-layer autoactivation (high, residual)

**Reproduction.** Call pluginManager/installBundle with options.enabled=false for a valid bundle. Oracle leaves it unselected because service-run pnpm suppresses CLI autoactivation; Rust leaves activate_new_bundles at the default, so run_plugin_command selects the new dependency before the manager reaches its enabled conditional.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1118,1208-1218; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096`  
**Evidence.** Install path never sets activate_new_bundles=false (line 1442 is removal-only); operations default None and line 1079 autoactivates unless Some(false).

### PAM-D1 — Live HMR activation (high, residual)

**Reproduction.** Launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled. Production still activates @deepseek-ai/dsh-hmr as a legacy admission and no native Hmr service is registered, so the manager behaves as no-HMR.

**Oracle reference.** `packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366`  
**Candidate reference.** `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:96-105; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2286-2302`  
**Evidence.** inventory legacy-admits @deepseek-ai/dsh-hmr at line 435; builtin factories omit HMR; manager requires concrete dsh_boot_hmr::Hmr at line 2287.

### PAM-D2 — Truthful overridden row result (high, residual)

**Reproduction.** Use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:937-946`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1010-1068`  
**Evidence.** set_plugin_enabled writes/reloads/emits/returns without rereading row state; no ChangeApplication::Overridden assignment in manager.

### PAM-D3 — Management bundle protection (high, residual)

**Reproduction.** Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager or hmr. Oracle refuses management-required before persistence; Rust persists removal.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1291-1317`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:983-1008`  
**Evidence.** set_bundle_enabled has no management-required refusal and directly persists bundle removal; protected_plugins is used only for row read-only/listing and set_plugin_enabled.

### PAM-D4 — Enable-time platform/compatibility/bundle-patch validation (high, residual)

**Reproduction.** Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. Oracle refuses before persistence; Rust can persist then fail/restart.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1278-1289`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:223-270,983-1008`  
**Evidence.** persist_bundle_selection checks only readability/presence of dsh.bundle.patch before writing selection; no pre-write platform/compatibility/composed-row validation.

### PAM-D5 — Plugin-contributed settings/configuration visibility (high, residual)

**Reproduction.** Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. GPUI composition has no generic ledger population, so the contribution is invisible.

**Oracle reference.** `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-95`  
**Candidate reference.** `rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510`  
**Evidence.** GPUI starts ConfigLedger::default at line 485 and hard-codes four official item/card mappings; generic ConfigLedgerSource exists in the crate but is not used by dsh-gpui.

### PAM-D6 — Startup-only/no-HMR package-resolution publication (medium, residual)

**Reproduction.** In a startup-only profile enable a bundle. Oracle refreshes package resolution before reload; Rust only validates composition, and PAM-D1 makes production effectively no-HMR.

**Oracle reference.** `packages/boot/plugin-manager/src/index.ts:1326-1349`  
**Candidate reference.** `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1976-2015,2303-2313`  
**Evidence.** apply_reload either invokes HMR or validates composed rows; pluginPackages is used for inventory metadata but no refresh_packages/publishAndReload equivalent exists.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Aggregate result: `result.json`.

## Artifact guide

- `acquire-and-run.sh`
- `binary-verification.json`
- `build-manifest-copy.json`
- `commands.txt`
- `evidence.md`
- `file-drift.json`
- `finalize.py`
- `generate_static.py`
- `mechanical-grep.txt`
- `pass-fail-matrix.json`
- `result.json`
- `runtime-lock-status.txt`
- `runtime-runner.err`
- `runtime-runner.out`
- `runtime_validate.py`
- `static-analysis.json`
