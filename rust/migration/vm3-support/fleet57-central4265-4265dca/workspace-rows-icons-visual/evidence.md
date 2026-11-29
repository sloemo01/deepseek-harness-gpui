# Lane `workspace-rows-icons-visual` evidence — fleet57 central 4265dcae

Validation target: workspace/project/session row geometry, folder/chevron/icons, hover/resting/action strips in the exact direct central Rust/GPUI candidate, compared mechanically with the TypeScript/React oracle.

## Provenance and freshness

- Exact candidate commit: `4265dcaee0524760e053106a80a1dab890e3831f` (`Expect the shipped session title projection`, committed `2026-11-29 05:34:36 -0800`; see `commit-metadata.txt`).
- Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Oracle files under `oracle/` were copied from that clean checkout; object hashes are in `oracle-artifact-hashes.txt`.
- Candidate predicates use only `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` output saved as `rust-u165c-view.rs`, `rust-generated-icons.rs`, and `rust-u163b-styles.rs`; the mutable parent checkout was not used for candidate predicates.
- `source-object-hashes.json` proves all three lane-relevant candidate blobs are byte-identical to fleet56 central 71192adb. `broader-relevant-diffstat-fleet56-to-candidate.txt` also shows `rust/crates/client/ui-workspace`, `rust/crates/ui-prelude`, and `rust/apps/dsh-gpui/src/main.rs` unchanged; the post-fleet56 feature delta is elsewhere (`full-diffstat-fleet56-to-candidate.txt`). This is freshness evidence, not copied fleet56 proof: `compare_icons.py` and `static_compare.py` were rerun on the exact 4265dcae blobs.
- Integration proof (`integration-evidence.txt`): exact candidate `rust/apps/dsh-gpui/src/main.rs` imports `WorkspaceBrowser` at lines 334/338, stores it at line 4539, constructs it at line 5133, subscribes at line 5187, handles events at line 11662, mounts it at line 14999, and updates it at line 20545.
- Runtime manifest candidate matches exactly. Binaries were sha256-verified at `2026-11-29T13:47:27.721113Z`; build time `2026-11-29T13:44:49.602918+00:00`. See `binary-verification.json`.

## Runtime measurement

- Runtime status: `blocked-lock`. The lane did not steal `/tmp/dsh57-runtime-lock`; observed owners are in `runtime-lock-observations.log` and `logs/runtime-actions.jsonl`. No stale/non-manifest binary was launched.

## Mechanical pass/fail matrix

Counts: **4 pass / 10 fail**. Classification counts: fixed 0, residual 10, new 0, stale 0, unchanged pass 4. Full machine-readable matrix: `pass-fail-matrix.json`; details/reproduction: `defects.json`.

| Check | Result | Classification | Key oracle ref | Key Rust ref |
|---|---:|---|---|---|
| `icon-artwork-folder-chevron-actions` | pass | unchanged-pass | `packages/client/ui-primitives/src/icons/artwork.ts:28,35,42,85-86,108,117-119` | `rust/crates/ui-prelude/src/generated/icons.rs:43,92,141,435,442,596,659,666,673` |
| `folder-open-close-selection` | pass | unchanged-pass | `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-230` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1970 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `row-height-leading-slot` | pass | unchanged-pass | `packages/client/ui-workspace/src/client/rows/Rows.module.css:111-140` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303,1331-1332 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `session-resting-time-pending-pin` | pass | unchanged-pass | `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-662` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1347-1381 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `folder-active-color-rule` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.tsx:204` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `workspace-action-glyph-geometry` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1435,2083 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `expanded-chevron-size-color-rotation-motion` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:132-140,164-171` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2013 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `tree-indentation-first-section-spacing` | fail | residual | `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:520` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1763,1818,1838 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `session-row-base-paint-padding-geometry` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312,3122-3126 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `oracle-row-slot-composition` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.tsx:628,660,675` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1324-1540 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `session-hover-action-strip-display` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:254-264,303-318` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1398 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `workspace-hover-folder-chevron-action-reveal` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162,254-270` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2006,2038-2044 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `search-result-row-geometry` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:32-48,60-109` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2865-2929 (artifact copy rust-u165c-view.rs same numbered lines)` |
| `drag-insert-marker-chevrons` | fail | residual | `packages/client/ui-workspace/src/client/rows/Rows.module.css:354-394` | `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1705-1720 (artifact copy rust-u165c-view.rs same numbered lines)` |

## Defect summary and reproduction

### `folder-active-color-rule` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.tsx:204`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Select a session directly owned by a workspace, collapse that workspace, and inspect folder color: oracle gates direct containment on expanded; Rust does not.
- Evidence: Rust ignores expanded state for direct current containment, so a collapsed directly-containing workspace can remain active-blue.

### `workspace-action-glyph-geometry` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1435,2083 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Make either row action strip visible and measure the ellipsis glyph: oracle direct SVG is 14x14 inside the 24px button; Rust uses 16px.
- Evidence: Ellipsis is rendered at 16px in both session and workspace strips versus oracle direct SVG 14px inside the 24px button.

### `expanded-chevron-size-color-rotation-motion` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:132-140,164-171`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2013 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Hover/expand a workspace row and inspect chevron: oracle 14px tertiary 90deg with 150ms transition; Rust 16px caption raw radians(90.0) with no transition.
- Evidence: Rust uses size 16/caption/raw radians(90.0)/no transition versus oracle 14px/tertiary/90deg/150ms. GPUI radians() takes radians, so 90 is not 90 degrees.

### `tree-indentation-first-section-spacing` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:520; packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:463-469`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1763,1818,1838 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Inspect first depth-0 workspace top spacing and child-session x positions: oracle indents whole sections depth*12px and margins only sibling sections; Rust always mt4 at depth 0 and depth+1 for own sessions.
- Evidence: The first depth-0 section gets a 4px top margin and own sessions are indented one extra depth level.

### `session-row-base-paint-padding-geometry` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312,3122-3126 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Measure session row fill/content x geometry: oracle has 3px transparent inline paint inset with background-clip; Rust has no paint inset and subtracts focus-ring width instead.
- Evidence: Rust has no 3px transparent paint-inset border/background-clip equivalent and subtracts the 2px focus-ring width instead.

### `oracle-row-slot-composition` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.tsx:628,660,675`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1324-1540 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Contribute to sidebar.session.row.leading/trailing or sidebar.workspaces.session.row.action in a plugin: oracle projects slots; Rust has no slot seats.
- Evidence: Extensible leading/trailing/action slot seats are absent, so plugin contributions cannot project into rows.

### `session-hover-action-strip-display` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:254-264,303-318`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1398 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Hover a nonblank session row: oracle replaces resting content with action strip; Rust actions remain display:none because hover changes only visibility.
- Evidence: GPUI hidden() is display:none while the hover refinement only changes visibility; the session action strip can never be restored on hover.

### `workspace-hover-folder-chevron-action-reveal` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162,254-270`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2006,2038-2044 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Hover a workspace row: oracle hides folder and displays chevron/actions; Rust folder can hide but chevron/actions remain display:none because hover changes only visibility.
- Evidence: Relative to fleet45 this remains a changed regression first observed in direct central c9ff5b75 and still residual at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f: chevron and action strip are mounted with display:none and hover only sets visibility, so neither can appear. The folder hide half can disappear, worsening the row.

### `search-result-row-geometry` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:32-48,60-109; packages/client/ui-workspace/src/client/rows/Rows.tsx:430-483`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2865-2929 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Search for a session with workspace+snippet metadata and inspect row layout: oracle two-line radius-lg metadata row; Rust one-line-centered radius-sm layout.
- Evidence: Search rows use center row/radius-sm/workspace beside title rather than oracle column/two-line radius-lg geometry and metadata styling.

### `drag-insert-marker-chevrons` — residual
- Oracle: `packages/client/ui-workspace/src/client/rows/Rows.module.css:354-394`
- Rust: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1705-1720 (artifact copy rust-u165c-view.rs same numbered lines)`
- Reproduction: Drag a compatible session/workspace over a drop half: oracle draws 55deg/125deg chevrons plus rule; Rust draws only the 2px bar.
- Evidence: Rust paints only the 2px rule; oracle requires the two diagonal chevron strokes joined to the rule.

## Passes

- `icon-artwork-folder-chevron-actions`: All nine relevant row glyph SVGs/default sizes remain byte-identical in regular and medium weights.
- `folder-open-close-selection`: Expanded rows select folder-open and collapsed rows folder-close.
- `row-height-leading-slot`: Base 32px row and 16x20 leading slot dimensions match mechanically.
- `session-resting-time-pending-pin`: Time/pending trailing label and one resting pin indicator exist; slot composition remains separately defective.

## GPUI display/visibility proof

`gpui-api-semantics.txt` records that GPUI 0.2.2 `hidden()` sets `display = Display::None`, while the Rust hover refinements only set `visibility = Visibility::Visible`; visibility cannot restore an element removed from layout. The same file records `radians(value)` as raw radians, so `radians(90.0)` is not the oracle CSS `rotate(90deg)`.

## Artifact discipline

Only JSON, text logs/scripts, oracle/candidate source excerpts, screenshots, and the small manifest copy are present. No binaries, node_modules, target directories, runtime caches, `.tmp` extraction trees, or large runtime state were copied. The runtime temp root is removed by `runtime_validate.py` when runtime execution occurs.
