# composer-icons-geometry-residual evidence

Lane: `composer-icons-geometry-residual`  
Candidate exact object: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
Central integration label: central26c6 / `devin/vm3-central6eebbc-ui-validation`  
Oracle exact object: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript/React `/Users/devin/repos/deepseek-harness`)  

## Scope and method

Composer icons/buttons/spacing/alignment/model/mode rows were compared mechanically against the oracle InputBar implementation and the oracle hero InputBar screenshot. Rust evidence was extracted with `git show <exact-candidate>:path`; no mutable parent checkout state was used. Product source was not edited.

The oracle reference screenshot is `oracle-hero-composer-4b399c39.png` (1440x900, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`). It shows the hero composer with the workspace/preset row above the composer and, in an active session, permission/model triggers in the lower control row.

## Binary freshness

Shared runtime binary: `/Users/devin/dsh-fleet44-runtime/dsh-gpui`  
sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` (manifest match: `True`)  
mtime: `2026-11-29T05:19:43.028807Z`  
manifest build time: `2026-11-29T05:19:43.209565+00:00`  
verified at: `2026-11-29T05:34:30.095321Z`  

## Static pass/fail matrix

Machine-readable matrix: `static-matrix.json`; CSV projection: `pass-fail-matrix.csv`. Counts: 10 defects, 13 passes. Fleet40 overlap counts: {"fixed": 9, "new": 4, "residual": 6, "unchanged_pass": 4}.

| Check | Result | fleet40 overlap | Oracle reference | Rust reference | Finding |
|---|---:|---|---|---|---|
| `pass-round-button-diameter` | **pass** | unchanged-pass | InputBar.module.css:332-340,392-400 | input_bar.rs:754-763; metrics.rs composer::ROUND_BUTTON | w/h composer_metrics::ROUND_BUTTON (32), half-radius, centered flex |
| `pass-plus-artwork` | **pass** | unchanged-pass | InputBar.tsx:519; artwork.ts plus-outline medium | input_bar.rs:1130-1138; generated/icons.rs plus-outline | same icon name/weight/size and exact path data present |
| `pass-send-and-spinner-artwork` | **pass** | unchanged-pass | InputBar.tsx:581-590 | input_bar.rs:1216-1245; generated/icons.rs composer-send/sending exact | exact path assets remain embedded at 16px |
| `pass-stop-shape` | **pass** | unchanged-pass | InputBar.tsx:558-560,577-579 | input_bar.rs:1194-1217; generated/icons.rs stop-fill | stop-fill equivalent geometry |
| `fixed-primary-fill-token` | **pass** | fixed | InputBar.module.css:392-408,415-419; design-platform.css info tokens | input_bar.rs:763-786 | candidate uses palette.alias_button_info_fill and alias_button_info_hover |
| `fixed-disabled-opacity` | **pass** | fixed | InputBar.module.css:353-356,421-430 | input_bar.rs:773-779 | candidate implements exactly those three opacity branches |
| `fixed-continue-icon-scale` | **pass** | fixed | InputBar.tsx:585-587; InputBar.module.css:410-413 | input_bar.rs:1235-1242 | candidate applies Transformation::scale(size(1.5,1.5)) |
| `fixed-toolbar-layout-algorithm` | **pass** | fixed | InputBar.module.css:273-321,458-463; InputBar.tsx:506-547 | input_bar.rs:1145-1192,1267-1278 | candidate now uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded |
| `fixed-input-scrollport-cap` | **pass** | fixed | InputBar.module.css:142-151,182-202 | input_bar.rs:938-995 | input_surface now owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input |
| `fixed-accessory-row-renderer` | **pass** | fixed | InputBar.tsx:470; InputBar.module.css:127-132 | input_bar.rs:690-699,900-903,1063-1072 | InputBar now exposes an accessory renderer and lays it out with those measurements |
| `fixed-activity-expanded-layout` | **pass** | fixed | InputBar.tsx:506-547; InputBar.module.css:458-463 | input_bar.rs:1162-1192 | candidate hides tools and standard_controls, uses trailing flex_1, and gives the activity seat flex_1/min_w_0 |
| `fixed-notice-width-alignment` | **pass** | fixed | InputBar.module.css:2-11,42-52 | input_bar.rs:833-870 | candidate matches those centering, width, margin, and padding facts |
| `fixed-placeholder-clamp-and-color` | **pass** | fixed | InputBar.module.css:231-244,255-269 | input_bar.rs:916-986 | candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights; the editor placeholder is blanked |
| `defect-sending-progress-cursor-residual` | **fail** | residual | InputBar.module.css:421-431 | input_bar.rs:773-788 | opacity branches are fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer |
| `defect-spinner-reduced-motion-residual` | **fail** | residual | InputBar.module.css:433-445 | input_bar.rs:1225-1233 | normal duration is now 800ms, but there is no reduced-motion branch or fact in InputBar |
| `defect-compact-row-gap-container-residual` | **fail** | residual | InputBar.module.css:323-330 | input_bar.rs:1124-1128; layout.rs:58-83 | candidate chooses 8px from axis.composer_card_max_width <=560, a maximum-axis value rather than the actual row inline width; in a narrow nonembedded column the adaptive maximum can remain 712px while the rendered card/row is smaller |
| `defect-empty-hero-dock-height` | **fail** | residual | InputBar.module.css:13-33 | input_bar.rs:1281-1320 | dock_row is unconditional, always min_h(22px), and has no hero-empty suppression or font-delta term |
| `defect-claim-hint-placement` | **fail** | residual | InputBar.tsx:409-426; InputBar.module.css:210-220 | input_bar.rs:967-969 | candidate still appends hint as a separate sibling div after the editor inside input |
| `defect-model-seat-unwired` | **fail** | new | InputBar.tsx:538-544; oracle hero screenshot shows DeepSeek model trigger at trailing row | main.rs:18984-18999; input_bar.rs:1104-1111,1174-1180 | InputBar requests InputBarSlot::Model, but the production dsh-gpui render_slot closure handles only Overlay, Attachments, Permission, and Dock stats; no Model branch exists |
| `defect-plan-seat-unwired` | **fail** | new | InputBar.tsx:530-533 | main.rs:18984-18999; input_bar.rs:1089-1093,1145-1151 | InputBar requests InputBarSlot::Plan, but production never returns a plan element |
| `defect-hero-agent-preset-row-split` | **fail** | residual | ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700 | main.rs:19533-19551 | candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer |
| `defect-control-row-model-compaction-not-driven` | **fail** | new | InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291 | u125b/skeleton_model.rs:323-397; input_bar.rs:1267-1278; no production caller of observe_control_row/control_row_needs_compact | a platform-neutral observer model exists, but the native InputBar does not instantiate or feed it and exposes no compact fact to the model seat |
| `defect-permission-compact-hardcoded-off` | **fail** | new | PermissionSelect.module.css:69-91 (@container max-width:460 hides glyph-bearing trigger label) | main.rs:6493-6511; ui-permission-presets/u147b/view.rs session trigger compact branch | production projects PermissionSurface::Session with compact: false unconditionally |

## Residual/new defect details and reproduction

### `defect-sending-progress-cursor-residual` — residual

- Oracle expectation (InputBar.module.css:421-431): a disabled sending primary keeps opacity 1 and uses cursor: progress
- Candidate observation (input_bar.rs:773-788): opacity branches are fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer
- User impact: Sending can still look inactive/mouse-unaffordant compared with the oracle even though its fill no longer fades.
- Reproduction: Enter InputPhase::Sending and hover the primary button; inspect the cursor.

### `defect-spinner-reduced-motion-residual` — residual

- Oracle expectation (InputBar.module.css:433-445): spinner duration 800ms normally and 2400ms under prefers-reduced-motion
- Candidate observation (input_bar.rs:1225-1233): normal duration is now 800ms, but there is no reduced-motion branch or fact in InputBar
- User impact: Reduced-motion users still receive the full-speed spinner.
- Reproduction: Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.

### `defect-compact-row-gap-container-residual` — residual

- Oracle expectation (InputBar.module.css:323-330): the row container itself compacts tools/modes/trailing gaps to 8px at inline width <=560px
- Candidate observation (input_bar.rs:1124-1128; layout.rs:58-83): candidate chooses 8px from axis.composer_card_max_width <=560, a maximum-axis value rather than the actual row inline width; in a narrow nonembedded column the adaptive maximum can remain 712px while the rendered card/row is smaller
- User impact: Narrow windows can retain 12px gaps exactly where the oracle switches to 8px, so crowding/overflow still diverges in changed form.
- Reproduction: Resize a conversation so the actual card row is <=560px while resolve_content_width remains at its 680px floor; compare gaps.

### `defect-empty-hero-dock-height` — residual

- Oracle expectation (InputBar.module.css:13-33): hero dock is display:none when empty; docked row reserves 22px plus secondary font delta
- Candidate observation (input_bar.rs:1281-1320): dock_row is unconditional, always min_h(22px), and has no hero-empty suppression or font-delta term
- User impact: Empty hero composers still keep an extra strip below the card and vertical centering shifts.
- Reproduction: Open an empty hero composer with no dock/context-meter occupant and measure the space beneath the card.

### `defect-claim-hint-placement` — residual

- Oracle expectation (InputBar.tsx:409-426; InputBar.module.css:210-220): claim hint is generated inline after the last draft paragraph and hidden while composing
- Candidate observation (input_bar.rs:967-969): candidate still appends hint as a separate sibling div after the editor inside input
- User impact: Command ghost hints align as another block/run rather than inline after the command token, changing height and caret alignment.
- Reproduction: Type a bare claiming command such as /goal and compare ghost-hint position.

### `defect-model-seat-unwired` — new

- Oracle expectation (InputBar.tsx:538-544; oracle hero screenshot shows DeepSeek model trigger at trailing row): conversation.input.model is rendered inside standardControls for every session
- Candidate observation (main.rs:18984-18999; input_bar.rs:1104-1111,1174-1180): InputBar requests InputBarSlot::Model, but the production dsh-gpui render_slot closure handles only Overlay, Attachments, Permission, and Dock stats; no Model branch exists
- User impact: The model trigger is absent from the composer trailing row, so users cannot see or change the session model from the oracle position.
- Reproduction: Open/create a session and inspect the right side of the composer control row.

### `defect-plan-seat-unwired` — new

- Oracle expectation (InputBar.tsx:530-533): conversation.input.plan is rendered beside permission in the modes group when its feature occupant is active
- Candidate observation (main.rs:18984-18999; input_bar.rs:1089-1093,1145-1151): InputBar requests InputBarSlot::Plan, but production never returns a plan element
- User impact: Plan-mode state/control cannot appear in the composer mode row even when the feature is active.
- Reproduction: Enable plan mode in a session and inspect the mode chips beside Workspace Write.

### `defect-hero-agent-preset-row-split` — residual

- Oracle expectation (ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700): workspace chip, workspace menu, agent preset, and options are children of one flex row
- Candidate observation (main.rs:19533-19551): candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer
- User impact: Standard mode/agent preset drops to its own line instead of sharing the workspace row, adding vertical space and shifting the composer down.
- Reproduction: Open the blank-session hero and compare the workspace/Standard mode row with the oracle screenshot.

### `defect-control-row-model-compaction-not-driven` — new

- Oracle expectation (InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291): expanded tools/trailing demand is measured synchronously and data-model-compact collapses model text only when needed
- Candidate observation (u125b/skeleton_model.rs:323-397; input_bar.rs:1267-1278; no production caller of observe_control_row/control_row_needs_compact): a platform-neutral observer model exists, but the native InputBar does not instantiate or feed it and exposes no compact fact to the model seat
- User impact: Once a model seat is present it cannot switch text/icon form using the oracle crowding rule; long model names crowd or wrap incorrectly.
- Reproduction: Use a long model name in a narrowing row and compare the text-to-icon collapse point.

### `defect-permission-compact-hardcoded-off` — new

- Oracle expectation (PermissionSelect.module.css:69-91 (@container max-width:460 hides glyph-bearing trigger label)): permission label collapses to its mode glyph in a narrow composer row
- Candidate observation (main.rs:6493-6511; ui-permission-presets/u147b/view.rs session trigger compact branch): production projects PermissionSurface::Session with compact: false unconditionally
- User impact: Narrow composers keep long permission labels visible, consuming row width the oracle relinquish­es to fixed controls.
- Reproduction: Narrow the composer row below 460px with a glyph-bearing permission mode and compare label visibility.

## Fixed fleet40 items confirmed at exact candidate

The central26c6 visual parity merge did materially fix these composer regressions: primary fill token, disabled opacity, continue icon scale, broad toolbar structure, input scroll cap, accessory renderer, activity expansion layout, notice width alignment, and placeholder clamp/color. They are not counted as defects in this lane.

## Runtime evidence

Own runtime probe status: **blocked by serialized-lock contention**. The exact fresh binary was verified (`binary-verification.json`), but `/tmp/dsh44-runtime-lock` remained continuously owned by other fleet44 lanes from the first observed contention at `2026-11-29T05:28:25.171266Z` through `2026-11-29T05:37:05.090456Z`. The lane observed 21 owner transitions, restarted its waiter once with 20 ms polling to catch sub-second free windows, never acquired the lock, never launched `dsh-gpui`, and never stole another lane's lock. Details: `runtime-blocked.json`, `runtime-actions-first-pass.jsonl`, and `runtime-actions.jsonl`.

Cross-lane corroborating runtime evidence from the same exact candidate binary is included because it is directly on-point and was captured under the same fleet44 lock discipline minutes earlier:

| File | Provenance/time | Visual finding |
|---|---|---|
| `corroborating-fleet44-hero-composer-active-blank.png` | `composer-submit-draft-paste/screenshots/02-paste-line-endings.png`, taken `2026-11-29T05:32:54.810323Z`, sha256 `06cf8e0ea86bcf76ab567f8fc2f53e63be6c236c7ea4799995f7c74a61b4660d` | Hero composer shows only the plus and primary send controls. It lacks the oracle hero row's `Standard mode` agent-preset chip and lacks the oracle lower-row `Workspace Write` permission trigger and `DeepSeek-V4.1-Flash High` model trigger. |
| `corroborating-fleet44-docked-composer-active-session.png` | `composer-submit-draft-paste/screenshots/04-unicode-after-submit.png`, taken `2026-11-29T05:32:58.426277Z`, sha256 `55bb368a7266b904ea0feaccdddb80a9f0b64ebf592f6fe15edbde122b3eb310` | Docked active-session composer still shows only plus/send plus the stats dock (`1 turns 1 steps`); oracle session-only permission and model controls are absent. |

The corroborating launch used `/Users/devin/dsh-fleet44-runtime/dsh-gpui` pid 51927 at `2026-11-29T05:32:49.619557Z`; binary build time `2026-11-29T05:19:43.209565+00:00`, sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`. Full provenance is in `corroborating-runtime-provenance.json`; hashes are in `corroborating-screenshots.sha256`. These screenshots visually confirm the statically proven missing model/permission seat integration and hero agent-preset row split. They do not measure cursor/reduced-motion behavior, so those remain static-only residual findings.

## Artifact notes

- Exact source excerpts are in `candidate-*.txt` and `oracle-*.txt`.
- `commands.txt` records command families and the runtime serialization contract.
- `runtime-actions.jsonl` is the runtime probe event log; `runtime-actions-first-pass.jsonl` preserves the initial 5-second-poll contention attempt before the probe was restarted with sub-second polling.
- No binaries, node_modules, target directories, payload caches, or isolated-home state were copied into this artifact directory.
