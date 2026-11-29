# hero-session-list-visual validation evidence — fleet52 central c9ff5b75

Lane: `hero-session-list-visual`  
Exact candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (`Reuse shared Agent presets cards in the browser`, committed `2026-11-29T01:55:39-08:00`)  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. The six fleet45 hero/session-list defects are still present in the exact candidate tree; the workspace hover chevron/action surface has additionally regressed relative to the fleet45 validation tree, and exact oracle comparison exposes a further workspace folder-state color mismatch.

## Provenance, freshness, and runtime serialization

- Static inspection used only `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` for candidate Rust source. The mutable parent checkout was at `57a22bc1c9747bb065bf72aa8a7435697f503641` and was never switched or edited (`logs/repository-provenance.log`).
- The exact tip commit itself does **not** change the lane-defect files; it reuses agent-preset browser cards. The lane state is inherited from the direct-central tree (`logs/tip-commit-provenance.log`). This does not make the validation stale: the tree at the exact candidate is what was compared.
- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` names candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built `2026-11-29T09:59:45.796335+00:00`, exit 0.
- Binary verification (`logs/binary-verification.log`, `logs/runtime-results.json`): `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904; `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840. Both exactly match the manifest; mtimes are `2026-11-29T09:59:45.547286+00:00` and `2026-11-29T09:59:45.675407+00:00`.
- Runtime serialization used atomic mkdir `/tmp/dsh52-runtime-lock`. This lane acquired it at `2026-11-29T10:15:26.528979Z` and released it at `2026-11-29T10:15:45.366356Z` (`logs/runtime-actions-first-incomplete.jsonl`). No foreign lock or process was stolen.
- Seeding succeeded (`seed_status=ok`) with workspace `9cb7a43e-c7ac-4e9a-a6ab-faa5060a9b65`, nonblank pinned session `session-13b5f9db-d785-452d-97b2-452167137112`, and blank session `hslg-blank-session`.
- `dsh-gpui` launched at `2026-11-29T10:15:30.927213Z` (pid 70864) from the verified binary. Screenshots: full initial hero `2026-11-29T10:15:42.597467Z`, hero crop `10:15:43.246454Z`, sidebar crop `10:15:43.916763Z`. The process tree was terminated and `/tmp/dsh52-hero-session-list-visual-runtime` was removed (`temp_removed=true`).
- The first driver’s mouse-move interaction failed because the lane-local ctypes helper lacked a 64-bit `restype` declaration. That happened **after** the three screenshots, so those captures are valid. The helper was fixed and a second serialized run was started, but it remained behind continuous foreign lock owners and was terminated before acquisition; no second app process launched. Hover/action evidence below is therefore exact static/GPUI-semantics evidence, not a completed hover screenshot.
- Transparency note: while syntax-checking the fixed mouse helper, one `macgui.py move 10 10` command was mistakenly executed outside the lock after the first capture had already finished and while another lane owned the lock. It was a bare pointer move, not a click/key and not part of the evidence; no further unlocked interactions occurred.

## Oracle reference

`screenshots/oracle-reference-workspace-row.png` is 1440x900, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`. It shows `Default workspace` and `Standard mode` as adjacent horizontal siblings above the composer, and a nonblank session row whose resting trailing content is a compact timestamp rather than persistent quick-action buttons.

Candidate runtime screenshots:

- `screenshots/01z-hero-center.png` (sha256 `53e177ab165ee982775a2a3e937e0eb52100af72d0b62632d7d3c6fec3d46d22`): the blank hero shows only `workspace-target` in the workspace row; no preset is adjacent in that row.
- `screenshots/01z-sidebar-resting.png` (sha256 `194b957ad37c199047f764a64730b6228c810df43316b6d96aef77da12f37388`): the seeded nonblank row shows compact `now` trailing text in resting state; the pin seed RPC succeeded.
- `screenshots/01-full-initial-hero.png` (sha256 `5e01ffcf0217a69df25d266a1f9c91e8d858d933641ddbf2a377cbf2da22663c`) is the full capture context.

## Mechanical pass/fail matrix

Machine evidence: `logs/static-checks.json`, `logs/icon-comparison.json`, `logs/static-extraction.log`, exact excerpts in `sources/`.

| Surface | Result at c9ff5b75 | Evidence |
|---|---:|---|
| Workspace-chip internal metrics/icons | **pass** | Oracle `HeroShell.module.css:152-200`; candidate `u117c/hero.rs:24-80` both use 28px height, 4px gap, max 360px, 8px x-padding, 8px radius, folder 16, chevron 12, ellipsized label |
| Base scoped SVG artwork | **pass** | 10/10 exact SVG string matches in `logs/icon-comparison.json` |
| Agent-preset seat internal chip geometry/icon | **static pass** | Oracle `AgentPresetSeat.module.css:1-63`; candidate `u154a/style.rs:33-47`, `u154a/views.rs:474-514` carry 54px floor, 240px cap, 28px height, 8px x-padding, 4px gap, 13/20 text, 16px preset icon, 14px chevron |
| Hero workspace row metrics | **partial/fail** | Integrated row has flex/2px gap/4px top margin/20+16 padding but lacks oracle `min-width:0`; placement fails HSLG-001 |
| Agent-preset placement | **fail** | HSLG-001; runtime crop corroborates no adjacent preset |
| Compact timestamp algorithm/copy | **pass** | Candidate `view.rs:273-294` matches oracle `relative-time.ts:25-36`; English bucket copy matches (`sources/*time-status-copy.txt`) |
| Resting timestamp/pin composition | **pass/static+runtime** | Candidate `view.rs:1347-1381` implements compact text plus one passive 14px pin; runtime sidebar shows resting `now` |
| Session secondary-click context menu and pin entries | **static pass** | Right mouse down opens menu at `view.rs:1588-1607`; menu pin/unpin glyphs/events exist at `view.rs:2469-2624` |
| Session hover quick actions/context trigger | **fail** | HSLG-002; display-none strip cannot be revealed by visibility-only hover, ellipsis is 16px vs row-effective 14px |
| Activity priority | **pass** | Pending/running/subagent states outrank unread completion in `view.rs:313-381` and `activity_of` at `view.rs:2980-2994`, matching oracle `Rows.tsx:294-351` |
| Running marker geometry | **fail** | HSLG-003; 10px `loading-outline` rather than oracle 14px StateDot track+arc |
| Workspace triangle reveal behavior | **fail** | HSLG-007; changed/regressed versus fleet45 validation tree |
| Workspace triangle size/color/rotation/motion | **fail** | HSLG-004; 16px vs 14, caption vs tertiary slot color, raw 90 radians rather than 90 degrees, no 150ms transition |
| Workspace hover action strip | **fail** | HSLG-007; same display-none/visibility-only failure as sessions |
| Workspace folder active color | **fail** | HSLG-008; collapsed direct-containment state is not gated by `expanded` |
| Session row height/radius | **pass** | `ROW_HEIGHT=32`; `.rounded(px(radius::MD))`, and `radius::MD=12` in `metrics.rs:3-12` |
| Session row paint inset/content x geometry | **fail** | HSLG-005 |
| Flat-list first-row spacing | **fail** | HSLG-006 |

## Defects at exact candidate

### HSLG-001 — residual: agent preset seat remains outside the horizontal hero workspace row (critical)

Oracle `ConversationContent.tsx:123-147` places `WorkspaceChip`, the workspace slot, `conversation.hero.agentPreset`, and options inside one `.heroWorkspaceRow`. `ConversationRoot.module.css:690-700` makes the row flex, 2px gap, `min-width:0`, 4px top margin, and `0 16px 0 20px` padding. `AgentPresetSeat.module.css:1-2` explicitly defines the chip as beside the workspace picker.

Candidate `rust/apps/dsh-gpui/src/main.rs:19732-19748` closes the row after `workspace_chip` and the picker overlay. `main.rs:19749` appends `self.agent_preset_seat` as the next child of the outer vertical hero stack, before the composer. The integrated row also lacks `.min_w_0()`. Although `u117c/hero.rs:162-194` has a composition helper accepting `agent_preset`, exact-candidate `main.rs` never calls it. Reproduction: open a blank hero with presets available. Oracle shows workspace and preset side by side; candidate cannot compose them as horizontal siblings. Runtime hero crop corroborates that no preset is adjacent. Classification: fleet45 **residual**.

### HSLG-002 — residual: session hover actions cannot reveal; More trigger is oversized (critical)

Oracle `Rows.tsx:650-678` renders resting time/pin separately from `.rowActions`; `Rows.module.css:253-324` hides actions with `display:none` at rest but restores `display:inline-flex` on hover/menu-open/keyboard focus. `Rows.module.css:438-458` makes the compensated 24px icon button’s direct SVG 14x14.

Candidate `view.rs:1386-1399` builds the session action strip with `.hidden()` and a group-hover refinement that only writes `style.visibility = Some(Visibility::Visible)`. Exact gpui 0.2.2 evidence (`sources/gpui-0.2.2-api-semantics.txt`) shows `.hidden()` sets `Display::None`; visibility is a separate property and does not restore display. Thus hover can hide resting content but cannot lay out or paint the replacement actions. Candidate `view.rs:1435` renders the ellipsis at 16px rather than the oracle row-effective 14px. Archive/pin glyphs are correctly 14px, and secondary-click context menus exist, but the hover quick pin/archive/context triggers are unreachable. Classification: fleet45 **residual**.

### HSLG-003 — residual: running marker remains wrong StateDot artwork/geometry (major)

Oracle `StateDot.tsx:36-77` renders ongoing state as a default 14px SVG with separate track and arc circles; `StateDot.module.css:34-83` animates rotation and stroke-dash over 1.5s. Candidate `view.rs:3005-3040` instead renders the single `loading-outline` asset at 10px and rotates the whole glyph. Activity precedence itself is correct. Reproduction: compare a running session row’s leading marker. Classification: fleet45 **residual**.

### HSLG-004 — residual, broadened: workspace expand triangle geometry/animation mismatches oracle (minor)

Oracle renders `IconTriangleRightFillRegular` in a 16x20 slot colored tertiary (`Rows.tsx:228-233`, `Rows.module.css:132-171`); the artwork default is 14px (`artwork.ts:42`), expansion rotates exactly 90 degrees, and the transition is 150ms ease-in-out. Candidate `view.rs:2001-2013` renders the same SVG asset at 16px, colors the container `alias_label_caption`, applies `radians(if expanded { 90.0 } else { 0.0 })`, and has no transition. gpui’s `radians()` is a raw radians constructor (`sources/gpui-0.2.2-api-semantics.txt`), so 90 means 90 radians, not 90 degrees. The current reveal path is additionally broken by HSLG-007, making these mismatches latent in normal hover, but they remain exact mechanical oracle mismatches. Classification: fleet45 **residual with newly measured sub-aspects**.

### HSLG-005 — residual: transparent paint-inset geometry remains wrong (major)

Oracle `Rows.module.css:1-16` uses radius-md, `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, border-box sizing, and start padding `row-padding - paint-inset + indent`; `ui-sidebar/src/client/SidebarRoot.module.css:9-13` sets row padding 12px and paint inset 3px. Candidate `view.rs:1306-1312` has no transparent border/background-clip model and computes left padding as `ROW_PADDING - view_ring_inset() + indent`; `view.rs:3122-3126` maps that inset to focus-ring width, which is 2px (`metrics.rs:51-54`), while the same metrics file correctly carries `PAINT_INSET=3` at `metrics.rs:61-69`. Fill therefore starts too far outward and content too far left/right relative to oracle. Classification: fleet45 **residual**.

### HSLG-006 — residual: first flat-list row still receives a 2px top margin (minor)

Oracle `WorkspaceBrowser.module.css:396-400` applies margin only through sibling selectors. Candidate gives every session row unconditional `.mt(px(ROW_GAP))` at `view.rs:1306`, and `render_flat_body` at `view.rs:2741-2765` loops rows without first-row suppression. Reproduction: switch ordering to Flat with at least one session; the first row starts 2px low. Classification: fleet45 **residual**.

### HSLG-007 — changed/new direct-central regression: workspace hover chevron and quick actions cannot reveal (critical)

Oracle hides the folder and reveals chevron/actions through display switches (`Rows.module.css:156-162`, `253-270`). The fleet45 validation tree used durable `hovered_workspace_row` state for workspace actions and `.invisible()`/`.visible()` for the triangle (`sources/prior94-workspace-hover-state.txt`). Exact candidate c9ff5b75 instead mounts both the triangle container and workspace action strip with `.hidden()` and visibility-only group-hover refinements (`view.rs:1995-2014`, `2038-2044`). Because gpui `.hidden()` is `Display::None`, neither can appear on hover; the folder can disappear, leaving the leading slot empty, and the workspace ellipsis/new-chat controls are unreachable. Workspace secondary-click context menus still exist at `view.rs:1958-1968`, but hover triggers do not. `logs/relevant-diffstat.log` preserves the exact fleet45-to-c9ff diff. Classification: **new/changed relative to the fleet45 validation tree** (a previously passing surface is now failing in direct central).

### HSLG-008 — newly identified in this lane: collapsed workspace folder active color ignores the oracle expansion gate (minor)

Oracle `Rows.tsx:194-205` computes active color as `containsCurrentDescendant || (group.expanded && group.containsCurrent)`. Candidate `view.rs:1975-1979` uses `group.contains_current || contains_current_descendant` without the `expanded` conjunction. Reproduction: select a session directly owned by a workspace, then collapse that workspace. Oracle removes direct-containment active blue; candidate keeps it. Classification: **newly identified exact oracle mismatch** (not one of the six fleet45 defects).

## Fixed/passing aspects retained

- Ten scoped SVG assets exactly match oracle bytes/strings.
- Workspace chip internals and agent-preset chip internals match the oracle geometry closely enough for the resting/enabled visual state.
- Compact relative timestamps use the same buckets and English compact copy.
- Resting rows show one passive pin and no permanent quick-action strip.
- Activity priority correctly places pending interaction and running/subagent activity before unread completion.
- Session row height is 32px and radius is 12px.
- Secondary-click session/workspace context menus and their pin/archive entries are present.

## Artifact index and hygiene

- `sources/`: exact oracle and exact-candidate excerpts, gpui 0.2.2 semantics, prior-fleet45 comparison excerpt.
- `logs/static-checks.json`, `logs/icon-comparison.json`, `logs/binary-verification.log`, `logs/runtime-results.json`, `logs/runtime-actions-first-incomplete.jsonl`, `logs/relevant-diffstat.log`, `logs/tip-commit-provenance.log`.
- `screenshots/`: oracle reference plus candidate runtime captures.
- `compare-icons.py`, `extract-static.py`, `runtime_validate.py`, `macgui.py`: reproduction scripts.
- No product source was edited; no branch was switched; no commit/push/PR occurred; no cargo build, dependency installation, broad test suite, or extra worktree was used. Temporary runtime state was removed. Artifacts are screenshots, logs, JSON, scripts, and small source excerpts only.
