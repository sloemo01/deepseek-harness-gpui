# fleet44 choose-workspace-picker validation

Lane: `choose-workspace-picker`  
Candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (exact `git show` source; no branch checkout or mutation)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Central integration recorded by runtime manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`

## Binary freshness

Manifest `/Users/devin/dsh-fleet44-runtime/build-manifest.json` was present at first inspection and names candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`, built at `2026-11-29T05:19:43.209565+00:00`.

Independent verification at approximately `2026-11-29T05:19:57Z`:

| binary | sha256 | mtime/local | result |
|---|---|---|---|
| `/Users/devin/dsh-fleet44-runtime/dsh` | `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` | `2026-11-28T21:19:42-0800` | exact manifest match |
| `/Users/devin/dsh-fleet44-runtime/dsh-gpui` | `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` | `2026-11-28T21:19:43-0800` | exact manifest match |

The runtime driver (`runtime_validate.py`) rehashes both binaries before any launch and refuses a candidate/hash mismatch. Runtime serialization uses `/tmp/dsh44-runtime-lock` with an owner file; the driver waits rather than stealing the lock.

## Method

Static evidence is exact-candidate evidence: every Rust line reference was obtained with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:path`, not from the mutable parent checkout. Oracle evidence likewise uses `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`. Numbered excerpts are under `excerpts/`; `static-matrix.json` is the machine-readable matrix. `static-grep-evidence.txt` records exact integration greps for ownership/event wiring.

No product source was edited, committed, pushed, or checked out. Artifact contents are source excerpts, JSON, logs, scripts, and screenshots only.

## Passes (mechanical)

1. **Chip base geometry** — Oracle `HeroShell.module.css:139-176` and Rust `u117c/hero.rs:36-78` share the 28px height, 4px gap, 8px horizontal padding, 13/20 medium text, 16px folder, 12px chevron, 360px maximum, and open-state fill. Hover is not a pass; see D13.
2. **Hero row container geometry** — Oracle `ConversationRoot.module.css:690-700` and Rust `main.rs:19530-19543` both use a 2px gap, 4px top margin, and 20/16 horizontal padding. The agent-preset composition defect remains separate (D14).
3. **Basic inert-composer open gestures** — Oracle `InputBar.tsx:356-364` and test `input-bar.client.spec.tsx:1806-1833`; Rust `u119c/input_bar.rs:953-962` maps Enter/Space to `RequestWorkspace`, and `:1026-1030` maps capsule click to the same event. Open-state behavior is defective in D2.
4. **Mouse row activation and row-focused key subset** — Rust `navigation.rs:299-307` emits row activation for mouse clicks; `:381-391` implements picker up/down wrapping, Home/End, Enter/Space activation, and Escape only while a row is focused. This is only a subset because search/Tab behavior fails in D6.
5. **Six-row scrolling height** — Oracle `WorkspacePicker.tsx:25,234` + `Menu.module.css:147-155`; Rust `navigation.rs:21-23,331-334`; both use six 34px rows as the visible cap.
6. **Localized copy strings** — picker copy (`menu.addWorkspace`, `picker.search`, `picker.noResults`, `picker.loading`) matches the oracle dictionaries. Wiring is defective where noted.
7. **Path-suffix disambiguation exists** — Oracle `WorkspacePicker.tsx:127-146`; Rust `u163a/view.rs:673-690` computes the same kind of distinguishing suffix and projects it into rows. Geometry differs in D12.

## Defects

### D1 — outside-click dismissal and focus restoration are absent (high; new)

**Oracle.** `Menu.tsx:197-205` closes on pointerdown outside both anchor and portaled list. `Menu.tsx:234-243` closes on Escape and refocuses the anchor; `:259-296` owns focus return after keyboard/mouse selection.

**Rust candidate.** `static-grep-evidence.txt` shows every `workspace_picker_open` use: it is toggled, rendered, and updated, but no pointer/outside handling reads it. `main.rs:10549-10553` merely clears the entity/state. `main.rs:9150-9157`, the shell's list of Escape-closable surfaces, omits the workspace picker.

**Reproduction.** Open Choose workspace and click neutral conversation or sidebar space. Oracle closes and focus returns to the invoking control. Rust leaves the popover open. Even when row-focused Escape emits `Dismiss`, `close_workspace_picker` drops the focused row entity without returning focus to the chip/composer.

### D2 — clicking the inert composer while open closes the picker (medium; new)

**Oracle.** The inert composer is a request-open control, not a toggle. `ConversationContent.tsx` passes `onRequestWorkspace: () => setPickerOpen(true)`, and `input-bar.client.spec.tsx:1823-1832` requires the whole capsule to re-request while its pointerdown does not race the menu's outside-close.

**Rust candidate.** `u119c/input_bar.rs:1026-1030` emits `RequestWorkspace` for every capsule click, but `main.rs:10592-10596` routes that event into `toggle_workspace_picker`; if `workspace_picker_open` is true it closes.

**Reproduction.** Open the picker, then click the inert composer capsule again. Oracle remains open; Rust closes.

### D3 — empty-list plus behavior and loading state are missing (high; new)

**Oracle.** `WorkspacePicker.tsx:180-194` treats the anchor gesture itself as the Add workspace action when no workspaces are listed and the ready baseline leaves add as the only entry. `WorkspacePicker.tsx:242` keeps the popover up with `picker.loading` while the baseline is pending. Tests `workspace-picker.client.spec.tsx:282-291,361-374` pin both behaviors.

**Rust candidate.** `main.rs:10592-10618` always constructs `WorkspacePicker::new(..., true, false, ...)`; it does not use snapshot phase. `workspace_choice_projection` (`main.rs:10557-10588`) unwraps a missing workspace snapshot to an empty vector. `u163a/view.rs` never renders `picker.loading`.

**Reproduction.** Start with zero workspaces. Oracle immediately opens the directory flow rather than presenting a one-row menu; while the list is pending it shows “Loading workspaces…”. Rust opens a popover whose only action is Add workspace and has no loading status.

### D4 — Add flow busy/error contract is not wired (high; new)

**Oracle.** `WorkspacePicker.tsx:91-113` disables every menu action from directory-flow open through adoption. `:162-171` and `:244-259` put adoption/flow failures in a persistent folder-error modal with Cancel and Choose again. Tests `:293-347` pin this.

**Rust candidate.** `u163a/view.rs:607-610` defines `set_add_busy`, but `static-grep-evidence.txt` proves the method has no caller. The footer click handler (`u163a/view.rs:659-667`) emits `AddWorkspace` even if `add_busy` were true. `main.rs:10630-10675` performs directory picking/adoption without publishing busy state to a reopened picker. Failure goes to `show_workspace_message` (`main.rs:10821-10834`), a four-second notice, not the modal retry surface.

**Reproduction.** Start Add workspace and reopen the picker before adoption settles, or make adoption fail. Oracle blocks racing picks/adds and offers a persistent error dialog with retry; Rust permits concurrent gestures and shows only transient text.

### D5 — search placeholder and initial focus are wrong (high; new)

**Oracle.** `WorkspacePicker.tsx:227-233` supplies `picker.search` as the search label; `Menu.tsx:176-181` focuses the search field on mouse/keyboard open except touch. Tests `workspace-picker.client.spec.tsx:154-204` pin this.

**Rust candidate.** `u163a/view.rs:565-569` constructs `ComposerInput::new(Draft::new(""), "", cx)`; `composer_view.rs:61-67` confirms that second constructor argument is the placeholder, so it is empty. `u163a/view.rs:603` calls `focus_current`, focusing the selected/first row rather than the search input.

**Reproduction.** Open a picker with at least two workspaces using a mouse. Oracle focuses a visible “Search workspaces” field. Rust focuses a row and leaves the search input placeholder blank.

### D6 — search keyboard contract is missing (critical; new)

**Oracle.** `Menu.tsx:228-233` makes Enter in search activate the first available row; `:254-296` implements Tab enter/settle and Shift+Tab close; `:305-319` implements Arrow/Home/End walking from the search; `:234-243` implements Escape close.

**Rust candidate.** `u163a/view.rs:568` sets Enter arbitration to true. In `composer_view.rs:174-207` that turns Enter into `ComposerInputEvent::CommandKey("enter")`; `:161-172` emits an Escape event. But the picker subscription at `u163a/view.rs:582-587` handles only `DraftChanged`. `navigation.rs:308-311` processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists.

**Reproduction.** Type a filter in the search field, then press ArrowDown or Enter. Oracle moves into/selects the filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.

### D7 — query is not reset when search hides (medium; new)

**Oracle.** `WorkspacePicker.tsx:84-86` clears the query when the menu closes or `showSearch` becomes false. Test `workspace-picker.client.spec.tsx:137-153` specifically covers list shrinkage.

**Rust candidate.** `u163a/view.rs:612-618` replaces choices without clearing `query`; `:720` merely hides the search field when `choices.len() <= 1`.

**Reproduction.** With two workspaces, filter to a query matching only one; remove the other workspace. Oracle reveals the surviving row without search. Rust can retain the invisible filter after hiding the only control that could clear it.

### D8 — default workspace title is not localized (medium; new)

**Oracle.** `WorkspacePicker.tsx:119-125` and `ConversationContent.tsx:112-119` pass titles through `workspaceDisplayTitle`; `default-workspace.ts:28-30` maps reserved `default-workspace` to localized “Default workspace”.

**Rust candidate.** `main.rs:10576-10587` copies `workspace.title` raw into picker choices. `main.rs:19465-19478` uses that raw title as the chip label.

**Reproduction.** Initialize the automatic default workspace in English. Oracle chip/row read “Default workspace”; Rust reads `default-workspace`.

### D9 — fuzzy search semantics diverge (medium; new)

**Oracle.** `WorkspacePicker.tsx:130-132` indexes title as fuzzy and path as substring. The text-search oracle matches case/width/diacritic-insensitive prefixes/substrings and word-start subsequences.

**Rust candidate.** `u163a/view.rs:699-702` additionally indexes the opaque workspace id as a substring key. In `rust text_search.rs:151-169`, the fuzzy loop ignores the preserved mixed-case `stripped` key and passes the lowercased `name_folded` into `subsequence_score`; `word_start` at `:61-75` therefore cannot see lower→upper camel humps.

**Reproduction.** Name a workspace `fooBar` and search `fb`. Oracle matches the camel-hump subsequence; Rust does not. Fragments of opaque workspace ids can also match in Rust though not in the oracle.

### D10 — popover placement/width is not anchored or viewport-clamped (high; new)

**Oracle.** `Menu.module.css:29-37,43-109` uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px.

**Rust candidate.** `main.rs:19544-19546` positions the picker with `div().absolute().top(30).left(20)` inside the hero row. `panel.rs:62-72` uses `w_full` but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping.

**Reproduction.** Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.

### D11 — search/footer/no-results geometry does not match (medium; new)

**Oracle.** `SearchField.module.css:1-35` is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. `Menu.module.css:147-167` defines the scroll viewport and footer with 3px spacing/hairline; `:189-198` makes the no-match status one 34px row.

**Rust candidate.** `u163a/view.rs:721-739` renders a 32px rounded bordered inset box with a 16px icon. `:741-750` renders no results as a centered 72px block. `:630-668` renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; `panel.rs:82-88` adds a border without oracle spacing geometry.

**Reproduction.** Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. The dimensions and visual structure diverge.

### D12 — choice row icon/check/suffix geometry does not match (medium; new)

**Oracle.** `Menu.module.css:204-220` defines row padding/gap/radius/typography; `:284-298` makes leading icons and checks 14x14. `WorkspacePicker.module.css:31-45` makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column.

**Rust candidate.** `navigation.rs:25-26` defines 16x20 slots. `:501-517` renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%. Root row padding/gap/radius at `:423-441` is otherwise close.

**Reproduction.** Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.

### D13 — workspace chip hover fill is missing (low; new)

**Oracle.** `HeroShell.module.css:161-176` applies the interactive hover fill on hover and open.

**Rust candidate.** `u117c/hero.rs:53-55` applies that fill only when `menu_open` and supplies no `.hover` style.

**Reproduction.** Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.

### D14 — fleet40 residual: agent preset remains outside the hero workspace row (medium; fleet40-residual)

**Oracle / fleet40 overlap.** Fleet40 `hero-session-list-geometry` defect HSLG-001 found the agent-preset seat outside the single hero workspace row. The oracle (`ConversationContent.tsx:123-147`) places chip, workspace picker slot, preset, and options together in `.heroWorkspaceRow`.

**Candidate recheck.** `main.rs:19530-19555` still closes the workspace row after picker placement and appends `self.agent_preset_seat.clone()` as the next child of the outer vertical stack. The diff from fleet40 central shows this hierarchy unchanged. Classification: **residual**, not fixed.

**Reproduction.** Open a blank hero with agent presets available. Oracle places `Standard mode` horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.


## fleet40 overlap recheck

There was no exact fleet40 `choose-workspace-picker` lane. Adjacent lanes existed (`workspace-rows-icons`, `workspace-search-locale`, `hero-session-list-geometry`), but most defects there belong to sidebar workspace rows or sidebar file search, not this hero workspace picker popover. They were not copied into this lane.

- `hero-session-list-geometry` HSLG-001 is relevant because it concerns the geometry/composition around the Choose workspace control. Rechecked exactly: the agent preset seat remains outside the horizontal hero row at candidate `2675a9d`; classification **residual** (D14).
- `workspace-rows-icons` defects are sidebar tree/browser rows (`u165c`), not picker rows (`u163a`/`navigation`). The candidate did change one adjacent implementation pattern from hidden/display-removal to invisible/visibility in `navigation.rs`, but that does not repair any picker defect in this matrix. Classification for this lane: **not directly applicable**.
- `workspace-search-locale` defects are sidebar file search (`u162a`), not picker search (`ComposerInput` in `u163a`). The fleet40 byte-length non-ASCII rejection is not mechanically transferable because picker search uses `EntityInputHandler`/`replace_and_mark_text_in_range` (`composer_view.rs:388-445`) rather than the sidebar file-search single-byte insertion path. Classification for this lane: **not directly applicable**.

All non-overlapping defects above are classified **new** because no exact prior picker lane reported them; they are not claims that every underlying shared primitive first appeared in this wave.

## Runtime evidence

Runtime evidence is **incomplete** and is not used to prove or disprove any picker defect. The static defects above are direct exact-source contradictions.

What was completed:

- Shared lock was acquired honestly at `2026-11-29T05:32:12.021377Z` by `lane=choose-workspace-picker pid=31380` and released at `2026-11-29T05:32:24.323561Z`; see `runtime-lock-log.json`.
- Workspace seed RPCs succeeded for `alpha`, `beta`, and two distinct `Shared` workspaces, and blank session `fleet44-picker-blank` was created; exact responses are in `runtime-results.json`.
- Exact fresh `dsh-gpui` launched at `2026-11-29T05:32:12.371620Z` (pid 50980). Screenshot `01-initial-hero.png` was captured at `2026-11-29T05:32:23.444875Z`, sha256 `1cda4839b9157b663387cd2b8711ffa98d24e38e04e4bb54d238a57d6e2e1119`.
- That screenshot shows the seeded sidebar rows but the product Preview Notice overlay. This was a harness seeding mistake, not a product finding: the initial artifact driver copied settings only under `HOME`, while the successful project-local arrangement also needs `project/desktop-backend/settings.json`.

Why picker interaction is absent:

1. Immediately after the full screenshot, the harness driver itself passed a `Popen` object rather than its integer pid into region metrics. The lane process tree was killed and the lock released. The artifact driver was corrected (`shot()` normalizes `.pid`).
2. The corrected driver was relaunched twice, but `/tmp/dsh44-runtime-lock` remained owned by other fleet44 lanes (final observed owner `lane=streaming-autoscroll-residual pid=61879`, acquired `2026-11-29T05:35:43.439224Z`). Per instructions the lane never stole the lock. The waiting driver was stopped at the lane cutoff and `/tmp/dsh44-choose-workspace-picker-runtime` removed.

`runtime-actions.jsonl` is empty because restarting the corrected driver truncates it before lock acquisition. Exact preserved action/lock timestamps are in `runtime-results.json` (`harness_attempts`) and `runtime-lock-log.json`.

## Pass/fail matrix

The machine-readable matrix is `static-matrix.json`: 7 pass entries and 14 fail entries. `result.json` carries the same defect count and classification. Overall validation status is **fail** even though runtime picker interaction is incomplete because the static evidence mechanically disproves multiple core oracle contracts.

