//! PDF pages as images for the client's file preview.

use std::path::Path;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

/// CSS pixels per PDF point.
const POINT: f32 = 96.0 / 72.0;
/// Pixels of the largest page image.
const MAX_PIXELS: f32 = 16_777_216.0;
/// Largest side of a page image; the rasterizer counts pixels in 16 bits.
const MAX_SIDE: f32 = 16_384.0;

/// Why a document or page cannot be shown.
#[derive(Debug, PartialEq)]
pub enum PdfFailure {
    /// The document opens only with a password.
    Password,
    /// The reason, for the reader of the preview.
    Invalid(String),
}

fn open(path: &Path) -> Result<Pdf, PdfFailure> {
    let data = std::fs::read(path).map_err(|error| PdfFailure::Invalid(error.to_string()))?;
    Pdf::new(data).map_err(|error| match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfFailure::Password,
        LoadPdfError::Decryption(_) => PdfFailure::Invalid("Unsupported encryption.".into()),
        LoadPdfError::Invalid => PdfFailure::Invalid("Invalid PDF structure.".into()),
    })
}

/// Width and height in CSS pixels of every page.
pub fn page_sizes(path: &Path) -> Result<Vec<(f32, f32)>, PdfFailure> {
    let pdf = open(path)?;
    let pages = pdf.pages();
    Ok(pages
        .iter()
        .map(|page| {
            let (width, height) = page.render_dimensions();
            (width * POINT, height * POINT)
        })
        .collect())
}

/// Page `index`, from zero, as a PNG of `scale` device pixels per CSS pixel.
/// A page too large for that is drawn smaller.
pub fn page_image(path: &Path, index: usize, scale: f32) -> Result<Vec<u8>, PdfFailure> {
    let pdf = open(path)?;
    let pages = pdf.pages();
    let page = pages
        .get(index)
        .ok_or_else(|| PdfFailure::Invalid("Invalid page request.".into()))?;
    let (width, height) = page.render_dimensions();
    let scale = (scale * POINT)
        .min((MAX_PIXELS / (width * height)).sqrt())
        .min(MAX_SIDE / width.max(height))
        .max(1.0 / width.min(height));
    let pixmap = hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings {
            hinting: false,
            ..RenderSettings::default()
        },
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    pixmap
        .into_png()
        .map_err(|error| PdfFailure::Invalid(error.to_string()))
}

/// The part `[x, y, width, height]`, in pixels, of page `index` drawn `scale`
/// device pixels per CSS pixel, as a PNG. Only that part is rasterized.
pub fn page_region(path: &Path, index: usize, scale: f32, part: [u32; 4]) -> Result<Vec<u8>, PdfFailure> {
    use hayro::hayro_interpret::TransformExt;
    use hayro::kurbo::Affine;
    use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
    let invalid = || PdfFailure::Invalid("Invalid page request.".into());
    let [x, y, width, height] = part;
    let side = 1..=MAX_SIDE as u32;
    if !side.contains(&width) || !side.contains(&height) || width as f32 * height as f32 > MAX_PIXELS {
        return Err(invalid());
    }
    let pdf = open(path)?;
    let page = pdf.pages().get(index).ok_or_else(invalid)?;
    let scale = f64::from(scale * POINT);
    let transform = Affine::translate((-f64::from(x), -f64::from(y)))
        * Affine::scale(scale)
        * page.initial_transform(true).to_kurbo();
    let mut context = RenderContext::new(width as u16, height as u16);
    hayro::render_into(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings {
            hinting: false,
            ..RenderSettings::default()
        },
        &mut context,
        transform,
    );
    context.flush();
    let mut pixmap = Pixmap::new(width as u16, height as u16);
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        },
    );
    pixmap
        .into_png()
        .map_err(|error| PdfFailure::Invalid(error.to_string()))
}

/// One line of a page's text, placed in CSS pixels of the page at 100%.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TextLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Collects each glyph's text and box in page pixels.
#[derive(Default)]
struct TextDevice {
    glyphs: Vec<(String, hayro::kurbo::Point, f64, f64)>,
}

impl<'a> hayro::hayro_interpret::Device<'a> for TextDevice {
    fn draw_path(
        &mut self,
        _: &hayro::kurbo::BezPath,
        _: hayro::hayro_interpret::DrawProps<'a>,
        _: &hayro::hayro_interpret::DrawMode,
    ) {
    }
    fn push_clip_path(&mut self, _: &hayro::hayro_interpret::ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<hayro::hayro_interpret::SoftMask<'a>>,
        _: hayro::hayro_interpret::BlendMode,
    ) {
    }
    fn draw_glyph_run(
        &mut self,
        run: &hayro::hayro_interpret::font::GlyphRun<'_, 'a>,
        props: hayro::hayro_interpret::DrawProps<'a>,
        _: &hayro::hayro_interpret::DrawMode,
    ) {
        use hayro::hayro_interpret::hayro_cmap::BfString;
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let place = props.transform * glyph.transform();
            let origin = place * hayro::kurbo::Point::ZERO;
            // Glyph space is a thousandth of an em; the advance is the width.
            let em = (place * hayro::kurbo::Point::new(0.0, 1000.0) - origin).length();
            let advance = match &**glyph {
                hayro::hayro_interpret::font::Glyph::Outline(outline) => outline.advance_width(),
                hayro::hayro_interpret::font::Glyph::Type3(_) => None,
            }
            .map_or(500.0, f64::from);
            let across = (place * hayro::kurbo::Point::new(advance, 0.0) - origin).length();
            self.glyphs.push((text, origin, em, across));
        }
    }
    fn draw_image(
        &mut self,
        _: hayro::hayro_interpret::Image<'a, '_>,
        _: hayro::hayro_interpret::ImageDrawProps<'a>,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The text of page `index` as lines: glyphs that share a baseline and
/// follow each other, for the preview's text selection.
pub fn page_text(path: &Path, index: usize) -> Result<Vec<TextLine>, PdfFailure> {
    use hayro::hayro_interpret::{Context, TransformExt, interpret_page};
    let pdf = open(path)?;
    let pages = pdf.pages();
    let page = pages
        .get(index)
        .ok_or_else(|| PdfFailure::Invalid("Invalid page request.".into()))?;
    let (width, height) = page.render_dimensions();
    let scale = f64::from(POINT);
    let transform = hayro::kurbo::Affine::scale(scale) * page.initial_transform(true).to_kurbo();
    let cache = hayro::hayro_interpret::InterpreterCache::new();
    let mut context = Context::new(
        transform,
        hayro::kurbo::Rect::new(0.0, 0.0, f64::from(width) * scale, f64::from(height) * scale),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut device = TextDevice::default();
    interpret_page(page, &mut context, &mut device);
    let mut lines: Vec<TextLine> = Vec::new();
    let mut end = 0.0f64;
    for (text, origin, em, across) in device.glyphs {
        let top = (origin.y - em * 0.8) as f32;
        let joins = lines.last().is_some_and(|line| {
            (line.y - top).abs() < (em as f32) * 0.3 && (origin.x - end).abs() < em * 1.5
        });
        if joins {
            let line = lines.last_mut().expect("joined line");
            if origin.x - end > em * 0.15 && !line.text.ends_with(' ') && text != " " {
                line.text.push(' ');
            }
            line.text.push_str(&text);
            line.width = (origin.x + across) as f32 - line.x;
        } else {
            lines.push(TextLine {
                text,
                x: origin.x as f32,
                y: top,
                width: across as f32,
                height: em as f32,
            });
        }
        end = origin.x + across;
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One 72 by 144 point page with a black square in its lower left corner.
    const PAGE: &str = "%PDF-1.4\n\
        1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
        2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
        3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 72 144]/Contents 4 0 R>>endobj\n\
        4 0 obj<</Length 14>>stream\n0 0 36 36 re f\nendstream endobj\n\
        trailer<</Root 1 0 R>>\n%%EOF";

    fn file(content: &str) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().expect("temporary file");
        std::fs::write(file.path(), content).expect("write the document");
        file
    }

    #[test]
    fn a_page_is_drawn_at_the_requested_scale() {
        let file = file(PAGE);
        assert_eq!(page_sizes(file.path()), Ok(vec![(96.0, 192.0)]));
        let png = page_image(file.path(), 0, 2.0).expect("page image");
        let image = image::load_from_memory(&png).expect("PNG").to_rgb8();
        assert_eq!(image.dimensions(), (192, 384));
        assert_eq!(image.get_pixel(10, 374).0, [0, 0, 0]);
        assert_eq!(image.get_pixel(10, 10).0, [255, 255, 255]);
    }

    #[test]
    fn a_part_of_a_page_is_drawn_in_full_density() {
        let file = file(PAGE);
        // At four device pixels per CSS pixel the page is 384 by 768 and the square 192 wide.
        let png = page_region(file.path(), 0, 4.0, [100, 500, 200, 268]).expect("page part");
        let image = image::load_from_memory(&png).expect("PNG").to_rgb8();
        assert_eq!(image.dimensions(), (200, 268));
        assert_eq!(image.get_pixel(10, 100).0, [0, 0, 0]);
        assert_eq!(image.get_pixel(0, 267).0, [0, 0, 0]);
        assert_eq!(image.get_pixel(199, 0).0, [255, 255, 255]);
        assert!(page_region(file.path(), 0, 4.0, [0, 0, 0, 10]).is_err());
        assert!(page_region(file.path(), 0, 4.0, [0, 0, 16_000, 16_000]).is_err());
    }

    #[test]
    fn a_missing_page_and_other_content_are_refused() {
        let page = file(PAGE);
        assert!(page_image(page.path(), 1, 1.0).is_err());
        assert!(page_sizes(file("plain text").path()).is_err());
    }

    #[test]
    fn page_text_reads_lines_in_page_pixels() {
        let path = std::env::temp_dir().join("dsh-pdf-text-test.pdf");
        std::fs::write(&path, include_bytes!("../tests/fixtures/two-lines.pdf")).unwrap();
        let lines = super::page_text(&path, 0).unwrap();
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Hello from a PDF page", "Second line of selectable text"]);
        assert!((lines[0].x - 96.0).abs() < 1.0, "{lines:?}");
        assert!(lines[1].y > lines[0].y);
    }
}
