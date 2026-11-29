# choose-workspace-picker validation evidence

- Lane: `choose-workspace-picker`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (exact `git show`/`git grep`/`git diff` source; neither product checkout mutated)
- Immediate baseline: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T15:41:45.859511Z`

## Mechanical freshness/change review

- Exact candidate source was extracted by `extract_static.py` using `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path` and `git grep` at that commit. Oracle HEAD exactly matches `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `10` of `11` tracked workspace-picker behavior blobs are byte-identical between fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` and candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`; only `rust/apps/dsh-gpui/src/main.rs` changed.
- The five main.rs semantic workspace-picker blocks are byte-identical: `{"add_workspace": true, "close_workspace_picker": true, "show_workspace_message": true, "toggle_workspace_picker": true, "workspace_choice_projection": true}`. Supplemental root-mouse/hero-row/composer-posture blocks are also byte-identical (`main-semantic-block-supplement.json`).
- `main.rs` diff hunk count for fleet58..candidate: `22`; broad added/removed main.rs lines matching `workspace|picker`: `23`. Inspection/full-diff scan attributes those broad matches to Browser workspace-key/storage work, not picker behavior; the stricter picker-symbol scan has zero hits.
- Exact grep evidence at the candidate: no workspace-picker `on_mouse_down_out`; no `placeholder.workspace` or `resolve_workspace_chip_title` in `main.rs`; no production caller of `set_add_busy`; no production caller of `replace_choices`; `pending_workspace_id` has declaration/initializer/read/write but no clear. See `static-grep-evidence.txt`.
- Therefore fleet58 conclusions are not blindly copied: exact blobs, semantic blocks, line-shifted excerpts, negative greps, and the full Rust diff scan re-establish the rows at d6e2359; runtime artifacts below independently corroborate the visible/keyboard defects. `full-diff-workspace-scan.txt` shows post-fleet58 workspace-change/Web/session work touched 19 Rust files but contains zero added/removed lines matching the picker-behavior symbol pattern.

## Runtime freshness and serialization

- Binary build time: `2026-11-29T15:20:18.665153+00:00`; launch time: `2026-11-29T15:36:49.162939Z`; finished: `2026-11-29T15:37:17.880710Z`.
- Manifest candidate match: `True`. Binary hashes: `{"dsh": true, "dsh-gpui": true}`.
- `/tmp/dsh60-runtime-lock` was acquired before seeding/launching and released only after process-tree cleanup; exact owner timestamps are in `runtime-actions.jsonl`.
- Screenshot times: first=`2026-11-29T15:37:00.252810Z`, last=`2026-11-29T15:37:17.530961Z`; window metrics and every click/key/screenshot coordinate/hash are in `runtime-actions.jsonl`.

## Runtime interaction observations

| Check | Result | Evidence |
|---|---:|---|
| `binary freshness` | **pass** | manifest candidate and sha256 verified before launch; see runtime-preflight.json |
| `launch` | **pass** | launch=2026-11-29T15:36:49.162939Z pid/actions in runtime-actions.jsonl |
| `chip hover fill` | **fail-confirmed** | 02 shows the hovered chip without the oracle hover fill |
| `outside click` | **fail-confirmed** | 04 is byte-identical to 03z when the popover remains open |
| `composer capsule posture` | **fail-confirmed** | inspect 06/07: the blank hero capsule focuses/edits instead of opening the picker |
| `row visibility/geometry` | **fail-confirmed** | inspect 03z/full 03: workspace rows are behind the later composer sibling; only search and the unfiltered plus footer bleed out above/below |
| `row arrow/escape focus path` | **fail-confirmed** | 08 and 09 are byte-identical; Escape after row arrows does not close the picker in the shipped mouse-open focus path (the narrower pass row covers only an actually row-focused component) |
| `search Enter/Escape` | **fail-confirmed** | 13/14/15 are byte-identical after typing sha, pressing Enter, then pressing Escape; neither oracle selection nor close occurs |
| `plus invocation` | **pass-confirmed** | 10 shows the native macOS directory picker after clicking Add workspace; 11 shows it cancelled and the app picker closed |
| `occluded row mouse activation` | **pass-observed** | the click at the occluded first filtered row closes the picker (16); because outside clicks do not close it, this is row activation even though the row is visually hidden |

Hash pair transitions: `[{"a": "03z-picker-open.png", "b": "04-after-outside-click.png", "identical": true, "meaning": "outside click left picker pixels unchanged"}, {"a": "08-after-four-arrow-downs.png", "b": "03z-picker-open.png", "identical": true, "meaning": "arrow keys caused no visible change in occluded picker crop"}, {"a": "08-after-four-arrow-downs.png", "b": "09-after-row-escape.png", "identical": true, "meaning": "row escape left picker pixels unchanged"}, {"a": "14-after-search-enter.png", "b": "15-after-search-escape.png", "identical": true, "meaning": "search escape left picker pixels unchanged"}, {"a": "13-after-search-sha.png", "b": "14-after-search-enter.png", "identical": true, "meaning": "search enter left picker pixels unchanged"}, {"a": "10z-after-plus-click-center.png", "b": "11-after-plus-cancel.png", "identical": false, "meaning": "escape/cancel state after plus invocation"}]`

- Supporting baseline visual comparison: `14` of `20` same-named screenshots are byte-identical to fleet58, including `14` of `14` decisive picker-behavior crops. Full-window/final-center differences are not treated as picker proof; the fresh candidate screenshots and hash transitions above are authoritative. See `fleet58-visual-hash-comparison.json`.

## Oracle/reference path key

- `WorkspacePicker.tsx` = `packages/client/ui-workspace/src/client/WorkspacePicker.tsx`
- `WorkspacePicker.module.css` = `packages/client/ui-workspace/src/client/WorkspacePicker.module.css`
- `Menu.tsx` / `Menu.module.css` = `packages/client/ui-primitives/src/Menu.tsx` / `packages/client/ui-primitives/src/Menu.module.css`
- `SearchField.tsx` / `SearchField.module.css` = `packages/client/ui-primitives/src/SearchField.tsx` / `packages/client/ui-primitives/src/SearchField.module.css`
- `ConversationContent.tsx` = `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx`
- `HeroShell.module.css` = `packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css`
- `input-bar.client.spec.tsx` = `packages/client/ui-conversation/tests/input-bar.client.spec.tsx`
- `default-workspace.ts` = `packages/api/workspace-controller/src/default-workspace.ts`
- `util/text-search index.ts` = `packages/util/text-search/src/index.ts`
- Rust paths are abbreviated only by unit directory in matrix cells; exact full paths and numbered lines appear in `candidate-excerpts.txt`.

## Pass/fail matrix

| Check | Result | Classification | Evidence |
|---|---:|---|---|
| `hero-chip-opens-picker` | **PASS** | unchanged-pass | u117c/hero.rs:36-80 renders the chip and dispatches ToggleWorkspaceMenu; main.rs:5355-5359 routes it to toggle_workspace_picker and :11021-11048 constructs/stores the picker. Composer-capsule behavior is separately failed. |
| `chip-base-geometry` | **PASS** | unchanged-pass | HeroShell.module.css:152-176 specifies 28px minimum height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, and open fill; u117c/hero.rs:36-80 implements the same base box/icons/open fill. Hover is separately failed. |
| `hero-row-container-geometry` | **PASS** | unchanged-pass | ConversationContent.tsx:123-147 uses one flex heroWorkspaceRow; main.rs:19961-19978 implements flex/items-center/gap(2)/mt(4)/pl(20)/pr(16). Agent-preset composition is separately failed. |
| `row-click-picks-and-closes` | **PASS** | unchanged-pass | ui-prelude/navigation.rs:299-307 emits row activation for mouse clicks; u163a/view.rs:572-580 maps SwitchWorkspace to Pick; main.rs:11031-11035 closes and starts the workspace session. |
| `row-focused-arrow-home-enter-escape-subset` | **PASS** | unchanged-pass | ui-prelude/navigation.rs:250-276 handles keys only when a row focus handle is focused; :381-392 implements wraparound Up/Down, Home/End, Enter/Space activation, and Escape dismissal. Search-focused and Tab/plus-arrow behavior fail separately. |
| `six-row-scroll-height` | **PASS** | unchanged-pass | WORKSPACE_CHOICE_HEIGHT=34 and VISIBLE_WORKSPACE_CHOICES=6 at ui-prelude/navigation.rs:22-23; picker scroller height is min(row count,6)*34 at :331-335, matching WorkspacePicker.tsx:234 and Menu.module.css:147-155. |
| `search-copy-localized` | **PASS** | unchanged-pass | u163a/locales.rs:250-253 includes menu.addWorkspace, picker.loading, picker.search, and picker.noResults in English; the same keys exist in every locale. Wiring defects are separate. |
| `path-suffix-disambiguation-present` | **PASS** | unchanged-pass | u163a/view.rs:670-688 computes distinguishing_path_suffixes and projects detail into WorkspaceChoice rows; geometry mismatch is separately failed. |
| `plus-action-basic-invocation` | **PASS** | unchanged-pass | u163a/view.rs:627-666 renders the pinned plus action and emits AddWorkspace; main.rs:11037-11039 closes the picker and starts add_workspace. Busy/race and keyboard reachability semantics fail separately. |
| `outside-click-and-focus-restoration` | **FAIL** | residual | Menu.tsx:344-351 captures invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor; :522-524 also refocuses after animated dismissal. Rust: main.rs:10982-10987 only clears picker state/entity/subscription. close_drawer_surface :10739-10763 handles terminal shell/settings/sidebar but omits the picker. Root mouse handling :20952-20968 only updates modality/closes the language menu. Exact grep finds no workspace-picker on_mouse_down_out; the five main.rs handlers at 14948/15829/16530/16843/19441 belong to other menus. |
| `composer-trigger-toggles-closed-while-open` | **FAIL** | residual | ConversationContent.tsx:163-169 maps onRequestWorkspace to setPickerOpen(true), not a toggle; input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents pointerdown from racing document outside-close. Rust: u119c/input_bar.rs:866-876 and :939-944 emit RequestWorkspace, but main.rs:5143 routes it to toggle_workspace_picker and :11021-11025 closes whenever already open. |
| `empty-list-auto-plus-and-loading-missing` | **FAIL** | residual | WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during the pending baseline. Rust: main.rs:10989-11018 drops phase information and unwraps missing snapshots to an empty list; :11026-11028 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but has no main.rs reference; u163a/view.rs:707-755 has no loading branch. |
| `add-flow-busy-and-error-contract-missing` | **FAIL** | residual | WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again. Rust: set_add_busy exists at u163a/view.rs:607-610 but exact grep finds only the definition and no production caller; footer click :658 emits regardless of add_busy. main.rs:11051-11092 keeps busy internal and routes failures to show_workspace_message; :11245-11258 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused. |
| `search-placeholder-and-initial-focus-wrong` | **FAIL** | residual | WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch. Rust: u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row. |
| `search-keyboard-contract-missing` | **FAIL** | residual | Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search. Rust: u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input and :141-156 uses Up/Down for caret movement; no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 run only when a row focus handle is focused, and rows are independent tab stops (:229-236) rather than implementing oracle Tab settle/close semantics. |
| `query-not-reset-when-search-hides` | **FAIL** | residual | WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false. Rust: u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows. In the current integration the stale-list defect below also means replace_choices is never called, so users may see stale rows rather than the oracle live shrink. |
| `default-workspace-title-not-localized` | **FAIL** | residual | WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label. Rust: main.rs:10989-11014 copies workspace.title raw into picker choices and :19893-19899 uses that raw title for the chip. ui-core/states.rs:19-25 and :210-216 implement workspace_display_title/hero_workspace_chip_title but exact grep finds no main.rs reference. |
| `fuzzy-search-semantics-diverge` | **FAIL** | residual | WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences. Rust: u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence. |
| `popover-placement-width-not-anchored-or-clamped` | **FAIL** | residual | Menu.module.css:29-36 sets min/max widths; :43-65 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum. Rust: main.rs:19972-19975 positions the picker absolutely at top 30px/left 20px inside the hero row, then renders the composer as a later sibling at :19992. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, portal layering, or bottom-edge fallback. |
| `search-footer-no-results-geometry-mismatch` | **FAIL** | residual | SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row. Rust: u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing. |
| `choice-row-icon-check-suffix-geometry-mismatch` | **FAIL** | residual | Menu.module.css:204-225 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows. Rust: ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical. |
| `workspace-chip-hover-fill-missing` | **FAIL** | residual | HeroShell.module.css:148-176 applies interactive hover fill on hover and open. Rust: u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling. |
| `agent-preset-outside-hero-workspace-row` | **FAIL** | residual | ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow. Rust: main.rs:19961-19978 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child at :19978. u117c/hero.rs:160-194 contains render_hero_workspace_row accepting chip/menu/preset/options together, but main.rs does not use it. |
| `blank-composer-workspace-trigger-posture-missing` | **FAIL** | residual | ConversationContent.tsx:150-176 makes the no-session hero composer—and a blank hero whose workspace is missing—inert, uses placeholder.workspace (Choose a workspace to start), and maps onRequestWorkspace to open the picker. Input-bar tests pin the whole capsule behavior. Rust: main.rs:19148 sets inert only as !session_present, so a blank session with no owning workspace is not inert; placeholder_key at :19098-19101 and owner_placeholder at :19174 is always placeholder.hero or placeholder.default, never placeholder.workspace. main.rs:12040-12044 also focuses the editor for New Session. The trigger mechanics in u119c/input_bar.rs:866-876/:939-944 exist but receive the wrong integration posture. |
| `open-picker-not-live-to-workspace-changes` | **FAIL** | residual | WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open. Rust: main.rs:11026-11028 snapshots choices only when toggle_workspace_picker constructs the entity. replace_choices at u163a/view.rs:612-615 has no caller anywhere in the exact Rust tree, so additions/removals/renames/selection changes are not projected into an already-open picker. |
| `pending-workspace-pick-never-settles` | **FAIL** | residual | ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after failed selection. Rust: main.rs:11033 sets pending_workspace_id before start_workspace_session, but exact grep finds pending_workspace_id only at the field declaration :4592, initializer :6227, read :10994, and assignment :11033—no production clear. workspace_choice_projection :10989-11018 prioritizes this stale pending id over actual session membership. |
| `workspace-chip-loading-cwd-fallback-missing` | **FAIL** | residual | ConversationContent.tsx:102-121 resolves chip title top-down: pending pick, owning workspace, then cwd folder-name bridge while workspaces are pending; ready/missing ownership falls back to placeholder. Rust: main.rs:19893-19899 derives the chip label only by looking up selected_workspace_id in currently projected workspace choices; when the workspace baseline/membership is pending there is no selected row and the chip falls through to Choose workspace. u117c/session.rs:410-515 implements workspace_label and resolve_workspace_chip_title with the oracle flow, but main.rs never references it. |
| `plus-action-not-in-arrow-navigation` | **FAIL** | residual | Menu.tsx:101-103 enumerates every enabled button in the active row group; :559-568 renders pinned footer entries inside that group and :482-497 Arrow/Home/End-walks all of them, including Add workspace. Rust: u163a/view.rs:627-666 renders Add workspace as a separate footer entity outside NavigationList. ui-prelude/navigation.rs:381-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action. |

## Defect reproduction steps

### `outside-click-and-focus-restoration` — residual

- Oracle: Menu.tsx:344-351 captures invoking focus; :353-359 autofocuses search; :375-382 closes on outside pointerdown; :411-420 closes on Escape and refocuses the anchor; :522-524 also refocuses after animated dismissal.
- Rust candidate: main.rs:10982-10987 only clears picker state/entity/subscription. close_drawer_surface :10739-10763 handles terminal shell/settings/sidebar but omits the picker. Root mouse handling :20952-20968 only updates modality/closes the language menu. Exact grep finds no workspace-picker on_mouse_down_out; the five main.rs handlers at 14948/15829/16530/16843/19441 belong to other menus.
- Reproduction: Open the picker, click neutral conversation or sidebar space. Oracle closes and focus returns to the invoking control; Rust leaves the popover open. Escape from a row closes without restoring anchor focus.

### `composer-trigger-toggles-closed-while-open` — residual

- Oracle: ConversationContent.tsx:163-169 maps onRequestWorkspace to setPickerOpen(true), not a toggle; input-bar.client.spec.tsx:1820-1837 pins every capsule click/Enter/Space as another request-open and prevents pointerdown from racing document outside-close.
- Rust candidate: u119c/input_bar.rs:866-876 and :939-944 emit RequestWorkspace, but main.rs:5143 routes it to toggle_workspace_picker and :11021-11025 closes whenever already open.
- Reproduction: Open the picker from an inert composer capsule, then click the capsule again. Oracle keeps the picker open; Rust closes it.

### `empty-list-auto-plus-and-loading-missing` — residual

- Oracle: WorkspacePicker.tsx:180-194 auto-opens the directory flow when Add is the only settled entry and :222-242 suppresses the menu while showing picker.loading during the pending baseline.
- Rust candidate: main.rs:10989-11018 drops phase information and unwraps missing snapshots to an empty list; :11026-11028 always constructs WorkspacePicker(add_available=true, add_only=false). derive_workspace_picker exists at ui-core/states.rs:90-107 but has no main.rs reference; u163a/view.rs:707-755 has no loading branch.
- Reproduction: Use zero workspaces. Oracle opens directory selection directly once the list settles and displays Loading workspaces while pending; Rust opens an Add-workspace popover/empty state and shows no loading status.

### `add-flow-busy-and-error-contract-missing` — residual

- Oracle: WorkspacePicker.tsx:91-113/134-150 disable all add/row actions while flow/adoption is busy; :162-171/:244-259 show a persistent modal with Cancel and Choose again.
- Rust candidate: set_add_busy exists at u163a/view.rs:607-610 but exact grep finds only the definition and no production caller; footer click :658 emits regardless of add_busy. main.rs:11051-11092 keeps busy internal and routes failures to show_workspace_message; :11245-11258 makes that only a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused.
- Reproduction: Start Add workspace, reopen/interact before adoption settles, or force creation failure. Oracle blocks racing actions and offers retry in a modal; Rust permits incorrect row gestures and displays only transient text.

### `search-placeholder-and-initial-focus-wrong` — residual

- Oracle: WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses search except touch.
- Rust candidate: u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 proves that second argument is the placeholder. u163a/view.rs:603 instead focuses the selected/first row.
- Reproduction: Open a picker with two or more workspaces by mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses a row and the search box has no visible placeholder.

### `search-keyboard-contract-missing` — residual

- Oracle: Menu.tsx:405-410 activates the first enabled row on Enter in search; :411-420 closes/refocuses on Escape; :431-473 implements Tab/Shift+Tab; :482-497 walks rows with Arrow/Home/End from search.
- Rust candidate: u163a/view.rs:582-587 handles only ComposerInput DraftChanged. composer_view.rs:89-116 consumes Enter inside the input and :141-156 uses Up/Down for caret movement; no Escape/Tab picker behavior exists. NavigationList keys at ui-prelude/navigation.rs:250-276 run only when a row focus handle is focused, and rows are independent tab stops (:229-236) rather than implementing oracle Tab settle/close semantics.
- Reproduction: Type a filter then press ArrowDown, Enter, Escape, or Tab while still in search. Oracle navigates/selects/closes appropriately; Rust edits/moves in the input, consumes Enter, and does not implement the picker contract. Tab from a row likewise falls through focus traversal instead of settling/closing as the oracle requires.

### `query-not-reset-when-search-hides` — residual

- Oracle: WorkspacePicker.tsx:84-86 clears query when closed or when showSearch becomes false.
- Rust candidate: u163a/view.rs:612-620 replaces choices without clearing query; :717 hides search whenever choices.len() <= 1 while the stored query remains and :711-724 continues filtering rows. In the current integration the stale-list defect below also means replace_choices is never called, so users may see stale rows rather than the oracle live shrink.
- Reproduction: With two workspaces type a restrictive query, then remove one workspace while the menu is live. Oracle reveals the survivor without search. The Rust component still has the hidden-query defect if rows are replaced; in the shipped integration the list is not live at all, masking it as stale rows.

### `default-workspace-title-not-localized` — residual

- Oracle: WorkspacePicker.tsx:119-125 passes row titles through workspaceDisplayTitle; ConversationContent.tsx:112-121 does the same for the chip; default-workspace.ts:16-30 maps default-workspace to the localized label.
- Rust candidate: main.rs:10989-11014 copies workspace.title raw into picker choices and :19893-19899 uses that raw title for the chip. ui-core/states.rs:19-25 and :210-216 implement workspace_display_title/hero_workspace_chip_title but exact grep finds no main.rs reference.
- Reproduction: Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### `fuzzy-search-semantics-diverge` — residual

- Oracle: WorkspacePicker.tsx:130-132 indexes only title fuzzy and path substring; util/text-search index.ts:74-110/183-205 preserves case so camel humps count as word starts for subsequences.
- Rust candidate: u163a/view.rs:696-699 additionally indexes the opaque workspace id as substring. ui-core/workspace/text_search.rs:168-172 stores (stripped,folded), but search :202-210 discards stripped and passes only name_folded to subsequence_score, losing lower-to-upper camel-hump evidence.
- Reproduction: Name a workspace fooBar and search br, or search wsp for Workspace. Oracle matches the camel/word-start subsequence; Rust does not. Opaque id fragments can match rows in Rust though they are not indexed in oracle.

### `popover-placement-width-not-anchored-or-clamped` — residual

- Oracle: Menu.module.css:29-36 sets min/max widths; :43-65 uses fixed anchor positioning, 12px viewport margins, bottom/top fallback positions; :181-183 raises search menus to 216px minimum.
- Rust candidate: main.rs:19972-19975 positions the picker absolutely at top 30px/left 20px inside the hero row, then renders the composer as a later sibling at :19992. ui-prelude/panel.rs:62-88 uses w_full/min_w_0/max_h_full but no min/max width, viewport clamping, anchor measurement, portal layering, or bottom-edge fallback.
- Reproduction: Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored, width-bounded, above content, and inside the window; Rust uses fixed local offsets/unbounded sizing and can be overlapped by the later composer sibling.

### `search-footer-no-results-geometry-mismatch` — residual

- Oracle: SearchField.module.css:1-17 is a bottom-hairline field of row height +3.5px with 6px gap and 14px icon; Menu.module.css:147-167 defines viewport/footer hairline spacing and :189-198 makes no-match status one 34px row.
- Rust candidate: u163a/view.rs:718-737 renders a 32px rounded bordered inset box with 16px icon; :738-747 renders no results as centered 72px; :635-665 renders a 36px footer with -4px horizontal margins, 12px padding, and 8px gap; panel.rs:82-88 adds a hairline without oracle spacing.
- Reproduction: Open several workspaces and type a no-match query. Search field, footer, and empty-state dimensions diverge visibly from oracle.

### `choice-row-icon-check-suffix-geometry-mismatch` — residual

- Oracle: Menu.module.css:204-225 defines row gap/padding/radius/type; :284-298 makes icons/checks 14x14. WorkspacePicker.module.css:23-41 lets title yield first and caps suffix at 75%, with no trailing check column on unselected rows.
- Rust candidate: ui-prelude/navigation.rs:25-26 reserves 16x20 slots; :499-520 places a folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%; row horizontal padding/gap is close but not identical.
- Reproduction: Compare duplicate/long titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### `workspace-chip-hover-fill-missing` — residual

- Oracle: HeroShell.module.css:148-176 applies interactive hover fill on hover and open.
- Rust candidate: u117c/hero.rs:53-55 applies the fill only when menu_open and supplies no .hover styling.
- Reproduction: Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### `agent-preset-outside-hero-workspace-row` — residual

- Oracle: ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in heroWorkspaceRow.
- Rust candidate: main.rs:19961-19978 closes the workspace row after picker placement and appends agent_preset_seat as the next vertical-stack child at :19978. u117c/hero.rs:160-194 contains render_hero_workspace_row accepting chip/menu/preset/options together, but main.rs does not use it.
- Reproduction: Open a blank hero with presets available. Oracle places the preset horizontally beside the workspace chip in the 2px-gap row; Rust centers it in a separate vertical row.

### `blank-composer-workspace-trigger-posture-missing` — residual

- Oracle: ConversationContent.tsx:150-176 makes the no-session hero composer—and a blank hero whose workspace is missing—inert, uses placeholder.workspace (Choose a workspace to start), and maps onRequestWorkspace to open the picker. Input-bar tests pin the whole capsule behavior.
- Rust candidate: main.rs:19148 sets inert only as !session_present, so a blank session with no owning workspace is not inert; placeholder_key at :19098-19101 and owner_placeholder at :19174 is always placeholder.hero or placeholder.default, never placeholder.workspace. main.rs:12040-12044 also focuses the editor for New Session. The trigger mechanics in u119c/input_bar.rs:866-876/:939-944 exist but receive the wrong integration posture.
- Reproduction: Seed workspaces but leave a blank New Session hero without an owning workspace. Oracle shows Choose a workspace to start and clicking the capsule opens the picker. Rust shows normal hero copy, focuses/edits the composer, and the capsule does not request the picker.

### `open-picker-not-live-to-workspace-changes` — residual

- Oracle: WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open.
- Rust candidate: main.rs:11026-11028 snapshots choices only when toggle_workspace_picker constructs the entity. replace_choices at u163a/view.rs:612-615 has no caller anywhere in the exact Rust tree, so additions/removals/renames/selection changes are not projected into an already-open picker.
- Reproduction: Open the picker, then add/rename/remove a workspace through another client or let the pending workspace list settle. Oracle rows update live; Rust keeps the construction-time list until closed/reopened and can offer a deleted id or omit a new workspace.

### `pending-workspace-pick-never-settles` — residual

- Oracle: ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after failed selection.
- Rust candidate: main.rs:11033 sets pending_workspace_id before start_workspace_session, but exact grep finds pending_workspace_id only at the field declaration :4592, initializer :6227, read :10994, and assignment :11033—no production clear. workspace_choice_projection :10989-11018 prioritizes this stale pending id over actual session membership.
- Reproduction: Pick a workspace whose session creation fails, or pick one successfully and then switch to a session in another workspace. Oracle drops the temporary pending override; Rust keeps the first picked workspace as the chip/selected row indefinitely.

### `workspace-chip-loading-cwd-fallback-missing` — residual

- Oracle: ConversationContent.tsx:102-121 resolves chip title top-down: pending pick, owning workspace, then cwd folder-name bridge while workspaces are pending; ready/missing ownership falls back to placeholder.
- Rust candidate: main.rs:19893-19899 derives the chip label only by looking up selected_workspace_id in currently projected workspace choices; when the workspace baseline/membership is pending there is no selected row and the chip falls through to Choose workspace. u117c/session.rs:410-515 implements workspace_label and resolve_workspace_chip_title with the oracle flow, but main.rs never references it.
- Reproduction: Reopen or hydrate a blank session whose workspace list is still pending. Oracle temporarily labels the chip with the cwd folder name rather than flashing Choose workspace; Rust shows Choose workspace because it has no phase-aware cwd bridge.

### `plus-action-not-in-arrow-navigation` — residual

- Oracle: Menu.tsx:101-103 enumerates every enabled button in the active row group; :559-568 renders pinned footer entries inside that group and :482-497 Arrow/Home/End-walks all of them, including Add workspace.
- Rust candidate: u163a/view.rs:627-666 renders Add workspace as a separate footer entity outside NavigationList. ui-prelude/navigation.rs:381-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action.
- Reproduction: Open a picker with several workspaces, focus the last workspace row, and press ArrowDown. Oracle moves to Add workspace before wrapping; Rust wraps directly to the first workspace row, making the plus action unreachable by arrow keys.

## Fleet45/fleet54 overlap classification

- Fixed at d6e2359: none.
- Stale fleet45 evidence: none; every overlapping fleet45 defect was re-established against exact candidate source.
- Residual fleet45 overlap: `outside-click-and-focus-restoration`, `composer-trigger-toggles-closed-while-open`, `empty-list-auto-plus-and-loading-missing`, `add-flow-busy-and-error-contract-missing`, `search-placeholder-and-initial-focus-wrong`, `search-keyboard-contract-missing`, `query-not-reset-when-search-hides`, `default-workspace-title-not-localized`, `fuzzy-search-semantics-diverge`, `popover-placement-width-not-anchored-or-clamped`, `search-footer-no-results-geometry-mismatch`, `choice-row-icon-check-suffix-geometry-mismatch`, `workspace-chip-hover-fill-missing`, `agent-preset-outside-hero-workspace-row`.
- Residual non-fleet45/fleet54-discovered overlap: `blank-composer-workspace-trigger-posture-missing`, `open-picker-not-live-to-workspace-changes`, `pending-workspace-pick-never-settles`, `workspace-chip-loading-cwd-fallback-missing`, `plus-action-not-in-arrow-navigation`.
- New at d6e2359: none detected in the mechanical diff or runtime surface.

## Artifact index

- `01-initial-hero.png` (1501351 bytes)
- `01z-initial-center.png` (32740 bytes)
- `02-chip-hover.png` (12397 bytes)
- `03-picker-open-click.png` (1510618 bytes)
- `03z-picker-open.png` (37979 bytes)
- `04-after-outside-click.png` (37979 bytes)
- `05-after-chip-toggle-close.png` (29911 bytes)
- `06-after-composer-open.png` (29947 bytes)
- `07-after-composer-repeat.png` (29947 bytes)
- `08-after-four-arrow-downs.png` (37979 bytes)
- `09-after-row-escape.png` (37979 bytes)
- `10-after-plus-click.png` (1587795 bytes)
- `10z-after-plus-click-center.png` (20381 bytes)
- `11-after-plus-cancel.png` (63069 bytes)
- `12-before-search.png` (37979 bytes)
- `13-after-search-sha.png` (33320 bytes)
- `14-after-search-enter.png` (33320 bytes)
- `15-after-search-escape.png` (33320 bytes)
- `16-after-filtered-row-click.png` (1500430 bytes)
- `16z-after-filtered-row-click-center.png` (41005 bytes)
- `build-manifest.json` (963 bytes)
- `candidate-excerpts.txt` (79171 bytes)
- `candidate-main-focused-excerpts.txt` (19753 bytes)
- `cargo-lock.diff` (88 bytes)
- `commands.log` (1674 bytes)
- `compare_visual.py` (1048 bytes)
- `dsh-gpui.stderr.log` (213 bytes)
- `dsh-gpui.stdout.log` (83 bytes)
- `evidence.md` (38421 bytes)
- `extract-static.stdout.log` (463 bytes)
- `extract_static.py` (11428 bytes)
- `finalize.stderr.log` (0 bytes)
- `finalize.stdout.log` (0 bytes)
- `finalize_evidence.py` (14464 bytes)
- `fleet58-visual-hash-comparison.json` (6947 bytes)
- `full-diff-workspace-scan.txt` (990 bytes)
- `geometry-summary.json` (4139 bytes)
- `line-reference-checks.json` (9427 bytes)
- `macgui.py` (2635 bytes)
- `main-semantic-block-supplement.json` (2219 bytes)
- `mechanical-diff.json` (15439 bytes)
- `oracle-excerpts.txt` (38559 bytes)
- `repository-status.txt` (323 bytes)
- `result.json` (15717 bytes)
- `runtime-actions.jsonl` (8703 bytes)
- `runtime-driver.exit` (2 bytes)
- `runtime-driver.stderr.log` (0 bytes)
- `runtime-driver.stdout.log` (0 bytes)
- `runtime-preflight.json` (901 bytes)
- `runtime-results.json` (3928 bytes)
- `runtime_validate.py` (14706 bytes)
- `seed-settings.json` (1646 bytes)
- `static-grep-evidence.txt` (8813 bytes)
- `static-matrix.json` (22216 bytes)
