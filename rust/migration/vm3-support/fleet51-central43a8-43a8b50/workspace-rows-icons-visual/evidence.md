# workspace-rows-icons-visual — fleet51 central 43a8b500 validation

## Scope and provenance

- Candidate under test: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite`). Candidate source was read only through `git show`; the mutable checkout was not switched or edited.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle files were likewise extracted with `git show` at that commit.
- Candidate UI file: `rust/crates/client/ui-workspace/src/units/u165c/view.rs` (3,472 lines), sha256 `97b1e1f7c72e6ffc484606a331943095ebaa5601758085aaa0c46a3b2ba8d3c7`.
- Manifest binaries: `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names the exact candidate and build time `2026-11-29T09:24:01.185045+00:00`. Both sha256 values and sizes matched before any launch attempt; see `binary-verification.txt`.
- GPUI version: candidate `rust/Cargo.lock` uses `gpui 0.2.2`. Its `hidden()` setter writes `Display::None`; `Visibility::Visible` is a separate visibility field, and group-hover refinement does not restore display. Exact excerpts: `gpui-api-semantics.txt`.

## Mechanical outcome

`python3 static_compare.py` produced **4 passes / 10 failures**. The output is machine-readable in `static-auto-checks.json` and `static_compare_stdout.json`.

Passing aspects:

1. **Base icon artwork** — all nine relevant glyphs (`folder-close`, `folder-open`, `triangle-right-fill`, `ellipsis-outline`, `new-chat-outline`, `pin-fill`, `pin-outline`, `archive-outline`, `unarchive-outline`) are byte-identical in regular and medium weights and have the oracle default size. See `icon-artwork-comparison.json`.
2. **Folder open/closed glyph selection** — candidate chooses `folder-open` when expanded and `folder-close` otherwise (`rust-u165c-view.rs:1970-1974`), matching oracle `Rows.tsx:228-230`.
3. **Basic row height and leading cell** — candidate uses `ROW_HEIGHT=32`, a 16×20 leading slot (`rust-u165c-view.rs:1303`, `1331-1332`, `1914`, `1985-1986`), matching oracle `Rows.module.css:112-140`.
4. **Resting trailing content composition** — candidate emits pending label or relative timestamp and one resting pin indicator (`rust-u165c-view.rs:1347-1381`), matching the resting half of oracle `Rows.tsx:650-662`. This does not excuse the defective hover replacement/action-strip composition below.

## Defects at exact candidate 43a8b500

### WR-01 — workspace hover regression: folder disappears but chevron/actions cannot appear

Fleet45 overlap: **new regression / fleet45 pass reversed** (the fleet45 candidate had visibility-based leading swap plus state-owned workspace action rendering).

Reproduction: open grouped workspace sidebar and hover any workspace/project row.

Oracle: `Rows.module.css:156-162` swaps folder/chevron with `display`; `Rows.module.css:253-270` reveals `.rowActions` as `inline-flex` on hover. Candidate instead:

- folder child gets `.group_hover(... style.hidden())` (`rust-u165c-view.rs:1990-1992`);
- chevron child starts `.hidden()` and hover only sets `style.visibility = Some(Visibility::Visible)` (`rust-u165c-view.rs:2001-2006`);
- workspace action strip likewise starts `.hidden()` and hover only sets visibility (`rust-u165c-view.rs:2038-2044`).

In GPUI 0.2.2, `hidden()` is `Display::None` (`gpui-api-semantics.txt`, styled.rs lines 15-20) while `Visibility` is independent (`style.rs` excerpt). Because display remains `None`, the chevron and workspace actions cannot be laid out or painted. The folder itself does hide, so the leading slot can become empty.

### WR-02 — folder active color ignores expanded direct containment

Fleet45 overlap: **residual**.

Oracle active predicate is `containsCurrentDescendant || (group.expanded && group.containsCurrent)` (`oracle Rows.tsx:204`). Candidate uses `group.contains_current || contains_current_descendant` (`rust-u165c-view.rs:1975-1979`). Thus a collapsed workspace directly containing the current session is incorrectly business-primary even when there is no descendant highlight.

### WR-03 — More/ellipsis action glyph geometry is oversized

Fleet45 overlap: **residual**.

Oracle row icon buttons are 24px compensated targets whose direct SVG is forced to 14×14 (`oracle Rows.module.css:439-458`); the explicit create glyph is also 14px (`Rows.tsx:254`). Candidate renders `ellipsis-outline` at 16px in both session and workspace rows (`rust-u165c-view.rs:1435`, `2083`). Raw default artwork size being 16 does not make the row usage correct because oracle CSS scales the context trigger SVG to 14.

### WR-04 — expanded chevron size/color/rotation/motion mismatch, compounded by invisibility

Fleet45 overlap: **residual**, now compounded by WR-01.

Oracle uses the 14px `triangle-right-fill` artwork (`artwork.ts:42`), tertiary slot color (`Rows.module.css:132-140`), `rotate(90deg)`, and a 150ms transform transition (`Rows.module.css:164-170`). Candidate draws the SVG at 16px, caption color, `radians(if expanded { 90.0 } ... )`, and has no 150ms transition token (`rust-u165c-view.rs:2001-2014`). Additionally the chevron cannot appear at all because of the `display:none`/visibility mismatch in WR-01.

### WR-05 — tree indentation and first-section spacing remain wrong

Fleet45 overlap: **residual**.

Oracle puts `depth * 12px` on the entire group section (`WorkspaceBrowser.tsx:518-524`) and applies 4px only between sibling sections (`WorkspaceBrowser.module.css:463-469`); row gaps are 2px (`WorkspaceBrowser.module.css:396-399`). Candidate unconditionally gives even the first depth-0 section `mt(4)` (`rust-u165c-view.rs:1758-1763`) and passes `depth + 1` to its own session rows (`rust-u165c-view.rs:1815-1819`), making those rows one indent level too deep.

### WR-06 — row base paint inset/padding geometry remains wrong

Fleet45 overlap: **residual**.

Oracle rows use a transparent `--dsh-sidebar-paint-inset` inline border, `background-clip: padding-box`, border-box sizing, and subtract that 3px inset from start padding (`Rows.module.css:1-15`). Candidate uses `sidebar::ROW_PADDING - view_ring_inset()` (`rust-u165c-view.rs:1309-1312`, `1919-1922`); `view_ring_inset` is focus-ring geometry (2px), while the actual `sidebar::PAINT_INSET=3.0` exists in `rust-layout-metrics-excerpt.txt:61-69` but is unused in row padding. There is no transparent border/background-clip analogue.

### WR-07 — oracle extensible row slots are absent

Fleet45 overlap: **residual**.

Oracle exposes/renders `sidebar.session.row.leading`, `sidebar.session.row.trailing`, and `sidebar.workspaces.session.row.action` (`Rows.tsx:628`, `660`, `675`; type lists at `Rows.tsx:50-52`). Candidate has none of those slot ids and instead hardcodes activity, archive/pin, and menu actions (`rust-u165c-view.rs:1324-1340`, `1369-1381`, `1383-1500`). Plugin-provided row seats therefore cannot appear in the oracle slots.

### WR-08 — session hover action strip cannot display

Fleet45 overlap: **residual-critical**.

Oracle `.sessionRow:hover .rowActions` and menu-open/keyboard focus reveal the strip with `display:inline-flex`, while resting time/pin is removed (`Rows.module.css:253-318`). Candidate session actions start `.hidden()` when no menu is open and group hover only sets `Visibility::Visible` (`rust-u165c-view.rs:1386-1399`). As with WR-01, GPUI display remains `None`, so More/archive/pin action controls cannot appear on hover.

### WR-09 — search-result row geometry remains wrong

Fleet45 overlap: **residual**.

Oracle search rows are column-layout, minimum 48px, `radius-lg`, paint-inset bordered/clipped, with title in a heading and workspace+snippet in a separate metadata line (`Rows.module.css:32-80`, `Rows.tsx:445-481`). Candidate uses an outer center-aligned row, `radius::SM` (8px rather than LG 16px), unconditional row padding, and places workspace text on the same line as the title while snippet becomes a second column child (`rust-u165c-view.rs:2865-2929`).

### WR-10 — drag insertion marker lacks oracle chevrons

Fleet45 overlap: **residual**.

Oracle insertion markers are a 12px strip composed of 55° and 125° chevron strokes plus a 2px rule (`Rows.module.css:361-384`; workspace equivalent `WorkspaceBrowser.module.css:471-495`). Candidate paints only a 2px solid bar and explicitly comments that the rule carries the marker alone (`rust-u165c-view.rs:1689-1704`); list-start insertion likewise is only `.h(px(2.0))` (`rust-u165c-view.rs:2704-2713`).

## Runtime evidence

Runtime validation completed with exact fresh binaries:

- Binary build time: `2026-11-29T09:24:01.185045+00:00`; both sha256, size, and mtime matched the manifest (`logs/runtime-preflight.json`, `binary-verification.txt`).
- Runtime lock: `/tmp/dsh51-runtime-lock` acquired by atomic mkdir at `2026-11-29T09:34:01.456540Z`, owned only by `lane=workspace-rows-icons-visual pid=68864`, and released at `2026-11-29T09:34:22.844140Z`. No other lane's lock was removed or stolen.
- Seeded workspace `workspace-target` with nonblank pinned session `Geometry validation row` plus blank `New Session`; all seed RPCs succeeded, including pin (`logs/runtime-results.json`).
- GUI launch: `2026-11-29T09:34:06.030693Z`, pid 69503, exact `/Users/devin/dsh-fleet51-runtime/dsh-gpui`.
- Screenshots: first `2026-11-29T09:34:17.212540Z`, last `2026-11-29T09:34:22.489003Z`; process tree terminated and `/tmp/dsh51-workspace-rows-icons-visual-runtime` removed.

Runtime visual confirmations:

1. `screenshots/02-sidebar-hover-workspace-row.png` / `02-full-hover-workspace-row.png` — the `workspace-target` row is hover-highlighted, its leading folder/chevron cell is empty, and no trailing More/new-session action strip appears. This confirms WR-01 exactly. Compare `screenshots/oracle-reference-workspace-row.png`, where the oracle shows the chevron and trailing actions.
2. `screenshots/03-sidebar-hover-session-row.png` / `03-full-hover-session-row.png` — the nonblank pinned `Geometry validation row` is hover-highlighted, its resting timestamp/pin disappears, but no More/archive/pin action strip appears. This confirms WR-08 exactly.
3. `screenshots/01z-sidebar-resting.png` — the same nonblank pinned row has resting trailing content before hover, corroborating the narrow resting-content pass.

The remaining failures are static exact-source contradictions; runtime seeding did not exercise nested tree dragging or search because those defects are already mechanically determined against the oracle.
