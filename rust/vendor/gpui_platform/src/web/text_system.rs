#[cfg(not(windows))]
use super::browser_glyphs::BrowserGlyphs;
use crate::{
    Bounds, DevicePixels, Font, FontFeatures, FontId, FontMetrics, FontRun, FontStyle, FontWeight,
    GlyphId, LineLayout, Pixels, PlatformTextSystem, RenderGlyphParams, SUBPIXEL_VARIANTS_X,
    SUBPIXEL_VARIANTS_Y, ShapedGlyph, ShapedRun, SharedString, Size, point, px, size,
};
use anyhow::{Context as _, Result, anyhow};
use collections::HashMap;
use parking_lot::RwLock;
use smallvec::SmallVec;
use std::{borrow::Cow, sync::Arc};
use unicode_segmentation::UnicodeSegmentation as _;

/// Family used for `.SystemUIFont` and for families no registered font provides.
/// Browsers expose no system font files, so the embedding application must
/// register a face of this family (or call [`set_default_family`]).
pub(crate) const DEFAULT_FAMILY: &str = "Inter";

/// Text system built from pure-Rust crates that compile to wasm32:
/// `fontdb` for family/weight/style matching, `rustybuzz` for shaping, and
/// `ttf-parser` outlines filled into a `tiny-skia` mask for coverage.
///
/// Registered font bytes are held for the lifetime of the app, so faces
/// borrow them as `'static` and are parsed once per [`FontId`]. Browser builds
/// let the browser draw uncovered text. Windows tries installed font families.
pub(crate) struct WebTextSystem(RwLock<WebTextSystemState>);

/// Stands for whichever system font the browser picks for a cluster.
#[cfg(not(windows))]
const BROWSER_FONT: FontId = FontId(usize::MAX);

struct LoadedFace {
    face: rustybuzz::Face<'static>,
    features: SmallVec<[rustybuzz::Feature; 4]>,
    /// Horizontal shear for a slanted style no registered face provides.
    shear: f32,
    /// Outline stroke in font units that thickens a family without a bold face.
    stroke: f32,
    /// Requested weight and slant, which browser-drawn clusters repeat.
    weight: u16,
    slanted: bool,
    /// Glyph size relative to the run, from [`RUN_SCALE_FEATURE`].
    size_ratio: f32,
}

impl LoadedFace {
    /// Font units to pixels for a run of `font_size`.
    fn scale(&self, font_size: f32) -> f32 {
        font_size * self.size_ratio / self.face.units_per_em() as f32
    }
}

/// Shear of a synthesized oblique, the 14-degree slant browsers use.
const OBLIQUE_SHEAR: f32 = 0.25;

/// Weight from which browsers synthesize bold for a family that has none.
const BOLD_WEIGHT: u16 = 600;

/// Stroke of a synthesized bold relative to the em, as Skia thickens small text.
const BOLD_STROKE: f32 = 1.0 / 24.0;

/// Private feature tag whose value is a run's glyph size in thousandths of the
/// line's font size. Layout takes one size per line; CSS inline boxes do not.
const RUN_SCALE_FEATURE: &str = "DSsz";

struct WebTextSystemState {
    db: fontdb::Database,
    faces: Vec<LoadedFace>,
    face_by_key: HashMap<(fontdb::ID, FontFeatures, u16, bool), FontId>,
    font_ids: HashMap<Font, FontId>,
    default_family: SharedString,
    path_builder: Option<tiny_skia::PathBuilder>,
    shape_buffer: Option<rustybuzz::UnicodeBuffer>,
    coverage_scratch: Vec<u8>,
    #[cfg(not(windows))]
    browser_glyphs: BrowserGlyphs,
    #[cfg(windows)]
    system_faces: HashMap<fontdb::ID, (&'static [u8], u32)>,
    #[cfg(windows)]
    fallback_fonts: HashMap<(FontId, String), FontId>,
}

impl WebTextSystem {
    pub(crate) fn new() -> Self {
        Self(RwLock::new(WebTextSystemState {
            db: fontdb::Database::new(),
            faces: Vec::new(),
            face_by_key: HashMap::default(),
            font_ids: HashMap::default(),
            default_family: DEFAULT_FAMILY.into(),
            path_builder: Some(tiny_skia::PathBuilder::new()),
            shape_buffer: Some(rustybuzz::UnicodeBuffer::new()),
            coverage_scratch: Vec::new(),
            #[cfg(not(windows))]
            browser_glyphs: BrowserGlyphs::default(),
            #[cfg(windows)]
            system_faces: HashMap::default(),
            #[cfg(windows)]
            fallback_fonts: HashMap::default(),
        }))
    }

    #[cfg(windows)]
    pub(crate) fn with_system_fonts() -> Self {
        let text = Self::new();
        let mut state = text.0.write();
        state.db.load_system_fonts();
        state.default_family = "Segoe UI".into();
        drop(state);
        text
    }

    /// Overrides the family used for `.SystemUIFont` and unknown families.
    pub(crate) fn set_default_family(&self, family: SharedString) {
        let mut state = self.0.write();
        state.default_family = family;
        state.font_ids.clear();
    }
}

fn static_bytes(bytes: Cow<'static, [u8]>) -> &'static [u8] {
    match bytes {
        Cow::Borrowed(bytes) => bytes,
        // gpui never unregisters fonts, so registered bytes live for the page.
        Cow::Owned(bytes) => Box::leak(bytes.into_boxed_slice()),
    }
}

fn fontdb_weight(weight: FontWeight) -> fontdb::Weight {
    fontdb::Weight(weight.0.clamp(1.0, 1000.0).round() as u16)
}

fn fontdb_style(style: FontStyle) -> fontdb::Style {
    match style {
        FontStyle::Normal => fontdb::Style::Normal,
        FontStyle::Italic => fontdb::Style::Italic,
        FontStyle::Oblique => fontdb::Style::Oblique,
    }
}

/// Who draws a span of text.
#[derive(Clone, Copy, PartialEq)]
enum Drawn {
    Face,
    #[cfg(not(windows))]
    Browser,
    #[cfg(windows)]
    Fallback(FontId),
    /// One control character: a tab widens the line, any other takes no room.
    Control,
}

/// The stop after `x`, every eight spaces as in a browser. A stop closer than
/// half a space is passed over.
fn next_tab_stop(x: f32, space: f32) -> f32 {
    let stop = space * 8.0;
    if stop > 0.0 { stop * (((x + space * 0.5) / stop).floor() + 1.0) } else { x }
}

fn subpixel_shift(params: &RenderGlyphParams) -> (f32, f32) {
    (
        params.subpixel_variant.x as f32 / SUBPIXEL_VARIANTS_X as f32,
        params.subpixel_variant.y as f32 / SUBPIXEL_VARIANTS_Y as f32,
    )
}

fn size_ratio(features: &FontFeatures) -> f32 {
    features
        .tag_value_list()
        .iter()
        .find(|(tag, _)| tag == RUN_SCALE_FEATURE)
        .map_or(1.0, |(_, thousandths)| *thousandths as f32 / 1000.0)
}

fn features_for(features: &FontFeatures) -> SmallVec<[rustybuzz::Feature; 4]> {
    features
        .tag_value_list()
        .iter()
        .filter_map(|(tag, value)| {
            let bytes = tag.as_bytes();
            (bytes.len() == 4 && tag != RUN_SCALE_FEATURE).then(|| {
                rustybuzz::Feature::new(
                    ttf_parser::Tag::from_bytes(&[bytes[0], bytes[1], bytes[2], bytes[3]]),
                    *value,
                    ..,
                )
            })
        })
        .collect()
}

impl WebTextSystemState {
    fn face(&self, font_id: FontId) -> &rustybuzz::Face<'static> {
        &self.faces[font_id.0].face
    }

    fn load_face(
        &mut self,
        db_id: fontdb::ID,
        features: &FontFeatures,
        weight: u16,
        slanted: bool,
    ) -> Result<FontId> {
        let synthesize = slanted
            && self
                .db
                .face(db_id)
                .is_some_and(|info| info.style == fontdb::Style::Normal);
        let embolden = weight >= BOLD_WEIGHT
            && self
                .db
                .face(db_id)
                .is_some_and(|info| info.weight.0 < BOLD_WEIGHT);
        let key = (db_id, features.clone(), weight, slanted);
        if let Some(font_id) = self.face_by_key.get(&key) {
            return Ok(*font_id);
        }
        #[cfg(not(windows))]
        let (data, index) = self
            .db
            .with_face_data(db_id, |data, index| (data.as_ptr(), data.len(), index))
            .map(|(ptr, len, index)| {
                // SAFETY: every source in `db` is a `&'static [u8]` registered
                // by `add_fonts`, so the slice outlives the database.
                (unsafe { std::slice::from_raw_parts(ptr, len) }, index)
            })
            .context("font face vanished from the database")?;
        #[cfg(windows)]
        let (data, index) = if let Some(face) = self.system_faces.get(&db_id) {
            *face
        } else {
            // File-backed fontdb data is borrowed only for the callback. Keep
            // one owned copy per chosen face for rustybuzz's cached layout.
            let face = self.db.with_face_data(db_id, |data, index| {
                let bytes: &'static [u8] = Box::leak(data.into());
                (bytes, index)
            }).context("font face vanished from the database")?;
            self.system_faces.insert(db_id, face);
            face
        };
        let face = rustybuzz::Face::from_slice(data, index)
            .ok_or_else(|| anyhow!("font face {db_id:?} could not be parsed"))?;
        let font_id = FontId(self.faces.len());
        let stroke = if embolden {
            face.units_per_em() as f32 * BOLD_STROKE
        } else {
            0.0
        };
        self.faces.push(LoadedFace {
            face,
            stroke,
            features: features_for(features),
            weight,
            slanted,
            shear: if synthesize { OBLIQUE_SHEAR } else { 0.0 },
            size_ratio: size_ratio(features),
        });
        self.face_by_key.insert(key, font_id);
        Ok(font_id)
    }

    fn query(&self, family: &str, font: &Font) -> Option<fontdb::ID> {
        let family = crate::font_name_with_fallbacks(family, &self.default_family);
        self.db.query(&fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb_weight(font.weight),
            stretch: fontdb::Stretch::Normal,
            style: fontdb_style(font.style),
        })
    }

    fn font_id(&mut self, font: &Font) -> Result<FontId> {
        if let Some(font_id) = self.font_ids.get(font) {
            return Ok(*font_id);
        }
        let fallbacks = font
            .fallbacks
            .as_ref()
            .map(|fallbacks| fallbacks.fallback_list())
            .unwrap_or_default();
        let db_id = std::iter::once(font.family.as_ref())
            .chain(fallbacks.iter().map(String::as_str))
            .find_map(|family| self.query(family, font))
            .or_else(|| {
                let default_family = self.default_family.clone();
                self.query(&default_family, font)
            })
            .with_context(|| {
                format!(
                    "no registered font matches {:?} and the default family {:?} is not registered",
                    font.family, self.default_family
                )
            })?;
        let font_id = self.load_face(
            db_id,
            &font.features,
            fontdb_weight(font.weight).0,
            font.style != FontStyle::Normal,
        )?;
        self.font_ids.insert(font.clone(), font_id);
        Ok(font_id)
    }

    /// Whether `font_id` draws a whole grapheme cluster.
    fn covers(&self, font_id: FontId, cluster: &str) -> bool {
        let face = self.face(font_id);
        let mut chars = cluster.chars();
        let Some(base) = chars.next() else {
            return true;
        };
        // Shaping composes Latin marks, and an emoji selector asks for color.
        (base.is_control() || face.glyph_index(base).is_some())
            && chars.all(|ch| {
                ch.is_control()
                    || matches!(ch, '\u{300}'..='\u{36f}' | '\u{fe0e}')
                    || (ch != '\u{fe0f}' && face.glyph_index(ch).is_some())
            })
    }

    #[cfg(windows)]
    fn fallback_font(&mut self, font_id: FontId, cluster: &str) -> FontId {
        let key = (font_id, cluster.to_owned());
        if let Some(&fallback) = self.fallback_fonts.get(&key) {
            return fallback;
        }
        let requested = &self.faces[font_id.0];
        let mut font = crate::font("Segoe UI");
        font.weight = FontWeight(requested.weight as f32);
        font.style = if requested.slanted { FontStyle::Italic } else { FontStyle::Normal };
        let preferred = ["Segoe UI", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI",
            "Yu Gothic UI", "Malgun Gothic", "Arial"];
        let id = preferred.into_iter().filter_map(|family| self.query(family, &font))
            .chain(self.db.faces().map(|info| info.id))
            .find(|&id| self.db.with_face_data(id, |data, index| {
                ttf_parser::Face::parse(data, index).is_ok_and(|face| {
                    cluster.chars().filter(|ch| !matches!(ch, '\u{200C}' | '\u{200D}' | '\u{FE0E}' | '\u{FE0F}'))
                        .all(|ch| face.glyph_index(ch).is_some())
                })
            }).unwrap_or(false));
        let fallback = id.and_then(|id| self.load_face(id, &font.features, fontdb_weight(font.weight).0,
            font.style != FontStyle::Normal).ok()).unwrap_or(font_id);
        self.fallback_fonts.insert(key, fallback);
        fallback
    }

    /// Appends browser-drawn glyphs for text `font_id` does not cover.
    #[cfg(not(windows))]
    fn push_browser_glyphs(
        &mut self,
        text: &str,
        text_offset: usize,
        font_id: FontId,
        font_size: Pixels,
        origin_x: f32,
        glyphs: &mut Vec<ShapedGlyph>,
    ) -> f32 {
        let LoadedFace {
            weight,
            slanted,
            size_ratio,
            ..
        } = self.faces[font_id.0];
        let mut x = origin_x;
        for (index, cluster) in text.grapheme_indices(true) {
            let Some(id) = self
                .browser_glyphs
                .intern(cluster, weight, slanted, size_ratio)
            else {
                continue;
            };
            let Some(glyph) = self.browser_glyphs.get(id) else {
                continue;
            };
            glyphs.push(ShapedGlyph {
                id: GlyphId(id),
                position: point(px(x), px(0.0)),
                index: text_offset + index,
                is_emoji: glyph.is_emoji,
            });
            x += glyph.advance * font_size.0;
        }
        x - origin_x
    }

    fn shape_into(
        &mut self,
        text: &str,
        text_offset: usize,
        font_id: FontId,
        font_size: Pixels,
        origin_x: f32,
        glyphs: &mut Vec<ShapedGlyph>,
    ) -> f32 {
        let loaded = &self.faces[font_id.0];
        let face = &loaded.face;
        let scale = loaded.scale(font_size.0);
        let mut buffer = self.shape_buffer.take().unwrap_or_default();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let output = rustybuzz::shape(face, &loaded.features, buffer);
        let mut x = origin_x;
        for (info, position) in output.glyph_infos().iter().zip(output.glyph_positions()) {
            glyphs.push(ShapedGlyph {
                id: GlyphId(info.glyph_id),
                position: point(
                    px(x + position.x_offset as f32 * scale),
                    px(-(position.y_offset as f32) * scale),
                ),
                index: text_offset + info.cluster as usize,
                is_emoji: false,
            });
            x += position.x_advance as f32 * scale;
        }
        self.shape_buffer = Some(output.clear());
        x - origin_x
    }

    fn layout_line(&mut self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut shaped_runs: Vec<ShapedRun> = Vec::with_capacity(runs.len());
        let mut x = 0.0;
        let mut ascent: f32 = 0.0;
        let mut descent: f32 = 0.0;
        let mut offset = 0;
        let mut scratch = Vec::new();
        for run in runs {
            let end = (offset + run.len).min(text.len());
            let run_text = &text[offset..end];
            let face = self.face(run.font_id);
            let scale = self.faces[run.font_id.0].scale(font_size.0);
            ascent = ascent.max(face.ascender() as f32 * scale);
            descent = descent.max(-(face.descender() as f32) * scale);
            // Split the run into spans the run's face covers, spans the browser
            // draws, and control characters, for which faces hold a box.
            let mut spans: SmallVec<[(std::ops::Range<usize>, Drawn); 4]> = SmallVec::new();
            if run_text.is_ascii() && !run_text.bytes().any(|byte| byte.is_ascii_control()) {
                spans.push((0..run_text.len(), Drawn::Face));
            } else {
                for (index, cluster) in run_text.grapheme_indices(true) {
                    let drawn = if cluster.starts_with(char::is_control) {
                        Drawn::Control
                    } else if self.covers(run.font_id, cluster) {
                        Drawn::Face
                    } else {
                        #[cfg(not(windows))]
                        { Drawn::Browser }
                        #[cfg(windows)]
                        { Drawn::Fallback(self.fallback_font(run.font_id, cluster)) }
                    };
                    let end = index + cluster.len();
                    match spans.last_mut() {
                        Some((span, last)) if *last == drawn && drawn != Drawn::Control => span.end = end,
                        _ => spans.push((index..end, drawn)),
                    }
                }
            }
            for (span, drawn) in spans {
                let span_offset = offset + span.start;
                let span_text = &run_text[span];
                let font_id = match drawn {
                    Drawn::Face => {
                        x += self.shape_into(
                            span_text, span_offset, run.font_id, font_size, x, &mut scratch,
                        );
                        run.font_id
                    }
                    #[cfg(not(windows))]
                    Drawn::Browser => {
                        x += self.push_browser_glyphs(
                            span_text, span_offset, run.font_id, font_size, x, &mut scratch,
                        );
                        BROWSER_FONT
                    }
                    #[cfg(windows)]
                    Drawn::Fallback(font_id) => {
                        x += self.shape_into(span_text, span_offset, font_id, font_size, x, &mut scratch);
                        font_id
                    }
                    // A space stands in for it, so its place can be found.
                    Drawn::Control => {
                        let space = self.shape_into(
                            " ", span_offset, run.font_id, font_size, x, &mut scratch,
                        );
                        if span_text == "\t" {
                            x = next_tab_stop(x, space);
                        }
                        run.font_id
                    }
                };
                match shaped_runs.last_mut() {
                    Some(last) if last.font_id == font_id => last.glyphs.append(&mut scratch),
                    _ => shaped_runs.push(ShapedRun {
                        font_id,
                        glyphs: std::mem::take(&mut scratch),
                    }),
                }
            }
            offset = end;
        }
        LineLayout {
            font_size,
            width: px(x),
            ascent: px(ascent),
            descent: px(descent),
            runs: shaped_runs,
            len: text.len(),
        }
    }

    fn raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        #[cfg(not(windows))]
        if params.font_id == BROWSER_FONT {
            let glyph = self
                .browser_glyphs
                .get(params.glyph_id.0)
                .context("unknown browser glyph")?;
            let raster = glyph.raster_box(
                params.font_size.0 * params.scale_factor,
                subpixel_shift(params),
            );
            return Ok(Bounds {
                origin: point(DevicePixels(raster.left), DevicePixels(raster.top)),
                size: size(DevicePixels(raster.width), DevicePixels(raster.height)),
            });
        }
        let face = self.face(params.font_id);
        let Some(rect) = face.glyph_bounding_box(ttf_parser::GlyphId(params.glyph_id.0 as u16))
        else {
            return Ok(Bounds::default());
        };
        let shear = self.faces[params.font_id.0].shear;
        let scale = self.faces[params.font_id.0].scale(params.font_size.0 * params.scale_factor);
        let (shift_x, shift_y) = subpixel_shift(params);
        let outset = self.faces[params.font_id.0].stroke / 2.0;
        let (x_min, x_max) = (rect.x_min as f32 - outset, rect.x_max as f32 + outset);
        let (y_min, y_max) = (rect.y_min as f32 - outset, rect.y_max as f32 + outset);
        let left = ((x_min + y_min * shear) * scale + shift_x).floor() as i32;
        let right = ((x_max + y_max * shear) * scale + shift_x).ceil() as i32;
        let top = (-y_max * scale + shift_y).floor() as i32;
        let bottom = (-y_min * scale + shift_y).ceil() as i32;
        Ok(Bounds {
            origin: point(DevicePixels(left), DevicePixels(top)),
            size: size(
                DevicePixels((right - left).max(0)),
                DevicePixels((bottom - top).max(0)),
            ),
        })
    }

    fn rasterize_glyph(
        &mut self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        let width = bounds.size.width.0;
        let height = bounds.size.height.0;
        if width <= 0 || height <= 0 {
            anyhow::bail!("glyph bounds are empty");
        }
        let limit = super::atlas::ATLAS_TEXTURE_SIZE;
        if width > limit || height > limit {
            anyhow::bail!("glyph bounds exceed the atlas tile size: {width}×{height}");
        }
        #[cfg(not(windows))]
        if params.font_id == BROWSER_FONT {
            let glyph = self
                .browser_glyphs
                .get(params.glyph_id.0)
                .context("unknown browser glyph")?;
            let device_size = params.font_size.0 * params.scale_factor;
            let shift = subpixel_shift(params);
            let raster = glyph.raster_box(device_size, shift);
            return Ok((bounds.size, glyph.rasterize(device_size, shift, &raster)?));
        }
        let face = &self.faces[params.font_id.0].face;
        let stroke = self.faces[params.font_id.0].stroke;
        let shear = self.faces[params.font_id.0].shear;
        let scale = self.faces[params.font_id.0].scale(params.font_size.0 * params.scale_factor);
        let (shift_x, shift_y) = subpixel_shift(params);

        let mut builder = OutlineBuilder(self.path_builder.take().unwrap_or_default());
        let outline = face.outline_glyph(ttf_parser::GlyphId(params.glyph_id.0 as u16), &mut builder);
        let path = builder.0.finish();
        let result = (|| {
            outline.context("glyph has no outline")?;
            let path = path.as_ref().context("glyph outline is empty")?;
            // Tiny-skia borrows this RGBA buffer. Reuse it for all glyph sizes
            // and return only alpha coverage for the R8 atlas upload.
            self.coverage_scratch.clear();
            self.coverage_scratch.resize((width * height * 4) as usize, 0);
            let mut target = tiny_skia::PixmapMut::from_bytes(
                &mut self.coverage_scratch,
                width as u32,
                height as u32,
            ).expect("validated glyph raster dimensions");
            let transform = tiny_skia::Transform::from_row(
                scale,
                0.0,
                scale * shear,
                -scale,
                shift_x - bounds.origin.x.0 as f32,
                shift_y - bounds.origin.y.0 as f32,
            );
            let mut paint = tiny_skia::Paint::default();
            paint.set_color_rgba8(255, 255, 255, 255);
            target.fill_path(path, &paint, tiny_skia::FillRule::Winding, transform, None);
            if stroke > 0.0 {
                let stroke = tiny_skia::Stroke {
                    width: stroke,
                    ..Default::default()
                };
                target.stroke_path(path, &paint, &stroke, transform, None);
            }
            Ok::<_, anyhow::Error>(self.coverage_scratch.chunks_exact(4).map(|rgba| rgba[3]).collect())
        })();
        self.path_builder = Some(path.map(tiny_skia::Path::clear).unwrap_or_default());
        let pixels = result?;
        Ok((bounds.size, pixels))
    }
}

struct OutlineBuilder(tiny_skia::PathBuilder);

impl ttf_parser::OutlineBuilder for OutlineBuilder {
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

impl PlatformTextSystem for WebTextSystem {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        let mut state = self.0.write();
        for bytes in fonts {
            let bytes: &'static [u8] = static_bytes(bytes);
            state
                .db
                .load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        }
        // Newly registered faces can change which face a family resolves to.
        state.font_ids.clear();
        Ok(())
    }

    fn all_font_names(&self) -> Vec<String> {
        let state = self.0.read();
        let mut names: Vec<String> = state
            .db
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    fn font_id(&self, font: &Font) -> Result<FontId> {
        self.0.write().font_id(font)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        #[cfg(not(windows))]
        if font_id == BROWSER_FONT {
            // Wide enough that painting never culls a fallback glyph.
            return FontMetrics {
                units_per_em: 1000,
                ascent: 1000.0,
                descent: -300.0,
                line_gap: 0.0,
                underline_position: -100.0,
                underline_thickness: 50.0,
                cap_height: 700.0,
                x_height: 500.0,
                bounding_box: Bounds {
                    origin: point(-500.0, -500.0),
                    size: size(2500.0, 2000.0),
                },
            };
        }
        let state = self.0.read();
        let face = state.face(font_id);
        let bbox = face.global_bounding_box();
        let (underline_position, underline_thickness) = face
            .underline_metrics()
            .map(|metrics| (metrics.position as f32, metrics.thickness as f32))
            .unwrap_or((-(face.units_per_em() as f32) * 0.1, face.units_per_em() as f32 * 0.05));
        FontMetrics {
            units_per_em: face.units_per_em() as u32,
            ascent: face.ascender() as f32,
            descent: face.descender() as f32,
            line_gap: face.line_gap() as f32,
            underline_position,
            underline_thickness,
            cap_height: face.capital_height().unwrap_or(face.ascender()) as f32,
            x_height: face.x_height().unwrap_or(face.ascender() / 2) as f32,
            bounding_box: Bounds {
                origin: point(bbox.x_min as f32, bbox.y_min as f32),
                size: size(bbox.width() as f32, bbox.height() as f32),
            },
        }
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Bounds<f32>> {
        let state = self.0.read();
        let rect = state
            .face(font_id)
            .glyph_bounding_box(ttf_parser::GlyphId(glyph_id.0 as u16))
            .context("glyph has no bounding box")?;
        Ok(Bounds {
            origin: point(rect.x_min as f32, rect.y_min as f32),
            size: size(rect.width() as f32, rect.height() as f32),
        })
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Size<f32>> {
        let state = self.0.read();
        let face = state.face(font_id);
        let glyph = ttf_parser::GlyphId(glyph_id.0 as u16);
        Ok(size(
            face.glyph_hor_advance(glyph).unwrap_or(0) as f32,
            face.glyph_ver_advance(glyph).unwrap_or(0) as f32,
        ))
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        let state = self.0.read();
        state
            .face(font_id)
            .glyph_index(ch)
            .map(|glyph| GlyphId(glyph.0 as u32))
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.0.read().raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.0.write().rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.0.write().layout_line(text, font_size, runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_system_faces_rasterize_at_each_display_scale() {
        let text = WebTextSystem::with_system_fonts();
        let id = text.font_id(&gpui::font("Segoe UI")).unwrap();
        let glyph_id = text.glyph_for_char(id, 'A').unwrap();
        let mut prior = Size::<DevicePixels>::default();
        for scale in [1.0, 1.5, 2.0] {
            let params = RenderGlyphParams {
                font_id: id,
                glyph_id,
                font_size: px(18.0),
                subpixel_variant: point(0, 0),
                scale_factor: scale,
                is_emoji: false,
            };
            let bounds = text.glyph_raster_bounds(&params).unwrap();
            let (size, coverage) = text.rasterize_glyph(&params, bounds).unwrap();
            assert!(size.width.0 > prior.width.0 && size.height.0 > prior.height.0);
            assert_eq!(coverage.len(), (size.width.0 * size.height.0) as usize);
            assert!(coverage.iter().any(|&sample| sample != 0));
            prior = size;
        }
    }

    #[test]
    fn a_tab_reaches_the_next_stop_and_other_controls_take_no_room() {
        let fonts = WebTextSystem::new();
        let face = include_bytes!("../../../gpui/resources/fonts/DejaVuSerif.ttf");
        fonts.add_fonts(vec![Cow::Borrowed(face.as_slice())]).unwrap();
        let font_id = fonts.font_id(&gpui::font("DejaVu Serif")).unwrap();
        let runs = |lens: &[usize]| lens.iter().map(|&len| FontRun { font_id, len }).collect::<Vec<_>>();
        let layout = |text: &str| fonts.layout_line(text, px(16.0), &runs(&[text.len()]));
        let stop = layout(" ").width * 8.0;
        let near = |found: Pixels, wanted: Pixels| (found - wanted).abs() < px(0.01);
        for (text, index, stops) in [("\tb", 1, 1.0), ("\t\tb", 2, 2.0), ("ab\tc", 3, 1.0), ("é\tb", 3, 1.0)] {
            let line = layout(text);
            assert!(near(line.x_for_index(index), stop * stops), "{text:?}: {line:?}");
            assert_eq!(line.len, text.len());
        }
        assert!(near(layout("ab\tc").width, stop + layout("c").width));
        assert!(near(layout("a\t").width, stop));
        // Full to the stop: the next one counts.
        assert!(near(layout("        \tb").x_for_index(9), stop * 2.0));
        // A coloured line is laid out in several runs.
        let line = fonts.layout_line("ab\tc\td", px(16.0), &runs(&[2, 2, 2]));
        assert!(near(line.x_for_index(3), stop) && near(line.x_for_index(5), stop * 2.0), "{line:?}");
        assert!(near(layout("a\u{7f}b\u{7}\u{85}").width, layout("a").width + layout("b").width));
        let boxes = fonts.glyph_for_char(font_id, '\u{7f}').unwrap_or(GlyphId(0));
        assert!(layout("a\tb\u{7f}\u{7}").runs.iter().flat_map(|run| &run.glyphs).all(|glyph| glyph.id != boxes));
    }
}
