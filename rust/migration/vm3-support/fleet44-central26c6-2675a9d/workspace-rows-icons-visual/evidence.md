# Lane `workspace-rows-icons-visual` evidence

Validation target: workspace/project/session row geometry, folder/chevron/icons, hover, resting strips, and action strips in the integrated Rust/GPUI candidate, compared mechanically with the TypeScript/React oracle.

## Provenance and freshness

- Candidate validation commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Candidate commit subject/date: `Fix central26 integration compile validation`, `Sat Nov 28 21:19:30 2026 -0800`
- Central integration commit named by the manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- Oracle checkout/commit: `/Users/devin/repos/deepseek-harness`, `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Integrated implementation proof: `integration-evidence.txt` shows `rust/apps/dsh-gpui/src/main.rs` imports and constructs `dsh_client_ui_workspace::units::u165c::{BrowserSnapshot, WorkspaceBrowser, WorkspaceBrowserEvent}` and mounts `self.workspace_browser`. Therefore `rust-u165c-view.rs` is the row implementation used by the candidate binary; `u163a`/shared `NavigationList` files are supporting context only.
- Every Rust comparison used exact `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` extracts in this artifact, not the mutable parent checkout.
- Runtime manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`
- Manifest candidate commit: exact match `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Binary built at: `2026-11-29T05:19:43.209565+00:00`
- Hash verification at: `2026-11-29T05:29:43Z` (`binary-verification.txt`); both `dsh` and `dsh-gpui` sha256/size values match the manifest exactly.

## GPUI semantic evidence

`gpui-api-semantics.txt` contains exact GPUI 0.2.2 excerpts from the cargo registry version locked by the candidate:

1. `.hidden()` sets `display = Some(Display::None)`.
2. `Visibility::Hidden` means not drawn while still taking layout space.
3. `group_hover` only refines style fields when the group hitbox is hovered; setting `visibility = Visible` does not restore `display`.
4. `radians(value)` wraps a raw radian value; it does not interpret the input as degrees.

## Mechanical comparison summary

Machine-readable matrix: `static-matrix.json`. Mechanical predicate output: `static-auto-checks.json` / `static_compare_stdout.json` produced by `static_compare.py`. Icon byte comparison: `icon-artwork-comparison.json` / `.txt`. Result: **5 pass / 9 fail / 0 partial**.

| Check | Result | Fleet40 overlap | Evidence |
|---|---:|---|---|
| Row icon artwork | PASS | unchanged pass | Nine relevant glyphs byte-identical in both weights; `icon-artwork-comparison.json`. |
| Folder open/close selection | PASS | unchanged pass | Oracle `Rows.tsx:228-230`; Rust `rust-u165c-view.rs:1991-1995`. |
| Row height and leading slot | PASS | unchanged pass | Oracle `Rows.module.css:111-124,132-140`; Rust `rust-u165c-view.rs:49-52,1319,1343-1355,1931,2001-2010`. |
| Workspace hover folder/chevron/action reveal | PASS | fixed | Oracle `Rows.module.css:156-162,266-270`; Rust `rust-u165c-view.rs:1922-1977,2001-2034,2053-2135`. Workspace chevron now uses visibility rather than display none, and the workspace strip is render-state-owned. |
| Session resting time/pending/pin baseline | PASS | fixed in part | Oracle `Rows.tsx:650-662`; Rust `rust-u165c-view.rs:1363-1397`. Time/pending label and one resting pin indicator are now present. Missing slots remain a separate failure. |
| Folder active color rule | FAIL | residual | Oracle `Rows.tsx:204`; Rust `rust-u165c-view.rs:1996-2000`. |
| Workspace action glyph geometry | FAIL | changed/newly visible | Oracle `Rows.module.css:438-458`; Rust `rust-u165c-view.rs:2053-2135`. |
| Chevron size/color/rotation/motion | FAIL | residual | Oracle `artwork.ts:42`, `Rows.module.css:132-140,164-171`; Rust `rust-u165c-view.rs:2022-2031`. |
| Tree indentation and first-section spacing | FAIL | residual | Oracle `WorkspaceBrowser.tsx:520`, `WorkspaceBrowser.module.css:467-468,396-400`; Rust `rust-u165c-view.rs:1774-1780,1818-1835`. |
| Session row paint/padding geometry | FAIL | residual, narrowed | Oracle `Rows.module.css:1-16`; Rust `rust-u165c-view.rs:1323-1328,3140-3144`. |
| Oracle row slot composition | FAIL | residual/changed | Oracle `Rows.tsx:625-628,660,668-675`; Rust `rust-u165c-view.rs:1340-1551`. |
| Session hover action strip display | FAIL | residual critical | Oracle `Rows.module.css:303-324`; Rust `rust-u165c-view.rs:1402-1415`; GPUI semantics above. |
| Search result row geometry | FAIL | residual | Oracle `Rows.module.css:32-48,60-109`, `Rows.tsx:430-483`; Rust `rust-u165c-view.rs:2856-2995`. |
| Drag insertion marker chevrons | FAIL | residual | Oracle `Rows.module.css:354-394`, `browser-styles.client.spec.ts:100-119`; Rust `rust-u165c-view.rs:1705-1720`. |

## Defects and reproduction notes

### DEF-1 — Collapsed current workspace folder is incorrectly active-blue (residual)

- Oracle: `Rows.tsx:204` computes `containsCurrentDescendant || (group.expanded && group.containsCurrent)`.
- Rust: `rust-u165c-view.rs:1996-2000` computes `group.contains_current || contains_current_descendant`.
- Reproduction: select a session directly owned by a workspace, then collapse that workspace. Oracle removes active business-primary color for direct containment while collapsed; Rust keeps the folder blue.

### DEF-2 — Workspace/session context-menu ellipsis is oversized (changed/newly visible)

- Oracle: `Rows.module.css:438-458` makes every row icon button 24x24 with -4px margins and direct SVG geometry 14x14.
- Rust: `rust-u165c-view.rs:2100` renders workspace `ellipsis-outline` at 16px; `rust-u165c-view.rs:1451` does the same for sessions.
- Reproduction: hover a workspace row (or inspect the session strip if display is fixed): the ellipsis glyph is 16px rather than the oracle's 14px. Other button box geometry (24px, -4px, gap 12) now matches.

### DEF-3 — Expanded chevron has wrong size, color, angle, and motion (residual)

- Oracle: `artwork.ts:42` triangle default size 14; `Rows.module.css:132-140` slot color tertiary; `Rows.module.css:164-171` rotate exactly 90 degrees with a 150ms ease-in-out transition.
- Rust: `rust-u165c-view.rs:2022-2031` renders size 16, caption color, `radians(90.0)`, and no transition.
- GPUI: `radians()` is raw radians. 90 radians modulo one turn is approximately 116.62 degrees, not 90 degrees.
- Reproduction: expand/collapse a workspace row and compare chevron orientation, size, color, and animation.

### DEF-4 — Tree indentation and first-section spacing remain wrong (residual)

- Oracle: `WorkspaceBrowser.tsx:520` sets `--dsh-workspace-indent` to `depth * 12px` on the whole section; both header and own session rows inherit that same depth. `WorkspaceBrowser.module.css:467-468` adds 4px only between sibling group sections.
- Rust: `rust-u165c-view.rs:1774-1780` gives every depth-0 section `mt=4`, including the first; `rust-u165c-view.rs:1831-1835` renders own sessions at `depth + 1`; row padding uses that depth at `rust-u165c-view.rs:1325-1327`.
- Reproduction: inspect the first root workspace's top spacing and x-position of its session rows. The first section has extra top margin and child sessions are one 12px level too deep.

### DEF-5 — Session row paint inset and inline content geometry do not match oracle (residual, narrowed)

- Oracle: `Rows.module.css:1-16` uses radius-md, transparent 3px inline border, `background-clip: padding-box`, padding `0 8px`, and start padding `12px - 3px + indent`. The sidebar contract defines paint inset 3px.
- Rust: `rust-u165c-view.rs:1323-1328` now uses radius-md and right padding 8, but no 3px transparent border/background clipping exists; `rust-u165c-view.rs:3140-3144` subtracts focus-ring width 2 instead of paint inset 3.
- Reproduction: compare selected/hover row fill and text x-position. Oracle fill is inset 3px on both sides and content starts 12px+indent from the outer row edge; Rust fill reaches the edge and content starts 10px+indent.
- Fleet40 narrowing note: radius, right padding, root gap, and title margins have been fixed; this defect is now specifically paint inset/padding geometry.

### DEF-6 — Oracle row slot composition is absent (residual/changed)

- Oracle: `Rows.tsx:625-628` can render the `sidebar.session.row.leading` seat when idle; `Rows.tsx:660` renders the `sidebar.session.row.trailing` seat; `Rows.tsx:668-675` renders `contextMenu.button` plus the extensible `sidebar.workspaces.session.row.action` slot.
- Rust: `rust-u165c-view.rs:1340-1551` hardcodes activity, archive, and pin only. There is no leading/trailing seat or extensible quick-action slot composition.
- Reproduction: install/enable any plugin contributing to those row seats and compare rows. Oracle shows the contributions; Rust cannot project them.

### DEF-7 — Session hover action strip can never appear on hover (residual critical)

- Oracle: `Rows.module.css:303-324` hides resting content and reveals row actions on hover/menu-open/keyboard focus; `Rows.tsx:664-678` composes the strip.
- Rust: `rust-u165c-view.rs:1402-1415` builds actions with `.hidden()` and then only sets `visibility = Some(Visibility::Visible)` in `group_hover`.
- GPUI: `.hidden()` is `display:none`; hover refinement does not restore display. Therefore the actions never lay out or paint on hover, while the resting strip is hidden, leaving the trailing row blank. Keyboard focus-within reveal is also absent because rows are not wired as focusable row controls here.
- Reproduction: hover a nonblank session row. Oracle shows ellipsis + access-gated quick actions; Rust shows no action strip.

### DEF-8 — Search result rows do not use oracle two-line geometry (residual)

- Oracle: `Rows.module.css:32-48` column-flex rows, min-height 48, radius-lg(16), padding 4px 9px after paint inset; `Rows.module.css:60-109` separate title heading and metadata line containing workspace plus snippet; `Rows.tsx:430-483` archived unarchive is access-gated and inside hover row actions.
- Rust: `rust-u165c-view.rs:2856-2995` uses an outer center-aligned row, radius-sm(8), px 12, py 6, workspace beside the title, snippet as a second line inside a text column, different meta typography/colors, and always-visible archived restore without the oracle access gate/hover rule.
- Reproduction: run workspace search with a session result that has a workspace and snippet. Compare line structure, radius, padding, workspace/snippet placement, and archived restore affordance.

### DEF-9 — Drag insertion marker still lacks chevrons (residual)

- Oracle: `Rows.module.css:354-394` and mechanical oracle test `browser-styles.client.spec.ts:100-119` require a 12px strip with two diagonal chevron strokes joined to a 2px rule.
- Rust: `rust-u165c-view.rs:1705-1720` paints only a 2px bar; the local comment explicitly says the rule carries the marker on its own.
- Reproduction: drag a compatible session/workspace row over a drop half. Oracle shows leading chevrons plus rule; Rust shows only the rule.

## Runtime status

The exact fresh binaries were hash-verified, but no GUI process was launched before this static report because `/tmp/dsh44-runtime-lock` was continuously owned by other fleet lanes during the validation window. Observations are in `runtime-lock-observations.log`; this lane never stole or removed another lane's lock. Runtime scripts adapted from the fleet harness are present (`run-runtime.sh`, `seed-host.py`, `capture-runtime.sh`) and use isolated `/tmp/dsh44-wrows-seed` state with cleanup, but they were not executed without the lock.

This does not weaken the failure verdict: DEF-1 through DEF-9 are exact source/oracle mechanical mismatches. In particular DEF-7 is a source-level certainty under the locked GPUI 0.2.2 display/visibility semantics, independent of screenshot timing.

## Artifact hygiene

This artifact contains source excerpts, oracle excerpts, JSON, scripts, logs, and text evidence only. No binaries, node_modules, target directories, dependency caches, isolated-home payload caches, or extraction trees were copied here. Temporary full `main.rs` extraction used to produce `integration-evidence.txt` was deleted immediately.
