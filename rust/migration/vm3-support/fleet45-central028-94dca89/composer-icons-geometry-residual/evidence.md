# composer-icons-geometry-residual evidence

Lane: `composer-icons-geometry-residual`  
Candidate exact object: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration)  
Oracle exact object: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T06:15:40.408609Z

## Method

All Rust facts were read with `git show 94dca89161d346718661593dcac0d0b06be36273:path`; oracle facts were read with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`. The mutable parent checkout was not switched. No product source was edited and no build/test/dependency installation was run. Exact source excerpts are under `excerpts/`; the full machine-readable matrix is `static-matrix.json` and the CSV projection is `pass-fail-matrix.csv`.

A focused diff from fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` to this candidate (`fleet44-to-fleet45-relevant-diff.txt`) shows the relevant central028 delta is model-picker wiring/implementation only: `main.rs` gained the `InputBarSlot::Model` branch and `model_picker.rs` was added. `input_bar.rs` and the permission view did not change in that diff. Consequently unchanged fleet44 InputBar findings were revalidated mechanically rather than assumed fixed.

## Binary freshness

Manifest binary: `/Users/devin/dsh-fleet45-runtime/dsh-gpui`  
sha256: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` (manifest match: `True`)  
mtime: `2026-11-29T06:01:22.634499Z`  
manifest build time: `2026-11-29T06:01:22.763363+00:00`  
verified at: `2026-11-29T06:07:03.998075Z`  
manifest candidate match: `True`

## Runtime evidence status

The lane's own serialized probe (`runtime_probe.py`) was started after binary verification and used mkdir lock `/tmp/dsh45-runtime-lock` without stealing another lane's lock. The lock remained continuously owned by another fleet45 lane during the measurement window, so the probe was terminated before acquiring the lock or launching any process; `runtime-results.json` records `blocked-before-launch` at `2026-11-29T06:18:37.489340Z`, with lock owner `tool-rows-residual` pid 36164 at termination. Corroborating exact-candidate runtime evidence is already available from fleet45 lane `workspace-relaunch-autoselect`: it used the same manifest binary built at `2026-11-29T06:01:22.763363+00:00`, launched at `2026-11-29T06:09:44.369639Z`, and captured `02-round1-after-submit.png` (sha256 `df3a6106dcceffff3864125422f238d72cd20967cda7108e1c1d634fa6cd4aa5`). The small derivative `corroborating-crops/workspace-relaunch-active-composer-crop.png` (sha256 `ab55dd2591479f2bca9dd01bab8e32d0240426db18f0475c4f12159d22a4aa06`) shows the active docked composer with a visible `Select model` seat, corroborating that the fleet44 unwired-model-seat defect is fixed at runtime. It also shows no visible leading data glyph; static inspection explains why: the candidate nevertheless reserves an unconditional icon seat, but its key is invalid (`data-outline/regular` rather than exact glyph `data-outline`), so the seat renders as blank layout width. A second derivative, `corroborating-crops/workspace-relaunch-hero-composer-crop.png` (sha256 `4cddab73d0209fee26495cfe8043081db43de4185b8d5d4ea9d0a8489763c33f`, source `01-round1-ready.png` sha256 `49b6ac73f6d868b0df9aa50fefadf127d093e8fe6bde094277a5175ddb0772c2`), shows the hero workspace chip on one line and the composer on the next with no visible agent-mode chip in that startup configuration; the static row-split defect remains the exact-source root cause for the missing unified row.

Oracle reference crops:

- `oracle-hero-composer-4b399c39.png`, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`.
- `corroborating-crops/oracle-hero-workspace-row-crop.png`: workspace chip and Standard mode share one row.
- `corroborating-crops/oracle-hero-control-row-crop.png`: lower row contains plus, Workspace Write, model text/effort without a leading normal-state icon, and send.

## Static pass/fail matrix

Counts: **11 defects**, **13 passes**. fleet44 overlap counts: `{"fixed": 10, "new": 2, "residual": 8, "residual_changed": 1, "unchanged_pass": 3}`. Sanity failures: `[]`.

| Check | Result | fleet44 overlap | Oracle reference | Rust reference | Finding |
|---|---:|---|---|---|---|
| `pass-round-button-diameter` | **PASS** | unchanged-pass | InputBar.module.css:332-340,392-408 | input_bar.rs:744-794; ui-core/layout/metrics.rs:123-138 | w/h composer_metrics::ROUND_BUTTON (32), half-radius, centered flex remain exact |
| `pass-plus-artwork` | **PASS** | unchanged-pass | InputBar.tsx:508-520; artwork.ts plus-outline medium | input_bar.rs:1130-1138; generated/icons.rs:99-103 | same glyph/weight/size and exact M8 2V14 plus M2 8H14 path data present |
| `pass-send-and-spinner-artwork` | **PASS** | unchanged-pass | InputBar.tsx:580-590 | input_bar.rs:1215-1245; generated/icons.rs:771-782 | composer-send-exact and composer-sending-exact assets are exact and are the assets used |
| `fixed-primary-fill-token` | **PASS** | fixed | InputBar.module.css:392-408,415-419; design-platform info tokens | input_bar.rs:763-786 | candidate uses palette.alias_button_info_fill and alias_button_info_hover |
| `fixed-disabled-opacity` | **PASS** | fixed | InputBar.module.css:353-356,421-430 | input_bar.rs:773-779 | candidate implements exactly those three opacity branches |
| `fixed-continue-icon-scale` | **PASS** | fixed | InputBar.tsx:585-587; InputBar.module.css:410-413 | input_bar.rs:1235-1242 | candidate applies Transformation::scale(size(1.5,1.5)) |
| `fixed-toolbar-layout-algorithm` | **PASS** | fixed | InputBar.module.css:273-321,458-463; InputBar.tsx:506-547 | input_bar.rs:1145-1192,1267-1278 | candidate uses flex_wrap, justify_between, standard_controls, hidden groups, and trailing flex_1 while expanded |
| `fixed-input-scrollport-cap` | **PASS** | fixed | InputBar.module.css:142-151,182-202 | input_bar.rs:938-995 | input_surface owns max_h(TEXT_MAX_HEIGHT), overflow_y_scroll, margin-right, and contains grow/input |
| `fixed-accessory-row-renderer` | **PASS** | fixed | InputBar.tsx:470; InputBar.module.css:127-132 | input_bar.rs:690-699,900-903,1063-1072 | InputBar exposes an accessory renderer and lays it out with those measurements |
| `fixed-activity-expanded-layout` | **PASS** | fixed | InputBar.tsx:506-547; InputBar.module.css:458-463 | input_bar.rs:1162-1192 | candidate hides tools and standard_controls, uses trailing flex_1, and gives the activity seat flex_1/min_w_0 |
| `fixed-notice-width-alignment` | **PASS** | fixed | InputBar.module.css:2-11,42-52 | input_bar.rs:833-870 | candidate matches those centering, width, margin, and padding facts |
| `fixed-placeholder-clamp-and-color` | **PASS** | fixed | InputBar.module.css:231-244,255-269 | input_bar.rs:916-986 | candidate overlays an absolute caption-colored box with docked nowrap/ellipsis and hero max-height of two line heights; the editor placeholder is blanked |
| `fixed-model-seat-wiring` | **PASS** | fixed | InputBar.tsx:538-544; oracle hero screenshot shows the model trigger in standardControls | main.rs:6543-6595,19075-19079,19158-19164; input_bar.rs:1104-1111,1174-1180 | production now returns model_seat for InputBarSlot::Model and projects a ModelPicker; InputBar places it in standard_controls |
| `defect-sending-progress-cursor-residual` | **FAIL** | residual | InputBar.module.css:421-431 | input_bar.rs:773-788 | opacity branches are fixed, but no cursor-progress branch exists anywhere in input_bar.rs; enabled controls only receive cursor_pointer |
| `defect-spinner-reduced-motion-residual` | **FAIL** | residual | InputBar.module.css:433-445 | input_bar.rs:1225-1233; main.rs:20434 | normal duration remains 800ms; InputBar has no reduced-motion fact/branch and the shell hardcodes reduced_motion false |
| `defect-compact-row-gap-container-residual` | **FAIL** | residual | InputBar.module.css:323-330 | input_bar.rs:1124-1128; layout.rs:74-84; u117c/width.rs:51-57 | candidate chooses 8px from axis.composer_card_max_width <=560, but the nonembedded adaptive content width has a 680px floor, making the card maximum 712px even when the actual row is narrower |
| `defect-empty-hero-dock-height` | **FAIL** | residual | InputBar.module.css:13-33 | input_bar.rs:1281-1320 | dock_row is unconditional, always min_h(22px), has no hero-empty suppression, and omits the font-delta term; it also uses axis.content_width rather than the oracle max-width:100% |
| `defect-claim-hint-placement` | **FAIL** | residual | InputBar.tsx:489-505; InputBar.module.css:210-220 | input_bar.rs:827,911-919,967-969 | candidate still appends hint as a separate sibling div after the editor inside input |
| `defect-plan-seat-unwired` | **FAIL** | residual | InputBar.tsx:530-533 | main.rs:19147-19165; input_bar.rs:1089-1093,1145-1151 | InputBar requests InputBarSlot::Plan, but the production dsh-gpui render_slot closure still has no Plan branch |
| `defect-hero-agent-preset-row-split` | **FAIL** | residual | ConversationContent.tsx:123-147; ConversationRoot.module.css:690-700; oracle hero screenshot | main.rs:19653-19717 | candidate places workspace chip/menu in one row but appends agent_preset_seat as the next vertical flex-column sibling before the composer |
| `defect-control-row-model-compaction-not-driven` | **FAIL** | residual-changed | InputBar.tsx:145-149; control-row-layout.ts:10-29; InputBar.module.css:288-291; ModelSelect.module.css:69-80 | u125b/skeleton_model.rs:339-397; input_bar.rs:1267-1278; model_picker.rs:641-691 | the platform-neutral observer still has no production caller, InputBar exposes no compact fact, and ModelPicker has no compact text/icon branch |
| `defect-permission-compact-hardcoded-off` | **FAIL** | residual | PermissionSelect.module.css:87-97 (@container max-width:460 hides glyph-bearing trigger label) | main.rs:6520-6537; ui-permission-presets/u147b/view.rs:389-432 | production projects PermissionSurface::Session with compact: false unconditionally even though the view implements the compact branch |
| `defect-model-trigger-icon-seat-blank-always-present` | **FAIL** | new | ModelSelect.tsx:521-528; ModelSelect.module.css:69-80 | model_picker.rs:641-691; ui-model-selection/u142b/mod.rs:1636-1645; ui-prelude/icons.rs:90-98,118-132 | ModelPicker always inserts trigger_icon before the always-visible model label/effort; worse, trigger.icon is data-outline/regular while icon() expects the exact glyph data-outline, so the seat resolves no artwork/path and becomes a blank 16px layout box |
| `defect-stop-glyph-wrong-asset` | **FAIL** | new | InputBar.tsx:558-560,577-579 (rect x=3 y=3 width=10 height=10 rx=3) | input_bar.rs:1194-1217; generated/icons.rs:337-342 versus unused exact asset generated/icons.rs:785-789 | InputBar uses generic stop-fill (an 11x11, radius-1-style rounded square) even though composer-stop-exact exists and is unused |

## Defect details and reproduction

1. `defect-sending-progress-cursor-residual` — residual. Oracle `InputBar.module.css:421-431` gives `.primary[data-sending]:disabled` `cursor: progress`; candidate `input_bar.rs:773-788` has opacity but no progress cursor. Reproduce by entering `InputPhase::Sending` and hovering the primary.
2. `defect-spinner-reduced-motion-residual` — residual. Oracle `InputBar.module.css:433-445` slows the spinner to 2400ms under reduced motion; candidate keeps 800ms at `input_bar.rs:1225-1233`, no reduced-motion fact exists in InputBar, and the shell hardcodes `reduced_motion: false` at `main.rs:20434`.
3. `defect-compact-row-gap-container-residual` — residual. Oracle compacts group gaps when the actual row container is <=560px (`InputBar.module.css:323-330`). Candidate tests `axis.composer_card_max_width <= 560.0` (`input_bar.rs:1124-1128`), while the nonembedded adaptive content width floor is 680px (`u117c/width.rs:51-57`), so the maximum usually remains 712px even when the rendered row is narrow.
4. `defect-empty-hero-dock-height` — residual. Oracle hides an empty hero dock and reserves `22px + font delta` only docked (`InputBar.module.css:13-33`); candidate unconditionally appends `dock_row` with `.min_h(px(22.0))` at `input_bar.rs:1281-1320`.
5. `defect-claim-hint-placement` — residual. Oracle generates the hint inline after the last paragraph (`InputBar.module.css:210-220`); candidate appends a separate sibling div after the editor (`input_bar.rs:967-969`). Reproduce with `/goal ` in an active session.
6. `defect-plan-seat-unwired` — residual. InputBar requests `InputBarSlot::Plan` (`input_bar.rs:1089-1093`), but the production closure at `main.rs:19147-19165` still has no Plan branch.
7. `defect-hero-agent-preset-row-split` — residual. Oracle `ConversationContent.tsx:123-147` puts workspace chip/menu, agent preset, and options in one `.heroWorkspaceRow`; candidate appends `.child(self.agent_preset_seat.clone())` as the next vertical sibling at `main.rs:19716`, after the workspace row at `main.rs:19699-19715`.
8. `defect-control-row-model-compaction-not-driven` — residual and now user-visible because the model seat is wired. Oracle measures expanded demand synchronously (`control-row-layout.ts:10-29`) and sets `data-model-compact`; candidate has only an unused platform-neutral observer (`u125b/skeleton_model.rs:339-397`), no production caller in InputBar, and no compact branch in `model_picker.rs:641-691`.
9. `defect-permission-compact-hardcoded-off` — residual. Oracle hides glyph-bearing permission labels below a 460px row container (`PermissionSelect.module.css:87-97`); candidate implements the branch in `ui-permission-presets/u147b/view.rs:389-432` but production passes `compact: false` unconditionally at `main.rs:6526-6537`.
10. `defect-model-trigger-icon-seat-blank-always-present` — new. Oracle normal model trigger hides the data icon and shows text (`ModelSelect.module.css:69-80`); candidate always inserts `trigger_icon` before text (`model_picker.rs:641-660`). The icon key is `data-outline/regular` (`u142b/mod.rs:1636-1645`) while `icon()` expects exact glyph keys and builds `icons/{glyph}-{weight}.svg` (`ui-prelude/icons.rs:90-98,118-132`), so the slot resolves no real artwork and becomes a blank 16px layout box even in normal mode. This consumes width the oracle does not consume, and compact mode could not show the intended glyph.
11. `defect-stop-glyph-wrong-asset` — new. Oracle uses `<rect x="3" y="3" width="10" height="10" rx="3">` (`InputBar.tsx:558-560,577-579`). Candidate uses generic `stop-fill` at `input_bar.rs:1203,1217`, whose path is an 11x11 radius-1-style rounded square (`generated/icons.rs:337-342`), even though exact `composer-stop-exact` artwork exists unused at `generated/icons.rs:785-789`. The fleet44 pass row for stop shape was therefore stale/not mechanically correct.

## Fixed fleet44 defects

`defect-model-seat-unwired` is fixed statically and corroborated at runtime: production now returns `model_seat` for `InputBarSlot::Model` at `main.rs:19161-19163`, projects the picker at `main.rs:6590-6595`, and the exact-candidate corroborating active-composer crop shows `Select model` in the trailing row. The other carried-forward fixed rows in the matrix remain fixed.

## Artifact discipline / cleanup

Only scripts, JSON, text excerpts, logs, and small PNG screenshots/crops are present in this artifact directory. No binaries, node_modules, extraction trees, target directories, or isolated-home payload caches were copied. The runtime probe deletes `/tmp/dsh45-composer-icons-geometry-runtime` in its `finally` path. Temporary corroborating crops are derivatives only.
