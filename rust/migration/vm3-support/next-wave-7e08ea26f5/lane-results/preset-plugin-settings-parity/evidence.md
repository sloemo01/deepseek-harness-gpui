# Focused oracle evidence

## Oracle facts used

- Plugin settings link registration: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:176-181` — `settings.section`, id `plugins`, order 15, injects `openPlugins`.
- Navigation inversion: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/PluginsSettingsLink.tsx:21-27` — effect calls `close()` then `openPlugins()` and renders `null`.
- Plugin main panel and slots: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:133-156` — global `main` key `plugins`, navigation store, and root-scoped list/keyed slots.
- Plugin settings entry is inside that same main-panel registration: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:176-181`.
- Sidebar registration order 0: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:184-190`.
- Plugin refresh toast overlay: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:125-132`.
- Plugin event subscriptions: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:120-124` — changed/install-log/install-state/update-state/connection reset.
- Plugin manager controller: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/manager-store.ts:673`; append log at 1040; install at 1289; recovery after 1313; approval retry at 1392.
- Oracle plugin React structure: `PluginManagerPage.tsx` — `PackageCard` line 570, `ItemDetail` 655, `RowDetail` 693, `InstallDialog` 1065, `ConfirmDialog` 1567, `PluginManagerPage` 1593.
- Agent preset settings registration: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:283-290` — order 20.
- Agent preset blank-session capture: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:259-279`.
- Agent preset seat/header/create-plugin registration: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:224-256`.
- Agent preset default write: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/settings-store.ts` — namespace `agent-preset-registry`, patch `{ selectedDefault: id }` around line 35.
- TS2RUST mechanical source inventory: `/Users/devin/dsh2-lane-preset-plugin-settings-parity/rust/migration/ts2rust/D07-presets-plugins-settings-integration/skeleton-index.json` records 8 sources, 34 JSX roots, including the full 1,968-line `PluginManagerPage.tsx` and 1,582-line `manager-store.ts`.

## Current-Rust facts before/after

Before the lane fix:

- `rust/apps/dsh-gpui/src/main.rs` baseline had no `mod plugin_manager`, no `PluginManagerSurface` mount, no `$events` listener, and treated `plugins` as a normal settings section.
- `rust/apps/dsh-gpui/src/plugin_manager.rs` existed but was orphaned and could not compile because `HostBridge::spawn_rpc_object` did not exist.
- `rust/apps/dsh-gpui/src/settings_integrations.rs` sent positional vectors for `agentPresets/*` and `settings/update`.
- `rust/crates/client/web/src/units/u143c/composition.rs` used Plugins order 30 rather than oracle 15.

After commit `2407901fab78d8a937668bf5ebd7d81fe2e2052e`:

- Object-shaped preset/settings calls: `rust/apps/dsh-gpui/src/settings_integrations.rs`.
- `$events` stream: `rust/apps/dsh-gpui/src/main.rs:666-740`.
- Object RPC helpers: `main.rs:745-784` and `main.rs:864+`.
- Blank-session sync: `main.rs:1177-1221`.
- Plugin surface construction: `main.rs:1339-1346`.
- Plugin event forwarding and preset settings reload: `main.rs:1533-1564`.
- Sidebar plugins refresh: `main.rs:2037-2041`.
- Settings navigation inversion: `main.rs:2116-2151`.
- Plugins main-panel mount: `main.rs:5744-5753`.
- Install outcome/pending-build handling: `rust/apps/dsh-gpui/src/plugin_manager.rs:190-224`.
- Correct static settings order: `rust/crates/client/web/src/units/u143c/composition.rs:526`.

## Mechanical conversion-loss conclusion

The mounted `plugin_manager.rs` is not a faithful conversion of the oracle `PluginManagerPage.tsx` tree or its CSS-module/layout/token inputs. It is hand-approximated GPUI. Per the new parity requirement, this remains a defect even though it is a production behavioral improvement over the absent baseline surface. The exact residual seam is to compose the existing `u153b` manager state/protocol logic and `u153a` GPUI chrome/integration contracts through the centrally owned slot/layout/module system rather than expanding this hand-written parallel surface.

Agent preset settings rendering uses `u154a`, whose README states it is a native GPUI port of the oracle presentation and locale/model/style inputs. The remaining preset conversion loss is integration-level: missing seat/header/create-plugin surfaces and no creator-draft action.
