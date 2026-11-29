# fleet55 plugin-install-activate-residual evidence

Generated: 2026-11-29T12:28:59.304320Z

Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/plugin-install-activate-residual`

## Verdict

**FAIL — 18 residual defects.** The exact post-fleet54 plugin-manager change is narrow and partially positive for bundle eligibility: `RustOfficialCatalog.optional_bundles()` now includes shipped `OPTIONAL_BUNDLES`, fixing that side of oracle Plugins eligibility. But it chains `ON_DEMAND_BUNDLES` into the same wire `optional` set, which contradicts the oracle and is tracked as PIM-012. The change does not repair any of the other 17 operation/composition defects below. Runtime endpoint validation is blocked by the shared serialization lock; no process was launched while another lane owned it. Static evidence is exact-object evidence and decisive.

## Freshness, timestamps, and runtime serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`, copied to `build-manifest-copy.json`.
- Manifest built at `2026-11-29T12:16:25.255056+00:00`, build exit `0`, source worktree `/Users/devin/dsh-central-baea` HEAD `973e20525b92dc7cd03d9f693c4dac30531dc9eb`.
- Static binary verification at `2026-11-29T12:18:12.988296Z`.
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size `60532864`, manifest mtime `2026-11-29T12:16:25.071842+00:00`, match `true`.
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size `60422256`, manifest mtime `2026-11-29T12:16:25.150272+00:00`, match `true`.
- Binary launch time: none. Interaction/screenshot time: none. Runtime remained blocked by `/tmp/dsh55-runtime-lock`; see `runtime-lock-status.txt`.
- The lane never stole the lock and terminated its own waiting acquisition shell before finalization. No `dsh`, `dsh-gpui`, or app process was launched by this lane.

## Exact-source method

Candidate evidence uses `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path` and `git grep ... 973e20525b92dc7cd03d9f693c4dac30531dc9eb -- path`; the mutable parent checkout was not used as candidate evidence. Oracle evidence uses exact `git show HEAD:path` in `/Users/devin/repos/deepseek-harness` at oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Commands are in `COMMANDS_AND_TIMESTAMPS.txt` and `commands.txt`; numbered excerpts are under `excerpts/`.

## fleet54-to-candidate drift relevant to this lane

Changed files in the plugin validation surface: `rust/apps/dsh-gpui/Cargo.toml` (unrelated ui-core/user-questions deps), `rust/apps/dsh/src/desktop_remote.rs`, `rust/apps/dsh/src/runtime_boot.rs`, `rust/crates/boot/app-boot/src/units/u093a/factories.rs` (live model-provider config support), and `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs`. The manager logic delta is the optional-bundle catalog chain plus a unit test. `operations.rs`, `patch.rs`, `git_transport.rs`, `inventory.rs`, `profile_plugins.rs`, GPUI `plugin_manager.rs`, `config_ledger.rs`, and `market_integration.rs` are byte-identical to fleet54. See `file-drift.json`, `fleet54-to-candidate-diffstat.txt`, and `fleet54-to-candidate-plugin.diff`.

## Mechanical exact-source facts

- GPUI market dependency absent: **defect present** — `git grep` for `dsh-client-ui-plugin-market|PluginMarket|plugin_market` under `rust/apps/dsh-gpui` exits 1.
- GPUI tab vector never populated: **defect present** — `tabs: Vec::new()` at plugin_manager.rs:486; only read at 2170.
- Install log event never emitted: **defect present** — only declaration at manager.rs:1906; no `on_output` anywhere in manager.rs.
- Applying never becomes true: **defect present** — `applying: false` at 1097; no true assignment.
- Update state never emitted: **defect present** — only declaration at manager.rs:1908.
- Git transport not invoked: **defect present** — helper exists only in git_transport.rs/export.
- No Overridden result: **defect present** — zero `ChangeApplication::Overridden` occurrences.
- No management guard in bundle write: **defect present** — set_bundle_enabled writes selection directly.
- No pre-write platform/compatibility validation: **defect present** — persist_bundle_selection checks only patch readability/presence.
- No package refresh/publication: **defect present** — no `refreshPackages`/`.refresh()` equivalent in manager.rs.

## Pass/fail matrix with oracle refs

| Case | Surface | Status | fleet45 overlap | Oracle ref | Candidate ref |
|---|---|---|---|---|---|
| PIM-001 | Discover tab composition after enabling Custom plugin indexes | fail | stale | packages/experimental/plugin-market-bundle/cordis.patch.yml:5-10; packages/client/ui-plugin-market/src/client/index.ts:55-57; packages/experimental/plugin-market-bundle/README.md:27,37 | rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:485-486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16 |
| PIM-002 | Install log stream and oracle-shaped registry attempt/progress events | fail | stale | packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1238 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1088-1091,1130-1141,1906 |
| PIM-003 | Cancellation state machine | fail | stale | packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1092-1099,1317-1334 |
| PIM-004 | Git/tarball install target resolution | fail | stale | packages/boot/plugin-manager/src/index.ts:1081-1090 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1205; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034 |
| PIM-005 | Registry inspection classification | fail | stale | packages/boot/plugin-manager/src/index.ts:663-674,897-925 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-978 |
| PIM-006 | Removal lifecycle guards and post-remove reload/publication | fail | residual | packages/boot/plugin-manager/src/index.ts:1156-1187,1326-1349 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1359-1480 |
| PIM-007 | listVersions registry selection/classification | fail | stale | packages/boot/plugin-manager/src/index.ts:692-724,883-925 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1487-1644 |
| PIM-008 | Registry update target precheck | fail | stale | packages/boot/plugin-manager/src/index.ts:763-766,853-875 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1686-1788 |
| PIM-009 | Update progress/recovery semantics | fail | stale | packages/boot/plugin-manager/src/index.ts:746-807 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908 |
| PIM-010 | Git spec-host preflight | fail | stale | packages/boot/plugin-manager/src/index.ts:1000-1046 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1070-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:1-95 |
| PIM-011 | Install enabled=false is ignored by service-layer autoactivation | fail | new | packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1118,1208-1218; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096 |
| PAM-D1 | Live HMR activation | fail | stale | packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366 | rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:96-105; rust/apps/dsh/src/runtime_boot.rs:445-470; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2280-2303 |
| PAM-D2 | Truthful overridden row result | fail | stale | packages/boot/plugin-manager/src/index.ts:937-946 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1011-1068 |
| PAM-D3 | Management bundle protection | fail | stale | packages/boot/plugin-manager/src/index.ts:1291-1317 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:984-1008 |
| PAM-D4 | Enable-time platform/compatibility/bundle-patch validation | fail | stale | packages/boot/plugin-manager/src/index.ts:1278-1289 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:226-270,984-1008 |
| PAM-D5 | Plugin-contributed settings/configuration visibility | fail | stale | packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-95 | rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510 |
| PAM-D6 | Startup-only/no-HMR package-resolution publication | fail | stale | packages/boot/plugin-manager/src/index.ts:1326-1349 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1976-2015,2303-2318 |

| PIM-012 | On-demand bundles are misreported as optional after the eligibility fix | fail | stale | packages/boot/plugin-manager/src/index.ts:525-533; packages/util/official-bundles/src/bundles.ts:58-82 | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:591-599,2094-2099; rust/crates/util/official-bundles/src/units/u072b/mod.rs:84-104 |

Positive/static rows are in `pass-fail-matrix.json`; the most important is `PLUGIN-OPTIONAL-ELIGIBILITY` = pass-static-partial/changed.

## Defect reproductions and exact revalidation evidence

### PIM-001 — Discover tab composition after enabling Custom plugin indexes (critical)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/experimental/plugin-market-bundle/cordis.patch.yml:5-10; packages/client/ui-plugin-market/src/client/index.ts:55-57; packages/experimental/plugin-market-bundle/README.md:27,37`.
- Candidate ref: `rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:485-486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16`.
- Reproduction: Install/enable the official Custom plugin indexes bundle (the oracle experimental plugin-market bundle), then open GPUI Plugins. Oracle inserts pluginMarket host service plus ui-plugin-market browser row and shows Installed/Discover. In the exact candidate dsh-gpui has no ui-plugin-market dependency and its tab vector is initialized empty and never mutated, so Discover cannot appear even when the bundle row is enabled.
- Exact revalidation: Re-verified at 973e2052: git grep for dsh-client-ui-plugin-market/PluginMarket/plugin_market under rust/apps/dsh-gpui exits 1; gpui plugin_manager.rs object is byte-identical to fleet54/fleet53/fleet45; tabs Vec::new() at line 486 has only a read at line 2170 and no mutation. Cargo.toml changed only for unrelated ui-core/user-questions dependencies.

### PIM-002 — Install log stream and oracle-shaped registry attempt/progress events (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1238`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1088-1091,1130-1141,1906`.
- Reproduction: Start any requestId install and subscribe to plugin-manager/install-state plus plugin-manager/install-log. Rust emits only initial installing/cancelling state; no per-registry attempt metadata and no output chunks.
- Exact revalidation: Re-verified at 973e2052: PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only in its declaration at manager.rs:1906; operation_options at 211-220 has no on_output and the string on_output is absent from manager.rs. Install-state is emitted only at 1089/1330 without oracle attempt objects.

### PIM-003 — Cancellation state machine (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1092-1099,1317-1334`.
- Reproduction: Cancel during post-pnpm apply: TooLate is unreachable because applying is never assigned true. Cancel during pnpm: cancel_install returns before process exit/file restoration instead of awaiting the install result.
- Exact revalidation: Re-verified at 973e2052: applying:false at manager.rs:1097; no applying:true/assignment exists. cancel_install is synchronous pub fn at 1317 and immediately returns Cancelled/TooLate/NotRunning rather than awaiting control.result as oracle index.ts:1139-1147 does.

### PIM-004 — Git/tarball install target resolution (critical)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1081-1090`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1205; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034`.
- Reproduction: With zzz-existing alphabetically last, install Git/tarball package aaa-plugin without an internal expected hint. Rust still falls back to zzz-existing as the result bundle/target instead of requiring exactly one before/after dependency delta.
- Exact revalidation: Re-verified at 973e2052: manager.rs:1200 still falls back to dependencies.keys().last(); operations.rs validates options.expected only at 945/1026 and has no unconditional exactly-one dependency-delta check equivalent to oracle index.ts:1087-1090.

### PIM-005 — Registry inspection classification (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:663-674,897-925`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-978`.
- Reproduction: Configure an unreachable primary registry and inspect a package. Rust reports not-found/no registry names rather than network with accurate attempt reasons.
- Exact revalidation: Re-verified at 973e2052: inspect transport errors are discarded with continue at manager.rs:929; terminal classification remains not-found with reason "no registry names" at 976. Oracle classifies not-found/network/unknown at index.ts:897-925.

### PIM-006 — Removal lifecycle guards and post-remove reload/publication (critical)

- Classification: `residual`; fleet45 overlap: `residual`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1156-1187,1326-1349`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1359-1480`.
- Reproduction: The fleet45 stop-profile and bundle-in-use reproductions are implemented, but startup-only removal still does not refresh/publish pluginPackages before reload, so package-resolution state remains stale in the overlapping no-HMR path.
- Exact revalidation: Re-verified at 973e2052: stop-profile and bundle-in-use guards remain in remove_bundle, but manager.rs has no refreshPackages/refresh_packages/pluginPackages.refresh equivalent; apply_reload at 356-379 only reconciles HMR or validates composed rows.

### PIM-007 — listVersions registry selection/classification (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:692-724,883-925`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1487-1644`.
- Reproduction: Install from a custom registry then call listVersions without explicit registry: Rust asks configured defaults, not original registry. Make one detail read fail: Rust returns a truncated successful list.
- Exact revalidation: Re-verified at 973e2052: installed_from is written at 1234/1455 but never read in list_versions (1487-1644); detail lookup failure breaks at 1603 and list still returns Listed rather than failing/classifying as oracle index.ts:688-724.

### PIM-008 — Registry update target precheck (critical)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:763-766,853-875`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1686-1788`.
- Reproduction: Under HMR update to a nonexistent or non-bundle newer version. Oracle fails at step=check before removal; Rust removes the installed bundle before the install path can discover the target problem.
- Exact revalidation: Re-verified at 973e2052: update path before self.remove_bundle at 1788 contains no registry inspect/view or bundle declaration precheck; oracle emits check-step failures before mutation at index.ts:755,784 and preflights target data at 853-875.

### PIM-009 — Update progress/recovery semantics (critical)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:746-807`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908`.
- Reproduction: Update a Git bundle while its host is unreachable: oracle refuses before removal; Rust has no host precheck. Subscribe to update-state: no Rust events exist.
- Exact revalidation: Re-verified at 973e2052: PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at declaration line 1908; no emit sites. No Git reachability precheck exists in the update path, unlike oracle index.ts:746-807.

### PIM-010 — Git spec-host preflight (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1000-1046`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1070-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:1-95`.
- Reproduction: Install a GitHub spec while github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and diagnostics; Rust proceeds directly to pnpm.
- Exact revalidation: Re-verified at 973e2052: choose_git_transport exists only in git_transport.rs/module export; no manager.rs or operations.rs invocation. Oracle invokes checkGithubConnection at index.ts:1006 and chooseGitTransport at 1029 before pnpm.

### PIM-011 — Install enabled=false is ignored by service-layer autoactivation (high)

- Classification: `residual`; fleet45 overlap: `new`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1118,1208-1218; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096`.
- Reproduction: Call pluginManager/installBundle with options.enabled=false for a valid bundle. Oracle leaves it unselected because service-run pnpm suppresses CLI autoactivation; Rust leaves activate_new_bundles at the default, so run_plugin_command selects the new dependency before the manager reaches its enabled conditional.
- Exact revalidation: Re-verified at 973e2052: install path never sets activate_new_bundles=false; the only assignment remains removal-only at manager.rs:1442. operations.rs:1079 autoactivates unless Some(false), while oracle service pnpm always passes activateNewBundles:false at index.ts:1234.

### PAM-D1 — Live HMR activation (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366`.
- Candidate ref: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:96-105; rust/apps/dsh/src/runtime_boot.rs:445-470; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2280-2303`.
- Reproduction: Launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled. Production still activates @deepseek-ai/dsh-hmr as a legacy admission and no native Hmr service is registered, so the manager behaves as no-HMR.
- Exact revalidation: Re-verified at 973e2052: inventory.rs:435 still legacy-admits @deepseek-ai/dsh-hmr; register_builtin_factories in app-boot mod.rs:96-105 does not register an HMR native factory; runtime_boot registers plugin-manager but no HMR factory. Manager still looks for concrete dsh_boot_hmr::Hmr at 2288, so production uses NoHmr.

### PAM-D2 — Truthful overridden row result (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:937-946`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1011-1068`.
- Reproduction: Use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.
- Exact revalidation: Re-verified at 973e2052: ChangeApplication::Overridden has zero occurrences in manager.rs; set_plugin_enabled writes/reloads/emits/returns without rereading row state, unlike oracle index.ts:937-946.

### PAM-D3 — Management bundle protection (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1291-1317`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:984-1008`.
- Reproduction: Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager or hmr. Oracle refuses management-required before persistence; Rust persists removal.
- Exact revalidation: Re-verified at 973e2052: set_bundle_enabled at 984-1008 contains no ManagementRequired/protectsManager refusal before persistence; oracle refuses at index.ts:1292.

### PAM-D4 — Enable-time platform/compatibility/bundle-patch validation (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1278-1289`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:226-270,984-1008`.
- Reproduction: Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. Oracle refuses before persistence; Rust can persist then fail/restart.
- Exact revalidation: Re-verified at 973e2052: persist_bundle_selection at 226-270 checks only readability/presence of bundle patch; no pre-write assert_bundle_platform/evaluate_plugin_compatibility/composed-row validation equivalent to oracle index.ts:1278-1289.

### PAM-D5 — Plugin-contributed settings/configuration visibility (high)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-95`.
- Candidate ref: `rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510`.
- Reproduction: Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. GPUI composition has no generic ledger population, so the contribution is invisible.
- Exact revalidation: Re-verified at 973e2052: GPUI plugin_manager.rs is byte-identical to fleet54/fleet45; ConfigLedger::default at 485, no ConfigLedgerSource use, and hard-coded rebuild_official_items mappings remain. Generic plugin-contributed settings visibility is absent.

### PAM-D6 — Startup-only/no-HMR package-resolution publication (medium)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:1326-1349`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1976-2015,2303-2318`.
- Reproduction: In a startup-only profile enable a bundle. Oracle refreshes package resolution before reload; Rust only validates composition, and PAM-D1 makes production effectively no-HMR.
- Exact revalidation: Re-verified at 973e2052: manager.rs contains no refresh_packages/publishAndReload implementation or call; apply_reload at 356-379 either invokes HMR or validates composed rows, and PAM-D1 makes production effectively no-HMR.

### PIM-012 — On-demand bundles are misreported as optional after the eligibility fix (medium)

- Classification: `residual`; fleet45 overlap: `stale`.
- Oracle ref: `packages/boot/plugin-manager/src/index.ts:525-533; packages/util/official-bundles/src/bundles.ts:58-82`.
- Candidate ref: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:591-599,2094-2099; rust/crates/util/official-bundles/src/units/u072b/mod.rs:84-104`.
- Reproduction: Call pluginManager/listBundles on an installation carrying the official catalog. For @deepseek-ai/dsh-subagent-claude-code or @deepseek-ai/dsh-subagent-codex, oracle readBundles computes optional solely from OPTIONAL_BUNDLES and therefore returns optional:false while official/installTarget come from OFFICIAL_ON_DEMAND_CATALOG. Exact candidate RustOfficialCatalog.optional_bundles() chains ON_DEMAND_BUNDLES into the same set used for the wire optional boolean, so both on-demand rows are incorrectly optional:true. The shipped OPTIONAL_BUNDLES side is fixed, but the on-demand side remains oracle-incompatible.
- Exact revalidation: Re-verified at 973e2052: manager.rs:594 assigns the wire optional field directly from config.optional_bundles; lines 2094-2099 populate that set with OPTIONAL_BUNDLES chained with ON_DEMAND_BUNDLES. Oracle index.ts:529 uses only OPTIONAL_BUNDLES and uses the separate catalog at 531-533 for offered/installTarget metadata.

## Positive revalidation

- `PLUGIN-OPTIONAL-ELIGIBILITY`: **pass-static-partial / changed**. Exact parsed arrays match oracle and shipped OPTIONAL_BUNDLES are fixed, but ON_DEMAND_BUNDLES remain incorrectly chained into the wire optional set (PIM-012); see `optional-bundle-eligibility.json` and `excerpts/optional-on-demand-classification-comparison.txt`. Candidate refs `rust/crates/util/official-bundles/src/units/u072b/mod.rs:84-104` and `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2094-2099`; oracle refs `packages/util/official-bundles/src/bundles.ts:58-82`, `packages/boot/plugin-manager/README.md:70`.
- Durable bundle selection writes and row patch writes remain statically present; see pass/fail matrix.

## Artifact index

- `COMMANDS_AND_TIMESTAMPS.txt`
- `acquire-and-run.sh`
- `binary-verification.json`
- `build-manifest-copy.json`
- `commands.txt`
- `defects.json`
- `evidence.md`
- `file-drift.json`
- `fleet54-to-candidate-diffstat.txt`
- `fleet54-to-candidate-plugin.diff`
- `generate_static.py`
- `mechanical-grep.txt`
- `optional-bundle-eligibility.json`
- `pass-fail-matrix.json`
- `result.json`
- `runtime-lock-status.txt`
- `runtime-lock-waiting-terminated.txt`
- `runtime-runner.err`
- `runtime-runner.out`
- `runtime_validate.py`
- `static-analysis.json`
- `structured-output.json`
- `runtime-lock-status.txt`
- `runtime-lock-waiting-terminated.txt`
- `COMMANDS_AND_TIMESTAMPS.txt`
- `market-crate-consumers.txt`
- `fleet54-to-candidate-diffstat.txt`
- `excerpts/`: exact candidate and oracle source excerpts with original line numbers.

## Runtime lock note

No runtime endpoint process launched: /tmp/dsh55-runtime-lock remained owned by other fleet55 lanes throughout the validation window. Owners observed in order: bash-jobs-lifecycle-residual pid=40072 at 12:17:04Z; workspace-relaunch-autoselect-rpc pid=77843 at 12:23:46Z; right-sidebar-start-cards-residual pid=9801 at 12:25:19Z; memory-payload-node-attribution pid=37017 at 12:26:09Z. This lane never stole the lock and terminated its own waiting acquisition shell before finalization.
