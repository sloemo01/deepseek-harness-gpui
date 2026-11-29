# hero-session-list-visual validation evidence

Lane: `hero-session-list-visual`  
Candidate validated: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central `028c2cb85` integration)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — all six fleet44 defect surfaces remain residual at the exact candidate. The central028 integration did not change `ui-workspace` or the relevant agent-preset code, and its `main.rs` changes did not repair hero preset placement.

## Freshness, provenance, and runtime serialization

Binary freshness was verified before any launch attempt (`logs/binary-verification.log`):

- manifest `candidate_commit`: `94dca89161d346718661593dcac0d0b06be36273`
- manifest `built_at`: `2026-11-29T06:01:22.763363+00:00`
- `dsh` sha256 matched `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`; size 59,586,688
- `dsh-gpui` sha256 matched `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`; size 58,362,464
- verification time: approximately `2026-11-29T06:03:31Z`

Runtime capture used the mandated `/tmp/dsh45-runtime-lock` protocol and was **blocked by continuous external ownership**. Probes from `2026-11-29T06:02:00Z` through `2026-11-29T06:09:47Z` are in `logs/runtime-lock-probes.log`; an atomic `mkdir` acquisition loop ran for 180 seconds but never won the lock. Because seeding itself starts a Host, this lane launched zero `dsh`/`dsh-gpui` processes, captured no candidate screenshot, stole no lock, and killed no foreign process. `logs/runtime-orchestrator.log` and `logs/runtime-capture.log` are therefore intentionally absent. The exact reproduction scripts are `run-runtime.sh`, `capture-runtime.sh`, `seed-host.py`, and `mousemove.py`.

Static inspection used only `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` for candidate source. The oracle working tree was read-only and remained at the oracle commit above. `logs/relevant-diffstat.log` is important provenance: from fleet44 candidate `2675a9da...` to this exact candidate, `rust/crates/client/ui-workspace/src/units/u165c/view.rs`, `ui-agent-preset`, and the scoped SVG assets are byte-for-byte unchanged; only `main.rs` and core metrics changed among the relevant files, and the `main.rs` hero placement defect remains visible line-for-line in the new integration.

The oracle screenshot reference is `screenshots/oracle-reference-workspace-row.png` (1440x900, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`). It shows the oracle blank hero with `Default workspace` and `Standard mode` adjacent in one horizontal row, and a nonblank session row whose resting trailing content is a compact timestamp rather than permanent action buttons.

## Mechanical pass/fail matrix

| Surface | Result at 94dca89 | Evidence |
|---|---:|---|
| Workspace-chip internal composition and metrics (folder/label/chevron, 28px height, 4px gap, 8px padding, 8px radius) | **pass** | Oracle `EmptyHero.tsx:55-59`, `HeroShell.module.css:152-167`; candidate `u117c/hero.rs:36-78`; exact excerpts in `sources/` |
| Base scoped SVG artwork for folder, pin, archive, ellipsis, triangle, agent preset, chevron | **pass** | `logs/icon-comparison.json`: exact SVG string match for all ten scoped glyphs |
| Agent-preset seat internal chip geometry/icon | **pass** | Oracle `AgentPresetSeat.module.css:18-62`; candidate `u154a/style.rs:34-47`, `u154a/views.rs:392-421`; exact `agent-preset-outline` SVG match |
| Hero workspace row container metrics | **partial/fail** | integrated row has flex/2px gap/4px top margin/20+16 padding, but omits oracle `min-width:0`; placement remains fail HSLG-001 |
| Agent-preset placement beside workspace picker | **fail** | HSLG-001 residual |
| Compact timestamp algorithm and resting timestamp/pin composition | **static-pass** | Candidate `view.rs:277-298` matches oracle `relative-time` bucketing; `view.rs:1363-1397` implements one resting compact label plus at most one passive 14px pin |
| Hover action strip availability/order/context trigger | **fail** | HSLG-002 residual: correct construction order is unreachable on hover because `display:none` is not undone; More is 16px rather than row-effective 14px |
| Activity priority (pending/running before unread completion) | **pass** | Candidate `view.rs:317-386` and `activity_of` at `view.rs:2998-3012` preserve the oracle precedence fixed in the previous wave |
| Ongoing/running marker artwork and size | **fail** | HSLG-003 residual: 10px `loading-outline`, not oracle StateDot 14px track+arc |
| Workspace folder-to-triangle hover replacement | **pass** | Candidate `view.rs:2008-2034` implements replacement behavior |
| Workspace triangle size | **fail** | HSLG-004 residual: candidate 16px; oracle default/effective 14px |
| Session row height/radius | **pass** | Candidate height 32 and `radius::MD`; candidate `ui-core/layout/metrics.rs:7` defines MD as 12, matching oracle `--dsw-radius-md` |
| Session row transparent paint inset / content x-position | **fail** | HSLG-005 residual: 2px focus-ring compensation is still substituted for oracle 3px transparent border + padding-box geometry |
| Flat-list first-row spacing | **fail** | HSLG-006 residual: every row has unconditional 2px top margin; oracle applies 2px only to sibling rows |

## Defects at exact candidate

### HSLG-001 — residual: agent preset seat remains outside the horizontal hero workspace row (critical)

**Oracle.** `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147` places `WorkspaceChip`, the workspace slot, `conversation.hero.agentPreset`, and options inside one `.heroWorkspaceRow`. `ConversationRoot.module.css:690-700` makes that row flex with 2px gap, `min-width:0`, `margin-top:4px`, and `padding:0 16px 0 20px`. `AgentPresetSeat.module.css:1-2` explicitly describes the chip as “beside the workspace picker” and mirroring workspace geometry. The oracle screenshot shows `Default workspace` and `Standard mode` adjacent.

**Candidate.** `rust/apps/dsh-gpui/src/main.rs:19699-19715` closes the workspace row after the picker overlay. At `main.rs:19716`, `.child(self.agent_preset_seat.clone())` appends the seat as the next child of the outer centered vertical stack, before the composer at `19717`. The row itself lacks the oracle/helper minimum-width behavior. A composition helper exists at `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194` and accepts `agent_preset`, but the integration does not use it. (Separately, the helper's executable constants at `u117c/styles.rs:124-127` are not the oracle row values; because the helper is unused this is recorded as integration risk, not an additional user-visible defect.)

**Reproduction.** Open a blank hero with agent presets available. Oracle: workspace chip and preset chip are horizontal siblings. Rust candidate: the preset seat is a separate vertically stacked centered child, changing horizontal relationship, vertical rhythm, and accessibility order.

**fleet44 classification:** residual unchanged. The exact defective placement remains; `main.rs` changed elsewhere but not at the defect.

### HSLG-002 — residual: resting row is fixed, but hover pin/archive/context actions cannot reveal; More glyph is oversized (critical)

**Oracle.** `Rows.tsx:650-678` renders `.rowResting` (`trailingLabel ?? timeLabel`, trailing slot, at most one passive pinned indicator) and a separate `.rowActions` whose first child is the shared context-menu button, followed by archive/pin row actions. `Rows.module.css:253-324` hides actions by default and switches them to `inline-flex` on hover/menu-open/keyboard focus while hiding resting content. `.iconButton` is a 24x24 control with -4px margin and its SVG is forced to 14px at `Rows.module.css:439-458`.

**Candidate improvement retained.** Candidate `view.rs:1363-1397` implements compact timestamp/pending trailing text and one passive pin at rest. `view.rs:1399-1551` constructs the correct stock ordering: ellipsis context trigger, archive/unarchive, pin/unpin. Those fleet40/fleet44 improvements remain fixed.

**Remaining failure.** At candidate `view.rs:1409-1414`, the closed action strip is built as `.hidden().group_hover(... visibility=Visible)`. The lockfile pins gpui 0.2.2; gpui's `Styled::hidden()` sets `display = Some(Display::None)` (`sources/gpui-0.2.2-hidden-semantics.txt`, docs.rs source lines 199-204). The group-hover refinement writes only `visibility` and never restores `display`; therefore hover hides `.rowResting` but cannot reveal `.rowActions`. Mouse users get neither the timestamp nor quick actions on hover. The More trigger is additionally `.size(16.0)` at candidate `view.rs:1451`, while the oracle row-effective control SVG is 14px through `.iconButton > svg`.

**Reproduction.** Seed/create a nonblank session, then hover its row. Oracle: timestamp/pin resting content is replaced by More, archive, and pin/unpin controls. Rust candidate: resting content disappears and no replacement controls appear. Right-click/menu behavior elsewhere does not repair the missing hover quick-action strip.

**fleet44 classification:** residual unchanged. The relevant `ui-workspace` file is byte-for-byte unchanged from the fleet44 candidate.

### HSLG-003 — residual: activity precedence is fixed, running spinner still mismatches StateDot (major)

**Oracle.** `Rows.tsx:294-351` makes pending interaction primary and live activity outrank completion. `StateDot.tsx:50-66` renders `ongoing` at default 14px as a two-circle SVG track/arc; `StateDot.module.css:34-66` animates rotation and stroke-dash over 1.5s. Solid states have a 10px layout dot with a 6px core (`StateDot.module.css:1-15`).

**Candidate.** `view.rs:317-386` and `activity_of` at `view.rs:2998-3012` still match oracle precedence. That aspect remains fixed. However the running glyph at `view.rs:3023-3047` remains the generic `loading-outline` SVG at `.size(px(10.0))` with simple whole-glyph rotation. That asset is a single open circular arc, not the oracle's 14px track-plus-arc StateDot. Non-running states at `view.rs:3052-3058` are bare 6px circles without the StateDot 10px layout shell; because the parent slot is fixed at 16x20, most core alignment is equivalent, but the running mismatch is direct and visually significant.

**Reproduction.** Put a session in running+completed/unread state. State selection is correct, but compare marker shape/size: oracle shows a quiet 14px ring track with animated arc; Rust shows a smaller 10px open loading glyph.

**fleet44 classification:** residual unchanged.

### HSLG-004 — residual: workspace expand triangle is 16px instead of 14px (minor)

**Oracle.** `Rows.tsx:228-233` renders `IconTriangleRightFillRegular` without an explicit size; `icons/artwork.ts:42` defines that glyph's default size as 14.

**Candidate.** `view.rs:2025-2031` renders the same exact SVG asset but `.size(px(16.0))`.

**Reproduction.** Hover a workspace/project row in grouped mode. The replacement triangle is oversized by 2px, disturbing the 16x20 leading slot alignment.

**fleet44 classification:** residual unchanged.

### HSLG-005 — residual: radius fixed, transparent paint-inset geometry still wrong (major)

**Oracle.** `Rows.module.css:1-11` applies `border-radius: var(--dsw-radius-md)` (12px), `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, base padding `0 8px`, and start padding `row-padding - paint-inset + indent`. `SidebarRoot.module.css:11-13` sets row padding 12px and paint inset 3px. Thus row paint starts 3px inside the outer inline edge while content starts at the same 12px visual grid position.

**Candidate.** Radius remains fixed: `view.rs:1323` uses `radius::MD`, and `ui-core/layout/metrics.rs:7` defines MD as 12. The inset portion remains wrong: `view.rs:1325-1328` computes left padding as `ROW_PADDING - view_ring_inset() + indent`; `view.rs:3140-3144` makes that inset the focus-ring width; `ui-core/layout/metrics.rs:53` defines that width as 2px. There is no transparent 3px inline border/background-clip model. Consequently content begins 2px too far left and row paint begins 3px too far outward relative to oracle.

**Reproduction.** Select a session row and compare the rounded fill edge and leading status/title x-position with oracle. Radius is correct; fill/content alignment remains shifted.

**fleet44 classification:** residual unchanged.

### HSLG-006 — residual: first flat-list row still receives a 2px top margin (minor)

**Oracle.** `WorkspaceBrowser.module.css:396-400` uses sibling selectors (`.flatList > * + *`, etc.), so the 2px margin exists only between rows, never before the first flat row.

**Candidate.** Every session row carries unconditional `.mt(px(ROW_GAP))` at `view.rs:1322`; flat mode inserts rows directly in `view.rs:2759-2784` without index-aware suppression (`logs/static-checks.json` confirms no enumeration/suppression in the flat loop).

**Reproduction.** Switch workspace ordering to Flat with at least one session. Oracle's first row starts flush at the list top; Rust's first row starts 2px lower.

**fleet44 classification:** residual unchanged.

## Artifact index

- `sources/` — exact line-numbered candidate (`git show 94dca89:...`) and oracle excerpts used above.
- `logs/icon-comparison.json` — mechanical exact-SVG comparison generated by `compare-icons.py`.
- `logs/static-checks.json` — machine-readable candidate pattern checks.
- `logs/relevant-diffstat.log` — proof the workspace/preset/icon files did not change from fleet44 candidate to this candidate.
- `logs/binary-verification.log` — manifest and observed sha256/mtime/size.
- `logs/runtime-lock-probes.log` and any `runtime-*.log` — serialization/runtime evidence.
- `screenshots/oracle-reference-workspace-row.png` — oracle visual reference.
- `run-runtime.sh`, `capture-runtime.sh`, `seed-host.py`, `mousemove.py`, `compare-icons.py` — reproducible evidence scripts.
- `commands.log` — command families and constraint statement.

No product source was edited; no branch was switched; no commit/push/PR occurred; no cargo build/test or dependency install was run.
