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
    fn a_missing_page_and_other_content_are_refused() {
        let page = file(PAGE);
        assert!(page_image(page.path(), 1, 1.0).is_err());
        assert!(page_sizes(file("plain text").path()).is_err());
    }
}
