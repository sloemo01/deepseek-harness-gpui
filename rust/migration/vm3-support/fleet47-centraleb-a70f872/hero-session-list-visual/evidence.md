# hero-session-list-visual evidence — fleet47 centraleb a70f872

Lane: `hero-session-list-visual`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Integrated central merge under validation: `eb495ec3979117df7d370d80f43a2c73436b5b92`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation mode: exact-commit static/mechanical comparison plus a serialized fresh-binary runtime attempt.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`
- Manifest candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (matches exactly)
- Manifest built at: `2026-11-29T06:54:46.166035+00:00`
- Verified `dsh` sha256: `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`
- Verified `dsh-gpui` sha256: `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`
- Verification log: `logs/binary-verification.log`; manifest copy: `logs/build-manifest.json`
- Runtime driver: `runtime_validate.py`; it uses only `/tmp/dsh47-runtime-lock` mkdir ownership and never steals an existing lock. Runtime actions are in `logs/runtime-actions.jsonl`; final runtime status is in `logs/runtime-results.json`.
- Final lane runtime outcome: `blocked-lock`; acquisition window `2026-11-29T07:00:22.584949Z` through `2026-11-29T07:08:22.893670Z`; zero dsh/dsh-gpui processes launched by this lane; no lock was stolen. The lock owners observed are enumerated in `logs/runtime-actions.jsonl`.

## Oracle reference screenshot

`screenshots/oracle-reference-workspace-row.png`, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`, 1440x900. The oracle image shows the workspace chip and `Standard mode` preset seat adjacent in one horizontal row above the composer, and a nonblank session row with a compact trailing timestamp.

## Supplemental exact-candidate runtime screenshots

The lane-independent serialized fleet47 lane `workspace-relaunch-autoselect` captured exact candidate `a70f8725` with the same fresh `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d` (binary built `2026-11-29T06:54:46.166035+00:00`, launched `2026-11-29T07:04:14.778547Z`). Two screenshots are copied here only as corroborating visual evidence, with provenance in `logs/corroborating-runtime-provenance.json`:

- `screenshots/corroborating-candidate-hero-070415.png`, captured `2026-11-29T07:04:15.559938Z`: blank hero shows the workspace chip in the hero row and no adjacent preset seat in that row.
- `screenshots/corroborating-candidate-nonblank-row-070423.png`, captured `2026-11-29T07:04:23.607352Z`: nonblank selected session row in the left sidebar.

These screenshots do not replace this lane's own runtime attempt; they corroborate the exact-commit static composition findings.

## Mechanical exact-commit comparison

Important blob identity result (`logs/static-checks.json`):

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs` is byte-identical between fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` and exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (blob `1c6af49da97a1eebf022db066718c9c356fcc1d7`).
- `rust/crates/client/ui-core/src/layout/metrics.rs` and `rust/crates/client/ui-conversation/src/units/u117c/hero.rs` are also unchanged.
- `rust/apps/dsh-gpui/src/main.rs` changed overall, but the normalized hero placement chain is byte-identical to fleet45 (`logs/hero-placement-normalized-equal.txt` says `equal=True`).

Ten relevant scoped SVG assets are exact byte matches with oracle artwork (`logs/icon-comparison.json`): folder-close, folder-open, pin-fill, pin-outline, archive-outline, unarchive-outline, ellipsis-outline, triangle-right-fill, agent-preset-outline, chevron-down-outline.

## Defects

### HSLG-001 — residual unchanged, critical: agent preset seat remains outside the horizontal hero workspace row

Oracle:

- `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147` composes `<WorkspaceChip>`, the workspace slot, `conversation.hero.agentPreset`, and options inside one `css.heroWorkspaceRow`.
- `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700` makes that row flex, centered, gap 2, min-width 0, margin-top 4, padding `0 16px 0 20px`.
- `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-2` explicitly says the chip is beside the workspace picker so both read as one row.

Candidate:

- `rust/apps/dsh-gpui/src/main.rs:19855-19871` builds the row with only `workspace_chip` and the picker overlay.
- `rust/apps/dsh-gpui/src/main.rs:19872` appends `self.agent_preset_seat` as the next vertical child of the outer hero stack, after the row has closed.
- `rust/apps/dsh-gpui/src/main.rs:19873` then appends the composer.
- `rust/apps/dsh-gpui/src/main.rs` never calls `render_hero_workspace_row` even though `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194` now accepts an `agent_preset` parameter.
- The integrated row also lacks the oracle's min-width-zero behavior (`logs/static-checks.json`).

Reproduction: open a blank hero with presets available. Oracle places `Default workspace` and `Standard mode` beside each other; candidate places the preset seat on a separate vertical stack line before the composer.

Classification: fleet45 overlap `residual-unchanged`; the normalized candidate chain is byte-identical to fleet45.

### HSLG-002 — residual unchanged, critical: hover action strip cannot reveal; context trigger is oversized

Oracle:

- `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678` renders resting time/pin and a separate action strip containing the shared context-menu trigger plus quick actions.
- `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-324` hides `.rowActions` with `display:none` at rest but crucially restores `display:inline-flex` on hover/menu-open/keyboard focus; resting content is hidden at the same time.
- `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458` makes `.iconButton` a 24px compensated target whose direct SVG is 14x14.

Candidate:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1363-1397` implements resting compact time plus one passive 14px pin.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1402-1415` applies `.hidden()` to actions, and its group-hover refinement only writes `style.visibility = Some(Visibility::Visible)`.
- `sources/gpui-0.2.2-hidden-semantics.txt` quotes gpui 0.2.2: `.hidden()` sets `Display::None`. Because the hover override never restores display, the strip remains non-rendered.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1451` renders the ellipsis at 16px, not the oracle row-effective 14px.

Reproduction: hover a nonblank session row. Oracle replaces timestamp/pin with More/archive/pin controls; candidate hides the resting content but cannot reveal the action strip.

Classification: fleet45 overlap `residual-unchanged`; `view.rs` is byte-identical.

### HSLG-003 — residual unchanged, major: running marker is the wrong spinner geometry/artwork

Oracle:

- `packages/client/ui-workspace/src/client/rows/Rows.tsx:294-351` keeps pending/running ahead of unread completion.
- `packages/client/ui-primitives/src/StateDot.tsx:36-77` defaults ongoing state to a 14px SVG with track and arc circles.
- `packages/client/ui-primitives/src/StateDot.module.css:34-83` animates a quiet full ring plus breathing arc over one 1.5s period.

Candidate:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:317-386` preserves the correct precedence.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3023-3047` renders running as a 10px `loading-outline` glyph rotating as a whole.

Reproduction: put a session in running state and compare the leading marker with oracle. Candidate shows a small loading icon rather than the 14px StateDot track-plus-arc spinner.

Classification: fleet45 overlap `residual-unchanged`; `view.rs` is byte-identical.

### HSLG-004 — residual unchanged, minor: workspace expand triangle is 16px instead of 14px

Oracle:

- `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233` swaps folder artwork for `IconTriangleRightFillRegular` on hover.
- `packages/client/ui-primitives/src/icons/artwork.ts:42` gives `triangle-right-fill` default size 14.

Candidate:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2033` implements the folder-to-triangle replacement but sets `.size(px(16.0))` at lines 2026-2029.

Reproduction: hover a workspace/project row in grouped mode; the replacement triangle is oversized by 2px.

Classification: fleet45 overlap `residual-unchanged`; `view.rs` is byte-identical.

### HSLG-005 — residual unchanged, major: row paint inset/content x geometry uses 2px focus-ring compensation instead of oracle 3px transparent border/padding-box model

Oracle:

- `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16` applies `border-inline: var(--dsh-sidebar-paint-inset) solid transparent`, `background-clip: padding-box`, `box-sizing: border-box`, and `padding-inline-start: row-padding - paint-inset + indent`.
- `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13` sets `--dsh-sidebar-paint-inset: 3px`.

Candidate:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1322-1328` uses `sidebar::ROW_PADDING - view_ring_inset() + indent` for row left padding.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3140-3144` defines `view_ring_inset()` as focus ring width.
- `rust/crates/client/ui-core/src/layout/metrics.rs:51-54` makes that width 2px, while the same metrics file carries the oracle sidebar paint inset as 3px at lines 61-69.

Reproduction: select or hover a session row and compare fill edge/content x-position with oracle. Candidate fill begins too far outward and content too far left because it models the 3px paint inset as a 2px focus-ring compensation and lacks the transparent border/padding-box paint model.

Classification: fleet45 overlap `residual-unchanged`; `view.rs` and `metrics.rs` are byte-identical.

### HSLG-006 — residual unchanged, minor: first flat-list session row still receives unconditional top margin

Oracle:

- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400` uses sibling selectors (`.flatList > * + *` etc.), so only adjacent following rows receive 2px margin-top.

Candidate:

- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1322` gives every session row `.mt(px(ROW_GAP))`.
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2759-2784` renders flat rows in a plain loop with no first-row suppression.

Reproduction: switch ordering to Flat with at least one session; the first row starts 2px lower than oracle.

Classification: fleet45 overlap `residual-unchanged`; `view.rs` is byte-identical.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| Workspace chip internal metrics/icons | pass | `hero.rs:24-80` matches oracle `HeroShell.module.css:152-200`: 28px high, 4px gap, max 360, 8px x padding, 8px radius, folder 16, chevron 12, ellipsized label |
| Base scoped SVG artwork | pass | 10/10 exact SVG matches in `logs/icon-comparison.json` |
| Agent preset seat internal metrics/icon | pass | `u154a/style.rs:33-47` and `u154a/views.rs:392-421` mirror oracle 54px minimum/240 max/28 high/8 x padding/4 gap/13px text/16 icon/14 chevron |
| Hero workspace row metrics | partial/fail HSLG-001 | gap/margin/padding are inline-correct, but min-width-zero is absent and composition is wrong |
| Agent preset placement | fail HSLG-001 | preset is a separate vertical child, not inside the row |
| Resting timestamp/pin | static-pass | compact timestamp and one 14px passive pin at `view.rs:1363-1397` |
| Hover actions/context trigger | fail HSLG-002 | display-none cannot be undone by visibility-only hover; ellipsis 16px |
| Activity precedence | pass | pending/running/subagents outrank unread at `view.rs:317-386` |
| Ongoing spinner geometry | fail HSLG-003 | 10px loading-outline rather than 14px StateDot track/arc |
| Triangle replacement behavior | pass | folder hides and triangle appears on hover at `view.rs:2001-2033` |
| Triangle size | fail HSLG-004 | 16px vs oracle 14px |
| Session row height/radius | pass | row height 32 and radius MD=12 (`view.rs:1319-1324`, `metrics.rs:3-12`) |
| Paint inset/content x geometry | fail HSLG-005 | 2px ring compensation instead of oracle 3px transparent border/padding-box model |
| Flat first row spacing | fail HSLG-006 | unconditional top margin on every row |

## Constraints compliance

No product source was edited; no branch was switched; no commit/push/PR was made; no cargo build, broad tests, dependency installation, or extra worktree was used. Temporary runtime state is confined to `/tmp/dsh47-hero-session-list-visual-runtime` and removed by the runtime driver. Artifacts contain only screenshots, logs, JSON, scripts, and small source excerpts.
