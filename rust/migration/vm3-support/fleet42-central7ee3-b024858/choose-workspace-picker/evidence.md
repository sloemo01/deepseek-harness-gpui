# fleet42 choose-workspace-picker evidence

Lane: `choose-workspace-picker`  
Candidate validated: `b024858aee29f794a675b88dd5b05c44c17287db`  
Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust exact-source access: `git show b024858aee29f794a675b88dd5b05c44c17287db:<path>` only; the parent checkout was not switched or edited.

## Runtime freshness and serialization

- Manifest: `build-manifest.json`, copied from `/Users/devin/dsh-fleet42-runtime/build-manifest.json`.
- Manifest `candidate_commit`: `b024858aee29f794a675b88dd5b05c44c17287db`; `built_at`: `2026-11-29T04:45:21.721096+00:00`.
- Verified `/Users/devin/dsh-fleet42-runtime/dsh` sha256 `533f4859f22ba7a955ec58e102970d9f13d4808da4fc8f082356d0aad3d70e76`, size 59,590,240, mtime `2026-11-28T20:45:21Z` (UTC display of manifest mtime `2026-11-29T04:45:21+00:00`).
- Verified `/Users/devin/dsh-fleet42-runtime/dsh-gpui` sha256 `886330ae2d4dcca74d11f603db4fa8ff2618810a13637ea2a1d52e1f0a255e95`, size 54,903,120, same mtime.
- Hash verification timestamp: `2026-11-29T04:48:05Z` (`logs/binary-sha256.log`).
- Runtime lock: acquired `/tmp/dsh42-runtime-lock` at `2026-11-29T04:50:14Z`, owner written, released at `2026-11-29T04:56:41Z` only after the process tree was dead. No other lane's lock was stolen.
- Host seeding: `2026-11-29T04:50:46Z`; 8 workspaces (`Alpha`, `Beta`, `Gamma`, `Delta`, `Epsilon`, `Zeta`, two same-title `Shared` rows) plus blank session `picker-blank-session` in Alpha (`logs/seed-rpc.json`).
- GPUI launch: `2026-11-29T04:50:51Z`, pid 66959; window geometry `160,190,1280,820`.
- Initial screenshot: `2026-11-29T04:51:08Z`; hero screenshot: `2026-11-29T04:52:36Z`; picker-open screenshot: `2026-11-29T04:52:47Z`.
- Cleanup started `2026-11-29T04:56:32Z`; remaining lane processes: 0 (`logs/processes-after-cleanup.log`); `/tmp/dsh42-picker-seed` deleted. Full-screen captures were discarded after window crops were made; retained screenshots are window/crop PNGs only.

## Runtime reproduction log

1. The Preview Notice was acknowledged (needed scrolling to Continue) so the hero was unobstructed: `screenshots/03-hero-window.png`.
2. Clicked the workspace chip at screen `(633,562)`. The picker opened: `screenshots/04-picker-open-window.png`, detail `screenshots/04-picker-open-crop.png`.
3. In the open picker, pressed ArrowDown once with the CGEvent driver and once through System Events; screenshots `05-after-arrowdown-window.png` and `05b-osascript-arrowdown-window.png` show no visible focus movement.
4. Pressed Escape through System Events; `06-after-escape-window.png` shows the picker still open.
5. Clicked the composer at screen `(800,604)` while the picker was open. `07-after-outside-click-window.png` shows the picker still open and the composer focused. Typing `x` then entered the composer (`08-after-type-x-window.png`) while the picker still stayed open. This also proves keystrokes were reaching the application, so the preceding ArrowDown/Escape result is not an input-delivery artifact.
6. Attempted to click the tiny visible sliver where the search row should be and typed `z`; the `z` again entered the composer (`09-after-search-z-window.png`, detail crop). The composer occludes the search row.
7. Clicked the visible `Beta` row. The picker closed, chip became Beta, and a Beta blank session was selected: `10-after-beta-row-click-window.png`. Mouse row activation itself passes.
8. Reopened the picker (`11-picker-reopen-beta-window.png`, crop) and clicked `Add workspace…`; a native directory picker opened (`12-after-add-click-window.png`). Cancel returned to the hero (`13-after-native-cancel-window.png`). Mouse plus activation itself passes.

### Measured runtime geometry

Coordinates below are CSS-pixel coordinates in the 1280x820 window captures:

- Chip open-state bounds approximately x428..515, y345..373.
- Picker card bounds approximately x428..624, y376..728: width 196 px. The oracle search menu minimum is 216 px (`Menu.module.css:181-183`) and maximum is 360 px (`:29-35`).
- Chip bottom is y373 and picker top is y376, a 2 px visible gap. The oracle portal uses anchor bottom + 4 px (`Menu.module.css:48-50`).
- Composer card bounds approximately x424..1136, y389..505. It paints over the picker, occluding about 116 vertical px containing the search row and upper choice rows. In `04-picker-open-crop.png` only a small curved sliver of the menu header is visible above the composer.
- Five complete choice rows are visible below the composer plus the pinned Add row; the rest of the six-row scrolling region is behind the composer.

## Mechanical oracle comparison

Exact excerpts are in `sources/` with line numbers.

### Choose-workspace control

Oracle `EmptyHero.tsx:38-60` renders a real button with `aria-haspopup="menu"`, expansion state, folder open/closed icon, label, and chevron. Oracle CSS `HeroShell.module.css:152-177` gives it min-height 28, x-padding 8, radius-sm, and transparent-to-hover/open fill. Rust `hero.rs:36-79` has matching basic order/metrics and click dispatch, and runtime confirms the click opens the picker. However Rust only paints fill when `menu_open` (`hero.rs:53-55`) and declares no `.hover` equivalent, so resting pointer hover feedback is absent.

### Picker open/placement/paint order

Oracle `WorkspacePicker.tsx:222-240` always uses the shared `Menu` with `portal`, `maxVisibleRows=6`, search, selected id, and the anchor ref. Portal CSS (`Menu.module.css:44-58`) uses fixed position, anchor bottom + 4 px, viewport fallbacks, z-index 1100, width max-content; list width is min 144/216 with search and max 360 (`:29-35`, `:181-183`). Rust instead mounts the picker as an absolute child inside the hero row before the composer (`main.rs:18745-18760`) at hardcoded `top=30,left=20`; the picker panel itself (`panel.rs:62-88`) is `w_full` with no min/max width, viewport clamp, side fallback, or portal/z-order mechanism. The composer is the next sibling (`main.rs:18763`) and therefore paints over it. Runtime confirms both the 2 px gap and the composer occlusion.

### Outside mouse dismissal

Oracle `Menu.tsx:375-382` closes on any pointerdown outside trigger/list/submenu. Rust's picker event subscription (`main.rs:10006-10019`) closes only for Pick, AddWorkspace, or Dismiss. `Dismiss` is generated by the navigation list only for Escape in picker mode (`navigation.rs:390-391`); neither the picker nor shell registers an outside-pointer dismissal. Runtime: clicking and typing in the composer left the picker open.

### Keyboard behavior

Oracle behavior is document-level and covers the trigger/list as one menu:

- search autofocus on mouse/keyboard open: `Menu.tsx:353-358`, explicit tests `workspace-picker.client.spec.tsx:158-178`;
- Enter in search activates the first enabled result: `Menu.tsx:405-409`, ranking tests `:247-261`;
- Escape closes and restores focus: `Menu.tsx:411-420`;
- Tab settles/focuses rows and Shift+Tab closes: `Menu.tsx:431-472`, miss test `:207-233`;
- Arrow/Home/End walks all menu buttons, including footer rows: `Menu.tsx:474-497` plus structure `:559-568`.

Rust constructor focuses the selected/first navigation row (`u163a/view.rs:603` through `navigation.rs:205-213`), not the search input. Row key handlers run only when an individual row focus handle is focused (`navigation.rs:308-312`). The wrap arrows/Home/End/Enter/Escape row commands (`navigation.rs:372-391`) operate only over scrolling `NavigationRow`s, not the separate Add footer (`u163a/view.rs:630-668`). There is no oracle Tab model and no Enter-in-search-first-result route. Runtime ArrowDown produced no visible movement and Escape did not close, while later typed text demonstrably reached the composer.

### Rows, search, no-results, and pinned plus geometry

Oracle rows: min-height 34, padding 6/8, gap 6, radius-md; leading icon and check boxes are 14x14 (`Menu.module.css:204-235`, `:284-298`). Footer rows are pinned below the scroll viewport with margin-top 3, padding-top 3, and a hairline (`:147-167`); scrolling is capped at `6*34` (`:147-155`). Oracle search is a flat 34px row plus a bottom hairline, 14px magnifier (`SearchField.module.css:1-17`, `:31-34`), not a rounded boxed input. A search miss uses a normal-height left-aligned status row (`Menu.module.css:189-198`) and leaves Add visible.

Rust rows do use 34px height (`navigation.rs:22-23`, `:152-156`), cap at six rows (`navigation.rs:331-335`), show a trailing check, and implement distinguishing suffixes (`u163a/view.rs:673-708`); those are passes. But both leading and trailing slots are the shared 16x20 navigation slot (`navigation.rs:25-26`, `:551-559`), folder artwork is rendered 16px (`:502`), and the footer is a 36px row with negative x margin and 12px padding (`u163a/view.rs:638-668`) with no 3+3px separator spacing. Rust renders search as a rounded bordered 32px box with x margin and bottom margin (`u163a/view.rs:721-739`) and a miss as a 72px centered empty state (`:741-750`).

### Search query semantics

Oracle clears the query when closed or when search disappears because the list shrinks to one (`WorkspacePicker.tsx:84-86`), and tests this at `workspace-picker.client.spec.tsx:137-156`. Rust stores `query` in the picker and refreshes rows from it (`u163a/view.rs:582-627`) but has no corresponding clear when `choices.len() <= 1`; a hidden stale query can continue filtering the rows. Oracle search keys are fuzzy title plus substring path (`WorkspacePicker.tsx:130-132`); Rust additionally puts workspace id in substring keys (`u163a/view.rs:699-702`), changing match behavior for opaque ids.

### Plus/add behavior

Passes: the footer is visibly pinned and mouse activation opens a native directory picker; cancellation is a silent no-op in the simple path.

Oracle semantics not reproduced:

- If no workspaces are listed, the list is settled, and Add is the only entry, the anchor gesture directly opens the directory flow without rendering a one-row popover (`WorkspacePicker.tsx:180-194`; test `workspace-picker.client.spec.tsx:323-330`). Rust always creates a picker and footer even when `choices` is empty (`main.rs:9998-10025`, `u163a/view.rs:630-668`).
- While directory flow/adoption is busy, oracle disables every existing row and the Add row (`WorkspacePicker.tsx:91-113`, `:148-150`; test `:357-373`). Rust has `add_busy` but `set_add_busy` is never called anywhere in the candidate, rows have no disabled state, main's `workspace_action_busy` is not projected into an open picker, and the footer emits AddWorkspace even when `busy` (`u163a/view.rs:597-668`, `main.rs:10028-10068`).
- Oracle adoption/flow errors are a modal with the error alert plus Cancel and Retry buttons (`WorkspacePicker.tsx:244-258`). Rust's only error presentation helper (`u163a/view.rs:768-808`) has no Cancel button and is not referenced by `main.rs`; actual failure handling is a four-second workspace notice (`main.rs:10061-10063`, `:10223-10236`).

## fleet40 overlap classification

No fleet40 lane directly validated the hero workspace-picker menu. The defects above are therefore `new` unless noted here.

Relevant overlap: fleet40 `HSLG-001` said the agent-preset seat was outside the horizontal hero workspace row. At candidate b024858 it is still outside the row: oracle puts `{renderSlot('conversation.hero.agentPreset', {})}` inside `heroWorkspaceRow` (`ConversationContent.tsx:123-147`), while Rust closes the workspace row/popover container and only then adds `self.agent_preset_seat` as the next vertical child (`main.rs:18745-18763`). Classification: **residual**. The baseline workspace-chip icon order and basic hero-row padding/gap that fleet40 marked passing remain passing in the exact candidate source.

Sidebar row defects from fleet40 (`workspace-rows-icons`, `hero-session-list-geometry` HSLG-002..006) are not part of this lane's picker surface and were not re-scored here.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| Workspace chip click opens picker | pass | `04-picker-open-window.png`; Rust `main.rs:4417/4603/9998-10025` |
| Chip basic icon order/label/metrics | pass | Rust `hero.rs:36-79` vs oracle `EmptyHero.tsx:38-60` |
| Chip pointer-hover fill | fail | CWP-009 |
| Popover z-order, width, anchor gap, viewport geometry | fail | CWP-001 |
| Outside mouse dismissal | fail | CWP-002 |
| Keyboard focus, arrows, Escape, Tab, Enter-in-search, footer traversal | fail | CWP-003 |
| Search field presentation/semantics and no-results geometry | fail | CWP-004 |
| Row/footer/plus geometry | fail | CWP-005 |
| Empty-list direct add behavior and loading status | fail | CWP-006 |
| Busy/disabled rows plus adoption race protection | fail | CWP-007 |
| Folder-error modal cancel/retry surface | fail | CWP-008 |
| Six-row scroll cap | static pass, visually obstructed | `navigation.rs:331-335` matches `WorkspacePicker.tsx:27-28/:234`; runtime obstruction is CWP-001 |
| Existing-row mouse activation | pass | `10-after-beta-row-click-window.png` |
| Selected-row trailing check | pass | visible in `04/11`; `navigation.rs:496-517` |
| Same-title distinguishing suffix projection | static pass | `u163a/view.rs:673-691` vs `WorkspacePicker.tsx:120-150` |
| Add row mouse opens native picker, cancel no-op | pass | `12-after-add-click-window.png`, `13-after-native-cancel-window.png` |
| Agent preset seat inside same hero row | fail | fleet40 HSLG-001 residual |
