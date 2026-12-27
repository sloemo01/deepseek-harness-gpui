//! Browser platform backend for `wasm32-unknown-unknown`.
//!
//! One gpui window maps to one `<canvas>`. The browser owns the event loop:
//! [`WebDispatcher`] runs gpui's task queue from `MessageChannel` macrotasks,
//! `requestAnimationFrame` drives frame requests, and DOM events on the canvas
//! and a hidden IME `<textarea>` become [`crate::PlatformInput`]. Scenes are
//! drawn with `wgpu` (`gpu_renderer`) on WebGPU, or on WebGL2
//! where the browser has no WebGPU; text uses fontdb, rustybuzz, and
//! tiny-skia. Design and memory budget: `rust/vendor/GPUI-WASM-PLAN.md`.

pub(crate) mod atlas;
mod browser_glyphs;
mod clipboard;
mod dispatcher;
mod display;
mod events;
mod platform;
mod text_system;
mod window;

pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use platform::*;
pub(crate) use text_system::*;
pub(crate) use window::*;

pub use clipboard::copy_text;
pub use platform::{WebLaunchOptions, set_launch_options};
pub use window::{draw_with_webgpu, last_renderer_stats, webgpu_in_use};

/// Per-frame renderer counters, exposed for memory and performance smoke tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct RendererStats {
    /// Frames drawn since the renderer was created.
    pub frames: u64,
    /// Draw calls issued for the most recent frame.
    pub draw_calls: u32,
    /// Instance and vertex bytes uploaded for the most recent frame.
    pub uploaded_bytes: usize,
    /// Bytes of GPU buffer storage currently allocated for instance data.
    pub gpu_buffer_bytes: usize,
    /// Bytes of GPU texture storage held by atlas textures.
    pub gpu_atlas_texture_bytes: usize,
    /// Bytes of GPU storage held by the path intermediate targets.
    pub gpu_path_target_bytes: usize,
    /// Bytes of GPU storage held by backdrop filter intermediate targets.
    pub gpu_backdrop_target_bytes: usize,
    /// Capacity in bytes of the renderer's reusable CPU scratch buffers.
    pub scratch_capacity_bytes: usize,
    /// Atlas textures per kind: monochrome, polychrome.
    pub atlas_textures: [usize; 2],
    /// Resident atlas tiles.
    pub atlas_tiles: usize,
    /// Atlas tiles evicted since startup.
    pub atlas_evicted_tiles: u64,
}
