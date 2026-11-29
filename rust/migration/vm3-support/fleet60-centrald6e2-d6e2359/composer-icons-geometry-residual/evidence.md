# composer-icons-geometry-residual — fleet60 centrald6e2 validation

## Verdict

**FAIL — 12 composer icon/geometry/model/mode-row defects remain residual at exact central commit `d6e23593aa48c69ef4e823a842eaddb61d2ad200`.** No new defect was identified in this lane and no tracked residual went stale; 13 fixed/unchanged parity rows remain passing.

This is not a blind fleet58 copy: every row was mechanically re-evaluated from exact git objects at `d6e23593` and oracle `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Fleet58 artifacts were used only as prior evidence and as the source of immutable oracle screenshots.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json`: candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, built at `2026-11-29T15:20:18.665153+00:00`; candidate match `True`.
- `dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, manifest hash/size matches `True/True`, mtime `2026-11-29T15:20:18.515532+00:00`.
- `dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, manifest hash/size matches `True/True`, mtime `2026-11-29T15:20:18.576134+00:00`.
- This lane verified the same hashes independently in `binary-verification.json` before any runtime use.
- This lane never acquired `/tmp/dsh60-runtime-lock` and therefore never launched `dsh`/`dsh-gpui`; it did not steal or bypass the lock. Its lock-waiting probe was terminated before temp-state creation (`logs/runtime-results.json`, `logs/runtime-actions.jsonl`).
- Direct visual corroboration is exact-candidate serialized runtime evidence from `hero-session-list-visual`: lock acquired `2026-11-29T15:24:27.388904Z`, `dsh-gpui` launched `2026-11-29T15:24:34.055818Z` from binary `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, screenshots taken `2026-11-29T15:24:45.315447Z/15:24:45.531241Z`, lock released `2026-11-29T15:24:52.207813Z`. Copied screenshot hashes match the source lane action log exactly (`corroborating-runtime-provenance.json`).

## Central delta since fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`

- Changed repository files: 25 (19 under `rust/`, 5 time-context plugin/docs/test files, and README); direct native composer implementation files changed: 0.
- `input_bar.rs`, `model_picker.rs`, permission view, control-row observer, width/layout, metrics, icon renderer/generated icons, and model-selection domain are byte-identical to fleet58 (`relevant-source-object-stability.json`).
- `main.rs` changed for Browser storage/workspace ownership and unrelated tests/host behavior, but focused visual host regions are byte-identical after line-shift normalization: composer `render_slot` closure, hero workspace/agent rows, and both permission compact blocks (`focused-main-inputbar-stability.json`, `main-725e-to-d6e2.diff`).
- `session-controller/src/units/u002/composer.rs` adds only a pre-step `scope_key` propagation field; it contains no native icon, button, spacing, alignment, or mode-row layout code. The TypeScript time-context change wraps its reminder in `<system-reminder>` and is model-context behavior, not composer geometry. Cargo.lock is unchanged (`cargo-lock-diff.txt`); full inventory is `full-central-delta-files.txt`.
- Runtime fallback text was `Select model` rather than a concrete model name. That is oracle-supported data state when no model is selected/catalog is absent (oracle ui-model-selection README line 32), so it is evidence of the current data state, not a geometry defect. The extra leading trigger icon remains visible even in that fallback state.

## Runtime/oracle visual comparison

`oracle-vs-candidate-hero-composer.png` stacks oracle above exact candidate. Compare `oracle-hero-composer-4b399c39.png` / `oracle-hero-composer-crop.png` with `corroborating-candidate-full-initial.png` / `corroborating-crops/exact-candidate-hero-composer-row-crop.png`. The oracle puts `Default workspace` and `Standard mode` in one horizontal row; the copied candidate runtime puts `workspace-target` on one line and `Standard mode` centered on the next. The oracle model trigger has no leading icon at normal width; candidate visibly prepends the small data/model glyph before `Select model` (and fleet58 showed the same icon before a concrete model label). Both show circular plus and circular blue primary/send controls, corroborating the passing geometry rows.

Visual evidence directly confirms: `defect-hero-agent-preset-row-split`, `defect-model-trigger-icon-seat-visible-always-present`, `pass-round-button-diameter`, `pass-plus-artwork`, and `pass-send-and-spinner-artwork`. All other rows are exact-object static evidence.

## Residual defects

| id | fleet45 overlap | oracle ref | rust ref | evidence | reproduction |
|---|---|---|---|---|---|
| `defect-sending-progress-cursor-residual` | residual | InputBar.module.css:430 | input_bar.rs:654 | opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer | Enter InputPhase::Sending and hover the primary button. |
| `defect-spinner-reduced-motion-residual` | residual | InputBar.module.css:437 | input_bar.rs:1121 | duration remains fixed at 800ms; InputBarFacts/render code have no reduced-motion fact or branch | Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence. |
| `defect-compact-row-gap-container-residual` | residual | InputBar.module.css:324 | input_bar.rs:1031; layout.rs:82; width.rs:51 | choice is based on composer_card_max_width <=560 while adaptive content width floors at 680 and card max is content+32 | Resize so actual card row is <=560px while width resolution remains at the floor; compare gaps. |
| `defect-empty-hero-dock-height` | residual | InputBar.module.css:31 | input_bar.rs:1180 | dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100% | Open an empty hero composer with no dock/context-meter occupant and measure below-card space. |
| `defect-claim-hint-placement` | residual | InputBar.module.css:213; InputBar.tsx:489-505 | input_bar.rs:880 | candidate appends hint as a separate sibling div after the editor | Type a bare claiming command such as /goal and compare ghost-hint position. |
| `defect-plan-seat-unwired` | residual | InputBar.tsx:532 | input_bar.rs:997; main.rs:19267 | InputBar requests Plan but production render_slot still has no Plan branch | Enable plan mode and inspect mode chips beside Workspace Write. |
| `defect-hero-agent-preset-row-split` | residual | ConversationContent.tsx:123; ConversationRoot.module.css:690-700; oracle hero screenshot | main.rs:19978 | workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer | Open blank-session hero and compare workspace/Standard mode row with oracle screenshot. |
| `defect-control-row-model-compaction-not-driven` | residual | control-row-layout.ts:13; InputBar.tsx:145-149; ModelSelect.module.css:69-80 | skeleton_model.rs:395; model_picker.rs:653 | observer exists but has no production caller in InputBar/main; no compact fact reaches ModelPicker | Use a long model name in a narrowing row and compare text-to-icon collapse point. |
| `defect-permission-compact-hardcoded-off` | residual | PermissionSelect.module.css:94 | main.rs:5990; main.rs:6810 | production still passes compact:false in both initial construction and projection even though view implements compact branch | Narrow composer row below 460px with glyph-bearing mode and compare label visibility. |
| `defect-model-trigger-icon-seat-visible-always-present` | residual-changed | ModelSelect.tsx:521-528; ModelSelect.module.css:70 | model_picker.rs:653 | candidate always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch; blank-key subdefect remains fixed because a real data-outline glyph renders | Open a session with a model selection and compare normal-width trigger with oracle; inspect the leading data glyph. |
| `defect-stop-glyph-wrong-asset` | residual | InputBar.tsx:559 | input_bar.rs:1103; generated/icons.rs:337 versus generated/icons.rs:785 | InputBar still uses generic stop-fill (2.5..13.5 rounded square); exact composer-stop-exact asset exists but remains unused | Put composer in interruptible or primary-stop state and compare glyph bounding box/radius. |
| `defect-stop-primary-keepfocus-regression` | post-fleet45-regression-residual | InputBar.tsx:516 (all stop/primary buttons) | input_bar.rs:1103; input_bar.rs:1100-1157 | candidate has no MouseButton::Left stop-propagation on independent or primary stop/primary controls | Start an interruptible turn and click independent/primary stop once; compare whether Stop click emits without a second click. |

## Passing checks

| id | fleet45 overlap | evidence |
|---|---|---|
| `pass-round-button-diameter` | unchanged-pass | ROUND_BUTTON=32 and half-radius/centered flex remain exact |
| `pass-plus-artwork` | unchanged-pass | exact M8 2V14 plus M2 8H14 path data present and used |
| `pass-send-and-spinner-artwork` | unchanged-pass | composer-send-exact and composer-sending-exact assets are exact and used |
| `fixed-primary-fill-token` | fixed-remains-pass | candidate uses palette.alias_button_info_fill and alias_button_info_hover |
| `fixed-disabled-opacity` | fixed-remains-pass | exact three opacity branches remain |
| `fixed-continue-icon-scale` | fixed-remains-pass | Transformation::scale(size(1.5,1.5)) remains |
| `fixed-toolbar-layout-algorithm` | fixed-remains-pass | flex_wrap/justify_between/standard_controls/hidden groups/trailing flex remain |
| `fixed-input-scrollport-cap` | fixed-remains-pass | input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and grow/input |
| `fixed-accessory-row-renderer` | fixed-remains-pass | accessory seam and measurements remain |
| `fixed-activity-expanded-layout` | fixed-remains-pass | expanded branches remain exact |
| `fixed-notice-width-alignment` | fixed-remains-pass | centering/width/margin/padding facts remain |
| `fixed-placeholder-clamp-and-color` | fixed-remains-pass | overlay placeholder box retains caption color, docked ellipsis, and hero two-line cap |
| `fixed-model-seat-wiring` | fixed-remains-pass | production returns model_seat for InputBarSlot::Model and InputBar places it in standard_controls |

## Machine-readable evidence index

- `static-matrix.json` — all facts, line references, pass/fail rows, and fleet45 counts.
- `pass-fail-matrix-exact.json` — exact normalized JSON matrix.
- `pass-fail-matrix-exact.csv` — exact normalized CSV matrix.
- `defects-and-passes.json` — defect/pass split.
- `excerpts/` — numbered exact candidate and oracle source excerpts.
- `targeted-grep.log` — observer, mouse-down, Plan, compact, cursor/reduced-motion grep evidence.
- `relevant-source-object-stability.json` — exact object hashes versus fleet58.
- `focused-main-inputbar-stability.json` — line-shift-normalized main.rs visual-region hashes.
- `central-delta-analysis.json` — per-file fleet58 to d6e2 classification.
- `binary-verification.json` — manifest/hash/size/mtime verification.
- `corroborating-runtime-provenance.json` — runtime screenshot provenance and hash matching.
- `oracle-source-object-hashes.json` — oracle exact git object hashes.
- `oracle-vs-candidate-hero-composer.png` — oracle/candidate visual stack.
- `corroborating-crops/exact-candidate-hero-composer-row-crop.png` — candidate hero/workspace/mode/composer crop.
- `corroborating-crops/exact-candidate-control-row-crop.png` — candidate control-row crop.
- `visual-derivatives.json` — derivative crop/composite hashes.
- `corroborating-candidate-hero-center.png` — candidate composer/hero crop.
- `corroborating-candidate-full-initial.png` — candidate full initial window.
- `oracle-hero-composer-4b399c39.png` — oracle reference screenshot.
- `oracle-hero-composer-crop.png` — oracle reference crop.
- `logs/runtime-results.json` — this lane lock serialization outcome.
- `full-central-delta-files.txt` — complete fleet58-to-d6e2 changed-file inventory.
- `commands.txt` — principal exact command log.

Generated at `2026-11-29T15:33:52.648371Z`.
