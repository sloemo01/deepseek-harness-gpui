# fleet56 composer-icons-geometry-residual evidence

Lane: `composer-icons-geometry-residual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Immediate baseline compared: fleet55 candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript oracle HEAD)  
Verdict: **FAIL — 12 residual/changed defects, 13 passes**

## Runtime freshness and serialization

- `/Users/devin/dsh-fleet56-runtime/build-manifest.json` names candidate exactly `71192adb8480ad4c6102f808a241edc620829e61`; build time `2026-11-29T13:05:31.842708+00:00`.
- This lane verified `/Users/devin/dsh-fleet56-runtime/dsh-gpui` at `2026-11-29T13:07:26.298897Z`: sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, exactly matching the manifest; mtime `2026-11-29T13:05:31.715468Z`. See `binary-verification.json`.
- Exact-binary corroborating screenshot from lane `hero-session-list-visual`: lock acquired `2026-11-29T13:14:10.891649Z`, binary launched `2026-11-29T13:14:16.873664Z` as pid 60327, screenshot `01-full-initial-hero.png` taken `2026-11-29T13:14:28.103910Z`, lock released `2026-11-29T13:14:34.046405Z`; provenance/hashes in `corroborating-hero-runtime-provenance.json`.
- Crop `corroborating-crops/exact-candidate-hero-workspace-mode-rows.png` shows `workspace-target` on one row and `Standard mode` centered on a separate following row. Oracle crop `oracle-crops/oracle-hero-workspace-row-crop.png` shows both controls in one row. This is direct visual confirmation of `defect-hero-agent-preset-row-split`.
- Crop `corroborating-crops/exact-candidate-hero-composer-control-row.png` shows plus, Workspace Write, an extra leading data/model glyph before `Select model`, and circular primary send. Oracle crops `oracle-crops/oracle-hero-control-row-crop.png` / `oracle-model-trigger-normal-width-crop.png` have no normal-width leading model glyph. This directly confirms `defect-model-trigger-icon-seat-visible-always-present` while revalidating plus/send circular geometry passes. The runtime label is `Select model` because the isolated probe has no configured model; that does not weaken the glyph comparison because the candidate inserts `trigger_icon` unconditionally even for the unselected label, whereas the oracle normal trigger hides the icon.
- Secondary exact-binary crop `corroborating-crops/memory-light-composer-model-row-crop.png` from lane `memory-base-light` (lock `13:07:23Z`-`13:09:05Z`, screenshot `13:08:32Z`, same binary hash) independently confirms the leading model glyph. Its preview notice occludes left controls, so it is not used for plus/permission geometry.
- This lane's own serialized probe acquired `/tmp/dsh56-runtime-lock` at `2026-11-29T13:20:04.149004Z`, launched the verified binary at `2026-11-29T13:20:04.153855Z` as pid 77480, captured five screenshots through `2026-11-29T13:20:15.434222Z`, released the lock at `2026-11-29T13:20:16.475777Z`, and removed `/tmp/dsh56-composer-icons-geometry-runtime`. See `runtime-results.json`, `logs/runtime-actions.jsonl`, and `own-runtime-assessment.json`. Because this probe intentionally seeded no workspace records, it stayed at `Choose workspace`; its `01`/`02`/`03` labels overstate the reached state (`02` is byte-identical to `00`). It is used only for launch provenance and empty/unselected-workspace plus/send circular geometry (`own-crops/00-hero-empty-composer-control-row.png`), not for model/permission compaction, claim-hint placement, active docked geometry, or hero preset-row evidence.
- Related cross-lane evidence: `stop-click-cancel-residual` proves a separate upstream integration defect (its SCC-2): live `api-session/status` is not relayed, so a streaming composer can remain in idle-send state with no operative stop control. That critical defect is owned and counted by that lane, not duplicated in this lane’s 12-count. It means defects 11-12 here are conditional composer-control implementation defects for states where `InputBarFacts.running/interruptible` is true (including restored/list-derived running state); it does not repair the wrong stop asset or missing keep-focus branching.

## Exact-object comparison method

`validate_static.py` loaded only exact git objects through `git show <commit>:<path>`; mutable checkout state was not used. Outputs:
- `static-matrix.json`, `defects-and-passes.json` — machine-readable facts, exact file/line references, pass/fail rows
- `pass-fail-matrix-exact.csv` / `.json` — corrected exact pass/fail matrix
- `excerpts/` — numbered exact candidate/oracle excerpts
- `relevant-source-object-stability.json` — byte hashes compared with fleet55 candidate
- `focused-main-inputbar-stability.json` — focused comparisons of composer slot dispatch, permission compact construction, and hero workspace/agent-preset regions
- `central-delta-analysis.json`, `fleet55-to-candidate-relevant-full.diff`, `targeted-grep.log`

Post-fleet55 freshness result: only `input_bar.rs` and `main.rs` differ among the direct composer implementation objects. The entire `input_bar.rs` delta is one nonbehavioral `.debug_selector(|| "composer-card".into())`; composer slot dispatch, hardcoded `compact: false`, and the split hero workspace/agent-preset region in `main.rs` are text-identical to fleet55. `model_picker.rs`, permission view, control-row observer, width/layout, icons, icon renderer, model-selection domain, and metrics are byte-identical. The 32-file central delta does affect adjacent backend composer accounting and standalone Web agent-preset UI, but none of those edits repair the native composer geometry/icon/mode-row defects; see `central-delta-analysis.json`.

## Defect matrix (all fail at exact candidate)

| # | defect | fleet45 classification | oracle ref | Rust ref | current exact evidence |
|---|---|---|---|---|---|
| 1 | `defect-sending-progress-cursor-residual` | residual | `InputBar.module.css:430` | `input_bar.rs:654-704` | opacity branch exists, but no cursor-progress branch exists; enabled controls only receive cursor_pointer |
| 2 | `defect-spinner-reduced-motion-residual` | residual | `InputBar.module.css:437` | `input_bar.rs:1119-1133` | duration remains fixed at 800ms; InputBarFacts/render code have no reduced-motion fact or branch |
| 3 | `defect-compact-row-gap-container-residual` | residual | `InputBar.module.css:324` | `input_bar.rs:1031-1035; layout.rs:79-83; width.rs:51-56` | choice is based on composer_card_max_width <=560 while adaptive content width floors at 680 and card max is content+32 |
| 4 | `defect-empty-hero-dock-height` | residual | `InputBar.module.css:31` | `input_bar.rs:1180-1214` | dock_row is unconditional, always min_h(22px), has no hero-empty suppression/font-delta term, and uses axis.content_width rather than max-width:100% |
| 5 | `defect-claim-hint-placement` | residual | `InputBar.module.css:213; InputBar.tsx:489-505` | `input_bar.rs:878-882` | candidate appends hint as a separate sibling div after the editor |
| 6 | `defect-plan-seat-unwired` | residual | `InputBar.tsx:532` | `input_bar.rs:996-999; main.rs:19011-19047` | InputBar requests Plan but production render_slot still has no Plan branch |
| 7 | `defect-hero-agent-preset-row-split` | residual | `ConversationContent.tsx:123; ConversationRoot.module.css:690-700; oracle hero screenshot` | `main.rs:19711-19743` | workspace row contains only workspace chip/menu; agent_preset_seat remains the next vertical flex-column sibling before composer |
| 8 | `defect-control-row-model-compaction-not-driven` | residual | `control-row-layout.ts:13; InputBar.tsx:145-149; ModelSelect.module.css:69-80` | `skeleton_model.rs:393-397; model_picker.rs:653-678; targeted-grep.log` | observer exists but has no production caller in InputBar/main; no compact fact reaches ModelPicker |
| 9 | `defect-permission-compact-hardcoded-off` | residual | `PermissionSelect.module.css:94` | `main.rs:5928-5937; main.rs:6745-6755` | production still passes compact:false in both initial construction and projection even though view implements compact branch |
| 10 | `defect-model-trigger-icon-seat-visible-always-present` | residual-changed | `ModelSelect.tsx:521-528; ModelSelect.module.css:70` | `model_picker.rs:653-678` | candidate always inserts trigger_icon before always-visible model/effort text and has no hidden/compact branch; blank-key subdefect remains fixed because a real data-outline glyph renders |
| 11 | `defect-stop-glyph-wrong-asset` | residual | `InputBar.tsx:559` | `input_bar.rs:1101-1118; generated/icons.rs:337-341 versus generated/icons.rs:785-789` | InputBar still uses generic stop-fill (2.5..13.5 rounded square); exact composer-stop-exact asset exists but remains unused |
| 12 | `defect-stop-primary-keepfocus-regression` | post-fleet45-regression-residual | `InputBar.tsx:516 (all stop/primary buttons)` | `input_bar.rs:930-936; input_bar.rs:1101-1158` | candidate has no MouseButton::Left stop-propagation on independent or primary stop/primary controls |

## Passes revalidated

`pass-round-button-diameter`, `pass-plus-artwork`, `pass-send-and-spinner-artwork`, `fixed-primary-fill-token`, `fixed-disabled-opacity`, `fixed-continue-icon-scale`, `fixed-toolbar-layout-algorithm`, `fixed-input-scrollport-cap`, `fixed-accessory-row-renderer`, `fixed-activity-expanded-layout`, `fixed-notice-width-alignment`, `fixed-placeholder-clamp-and-color`, `fixed-model-seat-wiring`.

Fleet45 overlap counts: 10 fixed-remains-pass, 3 unchanged-pass, 10 residual, 1 residual-changed, 1 post-fleet45-regression-residual. No new composer defect was identified in the post-fleet55 central delta.

## Reproduction notes

1. Hero row geometry/model glyph: open a new-session hero composer. Current exact-binary crop shows workspace-target on its own row, Standard mode on the next row, plus/Workspace Write, a leading model glyph before Select model, and circular send. Compare the oracle crops. Reproduces defects 7 and 10 visually.
2. Narrow row: resize below the oracle compaction thresholds. Permission remains uncompact because `compact:false` is hardcoded; model text cannot collapse because the measured observer has no production caller; row gap uses composer card max width rather than actual inline row width. Reproduces defects 3, 8, 9.
3. Running/interruptible composer state: when `InputBarFacts.running/interruptible` is true (for example restored or list-derived running state), inspect/click stop. The generic stop asset and missing button-level mouse-down stop-propagation reproduce defects 11-12. In a freshly started live stream, the separate cross-lane SCC-2 status-relay defect may prevent the stop branch from appearing at all.
4. Sending state: inspect primary spinner/cursor. Fixed 800ms animation and no progress cursor reproduce defects 1-2.
5. Type a bare claiming command such as `/goal`; the hint is a separate block rather than inline pseudo-element. Reproduces defect 5.
6. Enable plan mode and inspect the mode row; no production `InputBarSlot::Plan` branch exists. Reproduces defect 6.

No product source, branch, commit, PR, or non-artifact file was modified. Temporary runtime state is confined to `/tmp/dsh56-composer-icons-geometry-runtime` and removed by the probe.
