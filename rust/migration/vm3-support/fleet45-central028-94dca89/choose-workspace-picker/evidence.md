# fleet45 choose-workspace-picker validation

Generated: `2026-11-29T06:15:36.356026Z`

## Scope and exact inputs

- Lane: `choose-workspace-picker` — Choose workspace control, picker rows/actions/plus behavior, keyboard/mouse behavior, and geometry.
- Rust/GPUI candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration). Static reads used `git show` at that exact commit, not the mutable checkout.
- TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Fleet44 baseline: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`, treated as stale input only and mechanically rechecked.
- Candidate topology: `94dca8916` merges fleet44 candidate `2675a9d` with central `028c2cb85`. `git diff --name-status` over the picker implementation files is empty, and `git diff -U0` of `main.rs` has no `workspace_picker`/`WorkspacePicker`/hero/agent-preset hunks. Central028 added helper code (`ui-core` picker/default-title state helpers plus existing `u117c` hero/chip helpers), but exact-candidate grep shows those helpers are not referenced by the GPUI integration. See `excerpts/fleet44-to-candidate-diff.txt`, `excerpts/rust-unused-central-helpers.txt`, and `static-grep-evidence.txt`.

## Runtime freshness and serialization

- Manifest: `build-manifest.json`, candidate `94dca89161d346718661593dcac0d0b06be36273`, built `2026-11-29T06:01:22.763363+00:00`.
- `dsh` `/Users/devin/dsh-fleet45-runtime/dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e` matches manifest: `True`; size `59586688`; manifest mtime `2026-11-29T06:01:22.555485+00:00`.
- `dsh-gpui` `/Users/devin/dsh-fleet45-runtime/dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` matches manifest: `True`; size `58362464`; manifest mtime `2026-11-29T06:01:22.634499+00:00`.
- Runtime driver command: `python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/choose-workspace-picker/runtime_validate.py`. It verifies hashes before any launch, then uses mkdir lock `/tmp/dsh45-runtime-lock` and never steals another lane's lock.
- Runtime outcome: **blocked by serialization lock** (`blocked-lock`). The driver waited honestly from `2026-11-29T06:03:36.879319Z` until `2026-11-29T06:13:37.562437Z`; it never acquired the lock and launched no `dsh`/`dsh-gpui` process. Observed owners are in `runtime-lock-log.json`. No screenshots were captured. Static findings below do not depend on runtime evidence.

## Result

**FAIL — 14 residual defects, 7 passing comparisons.** Every fleet44 failure relevant to this lane is still residual at exact candidate `94dca89`. No relevant fleet44 defect was found fixed. One fleet44 fuzzy-search reproduction was corrected during revalidation: `fb` is not a camel-hump proof because `f` at the start of `fooBar` is already a word start; exact probes now use `br`/`wsp` and ranking case `cpr`. The underlying defect remains and is broader than fleet44 reported.

## Pass/fail matrix

| id | result | fleet44 classification at 94dca89 | severity/note |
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
| `query-not-reset-when-search-hides` | fail | residual | medium |
| `default-workspace-title-not-localized` | fail | residual | medium |
| `fuzzy-search-semantics-diverge` | fail | residual | medium |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | high |
| `search-footer-no-results-geometry-mismatch` | fail | residual | medium |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | medium |
| `workspace-chip-hover-fill-missing` | fail | residual | low |
| `agent-preset-outside-hero-workspace-row` | fail | residual | medium |

Machine-readable details: `static-matrix.json`. Exact oracle/Rust excerpts: `excerpts/`.

## Defect details and reproduction

### D1 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor; :266-290 implements focus return

**Rust candidate.** main.rs:10710-10714 merely drops the picker entity; escape_close_surface_open at :9311-9318 omits the picker; static grep shows no workspace-picker mouse-down-out handler and close_workspace_picker has no focus restoration

**Reproduction.** Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Escape close from a row also strands focus because close_workspace_picker never restores it.

### D2 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** input-bar.client.spec.tsx:1820-1837 makes the inert capsule a repeated request-open control whose pointerdown cannot race outside close

**Rust candidate.** u119c/input_bar.rs:1026-1030 emits RequestWorkspace for every capsule click, but main.rs:4938 and :5126 route chip/capsule gestures to toggle_workspace_picker; :10753-10756 closes whenever already open

**Reproduction.** Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.

### D3 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 makes the anchor gesture open the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending; tests :323-331 pin auto-flow

**Rust candidate.** main.rs:10758-10760 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection :10717-10750 unwraps missing snapshots to an empty list without phase; u163a/view.rs has no picker.loading rendering. New ui-core derive_workspace_picker helper (states.rs:90-106) is not referenced by main.rs

**Reproduction.** Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover containing only Add workspace and never shows the loading state.

### D4 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113 disables all menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again; tests :343-373 pin this

**Rust candidate.** u163a/view.rs:607-610 defines set_add_busy but static grep proves it has no caller; footer on_click at :661 emits even when busy; main.rs:10784-10817 keeps busy internal and sends failure to show_workspace_message; :10982-10995 makes that a four-second notice. workspace_folder_error at u163a/view.rs:768 exists but is unused by main.rs

**Reproduction.** Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits/ignores racing gestures incorrectly and shows only transient text.

### D5 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch; tests :158-178 pin focus

**Rust candidate.** u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:62-67 confirms that second constructor argument is the placeholder. u163a/view.rs:603 instead calls focus_current on a row

**Reproduction.** Open a picker with two or more workspaces using the mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.

### D6 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-465 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search

**Rust candidate.** u163a/view.rs:568 sets Enter arbitration, and composer_view.rs:145-207 can emit CommandKey/Escape, but the picker subscription at u163a/view.rs:582-587 handles only DraftChanged. navigation.rs:308-311 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists

**Reproduction.** Type a filter in the search field, then press ArrowDown or Enter. Oracle moves into/selects the filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.

### D7 — `query-not-reset-when-search-hides` (medium; residual)

**Oracle.** WorkspacePicker.tsx:84-86 clears the query when the menu closes or showSearch becomes false; test :137-155 covers list shrinkage

**Rust candidate.** u163a/view.rs:612-618 replaces choices without clearing query; :720 merely hides the search field when choices.len() <= 1

**Reproduction.** With two workspaces, filter to a query matching only one; remove the other workspace. Oracle reveals the surviving row without search. Rust can retain the invisible filter after hiding the only control that could clear it.

### D8 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved default-workspace to localized Default workspace

**Rust candidate.** main.rs:10741-10745 copies workspace.title raw into picker choices and :19632-19638 uses that raw title as the chip label. Both ui-core workspace_display_title (states.rs:19-24) and u117c/session.rs:421-505 helpers exist in the exact candidate, but main.rs imports/calls neither.

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.

### D9 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; text-search src/index.ts:92-110 preserves case for camel humps and :183-205 scores subsequences only from word starts; tests :74-92 pin behavior

**Rust candidate.** u163a/view.rs:699-702 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:151-181 prepares (stripped,folded), but :204-209 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps; independent oracle/Rust algorithm comparison in search-oracle-rust-comparison.json found 8 membership-mismatching and 8 order-mismatching ASCII queries in a 180-title probe

**Reproduction.** Name a workspace fooBar and search br or wsp for Workspace. Oracle matches the camel-hump subsequence; Rust does not because it lowercases away the hump before word-start analysis. With rows compactRelease and compactBar, query cpr ranks compactRelease first in the oracle but compactBar first in Rust. Fragments of opaque workspace ids can also match in Rust though not in the oracle.

### D10 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-37,43-120 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px

**Rust candidate.** main.rs:19710-19712 positions the picker with absolute top(30) left(20) inside the hero row. panel.rs:62-88 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.

### D11 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer with 3px spacing/hairline; :189-198 makes no-match status one 34px row

**Rust candidate.** u163a/view.rs:721-739 renders a 32px rounded bordered inset box with a 16px icon; :741-750 renders no results as a centered 72px block; :638-668 renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; panel.rs:82-88 adds a border without oracle spacing geometry

**Reproduction.** Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. The dimensions and visual structure diverge.

### D12 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-224 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column

**Rust candidate.** ui-prelude/navigation.rs:25-26 defines 16x20 slots. :501-517 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%. Root row padding/gap/radius at :416-441 is otherwise close

**Reproduction.** Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D13 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 applies interactive hover fill on hover and open

**Rust candidate.** u117c/hero.rs:53-55 applies that fill only when menu_open and supplies no .hover style

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### D14 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow

**Rust candidate.** main.rs:19699-19716 closes the workspace row after picker placement and appends self.agent_preset_seat.clone() as the next child of the outer vertical stack. u117c/hero.rs:162-193 has a render_hero_workspace_row composition helper that accepts chip/menu/preset/options in one row, but main.rs does not reference it.

**Reproduction.** Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.

## Additional mechanical search probe

`search-oracle-rust-comparison.json` compares the oracle `TextSearchIndex` with a direct ASCII reimplementation of the exact Rust algorithm over 180 titles and 154 queries. It found 8 membership-mismatching queries and 8 order-mismatching queries. Minimal confirmed examples: oracle matches `fooBar` for `br` and `Workspace` for `wsp`; Rust does not. Oracle ranks `compactRelease` before `compactBar` for `cpr`; Rust reverses them. Probe scripts are `check-one-search.ts` and `compare-search.py`.

## Runtime evidence

Runtime interaction evidence is absent because the shared lock never became available to this lane during the driver's 600 second wait. This is a harness serialization limitation, not a product pass/fail signal. `runtime-preflight.json`, `runtime-results.json`, `runtime-actions.jsonl`, and `runtime-lock-log.json` are the complete runtime record. Binary freshness was verified before the wait; `binary_built_at` is therefore still reportable.

## Artifact inventory

- `result.json`
- `evidence.md`
- `static-matrix.json`
- `static-grep-evidence.txt`
- `commands.log`
- `build-manifest.json`
- `runtime-preflight.json`
- `runtime-results.json`
- `runtime-actions.jsonl`
- `runtime-lock-log.json`
- `runtime_validate.py`
- `macgui.py`
- `excerpts/`
- `search-oracle-rust-comparison.json`
- `compare-search.py`
- `check-one-search.ts`

## Cleanup and constraints

No product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Exact-source temporary extraction lives only under `/tmp/fleet45-picker-src` during analysis and is removed before completion. Runtime temp root `/tmp/dsh45-choose-workspace-picker-runtime` is removed by the driver after use.
