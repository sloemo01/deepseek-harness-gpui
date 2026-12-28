//! What gpui itself reads from the browser on `wasm32-unknown-unknown`. The
//! browser platform and renderer are in `gpui_platform`.

mod timer;

pub use timer::Timer;

/// Whether the browser runs on macOS, where Command is the shortcut modifier.
pub(crate) fn is_mac() -> bool {
    web_sys::window()
        .and_then(|window| window.navigator().user_agent().ok())
        .is_some_and(|agent| agent.contains("Macintosh"))
}
