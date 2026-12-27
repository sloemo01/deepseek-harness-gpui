//! Picture files for the composer: their names, the mask of an erased area
//! (image-official-tools.js), and reading and writing pixels.

use std::io::Cursor;

use image::{AnimationDecoder, ImageDecoder as _, Rgba, RgbaImage};

/// Aspect ratios offered by Resize, with the copy key of each name.
pub(super) const RATIOS: [(&str, &str); 5] = [
    ("imageRatio_square", "1:1"),
    ("imageRatio_portrait", "3:4"),
    ("imageRatio_story", "9:16"),
    ("imageRatio_landscape", "4:3"),
    ("imageRatio_widescreen", "16:9"),
];

/// One brush stroke: its width as a fraction of the image's short edge, and
/// the points it passes, as fractions of the width and height.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Stroke {
    pub(super) size: f32,
    pub(super) points: Vec<(f32, f32)>,
}

/// File names without what a file system refuses, and without an ending.
fn stem(name: &str) -> String {
    let clean = file_name(name);
    match clean.rsplit_once('.') {
        Some((stem, ending))
            if !stem.is_empty()
                && !ending.is_empty()
                && ending.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            stem.to_owned()
        }
        _ => clean,
    }
}

pub(super) fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_end_matches(['.', ' ']).trim();
    if clean.is_empty() {
        "image.png".into()
    } else {
        clean.into()
    }
}

/// The two numbers of an aspect ratio such as `16:9`.
pub(super) fn sides(ratio: &str) -> Option<(f32, f32)> {
    let (width, height) = ratio.split_once(':')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

pub(super) fn mask_name(name: &str) -> String {
    format!("{}-erase-mask.png", stem(name))
}

/// Longest edge of an animated frame; the atlas takes no larger image.
const FRAME_EDGE: u32 = 1024;

/// Every frame of an animated GIF, `None` for a still one.
pub(super) fn animation(bytes: &[u8]) -> Option<gpui::RenderImage> {
    let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
    let frames = decoder.into_frames().collect_frames().ok()?;
    (frames.len() > 1).then(|| {
        let frames = frames.into_iter().map(|frame| {
            let delay = frame.delay();
            let mut picture = frame.into_buffer();
            let long = picture.width().max(picture.height());
            if long > FRAME_EDGE {
                let fit = |edge: u32| (edge * FRAME_EDGE / long).max(1);
                let (width, height) = (fit(picture.width()), fit(picture.height()));
                picture = image::imageops::thumbnail(&picture, width, height);
            }
            // Render images hold BGRA.
            for pixel in picture.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            image::Frame::from_parts(picture, 0, 0, delay)
        });
        gpui::RenderImage::new(frames.collect::<Vec<_>>())
    })
}

/// The picture in `bytes`, turned the way its camera noted.
pub(crate) fn upright(bytes: &[u8]) -> Option<RgbaImage> {
    decoded(bytes).or_else(|| crate::platform::system_picture(bytes, super::picture_kinds::EDGE))
}

fn decoded(bytes: &[u8]) -> Option<RgbaImage> {
    let mut decoder = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let turn = decoder.orientation().ok();
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turn) = turn {
        picture.apply_orientation(turn);
    }
    Some(picture.into_rgba8())
}

pub(super) fn png(image: RgbaImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// `image` as a JPEG, without its transparency.
pub(super) fn jpeg(image: &RgbaImage) -> Option<Vec<u8>> {
    let opaque = image::DynamicImage::ImageRgba8(image.clone()).into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode_image(&opaque).ok()?;
    Some(out)
}

/// Codex's erase mask: the marked area white on black.
pub(super) fn erase_mask((width, height): (u32, u32), strokes: &[Stroke]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 255]));
    let (w, h) = (f64::from(width), f64::from(height));
    for stroke in strokes {
        let radius = f64::from(stroke.size) * w.min(h) / 2.0;
        let points: Vec<_> = stroke
            .points
            .iter()
            .map(|(x, y)| (f64::from(*x) * w, f64::from(*y) * h))
            .collect();
        if let [only] = points.as_slice() {
            capsule(&mut canvas, *only, *only, radius, WHITE);
        }
        for pair in points.windows(2) {
            capsule(&mut canvas, pair[0], pair[1], radius, WHITE);
        }
    }
    png(canvas)
}

const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

/// Fill everything within `radius` of the line from `a` to `b`, with soft edges.
fn capsule(canvas: &mut RgbaImage, a: (f64, f64), b: (f64, f64), radius: f64, color: [u8; 4]) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let reach = radius + 1.0;
    let span = |low: f64, high: f64, limit: u32| {
        let start = (low - reach).floor().max(0.0) as u32;
        let end = (high + reach).ceil().clamp(0.0, f64::from(limit)) as u32;
        start..end
    };
    for y in span(a.1.min(b.1), a.1.max(b.1), canvas.height()) {
        for x in span(a.0.min(b.0), a.0.max(b.0), canvas.width()) {
            let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let along = if length > 0.0 {
                (((px - a.0) * dx + (py - a.1) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let distance = (px - a.0 - along * dx).hypot(py - a.1 - along * dy);
            let cover = (radius + 0.5 - distance).clamp(0.0, 1.0);
            if cover > 0.0 {
                let pixel = canvas.get_pixel_mut(x, y);
                for (channel, value) in pixel.0.iter_mut().zip(color) {
                    let mixed = f64::from(*channel) * (1.0 - cover) + f64::from(value) * cover;
                    *channel = mixed.round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_a_file_system() {
        assert_eq!(mask_name("whale.png"), "whale-erase-mask.png");
        assert_eq!(file_name("a/b:c. "), "a-b-c");
    }

    // tests/image-official-tools.test.mjs.
    #[test]
    fn the_erase_mask_is_white_strokes_on_black() {
        let dot = Stroke {
            size: 0.1,
            points: vec![(0.5, 0.5)],
        };
        let line = Stroke {
            size: 0.05,
            points: vec![(0.0, 0.0), (1.0, 1.0)],
        };
        let mask = image::load_from_memory(&erase_mask((200, 100), &[dot, line]).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(mask.dimensions(), (200, 100));
        assert_eq!(mask.get_pixel(103, 47).0, WHITE);
        assert_eq!(mask.get_pixel(50, 25).0, WHITE);
        assert_eq!(mask.get_pixel(150, 20).0, [0, 0, 0, 255]);
    }
}
