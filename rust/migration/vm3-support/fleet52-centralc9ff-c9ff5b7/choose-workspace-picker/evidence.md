# choose-workspace-picker validation — fleet52 central c9ff5b75
Generated: 2026-11-29T10:33:00Z
## Scope and provenance
- Lane: `choose-workspace-picker`.
- Candidate: exact commit `c9ff5b7565c004d124b2c523119c712b01256938` (`git cat-file` verified as a commit; subject `Reuse shared Agent presets cards in the browser`).
- Oracle: TypeScript/React working tree at commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, the same oracle commit used by fleet45.
- Static evidence uses `git show c9ff5b7565c004d124b2c523119c712b01256938:path` only. The mutable parent checkout was never treated as candidate source.
- Binary manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` is present, matches the candidate, and both binary hashes/sizes match. Binary build time: `2026-11-29T09:59:45.796335+00:00`; verification time: `2026-11-29T10:07:16.863041Z`.
- No product source was edited; no branch was switched; no commit/push/PR; no cargo build/test/dependency install/worktree was performed.

## Executive result
**FAIL — 16 user-visible defects.** Six narrower geometry/behavior cells pass, but the core picker contract remains divergent. Fourteen fleet45 failures remain residual at c9ff5b75; the open-picker live-update defect and the blank-composer workspace-trigger posture failure are newly separated/confirmed in this validation. The exact Rust picker implementation `u163a/view.rs` is byte-for-byte unchanged from fleet45 except removal of the unused `replace_choices` equality guard (`u163a-view-fleet45-to-c9ff.diff`). Central c9ff5b75 did not wire the existing ui-core picker decision/default-title helpers into GPUI integration.

## Pass/fail matrix
| cell | result | fleet45 overlap | note |
|---|---:|---|---|
| `chip-base-geometry` | pass | unchanged-pass | Base chip geometry matches; hover behavior is separately failed. |
| `hero-row-container-geometry` | pass | unchanged-pass | Container geometry matches; composition of the agent preset is separately failed. |
| `blank-composer-workspace-trigger-posture-missing` | fail | new | high severity |
| `row-click-and-row-focused-keys` | pass | unchanged-pass | Only the row-focused subset matches. Search-focused and Tab semantics fail separately. |
| `six-row-scroll-height` | pass | unchanged-pass | Visible row count/height matches. |
| `search-copy-localized` | pass | unchanged-pass | Copy strings exist. Placeholder wiring/loading defects are separate. |
| `path-suffix-disambiguation-present` | pass | unchanged-pass | Suffix projection exists; suffix geometry differs and is counted in row geometry. |
| `outside-click-and-focus-restoration` | fail | residual | high severity |
| `composer-trigger-toggles-closed-while-open` | fail | residual | medium severity |
| `empty-list-auto-plus-and-loading-missing` | fail | residual | high severity |
| `add-flow-busy-and-error-contract-missing` | fail | residual | high severity |
| `search-placeholder-and-initial-focus-wrong` | fail | residual | high severity |
| `search-keyboard-contract-missing` | fail | residual | critical severity |
| `query-not-reset-when-search-hides` | fail | residual | medium severity |
| `open-picker-not-live-to-workspace-changes` | fail | new | medium severity |
| `default-workspace-title-not-localized` | fail | residual | medium severity |
| `fuzzy-search-semantics-diverge` | fail | residual | medium severity |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | high severity |
| `search-footer-no-results-geometry-mismatch` | fail | residual | medium severity |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | medium severity |
| `workspace-chip-hover-fill-missing` | fail | residual | low severity |
| `agent-preset-outside-hero-workspace-row` | fail | residual | medium severity |

Machine-readable details: `static-matrix.json` and `pass-fail-matrix.json` (same matrix; the latter adds runtime evidence metadata). Exact oracle excerpts: `oracle-key-excerpts.txt`; exact candidate excerpts: `candidate-key-excerpts.txt`; integration grep proof: `static-grep-evidence.txt`.

## Defect details and reproduction

### D1 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:266-290 implements focus return; :375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor

**Rust candidate c9ff5b75.** main.rs:11071-11076 merely drops the picker entity; main.rs:9728-9737 Escape closes drawer surfaces only; exact grep has no picker on_mouse_down_out handler and close_workspace_picker has no focus restoration

**Reproduction.** Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Escape close from a row also strands focus because close_workspace_picker never restores it.

### D2 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** ConversationContent.tsx:163-169 sets pickerOpen true for onRequestWorkspace; input-bar oracle tests pin repeated request-open behavior

**Rust candidate c9ff5b75.** u119c/input_bar.rs:939-943 emits RequestWorkspace for every capsule click, but main.rs:5243 routes it to toggle_workspace_picker; main.rs:11110-11114 closes whenever already open

**Reproduction.** Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.

### D3 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 opens the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending

**Rust candidate c9ff5b75.** main.rs:11115-11117 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection at main.rs:11078-11107 unwraps missing snapshots to an empty list without phase; u163a/view.rs has no picker.loading rendering. ui-core derive_workspace_picker (states.rs:90-107) is unreferenced outside tests

**Reproduction.** Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover containing only Add workspace and never shows the loading state.

### D4 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113 disables menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again

**Rust candidate c9ff5b75.** u163a/view.rs:607-610 defines set_add_busy but exact grep shows no caller; footer click at :659 emits even when busy; main.rs:11140-11179 keeps busy internal and reports failure through show_workspace_message; main.rs:11334-11346 makes that a four-second notice. workspace_folder_error at u163a/view.rs:765 is unused

**Reproduction.** Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits/ignores racing gestures incorrectly and shows only transient text.

### D5 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch

**Rust candidate c9ff5b75.** u163a/view.rs:566-570 constructs ComposerInput::new(Draft::new(""), "", cx), so the placeholder is empty; :604 instead calls focus_current on a row

**Reproduction.** Open a picker with two or more workspaces using the mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.

### D6 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-472 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search

**Rust candidate c9ff5b75.** u163a/view.rs:568 sets Enter arbitration, and composer_view.rs:87-117 consumes Enter, but the picker subscription at u163a/view.rs:583-588 handles only DraftChanged. navigation.rs:309-313 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists

**Reproduction.** Type a filter in the search field, then press ArrowDown or Enter. Oracle moves into/selects the filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.

### D7 — `query-not-reset-when-search-hides` (medium; residual)

**Oracle.** WorkspacePicker.tsx:84-86 clears the query when the menu closes or showSearch becomes false

**Rust candidate c9ff5b75.** u163a/view.rs:612-615 replaces choices without clearing query; :718 hides the search field when choices.len() <= 1

**Reproduction.** With two workspaces, filter to a query matching only one; remove the other workspace while the picker is live. Oracle reveals the surviving row without search. Rust either retains an invisible filter or, in the GPUI integration, never applies the choice removal at all.

### D8 — `open-picker-not-live-to-workspace-changes` (medium; new)

**Oracle.** WorkspacePicker.tsx:82-133 derives rows from the live useWorkspaces hook on every render; Menu rows update while open

**Rust candidate c9ff5b75.** main.rs:11115-11117 snapshots choices only when constructing the picker. replace_choices at u163a/view.rs:612-615 has no caller in the exact tree, so additions/removals/rename/selection changes are not projected into an already-open picker

**Reproduction.** Open the picker, then add/remove/rename a workspace from another surface or allow a pending workspace list to settle. Oracle updates the open rows; Rust keeps the construction-time list until the picker is closed and reopened.

### D9 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; the reserved default-workspace maps to localized Default workspace

**Rust candidate c9ff5b75.** main.rs:11093-11104 copies workspace.title raw into picker choices and main.rs:19665-19671 uses that raw title as the chip label. workspace_display_title exists in ui-core states.rs:18-26 and u117c/session.rs:421 but is not referenced by main.rs

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### D10 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; util/text-search preserves case for camel humps and scores subsequences only from word starts

**Rust candidate c9ff5b75.** u163a/view.rs:692-705 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:169-172 prepares (stripped,folded), but :205-210 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps; probe found 8 membership and 8 ordering mismatches

**Reproduction.** Name a workspace fooBar and search br or wsp for Workspace. Oracle matches the camel-hump subsequence; Rust does not because it lowercases away the hump before word-start analysis. With rows compactRelease and compactBar, query cpr ranks compactRelease first in the oracle but compactBar first in Rust. Opaque workspace-id fragments also match in Rust though not in the oracle.

### D11 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-36,43-127 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search at :181-183), maximum 360px

**Rust candidate c9ff5b75.** main.rs:19744-19747 positions the picker with absolute top(30) left(20) inside the hero row. panel.rs:54-90 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.

### D12 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer spacing/hairline; :189-198 makes no-match status one 34px row

**Rust candidate c9ff5b75.** u163a/view.rs:719-738 renders a 32px rounded bordered inset box with a 16px icon; :739-748 renders no results as a centered 72px block; :636-668 renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; panel.rs:83-89 adds a border without oracle spacing geometry

**Reproduction.** Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. The dimensions and visual structure diverge.

### D13 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-234 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column

**Rust candidate c9ff5b75.** ui-prelude/navigation.rs:26-27 defines 16x20 slots. :500-521 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%. Root row padding/gap/radius at :417-442 is otherwise close

**Reproduction.** Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D14 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 applies interactive hover fill on hover and open

**Rust candidate c9ff5b75.** u117c/hero.rs:54-56 applies that fill only when menu_open and supplies no .hover style

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### D15 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow

**Rust candidate c9ff5b75.** main.rs:19734-19749 closes the workspace row after picker placement and appends self.agent_preset_seat.clone() as the next child of the outer vertical stack at :19750. u117c/hero.rs:162-195 has render_hero_workspace_row but main.rs does not reference it

**Reproduction.** Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.

### D16 — `blank-composer-workspace-trigger-posture-missing` (high; new)

**Oracle.** ConversationContent.tsx:153-168 makes the no-session hero composer inert, passes `placeholder.workspace` (`Choose a workspace to start`, locales.ts:431), and supplies `onRequestWorkspace`; InputBar.tsx:169,359-364,461-464 turns the capsule into the workspace trigger.

**Rust candidate c9ff5b75.** main.rs:12127-12131 resets a New Session and focuses the composer editor unconditionally. main.rs:19008-19011 chooses only hero/default placeholder copy and :19084 always installs that owner placeholder, so the workspace-trigger posture does not use `placeholder.workspace`. Although u119c/input_bar.rs:866-876,938-943 contains trigger mechanics, the integrated sessionless blank hero does not deliver the oracle behavior.

**Reproduction.** Seed workspaces but no session, open the blank New Session hero, and click the composer capsule. Oracle shows “Choose a workspace to start” and opens the picker. In the c9ff5b75 runtime pass, `01z-initial-center.png` shows the ordinary hero placeholder; after a verified closed baseline (`05z-after-chip-toggle-close.png`), the capsule click leaves the picker closed (`06-after-composer-click.png`).

## Mechanical fuzzy-search probe
`compare-search.py` was re-run for this lane against the live oracle implementation. `search-oracle-rust-comparison.json` reports 8 membership-mismatching and 8 order-mismatching ASCII queries out of 154 queries over 180 deterministic titles. Minimal reproduced mismatches remain `br` matching `fooBar` in the oracle but not Rust, `wsp` matching `Workspace` in the oracle but not Rust, and reversed ordering for `cpr` over `compactRelease`/`compactBar`. This directly confirms the exact candidate source-level case-loss defect in `ui-core/src/workspace/text_search.rs`.

## Runtime evidence

Freshness was verified before launch from `/Users/devin/dsh-fleet52-runtime/build-manifest.json`: `candidate_commit` is exactly `c9ff5b7565c004d124b2c523119c712b01256938`; `built_at` is `2026-11-29T09:59:45.796335+00:00`; both SHA-256 values matched (`dsh` `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, `dsh-gpui` `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`). The final sessionless interaction pass acquired `/tmp/dsh52-runtime-lock` at `2026-11-29T10:26:26.202253Z` (owner pid 81741), seeded four workspaces and deliberately no session, launched `/Users/devin/dsh-fleet52-runtime/dsh-gpui` pid 82020 at `2026-11-29T10:26:47.223917Z`, captured screenshots from `10:26:58` through `10:27:13`, quit with status 0, removed `/tmp/dsh52-choose-workspace-picker-runtime`, and released the lock at `2026-11-29T10:27:13.817963Z`. No other lane's lock was stolen.

Machine-readable action/hashing evidence is in `runtime-actions.jsonl` and interpretation in `runtime-analysis.json`. Direct visual/behavioral results:

1. `01-initial-hero.png`/`01z-initial-center.png`: the seeded sessionless blank hero renders chip `Shared` but ordinary hero placeholder text, not oracle `Choose a workspace to start` (D16).
2. `02-chip-hover.png`: the hovered chip remains transparent; `03z-picker-open.png` shows the separate pressed/open fill. This confirms D14 visually.
3. `03-picker-open-click.png`/`03z-picker-open.png`: clicking the chip opens the picker, but the composer card paints over the upper/search part of the popover; only the lower `alpha` row and `Add workspace...` footer remain visible. This corroborates D11 and follows the exact source order: the inline picker child is emitted at `main.rs:19743-19747` before the composer sibling at `main.rs:19749-19764`, whereas the oracle portal uses fixed anchoring and `z-index: 1100` (`Menu.module.css:43-59`).
4. `04-after-escape.png` is byte-for-byte identical to `03z-picker-open.png` (SHA-256 `0797493a758af363dd03a53e66cc1ca35c7855dfb9eb4839062ba012587e9d71`): Escape did not close or visibly alter the picker.
5. `05-after-outside-click.png` is also byte-for-byte identical after a neutral outside click at window-relative `(0.78,0.79)`: outside click did not close the picker. `05z-after-chip-toggle-close.png` then shows that clicking the chip itself did close it, validating the coordinates and establishing a closed baseline.
6. `06-after-composer-click.png`: after that verified closed baseline, clicking inside the composer capsule still leaves the picker closed. In the oracle sessionless blank hero this inert capsule is a workspace trigger and opens the picker; this is runtime confirmation of D16. D2's repeated-open force/toggle defect remains separately proven by exact static wiring.
7. `06z-before-search.png` matches the open-picker image after reopening. `07-after-search-sha.png`, `08-after-search-enter.png`, and `09-after-search-escape.png` are byte-for-byte identical (`38fb24f3424fd27b4ccee2b016d4f5eb943e29cd4253a961f7012f905746cb33`) after typing `sha`, pressing Enter, and pressing Escape; neither Enter nor Escape closes/changes the popover. This corroborates the search keyboard defect, whose exact source cause is independently proven.
8. Additional unscored anomaly: in pass3 the chip reads `Shared` while the visible `alpha` row appears checked. Because upper rows are occluded and the draft/session representation is ambiguous, this is recorded in `runtime-analysis.json` but not counted as a defect without a tighter reproduction.

Harness note: the first runtime attempt reached the seeded UI but terminated before interaction because the copied `macgui.py` lacked 64-bit CoreGraphics ctypes signatures and segfaulted on mouse move. That harness fault was fixed locally in the artifact script and is archived in `runtime-results-initial-harness-failure.json`/`runtime-actions-initial-harness-failure.jsonl`; it is not a product defect. A second pass seeded a blank backing session and was superseded by the final sessionless pass; it is archived under `runtime-pass2/`.

## Artifact inventory
- `result.json` / `evidence.md` / `static-matrix.json` / `pass-fail-matrix.json`
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-preflight.json` (once driver writes it), `runtime-results.json`, `runtime-actions.jsonl`, GUI stdout/stderr logs
- `candidate-key-excerpts.txt`, `oracle-key-excerpts.txt`, `static-grep-evidence.txt`, `static-auto-checks.json`, `u163a-view-fleet45-to-c9ff.diff`
- `search-oracle-rust-comparison.json`, `compare-search.py`, `check-one-search.ts`
- `runtime_validate.py`, `macgui.py`, screenshots if the serialized runtime lock becomes available
