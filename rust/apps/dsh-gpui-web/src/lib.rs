//! Browser build of the DSH GPUI client.
//!
//! On `wasm32-unknown-unknown` this crate boots gpui's web backend into a
//! `<canvas>` and talks to the `dsh-web` server over its HTTP and WebSocket
//! protocol. Natively the library is empty; the `dsh-gpui-web-build` binary
//! produces the browser artifact. Plan: `rust/vendor/GPUI-WASM-PLAN.md`.

#[cfg(all())]
mod app;
#[cfg(not(target_arch = "wasm32"))]
mod bootstrap;
#[cfg(all())]
mod diagnostics;
#[cfg(target_os = "macos")]
mod inspection;
#[cfg(not(target_arch = "wasm32"))]
mod launch_trace;
#[cfg(all())]
mod fonts;
#[cfg(all())]
mod text_fixture;
#[cfg(all())]
mod platform;
#[cfg_attr(target_arch = "wasm32", path = "platform/transport_web.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "transport_native.rs")]
mod transport;
#[cfg(all())]
mod stack_segment;

#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub use launch_trace::mark;
#[cfg(not(target_arch = "wasm32"))]
pub use app::run_native;
#[cfg(not(target_arch = "wasm32"))]
pub use bootstrap::run_native_bootstrapped;
