# fleet53 choose-workspace-picker validation — central 6839679c


Generated: `2026-11-29T11:01:26.554533+00:00`

## Scope and method

Lane: `choose-workspace-picker`. Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`. TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

All Rust findings were inspected from exact commit content using `git show 6839679c...:path` into `/tmp/fleet53-picker-src`; no mutable parent-branch source was used. Oracle/Rust excerpts are copied under `excerpts/` with line numbers. No product source was edited.

## Binary/runtime freshness

Build manifest candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`; `built_at`: `2026-11-29T10:56:56.692688+00:00`. SHA-256 verification:
- `dsh`: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` — match `True`, size `59119360`, local mtime `2026-11-29T02:54:18.657258`
- `dsh-gpui`: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed` — match `True`, size `59335328`, local mtime `2026-11-29T02:54:23.669969`

Runtime interaction was **not** launched. `/tmp/dsh53-runtime-lock` remained owned by other fleet53 lanes at each check; this lane obeyed the serialization rule and did not steal it. Runtime status is therefore `blocked-lock`, but this does not weaken the static fail result: exact-source comparison proves the defects independent of runtime rendering. No old binary was used. See `runtime-results.json`.

## Fleet45 revalidation summary

All 14 fleet45 failures are **residual** at central 6839679c. None were fixed. The seven prior passing behavior rows remain passing by exact-source inspection. No new picker-specific defect was added beyond those rows. The picker implementation changed only cosmetically/mechanically since fleet45 (`u163a/view.rs` lost a same-value early return; navigation visibility internals changed), while the defective contracts remain unchanged. `input_bar.rs` was heavily refactored but still routes repeated capsule gestures through the same closing toggle.

## Pass/fail matrix

| Check | Result | fleet45 classification | Evidence/reproduction |
|---|---:|---|---|
| `choose-control-opens-picker` | pass | unchanged-pass | u117c/hero.rs:36-80 renders the chip and dispatches ToggleWorkspaceMenu; u119c/input_bar.rs:866-875/938-942 emits RequestWorkspace; main.rs:5243/5452 routes both and :11114-11135 constructs/stores the picker. |
| `row-click-picks-and-closes` | pass | unchanged-pass | ui-prelude/navigation.rs:299-307 emits row activation for mouse clicks; WorkspacePicker subscription u163a/view.rs:572-580 maps SwitchWorkspace to Pick; main.rs:11119-11124 closes and starts the workspace session. |
| `row-focused-keys` | pass | unchanged-pass | ui-prelude/navigation.rs:382-391 implements wraparound Up/Down, Home/End, Enter/Space activation, and Escape dismissal when a row focus handle is focused. |
| `six-row-scroll-height` | pass | unchanged-pass | WORKSPACE_CHOICE_HEIGHT=34 and VISIBLE_WORKSPACE_CHOICES=6 at ui-prelude/navigation.rs:22-23; picker scroller height is min(row count,6)*34 at :331-335, matching oracle Menu.module.css :147-156 plus maxVisibleRows wiring. |
| `search-copy-localized` | pass | unchanged-pass | u163a/locales.rs includes picker.search, picker.loading, picker.noResults, and menu.addWorkspace in each locale (English exemplar :250-253). Rendering/use defects are separate matrix rows. |
| `path-suffix-disambiguation-present` | pass | unchanged-pass | u163a/view.rs:670-688 computes distinguishing_path_suffixes and places them in WorkspaceChoice rows; geometry mismatch is separately failed. |
| `plus-action-basic-invocation` | pass | unchanged-pass | u163a/view.rs:627-666 renders the pinned plus action and emits AddWorkspace; main.rs:11125-11128 closes the picker and starts add_workspace. Busy/race semantics fail separately. |
| `outside-click-and-focus-restoration` | fail | residual | Menu.tsx:344-351 captures the invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor. / main.rs:11070-11074 only clears picker state/entity/subscription; close_drawer_surface :10828-10852 handles terminal shell/settings/sidebar but omits the picker; root mouse handling :20697-20713 only updates modality/closes language menu. No workspace-picker on_mouse_down_out or focus restoration exists in exact-source grep. / Open the picker, click neutral conversation or sidebar space. Oracle closes and focus returns to the invoking control; Rust leaves the popover open. Escape from a row closes without restoring anchor focus. |
| `composer-trigger-toggles-closed-while-open` | fail | residual | input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents its pointerdown from racing document outside-close. / u119c/input_bar.rs:866-875 and :938-942 emit RequestWorkspace, but main.rs:5243 routes it to toggle_workspace_picker and :11109-11113 closes whenever already open. / Open the picker from the inert composer capsule, then click the capsule again. Oracle keeps/reopens the picker; Rust closes it. |
| `empty-list-auto-plus-and-loading-missing` | fail | residual | WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during pending baseline. / main.rs:11077-11106 drops phase information and unwraps missing snapshots to an empty list; :11114-11116 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but is never referenced by main.rs; u163a/view.rs has no loading render branch. / Use zero workspaces. Oracle opens directory selection directly once the list settles and displays Loading workspaces while pending; Rust opens a one-row Add workspace popover and shows no loading state. |
| `add-flow-busy-and-error-contract-missing` | fail | residual | WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again. / set_add_busy exists at u163a/view.rs:607-610 but exact grep has no production caller; footer click :658 emits regardless of add_busy. main.rs:11139-11179 keeps busy internal and routes failures to show_workspace_message; :11333-11347 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused by main.rs. / Start Add workspace, reopen/interact before adoption settles, or force creation failure. Oracle blocks racing actions and offers retry in a modal; Rust permits incorrect gestures and displays only transient text. |
| `search-placeholder-and-initial-focus-wrong` | fail | residual | WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch. / u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row. / Open a picker with two or more workspaces by mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses a row and the search box has no visible placeholder. |
| `search-keyboard-contract-missing` | fail | residual | Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search. / u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input, :141-156 uses Up/Down for caret movement, and no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 only run when a row focus handle is focused. / Type a filter then press ArrowDown, Enter, Escape, or Tab while still in search. Oracle navigates/selects/closes appropriately; Rust edits/moves in the input, consumes Enter, and does not implement the picker contract. |
| `query-not-reset-when-search-hides` | fail | residual | WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false. / u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows. / With two workspaces type a restrictive query, then remove one workspace. Oracle reveals the survivor without search; Rust can keep the hidden query and filter the survivor away. |
| `default-workspace-title-not-localized` | fail | residual | WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label. / main.rs:11097-11101 copies workspace.title raw into picker choices and :19664-19670 uses that raw title for the chip. ui-core/states.rs:19-25 has workspace_display_title but main.rs never calls it. / Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace. |
| `fuzzy-search-semantics-diverge` | fail | residual | WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences. / u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence. / Name a workspace fooBar and search br, or search wsp for Workspace. Oracle matches the camel/word-start subsequence; Rust does not. Opaque id fragments can match rows in Rust though they are not indexed in oracle. |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | Menu.module.css:29-36 sets min/max widths; :43-59 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum. / main.rs:19742-19746 positions the picker absolutely at top 30px/left 20px inside the hero row. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, or bottom-edge fallback. / Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored, width-bounded, and inside the window; Rust uses fixed local offsets and unbounded sizing. |
| `search-footer-no-results-geometry-mismatch` | fail | residual | SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row. / u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing. / Open several workspaces and type a no-match query. Search field, footer, and empty-state dimensions diverge visibly from oracle. |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | Menu.module.css:204-224 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows. / ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical. / Compare duplicate/long titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows. |
| `workspace-chip-hover-fill-missing` | fail | residual | HeroShell.module.css:148-176 applies interactive hover fill on hover and open. / u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling. / Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent. |
| `agent-preset-outside-hero-workspace-row` | fail | residual | ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow. / main.rs:19732-19749 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child. u117c/hero.rs:160-194 contains a render_hero_workspace_row helper accepting chip/menu/preset/options together, but main.rs does not use it. / Open a blank hero with presets available. Oracle places the preset horizontally beside the workspace chip in the 2px-gap row; Rust centers it in a separate vertical row. |

Machine-readable details: `static-matrix.json`. Exact oracle/Rust excerpts: `excerpts/`. Negative grep evidence: `static-grep-evidence.txt`.

## Defect details

### D1 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:344-351 captures the invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor.

**Rust candidate.** main.rs:11070-11074 only clears picker state/entity/subscription; close_drawer_surface :10828-10852 handles terminal shell/settings/sidebar but omits the picker; root mouse handling :20697-20713 only updates modality/closes language menu. No workspace-picker on_mouse_down_out or focus restoration exists in exact-source grep.

**Reproduction.** Open the picker, click neutral conversation or sidebar space. Oracle closes and focus returns to the invoking control; Rust leaves the popover open. Escape from a row closes without restoring anchor focus.

### D2 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents its pointerdown from racing document outside-close.

**Rust candidate.** u119c/input_bar.rs:866-875 and :938-942 emit RequestWorkspace, but main.rs:5243 routes it to toggle_workspace_picker and :11109-11113 closes whenever already open.

**Reproduction.** Open the picker from the inert composer capsule, then click the capsule again. Oracle keeps/reopens the picker; Rust closes it.

### D3 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during pending baseline.

**Rust candidate.** main.rs:11077-11106 drops phase information and unwraps missing snapshots to an empty list; :11114-11116 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but is never referenced by main.rs; u163a/view.rs has no loading render branch.

**Reproduction.** Use zero workspaces. Oracle opens directory selection directly once the list settles and displays Loading workspaces while pending; Rust opens a one-row Add workspace popover and shows no loading state.

### D4 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again.

**Rust candidate.** set_add_busy exists at u163a/view.rs:607-610 but exact grep has no production caller; footer click :658 emits regardless of add_busy. main.rs:11139-11179 keeps busy internal and routes failures to show_workspace_message; :11333-11347 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused by main.rs.

**Reproduction.** Start Add workspace, reopen/interact before adoption settles, or force creation failure. Oracle blocks racing actions and offers retry in a modal; Rust permits incorrect gestures and displays only transient text.

### D5 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch.

**Rust candidate.** u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row.

**Reproduction.** Open a picker with two or more workspaces by mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses a row and the search box has no visible placeholder.

### D6 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search.

**Rust candidate.** u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input, :141-156 uses Up/Down for caret movement, and no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 only run when a row focus handle is focused.

**Reproduction.** Type a filter then press ArrowDown, Enter, Escape, or Tab while still in search. Oracle navigates/selects/closes appropriately; Rust edits/moves in the input, consumes Enter, and does not implement the picker contract.

### D7 — `query-not-reset-when-search-hides` (medium; residual)

**Oracle.** WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false.

**Rust candidate.** u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows.

**Reproduction.** With two workspaces type a restrictive query, then remove one workspace. Oracle reveals the survivor without search; Rust can keep the hidden query and filter the survivor away.

### D8 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label.

**Rust candidate.** main.rs:11097-11101 copies workspace.title raw into picker choices and :19664-19670 uses that raw title for the chip. ui-core/states.rs:19-25 has workspace_display_title but main.rs never calls it.

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### D9 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences.

**Rust candidate.** u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence.

**Reproduction.** Name a workspace fooBar and search br, or search wsp for Workspace. Oracle matches the camel/word-start subsequence; Rust does not. Opaque id fragments can match rows in Rust though they are not indexed in oracle.

### D10 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-36 sets min/max widths; :43-59 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum.

**Rust candidate.** main.rs:19742-19746 positions the picker absolutely at top 30px/left 20px inside the hero row. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, or bottom-edge fallback.

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored, width-bounded, and inside the window; Rust uses fixed local offsets and unbounded sizing.

### D11 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row.

**Rust candidate.** u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing.

**Reproduction.** Open several workspaces and type a no-match query. Search field, footer, and empty-state dimensions diverge visibly from oracle.

### D12 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-224 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows.

**Rust candidate.** ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical.

**Reproduction.** Compare duplicate/long titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D13 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 applies interactive hover fill on hover and open.

**Rust candidate.** u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling.

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### D14 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow.

**Rust candidate.** main.rs:19732-19749 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child. u117c/hero.rs:160-194 contains a render_hero_workspace_row helper accepting chip/menu/preset/options together, but main.rs does not use it.

**Reproduction.** Open a blank hero with presets available. Oracle places the preset horizontally beside the workspace chip in the 2px-gap row; Rust centers it in a separate vertical row.

## Artifact inventory

- `result.json`
- `evidence.md`
- `static-matrix.json`
- `static-grep-evidence.txt`
- `commands.log`
- `build-manifest.json`
- `runtime-preflight.json`
- `runtime-results.json`
- `excerpts/`

## Cleanup and constraints

No product source edits, commits, pushes, PRs, cargo builds, dependency installs, broad test suites, or extra worktrees. Temporary exact-source extraction under `/tmp/fleet53-picker-src` is outside artifacts and is removed after report generation. Only small text/JSON excerpts are in the artifact directory.
