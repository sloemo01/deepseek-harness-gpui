# Full Web client mode (auto, whole window)

Decision (2026-12-08, owner): hybrid **auto + per region**. Default stays fully
native with the slim hidden runtime. Plugins that rewrite the Web shell get the
genuine Web client for the regions they rewrite; when they rewrite most of the
window, the whole window runs it. This document covers stage (a)+(b): automatic
whole-window mode. Stage (c), per-region hydration with web↔native state sync,
is not built yet.

## Why

The slim runtime boots only an anchor root (`gpui.slim-anchor` → one outlet), so
the shell regions a skin rewrites never exist in the hidden document. Measured
for `dsh-claude-style`: `#root` held 2 nodes and only the `root` and
`gpui.bridge.outlet` slots; the plugin installed 3 `<style>` elements and had
nothing to restyle. `pluginUnhosted` was empty because the declaring parents
never mounted, not because the report is broken.

## Mechanism

- **Activation (native).** At runtime mount, after the bootstrap has loaded the
  install-time tier index, `plugin_bridge_native::full_client_wanted()` counts
  the distinct `mutated_regions` of enabled plugins
  (`plugin_index_native::mutated_region_count`). At ≥ 3 regions the runtime
  loads `/gpui/plugin-runtime.html?client=full`. `DSH_NATIVE_PLUGIN_CLIENT=native`
  forces the slim runtime; `=full` forces this mode. (A settings switch is
  still to come.)
- **Boot (bridge).** `bootFullClient` boots every graph entry (no slim pruning),
  mounts the client into a visible, normal-flow `#root` (portals must paint above
  it), installs the static platform libraries' stylesheets (they are linked into
  the runtime bundle and never materialize as module records, so the renderer
  never installs their Modal/menu/control CSS), and marks
  `<html data-platform="darwin">` **after** services boot so the layout takes the
  desktop frame while services keep their Web paths (under the marker,
  `shortcuts` requires Electron's `window.dshDesktop` bridges and the boot fails).
  The root paint hold is not installed: the client's page background shows.
- **Input.** The bridge pushes one hit region covering the viewport below the
  title strip plus the interactive controls inside the strip; the rest of the
  strip falls through to a native `window_drag_band` (move / double-click zoom).
- **Yield.** After `mountClient` and two frames the bridge posts `clientReady`;
  native `Hero::render` then draws only the shared overlay (and the drag band),
  so no native UI paints or takes input beneath the client.

## Host fix found on the way

Plugin web routes received a peer without `principal`, so the oracle fence
`peer.principal?.kind === 'owner'` (claude-style's `refusalOf`, and every plugin
built from the same template) answered 403: username, usage, webfonts,
appearance overlays. Every peer this webserver admits is the owner (desktop and
Web authentication fix `Principal::Owner`), so `JsWebPeer` now carries
`principalKind` and the worker rehydrates `peer.principal = { kind }`.

## Measurements (Devin VM, packaged app, 1440×900)

| Profile | Mode chosen | WebContent footprint | dsh-native | Notes |
|---|---|---:|---:|---|
| stock | slim (no runtime view) | — | 98 MB | unchanged |
| claude-style | full | 339 MB | 114 MB | slim was 155 MB; #d97757 px 1150 (oracle 1107) |
| codex-ui | full | 245 MB | 114 MB | light glass skin renders |
| liang-skin | full | 266 MB | 111 MB | portrait canvas renders |
| wallpaper-engine | slim | 103 MB | 128 MB | classified `backend`/A despite an immediate `dsh.client`; no local Wallpaper Engine install, so nothing to show |

Input, OS-level (`cliclick`): typing reaches the claude-style composer; Search
opens the client command palette; the Preview Notice modal renders styled.

## Known gaps

- Host plugin mount failures (also on stock): `permission` (no `sandboxMode`,
  hence no "Standard mode" chip), `settings`, `deepseek-account`, `workspace`,
  `directory-picker`, `image-offload`, `hmr`.
- `data-fullscreen` is not mirrored; no window-state bridge.
- claude-style paints a dot-matrix page background under the darwin frame that
  the web-profile oracle capture does not show; not verified against an
  Electron oracle.
- Per-region mode (stage c), the settings off-switch, and the tier classifier
  missing wallpaper-engine's client half.
