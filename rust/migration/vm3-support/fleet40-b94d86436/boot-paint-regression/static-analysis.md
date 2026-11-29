# Static oracle/source comparison — boot & first paint

Lane: boot-paint-regression
Central commit: b94d86436aaa20a324f00ddacd43788c1bc2ffb0 (origin/gpui-rust-rewrite)
Static analysis timestamp: 2026-11-29T03:37Z
Note: parent checkout working tree is at 57a22bc1c (NOT the central commit); all Rust
line references below are against exact central-commit sources extracted with
`git show b94d86436...:<path>` into ./central-src/.

## Oracle references (TypeScript/Electron, /Users/devin/repos/deepseek-harness)

1. `apps/desktop/src/main.ts:264-270` — `createWindow(preload, show = false, ...)`: the
   BrowserWindow is created **hidden** (`show` defaults to false).
2. `apps/desktop/src/main.ts:1379-1386` — `enterWorkspace`: `await navigateMain(...)`
   completes BEFORE `window.show()` / `showInactive()`. No blank/partial paint is ever
   visible; first visible frame is fully composed content.
3. `apps/desktop/src/main.ts:277-287` — macOS chrome contract: `titleBarStyle:
   'hiddenInset'`, `trafficLightPosition: {x: 16, y: 18}`, `vibrancy: 'sidebar'`,
   `visualEffectState: 'active'`, transparent background `#00000000`.
4. `apps/desktop/src/main.ts:266-269` — window geometry: 1280×820 default, 520×600 min.
5. `apps/desktop/src/main.ts:1500-1508` — `open-url`/`activate` routing focus the
   primary window; `before-quit` (line 1535) runs backend teardown before quit.

## Rust clone at central commit b94d86436

1. `rust/crates/ui-prelude/src/window.rs` (central-src copy):
   - line 73-74: `focus: true, show: true` — the GPUI window is created **visible**
     immediately, unlike the oracle's hidden-then-show-after-content sequencing.
     GPUI renders the first frame synchronously during `open_window`, so whether this
     produces a visible prepaint/blank flash is a runtime question (validated below).
   - line 63-70: `appears_transparent` non-Linux, `traffic_light_position` macOS,
     `Blurred` window background when vibrancy available — matches oracle contract.
   - geometry: DEFAULT_SIZE (1280, 820), MIN_SIZE (520, 600),
     TRAFFIC_LIGHT_POSITION (16, 18) in ui-prelude metrics — exact parity with oracle.
2. `rust/apps/dsh-gpui/src/main.rs` (central-src copy):
   - line 18013-18022 `open_main_window`: open_window + `apply_sidebar_vibrancy_material()`
     (NSVisualEffectMaterial.Sidebar) matching oracle vibrancy 'sidebar'.
   - line 18105+ `main`: single-instance claim first, then application.run; runtime
     entity created inside `application.run` callback BEFORE `open_main_window`, so the
     first painted frame has a fully initialized view model — no model-visible
     prepaint-before-data ordering issue at boot.
   - backend connection proceeds asynchronously after first paint; backend state
     changes notify the runtime entity (line ~18190+). The window paints before the
     Host backend is ready by design (oracle behaves the same: window shows while
     backend websocket connects).

## Static observations / risks to verify at runtime

- R1: `show: true` at creation vs oracle hidden-until-composed. If GPUI's first frame
  is not composited before the window server displays it, a blank or unpainted flash
  would be a parity defect. Verify with first-paint screenshot timestamps.
- R2: vibrancy material fixup (`apply_sidebar_vibrancy_material`) runs synchronously
  after open_window, before the event loop processes the first draw — correct ordering.
- R3: traffic light position, sizes, min size — exact parity, no defect.
