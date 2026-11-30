//! Browser build of the DSH GPUI client.
//!
//! On `wasm32-unknown-unknown` this crate boots gpui's web backend into a
//! `<canvas>` and talks to the `dsh-web` server over its HTTP and WebSocket
//! protocol. Natively the library is empty; the `dsh-gpui-web-build` binary
//! produces the browser artifact. Plan: `rust/vendor/GPUI-WASM-PLAN.md`.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod diagnostics;
#[cfg(target_arch = "wasm32")]
mod fonts;
#[cfg(target_arch = "wasm32")]
mod text_fixture;
#[cfg(target_arch = "wasm32")]
mod transport;
#[cfg(target_arch = "wasm32")]
mod stack_segment;
