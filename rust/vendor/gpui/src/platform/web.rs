//! Browser platform backend for `wasm32-unknown-unknown`.
//!
//! One gpui window maps to one `<canvas>`. The browser owns the event loop:
//! [`WebDispatcher`] runs gpui's task queue from `MessageChannel` macrotasks,
//! `requestAnimationFrame` drives frame requests, and DOM events on the canvas
//! and a hidden IME `<textarea>` become [`crate::PlatformInput`]. Scenes are
//! drawn with WebGL2 (see `renderer.rs`); text uses fontdb, rustybuzz, and
//! tiny-skia. Design and memory budget: `rust/vendor/GPUI-WASM-PLAN.md`.

pub(crate) mod atlas;
mod browser_glyphs;
mod dispatcher;
mod display;
mod events;
mod platform;
mod renderer;
mod shaders;
mod text_system;
mod timer;
mod window;

pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use platform::*;
pub(crate) use text_system::*;
pub use timer::Timer;
pub(crate) use window::*;

pub use platform::{WebLaunchOptions, set_launch_options};
pub use renderer::RendererStats;
pub use window::last_renderer_stats;

pub(crate) type PlatformScreenCaptureFrame = ();

pub(crate) fn supports_smooth_corners() -> bool {
    use wasm_bindgen::{JsCast, JsValue};

    thread_local! {
        static SUPPORTED: bool = (|| {
            let css = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("CSS")).ok()?;
            let supports: js_sys::Function =
                js_sys::Reflect::get(&css, &JsValue::from_str("supports")).ok()?.dyn_into().ok()?;
            supports.call2(&css, &"corner-shape".into(), &"superellipse(1.5)".into()).ok()?.as_bool()
        })().unwrap_or(false);
    }
    SUPPORTED.with(|supported| *supported)
}
