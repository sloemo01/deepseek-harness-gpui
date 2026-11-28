# Preset/plugin settings parity lane

Lane branch: `vm3rem2/preset-plugin-settings-parity`  
Lane worktree: `/Users/devin/dsh2-lane-preset-plugin-settings-parity`  
Commit: `2407901fab78d8a937668bf5ebd7d81fe2e2052e`  
Baseline: `7e08ea26f5`  
Status: **partial — isolated production fixes committed; material residual parity defects remain**

## Verification summary

The old register was partially stale for agent presets: the baseline already mounted `AgentPresetSectionController`/`AgentPresetSectionView` in Settings. It was not merely the static roster described by PPM-010. Concrete defects remained in transport shape, blank-session activation, missing preset surfaces, plugin navigation, plugin lifecycle mounting, and ordering.

Confirmed against the oracle:

- Oracle Plugins settings section is order 15 and closes Settings before opening the global `plugins` main panel: `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:176-181` and `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/PluginsSettingsLink.tsx:21-27`.
- Oracle agent-preset settings section is order 20: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:283-290`.
- Oracle `makeDefault` captures and syncs the retained blank session: `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:259-279`.
- Oracle agent-preset Remote methods are object-shaped through generated Typert arguments; the Rust gateway requires exactly one plain-object `args` object in `/Users/devin/dsh2-lane-preset-plugin-settings-parity/rust/crates/api/gateway/src/unary.rs`.
- The baseline Rust static manifest had Plugins at order 30; it is now 15 in `rust/crates/client/web/src/units/u143c/composition.rs:526`.
- The baseline GPUI shell did not compile or mount `src/plugin_manager.rs`; there was no `mod plugin_manager`, no plugin panel in `conversation()`, no `$events` websocket listener, and selecting Settings → Plugins behaved as a normal section rather than the oracle navigation inversion.

## Production fixes committed

Commit `2407901fab78d8a937668bf5ebd7d81fe2e2052e` changed four production files:

1. `rust/apps/dsh-gpui/src/settings_integrations.rs`
   - `agentPresets/list` now sends `{}` rather than `[]`.
   - `agentPresets/read` now sends `{ "agentPreset": id }`.
   - `agentPresets/select` now sends `{ "agent", "agentPreset" }`.
   - `settings/update` now sends `{ "ns", "patch", "expectedRevision?" }` through `rpc_local_object`.
2. `rust/apps/dsh-gpui/src/main.rs`
   - Added object-shaped Host RPC helpers at `main.rs:745-784` and `main.rs:864+`.
   - Added a `$events` multiplexed-websocket listener at `main.rs:666-740`, forwarding `plugin-manager/*` and `settings/document-updated` events.
   - Mounted `PluginManagerSurface` as an entity at `main.rs:1339-1346` and in the global plugins panel at `main.rs:5744-5753`.
   - Settings → Plugins now closes Settings, opens/selects the sidebar `plugins` panel, and refreshes it at `main.rs:2116-2151`.
   - Direct sidebar selection of `plugins` refreshes plugin state at `main.rs:2037-2041`.
   - Making a preset default now captures the active blank session and calls `agentPresets/select` after the default write at `main.rs:1177-1221`.
   - `settings/document-updated` for `agent-preset-registry` reloads the preset section at `main.rs:1540-1557`.
3. `rust/apps/dsh-gpui/src/plugin_manager.rs`
   - The previously orphaned lifecycle surface is compiled and mounted.
   - Install results now read `application`, preserve `pendingBuilds`, distinguish failure/cancel/restart/applied outcomes, clear the settled request, and refresh inventory at `plugin_manager.rs:190-224`.
4. `rust/crates/client/web/src/units/u143c/composition.rs`
   - Static settings manifest Plugins order corrected from 30 to oracle order 15 at `composition.rs:526`.

## Validation performed

Commands run in the lane worktree:

- `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/dsh2-preset-plugin-settings-parity-target cargo check -p dsh-gpui` — **passed**; see `cargo-check-final.log`.
- `cargo fmt --check` — **passed**; see empty `cargo-fmt-check.log`.
- `git diff --check` — **passed** before commit.
- `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/dsh2-preset-plugin-settings-parity-target cargo test -p dsh-client-web --lib` — **not a lane-code failure, but did not run**: compilation stops because baseline `rust/crates/client/web/src/webclient/app.rs` defines `mod tests` twice at generated lines 161 and 233. The same duplicate modules exist in baseline `7e08ea26f5`; see `cargo-test-client-web.log`.

The required target directory `/tmp/dsh2-preset-plugin-settings-parity-target` was deleted after validation. No broad full-repo build was run.

## Residual behavioral parity defects

These are deliberately not hidden by the committed partial fix:

1. **Plugin install inspection/checking flow is incomplete.** The mounted surface calls `pluginManager/installBundle` directly. The oracle first inspects the subject, presents package/registry/compatibility information, supports abortable checking, then asks for confirmation before installation. Exact oracle constructs: `useInstallComposition` and `InstallDialog` in `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx` (`InstallDialog` starts at line 1065) plus `PluginManagerController.startInstall` at `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/manager-store.ts:1289`.
2. **Plugin install progress/recovery is simplified.** The GPUI surface appends phase/text lines but does not implement the oracle's grouped job runs, attempts, unconfirmed/unknown recovery through `waitForInstall`, cancellation race retry, close-hide semantics, log paths, or hidden-install notices. Oracle: `appendLog` at `manager-store.ts:1040`, `reconcileInstall` around `manager-store.ts:1313`, cancellation flow after `manager-store.ts:1402`.
3. **Plugin detail/version/update UI is simplified.** The oracle has tabbed package/item/row detail navigation, detail sections/actions/badges, version metadata, update rollback status, config/activation slots, source metadata, registry detail reads, refresh toast, and plugin-navigation service. Relevant oracle registration and slot children are `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/index.ts:133-181`; `PackageCard`, `ItemDetail`, `RowDetail`, and `ConfirmDialog` begin at `PluginManagerPage.tsx:570`, `655`, `693`, and `1567`.
4. **Agent-preset seat/header/create-plugin surfaces remain absent from the GPUI shell.** Oracle registers `conversation.hero.agentPreset`, `conversation.session.header.actions` order -10, and `plugins.add.actions/create-plugin` at `/Users/devin/repos/deepseek-harness/packages/client/ui-agent-preset/src/client/index.ts:224-256`. `SectionActions.start_creator_draft` is still `None` in the GPUI integration.
5. **Other settings writes in `main.rs` still use the legacy positional transport.** Lane-scoped preset persistence was corrected through object-shaped `settings/update`; unrelated general/account/models transport migration was intentionally not broadened in this lane.

## Mechanical conversion-loss report required by the new parity rule

The plugin panel implementation mounted here is a hand-approximated GPUI surface (`rust/apps/dsh-gpui/src/plugin_manager.rs`), not a faithful mechanical reconstruction of the oracle React tree. This is a residual parity defect even though it restores real lifecycle behavior.

Exact comparison points:

- TS2RUST preserved 34 JSX roots and 1,968 lines of `PluginManagerPage.tsx` in `/Users/devin/dsh2-lane-preset-plugin-settings-parity/rust/migration/ts2rust/D07-presets-plugins-settings-integration/skeleton-index.json` and `components.generated.jsxmap`.
- Oracle structure/style inputs include `PluginManagerPage.tsx`, `PluginManagerPage.module.css`, `BundleDetailSection.tsx`, `ClientSyncNotice.tsx`, `PluginRefreshToast.tsx`, `PluginsPanelIcon.tsx`, `versions.tsx`, `locales.ts`, and `manager-store.ts` under `/Users/devin/repos/deepseek-harness/packages/client/ui-plugin-manager/src/client/`.
- The Rust codebase already contains closer conversion machinery in `rust/crates/client/ui-plugin-manager/src/units/u153a` (native notices/detail chrome/integration contracts) and `u153b` (manager state/protocol/install logic), but this lane did not rewire the GPUI panel through those units. Doing so requires the centrally owned slot/layout/module/composition seams described in `u153a/README.md`; duplicating those seams in this lane would violate the orchestrator boundary.
- Consequences of mechanical loss include missing keyed/list slots (`plugins.add.actions`, `plugins.tab`, `plugins.item`, `plugins.bundle.activation`, `plugins.bundle.config`, `plugins.row.config`, `plugins.detail.actions`, `plugins.detail.badge`, `plugins.detail.section`), missing refresh toast overlay, missing pluginNavigation service behavior, missing detail markdown/config rendering, simplified icons/artwork, and reduced use of the full locale catalog.
- Agent-preset presentation is closer because `u154a` explicitly ports `AgentPresetSection` JSX/model/style/copy, but the shell still lacks the seat/header/create-plugin integrations listed above; that is an integration parity defect rather than evidence that the oracle UI has been fully represented.

## Artifact files

- `cargo-check-final.log` — final passing focused check.
- `cargo-fmt-check.log` — final passing format check (empty because no diff).
- `cargo-test-client-web.log` — blocked test evidence.
- `evidence.md` — oracle/current-Rust comparison notes and exact references.
- `structured-output.json` — machine-readable lane result.
