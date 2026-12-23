# Market legacy DOM compatibility

Native GPUI does not expose a composer DOM. `dsh-status-rotator` queries `[data-slot="conversation.composer.bar"]` and modifies what it finds. A slot bridge may execute the plugin but does not supply that target. The [market survey](MARKET-UI-MECHANISM-SURVEY.md) also found widespread raw CSS; translating named colors cannot preserve arbitrary selectors, layout rules, or mutations.

## Runtime by compatibility bucket

| Bucket | Target runtime |
|---|---|
| A — Pure backend | Activate configured Node plugins lazily when needed; no client runtime. |
| B — Token theme / static | Resolve supported colors and wallpaper into the native GPUI Theme before first paint. The 0 ms target means no JS, WebView, network, or image decode wait on the first-frame path, not a measured zero CPU cost. |
| C — Clean slot / React | An in-process JavaScriptCore runtime produces native GPUI slot elements for first paint, with slot-owned updates and disposal. This is a design target; it requires a component and event contract, not emulation of arbitrary React DOM APIs. |
| D — Raw DOM / WebGL / host hacks | Use a single shared WKWebView per Web workspace with the real Web client DOM. Add narrow selector/DOM shims for observed gaps, such as a presence marker for an independent boot widget; synthetic nodes do not support arbitrary host-DOM mutation. |

The UI sample ranks D, C, A, then B. Prototype the shared client and verify its real plugins first, including structured index injection. Specify C's first-frame contract next, retain the lazy backend for A, then implement B's translation for token-only contributions. Mixed themes that also patch the Web client remain D even when a subset of their colors can translate to GPUI.

## Option 1: Tier-2 Web client mode

Run the genuine React/Cordis Web client in a top-level, host-locked WKWebView inside a DSH application window. Web mode owns its composer, navigation and session selection; the Rust Host owns the data and plugin routes. Run one Web client per window, not one per plugin or conversation. The native client does not try to synchronize the Web client's drafts, focus, selection, or unsaved view state. Shut down the view when its window closes. Native startup never creates this view unless Web mode is explicitly requested.

The first prototype is opted into at launch via `DSH_NATIVE_WEB_CLIENT=1`, leaving the existing native window path unchanged. Package the genuine Web frontend build as an app resource; serve it from the existing, authenticated desktop origin. Do not open an independent server or ship market source as app code. Keep the Web client's existing boot contract: native Host client-module rows, plus the desktop worker's structured plugin rows, followed by raw index transforms. A Web-mode boot document may run installed plugins' inline scripts and styles in that opt-in view; retain exact-origin navigation and do not change the native plugin frame or public browser policy.

This path can deliver index injection inside the Web workspace without duplicating its DOM. It does not supply a transparent overlay over the native workspace, which is a distinct requirement. Desktop-only Electron capabilities, plugin-specific transport dependencies, and unrelated boot incompatibilities still require verification. No activation heuristic should switch a live native conversation to Web mode based on lexical signals.

## Option 2: Native-only reporting

Keep native sessions fast and accurately report unavailable behavior when a plugin declares or is observed to require Web-only DOM. For the status rotator, the exact reason is: “This plugin modifies the Web composer DOM. The native conversation does not have that DOM.” Route people to Web mode where available. Do not classify every selector use as a failure: many selectors are scoped to a plugin's own surface, and the native slot catalog reports only missing slots, not arbitrary browser dependencies.

## Decision and acceptance

Prototype Option 1 as an explicit mode, not as an automatic fallback. Retain Option 2 as the native-mode explanation, not a compatibility substitute. In a packaged app using the same desktop Host, verify a Web conversation with the real status rotator and a raw-CSS plugin, an unmodified native session, and the absence of a Web client view when native mode starts. Only claim support for plugin behavior actually observed.
