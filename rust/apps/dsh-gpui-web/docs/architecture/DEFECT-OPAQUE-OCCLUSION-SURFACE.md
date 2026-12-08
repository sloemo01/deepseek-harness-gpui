# Defect: blank opaque plugin-runtime occlusion surface (skin archetype)

Status: reported to embed lane. Prime suspect for three top-10 plugins at once.

## Symptom

When a destructive skin/theme plugin (claude-style, codex-ui, liang-skin) is
composed into the desktop profile and activated by a real turn in the packaged
native app, a **blank opaque borderless surface** composites over the app
window and hides essentially all chrome and content. Captured with OS-level
`screencapture`, so this is user-visible truth, not a frame-capture artifact.

Machine-measured overlay coverage and color (uniform-region scan, 1600×1200
captures, mid-turn):

| Plugin | Overlay color | Coverage |
|---|---|---|
| claude-style | pure white rgb(255,255,255) | ~68% of screen (x 70–1520, y 140–1050) |
| codex-ui | pure white rgb(255,255,255) | ~56% of screen (x 70–1520, y 140–890) |
| liang-skin | light warm gray rgb(232,233,229) | ~67% of screen (x 70–1520, y 150–1050) |

The liang-skin gray is suggestive: its skin tokens include translucent light
glass colors — the surface may be painting a plugin-derived solid background
while all foreground content is absent or invisible.

Evidence captures: `market-top10/acceptance-native/<slug>/os-mid.png` and
`os-final.png` for each of the three.

## Decisive counter-evidence that the surface chain partially works

In the same harness, at the same head, **whale-widget's mascot canvas renders
correctly** through what is believed to be the same plugin-runtime surface —
visible bottom-right, position matching oracle. And **wallpaper-engine's
destructive direct-CSS mutations reach the composition** (dark liquid-glass
transcript, cyan-tinted sidebar text, floating mascot top-center).

So: plugin activation works, client entries execute, canvas painting works,
and direct-DOM CSS partially works. What fails is specific to the
skin-archetype rendering path.

## Narrowed hypotheses for the lanes

1. **Opacity/compositing**: the plugin-runtime WKWebView surface is supposed
   to be transparent/punch-through except where plugin content paints, but
   composites as a solid opaque window. This explains blank-white exactly,
   and why whale-widget escapes — its mascot is content painted inside the
   surface, visible regardless of the surface's own background.
2. **Skin plugins paint nothing because their mechanism is host-DOM rewriting**
   (`querySelector`/`[data-slot]`/MutationObserver against the embedded web
   client's DOM) — inside the plugin-runtime webview there is no host DOM to
   rewrite, so the plugin's mutations no-op and the surface stays blank. If
   the surface were transparent the user would see stock chrome underneath
   (still a failure, but invisible rather than app-breaking). The opaque
   compositing turns a silent no-op into total occlusion.
3. Both are true at once: the fix is (a) make the surface transparent by
   default AND (b) route skin mutations at a target that exists.

## Reproduction

Harness: `/Users/devin/repos/dsh-lane-d-testing/native_acceptance_runner.py`
(serialized, one plugin per boot, real Command Code turn, OS-level captures at
15 s/27 s/final). Packaged app assembled with
`rust/apps/dsh-gpui-web/tools/build-dsh-app.sh` at `4f5ff84d8` plus the
activation wave (`5fbf94b84`/`c5377926c`/`7db8d26ea`); binary predates
`4b7e6b754`. Any of the three plugins composed via the claude-style insert
pattern in `cordis.patch.yml` reproduces it; stock control boots render
normally, so the occlusion is plugin-triggered.

## Root cause and fix (2026-12-08, VM-measured)

**Cause, machine-verified.** The surface is the plugin-runtime document
painting its own page. Both web views are native-transparent
(`setOpaque: NO`, `drawsBackground = NO`), so the white came from content:
an in-document probe (temporary, not committed) listed every visible element
painting an opaque background over ≥30% of the viewport. With
claude-style active it found exactly two: `HTML` and `BODY`, each
`rgb(255, 255, 255)` across the full 1440×900, neither marked additive.
claude-style paints the root through attribute-qualified selectors
(`html[data-dsh-claude-palette…]`, `body[data-dsh-claude-style][data-dsh-claude-palette=claude]:not([data-we-wallpaper])`),
which outrank the bridge's plain `html, html body { background: transparent }`.
Hypothesis 1 above is the mechanism; hypothesis 2 explains why the page paints
only background (the skin's DOM rewrites target the hidden product tree).

**Fix.** `gpui-bridge.ts` pins `background-color: transparent` and
`background-image: none` as inline `!important` on `<html>` and `<body>` —
inline important outranks every author rule — and re-asserts the pin when a
plugin rewrites those inline styles, stashing the plugin's own inline value in
`data-gpui-root-paint`. GPUI is the page; the runtime document paints only
plugin widgets. `plugin_theme.js` reads the plugin's *intended* root paint
(wallpaper `url()` detection) by restoring the stash for its synchronous read
and re-pinning in `finally`, so no frame ever paints it.

**Verification, packaged app** (`build-dsh-app.sh`, head `7d5abc249` + fix,
Devin VM macOS 26.6 / 1600×1200 display; counts are `#d97757` ±24):

| Capture | Before | After |
|---|---:|---:|
| claude-style, OS-level window | 31 (dock only; window uniform `#ffffff`) | **617** |
| claude-style, GPUI frame 1440×900 | 586 | 586 |
| stock, OS-level | 31 | 31 |
| oracle web client, claude-style, 1440×900 (notice dismissed) | 1,107 | — |

The in-document probe after the fix reports `htmlBg`/`bodyBg` =
`rgba(0, 0, 0, 0)` and zero full-viewport painters at 3 s and 8 s.
Theme-reader regression check (real Chrome, bridge hold applied): plugin
wallpaper `/wall.png` and a stashed inline wallpaper are both read; the
unmodified reader returns `null` for both (negative control). Existing checks:
`tsc --noEmit` (apps/web), `gpui-bridge-surfaces.spec.ts` 9/9,
`plugin_theme_native` 2/2.

**What this does not close.** The token hoist now reaches the visible window
(brand mark, Preview chip, send button, folder icon recolor), but the Claude
*shell* — `✳ Claude` brand mark, pixel crab, Anthropic Sans, `Accept edits`
composer — is still absent natively: those are slot/overlay mechanisms (brand
mark slots, body overlays anchored to the composer), queue items P0 #4 / P1.
codex-ui and liang-skin were not re-measured in this pass.

Evidence: `occlusion-fix/` — oracle, native before/after OS captures, GPUI
frame, stock control.
