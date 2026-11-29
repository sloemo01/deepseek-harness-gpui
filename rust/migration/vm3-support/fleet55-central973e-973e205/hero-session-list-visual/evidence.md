# fleet55 hero/session-list visual validation — central 973e205

Lane: `hero-session-list-visual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`gpui-rust-rewrite` direct central snapshot)  
Oracle TypeScript/React checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean at validation time)  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/hero-session-list-visual`

## Verdict

**Fail — 10 residual visual/behavioral defects, zero fixed relevant defects, zero newly introduced relevant regressions found.**

This is not a blind copy of fleet54: every source pattern was re-probed with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:...`, and the GUI was launched from the manifest-described fleet55 binaries for fresh captures. The relevant workspace implementation blob `rust/crates/client/ui-workspace/src/units/u165c/view.rs` is byte-identical from fleet53 through this candidate (`cd08d0ce1d0138d73a76ee8ac199e155eeeb4aad`), and the hero integration block is byte-identical to fleet53/fleet54 (`logs/hero-block-evolution.json`). The post-fleet54 host/event/question/browser changes therefore did not repair this lane's defects.

## Runtime freshness, serialization, and process cleanup

Binary evidence is in `logs/binary-verification.log` and `logs/runtime-preflight.json`.

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`
- Manifest candidate: exact match `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Manifest build time: `2026-11-29T12:16:25.255056+00:00`
- `dsh`: SHA-256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, exact manifest match
- `dsh-gpui`: SHA-256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, exact manifest match
- Runtime lock `/tmp/dsh55-runtime-lock`: observed busy, then acquired at `2026-11-29T12:24:42.228274Z`; released at `2026-11-29T12:25:09.698964Z` (`logs/runtime-actions.jsonl`)
- GUI launch: `2026-11-29T12:24:48.288783Z`, pid 19304, binary `/Users/devin/dsh-fleet55-runtime/dsh-gpui`
- First screenshot: `2026-11-29T12:25:00.013089Z`; last screenshot: `2026-11-29T12:25:09.128795Z`
- Interactions completed; process exited 0 after Cmd+Q; `/tmp/dsh55-hero-session-list-visual-runtime` removed (`logs/runtime-results.json`)

The seeded host created workspace `b20d88fd-13c4-4a97-b2ea-841a36b2a59c`, nonblank pinned session `session-da44247f-255d-4523-a9ea-97a2e9bb5619` titled `Geometry validation row`, and blank session `hslg-blank-session` (`logs/runtime-results.json`).

## Exact commands / probes

The high-level command record is `commands.log`. Validation scripts are small artifact files and exact candidate probes used `git show` against the immutable commit, not the mutable parent checkout:

- `python3 extract-static.py` — exact candidate/oracle source excerpts, static checks, gpui hidden semantics
- `python3 compare-icons.py > logs/icon-comparison.json` — exact SVG string comparisons
- `python3 static_mechanical.py` — enriched exact-line mechanical checks, locale copy checks, context lifecycle checks
- `python3 runtime_validate.py` — manifest hash verification, mkdir runtime lock, seeded host RPCs, GUI launch, pointer/keyboard interactions, screenshots, process/tree cleanup
- `git diff --stat 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 973e20525b92dc7cd03d9f693c4dac30531dc9eb -- <relevant paths>` — relevant surface evolution (`logs/relevant-diffstat.log`)
- `ffmpeg ... crop/scale` — local zoomed crops of already captured screenshots (`screenshots/zoom-*.png`), no application state

## Oracle visual references

- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.
- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.
- `logs/oracle-reference-provenance.json` records that these are oracle-only references at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, never candidate proof.

## Fresh runtime observations

- `screenshots/01-full-initial-hero.png` and `screenshots/01z-hero-center.png` — candidate shows `workspace-target` on one line and `Standard mode` on a separate following line. The oracle crop shows both seats adjacent in one horizontal row. Direct fresh confirmation of HSLG-001.
- `screenshots/02-sidebar-hover-workspace-row.png` and zoom — candidate workspace-row hover hides the folder but reveals no triangle, More, or create control. Direct fresh confirmation of HSLG-007.
- `screenshots/03-sidebar-hover-pinned-row.png` and zoom — nonblank pinned session-row hover hides timestamp/pin but reveals no More/archive/pin strip. Direct fresh confirmation of HSLG-002.
- `screenshots/06-sidebar-session-context-menu.png` — session context menu contains `Unpin session`, `Rename`, `Fork session`, `Copy Session ID`, and `Archive session`; this corroborates the passing context-menu data model and pin/unpin entries.
- `screenshots/07-sidebar-workspace-context-menu.png` — after Escape and workspace secondary-click, workspace `Rename`/`Show in Finder` appears while the prior session menu remains visible. Direct fresh confirmation of HSLG-009 and HSLG-010.
- `screenshots/05-sidebar-resting-after-selection.png` — resting row shows compact `now` and trailing pin composition; no additional resting-state defect beyond geometry defects proven statically.
- `screenshots/04-sidebar-selected-row.png` includes the candidate hover-card `Copied` feedback because the scripted click occurred after the hover-card dwell. It is retained as a raw capture but is not counted as a defect in this lane.

`logs/runtime-visual-analysis.json` records hashes and a mechanical comparison with fleet54. Several interaction crops are byte-identical to fleet54 because the relevant source and deterministic empty-state rendering are unchanged; the candidate captures are nevertheless fresh, with distinct capture times/hashes recorded in `logs/runtime-results.json`.

## Static source evolution at exact candidate

`logs/relevant-source-blob-evolution.json`:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs`: fleet53 = fleet54 = candidate blob `cd08d0ce1d0138d73a76ee8ac199e155eeeb4aad`.
- `rust/crates/client/ui-conversation/src/units/u117c/hero.rs`, `styles.rs`, agent-preset seat files, and core metrics are also unchanged fleet54 → candidate.
- `rust/apps/dsh-gpui/src/main.rs` changed for post-fleet54 host/event/question work, but the exact hero integration block did not (`logs/hero-block-evolution.json`: candidate equals fleet53 and fleet54).
- Full post-fleet54 diffstat is recorded in `logs/full-diffstat-fleet54-to-candidate.log`; relevant filtered diffstat is `logs/relevant-diffstat.log`.

`logs/defect-pattern-evolution.json` re-probes each defect pattern at fleet45, fleet53, fleet54, and candidate. All 12 pattern checks that were true at fleet54 remain true at candidate; the two workspace action/chevron patterns remain false at fleet45 and true from fleet53 onward, preserving their post-fleet45 regression classification.

## Icon and locale oracle comparison

- `logs/icon-comparison.json`: 12/12 scoped SVGs exact string matches: folder-close, folder-open, pin-fill, pin-outline, archive-outline, unarchive-outline, ellipsis-outline, triangle-right-fill, agent-preset-outline, chevron-down-outline, new-chat-outline, loading-outline.
- `logs/static-mechanical-checks.json`: English workspace time copy matches oracle exactly for `time.now`, `time.minutes`, `time.hours`, `time.days`, `time.months`, `time.years`, `time.ago`, and `hover.copied`; candidate relative-time thresholds match oracle `relative-time.ts:25-36`.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading | **pass** | `logs/icon-comparison.json`: 12/12 exact SVG string matches |
| Workspace chip internals | **pass** | candidate `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:22-80`; oracle `packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-60` |
| Agent preset seat internal resting geometry | **pass** | candidate `rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43` and `views.rs:474-503`; oracle `AgentPresetSeat.module.css:13-35` |
| Hero row/preset composition | **fail** (HSLG-001) | candidate `rust/apps/dsh-gpui/src/main.rs:19688-19705`; oracle `ConversationContent.tsx:123-147`; `screenshots/01z-hero-center.png` |
| Compact timestamp bucketing/copy | **pass** | candidate `view.rs:273-294` and generated locale copy; oracle `relative-time.ts:25-36` and `locales.ts` en |
| Resting timestamp/pin composition | **pass** | candidate `view.rs:1342-1380`; oracle `Rows.tsx:650-662`, `Rows.module.css:287-297`; `screenshots/05-sidebar-resting-after-selection.png` |
| Session hover actions/context trigger | **fail** (HSLG-002) | candidate `view.rs:1386-1435`, `1591-1596`; oracle `Rows.tsx:664-678`, `Rows.module.css:308-318,438-458`; `screenshots/03-sidebar-hover-pinned-row.png` |
| Activity priority | **pass** | candidate `view.rs:313-381`; oracle `Rows.tsx:294-351` |
| Running marker | **fail** (HSLG-003) | candidate `view.rs:3005-3040`; oracle `StateDot.tsx:36-77`, `StateDot.module.css:34-83` |
| Workspace triangle replacement behavior | **fail** (HSLG-007) | candidate `view.rs:1980-2014`, `2038-2083`; oracle `Rows.module.css:156-162,253-270`; `screenshots/02-sidebar-hover-workspace-row.png` |
| Triangle size/color/rotation/transition | **fail** (HSLG-004) | candidate `view.rs:2001-2014`; oracle `Rows.module.css:132-171`; `sources/gpui-0.2.2-radians-semantics.txt` |
| Session/workspace row height/radius | **pass** | candidate `view.rs:241-245,1303-1307`; oracle `Rows.module.css:1-16,111-124` |
| Paint inset/content x geometry | **fail** (HSLG-005) | candidate `view.rs:1309-1312,1919-1922,3124-3126`, `metrics.rs:51-69`; oracle `Rows.module.css:1-16`, `SidebarRoot.module.css:9-13` |
| First flat row spacing | **fail** (HSLG-006) | candidate `view.rs:1306,2755-2763`; oracle `WorkspaceBrowser.module.css:396-400` |
| Context-menu data model and pin/unpin entries | **pass** | candidate `view.rs:1591-1607,1960-1964,2473-2650`; oracle `Rows.tsx:228-244,668-678`; `screenshots/06-sidebar-session-context-menu.png` |
| Collapsed workspace active color | **fail** (HSLG-008) | candidate `view.rs:1975-1979`; oracle `Rows.tsx:194-205` |
| Context-menu replacement lifecycle | **fail** (HSLG-009) | candidate `view.rs:1591-1596,1960-1964,3317-3339`; oracle `ui-context-menu/README.md:48`, `index.ts:147-168`; `screenshots/07-sidebar-workspace-context-menu.png` |
| Context-menu Escape dismissal | **fail** (HSLG-010) | candidate `view.rs:1086-1094,2473-2650,3317-3339` plus shell `main.rs:9561-9572,10662-10686`; oracle `Menu.tsx:104-112,405-418,507-517`; `screenshots/07-sidebar-workspace-context-menu.png` |

Machine-readable matrix: `logs/pass-fail-matrix.json`. Detailed machine-readable defects: `logs/defects.json`.

## Defects

### HSLG-001 — residual — critical — Agent preset seat remains outside the horizontal hero workspace row

Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147`, `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700`, `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-35`.  
Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19688-19705`, `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:160-194`, `rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127`.

Reproduction: open a blank hero with a ready preset. Oracle keeps the workspace chip and agent preset adjacent in one `.heroWorkspaceRow`; candidate closes the row after `workspace_chip`/picker at `main.rs:19704` and appends `self.agent_preset_seat` as the next vertical child at `main.rs:19705`. Fresh `screenshots/01z-hero-center.png` confirms the split row. `logs/hero-block-evolution.json` shows the exact block is unchanged since fleet53/fleet54.

### HSLG-002 — residual — critical — Session hover action strip cannot reveal; context trigger is oversized

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678`, `Rows.module.css:308-318`, `Rows.module.css:438-458`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1435`, `1591-1596`.

Reproduction: hover a nonblank session row. Oracle display-switches `.rowActions` to `inline-flex` and hides resting time/pin. Candidate applies `.hidden()` (gpui `Display::None`, `sources/gpui-0.2.2-hidden-semantics.txt`) and hover only sets `visibility = Visible`, so the strip can never display; the ellipsis glyph is 16px rather than oracle effective 14px. Fresh `screenshots/03-sidebar-hover-pinned-row.png` confirms no strip.

### HSLG-003 — residual — major — Running marker is the wrong spinner

Oracle refs: `packages/client/ui-primitives/src/StateDot.tsx:36-77`, `StateDot.module.css:34-83`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3005-3040`.

Reproduction: put a session in running state and compare the leading marker. Oracle uses a 14px StateDot track plus animated arc; candidate rotates the whole 10px `loading-outline` glyph.

### HSLG-004 — residual — minor — Workspace triangle metrics/color/rotation/transition do not match

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233`, `Rows.module.css:132-171`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2014`.

Reproduction: hover/expand a workspace row in grouped mode. Oracle uses 14px `triangle-right-fill` in the tertiary slot color, rotates 90deg, and transitions 150ms. Candidate uses 16px/caption, no transition, and `radians(90)` even though gpui `radians()` stores a raw radian value (`sources/gpui-0.2.2-radians-semantics.txt`), making the open rotation about 116.6 degrees modulo a turn.

### HSLG-005 — residual — major — Transparent paint-inset row geometry is absent

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`, `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312`, `1919-1922`, `3124-3126`, `rust/crates/client/ui-core/src/layout/metrics.rs:51-69`.

Reproduction: select a session/workspace row and compare fill horizontal inset/content x-position. Oracle uses a 3px transparent inline border plus `background-clip: padding-box`. Candidate subtracts the 2px focus-ring width, so paint reaches too far outward and content shifts left.

### HSLG-006 — residual — minor — First flat-list row has an extra 2px top margin

Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1307`, `2755-2763`.

Reproduction: switch to flat ordering with at least one session. Oracle spacing is sibling-only `.flatList > * + *`; candidate unconditionally applies `.mt(px(ROW_GAP))` to every row and the flat loop has no first-row exception.

### HSLG-007 — new/changed after fleet45, still residual — critical — Workspace chevron and quick actions cannot reveal

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162`, `253-270`, `438-458`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1980-2014`, `2038-2083`.

Reproduction: hover a workspace/project row. Oracle replaces the folder with a triangle and shows More/create controls. Candidate hides the folder, but both replacement chevron and actions are `.hidden()` display-none nodes whose hover refinement only changes visibility, so nothing appears. Workspace More is also 16px rather than effective 14px. Fresh `screenshots/02-sidebar-hover-workspace-row.png` confirms the missing chevron/actions versus `screenshots/oracle-reference-workspace-row.png`.

### HSLG-008 — residual — minor — Collapsed workspace active color ignores the expanded gate

Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:194-205`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975-1979`.

Reproduction: collapse a workspace containing the current session. Oracle active color is `containsCurrentDescendant || (group.expanded && group.containsCurrent)`; candidate uses `group.contains_current || contains_current_descendant` with no expanded conjunct.

### HSLG-009 — residual, newly identified in fleet54 — major — Session and workspace context menus can coexist instead of replacement

Oracle refs: `packages/client/ui-context-menu/README.md:48`, `packages/client/ui-context-menu/src/client/index.ts:147-168`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`, `1960-1964`, `3317-3339`.

Reproduction: right-click a nonblank session row, then right-click the workspace row. Oracle has one shared popup occurrence and a farther gesture replaces it. Candidate stores `session_menu` and `workspace_menu` independently; row secondary-click stops propagation before root dismissal, so both remain visible. Fresh `screenshots/07-sidebar-workspace-context-menu.png` shows both menus.

### HSLG-010 — residual, newly identified in fleet54 — major — Context menus have no Escape dismissal path

Oracle refs: `packages/client/ui-primitives/src/Menu.tsx:104-112`, `405-418`, `507-517`.  
Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1086-1094`, `2473-2650`, `3317-3339`; shell escape path `rust/apps/dsh-gpui/src/main.rs:9561-9572`, `10662-10686`.

Reproduction: open a session context menu and press Escape. Oracle Menu closes on Escape and returns focus. Candidate workspace-menu state has no Escape handling (the only u165c Escape binding is the search input at `view.rs:1089`); the shell-wide handler calls `close_drawer_surface`, whose terminal/settings/More/drawer branches never clear `session_menu` or `workspace_menu` (`sources/rust-main-escape-handling.txt`). The fresh capture sequence pressed Escape before the workspace secondary-click; `screenshots/07-sidebar-workspace-context-menu.png` still shows the prior session menu.

## Classification versus fleet45/fleet53/fleet54

- Residual from fleet45 and still residual at candidate 973e205: HSLG-001, HSLG-002, HSLG-003, HSLG-004, HSLG-005, HSLG-006, HSLG-008.
- New/changed after fleet45 and still residual at candidate 973e205: HSLG-007.
- Residual patterns newly identified by fleet54 and still residual at candidate 973e205: HSLG-009, HSLG-010.
- Fixed fleet45/fleet53/fleet54 defects in this lane: **none**.
- Newly introduced relevant hero/session-list visual regressions at candidate 973e205: **none found**.

## Constraint record

No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, extra worktrees, or large runtime-state copies. Static inspection used immutable `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path`. Runtime used only manifest-verified fleet55 binaries. The runtime lock was released before this evidence was written; `/tmp/dsh55-hero-session-list-visual-runtime` is removed. Artifact contents are screenshots, logs, JSON, small source excerpts, and validation scripts only.
