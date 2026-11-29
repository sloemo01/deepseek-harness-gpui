# fleet60 hero/session-list visual validation — central d6e23593

Lane: `hero-session-list-visual`  
Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`gpui-rust-rewrite` direct central snapshot)  
Oracle TypeScript/React checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean at validation time)  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/hero-session-list-visual`

## Verdict

**Fail — 10 residual visual/behavioral defects, zero fixed relevant defects, zero newly introduced relevant regressions found.**

This is not a blind copy of fleet58. Every candidate source pattern was re-probed with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:...`; the exact candidate binaries were hash/mtime-verified; runtime interaction was serialized under the fleet60 mkdir lock; and all numbered screenshots were freshly captured from the d6e23593 GUI. Cross-candidate evidence shows zero changed boolean defect probes, unchanged hero integration text, unchanged shell Escape/close-drawer functions, byte-identical `ui-workspace/view.rs`, unchanged root menu-dismissal snippet, and unchanged scoped icon blobs (`logs/defect-pattern-evolution.json`, `logs/workspace-view-region-evolution.json`, `logs/icon-blob-evolution.json`).

## Post-fleet58 delta triage

The fleet58-to-candidate range contains 12 commits and 25 changed files (`logs/commit-range.log`, `logs/full-diff-names-fleet58-to-candidate.log`). The task-called-out changes were triaged as follows for this lane:

- Permission/runtime-context projection, credential-gated provider models, terminal ownership/settings tests, the time-context system reminder, Account indicator, responsive Appearance cards, Web workspace-review controls/preview sizing, login-shell ordering, and docs claims touch other subsystems or tests; they do not alter the native workspace/session row implementation owned by this lane.
- Native Browser workspace storage is the material post-fleet58 change inside `rust/apps/dsh-gpui/src/main.rs` (plus Appearance tests). It changes browser stores/views keyed by session/workspace, not the hero row, workspace row, session row, context-menu state, or Escape functions. The exact hero integration block and the exact `escape_key_down`/`close_drawer_surface` functions are unchanged from fleet58 (`logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`).
- `rust/crates/client/ui-workspace/src/units/u165c/view.rs` is byte-identical to fleet58 at the exact candidate (`logs/relevant-source-blob-evolution.json`, `logs/workspace-view-region-evolution.json`).

Therefore all ten fleet58 lane defects remain residual at d6e23593; none is fixed, stale-only, or newly introduced.

## Runtime freshness, serialization, and cleanup

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`
- Manifest candidate: exact match `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Manifest build time: `2026-11-29T15:20:18.665153+00:00`
- `dsh`: SHA-256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, exact manifest match `true`
- `dsh-gpui`: SHA-256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, exact manifest match `true`
- File mtimes exactly match manifest mtimes (`logs/binary-verification.log`).
- Runtime lock `/tmp/dsh60-runtime-lock`: acquired at `2026-11-29T15:24:27.388904Z` by this lane and released at `2026-11-29T15:24:52.207813Z`; owner/pid files were written while held (`logs/runtime-actions.jsonl`). Another lane owner was observed first and never stolen.
- GUI launch: `2026-11-29T15:24:34.055818Z`, binary `/Users/devin/dsh-fleet60-runtime/dsh-gpui`
- First screenshot: `2026-11-29T15:24:45.315447Z`; last screenshot: `2026-11-29T15:24:51.471104Z`
- Interactions completed: `true`; exit after Cmd+Q: `0`; temp removed: `true`
- Seeded workspace `63bf3874-5a79-42a7-a551-45b79ce94c35`, sessions `['session-53a6b991-e333-4409-874b-9928bded38c6', 'hslg-blank-session']` (nonblank title `Geometry validation row`).

## Exact commands / probes

The command record is `commands.log`. Important exact probes:

- `python3 static_validate.py` — exact candidate/oracle source excerpts, static checks, exact icon comparison, gpui hidden/radian semantics
- `python3 generate_evolution.py` — exact fleet58-to-candidate comparison of defect probes, hero block, Escape functions, workspace row file, root dismissal snippet, and icon blobs
- `python3 runtime_validate.py` — manifest hash verification, mkdir runtime lock, seeded host RPCs, GUI launch, pointer/keyboard interactions, screenshots, process/tree cleanup
- `git diff --stat 725e33f29b3c3e336fa9aade145c7de68d95701b d6e23593aa48c69ef4e823a842eaddb61d2ad200 -- <lane-relevant paths>` — lane surface evolution
- `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>` throughout `static_validate.py`; no mutable parent-branch candidate source was used
- `ffmpeg ... scale=iw*2:ih*2:flags=neighbor` — local zooms of already captured screenshots only

## Oracle visual references

- `screenshots/oracle-reference-workspace-row.png` (SHA-256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`): oracle reference showing correct workspace-row hover chevron/actions and correct adjacent hero row.
- `screenshots/oracle-hero-workspace-row-crop.png` (SHA-256 `c1eb0dc7f784f8a6b7ec7fb7a6f624339f21404c21780a6f8a501d2858838709`): correct adjacent `Default workspace` + `Standard mode` hero row.
- `logs/oracle-reference-provenance.json` records that these are oracle-only references at the same clean oracle HEAD, never candidate proof.

## Fresh runtime observations

- `screenshots/01z-hero-center.png` — Candidate fresh capture: workspace-target chip is left-aligned on one line; Standard mode preset seat appears on a separate following vertical line rather than adjacent in the same horizontal hero row. Compare screenshots/oracle-hero-workspace-row-crop.png where Default workspace and Standard mode are adjacent.
- `screenshots/02-sidebar-hover-workspace-row.png` — Candidate fresh capture: hovering workspace-target hides the folder glyph but no triangle replacement, ellipsis, or new-chat action appears. Compare oracle-reference-workspace-row.png.
- `screenshots/03-sidebar-hover-pinned-row.png` — Candidate fresh capture: hovering Geometry validation row hides trailing timestamp/pin but reveals no More/archive/pin strip.
- `screenshots/04-sidebar-selected-row.png` — Fresh capture after clearing hover-card dwell: Geometry validation row is selected and the transient blank row is gone. This is valid selection/resting geometry evidence.
- `screenshots/05-sidebar-resting-after-selection.png` — Candidate fresh capture: resting row returns to compact now plus trailing pin state; no additional resting timestamp/pin regression beyond trailing strip geometry/pin visibility covered by the matrix.
- `screenshots/06-sidebar-session-context-menu.png` — Candidate fresh capture: session context menu opens with Unpin session, Rename, Fork session, Copy Session ID, Archive session, so menu data model/pin entry is present.
- `screenshots/07-sidebar-workspace-context-menu.png` — Candidate fresh capture after Escape then workspace secondary click: a separate workspace menu card overlaps the still-visible session menu. This confirms both no-Escape dismissal and no replacement lifecycle; zoom-07 makes the two overlapping menu cards easier to inspect.
- Fresh cropped/region screenshots byte-identical to fleet58: `01z-hero-center.png`, `01z-sidebar-resting.png`, `02-sidebar-hover-workspace-row.png`, `03-sidebar-hover-pinned-row.png`, `04-sidebar-selected-row.png`, `05-sidebar-resting-after-selection.png`, `06-sidebar-session-context-menu.png`, `07-sidebar-workspace-context-menu.png`. They were nevertheless recaptured from the d6e23593 binary; byte equality is only supporting consistency evidence. Full-screen captures differ only outside the cropped lane regions.

## Static mechanical comparison summary

- Exact SVG comparison: 12/12 scoped glyph strings match the oracle exactly (`logs/icon-comparison.json`).
- Passing internal surfaces: workspace chip internals, agent preset seat internals, compact timestamp copy/bucketing, resting timestamp/pin composition, activity priority, row height/radius, and context-menu data model (`logs/static-mechanical-checks.json`).
- Failing surfaces are the 10 defects below. The decisive GPUI semantic is exact: `hidden()` sets `display = Some(Display::None)` at `sources/gpui-0.2.2-hidden-semantics.txt:56-60`; changing only `visibility` on group hover cannot reveal those nodes.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| Scoped SVG artwork for folder/folder-open/pin/archive/unarchive/ellipsis/triangle/agent-preset/chevron/new-chat/loading | **pass** | logs/icon-comparison.json: 12/12 exact SVG string matches at candidate blob hashes; logs/icon-blob-evolution.json all unchanged from fleet58 |
| Workspace chip internals | **pass** | candidate rust/crates/client/ui-conversation/src/units/u117c/hero.rs:22-80; oracle packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx:38-60 |
| Agent preset seat internal resting geometry | **pass** | candidate rust/crates/client/ui-agent-preset/src/units/u154a/style.rs:35-43 and views.rs:474-503; oracle packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:13-35 |
| Hero row/preset composition | **fail** (HSLG-001) | candidate rust/apps/dsh-gpui/src/main.rs:19961-19978; oracle ConversationContent.tsx:123-147; screenshots/01z-hero-center.png vs oracle-hero-workspace-row-crop.png |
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
| Context-menu replacement lifecycle | **fail** (HSLG-009) | candidate view.rs:1591-1596,1960-1964,3353-3375; oracle ui-context-menu README.md:48 and index.ts:147-168; screenshots/07-sidebar-workspace-context-menu.png |
| Context-menu Escape dismissal | **fail** (HSLG-010) | candidate view.rs:1086-1094,2473-2650,3353-3375 plus shell main.rs:9623-9633,10739-10763; oracle ui-primitives Menu.tsx:104-112,405-418,507-517; screenshots/07-sidebar-workspace-context-menu.png |

## Defects and classification

### HSLG-001 — Agent preset seat remains outside the horizontal hero workspace row

- Severity/status/classification: **critical / residual / residual**
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19961-19978`, `rust/crates/client/ui-conversation/src/units/u117c/hero.rs:160-194`, `rust/crates/client/ui-conversation/src/units/u117c/styles.rs:124-127`
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:123-147`, `packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:690-700`, `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:1-35`
- Reproduction/evidence: Open a blank hero with a ready preset. Oracle keeps WorkspaceChip, workspace slot, and conversation.hero.agentPreset inside one .heroWorkspaceRow. Candidate closes the row after workspace_chip/picker at main.rs:19977 and appends agent_preset_seat as the next vertical child at main.rs:19978. Fresh screenshots/01z-hero-center.png shows workspace-target on one line and Standard mode centered on the next line; oracle crop screenshots/oracle-hero-workspace-row-crop.png shows them adjacent. The exact hero integration block hash is unchanged from fleet58 in logs/hero-block-evolution.json.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-002 — Session hover action strip cannot reveal; context trigger is oversized

- Severity/status/classification: **critical / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1386-1435`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:650-678`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:308-318`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`
- Reproduction/evidence: Hover a nonblank session row. Oracle display-switches .rowActions to inline-flex and hides resting time/pin. Candidate applies .hidden() (gpui Display::None) at view.rs:1394 and group hover only sets visibility=Visible at view.rs:1395, so the strip can never display; its ellipsis glyph is 16px at view.rs:1435 rather than the oracle effective 14px. Fresh screenshots/03-sidebar-hover-pinned-row.png shows resting trailing content removed but no More/archive/pin strip.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-003 — Running marker is the wrong spinner

- Severity/status/classification: **major / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3005-3040`
- Oracle refs: `packages/client/ui-primitives/src/StateDot.tsx:36-77`, `packages/client/ui-primitives/src/StateDot.module.css:34-83`
- Reproduction/evidence: Put a session in running state and compare the leading marker. Oracle uses a 14px StateDot track plus animated arc with synchronized 1.5s spin/dash; candidate rotates the whole 10px loading-outline glyph. Static exact-source proof; the seeded visual row was idle, so no fresh running-row screenshot is claimed.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-004 — Workspace triangle metrics/color/rotation/transition do not match

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2001-2014`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:228-233`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:132-171`
- Reproduction/evidence: Hover/expand a workspace row in grouped mode. Oracle uses 14px triangle-right-fill in the tertiary slot color, rotates 90deg, and transitions for 150ms. Candidate uses 16px/caption, no transition, and radians(90) even though gpui radians() stores a raw radian value (sources/gpui-0.2.2-radians-semantics.txt), making the open rotation about 116.6 degrees modulo a turn.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-005 — Transparent paint-inset row geometry is absent

- Severity/status/classification: **major / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1309-1312`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1919-1922`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3124-3126`, `rust/crates/client/ui-core/src/layout/metrics.rs:51-69`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:1-16`, `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:9-13`
- Reproduction/evidence: Select a session/workspace row and compare fill horizontal inset/content x-position. Oracle uses a 3px transparent inline border plus background-clip: padding-box. Candidate subtracts the 2px focus-ring width instead, so paint reaches too far outward and content shifts left.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-006 — First flat-list row has an extra 2px top margin

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1303-1307`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2755-2763`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:396-400`
- Reproduction/evidence: Switch to flat ordering with at least one session. Oracle spacing is sibling-only .flatList > * + *; candidate unconditionally applies .mt(px(ROW_GAP)) to every row and the flat loop has no first-row exception.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-007 — Workspace chevron and quick actions cannot reveal

- Severity/status/classification: **critical / residual / new_changed_regression_after_fleet45_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1980-2014`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2038-2083`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.module.css:156-162`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:253-270`, `packages/client/ui-workspace/src/client/rows/Rows.module.css:438-458`
- Reproduction/evidence: Hover a workspace/project row. Oracle replaces folder with a triangle and shows More/create controls. Candidate hides the folder, but replacement chevron and actions are .hidden() display-none nodes whose hover refinement only changes visibility, so nothing appears. Workspace More is also 16px rather than effective 14px. Fresh screenshots/02-sidebar-hover-workspace-row.png confirms the blank leading slot/no actions versus screenshots/oracle-reference-workspace-row.png.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-008 — Collapsed workspace active color ignores the expanded gate

- Severity/status/classification: **minor / residual / residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1975-1979`
- Oracle refs: `packages/client/ui-workspace/src/client/rows/Rows.tsx:194-205`
- Reproduction/evidence: Collapse a workspace containing the current session. Oracle active color is containsCurrentDescendant || (group.expanded && group.containsCurrent); candidate uses group.contains_current || contains_current_descendant with no expanded conjunct.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-009 — Session and workspace context menus can coexist instead of replacement

- Severity/status/classification: **major / residual / residual_newly_identified_in_fleet54_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1591-1596`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1960-1964`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3353-3375`
- Oracle refs: `packages/client/ui-context-menu/README.md:48`, `packages/client/ui-context-menu/src/client/index.ts:147-168`
- Reproduction/evidence: Right-click a nonblank session row, then right-click the workspace row. Oracle has one shared popup occurrence and a farther gesture replaces it. Candidate stores session_menu/workspace_menu independently; row secondary-click stops propagation before root dismissal, so both remain visible. Fresh screenshots/07-sidebar-workspace-context-menu.png shows the workspace menu overlapping the still-visible session menu when captured with the corrected row coordinate.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

### HSLG-010 — Context menus have no Escape dismissal path

- Severity/status/classification: **major / residual / residual_newly_identified_in_fleet54_still_residual**
- Candidate refs: `rust/crates/client/ui-workspace/src/units/u165c/view.rs:1086-1094`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:2473-2650`, `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3353-3375`, `rust/apps/dsh-gpui/src/main.rs:9623-9633`, `rust/apps/dsh-gpui/src/main.rs:10739-10763`
- Oracle refs: `packages/client/ui-primitives/src/Menu.tsx:104-112`, `packages/client/ui-primitives/src/Menu.tsx:405-418`, `packages/client/ui-primitives/src/Menu.tsx:507-517`
- Reproduction/evidence: Open a session context menu and press Escape. Oracle Menu closes on Escape and returns focus; candidate workspace-menu state has no Escape handling (the only u165c Escape binding is the search pill at view.rs:1089). The shell-wide escape_key_down at main.rs:9623-9633 calls close_drawer_surface, whose terminal/settings/More/drawer branches at main.rs:10739-10763 never clear session_menu or workspace_menu. The fresh corrected capture presses Escape before workspace secondary click; screenshots/07-sidebar-workspace-context-menu.png still shows the prior session menu.
- Revalidation: Re-probed at exact candidate d6e23593 with static_validate.py; every boolean defect probe is unchanged from fleet58 in logs/defect-pattern-evolution.json. Runtime was freshly recaptured from the manifest-described d6e23593 binary on 2026-11-29T15:24Z.

## Fixed or newly introduced relevant changes

- Fixed relevant fleet45/fleet53/fleet54/fleet55/fleet56/fleet57/fleet58 defects in this lane: **none**.
- New relevant regressions at d6e23593: **none found**.
- Changed but not counted: post-fleet58 Browser storage and Appearance-card work enters `main.rs` but not the lane-owned row implementation; `ui-workspace/view.rs` is byte-identical.

## Artifact map

- `result.json` — machine-readable lane result.
- `logs/defects.json` — defect inventory with reproductions and exact refs.
- `logs/pass-fail-matrix.json` — 18-surface matrix.
- `logs/static-mechanical-checks.json`, `logs/icon-comparison.json`, `logs/hero-block-evolution.json`, `logs/defect-pattern-evolution.json`, `logs/workspace-view-region-evolution.json`, `logs/relevant-source-blob-evolution.json`, `logs/icon-blob-evolution.json` — exact static evidence.
- `logs/runtime-results.json`, `logs/runtime-actions.jsonl`, `logs/runtime-visual-analysis.json`, `logs/binary-verification.json`, `logs/binary-verification.log` — fresh runtime evidence.
- `screenshots/` — candidate captures, zooms, and oracle-only references.
- `sources/` — small exact source excerpts with line numbers.

Generated at `2026-11-29T15:31:49.141137Z`.
