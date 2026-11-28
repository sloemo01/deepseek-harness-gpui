# UI Settings and More parity matrix

Support inventory for the Rust/GPUI rewrite. It is read-only analysis of the TypeScript oracle in `/Users/devin/repos/deepseek-harness`; it does not implement or alter production code.

## Artifacts

- `matrix.json` — machine-readable screen/control inventory for More surfaces, Settings shell/sections, nested panels, dynamic extension points, edge states, and verified non-facts.
- `validate_matrix.py` — self-contained structural/evidence validator. It checks JSON shape, duplicate ids, evidence path existence, and whether cited symbols or stable tokens appear in the referenced TypeScript source.

## Scope boundaries

The migration ownership report states that all implementation scopes are already owned, so this lane intentionally contains only validation/support data. The existing target baseline in `rust/migration/fusion/more-settings-parity.json` says `rust/apps/dsh-gpui/src/main.rs` has no More or Settings entry points wired into the root. This matrix is therefore a parity target, not a diff claim.

## Key distinctions to preserve in GPUI

1. **Several different “More” surfaces exist.** Do not collapse them:
   - sidebar panel-list overflow (`ui-sidebar/src/client/SidebarRoot.tsx`, `PanelMoreMenu` line 120);
   - conversation view-tab overflow (`ui-conversation/src/client/skeleton/ConversationSession.tsx`, `ViewsMoreMenu` line 28);
   - conversation session-header action menu (`ConversationSession.tsx`, `contextMenu.button` line 217);
   - right-sidebar Guide more card (`ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx`, `GuideMoreMenu` line 101);
   - account/signed-out footer menu (`ui-settings-account/src/client/AccountMenu.tsx`, signed-out label at line 67);
   - automation list/detail action menus (`ui-schedule/src/client/TaskManagerPage.tsx` line 277 and `TaskDetail.tsx` line 337);
   - Plugins Experimental plugins More subpage (`ui-plugin-manager/src/client/PluginManagerPage.tsx`, lines 1638 and 1658).
2. **Settings is capability- and composition-driven.** Navigation rows come from the `settings.section` factory slot and General rows from `settings.general.item`. `SettingsRoot.tsx` line 111 renders the active factory view; line 60 falls back to the first row if a contribution disappears. Do not encode a static final list as the only possible composition.
3. **Plugins is a redirect, not a Settings page.** `ui-plugin-manager/src/client/PluginsSettingsLink.tsx` closes Settings and calls `openPlugins()` when selected.
4. **Context-menu target kinds are exact.** `ui-context-menu/src/client/registry.ts` filters by exact `kind`; workspace actions registered for `session` must not be assumed to appear in the `sessionHeader` More menu.
5. **Settings controls have important edge states.** The matrix records read-only/unavailable/loading/error/conflict/saving states, destructive confirmations, focus restoration, toasts that survive Settings closure, responsive layout, and platform/remote-access conditionals.

## Method and evidence policy

Facts marked `verified` were read directly from TypeScript source. The matrix includes exact package paths and line-level symbols where available. Some line numbers can drift if the oracle checkout changes; use symbols as the durable citation and lines as checkout-local locators. Statements in `inferences` are explicitly labelled and should not be treated as oracle facts.

The inventory intentionally cannot enumerate every future plugin-provided settings form. It captures shipped core contributors and the extension machinery through which additional dynamic forms appear.

## Validation

Run from this directory:

```sh
python3 validate_matrix.py
```

The script is intentionally lightweight: it performs no build, no typecheck, and no repository mutation.
