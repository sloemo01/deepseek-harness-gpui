# fleet58 workspace-rows-icons-visual evidence

Generated: 2026-11-29T14:30:09.367204+00:00

Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central gpui-rust-rewrite). Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript/React).

## Method

- Exact candidate blobs extracted with `git show 725e33f2...:path` into this artifact dir (rust-u165c-view.rs, rust-u163b-styles.rs, rust-generated-icons.rs); no mutable-checkout predicates.

- Oracle rows sources extracted at oracle commit into oracle/ subtree.

- Mechanical predicate script static_compare.py rerun against the fresh blobs; results in static-auto-checks.json.

- Binary verification: binary-verification.json — dsh and dsh-gpui sha256 both match /Users/devin/dsh-fleet58-runtime/build-manifest.json (built_at 2026-11-29T14:26:27Z, candidate commit match true).

## Delta from fleet57 candidate 4265dcae

- rust/crates/ui-prelude/src/generated/icons.rs: blob-identical (7b83d0d9...).

- rust/crates/client/ui-workspace/src/units/u163b/styles.rs: blob-identical (cb4335c7...).

- rust/crates/client/ui-workspace/src/units/u165c/view.rs: changed, but the entire diff is confined to lines 3131+ (account_keys_to_retain retention logic + its unit test). No row rendering, icon, hover, action strip, indentation, paint, search-row, or drag-marker code changed. All defect line numbers verified verbatim at candidate (e.g. line 1975 `let color = if group.contains_current || contains_current_descendant {`, line 1435 ellipsis size 16, lines 2002/2010/2012 chevron 16px/caption/radians(90.0)).

- post-fleet57 feature churn (WebKit browser sidebar, permission plane, streaming transcript, etc.) does not touch workspace row geometry/icons.

## Pass/fail matrix (static, mechanical, exact-source)

| check | status | note |
|---|---|---|
| icon-artwork-folder-chevron-actions | pass | All nine relevant row glyph SVGs/default sizes remain byte-identical in regular and medium weights. |
| folder-open-close-selection | pass | Expanded rows select folder-open and collapsed rows folder-close. |
| row-height-leading-slot | pass | Base 32px row and 16x20 leading slot dimensions match mechanically. |
| session-resting-time-pending-pin | pass | Time/pending trailing label and one resting pin indicator exist; slot composition remains separately defective. |
| folder-active-color-rule | fail | Rust ignores expanded state for direct current containment, so a collapsed directly-containing workspace can remain active-blue. |
| workspace-action-glyph-geometry | fail | Ellipsis is rendered at 16px in both session and workspace strips versus oracle direct SVG 14px inside the 24px button. |
| expanded-chevron-size-color-rotation-motion | fail | Rust uses size 16/caption/raw radians(90.0)/no transition versus oracle 14px/tertiary/90deg/150ms. GPUI radians() takes radians, so 90 is not 90 degrees. |
| tree-indentation-first-section-spacing | fail | The first depth-0 section gets a 4px top margin and own sessions are indented one extra depth level. |
| session-row-base-paint-padding-geometry | fail | Rust has no 3px transparent paint-inset border/background-clip equivalent and subtracts the 2px focus-ring width instead. |
| oracle-row-slot-composition | fail | Extensible leading/trailing/action slot seats are absent, so plugin contributions cannot project into rows. |
| session-hover-action-strip-display | fail | GPUI hidden() is display:none while the hover refinement only changes visibility; the session action strip can never be restored on hover. |
| workspace-hover-folder-chevron-action-reveal | fail | Relative to fleet45 this remains a changed regression first observed in direct central c9ff5b75 and still residual at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f: chevron and action strip are mounted with display:none and hover only sets visibility, so neither can appear. The folder hide half can disappear, worsening the row. |
| search-result-row-geometry | fail | Search rows use center row/radius-sm/workspace beside title rather than oracle column/two-line radius-lg geometry and metadata styling. |
| drag-insert-marker-chevrons | fail | Rust paints only the 2px rule; oracle requires the two diagonal chevron strokes joined to the rule. |

## Defects

All 10 failing checks are residual from fleet45/fleet57; see defects.json for reproduction steps, oracle refs with file/line, rust refs, and fresh mechanical evidence. None fixed; none new.

## Runtime

Runtime validation harness runtime_validate.py seeds an isolated host (workspace + pinned/renamed/blank sessions), launches the manifest-verified dsh-gpui under /tmp/dsh58-runtime-lock, and captures resting/hover/selected/context-menu sidebar screenshots. Results: logs/runtime-results.json, screenshots/, logs/runtime-actions.jsonl. See result.json for final runtime status.
