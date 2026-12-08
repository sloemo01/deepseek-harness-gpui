# True Behind-Window Sidebar Vibrancy & Traffic-Light Overlap Fix Spec

Owner assignment: **Embed lane** implements all GPUI/wgpu/macOS/shell changes below; **Neon** signs off on the packaged-build implementation and visual acceptance captures.

## 1. Objective

The left sidebar rectangle on macOS must render **true behind-window vibrancy** (`NSVisualEffectView`), visibly blurring the macOS desktop wallpaper and any windows underneath the app window rather than only blurring in-app GPUI content. In the same pass, fix the macOS traffic-light overlap regression where the red/yellow/green window controls overlap `sidebar-opener`, the opened drawer header, the collapsed-rail conversation header, and full-bleed main pages.

---

## 2. What Vendored GPUI + macOS Supports Today (and the 3 Exact Blockers)

Vendored GPUI already ships native behind-window vibrancy infrastructure in `rust/vendor/gpui/src/platform/mac/window.rs`:

- `set_background_appearance(WindowBackgroundAppearance::Blurred)` (`window.rs:1299-1352`) calls `native_window.setOpaque_(NO)` (`1305`), sets a near-clear window background `NSColor(0, 0, 0, 0.0001)` (`1310`, preserving the native macOS window shadow), and inserts `BlurredView` (`NSVisualEffectView` subclass, `264-272`, `1336-1348`, `2719-2784`) below `contentView` (`NSWindowBelow`).
- `new_layer()` (`window.rs:2235-2253`) already configures `CAMetalLayer::set_opaque(false)` (`2241`).

Three concrete blockers currently prevent behind-window vibrancy from ever punching through:

1. **Window options default to `Opaque` (`rust/apps/dsh-gpui-web/src/app.rs:1571-1582`):** `main_window_options` omits `window_background`, so GPUI opens the window with `WindowBackgroundAppearance::Opaque` and never creates `BlurredView`.
2. **`wgpu` forces `CAMetalLayer` opaque (`rust/vendor/gpui/src/platform/gpu_renderer/mod.rs:88-99`):** Line `95` hardcodes `alpha_mode: ::wgpu::CompositeAlphaMode::Opaque`. On macOS Metal, `wgpu-hal` calls `CAMetalLayer.setOpaque(YES)` during `surface.configure()`, overwriting `window.rs:2241` and blocking `BlurredView`.
   - **Exact alpha mode required:** `NORMAL_BLEND` (`scene_renderer.rs:160-171`), `PREMULTIPLIED_BLEND` (`173-184`), and `PATH_COMPOSITE_BLEND` (`187-197`) all produce **premultiplied RGBA** in the framebuffer. `alpha_mode` **must** be `::wgpu::CompositeAlphaMode::PreMultiplied` (never `PostMultiplied`, which double-multiplies alpha and produces dark halos around translucent edges) when `background_appearance != Opaque`.
3. **Render passes clear to opaque black + `main` paints behind the pill (`scene_renderer.rs:1506, 1542`; `app.rs:1134-1144`):** Both the `frame` pass (`1506`) and `present` pass (`1542`) clear with `wgpu::LoadOp::Clear(wgpu::Color::BLACK)` (alpha `1.0`) instead of `wgpu::Color::TRANSPARENT` (alpha `0.0`), and `app.rs:1140-1142` paints opaque `main.bg(alias_bg_base)` starting at `left: 0` directly underneath the floating sidebar pill.

---

## 3. Minimal-Risk Implementation Path

Use **whole-window `WindowBackgroundAppearance::Blurred` + opaque `main`/`rightbar` + translucent sidebar punch-through**. Do not add a separate sidebar-only `NSVisualEffectView` subview in v1: syncing an AppKit subview frame and corner radius from GPUI's 120fps Metal layout/slide loop lags by 1–2 frames on macOS and flashes edges during resize or sidebar toggle.

### Step 1 — GPUI `wgpu` Transparency Support
- `rust/vendor/gpui/src/platform/gpu_renderer/mod.rs:88-99`: pass `transparent: bool` (`background_appearance != WindowBackgroundAppearance::Opaque`) into `GpuRenderer::new` and add `set_transparent(&mut self, transparent: bool)` that updates `config.alpha_mode` and reconfigures the surface when toggled. Pick `CompositeAlphaMode::PreMultiplied` when `transparent` and present in `capabilities.alpha_modes`, else `CompositeAlphaMode::Opaque`.
- `rust/vendor/gpui/src/platform/gpu_renderer/scene_renderer.rs:1506, 1542`: pass `transparent: bool` into `SceneRenderer::draw` and clear `frame` (`1506`) and `present` (`1542`) with `wgpu::Color::TRANSPARENT` when `transparent`, else `wgpu::Color::BLACK`.
- `rust/vendor/gpui/src/platform/mac/window.rs:1299-1352`: call `gpu.set_transparent(!opaque)` inside `set_background_appearance` so runtime switches (for example reduced-transparency toggles) reconfigure Metal cleanly.
- `rust/vendor/gpui/src/platform/mac/window.rs:2724`: configure `BlurredView` with `NSVisualEffectMaterial::Sidebar` (and `NSVisualEffectBlendingMode::BehindWindow`, `NSVisualEffectState::Active` or `FollowsWindowActiveState`) for authentic macOS sidebar vibrancy.

### Step 2 — Enable Blurred Window Background on macOS
- `rust/apps/dsh-gpui-web/src/app.rs:1571-1582` (`main_window_options`): set `window_background` to `gpui::WindowBackgroundAppearance::Blurred` on macOS (falling back to `Opaque` on non-macOS or when reduced transparency / `motion::reduced()` is enabled).

### Step 3 — Punch Through Only the Left Sidebar Region
- `rust/apps/dsh-gpui-web/src/app.rs:1134-1144`: stop painting opaque `alias_bg_base` under `x: 0..sidebar_inset`. Leave the left `sidebar_inset` column unpainted (`alpha = 0` in Metal, including the rounded pill gutters) and apply opaque `alias_bg_base` strictly to the `main` content column starting at `x = sidebar_inset` (and keep `rightbar` fully opaque).
- `rust/apps/dsh-gpui-web/src/app/shell.rs:82-86`: lower `sidebar_fill(cx)` alpha from `0.74` / `0.78` to **`0.52` (dark) / `0.58` (light)** (with `1.0` opaque fallback when `motion::reduced()` or reduced transparency is active) so the macOS desktop wallpaper and underlying windows visibly bleed frosted through `#left-sidebar`.
- Because `BlurredView` fills the window behind `CAMetalLayer`, GPUI's `.rounded(px(PILL_RADIUS))` sidebar pill acts as a pixel-exact 120fps alpha mask with zero AppKit sync jitter across wide, collapsed-rail, and animated slide states.

---

## 4. Z-Order Interaction with In-App Blur, `OVERLAY_VIEW`, and `UNDERLAY_VIEW`

Back-to-front macOS compositor stack:

1. **Desktop wallpaper and windows behind the app** (owned by WindowServer).
2. **`BlurredView` (`NSVisualEffectView`, `NSWindowBelow` `contentView`)**: blurs layer 1 in WindowServer hardware.
3. **`UNDERLAY_VIEW` (future, video/WebGL wallpapers)**: sits above `BlurredView` and below `CAMetalLayer`; opaque video/WebGL wallpapers naturally replace desktop vibrancy, while translucent ones blend over it.
4. **`CAMetalLayer` (GPUI `wgpu`, `PreMultiplied`, cleared to `TRANSPARENT`)**:
   - **Docked pill (`rust/apps/dsh-gpui-web/src/app/shell.rs:309-311`):** remove `.backdrop_filter(...)` when `main` is no longer behind the pill (keep it only when `uses_shell_background(cx)` is true for an active Tier-0 GPUI wallpaper). Running the in-app blur pass over `alpha = 0` pixels wastes a Metal pass and risks writing `alpha = 1.0` in `encode_composite`.
   - **Narrow drawer (`rust/apps/dsh-gpui-web/src/app/shell.rs:369-371`):** keep `.backdrop_filter(...)` because the drawer overlaps opaque `main` content, so it blurs in-app content while the docked pill blurs the macOS desktop behind the window.
5. **`OVERLAY_VIEW` (`WKWebView`, `NSWindowAbove` `contentView`, `drawsBackground = false`)**: sidebar-owned plugin seats (`sidebar.brand.name`, `sidebar.footer.action`, `sidebar.panellist`) stay crisp and unblurred above the frosted glass, and `.occlude()` on `#left-sidebar` continues cutting out main-area overlays.

---

## 5. Cost & Performance Constraints

- **GPUI Metal frame budget:** **0.0 ms added** (and **saves ~0.15–0.25 ms/frame + ~5 MiB VRAM** by removing the redundant in-app `backdrop_filter` pass on the docked pill).
- **Cold-start:** **0 ms** added to `input.ready`, `shell.live`, or `content.live`.
- **WindowServer:** whole-window `BlurredView` cost is negligible on Apple Silicon; if 4K/5K profiling later shows WindowServer drag overhead, constraining `BlurredView.frame` to the sidebar strip (`width = sidebar_column`) on open/close snap is a clean 10-line follow-up.
- **Accessibility:** honor reduced transparency / `motion::reduced()` by switching `window_background` to `Opaque` and `sidebar_fill` alpha to `1.0`.

---

## 6. Traffic-Light Overlap Bug — Root Cause & Exact Fix

Traffic lights are positioned at `point(16.0, 18.0)` (`rust/apps/dsh-gpui-web/src/app.rs:1578`), occupying **`x: 16..70`, `y: 12..30`** (vertical clearance `FRAME_TOP_CLEARANCE = 48.0` in `shell.rs:19`; horizontal clearance `TRAFFIC_LIGHT_CLEARANCE_X = 84.0`). Because `appears_transparent: true` (`app.rs:1577`) enables full-size content view (`y = 0` starts under the traffic lights), three layout sites currently collide with the traffic lights:

1. **Drawer closed (`rust/apps/dsh-gpui-web/src/app/shell.rs:326-341`):** `sidebar-opener` sits at `.top(px(11.0)).left(px(12.0))`, directly under the red traffic light.
   - **Fix:** when `pill_frame(window).is_some()` (macOS non-fullscreen), place `sidebar-opener` at `.left(px(84.0)).top(px(11.0))` (inline to the right of the traffic lights, matching native macOS unified-titlebar apps).
2. **Drawer open (`rust/apps/dsh-gpui-web/src/app/shell.rs:360-375`):** drawer `#left-sidebar` starts at `.top_0().left(0)` with zero top clearance, so the traffic lights cover the brand mark and collapse button.
   - **Fix:** apply `.pt(px(pill_frame(window).unwrap_or(0.0)))` and include `window_drag_band(top)` inside the opened drawer `#left-sidebar`.
3. **Conversation header & main-column views (`rust/apps/dsh-gpui-web/src/app/chat.rs:3994-4012`, `app.rs:1120, 1139`):**
   - **Drawer mode (`viewport < 768`):** `chat.rs:4011` only adds `.pl(px(28.0))` (`20 + 28 = 48 px`), placing the session title directly under the yellow and green traffic lights (`x: 36..68`). When `drawer && pill_frame(window).is_some()`, reserve `TRAFFIC_LIGHT_CLEARANCE_X + opener_width` (`116.0 px` total left clearance from window edge) so the title clears both the traffic lights and `sidebar-opener`.
   - **Collapsed rail (`768..1024` or user-collapsed):** `sidebar_inset` is `RAIL_WIDTH (52) + 2 * PILL_GUTTER (16) = 68 px` (`shell.rs:67, 161`), brushing the right edge of the green traffic light (`~70 px`). Add `(84.0 - sidebar_inset).max(0.0)` (`+16 px`) leading clearance on the top header row when `pill_frame(window).is_some()`, and add a `window_drag_band(FRAME_TOP_CLEARANCE)` across the top of `main`.
   - **Full-bleed `panel_body` views (Plugins, Automation, Trash):** when `drawer && pill_frame(window).is_some()`, apply `.pt(px(FRAME_TOP_CLEARANCE))` so no page title or toolbar renders under the traffic lights.

---

## 7. Visual Acceptance Criteria (Packaged Build)

Implementation is ready for Neon sign-off only when all of the following are verified in the packaged macOS app with bright-content proof captures:

1. **Desktop wallpaper bleed-through:** place the packaged app over a bright/colorful macOS desktop wallpaper and a contrasting underlying window; capture proves the underlying wallpaper/window is visibly frosted through the rounded left-sidebar pill while `main` and `rightbar` remain crisp and opaque with zero dark alpha halos around the pill border.
2. **All three widths clean of traffic-light overlap:** wide docked pill (`>= 1024 px`), collapsed rail (`768..1024 px` or collapsed), and narrow drawer (`< 768 px`, both closed and open) — traffic lights never overlap `sidebar-opener`, brand mark, session title, or Plugins/Automation/Trash page headers.
3. **Reduced transparency fallback:** enabling reduced transparency/motion switches to opaque sidebar fill with zero visual artifacts.
4. **No cold-start or 120fps regression:** no added Metal pass on the docked pill and zero startup regression.
