# composer-icons-geometry-residual evidence
Lane: `composer-icons-geometry-residual`  
Candidate exact object: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Immediate prior baseline object: `6839679c8d6163bd9a392e397c242a1b385b661f`  
fleet45 comparison object: `94dca89161d346718661593dcac0d0b06be36273`  
Oracle exact object: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T11:39:12.879841Z

## Verdict

**FAIL: 12 defects and 13 passes.** Exact-object mechanical comparison at candidate `4e9cc501` shows the same composer geometry/icon/mode-row defect set remains residual: 10 fleet45 defects are still residual, one fleet45 defect remains residual-but-changed, and the post-fleet45 stop/primary keep-focus regression remains residual. None of the post-fleet53 central changes cited for this candidate repairs the composer geometry seams in this lane. The stable-native-model-label change only alters which label text is resolved; it does not hide/reposition the unconditional leading model glyph, add compaction, or change row geometry.

## Method and exactness

All candidate facts were read with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path`; oracle facts were read with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`. The mutable parent checkout was not switched, no product source was edited, no commit/push/PR was made, and no cargo build/dependency install/test suite was run. Exact numbered excerpts are under `excerpts/`; the machine-readable matrix is `static-matrix.json` and the CSV projection is `pass-fail-matrix.csv`. `fleet53-to-candidate-relevant-diff.txt` and `relevant-source-object-stability.json` show what did and did not change since fleet53. Mechanical fact failures: `[]`.

Important object-stability evidence: `input_bar.rs`, `skeleton_model.rs`, `layout.rs`, `width.rs`, permission `view.rs`, ui-model-selection `mod.rs`, generated `icons.rs`, and ui-prelude `icons.rs` are byte-identical to fleet53. `model_picker.rs` changed only the composer display-choice fallback plus unit tests (visible in the diff); the trigger still unconditionally does `.child(trigger_icon)` before always-visible labels. `main.rs` changed in other areas but still has no Plan slot branch, still passes `compact:false` for permission, and still places `agent_preset_seat` as a sibling after the workspace-only row.

Oracle screenshot reference: `oracle-hero-composer-4b399c39.png`, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`. The key crop `oracle-crops/oracle-hero-control-row-crop.png` and normalized comparison crop `oracle-crops/oracle-model-trigger-normal-width-crop.png` show the oracle normal-width model trigger as text-only (`DeepSeek-V4.1-Flash High`) with no leading data glyph, and `oracle-crops/oracle-hero-workspace-row-crop.png` shows workspace and Standard mode in one row.

## Binary freshness and runtime evidence

Manifest binary: `/Users/devin/dsh-fleet54-runtime/dsh-gpui`  
Manifest candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (matches candidate: `True`)  
sha256: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0` (matches manifest: `True`)  
size: `59442784` (matches manifest: `True`)  
mtime: `2026-11-29T11:33:17.409582Z`  
manifest build time: `2026-11-29T11:33:17.537254+00:00`  
verified at: `2026-11-29T11:38:17.747019Z`

Runtime corroboration at the exact candidate comes from fleet54 lane `memory-payload-node-attribution`, whose launch metadata records the same binary hash and launch/screenshot times:

- launch: `2026-11-29T11:33:59.847857Z`, binary sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`
- screenshot: `2026-11-29T11:34:35.603927Z`, source sha256 `75bf5ff0d3639a7e554e5a97fea58017869f288ce14ed019c94cbb31573c25a6`
- crop: `corroborating-crops/exact-candidate-hero-model-trigger-memory-boot-crop.png` visibly shows a leading data/database glyph before `Select model`; the oracle hides that glyph in the normal-width trigger. The Preview Notice modal covers part of the composer, so this crop is used only for the uncovered model-trigger geometry, not for pass/fail of obscured controls. Full provenance is `corroborating-runtime-provenance.json`.

This lane also started its own serialized probe (`runtime_probe.py`) using `/tmp/dsh54-runtime-lock`, but terminated it before acquisition after repeated lock owners remained active; it never owned the lock, launched no app process, and left no isolated runtime tree. This is recorded in `runtime-results.json` and `logs/runtime-actions.jsonl`. No other lane lock was stolen. Because the static defects are exact-source mechanical mismatches and a same-manifest exact-candidate runtime screenshot independently corroborates the model-glyph geometry, the lane verdict is FAIL rather than runtime-blocked.

## Pass/fail matrix

Counts: **12 defects**, **13 passes**. fleet45 overlap counts: `{"fixed_remains_pass": 10, "post_fleet45_regression_residual": 1, "residual": 10, "residual_changed": 1, "unchanged_pass": 3}`.

| Check | Result | fleet45 overlap | Oracle reference | Rust reference | Candidate observation |
|---|---:|---|---|---|---|
| `pass-round-button-diameter` | **PASS** | unchanged-pass | InputBar.module.css:332-340,392-408 | input_bar.rs:654-704 | ROUND_BUTTON width/height, half-radius radius, centered flex remain exact |
| `pass-plus-artwork` | **PASS** | unchanged-pass | InputBar.tsx:508-520; artwork.ts plus-outline medium | input_bar.rs:1036-1044; generated/icons.rs:98-104 | same glyph/weight/size and exact M8 2V14 plus M2 8H14 path data present |
| `pass-send-and-spinner-artwork` | **PASS** | unchanged-pass | InputBar.tsx:580-590 | input_bar.rs:1117-1143; generated/icons.rs:770-782 | composer-send-exact and composer-sending-exact assets are exact and used |
| `fixed-primary-fill-token` | **PASS** | fixed-remains-pass | InputBar.module.css:392-408,415-419 | input_bar.rs:673-697 | candidate uses palette.alias_button_info_fill and alias_button_info_hover |
| `fixed-disabled-opacity` | **PASS** | fixed-remains-pass | InputBar.module.css:353-356,421-430 | input_bar.rs:683-689 | exact three opacity branches remain |
| `fixed-continue-icon-scale` | **PASS** | fixed-remains-pass | InputBar.tsx:585-587; InputBar.module.css:410-413 | input_bar.rs:1134-1141 | Transformation::scale(size(1.5,1.5)) remains |
| `fixed-toolbar-layout-algorithm` | **PASS** | fixed-remains-pass | InputBar.module.css:273-321,458-463; InputBar.tsx:506-547 | input_bar.rs:1051-1098,1160-1171 | flex_wrap/justify_between/standard_controls/hidden groups/trailing flex remain |
| `fixed-input-scrollport-cap` | **PASS** | fixed-remains-pass | InputBar.module.css:142-151,182-202 | input_bar.rs:901-908 | input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and grow/input |
| `fixed-accessory-row-renderer` | **PASS** | fixed-remains-pass | InputBar.tsx:470; InputBar.module.css:127-132 | input_bar.rs:813-816,969-978 | accessory seam and measurements remain |
| `fixed-activity-expanded-layout` | **PASS** | fixed-remains-pass | InputBar.tsx:506-547; InputBar.module.css:458-463 | input_bar.rs:1068-1098 | expanded branches remain exact |
| `fixed-notice-width-alignment` | **PASS** | fixed-remains-pass | InputBar.module.css:2-11,42-52 | input_bar.rs:720-785 | centering/width/margin/padding facts remain |
| `fixed-placeholder-clamp-and-color` | **PASS** | fixed-remains-pass | InputBar.module.css:231-244,255-269 | input_bar.rs:833-899 | overlay placeholder box retains caption color, docked ellipsis, and hero two-line cap |
| `fixed-model-seat-wiring` | **PASS** | fixed-remains-pass | InputBar.tsx:538-544 | main.rs:19060-19065; input_bar.rs:1010-1019,1084-1086 | production returns model_seat for InputBarSlot::Model and InputBar places it in standard_controls |
| `defect-sending-progress-cursor-residual` | **FAIL** | residual | InputBar.module.css:421-431 | input_bar.rs:683-698 | opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer |
| `defect-spinner-reduced-motion-residual` | **FAIL** | residual | InputBar.module.css:433-445 | input_bar.rs:1117-1133; InputBarFacts input_bar.rs:39-92 | duration remains fixed at 800ms; InputBarFacts and render code have no reduced-motion fact/branch (the fleet45 main.rs hardcoded-false citation is stale after refactor, but behavior is unchanged) |
| `defect-compact-row-gap-container-residual` | **FAIL** | residual | InputBar.module.css:323-330 | input_bar.rs:1030-1034; layout.rs:74-84; width.rs:51-57 | candidate still bases the choice on axis.composer_card_max_width <=560, while adaptive content width floors at 680 and card max is content+32 |
| `defect-empty-hero-dock-height` | **FAIL** | residual | InputBar.module.css:13-33 | input_bar.rs:1174-1213 | dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100% |
| `defect-claim-hint-placement` | **FAIL** | residual | InputBar.tsx:489-505; InputBar.module.css:210-220 | input_bar.rs:824-882 | candidate still appends hint as a separate sibling div after the editor |
| `defect-plan-seat-unwired` | **FAIL** | residual | InputBar.tsx:530-533 | main.rs:19051-19085; input_bar.rs:985-999,1055-1057 | InputBar requests Plan but production render_slot still has no Plan branch |
| `defect-hero-agent-preset-row-split` | **FAIL** | residual | ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot | main.rs:19733-19750 | workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer |
| `defect-control-row-model-compaction-not-driven` | **FAIL** | residual | InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80 | skeleton_model.rs:323-397; input_bar.rs:1160-1171; model_picker.rs:653-707 | observer exists but has no production caller in InputBar; InputBar exposes no compact fact and ModelPicker has no compact branch |
| `defect-permission-compact-hardcoded-off` | **FAIL** | residual | PermissionSelect.module.css:87-97 | main.rs:5987-5992,6803-6810; ui-permission-presets/view.rs:396 | production still passes compact:false in both initial construction and projection even though view implements compact branch |
| `defect-model-trigger-icon-seat-visible-always-present` | **FAIL** | residual-changed | ModelSelect.tsx:521-528; ModelSelect.module.css:69-80 | model_picker.rs:653-707; ui-model-selection/mod.rs:1655,2214; ui-prelude/icons.rs:90-132 | candidate still always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch. The fleet45 invalid blank-key subdefect is fixed: trigger_view now uses MODEL_COMMAND_ICON_GLYPH data-outline, so this is now a visible extra glyph rather than a blank 16px seat. |
| `defect-stop-glyph-wrong-asset` | **FAIL** | residual | InputBar.tsx:558-560,577-579 (rect x=3 y=3 width=10 height=10 rx=3) | input_bar.rs:1100-1117; generated/icons.rs:337-342 versus unused exact asset generated/icons.rs:785-789 | InputBar still uses generic stop-fill (11x11 radius-1-style rounded square); exact composer-stop-exact asset exists but remains unused |
| `defect-stop-primary-keepfocus-regression` | **FAIL** | post-fleet45-regression-residual | InputBar.tsx:550-579: both stop buttons and primary use onMouseDown={keepFocus} | input_bar.rs:1100-1157; fleet45-to-candidate diff shows removal of MouseButton::Left stop-propagation at old input_bar.rs:1208,1257 | candidate has MouseButton::Left only for the card focus grab; the two stop/primary stop_propagation handlers present at fleet45 were removed |

## Defect details and reproduction

1. `defect-sending-progress-cursor-residual` — Sending still lacks the oracle progress affordance. Reproduction: Enter InputPhase::Sending and hover the primary button.
2. `defect-spinner-reduced-motion-residual` — Reduced-motion users still receive full-speed spinner motion. Reproduction: Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence.
3. `defect-compact-row-gap-container-residual` — Narrow rows can retain 12px gaps where oracle switches to 8px. Reproduction: Resize so actual card row is <=560px while width resolution remains at the floor; compare gaps.
4. `defect-empty-hero-dock-height` — Empty hero composers still keep an extra strip and vertical centering shifts. Reproduction: Open an empty hero composer with no dock/context-meter occupant and measure below-card space.
5. `defect-claim-hint-placement` — Ghost hints align as another block rather than inline after the command token. Reproduction: Type a bare claiming command such as /goal and compare ghost-hint position.
6. `defect-plan-seat-unwired` — Plan-mode control cannot appear in the composer mode row. Reproduction: Enable plan mode and inspect mode chips beside Workspace Write.
7. `defect-hero-agent-preset-row-split` — Standard/agent preset drops to its own line, adding vertical space and shifting composer down. Reproduction: Open blank-session hero and compare workspace/Standard mode row with oracle screenshot.
8. `defect-control-row-model-compaction-not-driven` — Long model names cannot collapse using oracle crowding rules and will crowd/wrap incorrectly. Reproduction: Use a long model name in a narrowing row and compare text-to-icon collapse point.
9. `defect-permission-compact-hardcoded-off` — Narrow composers keep long permission labels visible and consume row width. Reproduction: Narrow composer row below 460px with glyph-bearing mode and compare label visibility.
10. `defect-model-trigger-icon-seat-visible-always-present` — Normal-width model trigger still carries an extra leading icon the oracle hides, shifting text and changing row width/alignment; compact replacement logic remains absent. Reproduction: Open a session with a model selection and compare normal-width trigger with oracle; inspect the leading data glyph.
11. `defect-stop-glyph-wrong-asset` — Stop artwork is larger and less rounded than oracle. Reproduction: Put composer in interruptible or primary-stop state and compare glyph bounding box/radius.
12. `defect-stop-primary-keepfocus-regression` — Stop/primary clicks can be swallowed or focus can jump compared with oracle when pressing composer buttons during a running session. Reproduction: Start an interruptible turn and click independent/primary stop once; compare whether Stop click emits without a second click.

## Fixed/stale/residual assessment versus fleet45 and fleet53

- Fixed remains fixed: the ten rows marked `fixed-remains-pass` still mechanically match the oracle: primary fill token, disabled opacity, continue scale, toolbar grouping, scrollport cap, accessory seam, expanded activity layout, notice width/alignment, placeholder clamp/color, and model-seat wiring.
- Unchanged passes remain passes: circular diameter/centering, plus artwork, and send/spinner artwork.
- The fleet45 blank model-icon-key subdefect remains fixed/stale: `MODEL_COMMAND_ICON_GLYPH` is valid `data-outline` at `ui-model-selection/mod.rs:1655,2214`, and artwork exists. The visible-always-present geometry defect is nevertheless still residual because `model_picker.rs:653-707` always inserts the icon and never implements the oracle display-variable/compact replacement behavior.
- The post-fleet45 stop/primary keep-focus regression is still residual, not new at 4e9cc501: `input_bar.rs` is byte-identical to fleet53 and still has only one `MouseButton::Left` use (the card focus grab at line 930), while both oracle stop/primary buttons use `onMouseDown={keepFocus}`.
- Post-fleet53 central work mentioned in the fleet brief does not alter these seams. In particular, native composer model-label stabilization is visible in `model_picker.rs` as `composer_display_choice`, but the diff shows no compaction/hidden-trigger geometry change.

## Artifact discipline / cleanup

Only scripts, JSON, text excerpts, logs, and PNG screenshots/crops are present. No binaries, node_modules, target directories, extraction trees, or isolated-home payload caches were copied. Temporary runtime state is confined to `/tmp/dsh54-composer-icons-geometry-runtime` and is removed by the probe `finally` path when the probe runs. The shared lock path is `/tmp/dsh54-runtime-lock`; this lane writes owner/pid inside it only after mkdir acquisition and removes it only after process-tree cleanup.
