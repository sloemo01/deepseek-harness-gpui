# fleet50 composer-icons-geometry-residual evidence

- Lane: `composer-icons-geometry-residual`
- Exact central candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`, commit time `2026-11-29 00:37:51 -0800`)
- Exact TypeScript/React oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (current oracle HEAD; unchanged since fleet45)
- Validation mode: exact-object static mechanical comparison (`git show <commit>:<path>` only), plus oracle screenshot reference. No mutable checkout source was treated as evidence.
- Product source edits: none. No commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees.

## Runtime freshness / serialization result

Runtime visual confirmation is **blocked**, not failed or silently omitted:

- Required manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`
- Probes at `2026-11-29T08:46:06.544344Z`, `2026-11-29T08:46:57.403795Z`, `2026-11-29T08:49:31.177176Z`, and `2026-11-29T08:50:22Z`: manifest did not exist.
- `/Users/devin/dsh-fleet49-runtime/build-manifest.json` is for different commit `baea3d31c2d4282090dea0c02cc0fb99443fdc02` and has incomplete binary fields, so it was rejected.
- No `dsh`, `dsh-gui`, or app process was launched. Because no process was launched, the lane did not need to acquire `/tmp/dsh50-runtime-lock`; it did not steal or remove another lane's lock.
- Binary build time, launch time, and candidate screenshot time are therefore empty. See `binary-verification.json`, `runtime-results.json`, and `runtime-manifest-probe.json`.

The oracle screenshot is still valid because the oracle commit is unchanged: `oracle/oracle-hero-composer-4b399c39.png`, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`. In that screenshot the normal composer model trigger is text-only (`DeepSeek-V4.1-Flash High` plus chevron); no leading data glyph is visible.

## What changed since fleet45 in the relevant candidate source

`fleet45-to-fleet50-relevant-diffstat.txt` shows material exact-candidate changes in `main.rs`, `input_bar.rs`, and `ui-model-selection/u142b/mod.rs` relative to fleet45 candidate `94dca891...`. The important composer-icon change is real: `trigger_view` now returns `MODEL_COMMAND_ICON_GLYPH` (`data-outline`) rather than the non-resolving product-icon key `data-outline/regular`. That fixes the **blank artwork** half of the fleet45 model-trigger defect. It does **not** fix the visibility/compaction half, because `ModelPicker` still inserts the icon unconditionally and the text remains unconditionally visible.

## Pass/fail matrix summary

Machine-readable details are in `static-matrix.json` and `pass-fail-matrix.csv`; all 52 mechanical facts evaluated true (`facts_false: []`) and every row has its declared evidence predicates.

- Defect rows: **11**
- Pass rows: **13**
- fleet45 overlap counts across matrix rows: 11 residual, 1 fixed component, 12 unchanged passes, 0 stale, 0 wholly new defects in this lane's scope.

## Residual defects at exact candidate 2af33fa

### 1. `defect-sending-progress-cursor-residual` — residual

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:421-431`; a disabled sending primary keeps opacity 1 and uses `cursor: progress`.
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:683-698`; opacity branches are correct (`1.0` sending, `.4` primary disabled), but only enabled buttons receive `cursor_pointer()`. No progress-cursor branch exists.
- Reproduction: enter `InputPhase::Sending` and hover the primary button; the oracle shows a progress cursor, the candidate has no such branch.
- Impact: sending still lacks the oracle's in-progress mouse affordance.

### 2. `defect-spinner-reduced-motion-residual` — residual

- Oracle: `InputBar.module.css:433-445`; spinner is 800ms normally and 2400ms under `prefers-reduced-motion`.
- Candidate: `input_bar.rs:1120-1132` hardcodes `Animation::new(Duration::from_millis(800))`; no reduced-motion fact/branch exists in the composer. `rust/apps/dsh-gpui/src/main.rs:20268` and `20299` hardcode reduced motion false in shell motion wiring.
- Reproduction: enable reduced motion, enter sending, compare cadence.
- Impact: reduced-motion users receive full-speed rotation.

### 3. `defect-compact-row-gap-container-residual` — residual

- Oracle: `InputBar.module.css:273-331`; `.row` is an inline-size container and gaps become 8px when the actual row is <=560px.
- Candidate: `input_bar.rs:1030-1034` uses `axis.composer_card_max_width <= 560.0`, not the actual row inline width. `layout.rs:79-83` derives that maximum as content width + 32; `u117c/width.rs:51-57` has an adaptive 680px floor.
- Reproduction: narrow the conversation so the actual card row is <=560px while the resolved nominal card maximum remains above 560px; compare gaps.
- Impact: narrow rows can retain 12px gaps exactly where the oracle switches to 8px, changing crowding/wrapping/alignment.

### 4. `defect-empty-hero-dock-height` — residual

- Oracle: `InputBar.module.css:13-33`; `.hero .dock:empty` is display none, while only docked composers reserve `calc(22px + font delta)`.
- Candidate: `input_bar.rs:1179-1213` always creates `dock_row`, applies `.min_h(px(22.0))`, and returns `root.child(dock_row)` without hero-empty suppression or font-delta logic.
- Reproduction: open an empty hero composer with no dock/context-meter occupant and measure below the card.
- Impact: hero vertical centering and bottom spacing remain shifted by an extra strip.

### 5. `defect-claim-hint-placement` — residual

- Oracle: `InputBar.tsx:489-505` passes `hint` into `DraftEditor`; `InputBar.module.css:210-220` generates it inline after the last paragraph and hides it while composing.
- Candidate: `input_bar.rs:876-882` still appends the hint as a separate sibling div after the editor.
- Reproduction: type a bare claiming command such as `/goal` and compare ghost-hint position.
- Impact: the hint aligns as another block/run rather than inline after the command token, affecting caret/line geometry.

### 6. `defect-plan-seat-unwired` — residual

- Oracle: `InputBar.tsx:530-533` renders `conversation.input.plan` beside permission.
- Candidate: `input_bar.rs:990-998` requests `InputBarSlot::Plan`, but the production closure in `rust/apps/dsh-gpui/src/main.rs:18931-18967` handles Overlay/Attachments/Permission/Model/Dock only and falls through to `None`.
- Reproduction: enable plan mode in a session and inspect the mode chips beside Workspace Write.
- Impact: the plan-mode control cannot appear in the composer mode row.

### 7. `defect-hero-agent-preset-row-split` — residual

- Oracle: `ConversationContent.tsx:123-147` puts workspace chip/menu, `conversation.hero.agentPreset`, and options in one `.heroWorkspaceRow`; `ConversationRoot.module.css:690-700` makes that one flex row.
- Candidate: `main.rs:19485-19502` closes the workspace row after the picker and then appends `self.agent_preset_seat.clone()` as the next vertical sibling before the composer.
- Reproduction: open the blank-session hero and compare against `oracle/oracle-hero-composer-4b399c39.png` / `oracle/oracle-hero-workspace-row-crop.png`.
- Impact: Standard mode/agent preset drops to its own line, adding vertical space and shifting the composer down.

### 8. `defect-control-row-model-compaction-not-driven` — residual

- Oracle: `InputBar.tsx:145-150` calls `observeControlRow(row)`; `control-row-layout.ts:10-38` measures expanded demand synchronously and toggles `data-model-compact`; `InputBar.module.css:288-291` uses that attribute to switch model text/icon display variables.
- Candidate: `skeleton_model.rs:353-397` contains only the platform-neutral observer/model; `input_bar.rs` has no `observe_control_row`/`ControlRowObserver` use, and `model_picker.rs` has no compact fact or branch.
- Reproduction: select/use a long model name and narrow the row; compare when text collapses to icon.
- Impact: long model names cannot collapse using the oracle crowding rule and will crowd/wrap incorrectly.

### 9. `defect-permission-compact-hardcoded-off` — residual

- Oracle: `PermissionSelect.module.css:87-97` hides the label after a glyph-bearing trigger in a <=460px composer row container.
- Candidate: `main.rs:5911-5915` constructs and `main.rs:6757-6761` projects `PermissionSurface::Session` with `compact: false`; `ui-permission-presets/.../view.rs:396-430` has the compact rendering branch but never receives true from production.
- Reproduction: narrow a composer row below 460px with a glyph-bearing permission mode.
- Impact: long permission labels continue consuming row width that the oracle relinquishes.

### 10. `defect-model-trigger-icon-always-visible-and-uncompacted` — residual, changed in character

- Oracle: `ModelSelect.tsx:521-528` includes the data icon node, but `ModelSelect.module.css:69-80` sets `display: var(--dsh-composer-model-icon-display, none)` for the icon and `display: var(--dsh-composer-model-text-display, block)` for text/effort. Thus the normal trigger is text-only; the icon replaces text only under composer-owned compaction.
- Candidate fixed component: `ui-model-selection/u142b/mod.rs:1655` defines `MODEL_COMMAND_ICON_GLYPH = "data-outline"` and `mod.rs:2214` returns it; exact artwork exists at `ui-prelude/generated/icons.rs:477-481`. The fleet45 invalid `data-outline/regular` lookup/blank box is fixed.
- Residual defect: `model_picker.rs:641-665` still unconditionally does `.child(trigger_icon)` before the always-visible model label/effort, with no hidden/compact branch.
- Reproduction: open a session with a model selection at normal width and compare with the oracle screenshot; inspect the leading data icon before the label.
- Impact: even a wide candidate composer shows/reserves a leading icon the oracle hides, shifting text and row width/alignment. Because compaction is also unwired, the icon never replaces text as the oracle requires.

### 11. `defect-stop-glyph-wrong-asset` — residual

- Oracle: `InputBar.tsx:548-579` uses `<rect x="3" y="3" width="10" height="10" rx="3">` for both independent and primary stop.
- Candidate: `input_bar.rs:1109` and `1116` use generic `icon("stop-fill")`. `generated/icons.rs:337-342` is an 11x11-ish rounded square path (`M12.5 2.5H3.5...`); exact `composer-stop-exact` exists at `generated/icons.rs:785-790` with the oracle rectangle but is unused.
- Reproduction: put the composer in interruptible or primary-stop state and compare glyph bounding box/radius.
- Impact: stop artwork remains larger and less rounded than oracle.

## Revalidated passes

The exact candidate still matches the oracle for the 32px circular button shell, exact medium plus artwork, exact send/spinner paths, info fill/hover tokens, disabled opacity branches, 1.5x continuation glyph scale, basic wrapping/space-between control-row structure, scrollport cap, accessory-row seam, notice width alignment, placeholder clamp/color, model slot wiring, and the corrected `data-outline` asset resolution component. Details and exact refs are rows `pass-*` in `static-matrix.json`.

## Artifact index

- `validate_static.py` — reproducible exact-object comparator.
- `static-matrix.json` / `pass-fail-matrix.csv` — machine-readable row matrix.
- `excerpt-manifest.json` and `excerpts/` — line-numbered immutable-source excerpts.
- `oracle/` — oracle hero screenshot and crops with `SHA256SUMS`.
- `candidate-pattern-lines.json` — mechanical line-number search results.
- `fleet45-to-fleet50-relevant-diffstat.txt`, `input-bar-fleet45-to-2af.diff.txt` — exact candidate delta context.
- `runtime-manifest-probe.json`, `binary-verification.json`, `runtime-results.json` — runtime blockage/provenance.
- `commands.txt` — exact validation commands.
