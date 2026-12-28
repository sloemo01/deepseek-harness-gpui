//! The only place the shared UI touches its host platform. Browser builds use
//! the DOM; native builds use the operating system through gpui and std.

use std::sync::Arc;

use gpui::RenderImage;

/// The side of a button in a bar at the top that a mouse sees as `mouse` points.
pub(crate) fn touch_size(mouse: f32) -> f32 {
    if touch_device() { mouse.max(dsh_ui_prelude::touch::ROW) } else { mouse }
}

/// Pictures a second, from when each was taken, in milliseconds. Half of the
/// gaps are shorter than the one this uses, so a few late pictures do not count.
#[cfg(any(target_arch = "wasm32", test))]
fn rate_of(times: &[f64]) -> Option<f64> {
    let mut gaps: Vec<_> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let gap = gaps.get(gaps.len() / 2)?;
    (*gap > 0.0).then(|| 1000.0 / gap)
}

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

#[cfg(target_os = "macos")]
pub(crate) mod live_capture;
/// The chat's window that computer use works in, for Live View.
#[cfg(target_os = "macos")]
pub(crate) mod live {
    pub(crate) use dsh_experimental_computer_use_cua_driver_native::{live::*, rollout::rollout};
}
#[cfg(target_arch = "wasm32")]
#[path = "live_web.rs"]
pub(crate) mod live;
#[cfg(target_arch = "wasm32")]
pub(crate) use live as live_capture;

#[cfg(target_os = "macos")]
pub(crate) mod notices;

#[cfg(target_os = "macos")]
pub(crate) mod stop_key;

#[cfg(target_os = "macos")]
mod system_picture;
#[cfg(target_os = "macos")]
pub(crate) use system_picture::system_picture;

/// The picture in `bytes` that only the operating system reads, with no side
/// longer than `edge`. No such reader is known here.
#[cfg(not(target_os = "macos"))]
pub(crate) fn system_picture(_bytes: &[u8], _edge: u32) -> Option<image::RgbaImage> {
    None
}

#[cfg(target_arch = "wasm32")]
mod audio_web;
#[cfg(target_arch = "wasm32")]
pub(crate) use audio_web::AudioQueue;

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

#[cfg_attr(target_arch = "wasm32", path = "voice_web.rs")]
#[cfg_attr(target_os = "macos", path = "voice_native.rs")]
#[cfg_attr(not(any(target_arch = "wasm32", target_os = "macos")), path = "voice_none.rs")]
mod voice;
pub(crate) use voice::VoicePage;

pub(crate) mod plugin_bridge;
#[cfg(target_arch = "wasm32")]
mod plugin_frame_web;
pub(crate) mod plugin_index;
pub(crate) mod plugin_theme;
#[cfg(target_os = "macos")]
#[cfg(target_os = "macos")]
pub(crate) mod web_client_native;

/// A part of an image, `(x, y, width, height)`, and the pixels to draw it at.
pub(crate) type Crop = ((f64, f64, f64, f64), (f64, f64));

/// The parts of `picture` that `crops` takes of its size, and that size.
fn cropped(
    picture: &image::RgbaImage,
    crops: impl FnOnce(f64, f64) -> Vec<Crop>,
) -> Option<(Vec<Arc<RenderImage>>, (f32, f32))> {
    let natural = (picture.width(), picture.height());
    if natural.0 == 0 || natural.1 == 0 {
        return None;
    }
    let drawn = crops(natural.0.into(), natural.1.into())
        .into_iter()
        .map(|crop| crop_to(picture, crop))
        .collect::<Option<Vec<_>>>()?;
    Some((drawn, (natural.0 as f32, natural.1 as f32)))
}

fn crop_to(source: &image::RgbaImage, ((x, y, w, h), (width, height)): Crop) -> Option<Arc<RenderImage>> {
    let (width, height) = (width.round().max(1.0) as u32, height.round().max(1.0) as u32);
    let part = image::imageops::crop_imm(
        source,
        x.max(0.0) as u32,
        y.max(0.0) as u32,
        w.max(1.0) as u32,
        h.max(1.0) as u32,
    )
    .to_image();
    let mut resized = if part.dimensions() == (width, height) {
        part
    } else {
        image::imageops::resize(&part, width, height, image::imageops::FilterType::Triangle)
    };
    // gpui's RenderImage takes BGRA.
    for pixel in resized.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(resized)])))
}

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
