# composer-icons-geometry-residual evidence (fleet47)

Lane: `composer-icons-geometry-residual`
Candidate exact object: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation`, centraleb integration, committed 2026-11-28T22:45:02-08:00)
Oracle exact object: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript oracle checkout, unchanged since fleet45)
fleet45 baseline: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/composer-icons-geometry-residual` (11 defects)

## Method

All Rust facts read with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:path` into a read-only scratch dir (`/tmp/f47-cig`, deleted after use); the mutable parent checkout was never switched and no product source was edited. Oracle facts read from the oracle checkout pinned at `4b399c39`.

Key structural fact: of the nine composer-relevant files, **eight are blob-identical** (same git object id) between the fleet45 candidate `94dca89` and this candidate — `input_bar.rs`, `model_picker.rs`, `generated/icons.rs`, `width.rs`, `skeleton_model.rs`, `u147b/view.rs` (permission), `u142b/mod.rs` (model selection), `ui-prelude/icons.rs`, `ui-core/layout/metrics.rs`. Only `rust/apps/dsh-gpui/src/main.rs` changed. Its full diff hunk list was scanned: the composer-relevant hunks (render_slot closure, hero row, permission surface construction, reduced-motion wiring) were revalidated line-by-line at the new line numbers, and the only composer-relevant behavioral delta found is an *added* `section.set_reduced_motion(false, cx)` at main.rs:20620 — hardcoded off in one more place, not a fix. The central `eb495ec3` visual-parity merge did not touch the composer icon/geometry/compaction surface.

Consequently every fleet45 defect rooted in the identical files is mechanically still present, and every main.rs-rooted defect was re-verified at exact new line numbers. Nothing was assumed fixed by commit message or adjacency.

## Binary freshness

Manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`, candidate_commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28`, built_at `2026-11-29T06:54:46.166035+00:00`.
`/Users/devin/dsh-fleet47-runtime/dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d` — matches manifest. See `binary-verification.json`.

## Verdict: all 11 fleet45 defects RESIDUAL at a70f8725; no fixed, no new defects in scope

| # | Defect | fleet47 status | Exact evidence at a70f8725 |
|---|---|---|---|
| 1 | defect-sending-progress-cursor-residual | residual | input_bar.rs:773-791 — opacity branches present, no cursor-progress anywhere in file; only `cursor_pointer` (line 781). Oracle InputBar.module.css:428-430 requires `cursor: progress` |
| 2 | defect-spinner-reduced-motion-residual | residual | input_bar.rs:1227 hardcodes `Duration::from_millis(800)`; no reduced-motion branch in InputBar; main.rs:20620 and 20651 hardcode reduced_motion false. Oracle InputBar.module.css:433-445 requires 2400ms under prefers-reduced-motion |
| 3 | defect-compact-row-gap-container-residual | residual | input_bar.rs:1124 still `axis.composer_card_max_width <= 560.0`; width.rs:56 floor `(column_width * 0.64).min(880.0).max(680.0)` keeps card max ~712px for narrow rows. Oracle InputBar.module.css:323-330 containers on actual row width |
| 4 | defect-empty-hero-dock-height | residual | input_bar.rs:1286-1320 — dock_row unconditional `.min_h(px(22.0))`, no hero-empty suppression, no font-delta term, width basis `axis.content_width` instead of oracle `max-width:100%`. Oracle InputBar.module.css:13-33 (`display:none` for `.hero .dock:empty`, `calc(22px + font-delta)` only docked) |
| 5 | defect-claim-hint-placement | residual | input_bar.rs:967-968 still appends hint as separate sibling `div` after the editor. Oracle InputBar.tsx:489-505 / InputBar.module.css:210-220 inline after last paragraph. Reproduce: type `/goal ` in an active session |
| 6 | defect-plan-seat-unwired | residual | input_bar.rs:1090 still requests `InputBarSlot::Plan`; main.rs:19304-19321 production render_slot closure handles only Overlay/Attachments/Permission/Model then falls through to stats_renderer — no Plan branch |
| 7 | defect-hero-agent-preset-row-split | residual | main.rs:19856-19873 — workspace chip row div, then `.child(self.agent_preset_seat.clone())` as the NEXT vertical sibling, then the composer. Oracle ConversationContent.tsx:123-147 places workspace chip/menu + agent preset + options in one `.heroWorkspaceRow` |
| 8 | defect-control-row-model-compaction-not-driven | residual | `ControlRowObserver`/`observe_control_row`/`control_row_needs_compact` (skeleton_model.rs:339-397) have ZERO production callers — grep across main.rs, input_bar.rs, model_picker.rs is empty. input_bar.rs:1267-1278 control row has no compact fact; model_picker.rs has no compact branch at all. Oracle control-row-layout.ts:10-29 measures expanded demand synchronously and sets data-model-compact |
| 9 | defect-permission-compact-hardcoded-off | residual | main.rs:5902-5905 and 6729-6732 — BOTH `PermissionSurface::Session` constructions pass `compact: false` unconditionally; u147b/view.rs:396,430 implements the compact branch but it is never driven. Oracle PermissionSelect.module.css:87-97 hides glyph-bearing labels below 460px |
| 10 | defect-model-trigger-icon-seat-blank-always-present | residual | model_picker.rs:641,659 — `trigger_icon` unconditionally inserted before the always-visible model label. Key chain: u142b/mod.rs:1639 `DATA_OUTLINE = "data-outline/regular"` → trigger.icon (mod.rs:2214) → `icon()`; but generated/icons.rs has NO glyph key containing a slash (verified: 124 glyphs, none with `/`; exact glyph is `data-outline` at gen line 477), so `artwork()` returns None and the asset path becomes the nonsense `icons/data-outline/regular-regular.svg` — a blank 16px layout box consuming width the oracle does not consume. Oracle ModelSelect.module.css:69-80 hides the data icon in normal state |
| 11 | defect-stop-glyph-wrong-asset | residual | input_bar.rs:1204 and 1220 still `icon("stop-fill")` — an 11x11 radius-1 rounded square (generated/icons.rs:337). Exact asset `composer-stop-exact` exists at generated/icons.rs:785 but is used NOWHERE in the app (grep empty). Oracle InputBar.tsx:558-560,577-579 uses `<rect x="3" y="3" width="10" height="10" rx="3">` |

Pass rows: all 13 fleet45 pass rows remain passes — the underlying files are blob-identical and the oracle commit is unchanged (see static-matrix.json).

## Reproduction (user-visible defects)

- Hero screen (new/blank session): observe the workspace chip row and the agent preset seat stacked as separate rows instead of one row (defect 7); observe a ~22px empty strip below the composer card in hero even when nothing is docked (defect 4); observe a blank 16px gap before the model label in the control row once a model seat renders (defect 10).
- Active session: type `/goal ` — the claim hint wraps onto its own line under the editor instead of trailing the input text inline (defect 5).
- Narrow the window below ~560px actual row width: control-row gaps do not compact (defect 3), the model trigger never collapses to icon-only (defect 8), the permission trigger label never hides (defect 9).
- Start a response and hover the primary/stop button while sending: cursor never becomes `progress` (defect 1); stop glyph is the wrong rounded-square asset (defect 11); with macOS reduce-motion enabled the spinner still spins at 800ms (defect 2).
- Open a plan-capable session: no plan seat ever appears in the composer because the production render_slot closure cannot satisfy `InputBarSlot::Plan` (defect 6).

## Runtime evidence

Runtime probe: `runtime_probe.py` — non-stealing mkdir spin on `/tmp/dsh47-runtime-lock` (max 900s), exact manifest binary, isolated HOME under `/tmp/dsh47-cig-runtime` (deleted in probe cleanup). Status: see `runtime-results.json` (lock heavily contended by concurrent fleet47 lanes during the measurement window; lock owners observed: upload-gates-retry-residual 06:55:46Z, memory-base-light 06:57:29Z, sync-session-multiclient-residual 07:00:12Z). The static evidence above is exact-object and complete; runtime corroboration is additive only.

## Artifact discipline

Only JSON, text excerpts, logs, and small screenshots in this directory. No binaries, node_modules, extraction trees, target dirs, or payload caches copied. `/tmp/f47-cig` and `/tmp/dsh47-cig-runtime` are deleted after use.
