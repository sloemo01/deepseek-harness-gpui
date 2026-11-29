# fleet55 composer-icons-geometry-residual evidence

Lane: `composer-icons-geometry-residual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 12 residual/changed defects, 13 passes**

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` candidate is exactly `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; build time `2026-11-29T12:16:25.255056+00:00`.
- Verified `/tmp/dshcentralrel-target/release/dsh-gpui` at `2026-11-29T12:17:41.810055Z`: sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, matching the manifest. See `binary-verification.json`.
- This lane's probe never launched an app and never owned `/tmp/dsh55-runtime-lock`: the lock remained continuously owned by other fleet55 lanes, so the probe was terminated before acquisition and `/tmp/dsh55-composer-icons-geometry-runtime` was removed.
- Primary corroborating exact-candidate runtime evidence comes from fleet55 lane `hero-session-list-visual`, which acquired the lock at `2026-11-29T12:24:42.228274Z`, launched the manifest-matching binary at `2026-11-29T12:24:48.288783Z`, captured `01-full-initial-hero.png` at `2026-11-29T12:25:00.013089Z`, and released the lock at `2026-11-29T12:25:09.698964Z`. Provenance and hashes: `corroborating-runtime-provenance.json`.
- Crop `corroborating-crops/exact-candidate-hero-composer-row-hero-lane-crop.png` is direct visual evidence: workspace-target occupies one row, Standard mode is centered on a separate following row, and the composer control row shows plus, Workspace Write, a leading data/model glyph before “Select model”, and primary send. Compare oracle `oracle-crops/oracle-hero-workspace-row-crop.png` (workspace and Standard mode in one row) and `oracle-crops/oracle-model-trigger-normal-width-crop.png` (no leading normal-width model glyph). This corroborates defects 7 and 10 and confirms that the live permission chip is now visible in the candidate composer row.
- Secondary crop `corroborating-crops/exact-candidate-composer-memory-base-light-crop.png` from lane `memory-base-light` (lock `12:20:13Z`-`12:21:56Z`, screenshot `12:21:22Z`) independently shows the same leading model glyph; its preview notice occludes left-side controls, so it is not used for plus/permission geometry.

## Exact-object comparison method

`validate_static.py` loaded only exact git objects with `git show <commit>:<path>`; it did not inspect mutable checkout state. It emits:

- `static-matrix.json` — machine-readable facts, exact file/line refs, pass/fail rows
- `pass-fail-matrix.csv` — same rows in CSV
- `excerpts/` — numbered exact candidate/oracle source excerpts
- `relevant-source-object-stability.json` — byte hashes compared with fleet54 candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- `main-inputbar-slot-focused-stability.json` and `main-focused-snippet-stability.json` — focused comparisons for the only changed relevant file, `main.rs`
- `fleet54-to-candidate-relevant-diff.txt` and `fleet45-to-candidate-relevant-diff.txt`

Important freshness result: every relevant non-`main.rs` composer object (`input_bar.rs`, `model_picker.rs`, model-selection domain, permission view, layout/width, skeleton model, generated icons, icon renderer, metrics) is byte-identical to fleet54. `main.rs` changed elsewhere, but the focused composer slot dispatch snippets, permission `compact:false` snippets, and hero agent-preset vertical-child snippet are text-identical; the slot dispatch still has no `InputBarSlot::Plan` branch. Thus the fleet54 composer conclusions are revalidated at 973e2052 rather than copied.

## Defect matrix (all fail at exact candidate)

| # | defect | fleet45 classification | exact oracle ref | exact Rust ref | current evidence |
|---|---|---|---|---|---|
| 1 | sending progress cursor missing | residual | `InputBar.module.css:430` | `input_bar.rs:654` | oracle disabled sending primary uses `cursor: progress`; Rust has opacity branching but no progress cursor branch |
| 2 | spinner ignores reduced motion | residual | `InputBar.module.css:437` | `input_bar.rs:1120` | oracle 2400ms reduced-motion branch; Rust fixed `Duration::from_millis(800)` and no reduced-motion fact |
| 3 | compact row gap keyed to wrong width | residual | `InputBar.module.css:324` | `input_bar.rs:1030`; `layout.rs:82`; `width.rs:51` | oracle container query uses actual inline width <=560; Rust uses card max width derived from floored content width +32 |
| 4 | empty hero dock reserves height | residual | `InputBar.module.css:31` | `input_bar.rs:1179` | oracle `.hero .dock:empty` is `display:none`; Rust unconditionally appends `dock_row` with `min_h(22px)` |
| 5 | claim hint placed as separate block | residual | `InputBar.module.css:213`; `InputBar.tsx:489-505` | `input_bar.rs:880` | oracle pseudo-element is inline after last paragraph; Rust appends a sibling div after editor content |
| 6 | plan seat unwired in production | residual | `InputBar.tsx:532` | `input_bar.rs:996`; `main.rs:19015` | InputBar asks for Plan, but production slot dispatch branches only Attachments/Permission/Model/Dock and never Plan |
| 7 | hero agent preset split onto separate row | residual | `ConversationContent.tsx:123`; `ConversationRoot.module.css:690-700` | `main.rs:19705` | oracle puts workspace chip/menu and agent preset in one flex row; Rust appends agent preset as the next vertical sibling before composer |
| 8 | control-row model compaction not driven | residual | `control-row-layout.ts:13`; `ModelSelect.module.css:69-80` | `skeleton_model.rs:395`; `model_picker.rs:653` | observer algorithm exists, but neither InputBar nor main calls it and no compact fact reaches ModelPicker |
| 9 | permission compact hardcoded off | residual | `PermissionSelect.module.css:94` | `main.rs:5931`; `main.rs:6748` | both construction and projection pass `compact:false`, so narrow composers keep long labels |
| 10 | model trigger leading icon always present | residual-changed | `ModelSelect.tsx:521-528`; `ModelSelect.module.css:70` | `model_picker.rs:653` | Rust always inserts `trigger_icon` before always-visible text; oracle hides icon normally and uses it only as compact replacement. Fleet45 blank-seat aspect remains fixed because a real data-outline glyph renders; the visible-extra-glyph geometry defect is residual. Exact-binary crop confirms this visually. |
| 11 | stop uses wrong glyph asset | residual | `InputBar.tsx:559` | `input_bar.rs:1102`; `generated/icons.rs:337` versus `generated/icons.rs:785` | oracle rect is x/y=3,size=10,rx=3; Rust uses generic `stop-fill` while exact `composer-stop-exact` exists unused |
| 12 | stop/primary mouse-down keep-focus regression | post-fleet45 regression residual | `InputBar.tsx:516` plus stop/primary occurrences | `input_bar.rs:1102`; `input_bar.rs:1100-1157` | oracle stop/primary controls use `onMouseDown={keepFocus}`; Rust button controls lack the left-mouse stop-propagation handlers |

## Passes revalidated

`pass-round-button-diameter`, `pass-plus-artwork`, `pass-send-and-spinner-artwork`, `fixed-primary-fill-token`, `fixed-disabled-opacity`, `fixed-continue-icon-scale`, `fixed-toolbar-layout-algorithm`, `fixed-input-scrollport-cap`, `fixed-accessory-row-renderer`, `fixed-activity-expanded-layout`, `fixed-notice-width-alignment`, `fixed-placeholder-clamp-and-color`, `fixed-model-seat-wiring`.

Fleet45 overlap counts: 10 fixed-remains-pass, 3 unchanged-pass, 10 residual, 1 residual-changed, 1 post-fleet45-regression-residual.

## Oracle visual references

- `oracle-hero-composer-4b399c39.png` — full oracle hero/composer reference copied unchanged from fleet54 oracle evidence; oracle commit is still `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `oracle-crops/oracle-hero-workspace-row-crop.png` — workspace + Standard mode share one row.
- `oracle-crops/oracle-hero-control-row-crop.png` — normal composer control row.
- `oracle-crops/oracle-model-trigger-normal-width-crop.png` — model trigger has no leading data glyph at normal width.

## Reproduction notes

1. Hero/model glyph: open a new-session hero composer with a configured model. Compare the leading trigger glyph with oracle crop. Reproduces defect 10 visually.
2. Hero row geometry: inspect blank-session hero. Workspace chip/menu is on one row and Standard/agent preset is dropped to a separate following row, unlike oracle. Reproduces defect 7.
3. Narrow row: resize below the oracle compaction thresholds. Permission remains uncompact because `compact:false` is hardcoded; model text does not use measured `data-model-compact` logic; row gap uses composer card max width rather than actual inline row width. Reproduces defects 3, 8, 9.
4. Running session: enter an interruptible state and inspect/click stop. Generic stop asset and missing mouse-down keep-focus handling reproduce defects 11-12.
5. Sending state: inspect primary spinner/cursor. Fixed 800ms animation and missing progress cursor reproduce defects 1-2.
6. Type a bare claim command such as `/goal`; hint appears as separate block rather than inline pseudo-element. Reproduces defect 5.

No product source, branch, commit, PR, or non-artifact file was modified.
