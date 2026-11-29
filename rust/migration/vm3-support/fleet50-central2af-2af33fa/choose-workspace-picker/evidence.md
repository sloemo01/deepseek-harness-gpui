# fleet50 choose-workspace-picker validation

Generated: `2026-11-29T09:12:17.505256Z`

## Scope and exact inputs

- Lane: `choose-workspace-picker` — Choose workspace control, picker rows/actions/plus behavior, keyboard/mouse behavior, and geometry.
- Rust/GPUI candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (direct central `gpui-rust-rewrite` snapshot). Static reads used `git show` at that exact commit, never the mutable parent checkout.
- TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle probe input file was verified clean at that commit.
- Fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`; fleet46-fleet48 artifacts were treated as stale inputs and every row was mechanically rederived.

## Candidate delta relevant to this lane

- Byte-identical to fleet45: `text_search.rs`, `panel.rs`, `hero.rs`, `states.rs`, `locales.rs`, `path_suffix.rs` (exact hashes in `exact-source-comparison.json`).
- Changed but without fixing the oracle contract: `u163a/view.rs` (only the replace_choices equality guard removed), `navigation.rs` (tree-row visibility mechanics, not picker-row geometry), `input_bar.rs` (attachment/command-menu refactor; workspace trigger behavior still routes to the same toggle), and `composer_view.rs` (CommandKey/Escape events removed).
- `main.rs` integration changed materially. `close_workspace_picker`, `toggle_workspace_picker`, and `add_workspace` are textually identical to fleet45; `workspace_choice_projection` and `sync_workspace_sessions` are not. The diff mechanically removes the only open-picker `picker.replace_choices(choices, cx)` publication, producing the new stale-open-picker defect. See `excerpts/fleet45-to-candidate-relevant-diff.txt`.

## Runtime freshness, serialization, and interaction

- Required manifest path: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`. It was absent for polls 1-12 and appeared at poll 13 (`manifest-poll.log`).
- Binary build time from manifest: `2026-11-29T08:54:13.563823+00:00`.
- `dsh` `/Users/devin/dsh-fleet50-runtime/dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370` matches manifest: `True`; size `57361360`; manifest mtime `2026-11-29T08:54:13.434853+00:00`.
- `dsh-gpui` `/Users/devin/dsh-fleet50-runtime/dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f` matches manifest: `True`; size `59251584`; manifest mtime `2026-11-29T08:54:13.474275+00:00`.
- Launch time: `2026-11-29T09:04:48.542744Z`; runtime finished: `2026-11-29T09:05:09.390148Z`.
- Runtime status: `completed`. Runtime lock: `/tmp/dsh50-runtime-lock`; this lane never steals an existing lock. Lock events/observations are in `runtime-lock-log.json` and `runtime-lock-observations.json`.
- Screenshots captured: `11`.
- Runtime seeding succeeded for alpha, beta, one/Shared, and two/Shared before launch; the initial capture shows all four workspace entries in the sidebar.
- Robust visual runtime findings: the chip click opens the picker; hover produces no fill; the open picker contains only selected alpha plus Add workspace, omitting beta and both Shared rows; no search field is visible; the popover is displaced into/below the composer flow rather than anchored at chip bottom +4px. See `runtime-interpretation.json`.
- Keyboard and outside-click probes are documented but not used as proof: the full-screen captures still show System Settings in the macOS menu bar after the frontmost call, and the outside-click sequence is state-ambiguous. Keyboard conclusions therefore rest on exact-source comparison, not those key events.
  - `01-initial-hero.png` at `2026-11-29T09:04:59.503606Z`, sha256 `7625542739720135065afeea011a6c2f453491ed5bb1adcd7c354d4ef564a493`, bytes `1492221`.
  - `01z-initial-center.png` at `2026-11-29T09:04:59.739699Z`, sha256 `5b0913e8015151d52481cdf76e3673702eee23cb340247c918e55c6e9bce5dc7`, bytes `26783`.
  - `02-chip-hover.png` at `2026-11-29T09:05:00.452623Z`, sha256 `dd845c9c9854d91a9d5b9d51179be561a10041954cdde894c30531e7ddf1577d`, bytes `15277`.
  - `03-picker-open-click.png` at `2026-11-29T09:05:01.574201Z`, sha256 `e423be4f63844ecd2d993fe10efa26a8ac7dccdde638fbc2b6d197550be92435`, bytes `1501891`.
  - `03z-picker-open.png` at `2026-11-29T09:05:01.789087Z`, sha256 `a49e8b2fbf07115c0c238b3fac1a552451cd91df7fbf622c5de5b1051e52b8bd`, bytes `34383`.
  - `04-after-escape.png` at `2026-11-29T09:05:02.555678Z`, sha256 `a49e8b2fbf07115c0c238b3fac1a552451cd91df7fbf622c5de5b1051e52b8bd`, bytes `34383`.
  - `05-after-outside-click.png` at `2026-11-29T09:05:04.391495Z`, sha256 `5d80948f6e34c5fd5b4c2e8b936d63baf571294a2df02032560d81ede668ec26`, bytes `25506`.
  - `06-after-composer-click.png` at `2026-11-29T09:05:05.407320Z`, sha256 `749effe85d2c85daf9eff530d7bd22524ea87b64a3926de2b8e4df58ba93ee17`, bytes `36139`.
  - `07-after-search-sha.png` at `2026-11-29T09:05:07.427464Z`, sha256 `749effe85d2c85daf9eff530d7bd22524ea87b64a3926de2b8e4df58ba93ee17`, bytes `36139`.
  - `08-after-search-enter.png` at `2026-11-29T09:05:08.287680Z`, sha256 `5a1a208ea5521c56e5b12f52801e9d5d78b3bde1657f3d5f86a53881341e43b8`, bytes `27028`.
  - `09-after-search-escape.png` at `2026-11-29T09:05:09.035906Z`, sha256 `5a1a208ea5521c56e5b12f52801e9d5d78b3bde1657f3d5f86a53881341e43b8`, bytes `27028`.

## Result

**FAIL — 19 defects and 7 passing comparisons.** All 14 fleet45 defects are residual at exact candidate `2af33fa`. Five additional lane defects were identified: stale open-picker rows after live workspace updates (a candidate regression), runtime omission of seeded non-active workspaces from the picker, plus three latent mismatches absent from the fleet45 taxonomy: pending pick never settling, missing loading cwd chip fallback, and Add footer exclusion from the arrow walk. No fleet45 defect was found fixed.

## Pass/fail matrix

| id | result | classification | severity/note |
|---|---:|---|---|
| `chip-base-geometry` | pass | unchanged-pass | Base chip geometry matches; hover behavior is separately failed. |
| `hero-row-container-geometry` | pass | unchanged-pass | The workspace/picker row container itself matches; agent-seat composition is separately failed. |
| `inert-composer-basic-open` | pass | unchanged-pass | Basic open gestures exist. Open-state toggle semantics fail separately. |
| `row-click-and-row-focused-keys` | pass | unchanged-pass | Only the row-focused subset matches. Search-focused and Tab semantics fail separately. |
| `six-row-scroll-height` | pass | unchanged-pass | Visible row count/height matches. |
| `search-copy-localized` | pass | unchanged-pass | Copy strings exist. Search/loading wiring defects are separate. |
| `path-suffix-disambiguation-present` | pass | unchanged-pass | Suffix projection exists; suffix geometry differs and is counted in row geometry. |
| `outside-click-and-focus-restoration` | fail | residual | high |
| `composer-trigger-toggles-closed-while-open` | fail | residual | medium |
| `empty-list-auto-plus-and-loading-missing` | fail | residual | high |
| `add-flow-busy-and-error-contract-missing` | fail | residual | high |
| `search-placeholder-and-initial-focus-wrong` | fail | residual | high |
| `search-keyboard-contract-missing` | fail | residual | critical |
| `add-footer-excluded-from-arrow-walk` | fail | new | medium |
| `query-not-reset-when-search-hides` | fail | residual | medium |
| `default-workspace-title-not-localized` | fail | residual | medium |
| `workspace-chip-loading-cwd-fallback-missing` | fail | new | medium |
| `pending-workspace-pick-never-settles` | fail | new | high |
| `fuzzy-search-semantics-diverge` | fail | residual | medium |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | high |
| `search-footer-no-results-geometry-mismatch` | fail | residual | medium |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | medium |
| `workspace-chip-hover-fill-missing` | fail | residual | low |
| `agent-preset-outside-hero-workspace-row` | fail | residual | medium |
| `open-picker-live-workspace-updates-regressed` | fail | new | medium |
| `runtime-picker-omits-seeded-workspaces` | fail | new | critical |

Machine-readable details: `static-matrix.json` and `pass-fail-matrix.json`. Exact oracle/Rust excerpts: `excerpts/`.

## Defect details and reproduction

### D1 — `runtime-picker-omits-seeded-workspaces` (critical; new)

**Oracle.** WorkspacePicker.tsx:82-85 reads every workspaceSnapshot.items entry and :120-135 turns those entries into picker rows; with the four seeded workspaces the oracle would list alpha, beta, and both Shared rows plus the pinned Add workspace action and would show search because workspaces.length > 1

**Rust candidate.** Runtime visual capture 03-picker-open-click.png/03z-picker-open.png shows only the selected alpha row and Add workspace, even though runtime-results.json records successful workspace/create RPCs for alpha, beta, one/Shared, and two/Shared and 01-initial-hero.png shows all four in the sidebar. The picker is closed in 05-after-outside-click.png and then visibly reconstructed in 06-after-composer-click.png, still with only alpha, so this is not merely the first open entity missing a live update. main.rs:10913-10925 intends to project every runtime.workspaces snapshot item, so the runtime integration state visible to the picker diverges from the sidebar/oracle contract

**Reproduction.** Seed four workspaces through workspace/create, launch dsh-gpui, wait until the sidebar lists all four, then click the hero workspace chip. At candidate 2af33fa the picker displays only alpha and Add workspace; beta and both Shared rows are absent, search is hidden, and those workspaces cannot be picked from this control. Close and reopen/reconstruct the picker; the rows are still absent.

### D2 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-465 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search

**Rust candidate.** u163a/view.rs:568 sets Enter arbitration, but candidate composer_view.rs:15-19 now exposes only DraftChanged/Submit and no CommandKey/Escape event at all; the picker subscription at u163a/view.rs:582-587 handles only DraftChanged. navigation.rs:308-311 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists

**Reproduction.** Type a filter in the search field, then press ArrowDown or Enter. Oracle moves into/selects the filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row. Candidate composer simplification changes the implementation but not the user-visible contract failure.

### D3 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113 disables all menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again

**Rust candidate.** u163a/view.rs:607-610 defines set_add_busy but exact-source grep finds no caller; footer on_click at :658 emits even when busy; main.rs:10960-11000 keeps busy internal and sends failure to show_workspace_message; :11154-11168 makes that a four-second notice. workspace_folder_error at u163a/view.rs:765 remains unused by main.rs

**Reproduction.** Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits/ignores racing gestures incorrectly and shows only transient text.

### D4 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 makes the anchor gesture open the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending

**Rust candidate.** main.rs:10935-10938 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection :10898-10928 unwraps missing snapshots to an empty list without phase; u163a/view.rs has no picker.loading rendering. ui-core derive_workspace_picker (states.rs:90-106) remains unreferenced by main.rs

**Reproduction.** Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover containing only Add workspace and never shows the loading state.

### D5 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor; :266-290 implements focus return

**Rust candidate.** main.rs:10891-10895 merely drops the picker entity; escape_key_down :9554-9564 delegates to close_drawer_surface :10649-10670, which handles terminal/settings/sidebar but omits the picker; exact-source grep finds no picker mouse-down-outside hook and close_workspace_picker has no focus restoration

**Reproduction.** Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Escape close from a row also strands focus because close_workspace_picker never restores it.

### D6 — `pending-workspace-pick-never-settles` (high; new)

**Oracle.** ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or the pick disappears from a ready list; :136-141 clears it when workspace selection fails

**Rust candidate.** main.rs:10903 gives pending_workspace_id permanent priority over located workspace state, and :10942 sets it on Pick; exact-source grep finds no later clear or failure rollback (the only None assignment is initialization at :6152)

**Reproduction.** Pick workspace A, then switch to/open a session in workspace B (or make the A connection fail). Oracle stops treating A as pending and shows/selects the actual workspace; Rust keeps pending A forever, so the chip and picker check can remain stuck on A.

### D7 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-37,43-120 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px

**Rust candidate.** main.rs:19496-19499 positions the picker with absolute top(30) left(20) inside the hero row as an ordinary child, with no deferred/anchored/z-index layer even though other shell popovers use deferred+anchored. panel.rs:62-88 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.

### D8 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch

**Rust candidate.** u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-42 confirms that second constructor argument is the placeholder. u163a/view.rs:603 instead calls focus_current on a row

**Reproduction.** Open a picker with two or more workspaces using the mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.

### D9 — `add-footer-excluded-from-arrow-walk` (medium; new)

**Oracle.** Menu.tsx:559-568 renders pinned footer entries inside the rows group; :629-630 puts that group in searchRows, useMenuSubmenu.ts:171 makes it the active list, and Menu.tsx:101-103 plus :482-497 arrow/Home/End-walk every enabled button, including Add workspace

**Rust candidate.** u163a/view.rs:630-665 renders Add workspace as a separate footer entity outside NavigationList; ui-prelude/navigation.rs:372-391 arrow/Home/End navigation indexes only NavigationList workspace rows and wraps at rows.len(), so the footer is unreachable by the picker arrow walk

**Reproduction.** Open a picker with at least one workspace and press ArrowDown repeatedly or End from the first row. Oracle eventually focuses the pinned Add workspace action; Rust cycles only workspace rows and never reaches Add workspace by arrows.

### D10 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow

**Rust candidate.** main.rs:19485-19502 closes the workspace row after picker placement and appends self.agent_preset_seat.clone() as the next child of the outer vertical stack. u117c/hero.rs:162-193 has a render_hero_workspace_row composition helper that accepts chip/menu/preset/options in one row, but main.rs does not reference it

**Reproduction.** Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.

### D11 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-224 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column

**Rust candidate.** ui-prelude/navigation.rs:25-26 defines 16x20 slots. :505-520 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%. Root row padding/gap/radius at :416-441 is otherwise close

**Reproduction.** Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D12 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** input-bar.client.spec.tsx:1820-1837 makes the inert capsule a repeated request-open control whose pointerdown cannot race outside close; ConversationContent.tsx:168 handles that request as setPickerOpen(true), not a toggle

**Rust candidate.** u119c/input_bar.rs:938-942 emits RequestWorkspace for every capsule click; main.rs:5078 and :5287 route capsule/chip gestures to toggle_workspace_picker; :10930-10934 closes whenever already open. InputBarFacts.workspace_picker_open at input_bar.rs:70 is not consumed in derive_input_bar

**Reproduction.** Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.

### D13 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved default-workspace to localized Default workspace

**Rust candidate.** main.rs:10915-10920 copies workspace.title raw into picker choices and :19417-19424 uses that raw title as the chip label. ui-core workspace_display_title (states.rs:19-24) exists in the exact candidate, but main.rs imports/calls neither it nor the u117c helper

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### D14 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; text-search src/index.ts:92-110 preserves case for camel humps and :183-205 scores subsequences only from word starts

**Rust candidate.** u163a/view.rs:696-702 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:163-172 prepares (stripped,folded), but :204-209 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps; current probe found 8 membership-mismatching and 8 order-mismatching ASCII queries in a 180-title probe

**Reproduction.** Name a workspace fooBar and search br or wsp for Workspace. Oracle matches the camel-hump subsequence; Rust does not because it lowercases away the hump before word-start analysis. With rows compactRelease and compactBar, query cpr ranks compactRelease first in the oracle but compactBar first in Rust. Fragments of opaque workspace ids can also match in Rust though not in the oracle.

### D15 — `open-picker-live-workspace-updates-regressed` (medium; new)

**Oracle.** WorkspacePicker.tsx:82 subscribes to useWorkspaces and :120-133 recomputes listed rows/search results from each snapshot while the menu is open

**Rust candidate.** At fleet45 main.rs updated an open picker with picker.replace_choices during sync_workspace_sessions. Exact candidate main.rs:11003-11058 retains no replace_choices call (marker is absent); WorkspacePicker receives choices only in its constructor at :10935-10938. The candidate diff mechanically removes the only live update call

**Reproduction.** Open the workspace picker, then create/rename/delete a workspace through another client or a backend update. Oracle updates the open rows; Rust keeps the initial rows until the picker is closed and reopened.

### D16 — `query-not-reset-when-search-hides` (medium; residual)

**Oracle.** WorkspacePicker.tsx:84-86 clears the query when the menu closes or showSearch becomes false

**Rust candidate.** u163a/view.rs:612-618 replaces choices without clearing query; :717 merely hides the search field when choices.len() <= 1

**Reproduction.** With two workspaces, filter to a query matching only one; remove the other workspace. Oracle reveals the surviving row without search. Rust can retain the invisible filter after hiding the only control that could clear it. At 2af33fa this is partly masked by the new stale-open-picker defect because main no longer publishes replacement choices.

### D17 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer with 3px spacing/hairline; :189-198 makes no-match status one 34px row

**Rust candidate.** u163a/view.rs:718-737 renders a 32px rounded bordered inset box with a 16px icon; :738-747 renders no results as a centered 72px block; :635-665 renders footer height 36, -4px horizontal margins, 12px horizontal padding, 8px gap, and a 16px plus icon; panel.rs:82-88 adds a border without oracle spacing geometry

**Reproduction.** Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. The dimensions and visual structure diverge.

### D18 — `workspace-chip-loading-cwd-fallback-missing` (medium; new)

**Oracle.** ConversationContent.tsx:102-121 resolves the chip top-down: pending pick, owning workspace, then the cwd folder-name bridge while workspaces are pending; ready/missing ownership falls back to placeholder

**Rust candidate.** main.rs:19417-19424 derives the chip label only by looking up selected_workspace_id in the currently projected workspace choices; when the workspace baseline/membership is pending there is no selected row and the chip falls through to Choose workspace. Exact candidate u117c/session.rs:410-505 already implements workspace_label, WorkspaceChipResolutionInput, and resolve_workspace_chip_title_for_language with the oracle flow, but main.rs has no reference to resolve_workspace_chip_title

**Reproduction.** Reopen or hydrate a blank session whose workspace list is still pending. Oracle temporarily labels the chip with the cwd folder name rather than flashing Choose workspace; Rust shows Choose workspace because it has no phase-aware cwd bridge.

### D19 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 applies interactive hover fill on hover and open

**Rust candidate.** u117c/hero.rs:53-55 applies that fill only when menu_open and supplies no .hover style; file is byte-identical to fleet45

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

## Passing comparisons

- `chip-base-geometry`: Base chip geometry matches; hover behavior is separately failed. Oracle: HeroShell.module.css:152-176: 28px min-height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, open fill Rust: u117c/hero.rs:36-78 implements the same base box/icons/open fill; file is byte-identical to fleet45
- `hero-row-container-geometry`: The workspace/picker row container itself matches; agent-seat composition is separately failed. Oracle: ConversationRoot.module.css:690-700: flex row, gap 2, margin-top 4, padding 0 16px 0 20px Rust: main.rs:19485-19495 uses flex items-center, gap 2, mt 4, pl 20, pr 16
- `inert-composer-basic-open`: Basic open gestures exist. Open-state toggle semantics fail separately. Oracle: input-bar.client.spec.tsx:1820-1837 requires pointer/Enter/Space and whole-capsule requests without document pointerdown Rust: u119c/input_bar.rs:866-875 maps Enter/Space to RequestWorkspace; :938-942 maps whole-card click to RequestWorkspace and focuses trigger
- `row-click-and-row-focused-keys`: Only the row-focused subset matches. Search-focused and Tab semantics fail separately. Oracle: Menu.tsx:405-420,431-497: rows activate, arrows/home/end walk, Escape closes when focus is in the menu Rust: ui-prelude/navigation.rs:299-311 emits activation on mouse click and row-focused keys; :382-391 implements picker up/down wrap, home/end, Enter/Space activation and row-focused Escape
- `six-row-scroll-height`: Visible row count/height matches. Oracle: WorkspacePicker.tsx:234 plus Menu.module.css:147-155 cap choices at six 34px rows Rust: ui-prelude/navigation.rs:22-23 uses height 34 and six visible rows; :331-334 applies min(row count,6)*34
- `search-copy-localized`: Copy strings exist. Search/loading wiring defects are separate. Oracle: WorkspacePicker.tsx:227-232 uses picker.search/picker.noResults; :242 uses picker.loading Rust: u163a/locales.rs:250-253 contains English Add workspace/Search workspaces/Loading workspaces/No matching workspaces
- `path-suffix-disambiguation-present`: Suffix projection exists; suffix geometry differs and is counted in row geometry. Oracle: WorkspacePicker.tsx:127-146 computes distinguishingPathSuffixes and renders title plus suffix Rust: u163a/view.rs:670-688 computes distinguishing_path_suffixes and projects detail onto WorkspaceChoice rows

## Mechanical fuzzy-search probe

`search-oracle-rust-comparison.json` compares the oracle `TextSearchIndex` with a direct ASCII reimplementation of the exact Rust algorithm over `180` titles and `154` queries. It found `8` membership-mismatching and `8` ordering-mismatching queries. Minimal confirmed examples: oracle matches `fooBar` for `br` and `Workspace` for `wsp`; Rust does not. Oracle ranks `compactRelease` before `compactBar` for `cpr`; Rust reverses them.

## Artifact inventory

- `01-initial-hero.png`
- `01z-initial-center.png`
- `02-chip-hover.png`
- `03-picker-open-click.png`
- `03z-picker-open.png`
- `04-after-escape.png`
- `05-after-outside-click.png`
- `06-after-composer-click.png`
- `07-after-search-sha.png`
- `08-after-search-enter.png`
- `09-after-search-escape.png`
- `__pycache__`
- `build-manifest.json`
- `candidate-diff-stat.txt`
- `commands.log`
- `compare-search.py`
- `dsh-gpui.stderr.log`
- `dsh-gpui.stdout.log`
- `exact-source-comparison.json`
- `excerpts`
- `finalize.stderr`
- `finalize.stdout`
- `finalize_report.py`
- `integrate_runtime_findings.py`
- `macgui.py`
- `manifest-poll.log`
- `pass-fail-matrix.json`
- `pngprobe.py`
- `poll_manifest.sh`
- `runtime-actions.jsonl`
- `runtime-driver.exitcode`
- `runtime-driver.stderr.log`
- `runtime-driver.stdout.log`
- `runtime-interpretation.json`
- `runtime-lock-log.json`
- `runtime-lock-observations.json`
- `runtime-preflight.json`
- `runtime-results.json`
- `runtime_validate.py`
- `search-oracle-rust-comparison.json`
- `search-probe.stderr`
- `seed-settings.json`
- `static-grep-evidence.txt`
- `static-matrix.json`
- `static-validate-output.json`
- `static-validate.stderr`
- `static_validate.py`
- `evidence.md`
- `result.json`

## Cleanup and constraints

No product source was edited; no commits, pushes, or PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Exact-source temporary extraction under `/tmp/fleet50-picker-src` and runtime temp state under `/tmp/dsh50-choose-workspace-picker-runtime` are removed before completion. No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
