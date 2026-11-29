# fleet57 composer-icons-geometry-residual evidence

Lane: `composer-icons-geometry-residual`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate baseline compared: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript oracle HEAD)  
Verdict: **FAIL — 12 residual/changed defects, 13 passes**

## Runtime freshness and serialization

- `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names candidate exactly `4265dcaee0524760e053106a80a1dab890e3831f`; build time `2026-11-29T13:44:49.602918+00:00`.
- This lane verified `/Users/devin/dsh-fleet57-runtime/dsh-gpui` at `2026-11-29T13:50:39.323615Z`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, exactly matching the manifest; mtime `2026-11-29T13:44:49.500071Z`. See `binary-verification-full.json`.
- Exact-candidate serialized corroboration from lane `memory-base-light`: lock acquired `2026-11-29T13:55:56Z`, first `dsh-gpui` process sample `2026-11-29T13:55:57Z` (pid 20725, 25 ms after exec), screenshot `2026-11-29T13:57:04Z`, lock released `2026-11-29T13:57:58Z`. The source binary hash is the same manifest hash. Provenance: `corroborating-runtime-provenance.json`.
- Crop `corroborating-crops/memory-light-composer-model-row-crop.png` shows a leading data/model glyph before `Select model` at normal width and the circular primary send button. Compare `oracle-crops/oracle-hero-control-row-crop.png` / `oracle-crops/oracle-model-trigger-normal-width-crop.png`, where the normal-width oracle trigger hides that glyph. This visually confirms `defect-model-trigger-icon-seat-visible-always-present` and corroborates the send-button geometry passes. The source Preview Notice occludes left-side controls, so the crop is not used for plus/permission or hero workspace-row conclusions.
- Exact-candidate serialized corroboration from lane `runtime-smoke-version-preview`: lock acquired `2026-11-29T14:02:34Z`, binary launched `2026-11-29T14:02:35.626437Z` as pid 32373, clean post-modal window screenshot `2026-11-29T14:03:07.966558Z`, center crop `2026-11-29T14:03:08.335156Z`. Provenance: `corroborating-hero-runtime-provenance.json`.
- Crops `corroborating-crops/exact-candidate-hero-workspace-mode-rows.png` and `corroborating-crops/exact-candidate-hero-composer-control-row.png` directly show `default-workspace` on one row, `Standard mode` centered on a following row, circular plus, Workspace Write, the extra leading data/model glyph before `Select model`, and circular primary send. Compare oracle crops `oracle-crops/oracle-hero-workspace-row-crop.png` and `oracle-crops/oracle-hero-control-row-crop.png`: the oracle keeps workspace/Standard mode in one row and hides the normal-width model glyph. This visually confirms defects 7 and 10 plus the circular icon geometry passes.
- This lane did not bypass or steal `/tmp/dsh57-runtime-lock`. Its own waiter never launched the app before exact-candidate cross-lane visual evidence became sufficient; `logs/runtime-actions.jsonl` records only lock observations. No temporary runtime profile was created by this lane.

## Exact-object comparison method

`validate_static.py` loaded only exact git objects through `git show <commit>:<path>`; mutable checkout state was not used. Outputs: `static-matrix.json`, `defects-and-passes.json`, `pass-fail-matrix-exact.*`, numbered exact excerpts in `excerpts/`, `relevant-source-object-stability.json`, `focused-main-inputbar-stability.json`, `central-delta-analysis.json`, and `targeted-grep.log`.

Post-fleet56 result: **0 of the direct native-GPUI composer implementation files changed**. All 11 tracked implementation objects are byte-identical to fleet56 central7119: `icon_renderer, icons, input_bar, layout, main, metrics, model_domain, model_picker, permission_view, skeleton_model, width_model`. Focused snippets for slot dispatch, permission compact construction, hero row composition, control-row gap, stop/primary buttons, and model trigger are also text-identical. The broader 25-file delta includes Web `browser_app.rs`/`browser_shell.css` changes for failed-turn context/error layout, browser time-zone prompts, approvals, and process rows; those are adjacent Web implementation files, not the native GPUI composer surface, and their hunks do not repair the tracked native defects. The `Cargo.lock` delta only adds `dsh-client-remote-connection` and changes no GPUI/rendering dependency version (`cargo-lock-diff.txt`). See `central-delta-analysis.json`.

## Defect matrix (all fail at exact candidate)

| # | defect | fleet45 classification | oracle ref | Rust ref | current exact evidence |
|---|---|---|---|---|---|
| 1 | `defect-sending-progress-cursor-residual` | residual | `InputBar.module.css:430` | `input_bar.rs:654` | opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer |
| 2 | `defect-spinner-reduced-motion-residual` | residual | `InputBar.module.css:437` | `input_bar.rs:1121` | duration remains fixed at 800ms; InputBarFacts/render code have no reduced-motion fact or branch |
| 3 | `defect-compact-row-gap-container-residual` | residual | `InputBar.module.css:324` | `input_bar.rs:1031; layout.rs:82; width.rs:51` | choice is based on composer_card_max_width <=560 while adaptive content width floors at 680 and card max is content+32 |
| 4 | `defect-empty-hero-dock-height` | residual | `InputBar.module.css:31` | `input_bar.rs:1180` | dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100% |
| 5 | `defect-claim-hint-placement` | residual | `InputBar.module.css:213; InputBar.tsx:489-505` | `input_bar.rs:880` | candidate appends hint as a separate sibling div after the editor |
| 6 | `defect-plan-seat-unwired` | residual | `InputBar.tsx:532` | `input_bar.rs:997; main.rs:19020` | InputBar requests Plan but production render_slot still has no Plan branch |
| 7 | `defect-hero-agent-preset-row-split` | residual | `ConversationContent.tsx:123; ConversationRoot.module.css:690-700; oracle hero screenshot` | `main.rs:19728` | workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer |
| 8 | `defect-control-row-model-compaction-not-driven` | residual | `control-row-layout.ts:13; InputBar.tsx:145-149; ModelSelect.module.css:69-80` | `skeleton_model.rs:395; model_picker.rs:653` | observer exists but has no production caller in InputBar/main; no compact fact reaches ModelPicker |
| 9 | `defect-permission-compact-hardcoded-off` | residual | `PermissionSelect.module.css:94` | `main.rs:5933; main.rs:6751` | production still passes compact:false in both initial construction and projection even though view implements compact branch |
| 10 | `defect-model-trigger-icon-seat-visible-always-present` | residual-changed | `ModelSelect.tsx:521-528; ModelSelect.module.css:70` | `model_picker.rs:653` | candidate always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch; blank-key subdefect remains fixed because a real data-outline glyph renders |
| 11 | `defect-stop-glyph-wrong-asset` | residual | `InputBar.tsx:559` | `input_bar.rs:1103; generated/icons.rs:337 versus generated/icons.rs:785` | InputBar still uses generic stop-fill (2.5..13.5 rounded square); exact composer-stop-exact asset exists but remains unused |
| 12 | `defect-stop-primary-keepfocus-regression` | post-fleet45-regression-residual | `InputBar.tsx:516 (all stop/primary buttons)` | `input_bar.rs:1103; input_bar.rs:1100-1157` | candidate has no MouseButton::Left stop-propagation on independent or primary stop/primary controls |

## Passes revalidated

`pass-round-button-diameter`, `pass-plus-artwork`, `pass-send-and-spinner-artwork`, `fixed-primary-fill-token`, `fixed-disabled-opacity`, `fixed-continue-icon-scale`, `fixed-toolbar-layout-algorithm`, `fixed-input-scrollport-cap`, `fixed-accessory-row-renderer`, `fixed-activity-expanded-layout`, `fixed-notice-width-alignment`, `fixed-placeholder-clamp-and-color`, `fixed-model-seat-wiring`.

Fleet45 overlap counts: 10 fixed-remains-pass, 3 unchanged-pass, 10 residual, 1 residual-changed, 1 post-fleet45-regression-residual. Revalidation classes: 10 fixed, 0 stale, 12 total residual/changed defects, 0 new. No new composer defect was identified in the post-fleet56 central delta.

## Reproduction notes

1. Hero row geometry/model glyph: open a new-session hero composer. Oracle crop shows workspace chip and Standard mode in one row and no normal-width leading model glyph; exact candidate source keeps agent preset as a separate vertical sibling and always inserts the model glyph. The current exact-binary runtime-smoke crop visually confirms both the split rows and the model glyph; memory-light independently corroborates the model glyph.
1. Narrow row: resize below the oracle compaction thresholds. Permission remains uncompact because `compact:false` is hardcoded; model text cannot collapse because the measured observer has no production caller; row gap uses composer card max width rather than actual inline row width. Reproduces defects 3, 8, 9.
1. Running/interruptible composer state: when `InputBarFacts.running/interruptible` is true, inspect/click stop. The generic stop asset and missing button-level mouse-down stop-propagation reproduce defects 11-12.
1. Sending state: inspect primary spinner/cursor. Fixed 800ms animation and no progress cursor reproduce defects 1-2.
1. Type a bare claiming command such as `/goal`; the hint is a separate block rather than inline pseudo-element. Reproduces defect 5.
1. Enable plan mode and inspect the mode row; no production `InputBarSlot::Plan` branch exists. Reproduces defect 6.

No product source, branch, commit, PR, or non-artifact file was modified. Temporary runtime state was not created by this lane; cross-lane runtime evidence is referenced by hash/provenance rather than copied wholesale.
