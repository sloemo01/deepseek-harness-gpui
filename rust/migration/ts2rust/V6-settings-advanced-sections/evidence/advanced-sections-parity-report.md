# V6 settings advanced sections parity evidence

Scope: TypeScript/React oracle under `/Users/devin/repos/deepseek-harness/packages` versus the owned Rust/GPUI settings crates. The oracle source snapshots copied into this directory are the contract inputs; `before-*.txt` files capture the Rust state before this pass. Runtime screenshots were not produced in this narrow headless validation lane, so this report uses exact source, geometry, state, and integration-line evidence as permitted by the task.

## Reproduced mismatches and fixes

### Plugin manager production surface (`u151a`, not the unused parallel `u151b`)

Production composition imports `dsh_client_ui_plugin_manager::u151a` in `rust/apps/dsh-gpui/src/plugin_manager.rs`, so the exactness pass targeted `u151a`.

1. Detail-head geometry was lossy.
   - Oracle `.detailHead`: `gap: 12px; margin: 32px 0 0` (`oracle-PluginManagerPage.module.css.txt`, lines 1474-1481).
   - Oracle `.detailMain`: `gap: 8px; margin-top: 20px` (lines 1482-1490).
   - Oracle `.detailSections`: `gap: 32px; margin-top: 32px` (lines 1528-1534).
   - Before Rust had no dedicated head top margin/detail sections margin in `before-u151a-style.rs.txt` and nested sections directly in `before-u151a-page_view.rs.txt`.
   - Fixed Rust constants in `rust/crates/client/ui-plugin-manager/src/units/u151a/style.rs` lines 163 and 173: `HEAD_TOP_MARGIN = 32.0`, `SECTIONS_TOP_MARGIN = 32.0`; section title/count metrics remain exact at lines 175-179.
   - Fixed production rendering in `rust/crates/client/ui-plugin-manager/src/units/u151a/page_view.rs`: detail head margin at lines 1199-1212; package detail main margin at lines 1438-1440; row detail sections margin at lines 2177-2184.

2. Back crumb icon/ink/hover did not match.
   - Oracle `.crumb`: inline flex, `gap: 6px`, tertiary ink, `font-size: 12.5px`, zero padding; hover becomes primary ink; `.crumbIcon` rotates 90 degrees (`oracle-PluginManagerPage.module.css.txt` lines 1444-1473).
   - Before Rust used a standalone `chevron-left-outline` icon treatment (`before-u151a-page_view.rs.txt` around line 1050).
   - Fixed Rust uses the bundled `chevron-down-outline` SVG rotated +90 degrees, 16px, tertiary ink, 6px gap, 12.5px font, and hover-to-primary in `page_view.rs` lines 1166-1184. Browser `font: inherit` has no explicit numeric line-height in the oracle; Rust uses the closest explicit 15px line box at line 1181, the single documented lossy platform normalization.

3. Oracle button sizes/treatment were flattened into one 32px add-button shape.
   - Oracle primitive: medium 36x14px padding/14px font/22px line; small 28x10px padding/12px font/18px line; disabled opacity 0.4; 4px icon-text gap (`oracle-Button.module.css.txt` lines 1-49).
   - Oracle destructive treatment: outline danger uses error ink, 30% error border, 8% error hover; primary danger rebinds fill/hover to error (`oracle-PluginManagerPage.module.css.txt` lines 648-656 and 1411-1414).
   - Fixed Rust now implements `ButtonSize::{Small, Medium, Add}` and `ButtonTone::{Normal, Danger}` in `page_view.rs` lines 218-230 and exact geometry/color branching in lines 232-309. Disabled controls receive opacity 0.4 only for actually disabled controls at lines 303-308.
   - Toolbar refresh/add now include their `refresh-outline`/`plus-outline` glyphs (`page_view.rs` lines 1678-1719), retry uses small outline treatment (line 2042), and uninstall/update detail actions use small buttons with refresh/trash glyphs. Confirm-cancel is medium outline and confirm-uninstall is medium primary-danger (`page_view.rs` lines 2387-2410).

4. Detail failure/read-only states were missing.
   - Fixed package metadata errors (`page_view.rs` line 1477), item metadata errors (line 975), row metadata errors (lines 2159-2169), row runtime diagnostic rendering (lines 2171-2176), and package read-only reasons after the description block. These states use the existing localized copy keys rather than hardcoded text.

5. Detail typography and layout now follow the oracle.
   - Detail title 20/28 medium, description 14/22 secondary, machine name 12/18 tertiary; constants are in `style.rs` lines 165-179 and consumed in package/item/row detail renderers.
   - Title rows use wrapping/tag layout matching the oracle's flexible title/tag row rather than the prior rigid composition.

### Account section

1. The signed-in account-info destination was reproduced as a 36px-high ghost control even though the oracle renders an inline anchor.
   - Oracle JSX: `<a className={css.accountInfo} ...>{t('accountInfo')}<IconRightUpOutlineRegular size={12}/></a>` (`oracle-AccountSection.tsx.txt` lines 167-169).
   - Oracle CSS: inline-flex, centered, 2px gap, `flex: none`, primary ink, 13/22 text, no fixed height/padding/hover fill (`oracle-AccountSection.module.css.txt` line 217).
   - Before Rust used `control("account-information")`, whose shared control shape imposed 36px height, 58px min-width, 14px horizontal padding, 12px radius, 14/22 text, and hover behavior (`before-u152b-account.rs.txt`).
   - Fixed Rust in `rust/crates/client/ui-settings-account/src/units/u152b/account.rs` lines 518-542: a focusable inline row with 2px gap, 13/22 text, pointer cursor, no fixed height/min-width/padding/hover fill, click and Enter/Space activation, and the same external `usageUrl` command. The right-up icon remains 12px in the label constructed immediately above.

## Existing exact behavior verified in owned code

### Models section: populated/loading/error/empty plus mutation concurrency/readback

- Error posture is explicit and localized: `ModelsStatus::Error` renders `loadFailed` plus failure detail and a 36x14 medium retry control in `rust/crates/client/ui-settings-models/src/units/u150b/section.rs` lines 1186-1220.
- Loading/non-ready posture does not fabricate an empty catalog: before the first ready snapshot the section renders only title/intro and returns (`section.rs` around lines 1225-1249).
- Populated/addable/custom-empty conditions are independently derived from configured rows, namespace availability, protocol choices, and `llm-pi-ai` (`section.rs` lines 1250-1305). This preserves distinct absent-vs-empty behavior rather than collapsing them.
- Mutation shape is object/path based and revision fenced. `ProviderEditorHost::write_settings` accepts namespace, path operations, and `expected_revision` (`rust/crates/client/ui-settings-models/src/units/u150c/host.rs` lines 20-30). `WriteOperationsHost` maps host success to `Written`, `settings/conflict` to `Conflict`, and other failures to `Refused` (`host.rs` lines 63-83 and 107-128).
- Readback/concurrency is implemented in `rust/crates/client/ui-settings-models/src/units/u150c/editor.rs` around lines 795-845: writes pass `Some(expected_revision)`; on `Written`, the committed object is read back from the returned settings view and both `committed_original` and `expected_revision` are advanced; on conflict the mutation stops and localized conflict copy is shown. Credential removal is ordered before settings mutation and is marked removed so a later settings failure cannot imply restoration.

### Agent preset section

- Exact grid math is already concentrated in `rust/crates/client/ui-agent-preset/src/units/u154a/views.rs`: `style::section::columns(self.width)` determines columns at line 984, placeholder cells complete rows at lines 992-1004, and populated groups render those grids rather than a simplified list.
- Preset mutation/refusal state is visible rather than silently dropped: state error synchronization starts at lines 222-236 and section error rendering is at lines 1084-1087.
- The oracle source and CSS are preserved in `oracle-AgentPresetSection.tsx.txt` and `oracle-AgentPresetSection.module.css.txt` for line-by-line comparison.

### General/settings rows, host-release connector, compact behavior

- Host-release rows are implemented in `rust/crates/client/ui-settings-general/src/units/u158b/views.rs` lines 539-667, including unknown/service/page states and later/reload actions.
- Compact/narrow behavior is platform-sensitive exactly as the oracle requires: `uses_compact_panel` is at line 683; compact layout branches cover navigation, panel geometry, padding, modal fullness, and centering at lines 816-1127. The regression test at lines 1217-1221 proves compact mode is Linux-only below 768px and not active on macOS/Windows narrow viewports.
- The oracle source and CSS snapshots are `oracle-GeneralSection.tsx.txt` and `oracle-GeneralSection.module.css.txt`.

### Theme rows and mutation/readback

- Theme stores are revision-guarded mirrors, so stale/duplicate readbacks cannot resurrect old settings: `AppearanceRowStore::sync` drops `revision <= current` in `rust/crates/client/ui-theme/src/units/u138b/settings_store.rs` lines 43-56; `FontRowStore::sync` does the same for font sizes/families around lines 95-108.
- Production persistence writes object-shaped path operations rather than flat whole-section replacement. `persist_theme_delta` emits one `set` op for `preference` and per-role font size/family paths (`rust/apps/dsh-gpui/src/main.rs` lines 5199-5226, copied in `chat-propagation-main-lines.txt`).

## Chat-affecting settings propagation verification

This verifies propagation beyond the settings display, using production integration lines as read-only evidence (the file is outside edit ownership and was not modified):

- `apply_theme_snapshot` maps persisted theme preference, text/code font families, content font size, and code font size into the global GPUI `Theme` (`main.rs` lines 5149-5166).
- Theme row changes call `persist_theme_delta`, update `theme_snapshot`, then call `apply_theme_snapshot` (`main.rs` lines 5229-5235).
- Locale selection updates the global `Catalog`, updates both theme rows, persists `locale.preference`, closes the popover, and notifies (`main.rs` lines 5187-5196).
- Chat/composer rendering reads global typography rather than stale defaults: composer uses `theme.typography.composer()` and `theme.typography.text_family` (`main.rs` lines 12685-12688); markdown/code rendering uses `typography.code_family` around line 13125; transcript/body text uses `typography.text_family` around line 13464.
- The exact integration excerpts are copied to `chat-propagation-main-lines.txt` in this evidence directory.

Conclusion: appearance/font-family/font-size/language changes propagate to global theme/catalog state consumed by chat rendering. There is no separate density setting in either the inspected oracle advanced sections or the Rust production surface; density-like behavior is represented by the exact compact/narrow geometry and typography settings above.

## Follow-up exactness addendum: add menu and spinner states

After the first evidence pass, two further production mismatches were reproduced against the oracle and fixed in the owned plugin-manager crate:

1. The toolbar had a single Add button and rendered `plugins.add.actions` contributions directly in the toolbar. The oracle instead uses a split primary/menu group: `addPlugin` opens installation directly, a 32px chevron segment toggles the menu, the menu is 320px wide/max viewport-minus-48px, rows are 72px high with 10px gaps and 6x12 padding, and slot contributions render inside that menu (`oracle-PluginManagerPage.tsx.txt` lines 80-111; `oracle-PluginManagerPage.module.css.txt` lines 616-640 and 230-248).
   - Rust now carries reducer-owned `add_menu_open` state (`u153b/state.rs` line 348), `ToggleAddMenu`/`CloseAddMenu` actions (`u153b/effects.rs` lines 19-20), and reducer semantics that close the menu before opening install (`u153b/manager.rs` lines 157-167).
   - The split geometry, separator, chevron, exact menu item metrics/copy, deferred menu surface, Escape/ArrowDown keyboard behavior, outside-click close, and slot placement are implemented in `u151a/page_view.rs` lines 1807-1975 and outside-click close at lines 2727-2737. The reducer ordering is tested at `u153b/tests.rs` lines 535-550.
   - During an install task the oracle collapses this to one `installViewTask` button; Rust keeps that branch unchanged in `page_view.rs` lines 2053-2068.

2. Busy/loading indicators were static filled 8px circles and the refresh icon did not change while refreshing. Oracle `StateDot` uses a 10px layout slot with centered 6px core for solid states, exact semantic colors, and a 14px default ongoing spinner whose 1.5s rotation/dash animations are phase-aligned; refresh uses that spinner at 13px (`oracle-StateDot.module.css.txt` and `oracle-StateDot.tsx.txt`; `oracle-PluginManagerPage.tsx.txt` line 1754).
   - Rust now mechanically reproduces the native spinner painting/animation in `u151a/page_view.rs` lines 134-296: semantic idle/ongoing/done/error colors, 10px slot/6px core for solid states, 14px default ongoing ring, 1.5s process-epoch-aligned animation, breathing arc, round caps, and a 13px refresh spinner at lines 2024-2038.
   - GPUI in this crate has no platform reduced-motion media feed analogous to `prefers-reduced-motion`; animation therefore remains always-on. That is a documented platform lossy edge, not a simplified substitution.

## Preservation review

No forbidden integration files were edited. In particular there were no edits to `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/web/**`, `rust/crates/client/ui-sidebar-right/**`, or `rust/crates/client/ui-dockkit/**`. The production evidence file above is a copy of read-only excerpts, not an edit.

This pass did not touch NIM prompt execution, CSP/wasm isolation, Ready-vs-disconnected handling, transcript/elapsed behavior, stop/cancel behavior, or memory/virtualization code. Mutation/readback remains object-shaped and revision-fenced as described above.
