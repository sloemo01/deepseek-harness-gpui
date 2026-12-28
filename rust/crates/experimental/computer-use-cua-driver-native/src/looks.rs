//! Picture checks for one step of a batch (`look`): whether the window's
//! picture changed, and which text it shows. Applications that draw their own
//! interface, such as Blender, expose no controls to check, so a batch there
//! checks what is drawn.

use std::io::Cursor;
use std::time::Duration;

use dsh_prelude::serde_json::{Map, Value};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{GrayImage, ImageReader, RgbImage};

/// Default and longest wait for a look to hold after its action.
const DEFAULT_WAIT: Duration = Duration::from_millis(1500);
const LONGEST_WAIT: Duration = Duration::from_millis(5000);
/// Width the pictures are compared at.
const COMPARE_WIDTH: u32 = 160;
/// A compared pixel counts as changed past this difference of 0..255.
const PIXEL_STEP: i16 = 16;
/// Height of one picture in the strip of a batch.
const STRIP_HEIGHT: u32 = 180;
/// Pictures a strip shows at most: the last ones.
const STRIP_MOST: usize = 8;

/// What must hold in the window's picture after one step.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// The picture, or its region, differs from the one before the action.
    pub changed: bool,
    /// Text that must be on the picture, or in its region.
    pub text: Option<String>,
    /// Text that must not be on it.
    pub no_text: Option<String>,
    /// `[x, y, w, h]` in pixels of the window's picture.
    pub region: Option<[u32; 4]>,
    pub wait: Duration,
}

pub const KEYS: &[&str] = &["changed", "text", "no_text", "region", "timeout_ms"];

/// Read a step's `look`.
///
/// # Errors
/// An unknown field, a field of the wrong type, or a look that checks nothing.
pub fn parse(value: &Value) -> Result<Look, String> {
    let fields = value.as_object().ok_or("look must be an object")?;
    if let Some(key) = fields.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(format!(
            "look: unknown field {key}; use {}",
            KEYS.join(", ")
        ));
    }
    let words = |key: &str| -> Result<Option<String>, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) if !text.trim().is_empty() => {
                Ok(Some(text.trim().to_owned()))
            }
            Some(_) => Err(format!("look: {key} must be non-empty text")),
        }
    };
    let changed = match fields.get("changed") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(changed)) => *changed,
        Some(_) => return Err("look: changed must be true or false".into()),
    };
    let region = fields
        .get("region")
        .filter(|region| !region.is_null())
        .map(region_of)
        .transpose()?;
    let wait = fields
        .get("timeout_ms")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_WAIT, |ms| {
            Duration::from_millis(ms).min(LONGEST_WAIT)
        });
    let look = Look {
        changed,
        text: words("text")?,
        no_text: words("no_text")?,
        region,
        wait,
    };
    if !look.changed && look.text.is_none() && look.no_text.is_none() {
        return Err("look checks nothing: give changed: true, text or no_text".into());
    }
    Ok(look)
}

fn region_of(value: &Value) -> Result<[u32; 4], String> {
    let fields: &Map<String, Value> = value
        .as_object()
        .ok_or("look: region must be {x, y, w, h}")?;
    let mut out = [0u32; 4];
    for (slot, key) in out.iter_mut().zip(["x", "y", "w", "h"]) {
        *slot = fields
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| *n >= 0.0)
            .ok_or("look: region needs x, y, w and h in picture pixels")?
            .round() as u32;
    }
    if out[2] == 0 || out[3] == 0 {
        return Err("look: region needs a width and a height".into());
    }
    Ok(out)
}

/// Check `look` against the picture after the action, and the one before it
/// when the look asks for a change. `Ok` says what held; `Err` what did not.
pub fn judge(look: &Look, before: Option<&[u8]>, after: &[u8]) -> Result<String, String> {
    let mut held = Vec::new();
    if look.changed {
        let before = before.ok_or("no picture from before the action to compare")?;
        match changed(before, after, look.region) {
            Some(true) => held.push("the picture changed".to_owned()),
            Some(false) => return Err("the picture did not change".into()),
            None => return Err("the pictures could not be compared".into()),
        }
    }
    if look.text.is_some() || look.no_text.is_some() {
        let shown = text_on(after, look.region).ok_or("the picture could not be read")?;
        if let Some(text) = &look.text {
            if !shown.contains(&text.to_lowercase()) {
                return Err(format!("{text:?} is not on the picture"));
            }
            held.push(format!("{text:?} is on the picture"));
        }
        if let Some(text) = &look.no_text {
            if shown.contains(&text.to_lowercase()) {
                return Err(format!("{text:?} is on the picture"));
            }
            held.push(format!("{text:?} is not on the picture"));
        }
    }
    Ok(held.join(", "))
}

fn decode(picture: &[u8]) -> Option<RgbImage> {
    Some(
        ImageReader::new(Cursor::new(picture))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?
            .to_rgb8(),
    )
}

/// The region of a picture, clipped to it.
fn crop(picture: &RgbImage, region: Option<[u32; 4]>) -> Option<RgbImage> {
    let [x, y, w, h] = region.unwrap_or([0, 0, picture.width(), picture.height()]);
    let (x, y) = (x.min(picture.width()), y.min(picture.height()));
    let (w, h) = (w.min(picture.width() - x), h.min(picture.height() - y));
    (w > 0 && h > 0).then(|| imageops::crop_imm(picture, x, y, w, h).to_image())
}

fn small_gray(picture: &RgbImage) -> GrayImage {
    let height = (picture.height() * COMPARE_WIDTH / picture.width().max(1)).max(1);
    imageops::grayscale(&imageops::resize(
        picture,
        COMPARE_WIDTH,
        height,
        FilterType::Triangle,
    ))
}

/// Whether two pictures of the same window differ in `region`: more than
/// 0.2% of the compared pixels, and at least 3, changed visibly. `None` when a
/// picture cannot be read or their sizes differ.
fn changed(before: &[u8], after: &[u8], region: Option<[u32; 4]>) -> Option<bool> {
    let (before, after) = (decode(before)?, decode(after)?);
    if before.dimensions() != after.dimensions() {
        return None;
    }
    let (before, after) = (
        small_gray(&crop(&before, region)?),
        small_gray(&crop(&after, region)?),
    );
    let moved = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| (i16::from(a[0]) - i16::from(b[0])).abs() > PIXEL_STEP)
        .count();
    let enough = (before.len() / 500).max(3);
    Some(moved >= enough)
}

/// How two pictures of one window differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    None,
    /// The box around every changed pixel: x, y, width and height.
    At([u32; 4]),
}

/// Compare two whole pictures at full size, so that one typed letter or a
/// ticked box counts. `None` when a picture cannot be read or their sizes
/// differ.
pub fn difference(before: &[u8], after: &[u8]) -> Option<Difference> {
    if before == after {
        return Some(Difference::None);
    }
    let (before, after) = (decode(before)?, decode(after)?);
    if before.dimensions() != after.dimensions() {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    let pixels = before.pixels().zip(after.pixels()).enumerate();
    for (index, (a, b)) in pixels {
        let far = a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) as i16 > PIXEL_STEP);
        if far {
            let index = index as u32;
            let (x, y) = (index % before.width(), index / before.width());
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
        }
    }
    Some(if left > right {
        Difference::None
    } else {
        Difference::At([left, top, right - left + 1, bottom - top + 1])
    })
}

/// The text on a picture, or in its region, lower case.
fn text_on(picture: &[u8], region: Option<[u32; 4]>) -> Option<String> {
    let size = ImageReader::new(Cursor::new(picture))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    let inside = |x: i64, y: i64| {
        region.is_none_or(|[rx, ry, rw, rh]| {
            let (rx, ry) = (i64::from(rx), i64::from(ry));
            x >= rx && y >= ry && x < rx + i64::from(rw) && y < ry + i64::from(rh)
        })
    };
    let pieces: Vec<String> = crate::text_marks::find(picture, size.0, size.1)
        .into_iter()
        .filter(|piece| inside(piece.x, piece.y))
        .map(|piece| piece.text)
        .collect();
    Some(pieces.join(" ").to_lowercase())
}

/// The pictures after each step side by side, the last [`STRIP_MOST`] of
/// them, as one JPEG.
pub fn strip(pictures: &[Vec<u8>]) -> Option<Vec<u8>> {
    let start = pictures.len().saturating_sub(STRIP_MOST);
    let small: Vec<RgbImage> = pictures[start..]
        .iter()
        .filter_map(|picture| decode(picture))
        .map(|picture| {
            let width = (picture.width() * STRIP_HEIGHT / picture.height().max(1)).max(1);
            imageops::resize(&picture, width, STRIP_HEIGHT, FilterType::Triangle)
        })
        .collect();
    if small.len() < 2 {
        return None;
    }
    let gap = 6;
    let width = small.iter().map(RgbImage::width).sum::<u32>() + gap * (small.len() as u32 - 1);
    let mut sheet = RgbImage::from_pixel(width, STRIP_HEIGHT, image::Rgb([255, 255, 255]));
    let mut left = 0;
    for picture in &small {
        imageops::replace(&mut sheet, picture, i64::from(left), 0);
        left += picture.width() + gap;
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&sheet)
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn png(draw: impl Fn(&mut RgbImage)) -> Vec<u8> {
        let mut picture = RgbImage::from_pixel(400, 200, image::Rgb([40, 40, 40]));
        draw(&mut picture);
        let mut out = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn square(picture: &mut RgbImage, x: u32, y: u32) {
        for py in y..y + 30 {
            for px in x..x + 30 {
                picture.put_pixel(px, py, image::Rgb([230, 120, 20]));
            }
        }
    }

    #[test]
    fn a_look_reads_its_fields_and_refuses_unknown_or_empty_ones() {
        let look = parse(&json!({ "changed": true, "text": " Scale ", "region": { "x": 0, "y": 0, "w": 50, "h": 20 } })).unwrap();
        assert_eq!(look.text.as_deref(), Some("Scale"));
        assert_eq!(look.region, Some([0, 0, 50, 20]));
        assert_eq!(look.wait, DEFAULT_WAIT);
        assert_eq!(
            parse(&json!({ "text": "a", "timeout_ms": 99999 }))
                .unwrap()
                .wait,
            LONGEST_WAIT
        );
        assert!(parse(&json!({})).unwrap_err().contains("checks nothing"));
        assert!(
            parse(&json!({ "seen": "a" }))
                .unwrap_err()
                .contains("unknown field")
        );
        assert!(parse(&json!({ "text": "" })).is_err());
        assert!(
            parse(&json!({ "changed": true, "region": { "x": 0, "y": 0, "w": 0, "h": 5 } }))
                .is_err()
        );
    }

    #[test]
    fn a_change_is_seen_in_the_picture_and_only_inside_its_region() {
        let before = png(|_| {});
        let after = png(|picture| square(picture, 300, 120));
        let changed_look = Look {
            changed: true,
            text: None,
            no_text: None,
            region: None,
            wait: DEFAULT_WAIT,
        };
        assert!(judge(&changed_look, Some(&before), &after).is_ok());
        assert_eq!(
            judge(&changed_look, Some(&before), &before),
            Err("the picture did not change".into())
        );
        let elsewhere = Look {
            region: Some([0, 0, 100, 100]),
            ..changed_look.clone()
        };
        assert!(judge(&elsewhere, Some(&before), &after).is_err());
        assert!(judge(&changed_look, None, &after).is_err());
    }

    #[test]
    fn the_strip_puts_the_pictures_side_by_side() {
        let pictures = vec![
            png(|_| {}),
            png(|picture| square(picture, 10, 10)),
            png(|_| {}),
        ];
        let sheet = image::load_from_memory(&strip(&pictures).unwrap()).unwrap();
        assert_eq!(sheet.height(), STRIP_HEIGHT);
        assert_eq!(sheet.width(), 3 * 360 + 2 * 6);
        assert!(strip(&pictures[..1]).is_none());
    }
}
