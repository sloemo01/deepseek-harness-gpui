# hero-session-list-visual validation — central 43a8b50

Lane: `hero-session-list-visual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Oracle: TypeScript tree `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Verdict: **FAIL — 7 counted visual-parity defects**  
Generated: `2026-11-29T09:36:12.004859Z`

## Binary/runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and `built_at` `2026-11-29T09:24:01.185045+00:00`.
- Preflight (`logs/runtime-preflight.json`, started `2026-11-29T09:27:42.092504Z`) verified `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58126752`, mtime match; and `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59335840`, mtime match.
- Exact-binary smoke: `dsh-gpui` was launched after hash verification; backend-ready output is in `logs/manual-initial-launch.log`. The process start was observed in the 01:24 local minute and the log mtime is `2026-11-29T01:24:50-0800`; `screenshots/manual-initial-preview-notice.png` was taken at `2026-11-29T01:25:35-0800` (`2026-11-29T09:25:35Z`). That smoke used default user state and is not counted as controlled proof.
- Controlled seeded runtime status: **blocked-lock-contention**. The validation driver preverified the manifest, then waited fairly for `/tmp/dsh51-runtime-lock` from `2026-11-29T09:27:42Z` until timeout at `2026-11-29T09:35:42Z`; it did not steal a foreign lock. First-wait observations are in `logs/runtime-actions-first-wait.jsonl`; a second fair wait beginning `2026-11-29T09:38:44Z` also never acquired and was terminated before launching any product process because foreign lanes continuously owned the lock (`logs/runtime-actions.jsonl`, summary `logs/runtime-lock-summary.json`). If no controlled screenshots are present, hover/visual runtime claims in this report rest on exact-source mechanics plus the oracle reference, not stale runtime output.

## Oracle reference

`screenshots/oracle-reference-workspace-row.png` shows the oracle baseline: hero workspace chip and `Standard mode` preset seat adjacent in one row; workspace hover replacing the folder with a triangle; workspace context/new-session actions; compact resting session timestamp. Oracle head is unchanged at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; provenance and screenshot sha256 are recorded in `logs/oracle-provenance.json`.

## Mechanical pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| Workspace-chip internal composition and metrics (folder/label/chevron, 28px height, 4px gap, 8px padding, 8px radius) | **pass** | oracle EmptyHero.tsx:38-60 and HeroShell.module.css:152-200; candidate ui-conversation/u117c/hero.rs:24-80 |
| Base scoped SVG artwork for folder, pin, archive, ellipsis, triangle, agent preset, chevron | **pass** | logs/icon-comparison.json: ten regular-weight SVG strings exactly match oracle ICON_ARTWORK at strokeWidth 1 |
| Agent-preset seat resting chip geometry/icon/chevron | **static-pass** | oracle AgentPresetSeat.module.css:18-62; candidate u154a/style.rs:33-47 and views.rs:474-503 |
| Hero workspace row gap/margins/padding | **partial/fail** | candidate row has flex/2px/4px/20+16 padding at main.rs:19733-19741 but no min-width:0; placement defect HSLG-001 remains |
| Agent-preset placement beside workspace picker | **fail** | HSLG-001; oracle ConversationContent.tsx:123-147 versus candidate main.rs:19732-19749 |
| Compact timestamp bucketing | **pass** | oracle relative-time.ts:25-36; candidate ui-workspace/u165c/view.rs:273-294 |
| Resting timestamp plus one passive pin | **pass** | oracle Rows.tsx:650-662 and Rows.module.css:219-236; candidate view.rs:1347-1381 |
| Session-row hover quick-action reveal and context trigger | **fail** | HSLG-002; candidate view.rs:1386-1435 uses unreachable display:none plus visibility-only hover and a 16px ellipsis |
| Activity priority (pending/running before unread completion) | **pass** | oracle Rows.tsx:294-351; candidate view.rs:2980-2994 |
| Running/ongoing marker artwork and size | **fail** | HSLG-003; candidate view.rs:3005-3029 is 10px loading-outline instead of 14px StateDot track-plus-arc |
| Workspace folder-to-triangle hover replacement | **fail, worsened since fleet45** | HSLG-004; candidate view.rs:1989-2013 hides folder but triangle itself remains display:none and is 16px |
| Workspace-row hover actions/context trigger | **fail, post-fleet45 regression remains** | HSLG-007; candidate view.rs:2038-2083 |
| Session row height/radius | **pass** | candidate ROW_HEIGHT=32 at view.rs:245 and radius::MD=12 at metrics.rs:7, matching oracle |
| Transparent paint inset/content x-position | **fail** | HSLG-005; candidate uses 2px focus-ring compensation, never uses PAINT_INSET=3 in view.rs |
| Flat-list first-row spacing | **fail** | HSLG-006; unconditional mt(ROW_GAP) at view.rs:1306 and flat loop view.rs:2755-2764 |

## Defects at exact candidate

### HSLG-001 — residual-unchanged, critical: Agent preset seat remains outside the horizontal hero workspace row; the row also lacks min-width:0.

Surface: hero row/preset seat

Oracle refs:
  - `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147`
  - `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700`
  - `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-2`

Candidate refs:
  - `rust/apps/dsh-gpui/src/main.rs:19732-19749`
  - `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:162-194`
  - `rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127`

Reproduction: Open a blank hero with presets available. Oracle renders Default workspace and Standard mode as adjacent children of one .heroWorkspaceRow; candidate closes the row after the workspace picker and appends agent_preset_seat as the next vertical-stack child before the composer.

Candidate verification: The exact row-to-composer chain is byte-identical to fleet50 even though main.rs changed elsewhere (logs/static-checks.json hero.row_to_composer_chain_exactly_equal_to_fleet50=true).

### HSLG-002 — residual-unchanged, critical: Session row quick actions are initialized display:none and hover only writes visibility, so they cannot reveal; More remains 16px rather than row-effective 14px.

Surface: session row hover actions/context trigger

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678`
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-324`
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1347-1435`
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1588-1600`

Reproduction: Hover a nonblank session row. Oracle replaces timestamp/pin with More/archive/pin controls; candidate hides resting content but cannot reveal the replacement strip. Right-click menu construction exists but does not repair hover quick actions.

Candidate verification: ui-workspace view.rs blob is unchanged since fleet50; gpui 0.2.2 .hidden() sets Display::None (sources/gpui-0.2.2-hidden-semantics.txt).

### HSLG-003 — residual-unchanged, major: Running/ongoing marker is a 10px generic loading-outline spinner instead of the oracle 14px StateDot track-plus-arc artwork; precedence itself passes.

Surface: activity/status glyph

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/Rows.tsx:294-351`
  - `packages/client/ui-primitives/src/StateDot.tsx:36-77`
  - `packages/client/ui-primitives/src/StateDot.module.css:34-83`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2980-3041`

Reproduction: Put a session in running state and compare the leading marker. Candidate rotates a 10px loading-outline glyph; oracle uses a 14px quiet ring with track and breathing arc over 1.5s.

Candidate verification: Exact candidate activity precedence lines remain pending 2981, running 2983, completed 2985; rendering mismatch is lines 3015-3016.

### HSLG-004 — residual-worsened-since-fleet45, major: Workspace triangle remains 16px and now cannot appear at all on hover because the triangle is display:none with only visibility restored.

Surface: workspace expand/collapse glyph

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233`
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162`
  - `packages/client/ui-primitives/src/icons/artwork.ts:42`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1989-2013`

Reproduction: Hover a workspace/project row in grouped mode. Oracle hides folder and reveals a 14px triangle; candidate hides folder but leaves the triangle display:none, so the leading slot goes blank. If display were repaired it would still be oversized at 16px.

Candidate verification: logs/ui-workspace-view-fleet45-to-candidate.diff shows removal of durable hovered_workspace_row behavior and replacement with the unreachable group-hover visibility refinement.

### HSLG-005 — residual-unchanged, major: Transparent paint-inset geometry remains wrong: candidate compensates by the 2px focus ring rather than oracle 3px transparent inline border plus padding-box paint.

Surface: session row selection paint geometry

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`
  - `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-18`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1312`
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3122-3126`
  - `rust/crates/client/ui-core/src/layout/metrics.rs:61-69`

Reproduction: Select a session row and compare fill edge and leading status/title x-position with oracle. Radius/height are correct, but paint begins too far outward and content too far left.

Candidate verification: static checks: PAINT_INSET=3.0 exists in metrics but paint_inset_used_in_view=false; left padding subtracts view_ring_inset() (2.0).

### HSLG-006 — residual-unchanged, minor: First flat-list session row still receives an unconditional 2px top margin instead of sibling-only spacing.

Surface: flat list first-row spacing

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1306`
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2741-2765`

Reproduction: Switch ordering to Flat with at least one session. Oracle first row starts flush because margin is only on sibling rows; candidate first row starts 2px lower.

Candidate verification: flat_loop_has_index_or_first_suppression=false in logs/static-checks.json.

### HSLG-007 — residual-new-since-fleet45, critical: Workspace/project hover actions still cannot render: the action strip is display:none with only visibility changed on hover; the workspace More glyph is 16px rather than row-effective 14px.

Surface: workspace row hover actions/context trigger

Oracle refs:
  - `packages/client/ui-workspace/src/client/rows/Rows.tsx:237-258`
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-275`
  - `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`

Candidate refs:
  - `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2035-2083`

Reproduction: Hover a workspace/project row. Oracle shows More then New Session quick actions; candidate cannot reveal them. Right-click menu construction at view.rs:1958-1968 does not restore hover quick actions.

Candidate verification: This regression was introduced after fleet45 and remains byte-identical to fleet50 in ui-workspace view.rs.

## Additional non-counted observation

Preset-seat introduce cue remains mechanically incomplete: oracle AgentPresetSeat.module.css:64-83 animates opacity plus scale(0.5→1), while candidate u154a/views.rs:463-470 applies only opacity(t). Not counted because the oracle reference is a resting screenshot, but it is a visual-parity follow-up risk.

## Artifact index

- `result.json` — machine-readable verdict, classifications, runtime freshness, and matrix.
- `defects.json`, `pass-fail-matrix.json` — machine-readable defect and surface matrices.
- `logs/build-manifest-copy.json` — exact runtime manifest used for preflight.
- `logs/static-checks.json` — exact candidate pattern/line checks and blob comparisons.
- `logs/icon-comparison.json` — exact SVG comparison for ten relevant glyphs; all matched.
- `logs/oracle-provenance.json` — oracle head/cleanliness and reference-screenshot hash.
- `logs/runtime-lock-summary.json`, `logs/runtime-actions-first-wait.jsonl` — serialized lock evidence.
- `logs/runtime-preflight.json`, `logs/runtime-actions.jsonl`, `logs/runtime-results.json` when present — binary freshness, lock serialization, launch/screenshot evidence.
- `logs/ui-workspace-view-fleet45-to-candidate.diff`, `logs/main-fleet50-to-candidate.diff`, `logs/relevant-diffstat.log` — exact-change evidence.
- `sources/` — exact line-numbered candidate and oracle excerpts, including gpui `.hidden()` semantics.
- `screenshots/oracle-reference-workspace-row.png` — oracle visual reference.
- `screenshots/manual-initial-preview-notice.png` — exact-binary smoke capture, not controlled visual proof.
- `extract-static-evidence.py`, `static_validate.py`, `runtime_validate.py`, `macgui.py`, `seed-settings.json`, `finalize_report.py`, `commands.log` — reproduction materials.
