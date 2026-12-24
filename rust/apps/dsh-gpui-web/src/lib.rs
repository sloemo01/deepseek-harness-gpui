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
#[cfg(any(target_os = "macos", windows))]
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
#[cfg(windows)]
pub use bootstrap::run_windows_bootstrapped;

#[cfg(test)]
mod page_clock_tests;

#[test]
fn native_release_labels_agree_with_the_target_package() {
    let version = env!("DSH_PACKAGE_VERSION");
    assert_eq!(version, "0.3.0-rc.4");
    let label = env!("DSH_BUILD_LABEL");
    assert!(label == version || label.starts_with(&format!("{version}-")));
}
