# composer-icons-geometry-residual — fleet58 central725e validation

## Verdict

**FAIL — 12 residual composer defects remain at exact central commit `725e33f29b3c3e336fa9aade145c7de68d95701b`.** No new defect was identified in this lane. Thirteen previously fixed or unchanged parity checks remain passing.

This is not a blind fleet57 copy: every row was mechanically re-evaluated from exact git objects at 725e33f2 and oracle `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; fleet57 artifacts were used only as the prior baseline and as the source of the immutable oracle screenshot.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`, candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built at `2026-11-29T14:26:27.184922+00:00`.
- `dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, hash/size/mtime match: `True/True/True`.
- `dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, hash/size/mtime match: `True/True/True`.
- This lane never acquired `/tmp/dsh58-runtime-lock` and therefore never launched `dsh` or `dsh-gpui`; it did not steal or bypass the lock. The waiting probe observed five other owners across 47 polls and was terminated before creating temp state (`logs/runtime-results.json`).
- Direct visual corroboration comes from the serialized exact-candidate `stop-click-cancel-residual/auth-retry-policy-probe` runtime. Its log records lock acquisition `2026-11-29T14:34:14.780658Z`, `dsh-gpui` launch `2026-11-29T14:34:14.781481Z`, screenshot `01-initial.png` at `2026-11-29T14:34:33.641634Z`, and lock release `2026-11-29T14:34:46.432239Z`. The copied screenshot hash exactly matches the logged screenshot hash; provenance, action log, and hashes: `corroborating-runtime-provenance.json`, `corroborating-runtime-actions.jsonl`.

## Central delta since fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`

- Changed Rust files: 40; direct native composer implementation files changed: 0.
- `input_bar.rs`, `model_picker.rs`, permission view, control-row observer, width/layout, metrics, icon renderer/generated icons, and model-selection domain are byte-identical to fleet57 (`relevant-source-object-stability.json`).
- `main.rs` changed, but focused host regions are byte-identical after line-shift normalization: composer `render_slot` closure, hero workspace/agent rows, and both permission compact blocks (`focused-main-inputbar-stability.json`, `main-4265-to-725e.diff`).
- Session-controller composer/profile-model changes are data projection logic, not icon/geometry/mode-row layout. Web composer changes are adjacent Web surface changes, not native GPUI rendering. Cargo.lock adds workspace-change/WebKit dependency edges only; no GPUI/rendering dependency version changed (`cargo-lock-diff.txt`).

## Runtime/oracle visual comparison

`oracle-vs-candidate-hero-composer.png` stacks oracle above exact candidate. The oracle crop shows `Default workspace` and `Standard mode` in one row; candidate shows `default-workspace` on one line and `Standard mode` centered on the next. The oracle model trigger has text only at normal width; candidate visibly prepends the data/model glyph before `DeepSeek-V4.1-Flash`. Both show the circular plus and circular blue send/primary button, corroborating those passing geometry rows.

Visual evidence directly confirms: `defect-hero-agent-preset-row-split`, `defect-model-trigger-icon-seat-visible-always-present`, `pass-round-button-diameter`, `pass-plus-artwork`, and `pass-send-and-spinner-artwork`. All other rows are exact-object static evidence.

## Residual defects

| id | fleet45 overlap | oracle ref | rust ref | evidence | reproduction |
|---|---|---|---|---|---|
| `defect-sending-progress-cursor-residual` | residual | InputBar.module.css:430 | input_bar.rs:654 | opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer | Enter InputPhase::Sending and hover the primary button. |
| `defect-spinner-reduced-motion-residual` | residual | InputBar.module.css:437 | input_bar.rs:1121 | duration remains fixed at 800ms; InputBarFacts/render code have no reduced-motion fact or branch | Enable reduced motion, enter InputPhase::Sending, and measure rotation cadence. |
| `defect-compact-row-gap-container-residual` | residual | InputBar.module.css:324 | input_bar.rs:1031; layout.rs:82; width.rs:51 | choice is based on composer_card_max_width <=560 while adaptive content width floors at 680 and card max is content+32 | Resize so actual card row is <=560px while width resolution remains at the floor; compare gaps. |
| `defect-empty-hero-dock-height` | residual | InputBar.module.css:31 | input_bar.rs:1180 | dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100% | Open an empty hero composer with no dock/context-meter occupant and measure below-card space. |
| `defect-claim-hint-placement` | residual | InputBar.module.css:213; InputBar.tsx:489-505 | input_bar.rs:880 | candidate appends hint as a separate sibling div after the editor | Type a bare claiming command such as /goal and compare ghost-hint position. |
| `defect-plan-seat-unwired` | residual | InputBar.tsx:532 | input_bar.rs:997; main.rs:19218 | InputBar requests Plan but production render_slot still has no Plan branch | Enable plan mode and inspect mode chips beside Workspace Write. |
| `defect-hero-agent-preset-row-split` | residual | ConversationContent.tsx:123; ConversationRoot.module.css:690-700; oracle hero screenshot | main.rs:19929 | workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer | Open blank-session hero and compare workspace/Standard mode row with oracle screenshot. |
| `defect-control-row-model-compaction-not-driven` | residual | control-row-layout.ts:13; InputBar.tsx:145-149; ModelSelect.module.css:69-80 | skeleton_model.rs:395; model_picker.rs:653 | observer exists but has no production caller in InputBar/main; no compact fact reaches ModelPicker | Use a long model name in a narrowing row and compare text-to-icon collapse point. |
| `defect-permission-compact-hardcoded-off` | residual | PermissionSelect.module.css:94 | main.rs:5970; main.rs:6790 | production still passes compact:false in both initial construction and projection even though view implements compact branch | Narrow composer row below 460px with glyph-bearing mode and compare label visibility. |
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
- `pass-fail-matrix-exact.json` / `.csv` — exact normalized matrix.
- `defects-and-passes.json` — defect/pass split.
- `excerpts/` — exact numbered candidate and oracle source excerpts.
- `targeted-grep.log` — observer, mouse-down, Plan, compact, cursor/reduced-motion grep evidence.
- `relevant-source-object-stability.json` — exact object hashes vs fleet57.
- `focused-main-inputbar-stability.json` — line-shift-normalized main.rs visual-region hashes.
- `central-delta-analysis.json` — per-file fleet57→725e classification.
- `binary-verification.json` — manifest/hash/size/mtime verification.
- `corroborating-runtime-provenance.json` — runtime screenshot provenance and hashes.
- `oracle-source-object-hashes.json` — oracle exact git object and screenshot hashes.
- `oracle-vs-candidate-hero-composer.png` — oracle/candidate visual stack.
- `logs/runtime-results.json` — lock serialization outcome for this lane.
- `commands.txt` — principal exact command log.

Generated at `2026-11-29T14:41:09.323045Z`.
