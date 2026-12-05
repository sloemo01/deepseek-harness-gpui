//! The only place the shared UI touches its host platform. Browser builds use
//! the DOM; native builds use the operating system through gpui and std.

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::*;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::*;

#[cfg(target_arch = "wasm32")]
#[path = "web_files.rs"]
mod files;
#[cfg(not(target_arch = "wasm32"))]
#[path = "native_files.rs"]
mod files;
pub(crate) use files::*;

#[cfg(target_arch = "wasm32")]
pub(crate) mod plugin_bridge_web;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod plugin_bridge_native;

/// A part of an image, `(x, y, width, height)`, and the pixels to draw it at.
pub(crate) type Crop = ((f64, f64, f64, f64), (f64, f64));
