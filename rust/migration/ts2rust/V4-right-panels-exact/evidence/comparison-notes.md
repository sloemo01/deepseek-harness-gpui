# V4 right-panels exact comparison evidence

## Scope and reproduction

Oracle implementation was inspected read-only in `/Users/devin/repos/deepseek-harness/packages`. The active Rust GPUI path was inspected in `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-sidebar-right/src/units/u161a/view.rs`.

Initial mismatches reproduced statically:

- GPUI terminal painted an extra custom panel header above the tab strip; oracle dockkit owns one 38px strip row (28px tab band plus 10px top inset), with no separate terminal title header.
- GPUI terminal strip was 34px with a bottom border, full-height chips, code icon 12px, and layer-background active/inactive fills. Oracle uses 28px chips, 80–170px width, 10px horizontal padding, 16px `api-outline`, transparent inactive chips, and `--dsw-alias-markdown-tag` for the active chip.
- GPUI terminal screen was inset by 4px, rounded, and layer-1 filled. Oracle `.screen` is an edge-to-edge flexible rectangle with 8px internal padding, hidden overflow, primary ink, and `--dsw-alias-bg-base`.
- GPUI terminal status had no L2 backing and used 12px secondary text; oracle `.status` is 5px 12px on `--dsw-alias-bg-l2`. GPUI errors were red; oracle `.error` is primary ink on L2 with wrapping.
- GPUI terminal empty state used 12px gap/18px padding and reported `shellEmpty` even while shells were still loading. Oracle uses 16px gap/24px padding, lazy shell loading copy, raw failure copy, and Retry.
- GPUI generic right sidebar looked up a nonexistent locale key `empty`, visibly falling back to the raw key. Oracle copy is `dock.emptyPane` (`Empty pane`). Unimplemented/empty tab bodies were blank; oracle `.unavailable` uses localized `tab.unavailable` in 12px padding with tertiary ink.
- GPUI sent `settings/describe` and `settings/mutate` as legacy positional arrays. The oracle generated Typert controller signature is `(ns, ops, expectedRevision)` and the browser Rust web client already serializes the exact named object `{ "ns", "ops", "expectedRevision?" }`.
- GPUI mapped a `settings/describe` feature-endpoint failure to a global red Disconnected indicator. Connection state must remain owned by the connection/backend state machine; a missing feature endpoint is panel-local failure/unavailable state.

## Implemented corrections in this lane

- `settings/describe` now sends the exact empty named object `{}` rather than `[]`.
- `settings/mutate` now uses `settings_mutate_args`, the exact object wire shape with optional `expectedRevision` omitted for unfenced writes.
- First-run Preview Notice acknowledgement reads a shell-maintained atomic mirror of the latest accepted `ui-settings-general` revision and fences its `welcomeNoticeVersion` mutation with that revision, avoiding both stale mount-time captures and an extra unbounded describe read.
- Permission preset mutation assertions now prove namespace/path/value/revision object encoding; an additional unit test proves omission of unfenced `expectedRevision`.
- `settings/describe` failure now remains a settings-surface error and clears only the optional indicator instead of falsely projecting global Disconnected.
- Terminal strip/chips/icons/body/status/error/empty geometry and colors were moved to the oracle dockkit/terminal measurements listed in `geometry-state-parity.json`.
- Terminal shell state now distinguishes loading, endpoint failure + retry, empty, and ready shell choices.
- Generic right-sidebar strips/chips now use the same oracle 38/28/80–170/10px geometry and markdown-tag active fill; empty and unavailable copy are localized correctly.

## Remaining exact-parity gaps, explicitly not hidden

The active GPUI shell still composes generic right-sidebar, terminal, and files as separate tracks. The oracle composes terminal and browser/tool surfaces as content kinds inside one ui-sidebar-right dockkit surface. Browser/tool tab types, More portal popover, dockkit drag/drop, drop scrims, tab overflow scrolling, resizing geometry, floating panel geometry, split-tree behavior, fullscreen slide/layer behavior, and Plugins/Automation center surfaces remain incomplete. `u161c/shell.rs` contains a partial unused dockkit-like implementation, but it is not wired into `main.rs` and still lacks drag/drop/scrims/portal menus and concrete browser/tool bodies.

No live original-vs-Rust screenshot pair is included because this isolated lane did not have a composed backend capable of serving the product endpoints; earlier lane logs in `VP-003-gpui-first-run-pixel/evidence` document missing backend composition/services. Static visual parity evidence is host-independent and mechanically derived from oracle CSS/TSX plus Rust source line references. Backend absence is not used to justify the remaining layout gaps above.
