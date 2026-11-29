# fleet50 plugin-install-activate-residual evidence

- Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (verified with `git rev-parse`).
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness`.
- Validation mode: static oracle comparison only. Runtime was blocked because `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at 08:43:03Z, 08:44:29Z, 08:47:47Z, and final 08:50:18Z UTC; no stale binary was used, no process launched, no screenshot claimed.
- Product source was not edited; no commit/push/PR/branch switch; no cargo build/test/dependency install; no runtime lock acquired.

## Verdict

**Fail.** Fifteen of the sixteen fleet45 defects remain residual. PIM-006 is fixed for its removal-guard/post-remove reconciliation reproduction. Two additional high-confidence oracle mismatches were found in activation persistence/repeated install handling. Open defect count: 17.

## Fixed fleet45 overlap

### PIM-006 — removal lifecycle guards and post-remove reconciliation (fixed, with bounded overlap note)
- Candidate `manager.rs:1401-1414` now refuses `stop-profile` for startup-only running bundles; `manager.rs:1427-1436` refuses `bundle-in-use`; `manager.rs:1459-1464` reconciles again after `pnpm remove`. The method holds one write lock and calls `run_profile_pnpm` directly, avoiding nested lock acquisition.
- The remaining startup-only package-resolution publication aspect is not counted twice; it remains open as PAM-D6.

## Residual/new defects

### PIM-001 — Discover tab composition (critical; residual)
- Oracle: `packages/client/ui-plugin-market/src/client/index.ts:31-58`
- Candidate: `rust/apps/dsh-gpui/Cargo.toml:12-95; rust/apps/dsh-gpui/src/plugin_manager.rs; mechanical-grep.txt first query`
- Evidence: Exact-tree grep over rust/apps/dsh-gpui and rust/crates/client/ui-plugin-manager finds no dsh-client-ui-plugin-market, DiscoverView, or DiscoverController. The market crate exists elsewhere in the workspace but is absent from dsh-gpui/Cargo.toml.
- Reproduction: Open the GPUI Plugins page and enumerate the tab contributions. The oracle contributes id `discover` into `plugins.tab`; the GPUI application has no dependency on or reference to the native market crate, so no Discover tab can be composed.

### PIM-002 — install log stream and oracle-shaped registry attempt/progress events (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:982-984,1039-1046,1104-1105,1223-1258`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1087-1101,1130-1171,1906-1908; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:89-113`
- Evidence: PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only at its declaration in the manager. operation_options leaves on_output None. install_bundle emits only phase=installing before the loop and never announces per-attempt or applying progress.
- Reproduction: Start an install with requestId and subscribe to plugin-manager/install-state and plugin-manager/install-log. No per-registry attempt objects, applying phase, log chunks, or terminal exit-code chunk are emitted.

### PIM-003 — cancellation state machine (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1148; rust type contract rust/crates/boot/plugin-manager/src/units/u094c/types.rs:583-590`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:108-112,1092-1101,1316-1335`
- Evidence: InstallControl.applying is initialized false and exact grep finds no assignment to true. cancel_install emits cancelling, calls cancellation.cancel(), and immediately returns PluginInstallCancellation::Cancelled.
- Reproduction: Cancel during post-pnpm activation: the oracle answers too-late, but applying is never set true. Cancel during pnpm: the oracle waits for process exit/restoration before answering cancelled; Rust sets a flag and returns Cancelled immediately.

### PIM-004 — Git/tarball install target resolution (critical; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1174-1207; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034`
- Evidence: The oracle diffs before/after dependencies and refuses unless exactly one target changed. The candidate has no equivalent exactly-one inference in install_bundle; it falls back to the last BTreeMap key when expected and parsed names are absent.
- Reproduction: With an existing dependency zzz-existing, install a Git or tarball package aaa-plugin without an internal expected hint. The Rust fallback chooses dependencies.keys().last(), so zzz-existing can be misidentified as the installed bundle.

### PIM-005 — registry inspection classification (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:663-674,897-925; inspectionOf lines 147-155`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:841-899,902-979`
- Evidence: `let Ok(answer) = answer else { continue }` discards transport errors without recording an attempt; every nonzero exit is labeled NotFound; malformed JSON returns a generic no-package unknown without the oracle attempt ledger. Path inspection uses pointer("/dsh/bundle").is_some() rather than requiring an object.
- Reproduction: Inspect a package through an unreachable primary registry or a registry returning malformed output. Transport/parse outcomes are dropped or collapsed instead of producing network/unknown attempt reasons. Inspect a local package with dsh.bundle=null; Rust treats presence as a bundle.

### PIM-007 — listVersions registry selection/classification (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:688-724,877-925`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1523-1644`
- Evidence: No registryFor/installed_from lookup exists before registry_plan. Detail lookup failure executes `break` and then returns Listed with the versions accumulated so far. Transport errors are skipped without attempt records.
- Reproduction: Install from a custom registry, then call listVersions without an explicit registry; the candidate asks configured defaults rather than the process-local installing registry. Make one exact-version detail read fail; the candidate silently truncates and still returns Listed.

### PIM-008 — registry update target precheck (critical; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:763-766,853-875`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1788`
- Evidence: update_bundle validates only semver ordering and Git-pin shape before mutation. It constructs name@version and calls remove_bundle; there is no pnpm-view existence/bundle/compatibility check before removal.
- Reproduction: Under HMR, update to a nonexistent, non-bundle, or incompatible newer registry version. The oracle fails at step=check before removal; Rust proceeds to remove the installed bundle and only discovers the problem during installation.

### PIM-009 — update progress/recovery semantics (critical; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:746-807,829-851`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908`
- Evidence: PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at its declaration. No gitHostUnreachable/checkGitConnection call exists. The recovery path lacks the oracle result.stage==enable removal step and passes options.registry rather than previousRegistry into the restore install.
- Reproduction: Subscribe to plugin-manager/update-state during an update; no events exist. Update a Git bundle whose host is unreachable under HMR; Rust removes the old bundle first. Make the target install but fail activation; Rust does not remove that target before restoring, and restore uses the caller registry rather than installedFrom.

### PIM-010 — Git spec-host preflight and transport selection (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1034`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1115-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:52`
- Evidence: choose_git_transport exists in u094a but is neither imported nor invoked by u094b/manager.rs; exact grep finds no checkGithubConnection/checkGitConnection call in the manager.
- Reproduction: Install a GitHub spec while github.com is unreachable. The oracle stops before pnpm with failedAt=spec-host and streams the bounded check diagnostic; Rust proceeds directly to pnpm add. An HTTP(S) Git spec on another host is likewise never probed for SSH-only access.

### PAM-D1 — live HMR activation (high; residual)
- Oracle: `packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366`
- Candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2286-2301; rust/apps/dsh/src/runtime_boot.rs:1047-1056; mechanical-grep.txt HmrPlugin query`
- Evidence: Central remediation added a concrete Hmr facade lookup and a native Hmr implementation, which is real progress. But @deepseek-ai/dsh-hmr remains an explicit legacy admission, runtime_boot registers only plugin-manager native factories here, and exact grep finds HmrPlugin mounted only in its own test. No production native HMR factory/mount exists; a legacy JS service would not satisfy ctx.get::<dsh_boot_hmr::Hmr>.
- Reproduction: Launch a standard profile and call setBundleEnabled or setPluginEnabled. The oracle returns applied after hmr.reconcileProfile; the production Rust composition still cannot supply a native Hmr service to the native manager, so changes are restart-required/no-HMR.

### PAM-D2 — truthful overridden row result (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:937-946`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1010-1068; mechanical-grep.txt ChangeApplication::Overridden query`
- Evidence: set_plugin_enabled writes, applies, emits, and returns without rereading list_plugins. ChangeApplication::Overridden appears only in tools presentation, never assigned by the manager.
- Reproduction: Use a higher-priority layer forcing the opposite row state and call setPluginEnabled. The oracle rereads the row and can return application=overridden; Rust never does.

### PAM-D3 — management bundle protection (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:223-266,983-1008`
- Evidence: Row-level set_plugin_enabled rejects ManagementRequired, but persist_bundle_selection/set_bundle_enabled contain no protectsManager/management-required refusal before removing the bundle selection.
- Reproduction: Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager, hmr, or the owner row. The oracle refuses management-required before persistence; Rust persists removal.

### PAM-D4 — enable-time platform/compatibility/bundle-patch validation before persistence (high; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1299`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:223-266,352-379,983-1008`
- Evidence: persist_bundle_selection checks only manifest readability and presence of dsh.bundle.patch before write_profile_bundles. assert_bundle_platform/evaluate_plugin_compatibility/bundle row validation are absent from that pre-write path.
- Reproduction: Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. The oracle validates platform, compatibility, and composed rows before writing; Rust writes the selection first and may only fail later during post-write composition validation.

### PAM-D5 — plugin-contributed settings/configuration visibility (high; residual)
- Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-98; packages/client/ui-plugin-manager/src/client/index.ts:107-108`
- Candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:480-555,777-827; rust/crates/client/ui-plugin-manager/src/units/u153a/config_ledger.rs:46-98`
- Evidence: The GPUI surface starts with ConfigLedger::default and rebuild_official_items assigns only ledger.items for four hard-coded official cards. Exact grep finds no ledger.bundles, ledger.rows, or ledger.sections assignment in rust/apps/dsh-gpui/src/plugin_manager.rs.
- Reproduction: Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. The oracle ledger exposes those slots to the page; the GPUI app never populates the generic ledger, so the contribution is invisible.

### PAM-D6 — startup-only/no-HMR package-resolution publication (medium; residual)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1326-1349`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379; rust/crates/boot/app-boot/src/units/u093d/service.rs:255-261`
- Evidence: PluginPackages.refresh exists, but exact grep finds no refresh call in manager.rs. apply_reload either calls HMR or composed_profile_rows; because PAM-D1 leaves production effectively no-HMR, this gap is user-visible.
- Reproduction: In a startup-only profile enable or remove a bundle. The oracle refreshes pluginPackages resolution before reload when safe; Rust only validates composed rows and never refreshes the package-resolution publication.

### PIM-011 — install enabled:false / disabled-update activation persistence (high; new)
- Oracle: `packages/boot/plugin-manager/src/index.ts:1223-1238 (runPnpm passes activateNewBundles: false), 1110-1117`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1115-1117,1208-1213,1441-1443; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:1079-1084`
- Evidence: PackageOperationOptions.activate_new_bundles defaults to None and run_profile_pnpm auto-reconciles whenever it is not Some(false). install_bundle never sets it false; only remove_bundle does. reconcile_activation writes the new bundle into the profile selection at operations.rs:770-783.
- Reproduction: Call installBundle with enabled=false for a bundle that declares a patch. The oracle installs the dependency without selecting the bundle. The Rust operation auto-activates every newly installed bundle before the manager reaches its enabled=false branch. The same unwanted selection occurs when updating a currently disabled bundle.
- Note: Newly identified in this lane; the underlying operations file is byte-identical to fleet45, so this was probably an unreported pre-existing mismatch rather than a central regression.

### PIM-012 — HMR repeated-install refusal (medium; new)
- Oracle: `packages/boot/plugin-manager/src/index.ts:988-993`
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1076-1083; mechanical-grep.txt AlreadyInstalled query`
- Evidence: install_bundle prechecks only empty/dash/invalid spec. Exact grep finds AlreadyInstalled only in inspect and type/tool presentation, never in install_bundle.
- Reproduction: With HMR active, install a package/spec that is already present in the profile. The oracle refuses with already-installed so replacement goes through update; the candidate performs no equivalent preflight and can treat a repeated install as a successful enable/no-op.
- Note: Newly identified in this lane; not one of the fleet45 sixteen.

## Static persistence passes

- Bundle selection persistence: `manager.rs:249-263` writes the updated bundle list through `write_profile_bundles` before reload; static pass, runtime relaunch unverified.
- Row enablement persistence: `manager.rs:1038-1057` calls `write_plugin_enabled`; `patch.rs:342-439` composes the correct edit, validates the rewritten YAML, and atomically writes it; static pass, runtime relaunch unverified.
- Registry plan primitive: `registry.rs:44-98` implements normalization, requested-first ordering, private-registry isolation, and fallback ordering; static pass. Higher-level uses remain defective as PIM-005/PIM-007/PIM-008.

## Mechanical freshness/drift

`file-drift.json` compares fleet45 and exact-candidate file hashes. `manager.rs`, `inventory.rs`, and `Cargo.toml` changed; `operations.rs`, GPUI plugin_manager.rs, and the native page view are byte-identical to fleet45. This explains why the removal lifecycle changed while UI/market and operation-level mismatches mostly remain.

## Artifact index

- `result.json`
- `commands.log`
- `runtime-freshness.log`
- `mechanical-grep.txt`
- `candidate-manager-excerpts.txt`
- `candidate-operations-excerpts.txt`
- `candidate-integration-excerpts.txt`
- `oracle-excerpts.txt`
- `file-drift.json`

No binaries, node_modules, isolated-home payload caches, extraction trees, target dirs, or large runtime state were copied here.
