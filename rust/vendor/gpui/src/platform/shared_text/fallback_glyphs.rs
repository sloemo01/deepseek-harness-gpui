//! Glyphs for text no bundled face covers, drawn by CoreText.
//!
//! Same interface and metric conventions as the web backend's
//! `browser_glyphs`: each grapheme cluster is one glyph, laid out as a CoreText
//! line in the system UI font, whose own font cascade picks a face for CJK,
//! emoji and other scripts. Scripts that join across clusters are not shaped.

use crate::swap_rgba_pa_to_bgra;
use anyhow::{Context as _, Result};
use collections::HashMap;
use core_foundation::{
    attributed_string::CFMutableAttributedString,
    base::{CFRange, TCFType},
    string::CFString,
};
use core_graphics::{
    base::kCGImageAlphaPremultipliedLast,
    color_space::CGColorSpace,
    context::{CGContext, CGTextDrawingMode},
};
use core_text::{
    font::{CTFont, kCTFontSystemFontType, new_ui_font_for_language},
    font_descriptor::{kCTFontBoldTrait, kCTFontColorGlyphsTrait, kCTFontItalicTrait},
    line::CTLine,
    string_attributes::kCTFontAttributeName,
};

/// Size clusters are measured at; metrics scale linearly from it.
const MEASURE_SIZE: f32 = 100.0;
#[allow(non_upper_case_globals)]
const kCGImageAlphaOnly: u32 = 7;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    cluster: Box<str>,
    weight: u16,
    slanted: bool,
    size_thousandths: u32,
}

/// One interned cluster, with metrics as fractions of the line's font size.
pub(super) struct BrowserGlyph {
    key: Key,
    pub(super) is_emoji: bool,
    pub(super) advance: f32,
}

#[derive(Default)]
pub(super) struct BrowserGlyphs {
    glyphs: Vec<BrowserGlyph>,
    by_key: HashMap<Key, u32>,
}

/// Device-pixel box of a glyph relative to its baseline origin.
pub(super) struct RasterBox {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl BrowserGlyphs {
    pub(super) fn get(&self, glyph: u32) -> Option<&BrowserGlyph> {
        self.glyphs.get(glyph as usize)
    }

    /// Glyph id of `cluster`, measured on first use.
    pub(super) fn intern(
        &mut self,
        cluster: &str,
        weight: u16,
        slanted: bool,
        size_ratio: f32,
    ) -> Option<u32> {
        let key = Key {
            cluster: cluster.into(),
            weight,
            slanted,
            size_thousandths: (size_ratio * 1000.0).round() as u32,
        };
        if let Some(glyph) = self.by_key.get(&key) {
            return Some(*glyph);
        }
        let line = key.line(MEASURE_SIZE);
        let typographic = line.get_typographic_bounds();
        let em = |value: f64| value as f32 / MEASURE_SIZE * size_ratio;
        let glyph = self.glyphs.len() as u32;
        self.glyphs.push(BrowserGlyph {
            is_emoji: is_color(&line),
            advance: em(typographic.width),
            key: key.clone(),
        });
        self.by_key.insert(key, glyph);
        Some(glyph)
    }
}

impl Key {
    /// The cluster as a CoreText line in the system UI font at `size`.
    fn line(&self, size: f32) -> CTLine {
        let base = new_ui_font_for_language(kCTFontSystemFontType, f64::from(size), None);
        let mut traits = 0;
        if self.weight >= 600 {
            traits |= kCTFontBoldTrait;
        }
        if self.slanted {
            traits |= kCTFontItalicTrait;
        }
        let font = if traits == 0 {
            base
        } else {
            base.clone_with_symbolic_traits(traits, traits)
                .unwrap_or(base)
        };
        let mut string = CFMutableAttributedString::new();
        string.replace_str(&CFString::new(&self.cluster), CFRange::init(0, 0));
        let range = CFRange::init(0, string.char_len());
        unsafe {
            string.set_attribute(range, kCTFontAttributeName, &font);
        }
        CTLine::new_with_attributed_string(string.as_concrete_TypeRef())
    }
}

/// Whether CoreText drew any of the line with a color font.
fn is_color(line: &CTLine) -> bool {
    line.glyph_runs().into_iter().any(|run| {
        run.attributes().is_some_and(|attributes| unsafe {
            attributes
                .find(kCTFontAttributeName)
                .and_then(|font| font.downcast::<CTFont>())
                .is_some_and(|font| font.symbolic_traits() & kCTFontColorGlyphsTrait != 0)
        })
    })
}

impl BrowserGlyph {
    pub(super) fn raster_box(&self, device_font_size: f32, shift: (f32, f32)) -> RasterBox {
        // Color emoji are bitmap strikes whose side bearings do not scale
        // linearly from the measurement size, so measure at the raster size.
        let line = self
            .key
            .line(device_font_size * self.key.size_thousandths as f32 / 1000.0);
        let mut probe = [0u8; 1];
        let context = CGContext::create_bitmap_context(
            Some(probe.as_mut_ptr() as *mut _),
            1,
            1,
            8,
            1,
            &CGColorSpace::create_device_gray(),
            kCGImageAlphaOnly,
        );
        let image = line.get_image_bounds(&context);
        if image.size.width <= 0.0 || image.size.height <= 0.0 {
            return RasterBox {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
            };
        }
        // One spare pixel per side holds antialiasing the metrics leave out.
        let left = (image.origin.x as f32 + shift.0).floor() as i32 - 1;
        let right = ((image.origin.x + image.size.width) as f32 + shift.0).ceil() as i32 + 1;
        let top = (-(image.origin.y + image.size.height) as f32 + shift.1).floor() as i32 - 1;
        let bottom = (-image.origin.y as f32 + shift.1).ceil() as i32 + 1;
        RasterBox {
            left,
            top,
            width: right - left,
            height: bottom - top,
        }
    }

    /// Coverage bytes, or BGRA for emoji.
    pub(super) fn rasterize(
        &self,
        device_font_size: f32,
        shift: (f32, f32),
        bounds: &RasterBox,
    ) -> Result<Vec<u8>> {
        let size = device_font_size * self.key.size_thousandths as f32 / 1000.0;
        let width = usize::try_from(bounds.width).context("negative glyph width")?;
        let height = usize::try_from(bounds.height).context("negative glyph height")?;
        let channels = if self.is_emoji { 4 } else { 1 };
        let mut pixels = vec![0u8; width * height * channels];
        let context = if self.is_emoji {
            CGContext::create_bitmap_context(
                Some(pixels.as_mut_ptr() as *mut _),
                width,
                height,
                8,
                width * 4,
                &CGColorSpace::create_device_rgb(),
                kCGImageAlphaPremultipliedLast,
            )
        } else {
            CGContext::create_bitmap_context(
                Some(pixels.as_mut_ptr() as *mut _),
                width,
                height,
                8,
                width,
                &CGColorSpace::create_device_gray(),
                kCGImageAlphaOnly,
            )
        };
        context.set_text_drawing_mode(CGTextDrawingMode::CGTextFill);
        context.set_gray_fill_color(0.0, 1.0);
        context.set_allows_antialiasing(true);
        context.set_should_antialias(true);
        // The bitmap's origin is its bottom-left corner; the box is y-down
        // from the baseline origin.
        context.set_text_position(
            f64::from(shift.0 - bounds.left as f32),
            f64::from(bounds.height as f32 - (shift.1 - bounds.top as f32)),
        );
        self.key.line(size).draw(&context);
        drop(context);
        if self.is_emoji {
            for pixel in pixels.chunks_exact_mut(4) {
                swap_rgba_pa_to_bgra(pixel);
            }
        }
        Ok(pixels)
    }
}
