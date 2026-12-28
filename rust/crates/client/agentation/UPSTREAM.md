# Upstream

Adapted from [gpui-agentation](https://github.com/emmanuel-defreitas/gpui-agentation) at commit `6a958c2`, MIT licensed; see [LICENSE](LICENSE).

`src/style.rs` keeps the read-only style formatting from upstream's `inspection/style.rs`, ported to the vendored gpui: text color reads `style.text`, and a solid background reads `Background::as_solid`.
`src/lib.rs` replaces upstream's capture with one that records the call site, element path, bounds and written style of the selected element.
Upstream's store, MCP bridge, drawing tools and overlay are not used; the native client draws its own overlay.

gpui-agentation was extracted from `exegia/gpui-corpora`; its inspection code retains notices for Ely GPUI Components and [`joris-gallot/gpui-devtools`](https://github.com/joris-gallot/gpui-devtools) commit `e967606`. [LICENSE](LICENSE) carries all three MIT notices.
The floating toolbar in `apps/dsh-gpui-web/src/app/ui_feedback.rs` follows upstream's annotation toolbar, drawn with DSH design-system components.
