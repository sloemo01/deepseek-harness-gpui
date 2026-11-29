# plugin-install-activate-residual validation evidence

- lane: `plugin-install-activate-residual`
- status: **fail**
- candidate: `c9ff5b7565c004d124b2c523119c712b01256938`
- oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- generated: `2026-11-29T10:15:15.668319Z`
- open defects: **17**

## Runtime freshness and serialization

- manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built_at `2026-11-29T09:59:45.796335+00:00`
- binary verification: `binary-verification.json`; both sha256 values and sizes match the manifest
- runtime probe: `blocked-not-run: runtime lock remained owned by other lanes until the probe deadline`
- GUI probe: `blocked-not-run: runtime lock remained owned by other lanes until the probe deadline`
- screenshots: `none captured`
- lock: `never acquired; owners observed: lane=double-escape-cancel-residual; pid=46584; acquired=2026-11-29T10:12:15.508808Z; lane=commands-catalog-residual; pid=44288; acquired=2026-11-29T10:12:35.991823Z; lane=choose-workspace-picker pid=54919 token=1795947141845646000; acquired=2026-11-29T10:12:36.968337Z; lane=stop-click-cancel-residual; pid=56916; acquired_at=2026-11-29T10:13:04.676758Z; lane=choose-workspace-picker pid=58167 token=1795947187076220000; acquired=2026-11-29T10:13:42.461284Z; lane=double-escape-cancel-residual; pid=64749; acquired=2026-11-29T10:14:12.759272Z`

## Fleet45 overlap classification

- fixed: 1 (`PIM-006`)
- residual: 15 (all other fleet45 defects)
- stale: 0
- new at this lane: 0; `PIM-011` and `PIM-012` were first surfaced in fleet50 and remain residual

`file-drift.json` mechanically shows the plugin-manager manager/operations/git-transport files, the GPUI plugin surface, and the app-boot HMR inventory/factory-root files are byte-identical from fleet50/fleet51 to exact c9ff5b75. The c9ff runtime resolution and tool-cordis changes do not touch the implicated plugin-manager semantics and add no HMR registration.

## Pass/fail matrix

| surface | result | evidence/defect |
|---|---|---|
| binary manifest candidate/hash freshness | pass | manifest candidate matches c9ff5b75; sha256 and sizes match both /Users/devin/dsh-fleet52-runtime binaries; built_at 2026-11-29T09:59:45.796335+00:00 |
| exact oracle/candidate static comparison | pass | all candidate citations extracted with git show/git grep at exact commit c9ff5b75; oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 |
| desktop pluginManager unary Remote namespace composition | pass | desktop.rs:179-193 obtains the booted manager; rust/apps/web/src/backend.rs:4871-4921 registers the fixed 15-method oracle namespace; desktop_remote.rs:41-80 maps positional arguments |
| plugin manager forwarded-event transport composition | pass | desktop.rs:365-371 mounts ApiRemotesPlugin; u010b/remote_events.rs:90-93 allowlists changed/install-log/install-state/update-state. Transport readiness does not close missing manager emissions. |
| registry plan primitive ordering/deduping | static-pass | u094c/registry.rs:38-98 implements requested-first, private-alone, public fallback ordering and normalization. Higher-level registry use remains defective in PIM-005/PIM-007/PIM-008. |
| removal lifecycle guards/post-remove reconciliation | static-pass-fixed | PIM-006 fixed for the fleet45 reproduction: stop-profile guard manager.rs:1401-1414, bundle-in-use guard 1427-1436, post-remove apply_reload 1459-1464. No-HMR package publication remains separately defective as PAM-D6. |
| bundle selection persistence write | static-pass-with-defect | manager.rs:226-265 updates the bundle list and write_profile_bundles persists it, but PAM-D3/PAM-D4 show semantic protection/validation is incomplete before writing. |
| row enablement persistent patch write | static-pass-with-defect | manager.rs:1038-1057 invokes write_plugin_enabled; patch.rs:347-439 validates then atomically writes. PAM-D2 leaves overridden reporting wrong. |
| Discover tab composition | fail | PIM-001 |
| install progress/log events | fail | PIM-002 |
| install cancellation state machine | fail | PIM-003 |
| git/tarball install target resolution | fail | PIM-004 |
| registry inspection classification | fail | PIM-005 |
| listVersions registry selection/classification | fail | PIM-007 |
| registry update target precheck | fail | PIM-008 |
| update progress/recovery semantics | fail | PIM-009 |
| Git spec-host preflight/transport selection | fail | PIM-010 |
| install enabled:false / disabled-update activation persistence | fail | PIM-011 |
| HMR repeated-install refusal | fail | PIM-012 |
| live HMR activation | fail | PAM-D1 |
| truthful overridden row result | fail | PAM-D2 |
| management bundle protection | fail | PAM-D3 |
| enable-time validation before persistence | fail | PAM-D4 |
| plugin-contributed settings/configuration visibility | fail | PAM-D5 |
| startup-only/no-HMR package-resolution publication | fail | PAM-D6 |
| runtime probe | blocked-not-run | lock_state=never acquired; owners observed: lane=double-escape-cancel-residual; pid=46584; acquired=2026-11-29T10:12:15.508808Z; lane=commands-catalog-residual; pid=44288; acquired=2026-11-29T10:12:35.991823Z; lane=choose-workspace-picker pid=54919 token=1795947141845646000; acquired=2026-11-29T10:12:36.968337Z; lane=stop-click-cancel-residual; pid=56916; acquired_at=2026-11-29T10:13:04.676758Z; lane=choose-workspace-picker pid=58167 token=1795947187076220000; acquired=2026-11-29T10:13:42.461284Z; lane=double-escape-cancel-residual; pid=64749; acquired=2026-11-29T10:14:12.759272Z; CLI=blocked-not-run: runtime lock remained owned by other lanes until the probe deadline; GUI=blocked-not-run: runtime lock remained owned by other lanes until the probe deadline; screenshots=none captured |

## Defects and reproduction steps

### PIM-001 — Discover tab composition (critical, residual)

- oracle: `packages/client/ui-plugin-market/src/client/index.ts:35-57`
- candidate: `rust/apps/dsh-gpui/Cargo.toml:40-42; rust/apps/dsh-gpui/src/plugin_manager.rs:417-423,486,2166-2171`
- reproduction: Open the GPUI Plugins page and enumerate tabs. The oracle contributes id discover into plugins.tab; the GPUI surface leaves its tabs vector empty and the application neither depends on nor references the native market crate.
- exact evidence: Exact-candidate counts are zero for dsh-client-ui-plugin-market, DiscoverView, and plugins.tab in the GPUI app. plugin_manager.rs initializes tabs: Vec::new() and passes that unchanged vector into PageInput.

### PIM-002 — install progress/log events (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:982-984,1039-1046,1223-1258`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1087-1091,1130-1141,1317-1335,1906-1908; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:91,1079-1095`
- reproduction: Start an install with requestId and subscribe to plugin-manager/install-state and plugin-manager/install-log. The candidate emits only initial installing and later cancelling; no per-registry attempt, applying phase, output chunks, or terminal exit-code chunk exist.
- exact evidence: PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only at its declaration, PLUGIN_MANAGER_UPDATE_STATE_EVENT only at its declaration, and manager.rs contains no on_output token. operation_options therefore leaves the operations callback None.

### PIM-003 — install cancellation state machine (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:108-110,1092-1101,1316-1335`
- reproduction: Cancel during post-pnpm activation: TooLate is unreachable because applying is never set true. Cancel during pnpm: the candidate returns Cancelled immediately instead of waiting for process settlement/restoration.
- exact evidence: Exact grep finds applying as a field, false initialization, and readback only; no applying: true assignment exists.

### PIM-004 — git/tarball install target resolution (critical, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1081-1090`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1207; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:945-971,1026-1034`
- reproduction: With zzz-existing alphabetically last, install git/tarball package aaa-plugin without an internal expected hint. The candidate can select zzz-existing rather than requiring exactly one before/after dependency delta.
- exact evidence: manager.rs falls back to dependencies.keys().last().cloned() at line 1200. operations.rs validates an expected package only when options.expected was supplied.

### PIM-005 — registry inspection classification (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:147-150,663-674,897-925`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:841-899,902-979`
- reproduction: Configure an unreachable primary registry or malformed pnpm view output and inspect a package. Transport/parse outcomes are dropped or collapsed to not-found. Inspect a local package with dsh.bundle=null; presence is treated as a bundle.
- exact evidence: `let Ok(answer) = answer else { continue }` discards transport errors at line 929; nonzero or malformed outcomes are not classified through the oracle attempt ledger; final output is always NotFound. Path inspection uses pointer("/dsh/bundle").is_some() at line 879 rather than requiring a non-null object.

### PIM-007 — listVersions registry selection/classification (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:688-724,877-925`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1523-1644`
- reproduction: Install from a custom registry then call listVersions without explicit registry. The candidate asks configured defaults rather than installed_from. Make one exact-version detail read fail; the candidate truncates and still returns Listed.
- exact evidence: No registryFor/installed_from lookup exists before registry_plan. Detail transport/parse failure executes break at lines 1603-1605 and then returns Listed at lines 1632-1638.

### PIM-008 — registry update target precheck (critical, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:727-766,853-875`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1788`
- reproduction: Under HMR update to a nonexistent, non-bundle, or incompatible newer registry version. The oracle fails at step=check before mutation; the candidate removes the installed bundle before installation discovers failure.
- exact evidence: After semver/Git shape validation the candidate constructs name@version and calls remove_bundle at line 1788. No registry existence, bundle declaration, or compatibility check runs before mutation.

### PIM-009 — update progress/recovery semantics (critical, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:746-807,829-851`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1756-1862,1908`
- reproduction: Subscribe to plugin-manager/update-state during an update; no events exist. Update a Git bundle with an unreachable host or make target enablement fail; the candidate lacks the oracle precheck, cleanup, and previous-registry restore.
- exact evidence: PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at declaration line 1908. There is no gitHostUnreachable call. The restore path passes options.registry at line 1844 rather than previousRegistry/installed_from and does not remove an enable-failed target before restore.

### PIM-010 — Git spec-host preflight/transport selection (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1000-1034`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1115-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:52-75`
- reproduction: Install a GitHub spec while github.com is unreachable. The oracle stops before pnpm with failedAt=spec-host and streams the bounded diagnostic; the candidate proceeds directly to pnpm add.
- exact evidence: choose_git_transport_with exists only in u094a; exact grep finds no manager import or invocation. The install loop builds pnpm add arguments at lines 1130-1141 without a preflight.

### PIM-011 — install enabled:false / disabled-update activation persistence (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1117,1208-1213,1441-1443; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:1079-1084`
- reproduction: Call installBundle with enabled=false for a bundle that declares a patch, or update a currently disabled bundle. The oracle installs without selecting the bundle. The candidate operation auto-activates newly installed bundles before the manager reaches its enabled=false branch.
- exact evidence: operation_options leaves activate_new_bundles None; install_bundle sets only cancellation/expected; only remove_bundle sets Some(false). run_profile_pnpm reconciles activation whenever the option is not Some(false). First reported as new in fleet50, still byte-identical and residual here.

### PIM-012 — HMR repeated-install refusal (medium, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:988-993`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1076-1083,873-907`
- reproduction: With HMR active, install a package/spec already present in the profile. The oracle refuses already-installed so replacement goes through update; the candidate performs no equivalent install_bundle preflight.
- exact evidence: install_bundle prechecks only empty/dash/invalid spec. AlreadyInstalled occurs only in inspect paths at lines 873-907. First reported as new in fleet50, still byte-identical and residual here.

### PAM-D1 — live HMR activation (high, residual)

- oracle: `packages/bundle/base/cordis.patch.yml:27-32; packages/boot/plugin-manager/src/index.ts:1357-1366`
- candidate: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:95-104; rust/apps/dsh/src/runtime_boot.rs:1056-1065; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2286-2302`
- reproduction: Launch a standard profile and call setBundleEnabled or setPluginEnabled. The oracle returns applied after hmr.reconcileProfile; production Rust composition still cannot supply a concrete native Hmr service to the native manager.
- exact evidence: @deepseek-ai/dsh-hmr remains an explicit legacy admission pending native factory implementation. Exact grep finds no Hmr token in register_builtin_factories, factories.rs, or runtime_boot.rs; HmrPlugin is mounted only in its own crate test.

### PAM-D2 — truthful overridden row result (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:936-946`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1010-1068`
- reproduction: Use a higher-priority layer forcing the opposite row state and call setPluginEnabled. The oracle rereads the row and can return application=overridden; the candidate never does.
- exact evidence: set_plugin_enabled writes, applies, emits, and returns without rereading list_plugins. Exact candidate manager has zero ChangeApplication::Overridden occurrences.

### PAM-D3 — management bundle protection (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1291-1317`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:226-265,983-1008`
- reproduction: Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager, hmr, or the owner row. The oracle refuses management-required before persistence; the candidate persists removal.
- exact evidence: Row-level set_plugin_enabled rejects ManagementRequired, but persist_bundle_selection/set_bundle_enabled contain no protectsManager equivalent or management-required refusal before removing bundle selection.

### PAM-D4 — enable-time validation before persistence (high, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1278-1299`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:226-265,983-1008`
- reproduction: Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. The oracle validates platform, compatibility, and composed rows before writing; the candidate writes the selection first and may only fail later during post-write composition validation.
- exact evidence: persist_bundle_selection checks only readable manifest and presence of dsh.bundle.patch before write_profile_bundles. Platform/compatibility/composed-row validation is not a pre-write gate.

### PAM-D5 — plugin-contributed settings/configuration visibility (high, residual)

- oracle: `packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88`
- candidate: `rust/apps/dsh-gpui/src/plugin_manager.rs:480-486,777-826,1406-1510`
- reproduction: Install/enable a bundle contributing plugins.item, plugins.bundle.config, plugins.row.config, or settings.section. The contribution is invisible in GPUI.
- exact evidence: GPUI initializes ConfigLedger::default, assigns only ledger.items with four hard-coded official entries, and renders only those hard-coded cards. Exact grep finds zero ledger.bundles/rows/sections assignments.

### PAM-D6 — startup-only/no-HMR package-resolution publication (medium, residual)

- oracle: `packages/boot/plugin-manager/src/index.ts:1326-1349`
- candidate: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,2303-2305; rust/crates/boot/app-boot/src/units/u093d/service.rs:249-261`
- reproduction: In a startup-only profile enable or remove a bundle. The oracle refreshes pluginPackages before reload where safe; the candidate only validates composition and reports restart-required.
- exact evidence: apply_reload either invokes HMR or validates composed rows. Exact grep finds no .refresh call in manager.rs; retrieval of pluginPackages at line 2305 is only inventory metadata projection. Because PAM-D1 leaves production effectively no-HMR, this gap is user-visible.

## Fixed overlap

- `PIM-006` removal lifecycle guards/post-remove reconciliation: The exact candidate now has the stop-profile guard at 1401-1414, the bundle-in-use guard at 1427-1436, and the post-remove apply_reload at 1459-1464. The separate no-HMR pluginPackages publication gap remains PAM-D6. Oracle `packages/boot/plugin-manager/src/index.ts:1156-1187`; candidate `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1401-1464`.

## Key artifact index

- `assemble_report.py`
- `binary-verification.json`
- `candidate-gpui-excerpts.txt`
- `candidate-integration-excerpts.txt`
- `candidate-manager-1-430.txt`
- `candidate-manager-1260-1935.txt`
- `candidate-manager-2200-2345.txt`
- `candidate-manager-780-985.txt`
- `candidate-manager-880-1260.txt`
- `candidate-operations-excerpts.txt`
- `candidate-patch-excerpt.txt`
- `commands.log`
- `desktop-remote.diff`
- `file-drift.json`
- `find-window.swift`
- `fleet45-to-candidate-relevant-diff-stat.txt`
- `hmr-remediation.diff`
- `macgui.py`
- `mechanical-grep.txt`
- `mechanical-semantic-grep.txt`
- `oracle-key-excerpts.txt`
- `oracle-removal-excerpt.txt`
- `oracle-update-excerpt.txt`
- `relevant-diff-stat.txt`
- `remote-surface-excerpts.txt`
- `runtime-actions.jsonl`
- `runtime-probe.exitcode`
- `runtime_probe.py`
- `static-analysis.json`
- `web-backend-plugin-excerpts.txt`
- `result.json`
- `evidence.md`

No product source was edited; no commit/push/PR/branch switch/cargo build/dependency install occurred. Temporary isolated runtime state under `/tmp/dsh52-plugin-install-activate-residual` is removed by the probe when it runs.
