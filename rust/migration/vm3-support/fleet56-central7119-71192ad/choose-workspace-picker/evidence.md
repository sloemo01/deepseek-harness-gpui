# choose-workspace-picker validation evidence

- Lane: `choose-workspace-picker`
- Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (exact `git show`/`git grep` source, no checkout mutation)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Immediate baseline revalidated: fleet55 central `973e20525b92dc7cd03d9f693c4dac30531dc9eb`

## Mechanical freshness/change review

- Exact candidate source was read with `git show 71192adb8480ad4c6102f808a241edc620829e61:path` and `git grep` against that commit; neither repository checkout was mutated. Oracle HEAD is exactly `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Every workspace picker, hero, navigation, panel, search, chip helper, and picker locale/helper blob outside `main.rs`/`input_bar.rs` is byte-identical between fleet55 `973e20525b92dc7cd03d9f693c4dac30531dc9eb` and candidate `71192adb8480ad4c6102f808a241edc620829e61`; see `mechanical-diff.json` blob comparison.
- The only `input_bar.rs` delta is one non-behavioral `.debug_selector(|| "composer-card".into())` line at the composer-card construction. It does not touch workspace-trigger derivation, key/click emission, or geometry logic.
- `main.rs` differs in 14 hunks, all question-reply copy feedback, remote-connection settings test data, and baseline-test scaffolding. The diff contains **zero** added/removed lines matching `workspace` or `picker`; no hunk overlaps the fleet55 workspace-picker close/projection/toggle/add, notice, composer-placeholder/inert, hero-composition, or root-mouse regions. Additionally, the exact semantic text of `close_workspace_picker`, `workspace_choice_projection`, `toggle_workspace_picker`, `add_workspace`, and `show_workspace_message` is byte-identical between fleet55 and this candidate (`semantic_block_comparison` in `mechanical-diff.json`).
- Therefore the fleet55 workspace-picker conclusions are not copied by assumption: they are re-established by exact blob/diff/semantic-block comparison plus the fresh runtime below. Exact candidate excerpts are in `candidate-excerpts.txt`; exact oracle excerpts are in `oracle-excerpts.txt`; negative-call-site grep evidence is in `static-grep-evidence.txt`.

## Pass/fail matrix

| Check | Result | Classification | Evidence |
|---|---:|---|---|
| `hero-chip-opens-picker` | **PASS** | unchanged-pass | u117c/hero.rs:36-80 renders the chip and dispatches ToggleWorkspaceMenu; main.rs:5296-5300 routes it to toggle_workspace_picker and :10947-10974 constructs/stores the picker. Composer-capsule behavior is separately failed. |
| `chip-base-geometry` | **PASS** | unchanged-pass | HeroShell.module.css:152-176 specifies 28px minimum height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, and open fill; u117c/hero.rs:36-80 implements the same base box/icons/open fill. Hover is separately failed. |
| `hero-row-container-geometry` | **PASS** | unchanged-pass | ConversationContent.tsx:123-147 uses one flex heroWorkspaceRow; main.rs:19712-19727 implements flex/items-center/gap(2)/mt(4)/pl(20)/pr(16). Agent-preset composition is separately failed. |
| `row-click-picks-and-closes` | **PASS** | unchanged-pass | ui-prelude/navigation.rs:299-307 emits row activation for mouse clicks; u163a/view.rs:572-580 maps SwitchWorkspace to Pick; main.rs:10957-10962 closes and starts the workspace session. |
| `row-focused-arrow-home-enter-escape-subset` | **PASS** | unchanged-pass | ui-prelude/navigation.rs:250-276 handles keys only when a row focus handle is focused; :381-392 implements wraparound Up/Down, Home/End, Enter/Space activation, and Escape dismissal. Search-focused and Tab/plus-arrow behavior fail separately. |
| `six-row-scroll-height` | **PASS** | unchanged-pass | WORKSPACE_CHOICE_HEIGHT=34 and VISIBLE_WORKSPACE_CHOICES=6 at ui-prelude/navigation.rs:22-23; picker scroller height is min(row count,6)*34 at :331-335, matching WorkspacePicker.tsx:234 and Menu.module.css:147-155. |
| `search-copy-localized` | **PASS** | unchanged-pass | u163a/locales.rs:250-253 includes menu.addWorkspace, picker.loading, picker.search, and picker.noResults in English; the same keys exist in every locale. Wiring defects are separate. |
| `path-suffix-disambiguation-present` | **PASS** | unchanged-pass | u163a/view.rs:670-688 computes distinguishing_path_suffixes and projects detail into WorkspaceChoice rows; geometry mismatch is separately failed. |
| `plus-action-basic-invocation` | **PASS** | unchanged-pass | u163a/view.rs:627-666 renders the pinned plus action and emits AddWorkspace; main.rs:10963-10966 closes the picker and starts add_workspace. Busy/race and keyboard reachability semantics fail separately. |
| `outside-click-and-focus-restoration` | **FAIL** | residual | Oracle: Menu.tsx:344-351 captures invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor; :522-524 also refocuses after animated dismissal. Rust: main.rs:10908-10912 only clears picker state/entity/subscription. close_drawer_surface :10665-10689 handles terminal shell/settings/sidebar but omits the picker. Root mouse handling :20698-20713 only updates modality/closes the language menu. Exact grep finds no workspace-picker on_mouse_down_out; the five main.rs handlers at 14779/15647/16337/16596/19194 belong to other menus. |
| `composer-trigger-toggles-closed-while-open` | **FAIL** | residual | Oracle: ConversationContent.tsx:163-169 maps onRequestWorkspace to setPickerOpen(true), not a toggle; input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents pointerdown from racing document outside-close. Rust: u119c/input_bar.rs:866-876 and :939-944 emit RequestWorkspace, but main.rs:5092 routes it to toggle_workspace_picker and :10947-10951 closes whenever already open. |
| `empty-list-auto-plus-and-loading-missing` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during the pending baseline. Rust: main.rs:10915-10944 drops phase information and unwraps missing snapshots to an empty list; :10952-10954 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but has no main.rs reference; u163a/view.rs:707-755 has no loading branch. |
| `add-flow-busy-and-error-contract-missing` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again. Rust: set_add_busy exists at u163a/view.rs:607-610 but exact grep finds only the definition and no production caller; footer click :658 emits regardless of add_busy. main.rs:10977-11018 keeps busy internal and routes failures to show_workspace_message; :11171-11184 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused. |
| `search-placeholder-and-initial-focus-wrong` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch. Rust: u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row. |
| `search-keyboard-contract-missing` | **FAIL** | residual | Oracle: Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search. Rust: u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input and :141-156 uses Up/Down for caret movement; no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 run only when a row focus handle is focused, and rows are independent tab stops (:229-236) rather than implementing oracle Tab settle/close semantics. |
| `query-not-reset-when-search-hides` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false. Rust: u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows. In the current integration the stale-list defect below also means replace_choices is never called, so users may see stale rows rather than the oracle live shrink. |
| `default-workspace-title-not-localized` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label. Rust: main.rs:10935-10940 copies workspace.title raw into picker choices and :19643-19649 uses that raw title for the chip. ui-core/states.rs:19-25 and :210-216 implement workspace_display_title/hero_workspace_chip_title but exact grep finds no main.rs reference. |
| `fuzzy-search-semantics-diverge` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences. Rust: u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence. |
| `popover-placement-width-not-anchored-or-clamped` | **FAIL** | residual | Oracle: Menu.module.css:29-36 sets min/max widths; :43-65 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum. Rust: main.rs:19722-19725 positions the picker absolutely at top 30px/left 20px inside the hero row, then renders the composer as a later sibling at :19742-19743. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, portal layering, or bottom-edge fallback. |
| `search-footer-no-results-geometry-mismatch` | **FAIL** | residual | Oracle: SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row. Rust: u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing. |
| `choice-row-icon-check-suffix-geometry-mismatch` | **FAIL** | residual | Oracle: Menu.module.css:204-225 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows. Rust: ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical. |
| `workspace-chip-hover-fill-missing` | **FAIL** | residual | Oracle: HeroShell.module.css:148-176 applies interactive hover fill on hover and open. Rust: u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling. |
| `agent-preset-outside-hero-workspace-row` | **FAIL** | residual | Oracle: ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow. Rust: main.rs:19712-19727 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child at :19728. u117c/hero.rs:160-194 contains render_hero_workspace_row accepting chip/menu/preset/options together, but main.rs does not use it. |
| `blank-composer-workspace-trigger-posture-missing` | **FAIL** | residual | Oracle: ConversationContent.tsx:150-176 makes the no-session hero composer—and a blank hero whose workspace is missing—inert, uses placeholder.workspace (Choose a workspace to start), and maps onRequestWorkspace to open the picker. Input-bar tests pin the whole capsule behavior. Rust: main.rs:18901 derives inert only as !session_present, so a blank session with no owning workspace is not inert; placeholder_key at :18851-18854 and owner_placeholder at :18927 is always placeholder.hero or placeholder.default, never placeholder.workspace. main.rs:11966-11970 also focuses the editor for New Session. The trigger mechanics in u119c/input_bar.rs:866-876/:939-944 exist but receive the wrong integration posture. |
| `open-picker-not-live-to-workspace-changes` | **FAIL** | residual | Oracle: WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open. Rust: main.rs:10952-10954 snapshots choices only when toggle_workspace_picker constructs the entity. replace_choices at u163a/view.rs:612-615 has no caller anywhere in the exact Rust tree, so additions/removals/renames/selection changes are not projected into an already-open picker. |
| `pending-workspace-pick-never-settles` | **FAIL** | residual | Oracle: ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after failed selection. Rust: main.rs:10959 sets pending_workspace_id before start_workspace_session, but exact grep finds pending_workspace_id only at the field declaration :4543, initializer :6170, read :10920, and assignment :10959—no production clear. workspace_choice_projection :10915-10944 prioritizes this stale pending id over actual session membership. |
| `workspace-chip-loading-cwd-fallback-missing` | **FAIL** | residual | Oracle: ConversationContent.tsx:102-121 resolves chip title top-down: pending pick, owning workspace, then cwd folder-name bridge while workspaces are pending; ready/missing ownership falls back to placeholder. Rust: main.rs:19643-19649 derives the chip label only by looking up selected_workspace_id in currently projected workspace choices; when the workspace baseline/membership is pending there is no selected row and the chip falls through to Choose workspace. u117c/session.rs:410-515 implements workspace_label and resolve_workspace_chip_title with the oracle flow, but main.rs never references it. |
| `plus-action-not-in-arrow-navigation` | **FAIL** | residual | Oracle: Menu.tsx:101-103 enumerates every enabled button in the active row group; :559-568 renders pinned footer entries inside that group and :482-497 Arrow/Home/End-walks all of them, including Add workspace. Rust: u163a/view.rs:627-666 renders Add workspace as a separate footer entity outside NavigationList. ui-prelude/navigation.rs:381-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action. |

## Defect reproduction index

### outside-click-and-focus-restoration (high, residual)

- Oracle: Menu.tsx:344-351 captures invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor; :522-524 also refocuses after animated dismissal.
- Rust candidate: main.rs:10908-10912 only clears picker state/entity/subscription. close_drawer_surface :10665-10689 handles terminal shell/settings/sidebar but omits the picker. Root mouse handling :20698-20713 only updates modality/closes the language menu. Exact grep finds no workspace-picker on_mouse_down_out; the five main.rs handlers at 14779/15647/16337/16596/19194 belong to other menus.
- Reproduction: Open the picker, click neutral conversation or sidebar space. Oracle closes and focus returns to the invoking control; Rust leaves the popover open. Escape from a row closes without restoring anchor focus.

### composer-trigger-toggles-closed-while-open (medium, residual)

- Oracle: ConversationContent.tsx:163-169 maps onRequestWorkspace to setPickerOpen(true), not a toggle; input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents pointerdown from racing document outside-close.
- Rust candidate: u119c/input_bar.rs:866-876 and :939-944 emit RequestWorkspace, but main.rs:5092 routes it to toggle_workspace_picker and :10947-10951 closes whenever already open.
- Reproduction: Open the picker from an inert composer capsule, then click the capsule again. Oracle keeps the picker open; Rust closes it.

### empty-list-auto-plus-and-loading-missing (high, residual)

- Oracle: WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during the pending baseline.
- Rust candidate: main.rs:10915-10944 drops phase information and unwraps missing snapshots to an empty list; :10952-10954 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but has no main.rs reference; u163a/view.rs:707-755 has no loading branch.
- Reproduction: Use zero workspaces. Oracle opens directory selection directly once the list settles and displays Loading workspaces while pending; Rust opens an Add-workspace popover/empty state and shows no loading status.

### add-flow-busy-and-error-contract-missing (high, residual)

- Oracle: WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again.
- Rust candidate: set_add_busy exists at u163a/view.rs:607-610 but exact grep finds only the definition and no production caller; footer click :658 emits regardless of add_busy. main.rs:10977-11018 keeps busy internal and routes failures to show_workspace_message; :11171-11184 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused.
- Reproduction: Start Add workspace, reopen/interact before adoption settles, or force creation failure. Oracle blocks racing actions and offers retry in a modal; Rust permits incorrect row gestures and displays only transient text.

### search-placeholder-and-initial-focus-wrong (high, residual)

- Oracle: WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch.
- Rust candidate: u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row.
- Reproduction: Open a picker with two or more workspaces by mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses a row and the search box has no visible placeholder.

### search-keyboard-contract-missing (critical, residual)

- Oracle: Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search.
- Rust candidate: u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input and :141-156 uses Up/Down for caret movement; no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 run only when a row focus handle is focused, and rows are independent tab stops (:229-236) rather than implementing oracle Tab settle/close semantics.
- Reproduction: Type a filter then press ArrowDown, Enter, Escape, or Tab while still in search. Oracle navigates/selects/closes appropriately; Rust edits/moves in the input, consumes Enter, and does not implement the picker contract. Tab from a row likewise falls through focus traversal instead of settling/closing as the oracle requires.

### query-not-reset-when-search-hides (medium, residual)

- Oracle: WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false.
- Rust candidate: u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows. In the current integration the stale-list defect below also means replace_choices is never called, so users may see stale rows rather than the oracle live shrink.
- Reproduction: With two workspaces type a restrictive query, then remove one workspace while the menu is live. Oracle reveals the survivor without search. The Rust component still has the hidden-query defect if rows are replaced; in the shipped integration the list is not live at all, masking it as stale rows.

### default-workspace-title-not-localized (medium, residual)

- Oracle: WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label.
- Rust candidate: main.rs:10935-10940 copies workspace.title raw into picker choices and :19643-19649 uses that raw title for the chip. ui-core/states.rs:19-25 and :210-216 implement workspace_display_title/hero_workspace_chip_title but exact grep finds no main.rs reference.
- Reproduction: Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### fuzzy-search-semantics-diverge (medium, residual)

- Oracle: WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences.
- Rust candidate: u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence.
- Reproduction: Name a workspace fooBar and search br, or search wsp for Workspace. Oracle matches the camel/word-start subsequence; Rust does not. Opaque id fragments can match rows in Rust though they are not indexed in oracle.

### popover-placement-width-not-anchored-or-clamped (high, residual)

- Oracle: Menu.module.css:29-36 sets min/max widths; :43-65 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum.
- Rust candidate: main.rs:19722-19725 positions the picker absolutely at top 30px/left 20px inside the hero row, then renders the composer as a later sibling at :19742-19743. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, portal layering, or bottom-edge fallback.
- Reproduction: Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored, width-bounded, above content, and inside the window; Rust uses fixed local offsets/unbounded sizing and can be overlapped by the later composer sibling.

### search-footer-no-results-geometry-mismatch (medium, residual)

- Oracle: SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row.
- Rust candidate: u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing.
- Reproduction: Open several workspaces and type a no-match query. Search field, footer, and empty-state dimensions diverge visibly from oracle.

### choice-row-icon-check-suffix-geometry-mismatch (medium, residual)

- Oracle: Menu.module.css:204-225 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows.
- Rust candidate: ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical.
- Reproduction: Compare duplicate/long titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### workspace-chip-hover-fill-missing (low, residual)

- Oracle: HeroShell.module.css:148-176 applies interactive hover fill on hover and open.
- Rust candidate: u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling.
- Reproduction: Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### agent-preset-outside-hero-workspace-row (medium, residual)

- Oracle: ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow.
- Rust candidate: main.rs:19712-19727 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child at :19728. u117c/hero.rs:160-194 contains render_hero_workspace_row accepting chip/menu/preset/options together, but main.rs does not use it.
- Reproduction: Open a blank hero with presets available. Oracle places the preset horizontally beside the workspace chip in the 2px-gap row; Rust centers it in a separate vertical row.

### blank-composer-workspace-trigger-posture-missing (high, residual)

- Oracle: ConversationContent.tsx:150-176 makes the no-session hero composer—and a blank hero whose workspace is missing—inert, uses placeholder.workspace (Choose a workspace to start), and maps onRequestWorkspace to open the picker. Input-bar tests pin the whole capsule behavior.
- Rust candidate: main.rs:18901 derives inert only as !session_present, so a blank session with no owning workspace is not inert; placeholder_key at :18851-18854 and owner_placeholder at :18927 is always placeholder.hero or placeholder.default, never placeholder.workspace. main.rs:11966-11970 also focuses the editor for New Session. The trigger mechanics in u119c/input_bar.rs:866-876/:939-944 exist but receive the wrong integration posture.
- Reproduction: Seed workspaces but leave a blank New Session hero without an owning workspace. Oracle shows Choose a workspace to start and clicking the capsule opens the picker. Rust shows normal hero copy, focuses/edits the composer, and the capsule does not request the picker.

### open-picker-not-live-to-workspace-changes (high, residual)

- Oracle: WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open.
- Rust candidate: main.rs:10952-10954 snapshots choices only when toggle_workspace_picker constructs the entity. replace_choices at u163a/view.rs:612-615 has no caller anywhere in the exact Rust tree, so additions/removals/renames/selection changes are not projected into an already-open picker.
- Reproduction: Open the picker, then add/rename/remove a workspace through another client or let the pending workspace list settle. Oracle rows update live; Rust keeps the construction-time list until closed/reopened and can offer a deleted id or omit a new workspace.

### pending-workspace-pick-never-settles (high, residual)

- Oracle: ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after failed selection.
- Rust candidate: main.rs:10959 sets pending_workspace_id before start_workspace_session, but exact grep finds pending_workspace_id only at the field declaration :4543, initializer :6170, read :10920, and assignment :10959—no production clear. workspace_choice_projection :10915-10944 prioritizes this stale pending id over actual session membership.
- Reproduction: Pick a workspace whose session creation fails, or pick one successfully and then switch to a session in another workspace. Oracle drops the temporary pending override; Rust keeps the first picked workspace as the chip/selected row indefinitely.

### workspace-chip-loading-cwd-fallback-missing (medium, residual)

- Oracle: ConversationContent.tsx:102-121 resolves chip title top-down: pending pick, owning workspace, then cwd folder-name bridge while workspaces are pending; ready/missing ownership falls back to placeholder.
- Rust candidate: main.rs:19643-19649 derives the chip label only by looking up selected_workspace_id in currently projected workspace choices; when the workspace baseline/membership is pending there is no selected row and the chip falls through to Choose workspace. u117c/session.rs:410-515 implements workspace_label and resolve_workspace_chip_title with the oracle flow, but main.rs never references it.
- Reproduction: Reopen or hydrate a blank session whose workspace list is still pending. Oracle temporarily labels the chip with the cwd folder name rather than flashing Choose workspace; Rust shows Choose workspace because it has no phase-aware cwd bridge.

### plus-action-not-in-arrow-navigation (medium, residual)

- Oracle: Menu.tsx:101-103 enumerates every enabled button in the active row group; :559-568 renders pinned footer entries inside that group and :482-497 Arrow/Home/End-walks all of them, including Add workspace.
- Rust candidate: u163a/view.rs:627-666 renders Add workspace as a separate footer entity outside NavigationList. ui-prelude/navigation.rs:381-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action.
- Reproduction: Open a picker with several workspaces, focus the last workspace row, and press ArrowDown. Oracle moves to Add workspace before wrapping; Rust wraps directly to the first workspace row, making the plus action unreachable by arrow keys.

## Runtime evidence

Runtime completed under the serialized `/tmp/dsh56-runtime-lock` with manifest-hash-verified binaries. Binary build time was `2026-11-29T13:05:31.842708+00:00`; lock acquisition was `2026-11-29T13:19:30.651567Z`; launch was `2026-11-29T13:19:31.722680Z`; screenshots span `2026-11-29T13:19:42.689085Z` through `2026-11-29T13:20:03.792189Z`; lock release was `2026-11-29T13:20:04.148458Z`; the process exited and lane temp state was removed. Raw actions/timestamps/coordinates are in `runtime-actions.jsonl` and structured results in `runtime-results.json`. Binary hashes/mtimes are in `binary-sha256.txt`, `binary-stat.txt`, and `runtime-preflight.json`.

Runtime confirmations:

- `03z-picker-open.png`: the Choose-workspace chip opens the picker; the plus footer `Add workspace...` is visible.
- `02-chip-hover.png` versus `03z-picker-open.png`: hover has no fill, while open state does.
- `04-after-outside-click.png` byte equality with `03z-picker-open.png`: `true` (`fce150dbc8b43cba243c35b160858eafe942b48cf99bc21f09ddad0d88ac0c47` versus `fce150dbc8b43cba243c35b160858eafe942b48cf99bc21f09ddad0d88ac0c47`), confirming outside click does not close the picker.
- `03z-picker-open.png` shows the search box with only a magnifier icon and no visible `Search workspaces` placeholder.
- The same frame shows the later composer sibling occluding the row area between search and the plus footer, confirming the anchoring/layering/geometry failure in product pixels.
- The seed automatically created a blank session in the first `Shared` workspace, making the composer live; therefore composer-inert and filtered-row runtime steps were not valid oracle reproductions. Keyboard/search semantic failures are proven by exact source, not by over-reading those ambiguous frames.
