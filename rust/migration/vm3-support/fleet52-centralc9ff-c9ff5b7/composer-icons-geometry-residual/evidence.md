# fleet52 composer-icons-geometry-residual evidence


- Lane: `composer-icons-geometry-residual`
- Exact central candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (`Reuse shared Agent presets cards in the browser`, commit time `2026-11-29T01:55:39-08:00`)
- Exact TypeScript/React oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (oracle HEAD, commit time `2026-11-22T16:50:28+08:00`)
- Validation mode: exact-object static mechanical comparison (`git show <exact-commit>:<path>` only) plus fresh-manifest exact-binary runtime screenshots. Mutable checkout contents were not evidence.
- Product source edits: none. No commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees.

## Runtime freshness, serialization, and timing

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` names candidate `c9ff5b7565c004d124b2c523119c712b01256938`, build exit `0`, built at `2026-11-29T09:59:45.796335+00:00`.
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, mtime `2026-11-29T09:59:45.675407Z`; sha256 and commit match the manifest. `dsh` was also checked against the manifest before launch. See `binary-verification.json` and `commands.txt`.
- Runtime lock `/tmp/dsh52-runtime-lock` acquired at `2026-11-29T10:02:58.401914Z`; `dsh-gpui` launched at `2026-11-29T10:02:58.402137Z` (pid `45717`); backend ready at `2026-11-29T10:02:59.314097Z`; screenshots span `2026-11-29T10:03:02.363736Z` through `2026-11-29T10:03:17.034712Z`; lock released at `2026-11-29T10:03:18.059105Z`.
- Temporary runtime `/tmp/dsh52-composer-icons-geometry-runtime` was removed after process-tree cleanup. No stale binary was used.
- Transparency note: two probe copies were inadvertently active after an initial background shell was mis-tracked. The first completed the measurement under the lock. The second acquired the lock only after release and failed before launching any product process because the temp profile had been removed; therefore the completed screenshots are uncontaminated. This also truncated the plain stdout/stderr logs, so `logs/runtime-actions.jsonl` is the authoritative runtime action log. Full detail is in `runtime-results.json`.

## Runtime visual comparison and caveats

- `crops/candidate-model-trigger-crop.png` visibly shows a leading data/database glyph before `Select model`; `crops/oracle-model-trigger-crop.png` shows model text plus chevron with **no leading glyph**. This directly corroborates `defect-model-trigger-icon-always-visible-and-uncompacted`; the same leading glyph is also visible in `crops/candidate-narrow-composer-crop.png`.
- `crops/oracle-workspace-preset-row-crop.png` shows `Default workspace` and `Standard mode` adjacent in one row. `crops/candidate-workspace-row-crop.png` shows only the workspace chip in this controlled seed. The counted defect is proven statically at `rust/apps/dsh-gpui/src/main.rs:19749` (workspace row closes, then `agent_preset_seat` is a separate vertical child), not inferred only from data-dependent runtime visibility.
- In the same 1440x900 window, pixel-scan rows in `runtime-visual-analysis.json` place the candidate composer top border at y=422 versus oracle y=441, and candidate workspace-row text at y=391-396 versus oracle y=418-424. This visually corroborates the hero vertical geometry mismatch; exact cause is proven statically as the unconditional empty dock row / split preset row.
- The seeded profile has no default permission preset or model providers; absence of a permission chip and the failed active turn are **not** counted as defects. Permission findings are limited to configuration-independent compactness wiring.
- macOS notification overlays are visible at the upper-right in some full screenshots but do not intersect the composer or hero rows.

## Change since fleet45/fleet51 in relevant exact source

- `candidate-relevant-diffstat.txt`: no diff in the lane-relevant GPUI composer/model/permission/icon/width files from fleet51 candidate `43a8b500...` to exact candidate `c9ff5b75...`. `candidate-source-hashes.json` proves all ten relevant files are byte-identical to fleet51 by sha256. `candidate-source-hashes-vs-fleet45.json` shows `input_bar.rs`, `main.rs`, and the model-selection domain did change since fleet45, so the residual classifications below were re-mechanically validated at exact c9ff5b75 rather than copied from byte identity.
- The exact c9ff5b75 commit itself touches only web/browser agent-preset files (`rust/apps/web`, `rust/crates/client/web`, `rust/crates/client/ui-agent-preset/src/browser*`) and Cargo metadata, not the GPUI composer files inspected here.
- Fleet45 overlap classification across matrix rows: **11 residual**, **1 fixed component**, **12 unchanged passes**, **0 stale**, **0 wholly new defects** in this lane scope. The fixed component is only the blank model-icon asset lookup: `data-outline` now resolves. The visibility/compaction half remains residual.

## Pass/fail matrix summary

- Defect rows: **11**
- Pass rows: **13**
- Mechanical facts false: `[]`; rows missing declared evidence: `{}`
- Full machine-readable matrix: `static-matrix.json`; CSV: `pass-fail-matrix.csv`; exact excerpts: `excerpts/`; oracle path mapping: `oracle-ref-map.json`.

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

## Defect detail

### 1. `defect-sending-progress-cursor-residual`

- Oracle expected (InputBar.module.css:421-431): a disabled sending primary keeps opacity 1 and uses cursor: progress
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:685; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:691): opacity branches remain correct, but no progress cursor branch exists; only enabled controls receive cursor_pointer
- Impact: Sending still lacks the oracle progress mouse affordance.
- Reproduction: Enter InputPhase::Sending and hover the primary button; inspect cursor.

### 2. `defect-spinner-reduced-motion-residual`

- Oracle expected (InputBar.module.css:433-445): spinner duration 800ms normally and 2400ms under prefers-reduced-motion
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1126; rust/apps/dsh-gpui/src/main.rs:20482): normal duration remains hardcoded at 800ms; InputBar has no reduced-motion branch and shell motion facts are hardcoded false
- Impact: Reduced-motion users still receive full-speed rotation.
- Reproduction: Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.

### 3. `defect-compact-row-gap-container-residual`

- Oracle expected (InputBar.module.css:323-330): the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1030; rust/crates/client/ui-conversation/src/units/u119c/layout.rs:82; rust/crates/client/ui-conversation/src/units/u117c/width.rs:56): candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the nominal card maximum 712px even when the actual row is narrower
- Impact: Narrow windows can retain 12px gaps exactly where the oracle switches to 8px.
- Reproduction: Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.

### 4. `defect-empty-hero-dock-height`

- Oracle expected (InputBar.module.css:13-33): hero dock is display:none when empty; docked row reserves 22px plus secondary font delta
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1179; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1188): dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than max-width:100%
- Impact: Empty hero composers still keep an extra strip below the card and vertical centering shifts.
- Reproduction: Open an empty hero composer with no dock/context-meter occupant and measure space beneath the card.

### 5. `defect-claim-hint-placement`

- Oracle expected (InputBar.tsx:489-505; InputBar.module.css:210-220): claim hint is generated inline after the last draft paragraph and hidden while composing
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:881): candidate still appends hint as a separate sibling div after the editor inside input
- Impact: Command ghost hints align as another block/run rather than inline after the command token.
- Reproduction: Type a bare claiming command such as /goal and compare ghost-hint position.

### 6. `defect-plan-seat-unwired`

- Oracle expected (InputBar.tsx:530-533): conversation.input.plan is rendered beside permission in the modes group when active
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:996; rust/apps/dsh-gpui/src/main.rs:19170-19206): InputBar requests InputBarSlot::Plan, but production render_slot still has no Plan branch and falls through to None
- Impact: Plan-mode state/control cannot appear in the composer mode row.
- Reproduction: Enable plan mode in a session and inspect mode chips beside Workspace Write.

### 7. `defect-hero-agent-preset-row-split`

- Oracle expected (ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot): workspace chip/menu, agent preset, and options are children of one flex row
- Candidate observed (rust/apps/dsh-gpui/src/main.rs:19749): candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer
- Impact: Standard mode/agent preset drops to its own line, adding vertical space and shifting the composer down.
- Reproduction: Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.

### 8. `defect-control-row-model-compaction-not-driven`

- Oracle expected (InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80): expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text to icon only when needed
- Candidate observed (rust/crates/client/ui-conversation/src/units/u125b/skeleton_model.rs:395; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1162; rust/apps/dsh-gpui/src/model_picker.rs:659): the observer has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch
- Impact: Long model names cannot switch text/icon form using the oracle crowding rule and will crowd or wrap incorrectly.
- Reproduction: Use a long model name in a narrowing row and compare the text-to-icon collapse point.

### 9. `defect-permission-compact-hardcoded-off`

- Oracle expected (PermissionSelect.module.css:87-97): permission label collapses to its mode glyph in a narrow composer row
- Candidate observed (rust/apps/dsh-gpui/src/main.rs:6930; rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:396): production projects PermissionSurface::Session with compact:false even though the view implements compact:true rendering
- Impact: Narrow composers keep long permission labels visible, consuming row width the oracle relinquishes.
- Reproduction: Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.

### 10. `defect-model-trigger-icon-always-visible-and-uncompacted`

- Oracle expected (ModelSelect.tsx:521-528; ModelSelect.module.css:69-80): the data/model glyph is display:none in the normal trigger and replaces model/effort text only when the composer row sets compact display variables
- Candidate observed (rust/apps/dsh-gpui/src/model_picker.rs:659; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:2214): the invalid blank glyph lookup is fixed at c9ff5b75, but ModelPicker still unconditionally inserts the now-visible data-outline icon before the always-visible model label/effort
- Impact: Even a wide composer shows/reserves a leading icon the oracle hides, shifting model text and changing row width/alignment; compact replacement still cannot occur.
- Reproduction: Open a session with a model selection and compare the normal-width model trigger with oracle; inspect the leading data icon before the label.

### 11. `defect-stop-glyph-wrong-asset`

- Oracle expected (InputBar.tsx:548-579 (rect x=3 y=3 width=10 height=10 rx=3)): both independent-stop and primary-stop use the oracle rounded rectangle x/y=3,size=10,rx=3
- Candidate observed (rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1116; rust/crates/ui-prelude/src/generated/icons.rs:337 versus unused rust/crates/ui-prelude/src/generated/icons.rs:785): InputBar uses generic stop-fill (an 11x11-radius-1-style rounded square) even though composer-stop-exact exists and is unused
- Impact: Stop artwork remains larger and less rounded than oracle.
- Reproduction: Put the composer in interruptible or primary-stop state and compare glyph bounding box/radius.

## Passes / fixed components

- `pass-round-button-diameter` (unchanged-pass): Outer circular geometry matches. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:668; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654.
- `pass-plus-artwork` (unchanged-pass): Command glyph geometry matches. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1044; rust/crates/ui-prelude/src/generated/icons.rs:99-103.
- `pass-send-and-spinner-artwork` (unchanged-pass): Static send/spinner artwork parity remains. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1143; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1126; rust/crates/ui-prelude/src/generated/icons.rs:771-782.
- `pass-primary-fill-token` (unchanged-pass): Fleet45 fill parity remains. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654.
- `pass-disabled-opacity` (unchanged-pass): Opacity parity remains. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:685.
- `pass-continue-icon-scale` (unchanged-pass): Small continuation glyph defect remains fixed. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1138.
- `pass-toolbar-layout-algorithm` (unchanged-pass): Basic row structure matches; compact triggering is separately defective. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1162.
- `pass-input-scrollport-cap` (unchanged-pass): 340px-cap geometry defect remains fixed. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:905.
- `pass-accessory-row-renderer` (unchanged-pass): Component-level accessory seam remains present. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:605.
- `pass-notice-width-alignment` (unchanged-pass): Notice-width defect remains fixed. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:774.
- `pass-placeholder-clamp-and-color` (unchanged-pass): Placeholder color/layout remains fixed in ordinary use. Candidate ref: rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:895.
- `pass-model-seat-wiring` (unchanged-pass): The earlier missing-model-seat defect remains fixed. Trigger/compaction geometry is separately defective. Candidate ref: rust/apps/dsh-gpui/src/main.rs:19182.
- `pass-model-icon-asset-resolution-partial-fix` (fixed): The icon no longer renders as an empty box when shown. Visibility/compaction remains defective below. Candidate ref: rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:2214; rust/crates/ui-prelude/src/generated/icons.rs:477-481.

## Artifact guide

- `result.json` — machine-readable lane verdict and defect inventory.
- `static-matrix.json`, `pass-fail-matrix.csv`, `validate_static.py`, `static-validate.log` — exact mechanical comparison and output; 52 facts, zero false/missing at generation time.
- `candidate-source-hashes.json`, `candidate-source-hashes-vs-fleet45.json`, `candidate-relevant-diffstat.txt` — proof that relevant c9ff source is byte-identical to fleet51, plus the exact fleet45 byte comparison; c9ff itself did not touch the GPUI composer surface.
- `excerpts/`, `excerpt-manifest.json` — small exact `git show` excerpts with line numbers for candidate and oracle.
- `oracle/` — oracle InputBar/hero screenshot and crop references copied unchanged from prior oracle capture because oracle commit remains exactly `4b399c39...`.
- `screenshots/`, `crops/`, `runtime-results.json`, `runtime-visual-analysis.json`, `logs/runtime-actions.jsonl` — fresh exact-binary runtime evidence and timing.
- `binary-verification.json`, `commands.txt` — freshness/hash/timing evidence and commands.

Artifact discipline: no binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state are present. Total artifact size is about 1.3 MB, dominated by small PNG screenshots/crops.
