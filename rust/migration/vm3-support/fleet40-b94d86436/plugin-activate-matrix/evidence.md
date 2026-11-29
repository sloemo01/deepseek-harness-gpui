# plugin-activate-matrix evidence

Lane: `plugin-activate-matrix`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
Evidence written: 2026-11-29T03:45Z  
Mode: static/mechanical oracle comparison only. Runtime validation is explicitly **not** claimed: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` did not exist at 03:37:39Z, 03:43:09Z, 03:44:03Z, or 03:45:02Z. The builder was observed running (`cargo build ... -p dsh -p dsh-gpui`, started 03:38:30Z), but no manifest or fresh binary existed when this static evidence was written. `binary_built_at` is therefore empty in `result.json`.

## Sources compared

Rust clone source was read directly from commit object `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` with `git show`/`git grep`, not from the stale parent checkout. The parent checkout is `57a22bc1c9747bb065bf72aa8a7435697f503641`, 1943 commits behind origin, and was not used as product evidence. Exact-commit copies are under `extracted-rust/` in this artifact directory.

TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness`, branch `master`, commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

Primary oracle references:

- `packages/boot/plugin-manager/src/index.ts`
- `packages/boot/plugin-manager/src/patch.ts`
- `packages/client/ui-plugin-manager/src/client/manager-store.ts`
- `packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx`
- `packages/client/ui-plugin-manager/src/client/config-ledger.ts`
- `packages/bundle/base/cordis.patch.yml`

## Mechanical parity matrix

| Surface | Static result | Evidence |
|---|---:|---|
| Bundle switch sends `pluginManager/setBundleEnabled` with `{name, enabled}` | pass (wire shape only) | Rust `rust/apps/dsh-gpui/src/plugin_manager.rs:1863-1875`; oracle `packages/client/ui-plugin-manager/src/client/manager-store.ts:826-836` |
| Row switch sends `pluginManager/setPluginEnabled` with `{entryId, enabled}` | pass (wire shape only) | Rust `rust/apps/dsh-gpui/src/plugin_manager.rs:1876-1887`; oracle `packages/client/ui-plugin-manager/src/client/manager-store.ts:868-873` |
| Bundle enablement persists selected bundle list before reload | partial/static pass | Rust `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:925-956`; oracle selection write `packages/boot/plugin-manager/src/index.ts:1294-1298` |
| Plugin row enablement persists through comment-preserving atomic patch write | pass/static, runtime unverified | Rust call `u094b/manager.rs:990-1009`; Rust editor validation/atomic write `u094c/patch.rs:422-438`; oracle `packages/boot/plugin-manager/src/patch.ts:25-77` |
| Live activation/deactivation through HMR | **fail** | defect D1 |
| truthful `overridden` outcome for row enablement | **fail** | defect D2 |
| protected management bundles cannot be disabled through Remote/API enforcement | **fail** | defect D3 |
| enable-time platform/compatibility/patch validation | **fail** | defect D4 |
| plugin-contributed settings/configuration visibility | **fail** | defect D5 |
| no-HMR runtime package-resolution publication | **fail** | defect D6 |
| relaunch persistence after actual process relaunch | blocked/unverified | requires fresh binary/manifest; no runtime evidence claimed |
| visual switch/settings presentation parity | blocked/unverified | requires fresh binary + oracle/Rust screenshots; no runtime evidence claimed |

## Defects

### D1 — Production HMR cannot be consumed by the Rust plugin manager, so lifecycle changes are not live-applied

Severity: high.  
Oracle behavior: the default base profile mounts `@deepseek-ai/dsh-hmr` (`packages/bundle/base/cordis.patch.yml:27-30`), and the oracle manager looks up the dynamic Cordis service with `this.ownerContext.get('hmr')` then calls `hmr.reconcileProfile(requiredIds)` (`packages/boot/plugin-manager/src/index.ts:1357-1366`). With HMR present, successful changes initialize as `application: 'applied'` (`index.ts:1390-1396`).

Rust evidence:

1. `@deepseek-ai/dsh-hmr` is still only legacy-admitted: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437` says it is a “first-party product compatibility admission pending native factory implementation”.
2. JS-provided services are republished as `Arc<JsServiceValue>` (`rust/crates/cordis/src/js_bridge/mod.rs:1379-1382`).
3. Rust service lookup is a concrete downcast (`rust/crates/cordis/src/lib.rs:137-149`): a `JsServiceValue` cannot downcast to `dsh_boot_hmr::units::u100a::Hmr`.
4. The production Rust manager requires exactly that concrete Rust type: `ctx.get::<dsh_boot_hmr::units::u100a::Hmr>` at `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2117-2133`.
5. No production registration of a native `HmrPlugin`/`@deepseek-ai/dsh-hmr` factory exists in the exact commit; `git grep` found only the crate, README/tests, and the typed consumer.

Consequence: even when the legacy HMR entry is active, the plugin manager behaves as if HMR were absent. Bundle/row activation and deactivation cannot be hot-applied through the oracle lifecycle and will be misclassified as startup-only (`restart-required`/`no-hmr`). This is central to the lane and is a static integration defect independent of GUI runtime evidence.

Reproduction for a fix lane: launch a profile containing the standard `hmr` entry, inspect/service-test `pluginManager.setBundleEnabled` or `setPluginEnabled`, and compare the returned `application`/running fiber state with the TypeScript oracle. Expected oracle: `applied` when HMR reconciliation succeeds. Rust static prediction: `restart-required` with `no-hmr` because the typed lookup misses the legacy service.

### D2 — `setPluginEnabled` never reports `overridden`

Severity: high for truthful lifecycle state.  
Oracle behavior: after writing the override and reloading, TypeScript rereads the row and returns `overridden` when the live enablement does not match the desired state under HMR (`packages/boot/plugin-manager/src/index.ts:937-946`, especially lines 943-945).

Rust evidence: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:990-1010` writes the patch, calls `apply_reload`, emits the change, and returns. There is no post-reload `list_plugins` comparison and no assignment of `ChangeApplication::Overridden`. Exact-commit `git grep` shows `ChangeApplication::Overridden` exists in types and tool copy but is never produced by `u094b/manager.rs`.

Consequence: a higher-priority layer (for example an agent preset) can leave the row in the opposite state while the Rust API/UI reports `applied` or `restart-required`, contradicting the oracle and hiding why activation/deactivation did not take effect.

### D3 — Protected management bundles are not enforced against disablement

Severity: high.  
Oracle behavior: `selectBundle` refuses to disable a management bundle with `management-required` (`packages/boot/plugin-manager/src/index.ts:1291-1293`). Protection is based on rows containing protected plugin modules or the manager owner entry (`index.ts:1308-1317`); protected package names are listed in `packages/util/official-bundles/src/plugin-manager.ts:8-18`.

Rust evidence: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:868-960` performs no equivalent refusal in `set_bundle_enabled`. The same file uses `protected_plugins` only for display/listing (`u094b/manager.rs:589-594`) and for row-level enablement (`u094b/manager.rs:976-981`), not for bundle disablement. Lines 925-947 directly remove the bundle from the persisted selection when asked.

Consequence: the UI may render a read-only switch, but any direct Remote caller or tool invocation can still disable a bundle containing plugin-manager/HMR/inventory/other protected modules. This can break the management plane after relaunch and violates oracle enforcement at the operation boundary.

### D4 — Enable-time platform, compatibility, and bundle-patch readability validation is missing

Severity: high/medium.  
Oracle behavior: before persisting bundle enablement, `selectBundle` verifies bundle metadata, platform compatibility, runtime-version compatibility, and that rows can be read (`packages/boot/plugin-manager/src/index.ts:1278-1289`).

Rust evidence: `rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:887-923` checks only that the target package manifest exists and has a `dsh.bundle.patch` key. It does not call `assert_bundle_platform`, does not call `evaluate_plugin_compatibility`, and does not load/compose the bundle rows before writing the selection at lines 936-947. Those compatibility helpers are used for display in `list_bundles` (`u094b/manager.rs:504-575`) but not enforced in the mutation.

Consequence: direct Remote callers can persist selection of unsupported-platform or incompatible bundles that the oracle refuses before writing. Malformed bundle patches can also be persisted before reload validation, leaving a broken profile selection that affects the next launch.

### D5 — Plugin-contributed settings/configuration visibility is not wired in the GPUI integration

Severity: high for settings visibility.  
Oracle behavior: `configLedgerSource` projects all four dynamic slots: `plugins.item`, `plugins.bundle.config`, `plugins.row.config`, and `settings.section` (`packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-88`). The page renders row/bundle configuration and `settings.section.view` contributions (`PluginManagerPage.tsx:731`, `854`, and the ledger use around `1645`).

Rust evidence:

1. `PluginManagerSurface` starts with `ConfigLedger::default()` (`rust/apps/dsh-gpui/src/plugin_manager.rs:485`).
2. The only ledger mutation in the integration is hard-coded official item construction: `rebuild_official_items` writes only `self.ledger.items` (`plugin_manager.rs:777-826`). Exact-commit grep found no assignment to `ledger.bundles`, `ledger.rows`, or `ledger.sections` in the app integration.
3. `render_config_slots` explicitly says it renders “the four official plugin configuration cards” and matches only the hard-coded subagent/web-search/agent-loop/shell IDs (`plugin_manager.rs:1406-1510`).
4. The migrated connector-account bundle configuration implementation exists (`rust/crates/client/ui-connector-account/src/units/u139c/client.rs:328-372`) but exact-commit grep found no `ConnectorAccount`/`ui_connector_account` reference in `rust/apps/dsh-gpui` or `rust/apps/dsh`; it is not mounted.
5. Although the underlying `u151a` page has `bundle_configs`, `row_configs`, and `settings_sections` fields and render paths (`rust/crates/client/ui-plugin-manager/src/units/u151a/page_view.rs:78-90`, `1508-1524`), the composition layer never populates them generically.

Consequence: settings/configuration registered by external or optional plugin bundles is invisible on the Plugins page. Rows do not become configurable through `plugins.row.config`, bundle detail pages omit `plugins.bundle.config`, and `settings.section` contributions are not shown. This is not merely visual similarity; a whole oracle extension surface is absent.

### D6 — Startup-only/no-HMR package-resolution publication is missing

Severity: medium.  
Oracle behavior: enabling a bundle uses `publishAndReload` (`packages/boot/plugin-manager/src/index.ts:955-959`). Without HMR, `publishAndReload` first calls `refreshPackages` (`index.ts:1347-1349`), which safely refreshes the runtime package resolution unless a deselected startup bundle still needs the old table (`index.ts:1326-1339`).

Rust evidence: `set_bundle_enabled` calls only `apply_reload` (`rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:950-956`). `apply_reload` either invokes the typed HMR facade or validates composed rows (`u094b/manager.rs:244-270`). There is no `pluginPackages` facade, no `refresh_packages` equivalent, and exact-commit grep found no such call in the manager.

Consequence: in startup-only profiles the Rust host does not publish the updated runtime package resolution where the oracle does. Because D1 already makes production behave as no-HMR, this missing compensation is on the actual path.

## Positive static parity notes

- The GPUI adapter forwards the correct mutation method names and argument keys for bundle and row switches (`plugin_manager.rs:1863-1887`).
- The reducer handles `applied`, `restart-required`, `overridden`, `failed`, and `cancelled` outcomes into the same notice kinds (`rust/crates/client/ui-plugin-manager/src/units/u153b/manager.rs:656-696`; oracle `manager-store.ts` applied handling around lines referenced there). This does not cure D2 because the host never produces `overridden`.
- Row switching is hidden unless the package is enabled and is disabled for busy/read-only rows (`u151a/page_view.rs:1121-1132`), matching the broad oracle rule (`PluginManagerPage.tsx:355-360`, `243-260`).
- Patch writing validates the generated YAML and uses atomic mode-0600 replacement (`u094c/patch.rs:422-438`), broadly matching the oracle atomic write (`patch.ts:76`).

## Runtime freshness / blocked surfaces

No screenshot, launch timestamp, binary hash, process relaunch result, or GUI-driving evidence is included because the fresh build manifest did not exist. The UI lock `/tmp/dsh40-ui-lock` was never acquired. No GUI process was launched. No cargo build/test was run by this lane.

Observed builder command (owned by another lane): `CARGO_TARGET_DIR=/tmp/dsh40-target cargo build --manifest-path /Users/devin/dsh40-central-build/rust/Cargo.toml --locked --release -p dsh -p dsh-gpui -j 4`, started 2026-11-29T03:38:30Z.

## Exact commands run by this lane

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/plugin-activate-matrix
cat /Users/devin/dsh-fleet40-runtime/build-manifest.json   # absent at each recorded check
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse origin/gpui-rust-rewrite
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui grep ... b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- <paths>
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>
grep/nl/sed over oracle files under /Users/devin/repos/deepseek-harness
ps aux | grep -E 'cargo|fleet40|dsh-gpui' | grep -v grep
```

No files outside this artifact directory were created or edited. No commits, pushes, branch switches, PRs, dependency installs, cargo builds, or broad test suites were performed.
