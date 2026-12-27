//! Formulas in Markdown, set by KaTeX. Each one is an image on the text's
//! baseline: a formula inside prose takes the room of a run of spaces, which
//! wraps as one box and names the formula, so copied text has its TeX.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use dsh_client_ui_primitives::units::u131c::{TexRender, katex_native, render_tex};
use gpui::{App, FontId, Hsla, Pixels, Point, RenderImage, Rgba, TextSystem, Window, px};
use katex_native::{Layout, raster};

/// KaTeX's `1.21em` against the text around it; Think bodies set `1em`.
pub(super) const SCALE: f32 = 1.21;
/// Formulas kept laid out.
const KEPT: usize = 1024;
/// Room for ink outside a formula's box, such as a slanted last letter.
const BLEED: f64 = 0.1;

const EDGE: char = '\u{2005}';
/// Spaces a slot is filled with, widest first.
const FILL: [char; 3] = ['\u{2003}', '\u{2006}', '\u{200A}'];
/// Zero-width digits of a formula's number.
const BITS: [char; 2] = ['\u{200C}', '\u{200D}'];
const NUMBER: usize = 16;

/// What a drawn image depends on: pixels per em and color.
type Look = (u32, u32);
type Drawn = (Look, Arc<RenderImage>);

#[derive(Clone)]
pub(super) struct Formula(Rc<Laid>);

struct Laid {
    /// Delimited source, as copied.
    source: String,
    /// `None` for TeX that KaTeX cannot read even in part.
    body: Option<Face>,
    tag: Option<Face>,
}

struct Face {
    layout: Layout,
    width: f32,
    height: f32,
    depth: f32,
    drawn: RefCell<Vec<Drawn>>,
}

#[derive(Default)]
struct Formulas {
    laid: HashMap<(bool, String), Formula>,
    /// Sources by slot number.
    numbered: Vec<String>,
    numbers: HashMap<String, usize>,
    /// Images to take out of the window's atlas.
    dropped: Vec<Arc<RenderImage>>,
}

thread_local! {
    static FORMULAS: RefCell<Formulas> = RefCell::default();
}

impl Face {
    fn new(mut layout: Layout) -> Self {
        layout.tag = None;
        let (width, height, depth) = (layout.width, layout.height, layout.depth);
        layout.width += BLEED;
        layout.height += BLEED;
        layout.depth += BLEED;
        Self {
            layout,
            width: width as f32,
            height: height as f32,
            depth: depth as f32,
            drawn: RefCell::default(),
        }
    }

    /// Draws the formula with its left end at `x` and its baseline at `y`.
    fn paint(&self, at: Point<Pixels>, em: f32, color: Hsla, window: &mut Window) {
        let scale = window.scale_factor();
        let ink = Rgba::from(color);
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let channels = [ink.r, ink.g, ink.b, ink.a].map(byte);
        let look = ((em * scale).to_bits(), u32::from_be_bytes(channels));
        let held = self.drawn.borrow().iter().find(|(held, _)| *held == look).map(|(_, image)| image.clone());
        let image = match held {
            Some(image) => image,
            None => {
                let Some(image) = self.draw(em * scale, channels) else {
                    return;
                };
                let mut drawn = self.drawn.borrow_mut();
                // The reply and a preview of it can show one formula at once.
                if drawn.len() > 2 {
                    let (_, old) = drawn.remove(0);
                    FORMULAS.with_borrow_mut(|formulas| formulas.dropped.push(old));
                }
                drawn.push((look, image.clone()));
                image
            }
        };
        let size = image.size(0);
        let snap = |value: Pixels| px((f32::from(value) * scale).round() / scale);
        let bounds = gpui::Bounds {
            origin: gpui::point(
                snap(at.x),
                snap(at.y - px(self.layout.height as f32 * em)),
            ),
            size: gpui::size(
                px(size.width.0 as f32 / scale),
                px(size.height.0 as f32 / scale),
            ),
        };
        let _ = window.paint_image(bounds, Default::default(), image, 0, false);
    }

    fn draw(&self, px_per_em: f32, [r, g, b, a]: [u8; 4]) -> Option<Arc<RenderImage>> {
        let color = katex_native::Color { r, g, b, a };
        let raster = raster::rasterize(&self.layout, f64::from(px_per_em), color)?;
        let mut pixels = image::RgbaImage::from_raw(raster.width, raster.height, raster.rgba)?;
        // gpui's RenderImage takes BGRA.
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
    }
}

impl Formula {
    /// `tex` laid out, from the cache when it was drawn before.
    pub(super) fn new(tex: &str, display: bool) -> Self {
        FORMULAS.with_borrow_mut(|formulas| {
            let key = (display, tex.to_owned());
            if let Some(formula) = formulas.laid.get(&key) {
                return formula.clone();
            }
            if formulas.laid.len() >= KEPT {
                for (_, formula) in formulas.laid.drain() {
                    let faces = [&formula.0.body, &formula.0.tag];
                    for face in faces.into_iter().flatten() {
                        let drawn = face.drawn.borrow_mut().drain(..).map(|(_, image)| image).collect::<Vec<_>>();
                        formulas.dropped.extend(drawn);
                    }
                }
            }
            let mark = if display { "$$" } else { "$" };
            let (body, tag) = match render_tex(tex, display) {
                TexRender::Layout(mut layout) => {
                    let tag = layout.tag.take().map(|tag| Face::new(*tag));
                    (Some(Face::new(*layout)), tag)
                }
                TexRender::Error { .. } => (None, None),
            };
            let formula = Self(Rc::new(Laid {
                source: format!("{mark}{}{mark}", tex.trim()),
                body,
                tag,
            }));
            formulas.laid.insert(key, formula.clone());
            formula
        })
    }

    pub(super) fn is_readable(&self) -> bool {
        self.0.body.is_some()
    }

    /// Width, and extents above and below the baseline, in formula ems.
    pub(super) fn extent(&self) -> (f32, f32, f32) {
        let body = self.0.body.as_ref().map_or((0.0, 0.0, 0.0), |face| (face.width, face.height, face.depth));
        let tag = self.0.tag.as_ref().map_or((0.0, 0.0), |face| (face.height, face.depth));
        (body.0, body.1.max(tag.0), body.2.max(tag.1))
    }

    pub(super) fn has_tag(&self) -> bool {
        self.0.tag.is_some()
    }

    pub(super) fn paint(&self, at: Point<Pixels>, em: f32, color: Hsla, window: &mut Window, cx: &mut App) {
        for image in FORMULAS.with_borrow_mut(|formulas| std::mem::take(&mut formulas.dropped)) {
            cx.drop_image(image, Some(window));
        }
        if let Some(face) = &self.0.body {
            face.paint(at, em, color, window);
        }
    }

    /// The equation tag, its right end at `at`.
    pub(super) fn paint_tag(&self, at: Point<Pixels>, em: f32, color: Hsla, window: &mut Window) {
        if let Some(face) = &self.0.tag {
            face.paint(gpui::point(at.x - px(face.width * em), at.y), em, color, window);
        }
    }

    /// Spaces about as wide as the formula, which is `scale` ems to the text's
    /// one. `advance` measures a space in text ems.
    pub(super) fn slot(&self, scale: f32, advance: impl Fn(char) -> f32) -> String {
        let mut left = self.extent().0 * scale - 2.0 * advance(EDGE);
        let mut slot = String::from(EDGE);
        for space in FILL {
            let wide = advance(space);
            if wide <= 0.0 || left <= 0.0 {
                continue;
            }
            let count = if space == FILL[2] { (left / wide).round() } else { (left / wide).floor() };
            slot.extend(std::iter::repeat_n(space, count as usize));
            left -= count * wide;
        }
        let number = FORMULAS.with_borrow_mut(|formulas| {
            let source = &self.0.source;
            if let Some(number) = formulas.numbers.get(source) {
                return Some(*number);
            }
            let number = formulas.numbered.len();
            (number < 1 << NUMBER).then(|| {
                formulas.numbered.push(source.clone());
                formulas.numbers.insert(source.clone(), number);
                number
            })
        });
        if let Some(number) = number {
            slot.extend((0..NUMBER).rev().map(|bit| BITS[number >> bit & 1]));
        }
        slot.push(EDGE);
        slot
    }
}

/// Widths of space characters beside `font`, in ems. The bundled interface
/// font has none of them, so only shaping tells how wide they are drawn.
pub(super) fn space_widths(system: &TextSystem, font: FontId) -> impl Fn(char) -> f32 + '_ {
    move |space| {
        let mut utf8 = [0; 4];
        let space = space.encode_utf8(&mut utf8);
        f32::from(system.shaped_width(font, px(100.0), space)) / 100.0
    }
}

/// `text` with the slot of each formula replaced by its TeX.
pub(super) fn with_sources(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(EDGE) {
        out.push_str(&rest[..at]);
        let after = &rest[at + EDGE.len_utf8()..];
        match slot_end(after) {
            Some((source, end)) => {
                out.push_str(&source);
                rest = &after[end..];
            }
            None => {
                out.push(EDGE);
                rest = after;
            }
        }
    }
    out + rest
}

/// The source of the slot whose opening edge precedes `text`, and its end.
fn slot_end(text: &str) -> Option<(String, usize)> {
    let digits = text.trim_start_matches(FILL);
    let mut number = 0;
    let mut chars = digits.chars();
    for _ in 0..NUMBER {
        let digit = chars.next()?;
        number = number << 1 | BITS.iter().position(|bit| *bit == digit)?;
    }
    let after = chars.as_str().strip_prefix(EDGE)?;
    let source = FORMULAS.with_borrow(|formulas| formulas.numbered.get(number).cloned())?;
    Some((source, text.len() - after.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inter's space widths, in ems.
    fn advance(space: char) -> f32 {
        match space {
            EDGE => 0.25,
            '\u{2003}' => 1.0,
            '\u{2006}' => 1.0 / 6.0,
            _ => 0.05,
        }
    }

    fn width(slot: &str) -> f32 {
        slot.chars().filter(|ch| !BITS.contains(ch)).map(advance).sum()
    }

    #[test]
    fn slots_are_as_wide_as_their_formula_and_copy_as_tex() {
        let wide = Formula::new(r"\int_0^1 x^2\,dx = \frac{1}{3}", false);
        let small = Formula::new("x", false);
        for formula in [&wide, &small] {
            let slot = formula.slot(SCALE, advance);
            let target = formula.extent().0 * SCALE;
            assert!((width(&slot) - target).abs() < 0.03, "{} {target}", width(&slot));
        }
        let text = format!("so {} and {}.", wide.slot(SCALE, advance), small.slot(SCALE, advance));
        assert_eq!(with_sources(&text), r"so $\int_0^1 x^2\,dx = \frac{1}{3}$ and $x$.");
        assert_eq!(with_sources("a\u{2005}b"), "a\u{2005}b");
    }

    /// The bundled font as macOS shapes it, not made-up widths.
    #[cfg(target_os = "macos")]
    #[test]
    fn drawn_slots_are_as_wide_as_their_formula() {
        let system = gpui_platform::native_text_system();
        system.add_fonts(crate::fonts::convert_faces()).unwrap();
        let font = system.resolve_font(&gpui::font(crate::fonts::TEXT_FAMILY));
        for tex in ["x", "30", "(14, 14, 2)", r"\binom{29}{2} = 406", r"p = 2, 3, 5"] {
            let formula = Formula::new(tex, false);
            let slot = formula.slot(SCALE, space_widths(&system, font));
            let drawn = f32::from(system.shaped_width(font, px(100.0), &slot)) / 100.0;
            // Two edges are the least a slot can take.
            let edges = 2.0 * space_widths(&system, font)(EDGE);
            let wanted = (formula.extent().0 * SCALE).max(edges);
            assert!((drawn - wanted).abs() < 0.06, "{tex}: drawn {drawn}, wanted {wanted}");
        }
    }

    #[test]
    fn formulas_draw_ink_and_keep_their_tag_apart() {
        let formula = Formula::new(r"\sum_{i=1}^n \sqrt{i} \tag{1}", true);
        assert!(formula.has_tag());
        let (width, height, depth) = formula.extent();
        assert!(width > 2.0 && height > 1.0 && depth > 1.0, "{width} {height} {depth}");
        let face = formula.0.body.as_ref().unwrap();
        let image = face.draw(32.0, [0, 0, 0, 255]).unwrap();
        let pixels = image.as_bytes(0).unwrap();
        assert!(pixels.chunks(4).filter(|pixel| pixel[3] > 200).count() > 100);
        assert!(Formula::new(r"\frac{1}{", false).is_readable());
    }
}
