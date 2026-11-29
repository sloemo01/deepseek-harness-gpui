# fleet51 composer-icons-geometry-residual evidence

- Lane: `composer-icons-geometry-residual`
- Exact central candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`Group native General settings and enable scrollbar dragging`, commit time `2026-11-29T01:19:42-08:00`)
- Exact TypeScript/React oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (oracle HEAD; unchanged since fleet45/fleet50)
- Validation mode: exact-object static mechanical comparison (`git show <commit>:<path>` only) plus fresh-manifest exact-binary runtime screenshots. Mutable checkout contents were not evidence.
- Product source edits: none. No commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees.

## Runtime freshness, serialization, and timing

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, build exit `0`, built at `2026-11-29T09:24:01.185045+00:00`.
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59335840`, mtime `2026-11-29T09:24:01.073174Z`; all match the manifest. `dsh` also matched sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`. See `binary-verification.json`.
- Runtime lock `/tmp/dsh51-runtime-lock` acquired at `2026-11-29T09:40:13.062502Z`; `dsh-gpui` launched at `2026-11-29T09:40:13.062718Z` (pid 525); backend ready at `2026-11-29T09:40:13.369339Z`; screenshots span `09:40:16.488776Z` through `09:40:29.199867Z`; lock released at `09:40:30.244691Z`.
- Temporary runtime `/tmp/dsh51-composer-icons-geometry-runtime` was removed after process-tree cleanup. No stale binary was used.

## Runtime visual comparison and caveats

- Primary controlled crop: `crops/candidate-model-trigger-crop.png` visibly shows a leading data/model glyph before `Select model`; `crops/oracle-model-trigger-crop.png` has text (`DeepSeek-V4.1-Flash High`) plus chevron with **no leading glyph**. This visually corroborates the exact static defect `defect-model-trigger-icon-always-visible-and-uncompacted`.
- `crops/oracle-workspace-preset-row-crop.png` shows workspace and `Standard mode` adjacent in one row. `crops/candidate-workspace-row-crop.png` shows only the workspace chip in the controlled candidate hero. The counted defect is nevertheless proven statically at `main.rs:19732-19749` (workspace row closes, then `agent_preset_seat` is a separate vertical child), not inferred only from possibly data-dependent runtime visibility.
- `crops/corroborating-active-docked-composer-crop.png` is a small crop derived from the concurrent `composer-submit-draft-paste` lane exact-candidate runtime screenshot (same manifest binary; source screenshot timestamp `2026-11-29T09:27:58Z`). It corroborates that the docked composer trailing `Select model` control also carries the leading glyph. It is not the primary proof.
- Interaction caveat: this lane's controlled 1440x900 probe focused the hero but pasted text did not materialize before Enter, so files named `01-active...`/`02-active...` remained hero states. They are not used as proof of active-session submission or claim-hint rendering. No extra interaction defect is counted here because paste/submit behavior belongs to the sibling `composer-submit-draft-paste` lane. Narrow screenshot timing also raced asynchronous model projection, so compaction conclusions rest on exact source mechanics.
- The seeded profile had no default permission/model provider; therefore absence of a permission chip in runtime screenshots is **not** counted as a defect. Permission findings below are limited to exact compactness wiring that is configuration-independent.

## Change since fleet45/fleet50 in relevant exact source

- `candidate-relevant-diffstat.txt`: only `rust/apps/dsh-gpui/src/main.rs` changed among the files inspected (`592 insertions, 201 deletions`); `input_bar.rs`, `model_picker.rs`, permission view, model domain, width/layout, observer model, and icons are byte-identical to fleet50 candidate `2af33fae...`. The relevant main.rs render-slot, permission-compact, and hero row snippets still contain the same defect patterns at shifted lines.
- Fleet45 overlap classification across matrix rows: **11 residual**, **1 fixed component**, **12 unchanged passes**, **0 stale**, **0 wholly new defects** in this lane scope. The fixed component is only the blank model-icon asset lookup: `data-outline` now resolves. The visibility/compaction half remains residual.

## Pass/fail matrix summary

- Defect rows: **11**
- Pass rows: **13**
- Mechanical facts false: `[]`; rows missing declared evidence: `{}`
- Full machine-readable matrix: `static-matrix.json`; CSV: `pass-fail-matrix.csv`; exact excerpts: `excerpts/`.

## Exact residual defects and reproduction

| # | Defect | fleet45 overlap | Oracle reference | Candidate reference | Exact reproduction |
|---:|---|---|---|---|---|
| 1 | `defect-sending-progress-cursor-residual` | residual | InputBar.module.css:421-431 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:685; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:691 | Enter InputPhase::Sending and hover the primary button; inspect cursor. |
| 2 | `defect-spinner-reduced-motion-residual` | residual | InputBar.module.css:433-445 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1126; rust/apps/dsh-gpui/src/main.rs:20482 | Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence. |
| 3 | `defect-compact-row-gap-container-residual` | residual | InputBar.module.css:323-330 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1030; rust/crates/client/ui-conversation/src/units/u119c/layout.rs:82; rust/crates/client/ui-conversation/src/units/u117c/width.rs:56 | Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps. |
| 4 | `defect-empty-hero-dock-height` | residual | InputBar.module.css:13-33 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1179; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1188 | Open an empty hero composer with no dock/context-meter occupant and measure space beneath the card. |
| 5 | `defect-claim-hint-placement` | residual | InputBar.tsx:489-505; InputBar.module.css:210-220 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:881 | Type a bare claiming command such as /goal and compare ghost-hint position. |
| 6 | `defect-plan-seat-unwired` | residual | InputBar.tsx:530-533 | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:996; rust/apps/dsh-gpui/src/main.rs:19170-19206 | Enable plan mode in a session and inspect mode chips beside Workspace Write. |
| 7 | `defect-hero-agent-preset-row-split` | residual | ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot | rust/apps/dsh-gpui/src/main.rs:19749 | Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot. |
| 8 | `defect-control-row-model-compaction-not-driven` | residual | InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80 | rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs:395; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1162; rust/apps/dsh-gpui/src/model_picker.rs:659 | Use a long model name in a narrowing row and compare the text-to-icon collapse point. |
| 9 | `defect-permission-compact-hardcoded-off` | residual | PermissionSelect.module.css:87-97 | rust/apps/dsh-gpui/src/main.rs:6930; rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:396 | Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility. |
| 10 | `defect-model-trigger-icon-always-visible-and-uncompacted` | residual | ModelSelect.tsx:521-528; ModelSelect.module.css:69-80 | rust/apps/dsh-gpui/src/model_picker.rs:659; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:2214 | Open a session with a model selection and compare the normal-width model trigger with oracle; inspect the leading data icon before the label. |
| 11 | `defect-stop-glyph-wrong-asset` | residual | InputBar.tsx:548-579 (rect x=3 y=3 width=10 height=10 rx=3) | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1116; rust/crates/ui-prelude/src/generated/icons.rs:337 versus unused rust/crates/ui-prelude/src/generated/icons.rs:785 | Put the composer in interruptible or primary-stop state and compare glyph bounding box/radius. |

### Defect impact details

#### `defect-sending-progress-cursor-residual` — residual
- Oracle expected: a disabled sending primary keeps opacity 1 and uses cursor: progress
- Candidate observed at 43a8b500: opacity branches remain correct, but no progress cursor branch exists; only enabled controls receive cursor_pointer
- Impact: Sending still lacks the oracle progress mouse affordance.
- Mechanical evidence predicates: `no_cursor_progress_anywhere, only_enabled_buttons_get_pointer`

#### `defect-spinner-reduced-motion-residual` — residual
- Oracle expected: spinner duration 800ms normally and 2400ms under prefers-reduced-motion
- Candidate observed at 43a8b500: normal duration remains hardcoded at 800ms; InputBar has no reduced-motion branch and shell motion facts are hardcoded false
- Impact: Reduced-motion users still receive full-speed rotation.
- Mechanical evidence predicates: `spinner_800ms, no_reduced_motion_in_composer, shell_hardcodes_reduced_motion_false`

#### `defect-compact-row-gap-container-residual` — residual
- Oracle expected: the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px
- Candidate observed at 43a8b500: candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the nominal card maximum 712px even when the actual row is narrower
- Impact: Narrow windows can retain 12px gaps exactly where the oracle switches to 8px.
- Mechanical evidence predicates: `compact_gap_basis_is_max_width_not_row, width_model_680_floor, layout_card_width_content_plus_32, oracle_compact_container_query`

#### `defect-empty-hero-dock-height` — residual
- Oracle expected: hero dock is display:none when empty; docked row reserves 22px plus secondary font delta
- Candidate observed at 43a8b500: dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than max-width:100%
- Impact: Empty hero composers still keep an extra strip below the card and vertical centering shifts.
- Mechanical evidence predicates: `dock_row_unconditional_min22, oracle_hero_empty_dock_hidden, oracle_docked_minheight_font_delta`

#### `defect-claim-hint-placement` — residual
- Oracle expected: claim hint is generated inline after the last draft paragraph and hidden while composing
- Candidate observed at 43a8b500: candidate still appends hint as a separate sibling div after the editor inside input
- Impact: Command ghost hints align as another block/run rather than inline after the command token.
- Mechanical evidence predicates: `claim_hint_is_sibling_block, oracle_claim_hint_generated_inline`

#### `defect-plan-seat-unwired` — residual
- Oracle expected: conversation.input.plan is rendered beside permission in the modes group when active
- Candidate observed at 43a8b500: InputBar requests InputBarSlot::Plan, but production render_slot still has no Plan branch and falls through to None
- Impact: Plan-mode state/control cannot appear in the composer mode row.
- Mechanical evidence predicates: `plan_requested_but_no_main_branch, oracle_plan_rendered`

#### `defect-hero-agent-preset-row-split` — residual
- Oracle expected: workspace chip/menu, agent preset, and options are children of one flex row
- Candidate observed at 43a8b500: candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer
- Impact: Standard mode/agent preset drops to its own line, adding vertical space and shifting the composer down.
- Mechanical evidence predicates: `hero_agent_preset_column_sibling, oracle_hero_agent_same_row`

#### `defect-control-row-model-compaction-not-driven` — residual
- Oracle expected: expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text to icon only when needed
- Candidate observed at 43a8b500: the observer has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch
- Impact: Long model names cannot switch text/icon form using the oracle crowding rule and will crowd or wrap incorrectly.
- Mechanical evidence predicates: `control_observer_exists_only_platform_neutral, control_observer_not_used_in_inputbar, oracle_control_measurement_exact, model_picker_no_compact_fact_or_branch`

#### `defect-permission-compact-hardcoded-off` — residual
- Oracle expected: permission label collapses to its mode glyph in a narrow composer row
- Candidate observed at 43a8b500: production projects PermissionSurface::Session with compact:false even though the view implements compact:true rendering
- Impact: Narrow composers keep long permission labels visible, consuming row width the oracle relinquishes.
- Mechanical evidence predicates: `permission_compact_false_constructor, permission_view_compact_branch_exists, oracle_permission_container_rule`

#### `defect-model-trigger-icon-always-visible-and-uncompacted` — residual
- Oracle expected: the data/model glyph is display:none in the normal trigger and replaces model/effort text only when the composer row sets compact display variables
- Candidate observed at 43a8b500: the invalid blank glyph lookup is fixed at 43a8b500, but ModelPicker still unconditionally inserts the now-visible data-outline icon before the always-visible model label/effort
- Impact: Even a wide composer shows/reserves a leading icon the oracle hides, shifting model text and changing row width/alignment; compact replacement still cannot occur.
- Mechanical evidence predicates: `model_icon_unconditionally_inserted, model_icon_glyph_now_resolves, oracle_model_icon_hidden_by_default, oracle_model_text_visible_by_default, model_picker_no_compact_fact_or_branch`

#### `defect-stop-glyph-wrong-asset` — residual
- Oracle expected: both independent-stop and primary-stop use the oracle rounded rectangle x/y=3,size=10,rx=3
- Candidate observed at 43a8b500: InputBar uses generic stop-fill (an 11x11-radius-1-style rounded square) even though composer-stop-exact exists and is unused
- Impact: Stop artwork remains larger and less rounded than oracle.
- Mechanical evidence predicates: `stop_uses_generic_asset, exact_stop_asset_unused, generic_stop_asset_differs, oracle_stop_exact_rect`

## Passes revalidated

| Pass | fleet45 overlap | Candidate reference |
|---|---|---|
| `pass-round-button-diameter` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:668; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654 |
| `pass-plus-artwork` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1044; rust/crates/ui-prelude/src/generated/icons.rs:99-103 |
| `pass-send-and-spinner-artwork` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1143; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1126; rust/crates/ui-prelude/src/generated/icons.rs:771-782 |
| `pass-primary-fill-token` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654 |
| `pass-disabled-opacity` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:685 |
| `pass-continue-icon-scale` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1138 |
| `pass-toolbar-layout-algorithm` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1162 |
| `pass-input-scrollport-cap` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:905 |
| `pass-accessory-row-renderer` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:605 |
| `pass-notice-width-alignment` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:774 |
| `pass-placeholder-clamp-and-color` | unchanged-pass | rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:895 |
| `pass-model-seat-wiring` | unchanged-pass | rust/apps/dsh-gpui/src/main.rs:19182 |
| `pass-model-icon-asset-resolution-partial-fix` | fixed | rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:2214; rust/crates/ui-prelude/src/generated/icons.rs:477-481 |

## Artifact guide

- `result.json` — machine-readable lane verdict and defect inventory.
- `static-matrix.json`, `pass-fail-matrix.csv`, `static-validate.log`, `validate_static.py` — exact static proof and generator.
- `excerpts/` — numbered exact oracle/candidate source excerpts.
- `oracle/`, `screenshots/`, `crops/` — oracle reference, controlled runtime screenshots, and comparison crops with hashes.
- `runtime-results.json`, `runtime-visual-analysis.json`, `logs/runtime-actions.jsonl`, `binary-verification.json` — freshness, serialization, launch, screenshot, cleanup, and visual caveats.
- `run1-misfocus/`, `run2-misfocus/` — retained small probe iterations documenting why final coordinate/paste caveat is known; not used as visual proof.
