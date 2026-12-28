//! Text on the board: outlines from the system's fonts, wrapped and fitted
//! into a box (sketch-text.js). A page has no such fonts and gets the outlines
//! from its Host, so both paint the same letters.
use super::document::Stroke;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{Path, PathBuilder, PathSegment, Transform};
#[cfg(not(target_arch = "wasm32"))]
use system::{ascent, glyph};
#[cfg(target_arch = "wasm32")]
pub use page::{learn, wanted};
#[cfg(target_arch = "wasm32")]
use page::{ascent, glyph};

/// A character at one pixel per em, on its baseline.
struct Glyph {
    advance: f32,
    path: Option<Path>,
}
#[cfg(not(target_arch = "wasm32"))]
mod system {
    use super::Glyph;
    use std::{collections::HashMap, sync::{Arc, Mutex, OnceLock}};
    use tiny_skia::{Path, PathBuilder, Transform};

    /// Faces to try first; a character none of them has is searched in all others.
    const FAMILIES: &[&str] = &[
        ".SF NS", "System Font", "Helvetica Neue", "Segoe UI", "Noto Sans", "DejaVu Sans", "Arial", "PingFang SC",
        "Hiragino Sans GB", "Hiragino Sans", "Apple SD Gothic Neo", "Microsoft YaHei", "Noto Sans CJK SC",
        "Arial Unicode MS", "Apple Symbols",
    ];

    struct Fonts {
        db: fontdb::Database,
        order: Vec<fontdb::ID>,
        /// Where the baseline is, below the top of the em box.
        ascent: f32,
        glyphs: Mutex<HashMap<char, Arc<Glyph>>>,
    }

    struct Outline(PathBuilder);
    impl ttf_parser::OutlineBuilder for Outline {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.move_to(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.line_to(x, y);
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            self.0.quad_to(x1, y1, x, y);
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            self.0.cubic_to(x1, y1, x2, y2, x, y);
        }
        fn close(&mut self) {
            self.0.close();
        }
    }

    fn outline(face: &ttf_parser::Face, id: ttf_parser::GlyphId) -> Option<Path> {
        let mut outline = Outline(PathBuilder::new());
        face.outline_glyph(id, &mut outline)?;
        outline.0.finish()
    }

    fn fonts() -> &'static Fonts {
        static FONTS: OnceLock<Fonts> = OnceLock::new();
        FONTS.get_or_init(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            let mut order: Vec<_> = FAMILIES
                .iter()
                .filter_map(|name| {
                    db.query(&fontdb::Query { families: &[fontdb::Family::Name(name)], ..fontdb::Query::default() })
                })
                .collect();
            let others: Vec<_> = db.faces().map(|face| face.id).filter(|id| !order.contains(id)).collect();
            order.extend(others);
            let ascent = order.iter().find_map(|id| {
                db.with_face_data(*id, |data, index| {
                    let face = ttf_parser::Face::parse(data, index).ok()?;
                    outline(&face, face.glyph_index('H')?)?;
                    let (up, down) = (f32::from(face.ascender()), f32::from(face.descender()));
                    Some(up / (up - down))
                })?
            });
            Fonts { db, order, ascent: ascent.unwrap_or(0.8), glyphs: Mutex::default() }
        })
    }

    pub(super) fn glyph(character: char) -> Arc<Glyph> {
        let fonts = fonts();
        if let Some(glyph) = fonts.glyphs.lock().unwrap_or_else(|e| e.into_inner()).get(&character) {
            return glyph.clone();
        }
        let found = fonts.order.iter().find_map(|id| {
            fonts.db.with_face_data(*id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let id = face.glyph_index(character)?;
                let scale = 1. / f32::from(face.units_per_em());
                let path = outline(&face, id).and_then(|path| path.transform(Transform::from_scale(scale, -scale)));
                // Some system fonts have widths, but outlines only the system can read.
                let usable = path.is_some() || character.is_whitespace();
                usable.then_some(Glyph { advance: f32::from(face.glyph_hor_advance(id)?) * scale, path })
            })?
        });
        let found = Arc::new(found.unwrap_or(Glyph { advance: 0.5, path: None }));
        fonts.glyphs.lock().unwrap_or_else(|e| e.into_inner()).insert(character, found.clone());
        found
    }
    pub(super) fn ascent() -> f32 {
        fonts().ascent
    }
}

/// What the Host told of its letters.
#[cfg(target_arch = "wasm32")]
mod page {
    use super::{Glyph, read};
    use serde_json::Value;
    use std::{collections::{BTreeSet, HashMap}, sync::{Arc, Mutex, MutexGuard}};

    #[derive(Default)]
    struct Letters {
        ascent: Option<f32>,
        known: HashMap<char, Arc<Glyph>>,
        wanted: BTreeSet<char>,
    }
    static LETTERS: Mutex<Option<Letters>> = Mutex::new(None);
    fn letters<T>(work: impl FnOnce(&mut Letters) -> T) -> T {
        let mut letters: MutexGuard<_> = LETTERS.lock().unwrap_or_else(|e| e.into_inner());
        work(letters.get_or_insert_default())
    }

    pub(super) fn ascent() -> f32 {
        letters(|letters| letters.ascent.unwrap_or(0.8))
    }
    /// An unknown character leaves its place empty until the Host told it.
    pub(super) fn glyph(character: char) -> Arc<Glyph> {
        letters(|letters| {
            letters.known.get(&character).cloned().unwrap_or_else(|| {
                letters.wanted.insert(character);
                Arc::new(Glyph { advance: 0.5, path: None })
            })
        })
    }
    /// The characters painted without their outlines so far; empty when all were known.
    pub fn wanted() -> String {
        letters(|letters| std::mem::take(&mut letters.wanted).into_iter().collect())
    }
    /// Takes the answer to `Act::Letters`; false when it had none.
    pub fn learn(told: &Value) -> bool {
        let Some((ascent, new)) = read(told).filter(|(_, new)| !new.is_empty()) else { return false };
        letters(|letters| {
            letters.ascent = Some(ascent);
            letters.known.extend(new);
        });
        true
    }
}

/// The outlines of the characters of `text`, for a page.
pub(crate) fn letters(text: &str) -> Value {
    let row = |character: char| {
        let glyph = glyph(character);
        (character.to_string(), json!([glyph.advance, glyph.path.as_ref().map(numbers)]))
    };
    json!({"ascent":ascent(), "letters":text.chars().map(row).collect::<serde_json::Map<_, _>>()})
}
fn numbers(path: &Path) -> Vec<f32> {
    let mut out = Vec::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => out.extend([0., p.x, p.y]),
            PathSegment::LineTo(p) => out.extend([1., p.x, p.y]),
            PathSegment::QuadTo(a, p) => out.extend([2., a.x, a.y, p.x, p.y]),
            PathSegment::CubicTo(a, b, p) => out.extend([3., a.x, a.y, b.x, b.y, p.x, p.y]),
            PathSegment::Close => out.push(4.),
        }
    }
    out
}
fn outline(mut numbers: &[f32]) -> Option<Path> {
    let mut path = PathBuilder::new();
    while let [kind, rest @ ..] = numbers {
        numbers = match (*kind as u8, rest) {
            (0, [x, y, rest @ ..]) => {
                path.move_to(*x, *y);
                rest
            }
            (1, [x, y, rest @ ..]) => {
                path.line_to(*x, *y);
                rest
            }
            (2, [a, b, x, y, rest @ ..]) => {
                path.quad_to(*a, *b, *x, *y);
                rest
            }
            (3, [a, b, c, d, x, y, rest @ ..]) => {
                path.cubic_to(*a, *b, *c, *d, *x, *y);
                rest
            }
            (4, rest) => {
                path.close();
                rest
            }
            _ => return None,
        };
    }
    path.finish()
}
/// What `letters` told.
fn read(told: &Value) -> Option<(f32, HashMap<char, Arc<Glyph>>)> {
    let row = |(name, row): (&String, &Value)| {
        let (advance, path): (f32, Option<Vec<f32>>) = serde_json::from_value(row.clone()).ok()?;
        let path = path.and_then(|numbers| outline(&numbers));
        Some((name.chars().next()?, Arc::new(Glyph { advance, path })))
    };
    Some((told["ascent"].as_f64()? as f32, told["letters"].as_object()?.iter().filter_map(row).collect()))
}

fn measure(text: &str) -> f64 {
    text.chars().map(|c| f64::from(glyph(c).advance)).sum()
}

/// The outlines of one line whose top left corner is at `x`, `y`.
pub(crate) fn line_path(text: &str, x: f64, y: f64, size: f64) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let (mut x, size) = (x as f32, size as f32);
    let baseline = y as f32 + ascent() * size;
    for character in text.chars() {
        let glyph = glyph(character);
        let place = Transform::from_row(size, 0., 0., size, x, baseline);
        if let Some(path) = glyph.path.clone().and_then(|path| path.transform(place)) {
            builder.push_path(&path);
        }
        x += glyph.advance * size;
    }
    builder.finish()
}

/// The lines of a text stroke and their size in canvas pixels. Text that does
/// not fit its box becomes smaller as a whole.
pub(crate) fn layout(stroke: &Stroke, width: f64, height: f64) -> (f64, Vec<String>) {
    let (Some(a), Some(b)) = (stroke.points.first(), stroke.points.last()) else {
        return (stroke.width, Vec::new());
    };
    let (w, h) = ((b.x - a.x).abs() * width, (b.y - a.y).abs() * height);
    let text = stroke.text.as_deref().unwrap_or_default();
    let wrap = |size: f64| {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let (mut line, mut used) = (String::new(), 0.);
            for character in paragraph.chars() {
                let advance = f64::from(glyph(character).advance) * size;
                if !line.is_empty() && used + advance > w {
                    lines.push(std::mem::take(&mut line));
                    used = 0.;
                }
                line.push(character);
                used += advance;
            }
            lines.push(line);
        }
        lines
    };
    let fits = |size: f64, lines: &[String]| {
        lines.len() as f64 * size * 1.2 <= h && lines.iter().all(|line| measure(line) * size <= w)
    };
    let mut size = stroke.width;
    let mut lines = wrap(size);
    if !fits(size, &lines) {
        let (mut low, mut high) = (0., size);
        for _ in 0..14 {
            let middle = (low + high) / 2.;
            if fits(middle, &wrap(middle)) { low = middle } else { high = middle }
        }
        size = low;
        lines = wrap(size);
    }
    (size, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_outlines_below_the_top_of_their_line() {
        for words in ["reference", "100", "你好"] {
            let bounds = line_path(words, 4., 3., 14.).unwrap().bounds();
            assert!(bounds.left() >= 3. && bounds.top() >= 2. && bounds.bottom() < 20. && bounds.width() > 14., "{bounds:?}");
        }
        assert!(line_path("  ", 0., 0., 14.).is_none() && glyph(' ').advance > 0.1);
    }

    #[test]
    fn a_page_reads_the_letters_its_host_tells() {
        let told = serde_json::from_str(&letters("gÄ你 ").to_string()).unwrap();
        let (height, known) = read(&told).unwrap();
        assert!((height - ascent()).abs() < 1e-6 && known.len() == 4 && known[&' '].path.is_none());
        for character in ['g', 'Ä', '你'] {
            assert_eq!(known[&character].advance, glyph(character).advance);
            assert_eq!(known[&character].path, glyph(character).path, "{character}");
        }
        assert!(outline(&[0., 1.]).is_none());
    }
}
