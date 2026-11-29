# Lane `workspace-rows-icons` evidence

Validation target: Rust/GPUI workspace/project/session rows, chevrons, folders, and hover-action geometry at central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`), compared mechanically with the TypeScript/React oracle.

## Provenance and freshness

- Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- Central committer date: `2026-11-28T19:33:28-08:00`
- Central subject: `docs: update README progress — tool execution, plugin registry matrix, right-sidebar contents, validation results`
- Oracle checkout used for file/line comparison: `/Users/devin/repos/deepseek-harness`, commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Parent Rust checkout warning: the parent working checkout was behind central, so every Rust comparison used exact `git show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>` extracts copied here (`rust-u165c-view.rs`, `rust-ui-prelude-navigation.rs`, `rust-generated-icons.rs`).
- Correct integrated Rust implementation: `rust/crates/client/ui-workspace/src/units/u165c/view.rs`; the older `ui-prelude` navigation row implementation is retained only as supporting evidence.
- Runtime manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json`
- Manifest central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (exact match)
- Binary built at: `2026-11-29T03:47:29Z`
- Manifest written at: `2026-11-29T03:47:59.272607Z`
- `dsh-gpui` sha256 verified locally: `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a` (exact manifest match)
- `dsh-gpui` local stat: size `52269216`, mtime `Nov 28 19:47:29 2026` local / `2026-11-29T03:47:29Z` UTC
- Binary hash verification timestamp: `2026-11-29T03:49:38Z`

## Oracle/GPUI semantic evidence

`gpui-api-semantics.txt` contains exact GPUI API excerpts showing:

1. `.hidden()` sets `display = Some(Display::None)`.
2. `Visibility::Hidden` means hidden but still taking layout space.
3. `group_hover` stores a `StyleRefinement`, and element paint applies `style.refine(&group_hover.style)` when the group hitbox is hovered.
4. `radians(value)` wraps the supplied value directly as radians; it does not convert degrees.

Thus a base `.hidden()` element whose hover refinement only sets `visibility = Visible` remains `display:none`; and `radians(90.0)` means 90 radians, not 90 degrees.

## Mechanical comparison matrix

The machine-readable matrix is `static-matrix.json`; the exact checker is `static_compare.py` and its stdout is `static_compare.log`.

Summary: **3 pass / 9 fail / 0 partial**.

| Check | Result | Evidence |
|---|---:|---|
| Row icon artwork | PASS | Oracle generated regular-stroke SVGs and central Rust generated SVGs are byte-identical for folder-close, folder-open, triangle-right-fill, ellipsis-outline, new-chat-outline, pin-fill, pin-outline, archive-outline, and unarchive-outline; see `icon-artwork-comparison.txt`. |
| Folder open/close selection | PASS | Oracle `Rows.tsx:228-230`; Rust `rust-u165c-view.rs:1625-1629`. |
| Row height and leading slot | PASS | Oracle `Rows.module.css:111-124,132-140`; Rust `rust-u165c-view.rs:232-235,1121-1134,1635-1643`. |
| Folder active color rule | FAIL | Oracle `Rows.tsx:204`; Rust `rust-u165c-view.rs:1630-1634`. |
| Workspace hover folder/chevron/action reveal | FAIL | Oracle `Rows.module.css:156-162,266-270`; Rust `rust-u165c-view.rs:1649-1668,1693-1699`; GPUI semantics above. |
| Expanded chevron size/rotation/motion | FAIL | Oracle artwork default `14`, CSS `rotate(90deg)` + `150ms`; Rust `size(16)`, `radians(90.0)`, no transition. |
| Tree indentation and first-section spacing | FAIL | Oracle group-level `--dsh-workspace-indent`; Rust passes `depth+1` into sessions and gives first root section `mt=4`. |
| Session row base geometry | FAIL | Oracle shared row radius-md/8px padding/paint-inset/session title margin; Rust radius-sm/pr=9/gap=6/mr=6/no paint inset. |
| Session resting trailing content | FAIL | Oracle relative time/pending label/trailing seats/one pinned indicator; Rust omits time/pending and duplicates pin affordance. |
| Session hover action strip | FAIL | Oracle context menu then slot actions, 24x24/-4px margin/access gates; Rust always-visible hardcoded archive+pin 20x20 and no context menu/access gate. |
| Search-result row geometry | FAIL | Oracle two-line min-height 48/radius-lg/4px-9px; Rust single-row radius-sm/px=12/py=6/title-line workspace. |
| Drag insertion marker chevrons | FAIL | Oracle two diagonal chevrons joined to 2px rule; Rust comment/code admits only the 2px rule. |

The table has 12 rows because icon-artwork coverage is decomposed in the JSON; the JSON counts these as 3 passes and 9 failures.

## Defects and reproduction notes

### DEF-1 — Collapsed current workspace folder is incorrectly active-blue

- Oracle reference: `packages/client/ui-workspace/src/client/rows/Rows.tsx:204` uses `containsCurrentDescendant || (group.expanded && group.containsCurrent)`.
- Rust reference: central `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1630-1634` uses `group.contains_current || contains_current_descendant`.
- Reproduction: create/select a session directly in a workspace, collapse the workspace. Oracle: folder is not active-colored merely because the collapsed workspace directly contains it; Rust: it is active-colored.

### DEF-2 — Workspace hover chevron and hover action strip can never appear

- Oracle references: `Rows.module.css:156-162` swaps folder for chevron on hover; `Rows.module.css:266-270` reveals project actions.
- Rust references: `rust-u165c-view.rs:1649-1668` builds the chevron with `.hidden()` and hover only sets `visibility = Visible`; `rust-u165c-view.rs:1693-1699` does the same for workspace actions.
- GPUI references: `.hidden()` is `display:none`; hover refinement only changes visibility and does not restore display.
- Reproduction: hover a workspace row. Oracle shows chevron and hover action controls; Rust keeps both display-none.

### DEF-3 — Expanded workspace chevron has wrong size, angle, and motion

- Oracle references: triangle-right-fill artwork default size 14; `Rows.module.css:164-171` rotates exactly 90 degrees with a 150ms transition.
- Rust reference: `rust-u165c-view.rs:1663-1668` renders size 16 and calls `radians(90.0)` with no transition.
- GPUI reference: `radians()` is raw radians; 90 radians modulo 360 degrees is approximately 116.62 degrees.
- Reproduction: expand/collapse a workspace and compare chevron orientation/animation.

### DEF-4 — Session rows are over-indented by one 12px level and first group has extra top spacing

- Oracle references: `WorkspaceBrowser.tsx:520` puts `depth * 12px` on the whole section; `Rows.module.css:11` inherits it; `WorkspaceBrowser.module.css:467-468` gives 4px only between sibling group sections.
- Rust references: `rust-u165c-view.rs:1413-1418` applies `mt=4` even when `depth == 0`; `rust-u165c-view.rs:1471-1474` passes `depth+1`; `rust-u165c-view.rs:1103-1105` applies that to row padding.
- Reproduction: inspect x-position of workspace header versus child session row and top spacing of first workspace group.

### DEF-5 — Session row shape/padding/text spacing do not match oracle geometry

- Oracle references: `Rows.module.css:1-16` shared row radius-md, `padding: 0 8px`, paint-inset border and background clipping; `Rows.module.css:123-130` session gap 0 and title margins.
- Rust references: `rust-u165c-view.rs:1097-1107` radius-sm, right padding 9, gap 6; `rust-u165c-view.rs:1135-1139` title right margin 6; no paint-inset border/background-clip equivalent.
- Reproduction: compare session row radius, end padding, title truncation gap, and selected/hover painted inset against oracle.

### DEF-6 — Session resting trailing row omits time/pending state and duplicates pin affordance

- Oracle references: `Rows.tsx:650-662` renders primary trailing label or relative time, trailing seats, and one pinned indicator; `Rows.module.css:287-297` lays it out.
- Rust references: `rust-u165c-view.rs:1135-1214` never reads `updated_at`, has no pending/time label, appends pin/archive controls, then adds another pin-fill indicator for pinned rows.
- Reproduction: inspect a pinned, recently updated session at rest; oracle shows relative time plus one pinned indicator; Rust lacks time and shows duplicate pin affordances.

### DEF-7 — Oracle session hover action strip is absent

- Oracle references: `Rows.tsx:664-678` context-menu button then slot actions; `Rows.module.css:303-324` resting/action hover swap; `Rows.module.css:438-458` 24x24 buttons, -4px margins, 14px glyphs; pin/archive actions are access-gated.
- Rust references: `rust-u165c-view.rs:1140-1201` hardcodes archive then pin as always-visible 20x20 buttons, no negative margins, no context-menu ellipsis, no slot composition, no access check.
- Reproduction: hover a session row. Oracle hides resting content and shows context-menu plus slot quick actions; Rust exposes mismatched hardcoded pin/archive controls even outside the correct hover composition.

### DEF-8 — Search result session rows do not use oracle two-line geometry

- Oracle references: `Rows.module.css:32-48` column flex, min-height 48, radius-lg, padding 4px 9px after paint inset; `Rows.module.css:60-109` separate title and metadata roles.
- Rust references: `rust-u165c-view.rs:2401-2465` single row flex, radius-sm, x padding 12, y padding 6, workspace text on the title line, snippet as a text child.
- Reproduction: perform workspace search and compare a session result row.

### DEF-9 — Drag insertion marker misses the chevron half

- Oracle references: `Rows.module.css:354-394`; oracle mechanical test `browser-styles.client.spec.ts:100-119` expects a 12px strip with two diagonal chevron strokes joined to a 2px rule.
- Rust reference: `rust-u165c-view.rs:1344-1358` comments that GPUI has no multi-gradient paint and draws only the 2px rule.
- Reproduction: drag-reorder workspace tree rows; insertion marker lacks leading chevrons.

## Runtime status

Runtime freshness was established and the exact fresh binary hash was verified. GUI driving could not begin while preparing this report because `/tmp/dsh40-ui-lock` was continuously held or transitioning between other fleet lanes: first `slash-enter-execution` (`2026-11-29T03:48:27Z`), then `settings-permission-popovers` (`2026-11-29T03:52:45Z`). Exact observations are in `runtime-blocked-lock.log`. Per instructions, this lane did not steal or delete another active lane's lock. Runtime script `runtime-validate.sh` is present and uses isolated `/tmp/dsh40-workspace-rows-icons` state, deletes that state in cleanup, captures process/launch/hover/screenshot timestamps, and removes the lock only if this lane acquires it.

Runtime screenshot validation is therefore not used as evidence for any pass. The failure verdict is already mechanically established from exact central source and oracle references; moreover the display-none hover defect and raw-radians rotation defect are source-level certainties under GPUI semantics, independent of screenshot timing.

## Stale contextual oracle references

`oracle-reference-stale-S-O-01-workspace-row-hover.png` and `oracle-reference-stale-S-O-02-workspace-actions.png` are pre-existing oracle visual references copied only for context. They are stale relative to this exact central validation and are not counted as fresh runtime evidence.

## Artifact hygiene

This artifact contains source extracts, logs, JSON, scripts, textual evidence, and small screenshots only. No binaries, node_modules, target directories, dependency caches, or whole isolated-home payloads were copied here.
