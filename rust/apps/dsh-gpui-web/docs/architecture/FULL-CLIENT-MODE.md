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
- **Input.** Once the client has mounted, the bridge pushes one hit region
  covering the viewport below the title strip plus the interactive controls
  inside the strip; the rest of the strip falls through to a native
  `window_drag_band` (move / double-click zoom). Before mount it claims no
  input, so a failed full boot leaves the native shell usable.
- **Yield.** After `mountClient` and two frames the bridge posts `clientReady`;
  native `Hero::render` then draws only the shared overlay (and the drag band),
  so no native UI paints or takes input beneath the client.

## Host fix found on the way

Plugin web routes received a peer without `principal`, so the oracle fence
`peer.principal?.kind === 'owner'` (claude-style's `refusalOf`, and every plugin
built from the same template) answered 403: username, usage, webfonts,
appearance overlays. `WebPeer` now carries `principal_kind`, taken from the
admitted `HostPeer`'s principal JSON (`{"kind":"owner"}` for desktop peers) or
the Web host's owner gateway; test and anonymous peers carry none. `JsWebPeer`
forwards it and the worker rehydrates `peer.principal = { kind }` only when
present, so nothing is fabricated.

## Measurements (Devin VM, packaged app, 1440×900, build after db230b23f)

| Profile | Mode chosen | WebContent footprint | dsh-native | Notes |
|---|---|---:|---:|---|
| stock | slim (no runtime view) | — | 73 MB | unchanged |
| claude-style | full | 282 MB | 113 MB | slim was 155 MB; #d97757 px 1040–1150 (oracle 1107) |
| codex-ui | full | 283 MB | 106 MB | light glass skin renders (was black under the paint hold) |
| liang-skin | full | 285 MB | 102 MB | portrait and cream page render |
| wallpaper-engine | slim | 103 MB | 128 MB | classified `backend`/A despite an immediate `dsh.client`; no local Wallpaper Engine install, so nothing to show |

Real use in full mode (claude-style, OS-level `cliclick`): a turn sent from the
composer completed ("pong", 6 s) and titled its session; Cmd+A clears the
composer; Search opens the client palette; Plugins opens the plugin page whose
toggle turns the skin off; the Preview Notice modal renders styled.
Takeover: the full client yields the native shell 6.7 s after launch on this
VM; until then the stock native UI shows.

## Known gaps

- Host plugin mount failures (also on stock): `permission` (no `sandboxMode`,
  hence no "Standard mode" chip), `settings`, `deepseek-account`, `workspace`,
  `directory-picker`, `image-offload`, `hmr`.
- `data-fullscreen` is not mirrored; no window-state bridge.
- A dot-matrix home decoration shows under the darwin frame (claude-style and
  liang-skin alike, so it is the client's own); the web-profile oracle capture
  does not show it. Not verified against an Electron oracle.
- Packaging skew: the bundled `dsh-client-ui-model-selection` (npm closure)
  imports `rankByName`, which the repo's statically linked `ui-primitives`
  lacks, so its `shell.overlay` and `conversation.input.model` entries abdicate
  (in slim mode too).
- `mutated_regions` maps any `#root`/`#app`/`data-dsh-frame` selector to all
  five regions, so most DOM-patching plugins likely cross the 3-region
  threshold; per-region mode needs a finer classifier. Not quantified (no
  rescan).
- Takeover latency: the stock native UI shows until the client paints.
- Cmd+N is not the client's New session binding (⌥⌘N); whether native menu
  shortcuts act on the hidden native state is unverified.
- Per-region mode (stage c), the settings off-switch, and the tier classifier
  missing wallpaper-engine's client half.

## Stage (c): per-region mode, plan and status (2026-12-08)

Built:
- Mode selection is one pure function, `select_client_mode(env, regions)` in
  `plugin_bridge_native.rs`, returning `Native`, `Regions(set)` or `Full`, and
  logged at mount (`plugin bridge: client mode ...`). `DSH_NATIVE_PLUGIN_CLIENT`
  keeps working: `native` and `full` force a mode, `regions:a,b` forces a
  region set, unset selects by rewritten-region count (0 native, 1-2 regions,
  >=3 whole window). Unit-tested; packaged on the claude-style home: unset and
  `=full` mount the full client and yield, `=native` and `=regions:sidebar`
  mount the slim runtime.
- Until a region can render, `Regions` resolves to today's native shell with the
  overlay bridge.

Not built, and why:
- **Region yield needs GPUI shell edits.** The whole-window yield lives in
  `app/shell.rs`, `app.rs` and `app/panels.rs` (`full_client_active`,
  `window_drag_band`). A region yield (native stops painting and taking input in
  one rect; the Web region is pinned to that rect) must touch the same shell
  files, which the current work split assigns to the shell owner. Owner decision.
- **Classifier precision.** `scan.rs` maps any `#root`/`#app`/`data-dsh-frame`
  selector to all five regions, so claude-style, codex-ui and liang-skin report
  five regions and select `Full`. Narrowing it must not drop those three back to
  native (record each plugin's mode before and after), and the install-time
  index must be rescanned or invalidated so existing homes pick it up.

Plan for one region end to end, once the shell edits are cleared:
1. Pick a region outside the composer (typing into the Web client is the open
   P0, and `conversation.input.model` abdicates on `rankByName`) and outside
   the sidebar unless the owner says otherwise: the right bar or the header.
2. Native keeps painting and taking input in that rect until the Web region
   reports ready; a failed region boot leaves native in place (the whole-window
   safety properties).
3. Hit regions grow for menus and modals that leave the region's rect.
4. Geometry is owned natively: the Web region is pinned to the native rect.
5. Proof: packaged launches unset, `=native`, `=full` and `=regions:<r>`, each
   with the mode log line and a frame, plus the plugin switched off.
