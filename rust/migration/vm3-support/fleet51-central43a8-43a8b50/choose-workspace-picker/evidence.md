# choose-workspace-picker — fleet51 central 43a8b500 validation
## Verdict
**FAIL — 16 active defects, 7 passing comparisons, 0 fleet45 defects fixed.** Exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` still diverges from the TypeScript/React oracle in picker dismissal/focus, trigger arbitration, empty/loading/add flows, search keyboard and fuzzy semantics, live row updates, plus-action keyboard reachability, placement, and row/footer/chip geometry. Two defects are **new regressions at 43a8b500** (`pending-workspace-pick-never-settles`, `workspace-rows-do-not-update-live-while-open`); one prior fleet45 item is stale because the live-update regression makes its reproduction unreachable.
## Provenance and exact-source method
- Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; all Rust evidence uses `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>`, never the mutable parent checkout. `repository-provenance.txt` confirms the object is a commit.
- Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` with a clean status.
- Exact numbered excerpts: `excerpts/rust-key-excerpts.txt`, `excerpts/oracle-key-excerpts.txt`, `excerpts/fleet48-live-refresh-removed.txt`, and `excerpts/fleet48-pending-clear-removed.txt`.
- Mechanical scans and blob/region hashes: `exact-source-comparison.json`; fuzzy-search probe: `search-oracle-rust-comparison.json`.
- The close/toggle region hash differs from fleet48 because the candidate removed the hint-aware selection expression, but the failure-causing close/toggle statements are still present verbatim. Hero row, inputbar trigger region, and WorkspacePicker render region are byte-identical to fleet48.

## Runtime freshness and serialization
- Manifest build time: `2026-11-29T09:24:01.185045+00:00`; candidate matches. Before launch the lane verified sha256 and recorded size/mtime in `runtime-preflight.json`.
- Runtime driver: `runtime_validate.py`; exact command in `commands.log`. It uses atomic `mkdir /tmp/dsh51-runtime-lock`, writes owner and pid, never steals a lock, kills only its temp-tree processes, removes `/tmp/dsh51-choose-workspace-picker-runtime`, and releases only its own lock.
- Runtime status: `completed`; launched=`True` at `2026-11-29T09:44:59.544370Z`, finished `2026-11-29T09:45:22.694868Z`, screenshots=`11`, fatal=`None`.
- Screenshot inventory with sha256/timestamps is in `runtime-results.json` and `runtime-actions.jsonl`.

## Runtime observations

Completed runtime used exact hash-verified binaries built `2026-11-29T09:24:01.185045+00:00`; lock acquired `2026-11-29T09:44:59.000475Z`, launch `2026-11-29T09:44:59.544370Z`, screenshots `2026-11-29T09:45:10.499589Z` through `2026-11-29T09:45:22.335485Z`, lock released `2026-11-29T09:45:22.694741Z`. Temporary runtime state removed: `True`.

- **picker-opens-and-selected-alpha-row-plus-footer-render** (`03-picker-open-click.png`, `03z-picker-open.png`; confidence high): 
- **workspace-chip-hover-fill-visually-absent** (`01z-initial-center.png`, `02-chip-hover.png`; confidence high): 02 was captured after the hover move and the chip remains unfilled.
- **picker-is-occluded-by-composer** (`03-picker-open-click.png`, `03z-picker-open.png`; confidence high): The sidebar proves four workspaces exist, but the composer paints over the popover; only the bottom/last alpha row and Add workspace footer emerge below it. This confirms the fixed-offset/z-order placement defect.
- **expected-search-click-target-is-composer-not-picker-search** (`07-after-search-sha.png`, `08-after-search-enter.png`, `09-after-search-escape.png`; confidence high): At 09:45:19 the driver clicked the geometrically expected search area. Because the composer occludes the picker, the text 'sha' entered the composer. Enter submitted/navigated away rather than activating a picker row.

Runtime limitations: the Escape key interaction is not used as product evidence because synthesized-key delivery was uncertain; the outside-click sequence was contaminated by the already-proven chip-toggle defect; and the seeded blank was already attached to alpha, so it did not exercise the oracle's unsettled inert-composer state. These limitations do not weaken the exact-source defects. Full machine-readable interpretation: `runtime-interpretation.json`.

## Pass/fail matrix

| id | result | classification | severity/note |
|---|---:|---|---|
| `chip-base-geometry` | pass | unchanged-pass | Base chip geometry matches; hover behavior is separately failed. |
| `hero-row-container-geometry` | pass | unchanged-pass | Container geometry matches; agent-seat composition is separately failed. |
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
| `pending-workspace-pick-never-settles` | fail | new | high |
| `workspace-rows-do-not-update-live-while-open` | fail | new | high |
| `plus-action-not-in-arrow-navigation` | fail | newly-identified | medium |
| `default-workspace-title-not-localized` | fail | residual | medium |
| `fuzzy-search-semantics-diverge` | fail | residual | medium |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | high |
| `search-footer-no-results-geometry-mismatch` | fail | residual | medium |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | medium |
| `workspace-chip-hover-fill-missing` | fail | residual | low |
| `agent-preset-outside-hero-workspace-row` | fail | residual | medium |

### Stale fleet45 overlap

- `query-not-reset-when-search-hides` — **stale-subsumed-by-live-update-regression**. The non-clearing replace_choices implementation still exists at u163a/view.rs:612-615, but at exact 43a8b500 no main.rs caller remains. Because workspace rows never update while the picker is open, choices.len() cannot shrink beneath the search threshold in a live picker; the fleet45 reproduction is unreachable. The active user-visible failure is the new live-row-staleness defect, not a currently observable hidden-query defect.

## Passing comparisons

### chip-base-geometry

Oracle: HeroShell.module.css:152-176: 28px min-height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, open fill

Rust candidate: u117c/hero.rs:36-78 implements the same base box/icons/open fill; file blob is unchanged since fleet45/fleet48

Note: Base chip geometry matches; hover behavior is separately failed.

### hero-row-container-geometry

Oracle: ConversationRoot.module.css:690-700: flex row, align center, gap 2, margin-top 4, padding 0 16px 0 20px

Rust candidate: main.rs:19732-19741 uses flex items-center, gap 2, w-full, mt 4, pl 20, pr 16

Note: Container geometry matches; agent-seat composition is separately failed.

### inert-composer-basic-open

Oracle: input-bar.client.spec.tsx:1820-1837 requires pointer/Enter/Space and whole-capsule requests without document pointerdown

Rust candidate: u119c/input_bar.rs:866-876 maps Enter/Space to RequestWorkspace; :938-942 maps capsule click to RequestWorkspace and focuses trigger

Note: Basic open gestures exist. Open-state toggle semantics fail separately.

### row-click-and-row-focused-keys

Oracle: Menu.tsx:405-420,431-497: rows activate, arrows/home/end walk, Escape closes when focus is in the menu

Rust candidate: ui-prelude/navigation.rs:299-311 emits activation on mouse click and row key dispatch; :372-392 implements picker up/down wrap, home/end, Enter/Space activation and row-focused Escape

Note: Only the row-focused subset matches. Search-focused and Tab semantics fail separately.

### six-row-scroll-height

Oracle: WorkspacePicker.tsx:234 plus Menu.module.css:147-155 cap choices at six 34px rows

Rust candidate: ui-prelude/navigation.rs:21-23 uses height 34 and six visible rows; :331-334 applies min(row count,6)*34

Note: Visible row count/height matches.

### search-copy-localized

Oracle: WorkspacePicker.tsx:227-232 uses picker.search/picker.noResults; :242 uses picker.loading

Rust candidate: u163a/locales.rs:250-253 has English Add workspace/Search workspaces/Loading workspaces/No matching workspaces

Note: Copy strings exist. Search/loading wiring defects are separate.

### path-suffix-disambiguation-present

Oracle: WorkspacePicker.tsx:127-146 computes distinguishingPathSuffixes and renders title plus suffix

Rust candidate: u163a/view.rs:670-688 computes distinguishing_path_suffixes and projects detail onto WorkspaceChoice rows

Note: Suffix projection exists; suffix geometry differs and is counted in row geometry.

## Active defects and reproduction

### D1 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor; :266-290 implements focus return

**Rust candidate.** main.rs:11070-11075 merely drops the picker entity and contains no focus restoration. Exact scan finds no on_mouse_down_out in u163a/view.rs or ui-prelude/panel.rs; the only main.rs mouse-down-out handlers are unrelated sidebar/terminal/right-sidebar surfaces. navigation.rs row Escape emits Dismiss but main.rs:11129 only closes.

**Reproduction.** Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Press Escape with a row focused: the popover closes but focus is not returned to the chip/capsule.

### D2 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** input-bar.client.spec.tsx:1820-1837 makes the inert capsule a repeated request-open control whose pointerdown cannot race outside close

**Rust candidate.** u119c/input_bar.rs:938-942 emits RequestWorkspace for every capsule click, but main.rs:5243 and :5452 route chip/capsule gestures to toggle_workspace_picker; main.rs:11109-11113 closes whenever already open

**Reproduction.** Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.

### D3 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 makes the anchor gesture open the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending

**Rust candidate.** main.rs:11114-11116 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection :11077-11106 unwraps a missing snapshot to an empty list without phase. u163a/view.rs has no picker.loading render. ui-core derive_workspace_picker helper states.rs:90-106 exists but is not referenced by main.rs

**Reproduction.** Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover with a 72px “No matching workspaces” block plus Add workspace and never shows the loading state.

### D4 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113 disables all menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again

**Rust candidate.** u163a/view.rs:607-610 defines set_add_busy but exact scan finds no caller in main.rs; footer on_click at :658 emits even when busy. main.rs:11139-11179 keeps busy internal and sends failure to show_workspace_message; :11333-11345 makes that a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused by main.rs

**Reproduction.** Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits or silently ignores racing gestures incorrectly and shows only transient text.

### D5 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch

**Rust candidate.** u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-47 stores that second constructor argument as placeholder. u163a/view.rs:603 instead calls focus_current on a row

**Reproduction.** Mouse-open picker with multiple workspaces. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.

### D6 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-465 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search

**Rust candidate.** u163a/view.rs:566-568 sets Enter arbitration true, so composer_view.rs:89-114 consumes Enter without Submit. composer_view.rs:15-19 now exposes only DraftChanged/Submit and no CommandKey/Escape event; the picker subscription at u163a/view.rs:582-587 handles only DraftChanged. navigation.rs:299-311 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists

**Reproduction.** Type a filter then press ArrowDown or Enter. Oracle moves into/selects filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.

### D7 — `pending-workspace-pick-never-settles` (high; new)

**Oracle.** ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after a failed selection

**Rust candidate.** main.rs:11121 sets pending_workspace_id before start_workspace_session, but exact scan finds no pending_workspace_id = None anywhere at 43a8b500. start_workspace_session :10870-10895 installs runtime or records the error without updating the shell. Fleet48 main.rs:10788-10809 cleared the pending id on both success and failure

**Reproduction.** Pick a workspace whose session creation fails, or pick one successfully and then switch to a session in another workspace. Oracle drops the temporary pending override; Rust keeps the first picked workspace as the chip/selected row indefinitely, so the picker misrepresents the actual session workspace.

### D8 — `workspace-rows-do-not-update-live-while-open` (high; new)

**Oracle.** WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open

**Rust candidate.** main.rs:11114-11116 snapshots choices only when toggle_workspace_picker constructs the entity. Exact scan finds no replace_choices call anywhere in main.rs. In fleet48 main.rs:11157-11162 sync_workspace_sessions still updated an open picker; that refresh block is absent at 43a8b500

**Reproduction.** Open the picker, then add/rename/remove a workspace through another client or a backend stream while it remains open. Oracle rows and selection update live; Rust keeps the stale initial row set and can offer a deleted id or omit the new workspace.

### D9 — `plus-action-not-in-arrow-navigation` (medium; newly-identified)

**Oracle.** Menu.tsx:559-568 renders footer entries inside the searchable row group and :482-497 walks every button in that group with Arrow/Home/End; WorkspacePicker.tsx:226 pins Add workspace in that footer

**Rust candidate.** u163a/view.rs:627-668 renders Add workspace as a separate footer entity outside NavigationList. navigation.rs:382-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action

**Reproduction.** Open a picker with several workspaces, focus the last workspace row, and press ArrowDown. Oracle moves to Add workspace before wrapping; Rust wraps directly to the first workspace row, making the plus action unreachable by arrow keys. Root cause preexisted fleet45 but was not called out in its matrix.

### D10 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved default-workspace to localized Default workspace

**Rust candidate.** main.rs:11097-11100 copies workspace.title raw into picker choices and :19664-19670 uses that raw title as the chip label. ui-core workspace_display_title states.rs:19-24 exists, but exact scan finds no main.rs reference

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### D11 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; text-search src/index.ts:92-110 preserves case for camel humps and :183-205 scores subsequences only from word starts

**Rust candidate.** u163a/view.rs:696-699 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:163-172 prepares (stripped,folded), but :204-210 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps. Independent probe search-oracle-rust-comparison.json at this lane found 8 membership-mismatching and 8 ordering-mismatching ASCII queries in a 180-title/154-query corpus

**Reproduction.** Name a workspace fooBar and search br, or Workspace and search wsp: oracle matches the camel-hump subsequence; Rust does not. With rows compactRelease and compactBar, query cpr ranks differently. Opaque id fragments also match only in Rust.

### D12 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-37,43-120 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px

**Rust candidate.** main.rs:19743-19746 positions the picker with absolute top(30) left(20) inside the hero row. panel.rs:62-88 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.

### D13 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer with 3px spacing/hairline; :189-198 makes no-match status one 34px row

**Rust candidate.** u163a/view.rs:718-737 renders a 32px rounded bordered inset box with a 16px icon; :738-747 renders no results as a centered 72px block; :635-665 renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; panel.rs:82-88 adds a border without oracle spacing geometry

**Reproduction.** Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. Dimensions and visual structure diverge.

### D14 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-224 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column

**Rust candidate.** ui-prelude/navigation.rs:21-26 defines 16x20 slots. :499-520 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%

**Reproduction.** Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D15 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 applies interactive hover fill on hover and open

**Rust candidate.** u117c/hero.rs:53-55 applies that fill only when menu_open and supplies no .hover style

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### D16 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow

**Rust candidate.** main.rs:19732-19748 closes the workspace row after picker placement and :19749 appends self.agent_preset_seat.clone() as the next child of the outer vertical stack. u117c/hero.rs:162-193 has a render_hero_workspace_row composition helper that accepts chip/menu/preset/options in one row, but exact scan finds no main.rs reference

**Reproduction.** Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.

## Mechanical fuzzy-search probe

Deterministic corpus: 180 titles, 154 queries; membership mismatches `8`, ordering mismatches `8`. Examples include `br` missing camel-hump matches such as `fooBar` in Rust and `wsp` missing `Workspace`. Full machine-readable examples: `search-oracle-rust-comparison.json`.

## Artifact inventory

- `01-initial-hero.png` (1494249 bytes)
- `01z-initial-center.png` (27305 bytes)
- `02-chip-hover.png` (15051 bytes)
- `03-picker-open-click.png` (1505891 bytes)
- `03z-picker-open.png` (33125 bytes)
- `04-after-escape.png` (33125 bytes)
- `05-after-outside-click.png` (24409 bytes)
- `06-after-composer-click.png` (24449 bytes)
- `07-after-search-sha.png` (28476 bytes)
- `08-after-search-enter.png` (7994 bytes)
- `09-after-search-escape.png` (7994 bytes)
- `__pycache__/`
- `build-manifest.json` (715 bytes)
- `check-one-search.ts` (456 bytes)
- `commands.log` (2630 bytes)
- `compare-search.py` (4026 bytes)
- `compare-search.stderr.log` (0 bytes)
- `dsh-gpui.stderr.log` (213 bytes)
- `dsh-gpui.stdout.log` (83 bytes)
- `evidence.md` (21765 bytes)
- `exact-source-comparison.json` (8021 bytes)
- `excerpts/`
- `macgui.py` (2638 bytes)
- `repository-provenance.txt` (99 bytes)
- `result.json` (16026 bytes)
- `runtime-actions.jsonl` (4910 bytes)
- `runtime-driver.exitcode` (2 bytes)
- `runtime-driver.stderr.log` (0 bytes)
- `runtime-driver.stdout.log` (0 bytes)
- `runtime-interpretation.json` (2869 bytes)
- `runtime-lock-log.json` (1869 bytes)
- `runtime-preflight.json` (901 bytes)
- `runtime-results.json` (6976 bytes)
- `runtime_validate.py` (13067 bytes)
- `search-oracle-rust-comparison.json` (4776 bytes)
- `seed-settings.json` (1646 bytes)
- `static-matrix.json` (18606 bytes)
- `static-validate.stderr` (0 bytes)
- `static-validate.stdout` (1130 bytes)
- `static_validate.py` (29095 bytes)
- `write-reports.stdout` (0 bytes)
- `write_reports.py` (9140 bytes)

## Cleanup and constraints

No product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Runtime temporary state is deleted by the driver (`temp_removed` in runtime-results when it completes). `/tmp/search-cases.json` and `/tmp/eval-oracle-search.ts` were removed after the deterministic probe. Only screenshots/logs/JSON/scripts/small numbered source excerpts are in this artifact directory.
