# fleet54 hero/session-list visual validation

Lane: `hero-session-list-visual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 10 visual defects are present at the exact candidate**.

## Method and freshness

- Candidate source was read only with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as evidence and no product file was edited.
- Oracle source was read at the recorded oracle HEAD. Exact excerpts are under `sources/`; mechanical booleans are in `logs/static-checks.json` and `logs/static-mechanical-checks.json`; pass/fail rows are in `logs/pass-fail-matrix.json`; defects are machine-readable in `logs/defects.json`.
- The exact relevant source blobs for `ui-workspace`, `ui-conversation`, `ui-agent-preset`, `ui-core`, and `Cargo.lock` are unchanged from fleet53 (`logs/relevant-source-blob-evolution.json`). That is not used as a substitute for inspection: the same files were re-extracted at 4e9cc501 and mechanically compared; the hero integration block was also directly compared and is byte-identical (`logs/hero-block-evolution.json`). The only relevant-path diff is `rust/apps/dsh-gpui/src/main.rs` (`logs/relevant-diffstat.log`), and its hero integration composition still places the preset outside the row.
- Manifest candidate and both binary SHA-256 values matched the fleet54 runtime copies (`logs/binary-verification.log` and `logs/runtime-preflight.json`). Binary build time: `2026-11-29T11:33:17.537254+00:00`; verification time `2026-11-29T11:36:37Z`. The exact legacy payload generation key for `/Users/devin/dsh-central-baea` was computed with the candidate materializer hash-only probe as `0fbfbaab0731e7a9442e6a3a`; the existing cache root and marker exist (`logs/payload-cache-verification.json`). No dependency installation or cargo build was run.
- Serialized runtime lock `/tmp/dsh54-runtime-lock` was acquired by this lane at `2026-11-29T11:53:11.207228Z`, never stolen, held through seeding/launch/interaction, and released at `2026-11-29T11:53:39.752875Z`. Launch: `2026-11-29T11:53:16.522394Z`; screenshots: `2026-11-29T11:53:28.225999Z` through `2026-11-29T11:53:39.196729Z`. The process exited with code 0 after Cmd+Q, the process tree was cleaned, and `/tmp/dsh54-hero-session-list-visual-runtime` was removed (`logs/runtime-results.json`, `logs/runtime-visual-analysis.json`).

## Runtime capture

The exact `dsh-gpui` binary launched successfully. Seed RPCs created a workspace, a nonblank session named `Geometry validation row`, prompted it, created a blank session, and pinned the nonblank session. Both session/create responses include `agentPreset: "standard"`, so the visible `Standard mode` seat is a real ready preset rather than a provisioning absence. Captures:

- `screenshots/01z-hero-center.png` — The ready Standard mode preset is visible on a separate vertical position below/right of the workspace chip rather than adjacent inside the hero workspace row. This directly confirms HSLG-001; compare screenshots/oracle-hero-workspace-row-crop.png.
- `screenshots/02-sidebar-hover-workspace-row.png` — Workspace-row hover hides the folder but reveals neither triangle nor workspace More/create controls. This directly confirms HSLG-007; compare screenshots/oracle-reference-workspace-row.png.
- `screenshots/03-sidebar-hover-pinned-row.png` — Nonblank pinned session-row hover hides timestamp/pin but reveals no More/archive/pin strip. This directly confirms HSLG-002.
- `screenshots/06-sidebar-session-context-menu.png` — Secondary-click opens a session context menu containing Unpin session, Rename, Fork session, Copy Session ID, and Archive session, corroborating the passing context-menu data model and pin/unpin entries.
- `screenshots/07-sidebar-workspace-context-menu.png` — After Escape and a secondary click on the workspace row, the workspace menu appears while the prior session menu remains visible. This directly confirms HSLG-009 menu replacement failure and corroborates HSLG-010 Escape dismissal failure.
- `screenshots/01z-sidebar-resting.png` — Resting grouped list shows compact now timestamp and pinned-row trailing composition; no additional resting-state defect beyond the geometry defects already proven statically.
- `01-full-initial-hero.png` and `03-full-hover-pinned-row.png` — full-window context; unrelated host windows/menu-bar chrome may be visible outside the candidate window, so cropped window regions are the primary evidence.
- `04-sidebar-selected-row.png` and `05-sidebar-resting-after-selection.png` — selected/resting row states after activation.

## Oracle visual references

- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): full oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.
- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.
- Provenance and reuse constraints are explicit in `logs/oracle-reference-provenance.json`: these are oracle-only references at the same oracle commit, never candidate proof.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading | **pass** | logs/icon-comparison.json: 12/12 exact SVG string matches |
| Workspace chip internals | **pass** | candidate rust/crates/client/ui-conversation/src/units/u117c/hero.rs:36-79; oracle packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-66 |
| Agent preset seat internal resting geometry | **pass** | candidate rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43 and views.rs:474-503; oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:13-35 |
| Hero row/preset composition | **fail** (HSLG-001) | candidate rust/apps/dsh-gpui/src/main.rs:19733-19750; oracle packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147 |
| Compact timestamp bucketing/copy | **pass** | candidate view.rs:273-294 and generated locale copy; oracle relative-time.ts:25-36 and locales.ts en; logs/static-checks.json en_time_copy_matches_oracle |
| Resting timestamp/pin composition | **pass** | candidate view.rs:1347-1380; oracle Rows.tsx:650-662 and Rows.tsx:367-373 |
| Session hover actions/context trigger | **fail** (HSLG-002) | candidate view.rs:1393-1435; oracle Rows.tsx:668-678 and Rows.module.css:308-318,438-458; runtime hover captures if present |
| Activity priority | **pass** | candidate view.rs:313-381; oracle Rows.tsx:294-351 |
| Running marker | **fail** (HSLG-003) | candidate view.rs:3005-3040; oracle StateDot.tsx:36-77 and StateDot.module.css:34-83 |
| Workspace triangle replacement behavior | **fail** (HSLG-007) | candidate view.rs:1990-2014 and 2038-2044; gpui hidden semantics; oracle Rows.module.css:156-162,253-270 |
| Triangle size/color/rotation/transition | **fail** (HSLG-004) | candidate view.rs:2008-2014; oracle Rows.module.css:132-171 |
| Session row height/radius | **pass** | candidate view.rs:241-245,1303-1307; oracle Rows.module.css row geometry |
| Paint inset/content x geometry | **fail** (HSLG-005) | candidate view.rs:1309-1312,1919-1922,3124-3126; oracle Rows.module.css:1-16 and SidebarRoot.module.css:9-13 |
| First flat row spacing | **fail** (HSLG-006) | candidate view.rs:1306 and 2755-2763; oracle WorkspaceBrowser.module.css:396-400 |
| Context-menu data model and pin/unpin entries | **pass** | candidate view.rs:1593-1596,1961-1964,2473-2650; oracle Rows.tsx:228-244,668-678; runtime context-menu captures if present |
| Collapsed workspace active color | **fail** (HSLG-008) | candidate view.rs:1975-1979; oracle Rows.tsx:194-205 |
| Context-menu replacement lifecycle | **fail** (HSLG-009) | candidate view.rs:1591-1596,1960-1964,3312-3345; oracle ui-context-menu README.md:48 and index.ts:147-168; screenshots/07-sidebar-workspace-context-menu.png |
| Context-menu Escape dismissal | **fail** (HSLG-010) | candidate view.rs:1086-1094,2473-2650,3312-3345; oracle ui-primitives Menu.tsx:104-112,405-418,507-517; screenshots/07-sidebar-workspace-context-menu.png |

## Defects

### HSLG-001 — residual — critical — Agent preset seat remains outside the horizontal hero workspace row

Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147`, `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700`, `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-35`.  
Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19733-19750`, `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:160-194`, `rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127`.

Reproduction: Open a blank hero with a ready preset. Oracle keeps the workspace chip and Standard mode adjacent in one .heroWorkspaceRow; candidate closes the row after workspace_chip/picker at main.rs:19749 and appends agent_preset_seat as the next vertical child at main.rs:19750. The exact hero integration block is byte-identical to fleet53 (logs/hero-block-evolution.json).

### HSLG-002 — residual — critical — Session hover action strip cannot reveal; context trigger is oversized

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:308-318`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1393-1435`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`.

Reproduction: Hover a nonblank session row. Oracle display-switches rowActions to inline-flex and hides resting time/pin. Candidate applies .hidden() (gpui Display::None) then only visibility=Visible on group hover, so the strip can never display; its ellipsis glyph is 16px rather than the oracle effective 14px.

### HSLG-003 — residual — major — Running marker is the wrong spinner

Oracle refs: `packages/client/ui-primitives/src/StateDot.tsx:36-77`, `packages/client/ui-primitives/src/StateDot.module.css:34-83`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3005-3040`.

Reproduction: Put a session in running state and compare the leading marker. Oracle uses a 14px StateDot track plus animated arc; candidate rotates the whole 10px loading-outline glyph.

### HSLG-004 — residual — minor — Workspace triangle metrics/color/rotation/transition do not match

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:132-171`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2008-2014`.

Reproduction: Hover/expand a workspace row in grouped mode. Oracle uses 14px triangle-right-fill in the tertiary slot color, rotates 90deg, and transitions for 150ms. Candidate uses 16px/caption, no transition, and radians(90) even though gpui radians() stores a raw radian value, making the open rotation about 116.6 degrees modulo a turn.

### HSLG-005 — residual — major — Transparent paint-inset row geometry is absent

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`, `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1919-1922`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3124-3126`, `rust/crates/client/ui-core/src/layout/metrics.rs:51-69`.

Reproduction: Select a session/workspace row and compare the fill horizontal inset and content x-position. Oracle uses a 3px transparent inline border plus background-clip: padding-box. Candidate instead subtracts the 2px focus-ring width, so paint reaches too far outward and content shifts left.

### HSLG-006 — residual — minor — First flat-list row has an extra 2px top margin

Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1307`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2755-2763`.

Reproduction: Switch to flat ordering with at least one session. Oracle spacing is sibling-only .flatList > * + *; candidate unconditionally applies .mt(px(ROW_GAP)) to every row and the flat loop has no first-row exception.

### HSLG-007 — new_changed_regression_after_fleet45_still_residual — critical — Workspace chevron and quick actions cannot reveal

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-270`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1990-2014`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2038-2083`.

Reproduction: Hover a workspace/project row. Oracle replaces the folder with a triangle and shows More/create controls. Candidate hides the folder, but both replacement chevron and actions are .hidden() display-none nodes whose hover refinement only changes visibility, so nothing appears. Workspace More is also 16px rather than effective 14px.

### HSLG-008 — residual — minor — Collapsed workspace active color ignores the expanded gate

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:194-205`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975-1979`.

Reproduction: Collapse a workspace containing the current session. Oracle active color is containsCurrentDescendant || (group.expanded && group.containsCurrent); candidate uses group.contains_current || contains_current_descendant with no expanded conjunct.

### HSLG-009 — residual_newly_identified — major — Session and workspace context menus can coexist instead of replacement

Oracle refs: `packages/client/ui-context-menu/README.md:48`, `packages/client/ui-context-menu/src/client/index.ts:147-168`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1960-1964`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3312-3345`.

Reproduction: Right-click a nonblank session row, then right-click the workspace row. Oracle has one shared popup occurrence and a farther gesture replaces it. Candidate stores session_menu and workspace_menu independently; the row secondary-click handler stops propagation before the root dismissal path, so both popups remain visible. Fresh capture screenshots/07-sidebar-workspace-context-menu.png shows the session menu still overlapping the workspace menu.

### HSLG-010 — residual_newly_identified — major — Context menus have no Escape dismissal path

Oracle refs: `packages/client/ui-primitives/src/Menu.tsx:104-112`, `packages/client/ui-primitives/src/Menu.tsx:405-418`, `packages/client/ui-primitives/src/Menu.tsx:507-517`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1086-1094`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2473-2650`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3312-3345`.

Reproduction: Open a session context menu and press Escape. Oracle Menu closes on Escape and returns focus; candidate menu rendering/root lifecycle has no Escape handling (the only Escape binding is the search pill collapsing its own input), so the menu remains open. In the fresh capture sequence the session menu is still present after the Escape action in screenshots/07-sidebar-workspace-context-menu.png.

## Classification versus fleet45/fleet53

- Residual from fleet45 and still residual at 4e9cc501: HSLG-001, HSLG-002, HSLG-003, HSLG-004, HSLG-005, HSLG-006, HSLG-008.
- New/changed after fleet45 and still residual at 4e9cc501: HSLG-007. The workspace chevron/action reveal regression introduced after fleet45 remains the same display-none/visibility-only pattern.
- Residual patterns newly identified by the fleet54 context-trigger capture: HSLG-009 and HSLG-010. Exact source probing shows the same independent-menu/no-Escape patterns already existed at fleet45 and fleet53, so they are not new candidate regressions; they are newly reported residual defects (`logs/defect-pattern-evolution.json`).
- Fixed fleet45/fleet53 defects in this lane: none. Newly introduced relevant hero/session-list visual regressions at 4e9cc501: none beyond continuing defects.

## Constraint record

No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, extra worktrees, or large runtime-state copies. The runtime lock was released before this evidence was written; no lane runtime process or `/tmp/dsh54-hero-session-list-visual-runtime` remains. Artifact contents are screenshots, logs, JSON, small source excerpts, and validation scripts.
