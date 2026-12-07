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
#[path = "file_events_web.rs"]
mod file_events;
#[cfg(not(target_arch = "wasm32"))]
#[path = "file_events_native.rs"]
mod file_events;
pub(crate) use file_events::*;

#[cfg(target_arch = "wasm32")]
#[path = "browser_frames_web.rs"]
mod browser_frames;
#[cfg(not(target_arch = "wasm32"))]
#[path = "browser_frames_native.rs"]
mod browser_frames;
pub(crate) use browser_frames::*;

#[cfg(target_arch = "wasm32")]
pub(crate) mod plugin_bridge_web;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod plugin_bridge_native;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod plugin_index_native;
#[cfg(target_os = "macos")]
pub(crate) mod plugin_theme_native;
#[cfg(target_os = "macos")]
pub(crate) mod index_overlay_native;
#[cfg(target_os = "macos")]
pub(crate) mod web_client_native;

/// A part of an image, `(x, y, width, height)`, and the pixels to draw it at.
pub(crate) type Crop = ((f64, f64, f64, f64), (f64, f64));

/// `url` with its `theme` query set to the application's color scheme.
pub(crate) fn url_with_theme(url: &str, dark: bool) -> String {
    let Ok(mut parsed) = gpui::http_client::Url::parse(url) else {
        return url.to_owned();
    };
    let theme = if dark { "dark" } else { "light" };
    let mut pairs = parsed
        .query_pairs()
        .filter(|(name, _)| name != "theme")
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    pairs.push(("theme".to_owned(), theme.to_owned()));
    let query = pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode_uri_component(name), encode_uri_component(value)))
        .collect::<Vec<_>>()
        .join("&");
    parsed.set_query(Some(&query));
    parsed.to_string()
}
