# fleet56 hero/session-list visual validation — central 71192ad
Lane: `hero-session-list-visual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (`gpui-rust-rewrite` direct central snapshot)  
Oracle TypeScript/React checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean at validation time)  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/hero-session-list-visual`

## Verdict

**Fail — 10 residual visual/behavioral defects, zero fixed relevant defects, zero newly introduced relevant regressions found.**

This is not a blind copy of fleet55. Every source pattern was re-probed with `git show 71192adb8480ad4c6102f808a241edc620829e61:...`, the exact candidate binaries were hash-verified and launched, and fresh GUI captures were inspected. The lane-central workspace implementation blob `rust/crates/client/ui-workspace/src/units/u165c/view.rs` is byte-identical from fleet53 through this candidate (`cd08d0ce1d0138d73a76ee8ac199e155eeeb4aad`), and the hero integration block hash is exactly unchanged from fleet55 even though surrounding `main.rs` edits shifted it from lines 19698/19705 to 19721/19728 (`logs/hero-block-evolution.json`, `logs/relevant-source-blob-evolution.json`). The post-fleet55 live Models/profile/settings/transcript/Web changes therefore did not repair this lane.

## Runtime freshness, serialization, and cleanup

Binary evidence is in `logs/binary-verification.log` and `logs/runtime-preflight.json`.

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`
- Manifest candidate: exact match `71192adb8480ad4c6102f808a241edc620829e61`
- Manifest build time: `2026-11-29T13:05:31.842708+00:00`
- `dsh`: SHA-256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, exact manifest match
- `dsh-gpui`: SHA-256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, exact manifest match
- Corrected runtime lock `/tmp/dsh56-runtime-lock`: acquired at `2026-11-29T13:22:21.238580Z` by `lane=hero-session-list-visual pid=71368`; released at `2026-11-29T13:22:43.388633Z` (`logs/runtime-actions.jsonl`)
- GUI launch: `2026-11-29T13:22:26.319376Z`, pid 82150, binary `/Users/devin/dsh-fleet56-runtime/dsh-gpui`
- First corrected screenshot: `2026-11-29T13:22:37.523311Z`; last corrected screenshot: `2026-11-29T13:22:42.827807Z`
- Interactions completed; process exited 0 after Cmd+Q; `/tmp/dsh56-hero-session-list-visual-runtime` removed (`logs/runtime-results.json`)
- Seeded workspace `1e9a9552-6bab-4903-9708-ccf9daabebc8`, nonblank pinned session `session-d86ff5a8-8997-4f62-a002-403a0b0107a8` titled `Geometry validation row`, plus blank session `hslg-blank-session`.

A first runtime pass at 13:14 used the fleet55 row coordinate after selecting the nonblank row. In this candidate run the blank `New Session` row disappeared after selection, so that first context click missed the shifted session row. That raw result is preserved as `logs/runtime-results-first-coordinate-miss.json` and is **not** used as context-menu proof. The script coordinate alone was corrected from relative y `.455` to `.418`, the app was reseeded and relaunched under the lock, and all numbered candidate captures `01`–`07` now present in `screenshots/` are from the corrected 13:22 run (oracle references and derived zooms are labeled separately).

## Exact commands / probes

The command record is `commands.log`. Important exact probes:

- `python3 static_validate.py` — exact candidate/oracle source excerpts, static checks, exact icon comparison, gpui hidden/radian semantics
- `python3 runtime_validate.py` — manifest hash verification, mkdir runtime lock, seeded host RPCs, GUI launch, pointer/keyboard interactions, screenshots, process/tree cleanup
- `git diff --stat 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- <lane-relevant paths>` — lane surface evolution (`logs/relevant-diffstat.log`)
- `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` throughout `static_validate.py`; no mutable parent-branch candidate source was used
- `ffmpeg ... scale=iw*2:ih*2:flags=neighbor` — local zooms of already captured screenshots only

## Oracle visual references

- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.
- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.
- `logs/oracle-reference-provenance.json` records that these are oracle-only references at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, never candidate proof.

## Fresh runtime observations

- `screenshots/01z-hero-center.png` — candidate shows `workspace-target` on one line and `Standard mode` on a separate following line. The oracle crop shows both seats adjacent in one horizontal row. Direct fresh confirmation of HSLG-001. Notably this fresh candidate crop is byte-identical to fleet55 (`logs/runtime-visual-analysis.json`), but it was recaptured from the 71192adb binary.
- `screenshots/02-sidebar-hover-workspace-row.png` and zoom — candidate workspace-row hover hides the folder but reveals no triangle, More, or create control. Direct fresh confirmation of HSLG-007.
- `screenshots/03-sidebar-hover-pinned-row.png` and zoom — nonblank pinned session-row hover hides timestamp/pin but reveals no More/archive/pin strip. Direct fresh confirmation of HSLG-002.
- `screenshots/06-sidebar-session-context-menu.png` and zoom — session context menu contains `Unpin session`, `Rename`, `Fork session`, `Copy Session ID`, and `Archive session`; this corroborates the passing context-menu data model and pin/unpin entries.
- `screenshots/07-sidebar-workspace-context-menu.png` and especially `zoom-07-sidebar-workspace-context-menu.png` — after Escape and workspace secondary-click, a separate workspace menu card overlaps the still-visible session menu. Direct fresh confirmation of HSLG-009 and HSLG-010.
- `screenshots/05-sidebar-resting-after-selection.png` — resting row shows compact `now` and trailing pin composition; no additional resting-state defect beyond geometry defects proven statically.
- `screenshots/04-sidebar-selected-row.png` includes the candidate hover card because the scripted click occurred during hover-card dwell. It is retained as a raw capture but is not counted as a defect or as row-selection proof.
- The candidate workspace-menu implementation includes conditional `Delete workspace` access at `view.rs:2149-2153`; oracle also has a `workspace/delete` contribution, so this visibility difference from the fleet55 capture is not counted as a defect.

## Static mechanical summary

- Exact scoped SVG artwork comparison: 12/12 exact matches (`logs/icon-comparison.json`).
- Passing mechanical surfaces: workspace chip internals, agent-preset seat internal geometry, timestamp bucketing/copy, resting timestamp/pin composition, activity priority, row height/radius, context-menu data model.
- `gpui-0.2.2` `hidden()` is `Display::None` (`sources/gpui-0.2.2-hidden-semantics.txt`), so the candidate hover refinement that only sets `visibility = Visible` cannot reveal session/workspace action strips or the workspace chevron.
- `gpui-0.2.2` `radians(value)` stores a raw radian value (`sources/gpui-0.2.2-radians-semantics.txt`), so `radians(90)` is not a 90-degree rotation.
- `logs/static-mechanical-checks.json`, `logs/defect-pattern-evolution.json`, and `logs/relevant-source-blob-evolution.json` contain exact booleans, line references, blob hashes, and fleet45/fleet53/fleet54/fleet55/candidate evolution.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading | **pass** | logs/icon-comparison.json: 12/12 exact SVG string matches at candidate blob hashes |
| Workspace chip internals | **pass** | candidate rust/crates/client/ui-conversation/src/units/u117c/hero.rs:22-80; oracle packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-60 |
| Agent preset seat internal resting geometry | **pass** | candidate rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43 and views.rs:474-503; oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:13-35 |
| Hero row/preset composition | **fail** (HSLG-001) | candidate rust/apps/dsh-gpui/src/main.rs:19711-19728; oracle ConversationContent.tsx:123-147; screenshots/01z-hero-center.png vs oracle-hero-workspace-row-crop.png |
| Compact timestamp bucketing/copy | **pass** | candidate view.rs:273-294 plus generated u163a locales; oracle relative-time.ts:25-36 and ui-workspace locales.ts en; logs/static-mechanical-checks.json en_time_copy_matches_oracle=true |
| Resting timestamp/pin composition | **pass** | candidate view.rs:1347-1380; oracle Rows.tsx:650-662 and Rows.module.css:287-297; screenshots/05-sidebar-resting-after-selection.png |
| Session hover actions/context trigger | **fail** (HSLG-002) | candidate view.rs:1386-1435 and 1591-1596; oracle Rows.tsx:664-678 and Rows.module.css:308-318,438-458; screenshots/03-sidebar-hover-pinned-row.png |
| Activity priority | **pass** | candidate view.rs:313-381; oracle Rows.tsx:294-351 |
| Running marker | **fail** (HSLG-003) | candidate view.rs:3005-3040; oracle StateDot.tsx:36-77 and StateDot.module.css:34-83 |
| Workspace triangle replacement behavior | **fail** (HSLG-007) | candidate view.rs:1980-2014 and 2038-2083; gpui hidden semantics sources/gpui-0.2.2-hidden-semantics.txt; oracle Rows.module.css:156-162,253-270; screenshots/02-sidebar-hover-workspace-row.png vs oracle-reference-workspace-row.png |
| Triangle size/color/rotation/transition | **fail** (HSLG-004) | candidate view.rs:2001-2014; oracle Rows.module.css:132-171; sources/gpui-0.2.2-radians-semantics.txt |
| Session/workspace row height/radius | **pass** | candidate view.rs:1303-1307,1914-1918; oracle Rows.module.css:1-16,111-124 |
| Paint inset/content x geometry | **fail** (HSLG-005) | candidate view.rs:1309-1312,1919-1922,3124-3126; metrics.rs:51-69; oracle Rows.module.css:1-16 and SidebarRoot.module.css:9-13 |
| First flat row spacing | **fail** (HSLG-006) | candidate view.rs:1306 and 2755-2763; oracle WorkspaceBrowser.module.css:396-400 |
| Context-menu data model and pin/unpin entries | **pass** | candidate view.rs:1591-1607,1960-1964,2473-2650; oracle Rows.tsx:228-244,668-678; screenshots/06-sidebar-session-context-menu.png |
| Collapsed workspace active color | **fail** (HSLG-008) | candidate view.rs:1975-1979; oracle Rows.tsx:194-205 |
| Context-menu replacement lifecycle | **fail** (HSLG-009) | candidate view.rs:1591-1596,1960-1964,3317-3339; oracle ui-context-menu README.md:48 and index.ts:147-168; screenshots/07-sidebar-workspace-context-menu.png |
| Context-menu Escape dismissal | **fail** (HSLG-010) | candidate view.rs:1086-1094,2473-2650,3317-3339 plus shell main.rs:9564-9573,10665-10688; oracle ui-primitives Menu.tsx:104-112,405-418,507-517; screenshots/07-sidebar-workspace-context-menu.png |

## Defects and classification

### HSLG-001 — Agent preset seat remains outside the horizontal hero workspace row

- Severity/status/classification: **critical / residual / residual**
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19711-19728`, `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:160-194`, `rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127`
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147`, `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700`, `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-35`
- Reproduction/evidence: Open a blank hero with a ready preset. Oracle keeps WorkspaceChip, workspace slot, and conversation.hero.agentPreset inside one .heroWorkspaceRow. Candidate closes the row after workspace_chip/picker at main.rs:19727 and appends agent_preset_seat as the next vertical child at main.rs:19728. Fresh screenshots/01z-hero-center.png shows workspace-target on one line and Standard mode centered on the next line; oracle crop screenshots/oracle-hero-workspace-row-crop.png shows them adjacent. The exact hero integration block hash is unchanged from fleet55 in logs/hero-block-evolution.json.

### HSLG-002 — Session hover action strip cannot reveal; context trigger is oversized

- Severity/status/classification: **critical / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1435`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:308-318`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`
- Reproduction/evidence: Hover a nonblank session row. Oracle display-switches .rowActions to inline-flex and hides resting time/pin. Candidate applies .hidden() (gpui Display::None) at view.rs:1394 and group hover only sets visibility=Visible at view.rs:1395, so the strip can never display; its ellipsis glyph is 16px at view.rs:1435 rather than the oracle effective 14px. Fresh screenshots/03-sidebar-hover-pinned-row.png shows resting trailing content removed but no More/archive/pin strip.

### HSLG-003 — Running marker is the wrong spinner

- Severity/status/classification: **major / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3005-3040`
- Oracle refs: `packages/client/ui-primitives/src/StateDot.tsx:36-77`, `packages/client/ui-primitives/src/StateDot.module.css:34-83`
- Reproduction/evidence: Put a session in running state and compare the leading marker. Oracle uses a 14px StateDot track plus animated arc with synchronized 1.5s spin/dash; candidate rotates the whole 10px loading-outline glyph. Static exact-source proof; the seeded visual row was idle, so no fresh running-row screenshot is claimed.

### HSLG-004 — Workspace triangle metrics/color/rotation/transition do not match

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2014`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:132-171`
- Reproduction/evidence: Hover/expand a workspace row in grouped mode. Oracle uses 14px triangle-right-fill in the tertiary slot color, rotates 90deg, and transitions for 150ms. Candidate uses 16px/caption, no transition, and radians(90) even though gpui radians() stores a raw radian value (sources/gpui-0.2.2-radians-semantics.txt), making the open rotation about 116.6 degrees modulo a turn.

### HSLG-005 — Transparent paint-inset row geometry is absent

- Severity/status/classification: **major / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1919-1922`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3124-3126`, `rust/crates/client/ui-core/src/layout/metrics.rs:51-69`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`, `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13`
- Reproduction/evidence: Select a session/workspace row and compare fill horizontal inset/content x-position. Oracle uses a 3px transparent inline border plus background-clip: padding-box. Candidate subtracts the 2px focus-ring width instead, so paint reaches too far outward and content shifts left.

### HSLG-006 — First flat-list row has an extra 2px top margin

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1307`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2755-2763`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400`
- Reproduction/evidence: Switch to flat ordering with at least one session. Oracle spacing is sibling-only .flatList > * + *; candidate unconditionally applies .mt(px(ROW_GAP)) to every row and the flat loop has no first-row exception.

### HSLG-007 — Workspace chevron and quick actions cannot reveal

- Severity/status/classification: **critical / residual / new_changed_regression_after_fleet45_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1980-2014`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2038-2083`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-270`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`
- Reproduction/evidence: Hover a workspace/project row. Oracle replaces folder with a triangle and shows More/create controls. Candidate hides the folder, but replacement chevron and actions are .hidden() display-none nodes whose hover refinement only changes visibility, so nothing appears. Workspace More is also 16px rather than effective 14px. Fresh screenshots/02-sidebar-hover-workspace-row.png confirms the blank leading slot/no actions versus screenshots/oracle-reference-workspace-row.png.

### HSLG-008 — Collapsed workspace active color ignores the expanded gate

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975-1979`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:194-205`
- Reproduction/evidence: Collapse a workspace containing the current session. Oracle active color is containsCurrentDescendant || (group.expanded && group.containsCurrent); candidate uses group.contains_current || contains_current_descendant with no expanded conjunct.

### HSLG-009 — Session and workspace context menus can coexist instead of replacement

- Severity/status/classification: **major / residual / residual_newly_identified_in_fleet54_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1960-1964`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3317-3339`
- Oracle refs: `packages/client/ui-context-menu/README.md:48`, `packages/client/ui-context-menu/src/client/index.ts:147-168`
- Reproduction/evidence: Right-click a nonblank session row, then right-click the workspace row. Oracle has one shared popup occurrence and a farther gesture replaces it. Candidate stores session_menu/workspace_menu independently; row secondary-click stops propagation before root dismissal, so both remain visible. Fresh screenshots/07-sidebar-workspace-context-menu.png shows the workspace menu overlapping the still-visible session menu when captured with the corrected row coordinate.

### HSLG-010 — Context menus have no Escape dismissal path

- Severity/status/classification: **major / residual / residual_newly_identified_in_fleet54_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1086-1094`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2473-2650`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3317-3339`, `rust/apps/dsh-gpui/src/main.rs:9564-9573`, `rust/apps/dsh-gpui/src/main.rs:10665-10688`
- Oracle refs: `packages/client/ui-primitives/src/Menu.tsx:104-112`, `packages/client/ui-primitives/src/Menu.tsx:405-418`, `packages/client/ui-primitives/src/Menu.tsx:507-517`
- Reproduction/evidence: Open a session context menu and press Escape. Oracle Menu closes on Escape and returns focus; candidate workspace-menu state has no Escape handling (the only u165c Escape binding is the search pill at view.rs:1089). The shell-wide escape_key_down at main.rs:9564-9573 calls close_drawer_surface, whose terminal/settings/More/drawer branches at main.rs:10665-10688 never clear session_menu or workspace_menu. The fresh corrected capture presses Escape before workspace secondary click; screenshots/07-sidebar-workspace-context-menu.png still shows the prior session menu.

## Fixed or newly introduced relevant changes

- Fixed relevant fleet45/fleet53/fleet54/fleet55 defects in this lane: **none**.
- New relevant regressions at 71192adb: **none found**.
- Changed but not counted: the candidate has conditional `Delete workspace` menu support, which oracle also supports; and the blank row disappeared after selection, which affected only the first script coordinate and is not asserted as a product defect without an oracle membership mismatch.

## Artifact map

- `result.json` — machine-readable lane result.
- `logs/defects.json` — defect inventory with reproductions and exact refs.
- `logs/pass-fail-matrix.json` — 18-surface matrix.
- `logs/static-mechanical-checks.json`, `logs/icon-comparison.json`, `logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`, `logs/relevant-source-blob-evolution.json` — exact static evidence.
- `logs/runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/runtime-visual-analysis.json`, `logs/binary-verification.log` — fresh runtime evidence.
- `screenshots/` — corrected candidate captures, zooms, and oracle-only references.
- `sources/` — small exact source excerpts with line numbers.

Generated at `2026-11-29T13:26:22.364748Z`.
