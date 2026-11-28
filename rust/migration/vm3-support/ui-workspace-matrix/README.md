# UI workspace matrix support lane

Lane: `ui-workspace-matrix`

This directory contains validation-support inventory for the TypeScript oracle UI surfaces that a GPUI implementation must later match: workspace/session browser, workspace files navigator, terminal, browser, document preview, deliverables/change review, and the shared right-sidebar shell that hosts most of them.

It is **not implementation code**. It writes no production modules and edits no oracle or GPUI implementation source.

## Artifacts

- `ui-workspace-matrix.json` — canonical machine-readable inventory: 57 screen/control rows plus 8 document-renderer registration rows.
- `ui-workspace-matrix.csv` — spreadsheet-oriented flattening of the 57 matrix rows.
- `build_inventory.py` — deterministic generator for the JSON and CSV.
- `validate_inventory.py` — self-contained consistency/citation validator.

## Verified GPUI implementation status

At the inspected snapshot, every directly relevant GPUI target unit is still a three-line migration placeholder whose line 3 says to replace the placeholder with the implementation owned by that unit:

- `rust/crates/client/ui-sidebar-right/src/units/u161a/mod.rs`
- `rust/crates/client/ui-workspace/src/units/u163a/mod.rs`
- `rust/crates/client/ui-sidebar-files/src/units/u162a/mod.rs`
- `rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/mod.rs`
- `rust/crates/client/ui-deliverables/src/units/u167a/mod.rs`
- `rust/crates/client/ui-sidebar-terminal/src/units/u168c/mod.rs`
- `rust/crates/client/ui-sidebar-browser/src/units/u169b/mod.rs`

Therefore every matrix row is an **oracle baseline**, not an observed parity failure. The inventory is meant to be revisited after implementation units land; `validate_inventory.py` deliberately fails if the cited target placeholder is absent or no longer contains the placeholder sentence, forcing this snapshot statement to be refreshed.

## What the inventory captures

Each matrix row records:

- surface, screen/region, control or control-group name, and control type;
- verified oracle states;
- verified oracle layout facts;
- verified oracle interactions;
- selectors, ARIA hooks, or stable test hooks where present;
- exact oracle citations as repository-relative path plus line range plus nearby symbols/file names;
- the matching GPUI target scope;
- placeholder-only GPUI snapshot status;
- concrete parity checks to run once implementation exists.

Rows are intentionally grouped at control/screen behavior level rather than CSS pixel level. This makes the matrix useful for semantic parity validation without forcing a Rust/GPUI DOM-identical implementation.

## High-risk parity facts surfaced by the oracle

These are verified oracle facts, with representative citations; the JSON carries the full citation set.

1. **Workspace browser search is not merely local filtering.** It debounces remote search by 250 ms, aborts stale searches, merges content matches with local rows, shows skeleton/empty/has-more states, opens a selected result, reveals it, and clears the query (`packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1084-1222`, `795-899`).
2. **Session-row status has a strict priority.** Pending approval/plan/question states outrank running/subagent states, which outrank completion/failure reminders, which outrank idle (`packages/client/ui-workspace/src/client/rows/Rows.tsx:298-364`). Archived rows suppress idle/unread markers and are guarded from opening (`Rows.tsx:486-629`).
3. **Workspace rows support manual drag ordering and copy-drag semantics.** Drop position and workspace destination are distinct outcomes, and dragging is disabled for blank/archived/inaccessible rows (`Rows.tsx:539-619`, `WorkspaceBrowser.tsx:415-438`).
4. **Files navigator layout is mode-based, not just width-based.** Modes are `push`, `overlay`, and `fill`; constants include default width 260 px, push from 560 px, minimum navigator width 180 px, row remainder 120 px, preview minimum 320 px, push margins 16 px, and fill below 400 px (`packages/client/ui-sidebar-files/src/client/store.ts:18-58`, `FileNavigator.tsx:60-78`, `navigator-layout.ts:4-7`).
5. **Files keyboard behavior crosses input/tree boundaries.** ArrowDown/ArrowUp move focus between search input and row buttons; separator keyboard resizing supports Left/Right/Home/End (`FileNavigator.tsx:93-109`, `277-348`).
6. **File search has distinct empty, filtered, truncated, incomplete, loading, and failure states.** Retry is a real behavior, not styling (`FileNavigator.tsx:111-162`, `397-428`).
7. **Terminal input write safety depends on input-gesture timing.** Typed input is accepted only within a 250 ms gesture window and focus-report escape input is rejected (`packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-121`).
8. **Terminal screen lifecycle is xterm-specific in the oracle.** Snapshot/incremental frames are acknowledged only after xterm write callbacks; ResizeObserver fitting and writable/read-only cols/rows differ (`terminal.tsx:122-200`). A GPUI replacement needs an explicit terminal-emulation parity plan rather than a simple styled text area.
9. **Browser URL admission is strict.** Maximum input length is 16 KiB; implicit HTTPS is allowed, HTTP/HTTPS are the only accepted protocols, and credentials or the application origin are rejected (`packages/client/ui-sidebar-browser/src/client/browser/url.ts:1-45`).
10. **Browser presentation differs by platform.** Web uses an iframe with exact sandbox tokens and `referrerPolicy="no-referrer"`; Electron uses a webview with partition/lease/allowpopups (`view/IframePresentation.ts:6-8`, `66-88`; `electron/ElectronWebviewPresentation.ts:47-81`).
11. **Document previews are registry-selected.** Load modes are `text-pages`, `bytes-complete`, and `renderer`; matching prefers external implementations, then longest suffix, then registration order (`packages/client/ui-sidebar-documentpreview/src/client/document/registry.ts:5-68`).
12. **Document preview frames stay structurally stable across unsupported/loading/content states.** Navigator and navigator-toggle seats remain mounted, preserving focus/layout (`PreviewFrame.tsx:1-82`).
13. **Shared zoom behavior is centralized.** Fixed/fit-width modes, 120 ms pinch settle, 420 ms control-hide delay, pointer anchoring, and bottom reveal-zone behavior are shared across image/PDF-style previews (`zoom/ZoomViewport.tsx:8-34`, `55-151`, `171-211`).
14. **Renderer differences are product behavior, not decoration.** PDF exposes worker/password/page retry and selectable text layers; Excel is read-only with sheet tabs/formula warning/unsupported-feature notice; Office converts to retained PDF bytes and reports missing fonts; HTML switches between scripted Blob and static `srcDoc` sandbox modes. See rows `doc.pdf.viewer`, `doc.excel.viewer`, `doc.office.viewer`, and `doc.html.viewer` plus `document_renderers` in JSON.
15. **Deliverables diff behavior has hard rendering and layout constraints.** Diff output is capped at 5000 rendered lines, one-sided comparisons force unified mode, split mode synchronizes scrolling and aligns deletion/addition runs, and wrap changes text wrapping geometry (`packages/client/ui-deliverables/src/client/FileDiff.tsx:13-14`, `60-109`, `169-258`).
16. **Changed-files and presented-files collapse thresholds are both four rows/items.** They are independent collapse systems (`Deliverables.tsx:21-22`, `89-92`; `ChangedFiles.tsx:17-28`, `30-106`).
17. **Right-sidebar shell behavior matters to all hosted tools.** Stable tab slots, unavailable-kind fallback, push/fullscreen modes, collapse/open transforms, dock split/float/flash behavior, and retained tab state are shell-level parity requirements (`packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:207-248`, `276-379`; `service.ts:285-318`).

## Fact versus inference separation

- Rows and the document-renderer table are classified as `verified-oracle-fact` and cite exact oracle files/line ranges.
- `parity_checks_when_gpui_lands` are validation requirements derived from those facts; they are intentionally forward-looking test guidance, not claims that GPUI currently implements or fails them.
- The only checkout-dependent claim is the placeholder-only GPUI snapshot recorded in `verified_gpui_snapshot` and repeated per row. It is true for the inspected snapshot and is protected by the validator becoming stale rather than silently incorrect.

No unverified GPUI behavior is inferred.

## Regeneration and validation

From this directory:

```sh
python3 build_inventory.py
python3 validate_inventory.py
```

The validator checks schema/version, unique ids, required fields, matrix/CSV parity, oracle citation file existence and line bounds, renderer citations, and whether GPUI target scopes still match the placeholder-only snapshot. It performs no compilation and mutates nothing.

Current verification performed in this lane:

```text
python3 -m py_compile build_inventory.py validate_inventory.py
python3 build_inventory.py
python3 validate_inventory.py
# wrote 57 matrix rows and 8 renderer rows
# validation passed: 57 matrix rows, 8 renderer rows
```

## Ownership note

The copied support-assignment/ownership metadata did not list a lane literally named `ui-workspace-matrix`, while this subagent was explicitly assigned that lane by the orchestrator. This output therefore stays entirely inside this owned support directory and does not modify any implementation `src/units` scope, oracle TypeScript source, crate manifest, workspace metadata, migration ownership file, or git state.
