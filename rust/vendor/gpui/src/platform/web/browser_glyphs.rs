//! Glyphs drawn by the browser for text no registered face covers.
//!
//! A page cannot read system font files, so CJK, emoji, and other scripts
//! outside the bundled faces are measured and filled through an offscreen 2D
//! canvas, which applies the browser's own font fallback. Each grapheme cluster
//! is one glyph; scripts that join across clusters are not shaped.

use anyhow::{Context as _, Result};
use collections::HashMap;
use std::cell::RefCell;
use wasm_bindgen::{JsCast, JsValue};

/// Families tried before the browser's own fallback.
const FAMILIES: &str = "system-ui, -apple-system, 'Segoe UI', 'PingFang SC', sans-serif";
/// Size clusters are measured at; metrics scale linearly from it.
const MEASURE_SIZE: f32 = 100.0;

thread_local! {
    static CONTEXT: RefCell<Option<web_sys::CanvasRenderingContext2d>> = const { RefCell::new(None) };
}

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
    left: f32,
    right: f32,
    ascent: f32,
    descent: f32,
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

    /// Glyph id of `cluster`, measured on first use. `None` without a canvas.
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
        let metrics = with_context(|context| {
            context.set_font(&key.css_font(MEASURE_SIZE));
            context.measure_text(cluster).ok()
        })
        .flatten()?;
        let em = |value: f64| value as f32 / MEASURE_SIZE * size_ratio;
        let glyph = self.glyphs.len() as u32;
        self.glyphs.push(BrowserGlyph {
            is_emoji: is_emoji(cluster),
            advance: em(metrics.width()),
            left: -em(metrics.actual_bounding_box_left()),
            right: em(metrics.actual_bounding_box_right()),
            ascent: em(metrics.actual_bounding_box_ascent()),
            descent: em(metrics.actual_bounding_box_descent()),
            key: key.clone(),
        });
        self.by_key.insert(key, glyph);
        Some(glyph)
    }
}

impl Key {
    fn css_font(&self, size: f32) -> String {
        let style = if self.slanted { "italic " } else { "" };
        format!("{style}{} {size}px {FAMILIES}", self.weight)
    }
}

impl BrowserGlyph {
    pub(super) fn raster_box(&self, device_font_size: f32, shift: (f32, f32)) -> RasterBox {
        let edge = |em: f32| em * device_font_size;
        if self.right <= self.left || self.ascent <= -self.descent {
            return RasterBox {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
            };
        }
        // One spare pixel per side holds antialiasing the metrics leave out.
        let left = (edge(self.left) + shift.0).floor() as i32 - 1;
        let right = (edge(self.right) + shift.0).ceil() as i32 + 1;
        let top = (-edge(self.ascent) + shift.1).floor() as i32 - 1;
        let bottom = (edge(self.descent) + shift.1).ceil() as i32 + 1;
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
        let pixels = with_context(|context| {
            let canvas = context.canvas()?;
            // Setting the size also clears the canvas and its state.
            canvas.set_width(bounds.width as u32);
            canvas.set_height(bounds.height as u32);
            context.set_font(&self.key.css_font(size));
            // Antialiasing thickens light text; coverage follows dark text.
            context.set_fill_style_str("#000");
            context
                .fill_text(
                    &self.key.cluster,
                    f64::from(shift.0 - bounds.left as f32),
                    f64::from(shift.1 - bounds.top as f32),
                )
                .ok()?;
            context
                .get_image_data(0.0, 0.0, f64::from(bounds.width), f64::from(bounds.height))
                .ok()
        })
        .flatten()
        .context("browser could not draw a glyph")?
        .data()
        .0;
        Ok(if self.is_emoji {
            pixels
                .chunks_exact(4)
                .flat_map(|rgba| [rgba[2], rgba[1], rgba[0], rgba[3]])
                .collect()
        } else {
            pixels.chunks_exact(4).map(|rgba| rgba[3]).collect()
        })
    }
}

/// Whether the browser draws a cluster in color.
fn is_emoji(cluster: &str) -> bool {
    thread_local! {
        static EMOJI: js_sys::RegExp =
            js_sys::RegExp::new(r"\p{Emoji_Presentation}|\p{Emoji}️", "u");
    }
    EMOJI.with(|emoji| emoji.test(cluster))
}

fn with_context<T>(draw: impl FnOnce(&web_sys::CanvasRenderingContext2d) -> T) -> Option<T> {
    CONTEXT.with_borrow_mut(|context| {
        if context.is_none() {
            let canvas = web_sys::window()?
                .document()?
                .create_element("canvas")
                .ok()?
                .dyn_into::<web_sys::HtmlCanvasElement>()
                .ok()?;
            // Every draw is read back, so keep the canvas out of the GPU.
            let options = js_sys::Object::new();
            js_sys::Reflect::set(&options, &"willReadFrequently".into(), &JsValue::TRUE).ok()?;
            *context = canvas
                .get_context_with_context_options("2d", &options)
                .ok()??
                .dyn_into()
                .ok();
        }
        context.as_ref().map(draw)
    })
}
