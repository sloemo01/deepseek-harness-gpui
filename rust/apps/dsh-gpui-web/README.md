# dsh-gpui-web

Browser build of the DSH GPUI client. On `wasm32-unknown-unknown` the library boots gpui's web backend (`rust/vendor/gpui/src/platform/web`) into a `<canvas id="dsh-gpui">`; natively it is empty. The design, dependency-pruning map, and milestones live in [`rust/vendor/GPUI-WASM-PLAN.md`](../../vendor/GPUI-WASM-PLAN.md).

The Leptos client (`apps/web`, `crates/client/web`) remains the shipped browser client until this crate reaches parity.

## Build

Requires the `wasm32-unknown-unknown` target and a `wasm-bindgen` CLI matching the `wasm-bindgen` version in `rust/Cargo.lock` (or `WASM_BINDGEN` pointing at one).

```bash
cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev
```

The builder compiles into `rust/target/wasm` and writes `index.html`, the wasm-bindgen glue, and the wasm module to `<dist>/gpui/`, where `<dist>` defaults to `DSH_WEB_DIST` or `apps/web/dist`. The payload contains no handwritten JavaScript; the glue starts the module itself.

## Smoke test

```bash
node apps/dsh-gpui-web/smoke/smoke.mjs --dir apps/web/dist/gpui --frames 300 --screenshot /tmp/gpui.png
```

The test serves the artifact directory (or loads `--url`), waits for the app's `window.dshGpui.report()` hook, and records wasm linear memory and renderer counters at boot, after first paint, and after `--frames` steady-state frames. It fails when the frame loop does not advance, when the page reports an error, or when steady-state growth exceeds `--max-growth-bytes`. It needs Playwright with Chromium; WebGL2 runs on SwiftShader in headless mode.

## Measurements

Milestone 1 boot surface (animated quads requesting a frame on every render), headless Chromium 1280×800 at device pixel ratio 1:

| Measure | Release (bytes) | Dev (bytes) |
| --- | --- | --- |
| Linear memory at boot | 6,946,816 | 7,405,568 |
| Linear memory after first paint | 6,946,816 | 7,405,568 |
| Linear memory after ~300 further animated frames | 6,946,816 | 7,405,568 |
| Steady-state growth | 0 | 0 |
| GPU instance buffers | 8,192 | 8,192 |
| Instance bytes uploaded per frame | 1,264 | 1,264 |
| wasm module (no wasm-opt) | 4,135,874 | 47,867,598 |

A native RSS comparison needs the same surface on both sides; it is recorded from milestone 2 (home hero), the first surface the native app also renders.
