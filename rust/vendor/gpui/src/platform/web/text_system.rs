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

/// Family used for `.SystemUIFont` and for families no registered font provides.
/// Browsers expose no system font files, so the embedding application must
/// register a face of this family (or call [`set_default_family`]).
pub(crate) const DEFAULT_FAMILY: &str = "Inter";

/// Text system built from pure-Rust crates that compile to wasm32:
/// `fontdb` for family/weight/style matching, `rustybuzz` for shaping, and
/// `ttf-parser` outlines filled into a `tiny-skia` mask for coverage.
///
/// Fonts come only from [`PlatformTextSystem::add_fonts`]. Registered bytes
/// are held for the life of the page (gpui never unregisters fonts), so faces
/// borrow them as `'static` and are parsed once per [`FontId`].
pub(crate) struct WebTextSystem(RwLock<WebTextSystemState>);

struct LoadedFace {
    face: rustybuzz::Face<'static>,
    db_id: fontdb::ID,
    features: SmallVec<[rustybuzz::Feature; 4]>,
}

struct WebTextSystemState {
    db: fontdb::Database,
    faces: Vec<LoadedFace>,
    face_by_key: HashMap<(fontdb::ID, FontFeatures), FontId>,
    font_ids: HashMap<Font, FontId>,
    default_family: SharedString,
    path_builder: Option<tiny_skia::PathBuilder>,
    shape_buffer: Option<rustybuzz::UnicodeBuffer>,
    coverage_scratch: Vec<u8>,
    /// Fallback face per (character, primary face); cleared when it reaches
    /// [`FALLBACK_CACHE_LIMIT`] entries.
    fallback_cache: HashMap<(char, FontId), Option<FontId>>,
}

const FALLBACK_CACHE_LIMIT: usize = 4096;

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
            fallback_cache: HashMap::default(),
        }))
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

fn features_for(features: &FontFeatures) -> SmallVec<[rustybuzz::Feature; 4]> {
    features
        .tag_value_list()
        .iter()
        .filter_map(|(tag, value)| {
            let bytes = tag.as_bytes();
            (bytes.len() == 4).then(|| {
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

    fn load_face(&mut self, db_id: fontdb::ID, features: &FontFeatures) -> Result<FontId> {
        let key = (db_id, features.clone());
        if let Some(font_id) = self.face_by_key.get(&key) {
            return Ok(*font_id);
        }
        let (data, index) = self
            .db
            .with_face_data(db_id, |data, index| (data.as_ptr(), data.len(), index))
            .map(|(ptr, len, index)| {
                // SAFETY: every source in `db` is a `&'static [u8]` registered
                // by `add_fonts`, so the slice outlives the database.
                (unsafe { std::slice::from_raw_parts(ptr, len) }, index)
            })
            .context("font face vanished from the database")?;
        let face = rustybuzz::Face::from_slice(data, index)
            .ok_or_else(|| anyhow!("font face {db_id:?} could not be parsed"))?;
        let font_id = FontId(self.faces.len());
        self.faces.push(LoadedFace {
            face,
            db_id,
            features: features_for(features),
        });
        self.face_by_key.insert(key, font_id);
        Ok(font_id)
    }

    fn query(&self, family: &str, font: &Font) -> Option<fontdb::ID> {
        let family = crate::text_system::font_name_with_fallbacks(family, &self.default_family);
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
        let font_id = self.load_face(db_id, &font.features)?;
        self.font_ids.insert(font.clone(), font_id);
        Ok(font_id)
    }

    /// Finds a registered face, other than `exclude`, that maps `ch`.
    fn fallback_for(&mut self, ch: char, exclude: FontId) -> Option<FontId> {
        if let Some(cached) = self.fallback_cache.get(&(ch, exclude)) {
            return *cached;
        }
        let found = self.find_fallback(ch, exclude);
        if self.fallback_cache.len() >= FALLBACK_CACHE_LIMIT {
            self.fallback_cache.clear();
        }
        self.fallback_cache.insert((ch, exclude), found);
        found
    }

    fn find_fallback(&mut self, ch: char, exclude: FontId) -> Option<FontId> {
        let excluded_db_id = self.faces[exclude.0].db_id;
        let candidate = self.db.faces().find_map(|info| {
            (info.id != excluded_db_id
                && self
                    .db
                    .with_face_data(info.id, |data, index| {
                        ttf_parser::Face::parse(data, index)
                            .ok()
                            .and_then(|face| face.glyph_index(ch))
                            .is_some()
                    })
                    .unwrap_or(false))
            .then_some(info.id)
        })?;
        self.load_face(candidate, &FontFeatures::default()).ok()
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
        let scale = font_size.0 / face.units_per_em() as f32;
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
            // Split the run into spans of characters the run font maps and
            // spans that need a fallback face.
            let mut span_start = 0;
            let mut span_font = None;
            for (index, ch) in run_text
                .char_indices()
                .chain(std::iter::once((run_text.len(), '\0')))
            {
                let at_end = index == run_text.len();
                let font = if at_end {
                    None
                } else if ch.is_control() || self.face(run.font_id).glyph_index(ch).is_some() {
                    Some(run.font_id)
                } else {
                    Some(self.fallback_for(ch, run.font_id).unwrap_or(run.font_id))
                };
                if font != span_font || at_end {
                    if let Some(font_id) = span_font
                        && index > span_start
                    {
                        scratch.clear();
                        x += self.shape_into(
                            &run_text[span_start..index],
                            offset + span_start,
                            font_id,
                            font_size,
                            x,
                            &mut scratch,
                        );
                        let face = self.face(font_id);
                        let scale = font_size.0 / face.units_per_em() as f32;
                        ascent = ascent.max(face.ascender() as f32 * scale);
                        descent = descent.max(-(face.descender() as f32) * scale);
                        match shaped_runs.last_mut() {
                            Some(last) if last.font_id == font_id => {
                                last.glyphs.extend(scratch.drain(..))
                            }
                            _ => shaped_runs.push(ShapedRun {
                                font_id,
                                glyphs: std::mem::take(&mut scratch),
                            }),
                        }
                    }
                    span_start = index;
                    span_font = font;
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
        let face = self.face(params.font_id);
        let Some(rect) = face.glyph_bounding_box(ttf_parser::GlyphId(params.glyph_id.0 as u16))
        else {
            return Ok(Bounds::default());
        };
        let scale = params.font_size.0 * params.scale_factor / face.units_per_em() as f32;
        let shift_x = params.subpixel_variant.x as f32 / SUBPIXEL_VARIANTS_X as f32;
        let shift_y = params.subpixel_variant.y as f32 / SUBPIXEL_VARIANTS_Y as f32;
        let left = (rect.x_min as f32 * scale + shift_x).floor() as i32;
        let right = (rect.x_max as f32 * scale + shift_x).ceil() as i32;
        let top = (-(rect.y_max as f32) * scale + shift_y).floor() as i32;
        let bottom = (-(rect.y_min as f32) * scale + shift_y).ceil() as i32;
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
        let face = &self.faces[params.font_id.0].face;
        let scale = params.font_size.0 * params.scale_factor / face.units_per_em() as f32;
        let shift_x = params.subpixel_variant.x as f32 / SUBPIXEL_VARIANTS_X as f32;
        let shift_y = params.subpixel_variant.y as f32 / SUBPIXEL_VARIANTS_Y as f32;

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
                0.0,
                -scale,
                shift_x - bounds.origin.x.0 as f32,
                shift_y - bounds.origin.y.0 as f32,
            );
            let mut paint = tiny_skia::Paint::default();
            paint.set_color_rgba8(255, 255, 255, 255);
            target.fill_path(path, &paint, tiny_skia::FillRule::Winding, transform, None);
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
        state.fallback_cache.clear();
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
