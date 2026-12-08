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
