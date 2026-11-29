# fleet50 hero-session-list-visual validation

Lane: `hero-session-list-visual`  
Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`git show -s`: 2026-11-29 00:37:51 -0800, `Keep browser resize observers safe across session navigation`)  
Oracle repo: `/Users/devin/repos/deepseek-harness` at read-only HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Six fleet45 defects remain present in some form; one of them worsened, and the post-fleet45 workspace-row rewrite added a new hover-action regression. Exact-commit static evidence is conclusive even where serialized runtime interaction was incomplete.

## Provenance and freshness

- Static candidate reads used only `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>`; the mutable parent checkout was never switched or edited.
- Numbered exact excerpts are in `sources/`; machine checks are in `logs/static-checks.json`; exact SVG comparison is in `logs/icon-comparison.json`.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs` changed from fleet45 blob `1c6af49da97a1eebf022db066718c9c356fcc1d7` to candidate blob `cd08d0ce1d0138d73a76ee8ac199e155eeeb4aad`; do not copy fleet45 conclusions blindly. `ui-core/src/layout/metrics.rs`, `ui-conversation/u117c/hero.rs`, and `u117c/styles.rs` are byte-identical to fleet45.
- The hero row-to-agent-preset chain in `main.rs` is normalized-byte-identical to fleet45 (`logs/static-checks.json`, `hero.row_to_agent_preset_chain_normalized_equal_to_fleet45=true`).
- The oracle reference `screenshots/oracle-reference-workspace-row.png` is 1440x900, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`. It shows `Default workspace` and `Standard mode` as adjacent chips in one horizontal hero row and workspace row hover actions.
- No product source edit, branch switch, commit, push, PR, cargo build, broad test, dependency install, or large runtime-state copy occurred.

## Runtime evidence

The fleet50 manifest initially did not exist; one-minute polls are in `logs/runtime-manifest-poll.log`. It appeared with exact `candidate_commit` `2af33fae601a4cfcadca2582fa313f4737286564` and `built_at` `2026-11-29T08:51:23.639205+00:00`.

`logs/runtime-preflight.json` verifies before launch:

- `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, size 57,361,360, mtime matched manifest `2026-11-29T08:50:59.557800+00:00`.
- `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size 59,251,584, mtime matched manifest/build time `2026-11-29T08:51:23.639205+00:00`.
- preflight time `2026-11-29T08:53:08.744949Z`; `/tmp/dsh50-runtime-lock` acquired at `08:53:08.794431Z` and released at `08:53:28.080461Z` without stealing.

Seeded runtime launch evidence:

- launch: `2026-11-29T08:53:13.310095Z`, pid 25289, binary built at `2026-11-29T08:51:23.639205+00:00`
- screenshots: `01-full-initial-hero.png` at `08:53:25.300697Z`, `01z-hero-center.png` at `08:53:25.972917Z`, `01z-sidebar-resting.png` at `08:53:26.626017Z`
- seed RPC succeeded: workspace `workspace-target`, nonblank pinned `Geometry validation row`, blank `hslg-blank-session` (`logs/runtime-results.json`).

Runtime visual corroboration:

- `01z-hero-center.png` shows only `workspace-target` in the hero workspace row. It does **not** show `Standard mode` beside it. Because this isolated offline seed cannot prove the preset roster state, absence itself is not counted as a separate defect; the exact source composition in HSLG-001 is the counted defect.
- `01z-sidebar-resting.png` shows the nonblank row with a compact `now` timestamp and pinned-row trailing content, corroborating the resting timestamp/pin implementation.
- The first run's pointer move failed because the imported fleet47 `macgui.py` ctypes declarations were incomplete (a harness bug, not product evidence). The script was repaired in this artifact and a second serialized run was started, but `/tmp/dsh50-runtime-lock` remained continuously owned by other lanes; that rerun was terminated before lock acquisition and launched no process. No foreign lock was stolen.

## Mechanical pass/fail matrix

| Surface | Result at 2af33fae | Evidence |
|---|---:|---|
| Workspace-chip internal composition and metrics (folder/label/chevron, 28px height, 4px gap, 8px padding, 8px radius) | **pass** | oracle `EmptyHero.tsx:38-60`, `HeroShell.module.css:152-200`; candidate `ui-conversation/u117c/hero.rs:24-80` |
| Base scoped SVG artwork for folder, pin, archive, ellipsis, triangle, agent preset, chevron | **pass** | all ten exact SVG strings match in `logs/icon-comparison.json` |
| Agent-preset seat resting chip geometry/icon/chevron | **static-pass** | oracle `AgentPresetSeat.module.css:18-62`; candidate `u154a/style.rs:33-47`, `u154a/views.rs:474-503` |
| Hero workspace row gap/margins/padding | **partial/fail** | integrated row has flex/2px/4px/20+16 padding but no `min-width:0`; placement remains HSLG-001 |
| Agent-preset placement beside workspace picker | **fail** | HSLG-001 residual |
| Compact timestamp bucketing | **pass** | oracle `relative-time.ts:25-36`; candidate `view.rs:273-294`; runtime resting screenshot corroborates `now` |
| Resting timestamp plus one passive pin | **pass** | oracle `Rows.tsx:650-662`, `Rows.tsx:366-374`; candidate `view.rs:1348-1381` |
| Hover quick-action reveal and context trigger | **fail** | HSLG-002 residual |
| Activity priority (pending/running before unread completion) | **pass** | oracle `Rows.tsx:294-351`; candidate `view.rs:313-382`, `2980-2994` |
| Running/ongoing marker artwork and size | **fail** | HSLG-003 residual |
| Workspace folder-to-triangle hover replacement | **fail, worsened** | HSLG-004 changed: triangle now remains `display:none` and is also oversized |
| Workspace-row hover actions/context trigger | **fail, new regression** | HSLG-007 new |
| Session row height/radius | **pass** | candidate height 32 and `radius::MD`; `metrics.rs` MD=12 matches oracle |
| Transparent paint inset/content x-position | **fail** | HSLG-005 residual |
| Flat-list first-row spacing | **fail** | HSLG-006 residual |

## Defects at exact candidate

### HSLG-001 — residual unchanged, critical: agent preset seat remains outside the horizontal hero workspace row

Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147` places `WorkspaceChip`, the workspace slot, `conversation.hero.agentPreset`, and options inside one `.heroWorkspaceRow`. `ConversationRoot.module.css:690-700` makes that row flex, centered, gap 2, `min-width:0`, margin-top 4, padding `0 16px 0 20px`. `AgentPresetSeat.module.css:1-2` explicitly says the chip is beside the workspace picker. The oracle screenshot shows `Default workspace` and `Standard mode` adjacent.

Candidate: `rust/apps/dsh-gpui/src/main.rs:19485-19500` closes the row after `workspace_chip` plus the absolutely positioned picker. `main.rs:19502` appends `self.agent_preset_seat.clone()` as the next child of the outer centered vertical stack; `main.rs:19503-19517` then appends the composer. The row itself lacks `min_w_0` (`logs/static-checks.json`). `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194` has a composition helper accepting `agent_preset`, but `render_hero_workspace_row` is not used in `main.rs`; the helper's unused constants are also stale (`WORKSPACE_ROW_GAP=0`, margin/padding 0/8/0 in `u117c/styles.rs:124-127`).

Reproduction: open a blank hero with presets available. Oracle places the workspace chip and preset chip as horizontal siblings. Candidate places the seat outside that row in the vertical centered stack, changing adjacency, vertical rhythm, alignment, and accessibility order.

Classification: **residual unchanged**. The normalized row-to-seat chain is byte-identical to fleet45 even though `main.rs` changed elsewhere.

### HSLG-002 — residual unchanged, critical: session hover pin/archive/context actions cannot reveal; More glyph is oversized

Oracle: `Rows.tsx:650-678` renders resting compact time/trailing slot/passive pin and a separate `.rowActions` strip whose first child is the shared context-menu button. `Rows.module.css:253-324` hides actions at rest but restores `display:inline-flex` on hover/menu-open/keyboard focus while hiding resting content. `Rows.module.css:438-458` makes `.iconButton` a compensated 24px target whose direct SVG is 14px.

Candidate: `view.rs:1348-1381` correctly builds compact trailing text and at most one passive 14px pin. `view.rs:1386-1399`, however, builds actions as `.hidden().group_hover(... visibility=Visible)`. The exact lockfile still pins gpui 0.2.2, whose local registry source says `.hidden()` sets `display = Some(Display::None)` (`sources/gpui-0.2.2-hidden-semantics.txt`). The group-hover refinement writes only `visibility` and never restores display, so the strip cannot appear on hover. The More trigger is `.size(16.0)` at `view.rs:1435`, not the oracle row-effective 14px. Right-click menu construction exists at `view.rs:1588-1600`, but that does not repair the missing hover quick-action strip.

Reproduction: seed/create a nonblank session and hover its row. Oracle replaces timestamp/pin with More/archive/pin controls. Candidate hides resting content but cannot reveal the replacement controls.

Classification: **residual unchanged**; same mechanism as fleet45, with updated line numbers.

### HSLG-003 — residual unchanged, major: running marker remains the wrong spinner artwork/geometry

Oracle: `Rows.tsx:294-351` makes pending interaction primary and live activity outrank completion. `StateDot.tsx:36-77` renders ongoing state at default 14px as an SVG with track and arc circles. `StateDot.module.css:34-83` rotates the glyph and breathes the arc over 1.5s.

Candidate: `view.rs:313-382` and `activity_of` at `view.rs:2980-2994` preserve correct precedence. But `view.rs:3005-3029` renders running state as a 10px `loading-outline` glyph rotated as a whole; solid states are bare 6px circles at `view.rs:3034-3040` rather than the StateDot 10px layout shell.

Reproduction: put a session in running state. Status selection is correct, but the leading marker is a smaller generic loading icon rather than the oracle's quiet 14px track-plus-arc StateDot.

Classification: **residual unchanged**.

### HSLG-004 — residual and worsened, major: workspace triangle is still 16px and now does not appear at all on hover

Oracle: `Rows.tsx:228-233` replaces the folder with `IconTriangleRightFillRegular`; `icons/artwork.ts:42` defines that glyph's default/effective size as 14.

Candidate: `view.rs:2008-2013` still renders the same exact SVG at `.size(px(16.0))`. Worse, `view.rs:1995-2006` initializes the triangle with `.hidden()` and group-hover only writes `visibility = Visible`; because gpui `.hidden()` is `display:none`, the triangle never appears. The folder is hidden on hover at `view.rs:1990-1992`, so the leading slot can go blank instead of replacing folder with triangle. In fleet45 this replacement used visibility-only hide/show and the behavior itself passed.

Reproduction: hover a workspace/project row in grouped mode. Oracle shows a 14px triangle replacing the folder. Candidate hides the folder but cannot show the triangle; if the display defect were repaired, the glyph would still be 2px oversized.

Classification: **residual plus new worsening**; count remains one HSLG-004 defect surface.

### HSLG-005 — residual unchanged, major: transparent paint-inset geometry remains wrong

Oracle: `Rows.module.css:1-16` uses `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, `box-sizing:border-box`, base padding 8px, and start padding `row-padding - paint-inset + indent`. `SidebarRoot.module.css:9-13` sets row padding 12px and paint inset 3px. Thus row paint starts 3px inside the outer edge while content stays on the 12px grid.

Candidate: radius remains correct (`view.rs:1307`, `metrics.rs` MD=12). But `view.rs:1309-1311` computes left padding as `ROW_PADDING - view_ring_inset() + indent`; `view.rs:3122-3126` makes that inset the 2px focus-ring width. `metrics.rs:61-69` now carries `PAINT_INSET=3.0`, but `view.rs` never uses it (`logs/static-checks.json`, `paint_inset_used_in_view=false`) and there is no transparent inline border/padding-box paint model.

Reproduction: select a session row and compare fill edge and leading status/title x-position with oracle. Radius is correct; paint begins too far outward and content too far left.

Classification: **residual unchanged**.

### HSLG-006 — residual unchanged, minor: first flat-list row still receives a 2px top margin

Oracle: `WorkspaceBrowser.module.css:396-400` uses sibling selectors (`.flatList > * + *`, etc.), so 2px exists only between rows, never before the first row.

Candidate: every session row has unconditional `.mt(px(ROW_GAP))` at `view.rs:1306`; flat mode inserts rows in a plain loop at `view.rs:2755-2764` with no index or first-row suppression.

Reproduction: switch ordering to Flat with at least one session. Oracle's first row starts flush; candidate's first row starts 2px lower.

Classification: **residual unchanged**.

### HSLG-007 — new regression, critical: workspace/project hover actions no longer render

Oracle: `Rows.tsx:237-258` renders workspace context trigger first and new-session action second inside `.rowActions`; `Rows.module.css:253-275` hides the strip at rest but restores `display:inline-flex` on project-row hover or menu-open. Both controls use the 24px compensated `.iconButton` target with 14px effective SVG (`Rows.module.css:438-458`).

Candidate: `view.rs:2038-2044` builds the workspace action strip as `.hidden().group_hover(... visibility=Visible)`, so it cannot reveal for the same gpui `display:none` reason. The context trigger is 16px at `view.rs:2083` rather than row-effective 14px. The fleet45-to-candidate diff (`logs/ui-workspace-view-fleet45-to-candidate.diff`) shows the durable `hovered_workspace_row` render state was removed and the previous conditional `row_hovered || menu_open` construction was replaced by this unreachable paint-time refinement.

Reproduction: hover a workspace/project row. Oracle shows More then New Session quick actions. Candidate cannot reveal them; right-clicking the row first can open a menu but does not restore the hover strip behavior.

Classification: **new regression after fleet45** (not merely a stale fleet45 conclusion).

## Additional non-counted observation

The preset-seat introduce cue is mechanically incomplete: oracle `AgentPresetSeat.module.css:64-83` animates the icon from opacity 0 and scale 0.5 to opacity 1 and scale 1, while candidate `u154a/views.rs:463-470` applies only `el.opacity(t)`. This transient cue is outside the static oracle screenshot baseline used for the counted matrix, so it is recorded here as a follow-up visual-parity risk rather than counted as an eighth lane defect.

## Artifact index

- `result.json` — machine-readable verdict and classifications.
- `logs/static-checks.json` — exact candidate pattern and line-number checks.
- `logs/icon-comparison.json` — exact SVG string comparison for ten relevant glyphs.
- `logs/relevant-diffstat.log` and `logs/ui-workspace-view-fleet45-to-candidate.diff` — proof of what changed since fleet45.
- `logs/runtime-manifest-poll.log`, `logs/runtime-preflight.json`, `logs/runtime-actions.jsonl`, `logs/runtime-results.json` — runtime freshness, serialization, launch, seed, screenshot, and lock evidence.
- `screenshots/oracle-reference-workspace-row.png` — oracle reference.
- `screenshots/01-full-initial-hero.png`, `01z-hero-center.png`, `01z-sidebar-resting.png` — exact-candidate runtime captures.
- `sources/` — exact line-numbered oracle/candidate excerpts.
- `extract-static-evidence.py`, `runtime_validate.py`, `macgui.py`, `seed-settings.json`, `commands.log` — reproduction materials.
