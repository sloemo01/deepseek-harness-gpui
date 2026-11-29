# hero-session-list-visual validation evidence

Lane: `hero-session-list-visual`  
Candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (central `26c6a2164e6d1a6b3c4324738349bd3e89f5338b` integration)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — the central26c6 visual-parity merge fixed several subaspects, but every fleet40 defect surface still has a residual or changed failure at the exact candidate.

## Freshness and runtime serialization

Binary freshness was verified before any launch decision (`logs/binary-verification.log`):

- manifest `candidate_commit`: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `dsh` sha256 matched `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`; size 59,587,392; mtime `2026-11-29T05:19:42.987199+00:00`
- `dsh-gpui` sha256 matched `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`; size 57,649,424; mtime `2026-11-29T05:19:43.028807+00:00`
- verification time: `2026-11-29T05:24:13Z`

Runtime capture was **blocked by serialization**, not by stale binaries. `/tmp/dsh44-runtime-lock` was continuously owned by other lanes during probes from `05:21:30Z` through `05:28:55Z` (`logs/runtime-lock-probes.log`). Because even the seed script starts a `dsh desktop-host` process, this lane launched no `dsh`/`dsh-gpui` process and captured no candidate screenshot rather than violate serialization. The lock was never stolen. `run-runtime.sh`, `capture-runtime.sh`, `seed-host.py`, and `mousemove.py` remain as exact reproduction scripts; `run-runtime.sh` exited 2 before launch and logged the other lane's ownership in `logs/runtime-orchestrator.log`.

The oracle screenshot reference is `screenshots/oracle-reference-workspace-row.png` (1440x900, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`). It shows the oracle blank hero with `Default workspace` and `Standard mode` adjacent in one row, plus a nonblank session row whose resting trailing content is a compact timestamp rather than permanent action buttons.

## Mechanical pass/fail matrix

| Surface | Result at 2675a9d | Evidence |
|---|---:|---|
| Workspace-chip internal composition and metrics (folder/label/chevron, 28px height, 4px gap, 8px padding/radius) | **pass** | Oracle `EmptyHero.tsx:38-60`, `HeroShell.module.css:152-200`; candidate `ui117c/hero.rs:24-79`; extracted in `sources/oracle-workspace-chip.txt` |
| Base Fluent SVG artwork for folder, pin, archive, ellipsis, triangle, agent preset, chevron | **pass** | `logs/icon-comparison.json`: exact SVG string match for all ten scoped glyphs after substituting stroke width 1 |
| Agent-preset seat internal chip geometry/icon | **pass** | Oracle `AgentPresetSeat.module.css:18-62`; candidate `u154a/style.rs:34-47`, `u154a/views.rs:392-421`; exact `agent-preset-outline` SVG match |
| Hero workspace row container metrics | **partial** | flex/2px gap/4px top margin/20+16 padding match, but candidate integration omits oracle `min-width:0` and, critically, does not put the preset in the row (HSLG-001) |
| Agent-preset seat placement beside workspace picker | **fail** | HSLG-001 residual unchanged |
| Compact timestamp algorithm and resting timestamp/pin composition | **static-pass** | Candidate `view.rs:277-298` exactly matches oracle `relative-time.ts:25-35` bucketing; candidate `view.rs:1363-1397` implements oracle `Rows.tsx:650-662` resting time + one passive 14px pin |
| Hover action strip availability/order/context trigger | **fail** | HSLG-002 residual-changed: order is constructed correctly, but GPUI `.hidden()` is `display:none`, while hover only changes `visibility`, so the strip cannot appear; trigger is also 16px instead of the oracle row-effective 14px |
| Activity priority (pending/running before unread completion) | **pass** | Candidate `view.rs:317-386` now matches oracle `Rows.tsx:340-351`; regression test data at candidate `view.rs:3426-3443` covers running+completed |
| Ongoing/running marker artwork and size | **fail** | HSLG-003 residual: candidate still uses 10px `loading-outline`; oracle StateDot ongoing is a 14px track+arc spinner |
| Workspace folder-to-triangle hover replacement | **pass** | Candidate `view.rs:2008-2034` implements replacement behavior |
| Workspace triangle size | **fail** | HSLG-004 residual: candidate 16px; oracle artwork default 14px |
| Session row height and radius | **pass** | Candidate height 32 and `radius::MD` = 12 now match oracle `Rows.module.css:123-126` and `--dsw-radius-md` |
| Session row transparent paint inset / content x-position | **fail** | HSLG-005 residual-mitigated: candidate still substitutes 2px focus-ring compensation for oracle 3px transparent inline border + padding-box model |
| Flat-list first-row spacing | **fail** | HSLG-006 residual unchanged |

## Defects at exact candidate

### HSLG-001 — residual unchanged: agent preset seat remains outside the horizontal hero workspace row (critical)

**Oracle.** `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147` places `WorkspaceChip`, the workspace slot, `conversation.hero.agentPreset`, and options inside one `.heroWorkspaceRow`. `ConversationRoot.module.css:690-700` makes that row flex with 2px gap, `margin-top:4px`, and `padding:0 16px 0 20px`; it also has `min-width:0`. `AgentPresetSeat.module.css:1-2` explicitly says the chip is “beside the workspace picker” and mirrors workspace geometry. The oracle screenshot shows `Default workspace` and `Standard mode` adjacent.

**Candidate.** `rust/apps/dsh-gpui/src/main.rs:19533-19549` closes the workspace row after the picker overlay. Only then, at `main.rs:19550`, `.child(self.agent_preset_seat.clone())` appends the seat as the next child of the outer vertical centered stack, before the composer at `19551`. A correct helper exists at `ui117c/hero.rs:162-194` and accepts `agent_preset`, but the integration does not use it for the seat. The manually integrated row also lacks the helper/oracle's minimum-width behavior.

**Reproduction.** Open a blank hero with agent presets available. Oracle: workspace chip and preset chip are horizontal siblings. Rust candidate: the preset seat is a separate vertically stacked centered child (or disappears below the workspace row), changing vertical rhythm and accessibility order.

### HSLG-002 — residual-changed: resting row is fixed, but hover pin/archive/context actions cannot reveal; More glyph is oversized (critical)

**Oracle.** `Rows.tsx:650-678` renders `.rowResting` (`trailingLabel ?? timeLabel`, trailing slot, at most one passive pinned indicator) and a separate `.rowActions` whose first child is the shared `contextMenu.button`, followed by archive/pin row-action slot content. `Rows.module.css:253-324` hides actions by default and switches them to `inline-flex` on hover/menu-open/keyboard focus while hiding resting content. `.iconButton` is a 24x24 control with -4px margin and its SVG is forced to 14px at `Rows.module.css:439-458`.

**Candidate improvement.** Candidate `view.rs:1363-1397` now implements compact timestamp/pending trailing text and one passive pin at rest. `view.rs:1399-1551` constructs the correct stock ordering: ellipsis context trigger, archive/unarchive, pin/unpin. This fixes the fleet40 observations of permanently visible actions, absent timestamp, absent More trigger, and duplicate resting pin glyphs.

**Remaining failure.** At candidate `view.rs:1409-1414`, the closed action strip is built as `.hidden().group_hover(... visibility=Visible)`. gpui 0.2.2's own `Styled::hidden()` implementation sets `display = Some(Display::None)` (`sources/gpui-0.2.2-hidden-semantics.txt`, docs.rs source lines 199-204). The group-hover refinement writes only `visibility` and never restores `display`; therefore hover hides `.rowResting` but cannot reveal `.rowActions`. Mouse users get neither the timestamp nor the quick actions on hover. The More trigger is additionally `.size(16.0)` at candidate `view.rs:1451`, while the oracle row-effective control SVG is 14px through `.iconButton > svg`.

**Reproduction.** Seed/create a nonblank session, then hover its row. Oracle: timestamp/pin resting content is replaced by More, archive, and pin/unpin controls. Rust candidate: resting content disappears and no replacement controls appear. Right-click can still open the row's separate context menu, but that does not repair the missing hover quick-action strip or trigger.

**fleet40 classification.** Not “stale”; the implementation changed materially. The filed defect is still residual in a narrower but critical form.

### HSLG-003 — residual-mitigated: activity precedence is fixed, running spinner still mismatches StateDot (major)

**Oracle.** `Rows.tsx:294-351` says pending interaction is primary and live activity outranks completion. `StateDot.tsx:50-66` renders `ongoing` at a default 14px as a two-circle SVG track/arc; `StateDot.module.css:34-66` animates rotation and stroke-dash over 1.5s. Solid states have a 10px layout dot with a 6px core (`StateDot.module.css:1-15`).

**Candidate.** `view.rs:317-386` now matches the oracle precedence: pending first, then running, then subagents, then unread completion. Candidate `activity_of` at `view.rs:2998-3012` likewise puts pending/running before completed/failed. This part of fleet40 HSLG-003 is fixed.

The running glyph at `view.rs:3023-3047` remains the generic `loading-outline` SVG at `.size(px(10.0))` with simple whole-glyph rotation. That asset is a single open circular arc, not the oracle's 14px track-plus-arc StateDot. Non-running states at `view.rs:3052-3058` are bare 6px circles without the StateDot 10px layout shell; because the parent slot is fixed at 16x20 the visual core alignment is mostly equivalent, but the running mismatch is direct and visually significant.

**Reproduction.** Put a session in running+completed/unread state. The state selection is now correct, but compare the marker shape/size: oracle shows a quiet 14px ring track with animated arc; Rust shows a smaller 10px open loading glyph.

### HSLG-004 — residual unchanged: workspace expand triangle is 16px instead of 14px (minor)

**Oracle.** `Rows.tsx:228-233` renders `IconTriangleRightFillRegular` without an explicit size; `icons/artwork.ts:42` defines that glyph's default size as 14.

**Candidate.** `view.rs:2025-2031` renders the same exact SVG asset but `.size(px(16.0))`.

**Reproduction.** Hover a workspace/project row in grouped mode. The replacement triangle is oversized by 2px, disturbing the 16x20 leading slot alignment.

### HSLG-005 — residual-mitigated: radius fixed, transparent paint-inset geometry still wrong (major)

**Oracle.** `Rows.module.css:1-11` applies `border-radius: var(--dsw-radius-md)` (12px), `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, base padding `0 8px`, and start padding `row-padding - paint-inset + indent`. `SidebarRoot.module.css:9-13` sets row padding 12px and paint inset 3px. Thus row paint starts 3px inside the outer inline edge, while content starts at the same 12px visual grid position.

**Candidate.** The radius portion is fixed: `view.rs:1323` uses `radius::MD`, and `ui-core/layout/metrics.rs:4-8` defines MD as 12. The inset portion remains wrong: `view.rs:1325-1328` computes left padding as `ROW_PADDING - view_ring_inset() + indent`, and `view.rs:3140-3144` makes that inset the 2px focus ring width. There is no transparent 3px inline border/background-clip model. Consequently content begins 2px too far left and row paint begins 3px too far outward relative to the oracle.

**Reproduction.** Select a session row and compare the rounded fill edge and leading status/title x-position with oracle. Radius is now correct; fill/content alignment remains shifted.

### HSLG-006 — residual unchanged: first flat-list row still receives a 2px top margin (minor)

**Oracle.** `WorkspaceBrowser.module.css:396-400` uses sibling selectors (`.flatList > * + *`, etc.), so the 2px margin exists only between rows, never before the first flat row.

**Candidate.** Every session row carries unconditional `.mt(px(ROW_GAP))` at `view.rs:1322`, and flat mode inserts rows directly in `view.rs:2759-2783` without suppressing it for index 0.

**Reproduction.** Switch workspace ordering to Flat with at least one session. Oracle's first row starts flush at the list top; Rust's first row starts 2px lower.

## Artifact index

- `sources/` — exact line-numbered candidate (`git show 2675a9d:...`) and oracle excerpts used above.
- `logs/icon-comparison.json` — mechanical exact-SVG comparison generated by `compare-icons.py`.
- `logs/binary-verification.log` — manifest and observed sha256/mtime/size.
- `logs/runtime-lock-probes.log`, `logs/runtime-orchestrator.log` — serialization evidence; no runtime process was launched.
- `screenshots/oracle-reference-workspace-row.png` — oracle visual reference.
- `extract-static.sh`, `compare-icons.py`, `run-runtime.sh`, `capture-runtime.sh`, `seed-host.py`, `mousemove.py` — reproducible evidence scripts.
- `commands.log` — command families and constraint statement.

No product source was edited; no branch was switched; no commit/push/PR occurred; no cargo build/test or dependency install was run. No temporary runtime state was created by this lane because the serialized process launch never began.
