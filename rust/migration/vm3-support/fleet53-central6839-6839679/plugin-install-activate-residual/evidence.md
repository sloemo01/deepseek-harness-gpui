# plugin-install-activate-residual — fleet53 validation

Status: **fail**. Exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f`; TypeScript oracle `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

This is a fresh exact-candidate revalidation, not a fleet45 copy. The decisive manager file changed substantially since fleet45 (`manager.rs` blob `ca9b7a77...` -> `4a2276f6...`; 732 diff lines), especially removal lifecycle. `operations.rs` and `git_transport.rs` are byte-identical to fleet45; `inventory.rs` changed but still legacy-admits HMR. Fleet46/fleet47/fleet48 evidence was treated as stale because it predates the central remediation merge.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f`, `built_at=2026-11-29T10:56:56.692688+00:00`, build exit 0.
- Verified before any contemplated launch: `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59,119,360; `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59,335,328. Both hashes/sizes match the manifest. File mtimes and the manifest mtime metadata are recorded in `freshness-runtime.log`; content identity is hash-exact.
- Runtime measurement was **not performed**. `/tmp/dsh53-runtime-lock` was continuously owned by other lanes at the checks (`commands-goal-plan-permission-residual` pid 96307, then `memory-payload-node-attribution` pid 4442, then `workspace-relaunch-autoselect-rpc` pid 49318). The lock was never acquired or stolen. There is no launch time or screenshot time.
- Transparency note: one accidental one-shot `dsh --version` probe was run before lock review, printed `0.2.3-alpha.2`, and was immediately excluded from evidence. No install, GUI, measurement, or persistence runtime claim depends on it.

## Pass/fail matrix

| Surface | Result | Evidence/defect |
|---|---|---|
| binary manifest candidate/hash freshness | pass | manifest exact candidate; sha256 and sizes match; mtime values recorded, with manifest/copy mtime metadata differing by minutes but identical content hash |
| runtime GUI/relaunch persistence | blocked-not-run | /tmp/dsh53-runtime-lock continuously owned by other lanes; no lock stolen, no measurement process tree launched, no screenshot |
| Discover tab composition | fail | PIM-001 residual |
| install progress/log events | fail | PIM-002 residual |
| install cancellation state machine | fail | PIM-003 residual |
| git/tarball install target resolution | fail | PIM-004 residual |
| registry inspection classification | fail | PIM-005 residual |
| removal stop-profile/bundle-in-use guards | changed-partial-pass | PIM-006 core guards now implemented |
| post-remove/no-HMR package publication | fail | PIM-006 changed but still open through publication gap; overlaps PAM-D6 |
| version-list registry selection/classification | fail | PIM-007 residual |
| update target precheck | fail | PIM-008 residual |
| update progress/recovery | fail | PIM-009 residual; restore partial improvement |
| Git spec-host preflight | fail | PIM-010 residual |
| live HMR activation | fail | PAM-D1 residual |
| truthful overridden row result | fail | PAM-D2 residual |
| management bundle protection | fail | PAM-D3 residual |
| enable-time validation before persistence | fail | PAM-D4 residual |
| plugin-contributed settings visibility | fail | PAM-D5 residual |
| startup-only package publication | fail | PAM-D6 residual |
| install enabled=false activation persistence | fail | PIM-011 newly identified |
| bundle selection persistence write | static-pass | manager.rs:223-270 atomically writes selected bundle list under lock before apply_reload; relaunch unverified |
| row enablement persistent patch write | static-pass | manager.rs:1010-1068 invokes write_plugin_enabled; patch.rs validation/atomic write excerpts recorded; relaunch unverified |

## Defect revalidation

### PIM-001 — Discover tab composition (critical; residual)

- Oracle: `packages/client/ui-plugin-market/src/client/index.ts:35-60`.
- Candidate: `rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:13-36`.
- Evidence: exact-commit grep for dsh-client-ui-plugin-market/PluginMarketMount in rust/apps/dsh-gpui is empty; market crate contains the contribution but is never composed.
- Reproduction: Open the GPUI Plugins page and enumerate tabs. Discover cannot be present because dsh-gpui neither depends on nor mounts the native plugin-market crate.

### PIM-002 — Install log stream and oracle-shaped registry attempt/progress events (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1238`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1088-1091,1130-1141,1906`.
- Evidence: PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only at its declaration; operation_options leaves on_output None.
- Reproduction: Start any requestId install and subscribe to plugin-manager/install-state plus plugin-manager/install-log. Rust emits only initial installing/cancelling state; no per-registry attempt metadata and no output chunks.

### PIM-003 — Cancellation state machine (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1092-1099,1317-1334`.
- Evidence: applying is initialized false and no assignment to true exists; cancel_install is synchronous and only cancellation.cancel() then returns Cancelled.
- Reproduction: Cancel during post-pnpm apply: TooLate is unreachable because applying is never assigned true. Cancel during pnpm: cancel_install returns before process exit/file restoration instead of awaiting the install result.

### PIM-004 — Git/tarball install target resolution (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1205; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034`.
- Evidence: manager uses options.expected or registry/path parsed name, then dependencies.keys().last(); operations only validates an exact target when caller supplied expected.
- Reproduction: With zzz-existing alphabetically last, install Git/tarball package aaa-plugin without an internal expected hint. Rust still falls back to zzz-existing as the result bundle/target instead of requiring exactly one before/after dependency delta.

### PIM-005 — Registry inspection classification (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:663-674,897-925`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-978`.
- Evidence: transport errors are dropped by continue; nonzero/malformed outcomes collapse to NotFound/unknown without oracle classification; bundle uses pointer presence rather than non-null object facts.
- Reproduction: Configure an unreachable primary registry and inspect a package. Rust reports not-found/no registry names rather than network with accurate attempt reasons.

### PIM-006 — Removal lifecycle guards and post-remove reload/publication (critical; changed)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1156-1187,1326-1349`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1359-1480`.
- Evidence: major partial fix: StopProfile at 1401-1414, BundleInUse at 1427-1435, and second apply_reload at 1459-1464; residual gap: apply_reload lacks refreshPackages/pluginPackages.refresh.
- Reproduction: The fleet45 stop-profile and bundle-in-use reproductions are now implemented, but a startup-only removal still does not refresh/publish pluginPackages before reload, so package-resolution state remains stale in the overlapping no-HMR path.

### PIM-007 — listVersions registry selection/classification (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:692-724,883-925`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1523-1644`.
- Evidence: installed_from is written at install but never consulted in list_versions; detail lookup errors break the loop and still return Listed.
- Reproduction: Install from a custom registry then call listVersions without explicit registry: Rust asks configured defaults, not original registry. Make one detail read fail: Rust returns a truncated successful list.

### PIM-008 — Registry update target precheck (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:763-766,853-875`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1686-1788`.
- Evidence: only semver/Git-pin shape is validated before mutation; no registry existence, bundle declaration, or compatibility check occurs before remove_bundle.
- Reproduction: Under HMR update to a nonexistent or non-bundle newer version. Oracle fails at step=check before removal; Rust removes the installed bundle before the install path can discover the target problem.

### PIM-009 — Update progress/recovery semantics (critical; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:746-807`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908`.
- Evidence: PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at declaration; restore-on-failure was added but progress events and Git reachability precheck remain absent.
- Reproduction: Update a Git bundle while its host is unreachable: oracle refuses before removal; Rust has no host precheck. Subscribe to update-state: no Rust events exist.

### PIM-010 — Git spec-host preflight (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1000-1046`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1070-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:1-95`.
- Evidence: git_transport exists but manager neither imports nor invokes choose_git_transport/checks before pnpm add.
- Reproduction: Install a GitHub spec while github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and diagnostics; Rust proceeds directly to pnpm.

### PAM-D1 — Live HMR activation (high; residual)

- Oracle: `packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366`.
- Candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:95-104; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2286-2302`.
- Evidence: inventory still legacy-admits @deepseek-ai/dsh-hmr; builtin factories omit HMR; plugin manager requires concrete dsh_boot_hmr::Hmr.
- Reproduction: Launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled. Production still activates @deepseek-ai/dsh-hmr as a legacy admission and no native Hmr service is registered, so the manager behaves as no-HMR.

### PAM-D2 — Truthful overridden row result (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:937-946`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1010-1068`.
- Evidence: set_plugin_enabled writes/reloads/emits/returns without rereading row state; no ChangeApplication::Overridden assignment in manager.
- Reproduction: Use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.

### PAM-D3 — Management bundle protection (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:983-1008`.
- Evidence: set_bundle_enabled has no management-required refusal and directly persists bundle removal; protected_plugins is used only for row read-only/listing and set_plugin_enabled.
- Reproduction: Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager or hmr. Oracle refuses; Rust persists removal.

### PAM-D4 — Enable-time platform/compatibility/bundle-patch validation (high; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1278-1289`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:223-270,983-1008`.
- Evidence: persist_bundle_selection checks only readability/presence of dsh.bundle.patch before writing selection; no pre-write platform/compatibility/composed-row validation.
- Reproduction: Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. Oracle refuses before persistence; Rust can persist then fail/restart.

### PAM-D5 — Plugin-contributed settings/configuration visibility (high; residual)

- Oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-95`.
- Candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510`.
- Evidence: the app starts ConfigLedger::default and hard-codes four official item/card mappings; generic ConfigLedgerSource exists in the crate but no implementation/use is wired into dsh-gpui.
- Reproduction: Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. GPUI composition has no generic ledger population, so the contribution is invisible.

### PAM-D6 — Startup-only/no-HMR package-resolution publication (medium; residual)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1326-1349`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1976-2015,2303-2313`.
- Evidence: apply_reload either invokes HMR or validates composed rows; pluginPackages is used for inventory metadata but no refresh_packages/publishAndReload equivalent exists.
- Reproduction: In a startup-only profile enable a bundle. Oracle refreshes package resolution before reload; Rust only validates composition, and D1 makes production effectively no-HMR.

### PIM-011 — Install enabled=false is ignored by service-layer autoactivation (high; new)

- Oracle: `packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238`.
- Candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1118,1208-1218; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096`.
- Evidence: newly identified in this lane (latent in fleet45 rather than a new regression): manager never sets activate_new_bundles=false, while operations default None means autoactivation and reconcile_activation writes bundles.
- Reproduction: Call pluginManager/installBundle with options.enabled=false for a valid bundle. The oracle leaves it unselected because its service suppresses CLI autoactivation; Rust leaves activate_new_bundles at the default, so run_plugin_command selects the new dependency before the manager reaches its enabled conditional.

## Mechanical notes

- `file-drift.txt` records exact blob drift from fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` to this candidate.
- `manager-key-excerpts.txt` contains numbered exact-candidate excerpts for install/cancel/target/registry/remove/update/enable/HMR seams.
- `market-composition-grep.txt`, `install-progress-cancel-grep.txt`, `hmr-composition-grep.txt`, `config-ledger-grep.txt`, `persistence-excerpts.txt`, and `activation-autoenable-excerpts.txt` are the machine-checkable source comparisons.
- `oracle-excerpts.txt` contains the corresponding numbered oracle excerpts.
- Static persistence inspection passes only the narrow write paths: bundle selection is written under the profile lock (`manager.rs:223-270`) and row enablement reaches the validated atomic patch writer (`manager.rs:1010-1068`, `patch.rs` excerpt). Actual relaunch persistence remains unverified because runtime was blocked.
- No binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts. Temporary files are confined to `/tmp/dsh53-plugin-static` and `/tmp/dsh53-plugin-runtime`.

Generated: `2026-11-29T11:06:50Z`.
