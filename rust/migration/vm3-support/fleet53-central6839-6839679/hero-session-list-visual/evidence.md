# fleet53 hero/session-list visual validation

Lane: `hero-session-list-visual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 8 visual defects remain/are present**.

## Method and freshness

- Candidate source was read only with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; no mutable parent-checkout source was used and no product file was edited.
- Oracle source was read in the TypeScript oracle checkout at the recorded head. Exact excerpts are under `sources/`; mechanical booleans are in `logs/static-checks.json`.
- `git diff --stat c9ff5b7565c004d124b2c523119c712b01256938..6839679c8d6163bd9a392e397c242a1b385b661f` over `ui-workspace`, `ui-conversation`, `ui-agent-preset`, `ui-core`, and `apps/dsh-gpui/src/main.rs` is empty (`logs/repository-provenance.log`), so the visual defects independently re-found at the exact candidate were not repaired by the backend/preset commits after fleet52.
- The runtime manifest candidate exactly matched the required commit. Both binary SHA-256 values matched (`logs/binary-verification.log`). Binary build time: `2026-11-29T10:56:56.692688+00:00`; verification time `2026-11-29T11:04:12Z`.
- The serialized runtime lock `/tmp/dsh53-runtime-lock` was acquired by atomic mkdir for the successful final measurement at `2026-11-29T11:20:20.218936Z`, held through seeding/launch/interaction, and released at `2026-11-29T11:20:45.694549Z`. No foreign lock was removed or stolen.
- Runtime launch: `2026-11-29T11:20:25.549865Z`; screenshots: `11:20:37.287916Z` through `11:20:45.332475Z`; process exited after Cmd+Q and lane temp state was removed (`logs/runtime-results.json`).

## Runtime capture and its limits

The exact `dsh-gpui` binary launched successfully (`logs/dsh-gpui.stderr.log`: backend Starting/Ready). The successful third seed linked the exact post-candidate payload cache key `b3f9634658fb0689ed8f9c43` into the temporary project by symlink only (no copy), and `session/prompt` was accepted. Captures are in `screenshots/`:

- `01-full-initial-hero.png` and `01z-hero-center.png`: hero/workspace area.
- `01z-sidebar-resting.png`: resting grouped sidebar with `Geometry validation row`, its compact `now` timestamp, and pinned-row trailing content at the row edge.
- `02-sidebar-hover-workspace-row.png`: workspace-row hover; the folder glyph disappears but no triangle or workspace actions replace it, visually confirming HSLG-007.
- `03-sidebar-hover-pinned-row.png` and `03-full-hover-pinned-row.png`: nonblank session-row hover; the timestamp/pin resting content disappears but no More/archive/pin strip replaces it, visually confirming HSLG-002.
- `04-sidebar-selected-row.png` and `05-sidebar-resting-after-selection.png`: post-click/resting states (the click also produced a transient Copied affordance in one capture).
- `oracle-reference-workspace-row.png`: oracle reference, SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`.

The isolated runtime still did not make the agent-preset roster/seat ready, so the runtime hero crop shows only the workspace chip. Because the seat may depend on profile/roster provisioning outside this lane's minimal seed, that absence is treated as a harness limitation rather than as a separate defect. HSLG-001 is instead proven mechanically from exact candidate composition. Earlier seed attempts and their different failure modes are preserved in `logs/runtime-results-first-seed-limitation.json` and `logs/runtime-results-second-payload-home-only.json`; the successful final run is `logs/runtime-results.json`.

Successful final serialized runtime: lock acquired `2026-11-29T11:20:20.218936Z`, seed finished `11:20:25.549364Z`, launch `11:20:25.549865Z`, screenshots `11:20:37.287916Z` through `11:20:45.332475Z`, lock released `11:20:45.694549Z`; temp state was removed.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading | **pass** | 12/12 exact SVG string matches in `logs/icon-comparison.json` |
| Workspace chip internals | **pass** | folder 16, label ellipsis, chevron 12: candidate `hero.rs:36-79`; oracle `EmptyHero.tsx:38-66` |
| Agent preset seat internal resting geometry | **pass** | 54px anchor floor, max 240, min-height 28, padding 8, gap 4, 13/20 text, icon 16, chevron 14: `style.rs:33-47`, `views.rs:474-503`; oracle `AgentPresetSeat.module.css:13-35` |
| Hero row/preset composition | **fail HSLG-001** | preset remains a vertical sibling outside the row |
| Compact timestamp bucketing/copy | **pass** | `view.rs:273-294` matches oracle `relative-time.ts:25-36`; en copy identical (`sources/*time-status-copy.txt`) |
| Resting timestamp/pin composition | **pass** | timestamp plus one passive 14px pin at `view.rs:1347-1380`; oracle `Rows.tsx:650-662`, `Rows.tsx:367-373` |
| Session hover actions/context trigger | **fail HSLG-002** | `display:none` cannot be undone by visibility-only hover; More is effectively oversized |
| Activity priority | **pass** | pending/running/subagent precedence at `view.rs:313-381` matches oracle `Rows.tsx:294-351` |
| Running marker | **fail HSLG-003** | 10px `loading-outline`, not 14px StateDot track+arc |
| Workspace triangle replacement behavior | **fail HSLG-007** | replacement and workspace actions cannot reveal at all after hidden/display-none rewrite |
| Triangle size/color/rotation/transition | **fail HSLG-004** | 16px/caption/raw radians/no 150ms transition versus oracle 14px/tertiary/90deg/150ms |
| Session row height/radius | **pass** | 32px row height and `radius::MD` at `view.rs:241-245,1303-1307` |
| Paint inset/content x geometry | **fail HSLG-005** | 2px focus-ring compensation substituted for 3px transparent border/padding-box geometry |
| First flat row spacing | **fail HSLG-006** | every row receives unconditional 2px top margin |
| Context-menu data model | **pass** | right-click session/workspace menu state exists at `view.rs:1593-1596,1961-1964`; pin/unpin entries exist in the menu model |
| Collapsed workspace active color | **fail HSLG-008** | candidate drops the oracle expanded gate |

## Defects

### HSLG-001 — residual — critical — preset seat is outside the horizontal hero row

Oracle `ConversationContent.tsx:123-147` puts `WorkspaceChip`, the workspace slot, and `conversation.hero.agentPreset` inside one `.heroWorkspaceRow`; CSS `ConversationRoot.module.css:690-700` makes that a flex row with 2px gap, 4px top margin, and 20/16px horizontal padding. Candidate `main.rs:19732-19748` closes the row after `workspace_chip`/picker, then `main.rs:19749` appends `self.agent_preset_seat` as the next vertical child. A correct unused helper exists at `hero.rs:160-194`, but integration does not call it; its constants are also wrong (`styles.rs:124-127` use gap 0/top 0/left 8/right 0 rather than oracle 2/4/20/16).

Reproduction: open a blank hero with a ready preset. Oracle shows `Default workspace` and `Standard mode` adjacent in one row; candidate places the preset on the next vertical stack position when it renders.

### HSLG-002 — residual — critical — session hover action strip cannot reveal; context trigger is oversized

Oracle `Rows.tsx:650-678` renders resting time/pin and a row action strip; `Rows.module.css:308-318` switches `.rowActions` from `display:none` to `display:inline-flex` while hiding resting content. The context button's effective glyph is 14px because `.iconButton > svg` is 14px (`Rows.module.css:438-458`). Candidate `view.rs:1393-1398` applies `.hidden()` and on group hover only sets `visibility = Visible`. In gpui 0.2.2, `.hidden()` sets `display = Some(Display::None)` (`sources/gpui-0.2.2-hidden-semantics.txt`); visibility does not restore display. Thus the strip can never appear. Candidate `view.rs:1435` uses a 16px ellipsis glyph.

Reproduction: hover a nonblank session row. Oracle replaces time/pin with More/archive/pin controls; candidate hides resting content but no action strip can display.

### HSLG-003 — residual — major — running marker is the wrong spinner

Oracle `StateDot.tsx:36-77` uses a 14px ongoing SVG with track and animated arc (`StateDot.module.css:34-83`). Candidate `view.rs:3005-3040` returns the 10px `loading-outline` glyph rotating as a whole.

Reproduction: put a session in running state and compare the leading activity marker.

### HSLG-004 — residual, now fully documented — minor — workspace triangle metrics/rotation do not match

Oracle uses the 14px `triangle-right-fill` default, tertiary slot color, `transform: rotate(90deg)` when open, and a 150ms transition (`Rows.tsx:228-233`, `Rows.module.css:132-171`). Candidate `view.rs:2008-2014` uses 16px, caption color, no transition, and `Transformation::rotate(radians(if expanded { 90.0 } else { 0.0 }))`. gpui's `radians` constructor stores a raw radians value (`sources/gpui-0.2.2-radians-semantics.txt`), so 90 means 90 radians (about 116.6° modulo a turn), not 90 degrees.

Reproduction: hover/expand a workspace row in grouped mode and compare the replacement triangle.

### HSLG-005 — residual — major — transparent paint-inset geometry is absent

Oracle rows have `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, and start padding `row-padding - paint-inset` (`Rows.module.css:1-16`); the variable is 3px (`SidebarRoot.module.css:9-13`). Candidate rows instead use `sidebar::ROW_PADDING - view_ring_inset()` (`view.rs:1309-1312,1919-1922`), where `view_ring_inset()` is the 2px focus ring width (`view.rs:3122-3126`, `metrics.rs:51-69`). There is no transparent 3px border/clip model.

Reproduction: select a session/workspace row and compare the fill's horizontal inset and content x-position with oracle; candidate paint reaches too far outward and content is shifted left.

### HSLG-006 — residual — minor — first flat-list row has an extra 2px top margin

Oracle uses sibling-only spacing `.flatList > * + *` (`WorkspaceBrowser.module.css:396-400`). Candidate `render_session_row` unconditionally adds `.mt(px(ROW_GAP))` (`view.rs:1306`), and the flat loop `view.rs:2755-2763` has no first-row exception.

Reproduction: switch to flat ordering with at least one session; the first row starts 2px too low.

### HSLG-007 — new/changed post-fleet45 regression — critical — workspace chevron and quick actions cannot reveal

Oracle hides the folder and reveals the chevron on project-row hover using display switching (`Rows.module.css:156-162`) and reveals `.rowActions` (`Rows.module.css:253-270`). At fleet45 candidate 94dca891 the workspace chevron used `.invisible()`/`.visible()` and actions were conditionally rendered when hovered; at 6839679c the chevron and actions use `.hidden()` plus visibility-only hover (`view.rs:1990-2014,2038-2044`). Because hidden is display-none, hover leaves no chevron and no workspace More/create actions. The workspace More glyph is also 16px at `view.rs:2083` despite the oracle effective 14px icon-button glyph.

Reproduction: hover a workspace/project row. Oracle replaces the folder with a triangle and shows More/create; candidate can only hide the folder, leaving the slot/actions absent.

### HSLG-008 — residual (newly identified after fleet45, but pattern existed there) — minor — collapsed workspace active color ignores the expanded gate

Oracle computes project active color as `containsCurrentDescendant || (group.expanded && group.containsCurrent)` (`Rows.tsx:194-205`). Candidate uses `group.contains_current || contains_current_descendant` with no `expanded` conjunct (`view.rs:1975-1979`). A collapsed workspace whose own row contains current state can therefore keep the business-primary folder color where the oracle uses tertiary.

Reproduction: collapse a workspace containing the current session and compare the leading folder color.

## Classification versus fleet45

- Residual from fleet45: HSLG-001, HSLG-002, HSLG-003, HSLG-004, HSLG-005, HSLG-006. The exact defect patterns remain true at both 94dca891 and 6839679c (`logs/defect-pattern-evolution.json`). HSLG-004's color/rotation/transition aspects are broader than the original fleet45 one-line summary but were already present; they are not a new 6839679c regression.
- New/changed after fleet45: HSLG-007. The workspace chevron/action reveal mechanism changed from conditional/visibility-correct code to the same display-none/visibility-only mistake and remains at 6839679c.
- Residual but newly identified after fleet45: HSLG-008. The ungated active-color pattern was already present at 94dca891 and remains at 6839679c.
- Fixed fleet45 aspects: none of the six fleet45 defects is fixed.

## Constraint record

No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Temporary runtime state `/tmp/dsh53-hero-session-list-visual-runtime` was removed by the runtime harness. Artifacts contain only screenshots, logs, JSON, scripts, and small source excerpts.
