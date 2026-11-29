# fleet60 workspace-rows-icons-visual evidence

Generated: 2026-11-29T15:38:41.711375+00:00

Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (direct central `gpui-rust-rewrite`). Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript/React).

## Method and freshness

- Exact candidate blobs were extracted with `git show d6e23593...:path`; no mutable parent-checkout source was used for candidate predicates.
- Exact oracle blobs were extracted with `git show HEAD:path` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `source-freshness.txt` records commit metadata and blob ids. `source-hashes.txt` records artifact-copy hashes.
- Row-rendering files `ui-workspace/u165c/view.rs`, `ui-workspace/u163b/styles.rs`, `ui-prelude/components.rs`, and generated icons are byte-identical to fleet58 central725e. This is evidence of no row-renderer churn, not copied proof: every predicate in `static_compare.py` was rerun against the exact d6e23593 blobs.
- `integration-delta-stat.txt` / `integration-delta-names.txt` show post-fleet58 `main.rs` churn. Inspection of the diff (`/tmp/main-diff-725-to-d6e.patch` during validation) found Browser storage/session isolation plus Appearance-card tests/layout; no workspace row renderer, row action, hover, or snapshot-status fix. The integrator excerpt was nevertheless revalidated and produced the newly catalogued status-projection defect below.
- Binary verification (`binary-verification.json`): manifest candidate matches exactly; both binary sha256 and size match. Manifest/build time: `2026-11-29T15:20:18.665153+00:00`.

## Mechanical pass/fail matrix

| check | status | classification | note |
|---|---:|---|---|
| `icon-artwork-folder-chevron-actions` | PASS | unchanged-pass | All nine relevant glyph artwork entries are byte-identical in regular and medium weights; usage defects are separate checks. |
| `folder-open-close-selection` | PASS | unchanged-pass | Expanded rows select folder-open and collapsed rows folder-close. |
| `row-height-leading-slot` | PASS | unchanged-pass | Base 32px row and 16x20 leading slot dimensions match mechanically. |
| `session-resting-time-pending-pin` | PASS | unchanged-pass | Time/pending trailing label and one resting pin indicator exist; slot composition and hover replacement remain separately defective. |
| `folder-active-color-rule` | FAIL | residual | Rust ignores expanded state for direct current containment, so a collapsed directly-containing workspace can remain active-blue. |
| `workspace-action-glyph-geometry` | FAIL | residual | Ellipsis is rendered at 16px in both session and workspace strips versus oracle direct SVG 14px inside the 24px button. |
| `expanded-chevron-size-rotation-motion` | FAIL | residual | Rust uses size 16 and raw radians(90.0) with no 150ms transition. The prior fleet58 note incorrectly called the oracle chevron tertiary; exact CSS line 473 is caption, so color is not a defect. |
| `tree-indentation-first-section-spacing` | FAIL | residual | Oracle indents whole sections depth*12px and gives only sibling sections 4px. Rust gives even the first depth-0 section 4px, gives nested sections 2px, and indents a workspace's own sessions one extra depth level. |
| `session-row-base-paint-padding-geometry` | FAIL | residual | Rust has no 3px transparent paint-inset border/background-clip equivalent and subtracts the 2px focus-ring width instead, shifting content and widening painted hover/selection fill versus oracle. |
| `oracle-row-slot-composition` | FAIL | residual | Extensible leading/trailing/action/hover slot seats are absent, so plugin contributions cannot project into rows. |
| `session-hover-action-strip-display` | FAIL | residual | GPUI hidden() is display:none while the hover refinement only changes visibility; the session action strip can never be restored on hover. Keyboard focus-within action display is also absent. |
| `workspace-hover-folder-chevron-action-reveal` | FAIL | residual | The workspace chevron and action strip are mounted with display:none and hover only sets visibility, so neither can appear; the folder-hide half does fire, leaving a blank leading cell on hover. |
| `search-result-row-geometry` | FAIL | residual | Search rows use center row/radius-sm/workspace beside title rather than oracle column/two-line radius-lg geometry and metadata styling; archived restore visibility also ignores the oracle hover strip behavior. |
| `drag-insert-marker-chevrons` | FAIL | residual | Rust paints only the 2px rule; oracle requires the two diagonal chevron strokes joined to the rule. |
| `session-status-projection-incomplete` | FAIL | residual | The GPUI integrator drops unified pending-interaction and completion unread/failure fields, so even the correctly implemented row derivation cannot render oracle pending/completion icons or compact resting labels. Running-subagent counting can still fall back to per-Session running flags and is not counted as missing here. |
| `session-title-overflow-marquee` | FAIL | residual | Session-title overflow behavior is not oracle-equivalent: no resting ellipsis and no hover/menu marquee. |
| `running-activity-spinner-icon-motion` | FAIL | residual | Running activity marker artwork, size, and motion are not oracle-equivalent. |

## Defects

### `folder-active-color-rule` — residual

- Reproduction: Select a session directly owned by a workspace, collapse that workspace, and inspect folder color: oracle gates direct containment on expanded; Rust does not.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:204`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975`
- Fresh evidence: `{"oracle": "descendant || (expanded && direct)", "rust": "direct || descendant", "rust_line": 1975}`

### `workspace-action-glyph-geometry` — residual

- Reproduction: Make either row action strip visible and measure the ellipsis glyph: oracle direct SVG is 14x14 inside the 24px button; Rust uses 16px.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:455`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:456`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:457`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1435`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2083`
- Fresh evidence: `{"oracle": "iconButton direct svg 14x14", "rust_count_ellipsis_size16": 2, "rust_lines": [1435, 2083]}`

### `expanded-chevron-size-rotation-motion` — residual

- Reproduction: Hover/expand a workspace row and inspect chevron geometry/motion: oracle 14px, 90deg, 150ms; Rust 16px and raw 90 radians with no transition.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:166`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:170`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:473`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2010`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2012`
- Fresh evidence: `{"gpui": "radians() stores a raw radian value", "oracle": "14px artwork, rotate(90deg), 150ms; caption color matches Rust and is not a defect", "oracle_refs_extra": ["packages/client/ui-primitives/src/icons/artwork.ts:42 triangle-right-fill size 14", "gpui-display-radians-excerpt.txt"], "rust": "16px, radians(90.0), no transition token", "rust_lines": [1359, 2010, 2012]}`

### `tree-indentation-first-section-spacing` — residual

- Reproduction: Inspect first/nested workspace top spacing and child-session x positions in Workspace Tree grouping.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:520`, `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:577`, `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:467`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1763`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1804`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1818`
- Fresh evidence: `{"oracle": "depth*12 inherited by the whole section; sibling sections margin-top 4px", "rust": "own sessions depth+1; depth0 section always mt4; nested section mt ROW_GAP(2)", "rust_lines": [1763, 1804, 1818]}`

### `session-row-base-paint-padding-geometry` — residual

- Reproduction: Measure session/project row fill and content x geometry: oracle has 3px transparent inline paint inset with background clipping; Rust has no paint inset and subtracts focus-ring width instead.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:7`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:8`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:11`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1310`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3124`
- Fresh evidence: `{"oracle": "3px transparent border + background-clip + padding subtraction", "rust": "view_ring_inset=focus ring width 2px, no PAINT_INSET usage", "rust_lines": [1310, 3124]}`

### `oracle-row-slot-composition` — residual

- Reproduction: Contribute to sidebar.session.row.leading/trailing/hover or sidebar.workspaces.session.row.action in a plugin: oracle projects those occupants; Rust has no seats.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:628`, `packages/client/ui-workspace/src/client/rows/Rows.tsx:660`, `packages/client/ui-workspace/src/client/rows/Rows.tsx:537`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1324`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1383`
- Fresh evidence: `{"oracle": "leading/trailing/action/hover slots", "rust": "slot ids absent; hardcoded activity/archive/pin"}`

### `session-hover-action-strip-display` — residual

- Reproduction: Hover a nonblank session row: oracle replaces resting content with action strip; Rust hides resting content but actions remain display:none because hover changes only visibility.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:308`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:314`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1394`
- Fresh evidence: `{"gpui": "hidden() sets Display::None", "oracle": ".sessionRow:hover .rowActions display:inline-flex", "rust": "display:none base plus visibility-only hover refinement", "rust_line": 1394}`

### `workspace-hover-folder-chevron-action-reveal` — residual

- Reproduction: Hover a workspace row: oracle hides folder and displays chevron/actions; Rust folder can hide but chevron/actions remain display:none because hover changes only visibility.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:159`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:267`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2040`
- Fresh evidence: `{"gpui": "hidden() sets Display::None", "oracle": "projectRow hover sets chevron and rowActions display:inline-flex", "rust": "chevron and workspace actions use hidden()/display:none base with visibility-only group_hover refinement", "rust_lines": [2001, 2040]}`

### `search-result-row-geometry` — residual

- Reproduction: Search for a session with workspace+snippet metadata and inspect row layout: oracle two-line radius-lg metadata row; Rust one-line-centered radius-sm layout.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:32`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:40`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:77`, `packages/client/ui-workspace/src/client/rows/Rows.tsx:476`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2870`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2874`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2914`
- Fresh evidence: `{"oracle": "column row, radius-lg, metadata line, hover-only archived restore", "rust": "outer center row, radius-sm, workspace beside title, always-mounted restore", "rust_lines": [2870, 2874, 2914]}`

### `drag-insert-marker-chevrons` — residual

- Reproduction: Drag a compatible session/workspace over a drop half: oracle draws 55deg/125deg chevrons plus rule; Rust draws only the 2px bar.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:371`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:377`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1699`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1691`
- Fresh evidence: `{"oracle": "55deg+125deg chevron strokes plus rule", "rust": "2px bar only; source comment says GPUI has no multi-gradient paint"}`

### `session-status-projection-incomplete` — residual

- Reproduction: Create or seed a session with pending approval/question or unread completion/failure and inspect the leading dot, trailing compact label, and hover status lines.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:326`, `packages/client/ui-workspace/src/client/tree.ts:401-417`
- Rust refs: `rust/apps/dsh-gpui/src/main.rs:11122-11134`, `rust/crates/client/ui-core/src/workspace/tree.rs:393-397`
- Fresh evidence: `{"oracle": "useSessionStatus feeds pendingInteraction, completionUnread/Failed, and running child counts into row derivation", "rust": "sync_workspace_sessions publishes only running plus SessionStatus::default() for every other field"}`

### `session-title-overflow-marquee` — residual

- Reproduction: Use a long session title: oracle ellipsizes at rest and marquees it on hover/menu-open; Rust clips without ellipsis and has no marquee.
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:562`, `packages/client/ui-workspace/src/client/rows/Rows.tsx:589`, `packages/client/ui-workspace/src/client/rows/Rows.tsx:630`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:184`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:320`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1342`, `rust/crates/ui-prelude/src/components.rs:148`, `rust/crates/ui-prelude/src/components.rs:151`
- Fresh evidence: `{"oracle": "resting ellipsis plus hover/menu MarqueeText with pointer handlers", "rust": "plain overflow-hidden/nowrap truncated(); component comment says text_ellipsis is not used"}`

### `running-activity-spinner-icon-motion` — residual

- Reproduction: Start work in a session and inspect the leading activity marker: oracle shows a 14px track+breathing-arc spinner; Rust shows a smaller rotating loading-outline glyph.
- Oracle refs: `packages/client/ui-primitives/src/StateDot.tsx:50`, `packages/client/ui-primitives/src/StateDot.module.css:47`, `packages/client/ui-primitives/src/StateDot.module.css:68`
- Rust refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3015`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3016`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3023`
- Fresh evidence: `{"oracle": "14px StateDot ongoing SVG: track plus breathing dash arc rotating in 1.5s, synchronized to document time", "rust": "10px loading-outline product glyph rotating linearly in 1.5s", "rust_lines": [3015, 3023]}`


## Runtime attempt

- Harness: `runtime_validate.py`; driver log `logs/runtime-driver.stdout.log`; action/lock log `logs/runtime-actions.jsonl`; preflight `logs/runtime-preflight.json`; final `logs/runtime-results.json`.
- Started: `2026-11-29T15:27:45.133538Z`. It verified the fresh manifest hashes before attempting any launch.
- The harness never launched `dsh-gpui`: `/tmp/dsh60-runtime-lock` remained owned by other fleet60 lanes for the full 600-second acquisition window and timed out at 2026-11-29T15:37:45Z. No lock was stolen, no stale binary was used, no GUI process tree was launched, and `/tmp/dsh60-wriv-runtime` is absent/clean.
- Screenshots directory is therefore empty. Runtime status: `blocked-lock`. This does not weaken the static failure verdict because the failing predicates are direct mechanical contradictions with the oracle at exact source.

## Notes on fleet58 divergence

- The 10 fleet58 failures remain residual at d6e23593.
- Fleet58's chevron color wording was partially wrong: exact oracle CSS line 473 sets `.chevron` to caption, matching Rust. The chevron defect remains for 16px vs 14px artwork, raw `radians(90.0)` rather than 90 degrees, and missing 150ms motion.
- Three additional exact-source visual defects were catalogued in fleet60 rather than copied from fleet58: incomplete unified status projection, missing session-title ellipsis/marquee, and non-oracle running spinner artwork/motion. They are classified residual because the row renderer is byte-identical and no evidence shows they were introduced at d6e23593; fleet60 newly catalogues pre-existing gaps.
