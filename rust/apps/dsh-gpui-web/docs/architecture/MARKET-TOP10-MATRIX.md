# Market top-10 plugin compatibility matrix

**Role:** ground-truth compatibility matrix for the highest-starred market plugins in the packaged DSH native macOS app.
**Measured build:** branch `claude/inspiring-dirac-t3bb9n` at code head `7777635313975915ef3516e2714a44b4ef8e5419` (`Keep native-bound rows out of the legacy payload`), including the embedded in-process desktop Host plane, compaction-sidebar presentation change, native-bound legacy-payload filtering, lazy/deferred plugin startup, shared-seat measurement, install-time mechanism classification, index-inject shared-runtime compositing, additive-DOM ghost-root projection, deterministic desktop plugin storage origin, shared-overlay GPUI slot surfaces, and the slim anchor root. Packaged-app SHA-256 after local-certificate signing with the measurement VM's self-signed `DSH Local Signing` identity: `dsh-native` `61f933d5b675684e8f9b0aa4b8665bad6b38dbe19fda9885a2d4c4c6e1b97672`, embedded fallback `dsh` `c37bea430ca9372d5ca53c2e96efdd19e95a9474e3141e8ffa30c756e0feba30`. At runtime there is no separate `dsh` child process in the default packaged path; the embedded Host plane runs inside `dsh-native` and Node remains a separate child.
**Runtime:** Apple M4 Pro VM, macOS 26.6.2, packaged `DSH.app`, Node v24.22.3, Command Code `deepseek/deepseek-v4.1-flash` with medium reasoning.

**Decisive embedded-Host defect isolated after the matrix:** in the default embedded Host, `/gpui/plugin-runtime.html` and its packaged asset route answer **404**, while `/plugins-boot.json` answers 200 and still includes the market plugin row (`dsh-plugin` in the Plugin Hub control). With `DSH_NATIVE_HOST_CHILD=1`, the same packaged app serves `/gpui/plugin-runtime.html` with **200** and the Plugin Hub Settings navigation row returns. The mechanism is the Host asset root, not plugin-package discovery: `desktop_dist_index()` looks for `web-dist` beside `current_exe`; in the embedded Host that executable is `Contents/MacOS/dsh-native`, while the packaged assets live in `Contents/Resources/web-dist`. In child-host mode the executable is `Contents/Resources/dsh`, so the same lookup succeeds. Evidence: [route-control data](market-top10/embedded-host-route-control.json), [child-host Plugin Hub row](market-top10/plugin-hub-native-child-settings-section.png), [embedded `DSH_WEB_DIST` override control](market-top10/embedded-webdist-override-control.json). The override control is direct confirmation of the executable-relative lookup defect: the unchanged embedded-Host binary serves the packaged runtime JS as 404/0 bytes by default but 200/2,009,260 bytes when `DSH_WEB_DIST` is pointed at `Contents/Resources/web-dist` before launch. In that direct unauthenticated probe the HTML route changes from 404 to 401; read that as route existence plus auth rejection, not as continued asset absence.

This document is measurement data for the bridge lanes. It does not propose or implement bridge fixes.

## Method

For every plugin:

1. Created a fresh packaged-app desktop profile with only `@deepseek-ai/dsh-base`, `@deepseek-ai/dsh-web-app`, and the market plugin in `package.json`; installed with pnpm/npm because the CLI refuses desktop-profile plugin installation.
2. Booted the signed packaged app and completed one real Command Code model turn. Every native run reported `backendReady=true`, `completedTurns=1`, and `sessionRows=1` (`assistantBytes=14` for the exact-echo probes; GenUI intentionally returned a longer JSON payload).
3. Repeated the same install and turn in the plain TypeScript web client (“oracle”) in Chrome.
4. Captured the composer after the turn, right panel, plugin detail page, Settings home, and plugin Settings section where the plugin registers one.
5. Recorded physical memory with macOS `footprint -j` immediately after the turn and again at the end of the replay.

The oracle is the rendering reference, not a claim that every oracle behavior is desirable. The native screenshots are the authoritative native result for this build.

### Evidence caveats

- **Settings was captured 8 s after the plugin-row click position in the current full matrix.** At `777763531` the plugin rows themselves are absent in the default embedded Host, so the capture shows General rather than a selected blank body. This is not a capture-deadline artifact: a warm-relaunch control still had no row, and the child-Host control restored the Plugin Hub row.
- **MarkText editor activation is not proven.** The default embedded native Start page shows no MarkText entry. The child-Host control exposes only a raw fallback `Dsh marktext/editor` row, and this harness did not successfully open a Markdown file in either runtime. Treat MarkText as untested beyond install/boot/model-turn health, not as an editor acceptance test.
- **Memory is a whole-tree physical footprint, not marginal plugin heap cost.** In the current embedded-Host build there is no separate `dsh` process. Every plugin case had exactly one small `com.apple.WebKit.WebContent` process at both sample points (about 15–16 MiB at end state), while the end-state sample is still taken with Settings open. Because that WebContent is the plugin runtime loading a 404 page in the default embedded Host, these numbers measure the broken-runtime state; they validate process consolidation but **cannot** validate memory cost under functioning plugin surfaces.
- `pluginUnhosted` is not used as per-plugin evidence in the default embedded matrix: it contains many first-party pending slots and does not reliably identify the registrant there. In the child-Host control, only entries that explicitly name the market module are cited.

## Executive matrix

| Plugin | Market stars / tested package | Oracle reference | Packaged-native verdict | Exact missing or failing mechanism | Tier | Walls exercised |
|---|---:|---|---|---|---|---|
| Wallpaper Engine | 8.9K / `dsh-plugin-wallpaper-engine@1.5.2` | Dark liquid-glass transformation with mascot/overlay and first-run modal; no local external Wallpaper Engine scene was proven | **Absent/fail-closed; host corruption is gone but parity is worse.** Native remains stock/light with no wallpaper, mascot, or modal. The prior black low-contrast misrender no longer occurs, but the Plugins page now reports `Could not read all plugins, possibly due to a network problem`, so the detail page and Settings row are unavailable in this run | Direct `document.body` layer insertion; WebGL/WebGL2/canvas/video/iframe-capable scene machinery; broad destructive CSS and `[data-slot]` host patching. Native still cannot map those host-DOM rewrites onto GPUI regions; at this build none of the visible layer/global-CSS effect reaches the composition, and the plugin catalog read itself is disrupted | **Hard-D** | 1, 2, 3, 7 |
| Whale Widget | 7.5K / `dsh-whale-widget@0.4.2` | Large chibi whale/maid overlay at bottom-right | **Absent.** Native remains stock; plugin page shows the unsupported badge | The plugin depends on boot HTML injection through `webserver/index-inject` / `webServer.tapIndex` loading `/dsh-whale/widget.js`, then direct `document.body` DOM/audio/menu nodes. The shared-runtime index-inject path now exists but the widget still does not appear; this run does not isolate whether the remaining failure is script fetch/execution, host API absence, or overlay compositing | **Fake D** | 3, 6, 7 |
| Better Sidebar | 5.4K / `dsh-better-sidebar@0.33.0` | Right panel becomes tiled Files/Git/Terminal/Tasks/Side Chat cards | **Major failure; settings regression.** Native right panel is completely empty rather than either the oracle tiled Better Sidebar cards or the stock standard cards; the plugin detail still reports one running component. The `Side card` Settings row that was discovered in earlier builds is now absent entirely; plugin is badged unsupported | Clean React registrations exist, but full behavior depends on host-layout DOM lookup/rewrites (`#root [data-slot="main.conversation"]` etc.), observers, sidebar service routes, editor/terminal surfaces, and State 2 ownership. At this build the shared runtime reports the component running while neither a right-panel surface nor a Settings navigation row reaches native | **Hard-D** (with Bucket-C islands) | 2, 6, 7 |
| GenUI | 1.1K / `@changfenhuang/dsh-genui@0.17.0` | `dsh-ui` fenced reply becomes a rendered “GenUI Probe” stat card/sparkline | **Absent.** Native shows the raw JSON code block | `conversation.chat.markdown.fence` is a wrapper slot and `tool.call.toolview` is pending/unhosted, so fence interception and tool-view rendering never reach native. Full GenUI also includes canvas/3D/mermaid/iframe-capable rendering | **Hard-D overall** (simple cards are JSC-able subset) | 2, 6 |
| Claude Style | 789 / `dsh-claude-style@0.22.8` | Complete Claude-like shell: brand, right context meter, custom composer, crab mascot | **Absent/fail-closed.** Native is purely stock; even the minor warm accent leakage from earlier builds is gone. No Claude shell, context meter, mascot, or Settings row appears. Unsupported badge shown | No slot registration boundary; extensive `querySelector`/`[data-slot]` selectors, MutationObserver-driven DOM replacement, global CSS/font/asset injection, direct body additions. At this build those mutations have no visible host-DOM target or effect in the native composition | **Hard-D** | 2, 3 |
| Plugin Hub | 587 / `dsh-plugin@2.4.4` | Settings section renders a complete marketplace: search, categories, 7,913 plugins, install buttons | **Regression: not discovered.** The `Plugin Hub` Settings navigation row no longer appears at all; Settings remains on General. Marketplace-like text visible behind the modal is package detail/README content, not a mounted Settings surface | The plugin is a clean `settings.section` React registration, so this is the decisive Bucket-C control. Earlier builds discovered the row but rendered a blank body; this build loses even the navigation row, proving a native settings-registration/surface regression rather than plugin-mechanism complexity | **Bucket C true** | 6 |
| MarkText | 500 / `dsh-marktext@0.1.17` | No visible default composer change; editor requires file activation | **Not user-visible by default.** Native Start page shows only the stock standard cards; editor activation remains unverified | The editor body is an iframe hosting a Muya-like editor with host open/save messaging. Even though `sidebar.right.pane.tab` is mapped, the content is iframe/editor infrastructure rather than JSC-native UI | **Hard-D** | 1, 6 |
| Liang Skin | 426 / `@leon___/dsh-client-liang-intensity-skin@0.1.21` | Light-gray skin plus large right-side portrait/backdrop and composer intensity slider | **Absent/fail-closed; black corruption is gone but parity is worse.** Native is stock/light with no portrait/backdrop or visible composer intensity control. The previous black low-contrast misrender no longer occurs, and the Settings row is now absent entirely | Clean `settings.section`, bundle config, and `conversation.input.right` registrations coexist with body-level backdrop injection, MutationObservers, and global skin CSS. At this build neither the clean settings surface nor the destructive global/body mutations produce a user-visible native effect | **Fake D** (with hard-D CSS tail) | 2, 3, 6 |
| Whale Girl | 422 / `whale-girl@0.2.4` | Bottom-right whale-girl mascot | **Absent.** Native remains stock; the detail page is badged unsupported | Mascot host is appended directly to `document.body`; dialog/inert state is synchronized with a MutationObserver. No declarative slot or index injection exists for the visible mascot | **Fake D** | 3, 6 |
| Codex UI | 323 / `@michengai/dsh-codex-ui@2.4.18` | Dramatically restyled shell: floating rounded navigation, narrower centered conversation, compact sidebar, input-history hint | **Absent.** Native remains stock; no input-history/dock transformation and no Settings row. Unsupported badge shown | Mixed clean dock/settings registrations plus destructive seam scanning, `querySelector`, MutationObservers, direct `innerHTML` mutation, composer/sidebar/theme DOM rewrites. Key regions (`conversation.hero.workspace`, `sidebar.session.action`, `contextMenu.icon`, composer internals) are pending or wrapper slots; at this build even the clean `settings.section` registration does not reach navigation | **Hard-D** (with Bucket-C islands) | 2, 3, 6 |

## Visual evidence index

Each link is committed under `market-top10/`.

| Plugin | Native after turn | Oracle after turn | Additional decisive evidence |
|---|---|---|---|
| Wallpaper Engine | [native](market-top10/wallpaper-engine-native-after.png) | [oracle](market-top10/wallpaper-engine-oracle-after.png) | [missing native settings row](market-top10/wallpaper-engine-native-settings-section.png), [oracle settings](market-top10/wallpaper-engine-oracle-settings-section.png) |
| Whale Widget | [native](market-top10/whale-widget-native-after.png) | [oracle](market-top10/whale-widget-oracle-after.png) | [native detail badge](market-top10/whale-widget-native-detail.png) |
| Better Sidebar | [native](market-top10/better-sidebar-native-after.png) | [oracle](market-top10/better-sidebar-oracle-after.png) | [blank native right panel](market-top10/better-sidebar-native-right.png), [tiled oracle right panel](market-top10/better-sidebar-oracle-right.png), [missing native settings row](market-top10/better-sidebar-native-settings-section.png) |
| GenUI | [native raw code block](market-top10/genui-native-after.png) | [oracle rendered stat card](market-top10/genui-oracle-after.png) | [native detail](market-top10/genui-native-detail.png) |
| Claude Style | [native](market-top10/claude-style-native-after.png) | [oracle](market-top10/claude-style-oracle-after.png) | [native unsupported badge](market-top10/claude-style-native-detail.png) |
| Plugin Hub | [native](market-top10/plugin-hub-native-after.png) | [oracle](market-top10/plugin-hub-oracle-after.png) | [missing native settings row](market-top10/plugin-hub-native-settings-section.png), [warm-relaunch missing row](market-top10/plugin-hub-native-warm-settings-section.png), [child-host row restored](market-top10/plugin-hub-native-child-settings-section.png), [oracle marketplace settings](market-top10/plugin-hub-oracle-settings-section.png) |
| MarkText | [native](market-top10/marktext-native-after.png) | [oracle](market-top10/marktext-oracle-after.png) | [stock native right panel](market-top10/marktext-native-right.png) |
| Liang Skin | [native](market-top10/liang-skin-native-after.png) | [oracle](market-top10/liang-skin-oracle-after.png) | [missing native settings row](market-top10/liang-skin-native-settings-section.png), [oracle settings](market-top10/liang-skin-oracle-settings-section.png) |
| Whale Girl | [native](market-top10/whale-girl-native-after.png) | [oracle](market-top10/whale-girl-oracle-after.png) | [native unsupported badge](market-top10/whale-girl-native-detail.png) |
| Codex UI | [native](market-top10/codex-ui-native-after.png) | [oracle](market-top10/codex-ui-oracle-after.png) | [native unsupported badge](market-top10/codex-ui-native-detail.png), [missing native settings row](market-top10/codex-ui-native-settings-section.png), [oracle settings](market-top10/codex-ui-oracle-settings-section.png) |

## Cross-plugin ground truths

### 1. The current unsupported-mechanism detector is useful but still not a compatibility verdict

At `777763531`, the `Unsupported in native app` badge remains visible on the captured detail pages for Whale Widget, Better Sidebar, GenUI, Claude Style, Plugin Hub, Liang Skin, Whale Girl, and Codex UI. Wallpaper Engine's detail capture is not a reliable badge probe because the Plugins page fails to read the installed plugin inventory. MarkText is the important remaining false negative: no badge appears even though the editor body depends on iframe infrastructure.

The badge still does not identify the failing mechanism or prove that the plugin's main surface is destructive. Plugin Hub is the example: its primary marketplace is a clean React `settings.section`, yet it carries the badge. Conversely, absence of a badge must not be interpreted as compatibility. The Whale Widget badge is also a detector-staleness signal in the other direction: index-inject now has a partial shared-runtime implementation, yet the badge still says unsupported and the widget still does not render.

### 2. Settings registration regressed from blank bodies to missing navigation rows

At `8d390829c`, Wallpaper Engine, Better Sidebar, Plugin Hub, Liang Skin, and Codex UI appeared as native Settings navigation rows; their bodies were blank or miscomposited. At `777763531`, none of those plugin rows appears. The click probe lands on General because there is no row to select.

Plugin Hub remains the decisive control because it is a clean React `settings.section` plugin with a rich oracle UI. The install-time tier index still classifies plugin `settings.section` slots (for example Codex UI's index contains `settings.section` and `settings.section.icon`), and `/plugins-boot.json` still contains the `dsh-plugin` row in the embedded Host, so package discovery and graph composition are not the blocker. A warm-relaunch control reused the same Plugin Hub profile after the first boot and the row was still absent, ruling out first-boot payload timing. The decisive A/B is the Host mode: default embedded Host answers 404 for `/gpui/plugin-runtime.html`, while child-host mode answers 200 and the Plugin Hub navigation row returns. This attributes the settings-row regression to the embedded Host's missing static plugin-runtime asset route. The child-host body remains blank, so fixing the route restores the pre-embedded discovery state, not full parity.

### 3. Clean slot registration still does not imply user-visible parity

Better Sidebar and Codex UI register many mapped slots, but their defining user value comes from restructuring host regions. At this build Better Sidebar reports one running component while the native right panel is empty, so even the stock fallback does not survive; Codex UI leaves the stock shell intact. MarkText no longer exposes the erroneous raw internal Start-page entry after the dynamic-entry filtering commit, but its actual editor path remains unverified.

### 4. Destructive DOM hacks now fail closed rather than partially corrupting the host

In the default embedded Host, Wallpaper Engine, Claude Style, and Liang Skin no longer produce the black low-contrast or warm-leakage misrenders seen in earlier builds because their client runtime cannot boot at all. This is not proven host hardening: in the child-Host control, Wallpaper's Settings composition corruption and Liang's black low-contrast corruption return, while Claude Style partially leaks warm accents without oracle parity.

Both mascot plugins likewise remain invisible. Whale Widget depends on boot HTML injection; Whale Girl directly appends its host. Neither appears natively even after the shared-runtime index-inject/compositing commits. The child-Host control now proves the 404 is not the only blocker: neither mascot appears even when `/gpui/plugin-runtime.html` boots. The remaining failures are in the injection execution/host-API/body-overlay projection chain.

### 5. GenUI is the clearest transcript-hosting failure

The oracle converts the fenced `dsh-ui` payload into a rendered stat card. Native renders the raw JSON code block. This isolates the missing `conversation.chat.markdown.fence` / `tool.call.toolview` hosting path without ambiguity.

## Memory ground truth

Current no-plugin control at `777763531`, measured with a fresh profile and one completed real turn:

- **After-turn footprint: 310.1 MiB**, two processes and **zero** WebContent processes (`node` 224.1 MiB, embedded `dsh-native` 86.0 MiB). There is no separate `dsh` child process.
- **End-state Settings footprint: 352.9 MiB**, five processes, one small `com.apple.WebKit.WebContent` (`node` 224.1 MiB, `dsh-native` 98.1 MiB, WebContent 15.7 MiB, GPU 8.5 MiB, Networking 6.9 MiB). This control opens the right panel, Plugins page, and Settings, but has no plugin detail page to open.

| Plugin | After-turn footprint | After-turn WebContent processes | End-state footprint | End-state WebContent processes |
|---|---:|---:|---:|---:|
| Wallpaper Engine | 365.1 MiB | 1 | 373.9 MiB | 1 |
| Whale Widget | 354.7 MiB | 1 | 380.9 MiB | 1 |
| Better Sidebar | 367.0 MiB | 1 | 371.9 MiB | 1 |
| GenUI | 369.1 MiB | 1 | 379.0 MiB | 1 |
| Claude Style | 357.9 MiB | 1 | 365.3 MiB | 1 |
| Plugin Hub | 349.4 MiB | 1 | 359.6 MiB | 1 |
| MarkText | 354.4 MiB | 1 | 362.7 MiB | 1 |
| Liang Skin | 347.7 MiB | 1 | 359.1 MiB | 1 |
| Whale Girl | 349.4 MiB | 1 | 359.9 MiB | 1 |
| Codex UI | 359.2 MiB | 1 | 372.3 MiB | 1 |

Independent before/after validation of the embedded-Host/payload-filter memory shape:

- In the pre-shared-runtime `aa8157260`-shape build, the same harness produced **six or seven simultaneous WebContent processes** and **1.4–2.0 GiB** after-turn totals for Wallpaper Engine, Better Sidebar, GenUI, Claude Style, Plugin Hub, MarkText, Liang Skin, and Codex UI.
- In the `8d390829c` build, every case had exactly one WebContent process but after-turn totals were still **499.7–588.5 MiB**.
- In the current `777763531` build, every case still has exactly one WebContent process, but it is only about **15–16 MiB** at end state; after-turn totals drop to **347.7–369.1 MiB**. Paired after-turn reductions versus `8d390829c` are **149.5–223.4 MiB** per plugin.
- The shape-matched no-plugin end-state control drops from **531.4 MiB** at `8d390829c` to **352.9 MiB** at `777763531` (**−178.5 MiB**). Most of that drop is the end-state WebContent process falling from **184.5 MiB** to **15.7 MiB** while the separate `dsh` child disappears into the embedded host.
- Plugin Hub's prior end-state Node spike is gone in this run: its end-state total is **359.6 MiB**, not the prior **676.8 MiB** outlier. This is consistent with the Settings marketplace surface no longer mounting; it must not be read as a plugin memory optimization.
- These totals still do not isolate plugin live-heap cost. End-state plugin totals are only **6.2–28.0 MiB** above the shape-matched no-plugin control, but after-turn plugin/control shapes differ because plugin cases already have one small WebContent process. A controlled GC/heap snapshot harness is still needed for marginal per-plugin memory.

## Validation of the post-`59fa` bridge commits

Six full ten-plugin validation passes were run after the initial `59fa9eeb7` matrix:

1. At the `086160569` code shape (`4cd1cb9b8` additive-DOM ghost-root projection, `0d9640128` event-driven bridge lifecycle, and `086160569` deterministic desktop plugin storage origin), every plugin outcome remained materially unchanged.
2. At the `99a84e3ca` shared-overlay GPUI slot-surface build, plugin outcomes again remained materially unchanged while the one-WebContent memory shape held.
3. At the `cd12018a3` slim-anchor-root build, nine plugins remained materially unchanged. Liang Skin improved from a black low-contrast surface to a readable dark/gold composition, but still lacked the oracle portrait/backdrop and composer intensity control and still lacked correct settings-body rendering. After-turn memory dropped in every paired case by **29.6–75.4 MiB** versus `99a84e3ca`; the no-plugin control dropped by **30.3 MiB**.
4. At the `c451ebc97` build (after the five-commit series ending in `Correct shared plugin seat rendering`), no plugin reached oracle parity. Two user-visible regressions appeared relative to `cd12018a3`: Better Sidebar no longer showed even the stock right-panel fallback, and Liang Skin returned from the readable dark/gold partial composition to a black low-contrast surface. Because five commits landed together, that pass did not attribute either regression to a single commit without a bisection.
5. At the `8d390829c` build (after `fbce265f1` deferred plugin startup and `8d390829c` isolated shared-seat measurement), no plugin reached oracle parity. The two `c451ebc97` regressions persisted. One positive correction was visible: the static `Unsupported in native app` badge reappeared on the observed detail pages for Whale Widget, Better Sidebar, GenUI, Claude Style, Plugin Hub, Liang Skin, Whale Girl, and Codex UI after being absent in the `c451ebc97` captures.
6. At the current `777763531` build (after `ecdaefe2a` compaction-sidebar presentation, `8e4f6dc9d` embedded Host plane, and `777763531` native-bound payload filtering), no plugin reaches oracle parity in the default embedded Host. Process consolidation is validated, but the embedded Host does not serve the plugin runtime assets (`/gpui/plugin-runtime.html` is 404), so client-side plugin surfaces cannot boot even though `/plugins-boot.json` still contains their rows. The child-Host control serves the same runtime page and restores Settings navigation rows; it also proves that body hosting, overlay projection, transcript hosting, destructive CSS mapping, and State 2 takeover remain unresolved. This is a decisive regression in the embedded-Host integration, not evidence that payload filtering removed market plugins.

Thus the newest commits validate the process-consolidation direction but the default embedded Host currently measures a broken plugin runtime: fewer host-corruption symptoms because fewer visible plugin surfaces can exist at all. The child-Host control shows that several corruption modes return as soon as the runtime boots, so the embedded fail-closed appearance must not be counted as host-isolation progress. The committed native screenshots and memory table above are from the current `777763531` embedded-Host run; oracle screenshots remain the rendering reference for the same plugin versions. Memory numbers must be re-measured after the static-route fix before they can count as memory-diet proof under functioning plugins.

## Child-Host diagnostic control matrix

This control is **not** the shipping default and does not replace the embedded-Host verdicts above. After the static-route isolation, the same signed `777763531` packaged app was rerun for all ten plugins with `DSH_NATIVE_HOST_CHILD=1`, using the same fresh-profile install and one real Command Code turn per plugin. Every case again reported `backendReady=true`, `completedTurns=1`, and `sessionRows=1`. Its purpose is narrower: separate the embedded-Host `/gpui` 404 from downstream bridge gaps that remain once the plugin runtime can actually boot. Machine-readable evidence: [child-host control matrix](market-top10/child-host-control-matrix.json).

The shape-matched no-plugin child-Host control measured **315.7 MiB after the turn** (`node`, `dsh-native`, and `dsh`; no WebContent yet) and **535.3 MiB at end state** with one **188.5 MiB** WebContent after opening the right panel, Plugins page, and Settings. Thus a large WebContent process in the plugin rows below is primarily evidence that the shared plugin runtime really booted; it is not marginal plugin heap cost by itself.

| Plugin | Child-Host visible result once `/gpui` boots | Additional missing mechanism exposed beyond the 404 | After-turn / end-state footprint |
|---|---|---|---|
| Wallpaper Engine | No wallpaper, mascot, or first-run modal in the conversation. A raw fallback `Dsh plugin wallpaper engine/library` row appears in the Start panel. Settings becomes transparent/miscomposited with overlapping host content rather than a clean plugin page: [after](market-top10/child-wallpaper-engine-after.png), [right](market-top10/child-wallpaper-engine-right.png), [settings](market-top10/child-wallpaper-engine-settings.png) | Direct body insertion, global destructive CSS, WebGL/canvas/video scene machinery, and region compositing are still incompatible; restoring the route re-exposes host-composition corruption rather than parity | 593.0 / 590.0 MiB |
| Whale Widget | No whale, balance panel, or overlay; shell and Start panel remain stock: [after](market-top10/child-whale-widget-after.png), [right](market-top10/child-whale-widget-right.png) | The 404 is not the only blocker. The remaining failure is somewhere in the index-injected script/host-API/overlay-projection chain; this control does not isolate which of those steps first drops the widget | 530.8 / 550.3 MiB |
| Better Sidebar | The right panel is blank rather than stock or tiled Better Sidebar cards. The `Side card` Settings navigation row returns but its body is blank: [right](market-top10/child-better-sidebar-right.png), [settings row](market-top10/child-better-sidebar-settings-section.png) | `settings.section.icon` is explicitly pending/unhosted, the section body surface does not mount, and the State 2 region takeover suppresses the stock fallback without projecting the replacement tiles | 581.6 / 547.0 MiB |
| GenUI | The fenced `dsh-ui` payload still renders as raw JSON, not the oracle stat card: [after](market-top10/child-genui-after.png) | `tool.call.toolview` with key `render_ui` is explicitly pending/unhosted; transcript fence/tool-view hosting is independent of the static route | 549.2 / 553.2 MiB |
| Claude Style | A partial warm/orange accent reaches native chrome, but the wholesale Claude rebrand, shell layout, right-rail composition, and crab mascot do not: [after](market-top10/child-claude-style-after.png) | Some global theme state or CSS effect crosses the bridge, but selector-driven shell restructuring, right-rail DOM, font/asset injection, and body mascot insertion do not map to GPUI regions | 549.0 / 546.3 MiB |
| Plugin Hub | The `Plugin Hub` Settings navigation row returns, but the marketplace body is blank; the right panel remains stock: [right](market-top10/child-plugin-hub-right.png), [settings row](market-top10/child-plugin-hub-settings-section.png) | This cleanly separates row metadata mirroring from `settings.section` body hosting. The navigation row can be mirrored while the actual React surface still has no native seat/projection | 509.0 / 644.9 MiB |
| MarkText | A raw fallback `Dsh marktext/editor` row appears in the Start panel, without the oracle label/icon treatment; Markdown-editor activation is still not proven because neither runtime's harness opened a Markdown file: [probe](market-top10/child-marktext-editor-probe.png) | Command/row existence is projected, but editor-surface activation, iframe/document hosting, and file open/save messaging remain unverified rather than accepted | 519.4 / 524.8 MiB |
| Liang Skin | The black low-contrast corruption returns once the runtime boots; the oracle portrait/backdrop and composer intensity control remain absent: [after](market-top10/child-liang-skin-after.png) | The default embedded “fail closed” appearance is therefore mostly non-boot, not proof of safe host isolation. Body/global skin CSS reaches far enough to corrupt native contrast but not far enough to reproduce the intended skin or controls | 511.5 / 515.5 MiB |
| Whale Girl | No mascot or overlay appears; the shell remains stock: [after](market-top10/child-whale-girl-after.png) | Direct `document.body` append/MutationObserver overlay projection is still absent even when the runtime route is available | 507.9 / 520.3 MiB |
| Codex UI | The shell remains stock. The `Codex UI` Settings navigation row returns but its body is blank: [after](market-top10/child-codex-ui-after.png), [settings row](market-top10/child-codex-ui-settings-section.png) | `conversation.hero.workspace` and `settings.section.icon` are pending/unhosted and `sidebar.session.action` is wrapper/unhosted; neither clean settings bodies nor destructive workspace/sidebar rewrites reach parity | 565.9 / 542.6 MiB |

Child-Host ground truths:

1. **The `/gpui` route is first-order, but not sufficient.** Restoring it changes real behavior: Settings navigation rows return, raw command rows appear, the runtime WebContent becomes large, and destructive CSS/host corruption returns. The default embedded matrix above therefore measures a non-booting plugin runtime, not a hardened or compatible runtime.
2. **Navigation metadata and body hosting are different mechanisms.** Plugin Hub, Better Sidebar, and Codex UI all prove that a clean Settings row can be mirrored while the surface body remains blank.
3. **The remaining memory evidence is noisy and child-Host-specific.** Plugin end-state totals other than Plugin Hub span **515.5–590.0 MiB** against the **535.3 MiB** no-plugin control, a single-sample delta range of **−19.8 to +54.7 MiB**; those small deltas should not be overinterpreted. Plugin Hub is the outlier at **644.9 MiB** (**+109.6 MiB**), with `node` at **312.9 MiB** versus **219.2 MiB** in the control. These child-Host totals include the extra `dsh` child and are not the production embedded-Host memory target; they exist to expose what changes when the plugin runtime boots.

## Oracle tool and compaction parity

Workflow and compaction execution were re-measured in the packaged native app and the plain TypeScript web oracle at `777763531` (after the embedded-Host and compaction-sidebar commits), using one explicit real Command Code turn that required exactly one foreground `workflow` call with two child agents. Session-event evidence was read from the durable `session.v4.jsonl.zstd` files rather than inferred from visible text.

### `workflow` execution

**Verdict: packaged-native execution still fails before the workflow starts, including under the embedded Host plane.**

| Runtime | Durable execution evidence | Transcript evidence |
|---|---|---|
| Oracle web | 1 `workflow` tool call/result, 0 tool errors, 1 `tool-workflow/run-start`, 2 `tool-workflow/agent-start`, 2 `tool-workflow/agent-end`, 1 `tool-workflow/run-end`; result text contains `workflow "native-parity-probe" completed (2 agents)` and `workflow-parity-complete` | Dedicated workflow card appears while running and completes; right sidebar lists two subagents |
| Packaged native | 1 `workflow` tool call/result, 1 tool error, zero run-start/agent/run-end events | No workflow card or progress chrome appears; after expansion the transcript has only generic process/context/called-tools chrome |

The exact native tool error is unchanged:

```text
Error: workflow run failed: workflow execution failed (worker-exit): this.ctx.subprocess.resolveExecutable is not a function
```

The parent assistant still says `workflow-parent-done` because it was instructed to reply after the tool result; that text is not evidence of successful workflow execution. The blocking mechanism is backend/host capability exposure before workflow run events exist, not merely missing transcript chrome. It is now isolated precisely: the embedded JS compatibility worker's `subprocess` projection implements `spawn(spec)` for simple bridged tools but does not implement the `SubprocessRuntime.resolveExecutable` method that the legacy PTC runtime calls. Embedding the desktop Host plane did not close this projection gap; it is not evidence that process spawning in general is broken.

### `workflow` transcript chrome

Oracle running state shows a separate durable workflow node beneath the generic `Run workflow` row:

- root card `native-parity-probe · 2 members · Running`;
- nested `probe · 2 members · Running 2` phase;
- child rows `child one` and `child two`, each `Running`;
- run and phase disclosure rows are expanded (`aria-expanded=true`);
- the right sidebar shows `Subagents · 2 in progress`.

Oracle completed state keeps the dedicated card: the root run disclosure remains expanded while the phase disclosure is collapsed (`aria-expanded=false`), and the sidebar changes to `2 completed`. Native never reaches this state because the workflow worker exits before any run events. There is no native `[data-workflow-run]`-equivalent card, no phase tree, no child rows, and no subagent sidebar entries.

Evidence: [oracle running](tool-parity/oracle-workflow-progress.png), [oracle completed](tool-parity/oracle-workflow-final-expanded.png), [native failed turn](tool-parity/native-workflow-progress.png), [native expanded final chrome](tool-parity/native-workflow-final-expanded.png).

### Compaction command and presentation

**Execution verdict: manual `/compact` still fails in packaged native.** The command is parsed and submitted, but native returns `compaction is not available for this agent`; durable native evidence has zero `compaction/start`, `compaction/summary`, and `compaction/end` events. The same command in oracle succeeds with one of each event and one `command/done` row. Evidence: [native command failure](tool-parity/native-compact-command-unavailable.png).

A stronger live control removes the restart-state explanation: in the same packaged-native process, immediately after the workflow probe turn completed, `/compact` was submitted without reopening the session. The durable log still shows `command/run` followed one millisecond later by `command/done` with exactly `compaction is not available for this agent`, and zero compaction lifecycle events. In the native implementation this message is emitted when `CompactionSettings.engine_for_agent(agent_id)` finds no bound engine, so the failing boundary is compaction service-scope/engine binding rather than command parsing, restart state, or transcript presentation. Evidence: [live native failure](tool-parity/native-compaction-live-unavailable.png), [live control data](tool-parity/compaction-live-result.json).

**Presentation verdict for an already-compacted session: native now matches oracle at the tested chrome level.** Oracle does not use an inline dropdown. Its marker is a row reading `compact · Compacted 7 history items (~1431 tokens)` in this probe; the button has no `aria-expanded` state. Clicking it opens a right-sidebar document tab titled `Context summary`; the transcript itself does not expand. Evidence: [oracle marker](tool-parity/oracle-compaction-marker.png), [oracle sidebar summary](tool-parity/oracle-compaction-sidebar-summary.png).

To isolate rendering independent of the native command failure, the oracle-generated compacted session file was copied verbatim into the packaged native session store and reopened. At `777763531`, native also opens a right-sidebar `Context summary` tab rather than expanding inline. In this probe the summary body is the same single line (`workflow-parent-done`) in both runtimes because that is the summary content the oracle generated. Evidence: [native compacted marker](tool-parity/native-compacted-marker.png), [native sidebar summary](tool-parity/native-compaction-sidebar-summary.png).

The precise remaining delta is therefore execution, not the tested presentation path:

| Surface | Oracle | Packaged native |
|---|---|---|
| Manual `/compact` execution | Succeeds | Fails: `compaction is not available for this agent` |
| Existing compaction marker behavior | Opens right-sidebar `Context summary` document | Opens right-sidebar `Context summary` document |
| Inline summary expansion | Not used | Not used |
| Sidebar tab | `Context summary` appears | `Context summary` appears |

The copied-session test is only a rendering probe. It does not prove native compaction generation, and any missing child-session state is an artifact of copying the parent session without child-session state rather than a product defect.

### `todo_write` auxiliary execution and presentation check

**Verdict at `777763531` under the embedded Host plane: pass in both packaged native and oracle.** A separate explicit real Command Code turn required exactly one `todo_write` call replacing the whole list with `alpha todo probe` (`pending`) then `beta todo probe` (`in_progress`). Durable evidence is identical in both runtimes: one tool call, one tool result, zero tool errors, one `todo/write` event, the exact expected two-item list, result text `Updated todo list: 1 pending, 1 in progress, 0 completed.`, and final parent text `todo-parent-done`.

The visible transcript chrome is also equivalent: both runtimes collapse the todo state into a `To-dos · 1 in progress · 1 pending` disclosure immediately above the composer. Evidence: [native todo final](tool-parity/native-todo-final.png), [oracle todo final](tool-parity/oracle-todo-final.png).

### `bash` auxiliary execution and presentation check

**Verdict at `777763531` under the embedded Host plane: pass in both packaged native and oracle.** A separate explicit real Command Code turn required exactly one `bash` call running `printf "bash-probe-ok"` with description `Verify bash tool execution`. Durable evidence is identical in both runtimes: one tool call, one tool result, zero tool errors, the exact requested command, probe output `bash-probe-ok`, and final parent text `bash-parent-done`.

The visible completed transcript chrome is also equivalent: both runtimes collapse the process details into the generic completed-turn disclosure. Evidence: [native bash final](tool-parity/native-bash-final.png), [oracle bash final](tool-parity/oracle-bash-final.png). This pass shows that the bash execution path still works under the embedded Host plane; it does not exercise the JS bridge's incomplete `subprocess` projection used by the PTC/workflow worker. The contrast confirms that the workflow failure is a projection-surface gap, not a total inability to execute commands.

### Other embedded-Host service-projection gaps observed

The packaged `dsh-native.log` from the same measured profile also records unrelated-looking legacy Host mounting failures that should be treated as compatibility evidence, not noise: `settings` fails with `Cannot read properties of undefined (reading 'loader')`, `deepseek-account` lacks `ctx.authorization.registerFlow`, `permission` rejects the mounted bash executor as unconfined, `image-offload` lacks `ctx.sessions.registerMessageProjection`, `workspace` lacks `ctx.sessionPersistence.list`, `directory-picker` lacks `ctx.loader.create`, `session-checkpoint-policy` lacks injected `sessions`, and `session-controller` / `workspace-controller` report missing `fileUploads` and/or `workspaceRegistry`. These warnings are **not** yet proven causal for the manual-compaction engine-binding failure; the only fully proven tool-projection causal chain in this document is workflow's missing `subprocess.resolveExecutable`. They are still high-value Host parity gaps for the implementation lanes.

## Validation use for wall-breaking work

Minimum acceptance checks implied by this matrix:

1. **Embedded-Host asset route / Wall 6 entry condition:** first make `/gpui/plugin-runtime.html` and its assets answer 200 in the default embedded Host. The child-Host control predicts that clean Settings navigation rows can then return, but it also proves that route restoration alone will not render their bodies, overlays, mascots, transcript toolviews, or destructive region transformations; those are separate acceptance checks.
2. **Wall 3 / compositing:** Wallpaper Engine must layer video/WebGL/canvas beneath native content without blacking out the conversation or inverting contrast; mascots must remain above the shell without blocking input.
3. **Wall 2 / State 2:** Better Sidebar's tiled right-panel start page and Codex UI's shell/composer transformation must reproduce the oracle layout, not merely open the stock panel or mount isolated slots.
4. **Wall 1 / memory:** preserve process consolidation (no separate `dsh` child) while re-measuring after the plugin-runtime route is fixed. The current roughly 348–369 MiB after-turn single-plugin numbers and **352.9 MiB** no-plugin end-state floor are only broken-runtime references because the WebContent plugin runtime loads a 404 page; they are not proof of memory cost under functioning plugin surfaces.
5. **Wall 7 / backend:** Whale Widget and Better Sidebar need their host routes/services to work in the packaged embedded backend, not only in the oracle web server.
6. **Transcript hosting:** GenUI's fenced probe must render the stat card rather than raw JSON.

## Raw harness provenance

The working harness and full artifacts remain outside the repo in `/Users/devin/repos/dsh-lane-d-testing/artifacts` on the measurement VM. Committed screenshots are the stable evidence set. The harness used fixed-coordinate replay and CDP automation; it is suitable for this matrix but not yet a general CI gate.
