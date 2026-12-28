// todo("windows"): remove
#![cfg_attr(windows, allow(dead_code))]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AtlasTextureId, AtlasTile, Background, Bounds, ContentMask, Corners, Edges, Hsla, Pixels,
    Point, Radians, ScaledPixels, Size, bounds_tree::BoundsTree, point,
};
use std::{
    fmt::Debug,
    iter::Peekable,
    ops::{Add, Range, Sub},
    slice,
};

#[allow(non_camel_case_types, unused)]
#[doc(hidden)]
pub type PathVertex_ScaledPixels = PathVertex<ScaledPixels>;

#[doc(hidden)]
pub type DrawOrder = u32;

#[derive(Default)]
#[doc(hidden)]
pub struct Scene {
    pub paint_operations: Vec<PaintOperation>,
    scaled_primitives: Vec<Primitive>,
    #[cfg(not(target_arch = "wasm32"))]
    pub presentation_observers: Vec<fn()>,
    primitive_bounds: BoundsTree<ScaledPixels>,
    layer_stack: Vec<DrawOrder>,
    paint_scales: Vec<PaintScale>,
    pub shadows: Vec<Shadow>,
    pub quads: Vec<Quad>,
    pub paths: Vec<Path<ScaledPixels>>,
    pub underlines: Vec<Underline>,
    pub monochrome_sprites: Vec<MonochromeSprite>,
    pub polychrome_sprites: Vec<PolychromeSprite>,
    pub surfaces: Vec<PaintSurface>,
    /// Backdrop filters, drawn by native renderers between the primitives
    /// below and above their order. Browsers keep them among the quads.
    #[cfg(not(target_arch = "wasm32"))]
    pub backdrops: Vec<Backdrop>,
}

impl Scene {
    pub fn clear(&mut self) {
        self.paint_operations.clear();
        self.scaled_primitives.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.presentation_observers.clear();
        self.primitive_bounds.clear();
        self.layer_stack.clear();
        self.paint_scales.clear();
        self.paths.clear();
        self.shadows.clear();
        self.quads.clear();
        self.underlines.clear();
        self.monochrome_sprites.clear();
        self.polychrome_sprites.clear();
        self.surfaces.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.backdrops.clear();
    }

    pub fn len(&self) -> usize {
        self.paint_operations.len()
    }

    pub fn push_layer(&mut self, bounds: Bounds<ScaledPixels>) {
        let transformed = self
            .paint_scales
            .iter()
            .rev()
            .fold(bounds, |bounds, scale| {
                scale.bounds(bounds).intersect(&scale.clip)
            });
        let order = self.primitive_bounds.insert(transformed);
        self.layer_stack.push(order);
        self.paint_operations
            .push(PaintOperation::StartLayer(bounds));
    }

    pub fn pop_layer(&mut self) {
        self.layer_stack.pop();
        self.paint_operations.push(PaintOperation::EndLayer);
    }

    pub fn push_paint_scale(&mut self, scale: PaintScale) {
        self.paint_scales.push(scale);
        self.paint_operations
            .push(PaintOperation::StartScale(scale));
    }

    pub fn pop_paint_scale(&mut self) {
        self.paint_scales.pop();
        self.paint_operations.push(PaintOperation::EndScale);
    }

    pub fn insert_primitive(&mut self, primitive: impl Into<Primitive>) {
        let mut primitive = primitive.into();
        let original = (!self.paint_scales.is_empty()).then(|| primitive.clone());
        for scale in self.paint_scales.iter().rev() {
            scale.apply(&mut primitive);
        }
        let clipped_bounds = primitive
            .bounds()
            .intersect(&primitive.content_mask().bounds);

        let scaled_index = original.map(|original| {
            self.scaled_primitives.push(original);
            self.scaled_primitives.len() - 1
        });
        if clipped_bounds.is_empty() {
            if let Some(index) = scaled_index {
                self.paint_operations
                    .push(PaintOperation::Primitive(PrimitiveRef::Scaled(index)));
            }
            return;
        }

        let order = self
            .layer_stack
            .last()
            .copied()
            .unwrap_or_else(|| self.primitive_bounds.insert(clipped_bounds));
        let reference = match &mut primitive {
            Primitive::Shadow(shadow) => {
                shadow.order = order;
                self.shadows.push(shadow.clone());
                PrimitiveRef::Shadow(self.shadows.len() - 1)
            }
            Primitive::Quad(quad) => {
                quad.order = order;
                self.quads.push(quad.clone());
                PrimitiveRef::Quad(self.quads.len() - 1)
            }
            Primitive::Path(path) => {
                path.order = order;
                path.id = PathId(self.paths.len());
                self.paths.push(path.clone());
                PrimitiveRef::Path(self.paths.len() - 1)
            }
            Primitive::Underline(underline) => {
                underline.order = order;
                self.underlines.push(underline.clone());
                PrimitiveRef::Underline(self.underlines.len() - 1)
            }
            Primitive::MonochromeSprite(sprite) => {
                sprite.order = order;
                self.monochrome_sprites.push(sprite.clone());
                PrimitiveRef::MonochromeSprite(self.monochrome_sprites.len() - 1)
            }
            Primitive::PolychromeSprite(sprite) => {
                sprite.order = order;
                self.polychrome_sprites.push(sprite.clone());
                PrimitiveRef::PolychromeSprite(self.polychrome_sprites.len() - 1)
            }
            Primitive::Surface(surface) => {
                surface.order = order;
                self.surfaces.push(surface.clone());
                PrimitiveRef::Surface(self.surfaces.len() - 1)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => {
                backdrop.order = order;
                self.backdrops.push(backdrop.clone());
                PrimitiveRef::Backdrop(self.backdrops.len() - 1)
            }
        };
        let reference = scaled_index.map_or(reference, PrimitiveRef::Scaled);
        self.paint_operations
            .push(PaintOperation::Primitive(reference));
    }

    fn primitive(&self, reference: PrimitiveRef) -> Primitive {
        match reference {
            PrimitiveRef::Shadow(index) => self.shadows[index].clone().into(),
            PrimitiveRef::Quad(index) => self.quads[index].clone().into(),
            PrimitiveRef::Path(index) => self.paths[index].clone().into(),
            PrimitiveRef::Underline(index) => self.underlines[index].clone().into(),
            PrimitiveRef::MonochromeSprite(index) => self.monochrome_sprites[index].clone().into(),
            PrimitiveRef::PolychromeSprite(index) => self.polychrome_sprites[index].clone().into(),
            PrimitiveRef::Surface(index) => self.surfaces[index].clone().into(),
            #[cfg(not(target_arch = "wasm32"))]
            PrimitiveRef::Backdrop(index) => self.backdrops[index].clone().into(),
            PrimitiveRef::Scaled(index) => self.scaled_primitives[index].clone(),
        }
    }

    pub fn replay(&mut self, range: Range<usize>, prev_scene: &Scene) {
        for operation in &prev_scene.paint_operations[range] {
            match operation {
                PaintOperation::Primitive(reference) => {
                    self.insert_primitive(prev_scene.primitive(*reference));
                }
                PaintOperation::StartLayer(bounds) => self.push_layer(*bounds),
                PaintOperation::EndLayer => self.pop_layer(),
                PaintOperation::StartScale(scale) => self.push_paint_scale(*scale),
                PaintOperation::EndScale => self.pop_paint_scale(),
            }
        }
    }

    /// Copy what was painted since the scene held `start` operations, without
    /// the ascending ranges `without`. Each range holds whole layers and scales.
    pub fn record(&self, start: usize, without: &[Range<usize>]) -> Vec<RecordedPaint> {
        let starts = std::iter::once(start).chain(without.iter().map(|range| range.end));
        let ends = without.iter().map(|range| range.start).chain([self.len()]);
        starts
            .zip(ends)
            .flat_map(|(start, end)| &self.paint_operations[start..end])
            .map(|operation| match operation {
                PaintOperation::Primitive(reference) => {
                    RecordedPaint::Primitive(self.primitive(*reference))
                }
                PaintOperation::StartLayer(bounds) => RecordedPaint::StartLayer(*bounds),
                PaintOperation::EndLayer => RecordedPaint::EndLayer,
                PaintOperation::StartScale(scale) => RecordedPaint::StartScale(*scale),
                PaintOperation::EndScale => RecordedPaint::EndScale,
            })
            .collect()
    }

    pub fn paint_record(&mut self, record: &[RecordedPaint]) {
        for operation in record {
            match operation {
                RecordedPaint::Primitive(primitive) => self.insert_primitive(primitive.clone()),
                RecordedPaint::StartLayer(bounds) => self.push_layer(*bounds),
                RecordedPaint::EndLayer => self.pop_layer(),
                RecordedPaint::StartScale(scale) => self.push_paint_scale(*scale),
                RecordedPaint::EndScale => self.pop_paint_scale(),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish(&mut self) {
        sort_with_remap(
            &mut self.shadows,
            |shadow| shadow.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Shadow,
        );
        sort_with_remap(
            &mut self.quads,
            |quad| quad.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Quad,
        );
        sort_with_remap(
            &mut self.paths,
            |path| path.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Path,
        );
        sort_with_remap(
            &mut self.underlines,
            |underline| underline.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Underline,
        );
        sort_with_remap(
            &mut self.monochrome_sprites,
            |sprite| (sprite.order, sprite.tile.tile_id),
            &mut self.paint_operations,
            PrimitiveRefKind::MonochromeSprite,
        );
        sort_with_remap(
            &mut self.polychrome_sprites,
            |sprite| (sprite.order, sprite.tile.tile_id),
            &mut self.paint_operations,
            PrimitiveRefKind::PolychromeSprite,
        );
        sort_with_remap(
            &mut self.surfaces,
            |surface| surface.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Surface,
        );
        sort_with_remap(
            &mut self.backdrops,
            |backdrop| backdrop.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Backdrop,
        );
    }

    /// Web: sort in place. A stable sort allocates a scratch buffer of half
    /// the primitive list every frame, and those variably sized blocks
    /// fragment the single wasm heap until it grows. Primitives that share an
    /// `order` do not overlap, so their relative order does not change the
    /// frame.
    #[cfg(target_arch = "wasm32")]
    pub fn finish(&mut self) {
        sort_with_remap(
            &mut self.shadows,
            |shadow| shadow.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Shadow,
        );
        sort_with_remap(
            &mut self.quads,
            |quad| (quad.order, quad.backdrop_filter[2] <= 0.),
            &mut self.paint_operations,
            PrimitiveRefKind::Quad,
        );
        sort_with_remap(
            &mut self.paths,
            |path| path.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Path,
        );
        sort_with_remap(
            &mut self.underlines,
            |underline| underline.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Underline,
        );
        sort_with_remap(
            &mut self.monochrome_sprites,
            |sprite| (sprite.order, sprite.tile.tile_id),
            &mut self.paint_operations,
            PrimitiveRefKind::MonochromeSprite,
        );
        sort_with_remap(
            &mut self.polychrome_sprites,
            |sprite| (sprite.order, sprite.tile.tile_id),
            &mut self.paint_operations,
            PrimitiveRefKind::PolychromeSprite,
        );
        sort_with_remap(
            &mut self.surfaces,
            |surface| surface.order,
            &mut self.paint_operations,
            PrimitiveRefKind::Surface,
        );
    }

    #[cfg_attr(
        all(
            any(target_os = "linux", target_os = "freebsd"),
            not(any(feature = "x11", feature = "wayland"))
        ),
        allow(dead_code)
    )]
    #[doc(hidden)]
    pub fn batches(&self) -> impl Iterator<Item = PrimitiveBatch<'_>> {
        BatchIterator {
            shadows: &self.shadows,
            shadows_start: 0,
            shadows_iter: self.shadows.iter().peekable(),
            quads: &self.quads,
            quads_start: 0,
            quads_iter: self.quads.iter().peekable(),
            paths: &self.paths,
            paths_start: 0,
            paths_iter: self.paths.iter().peekable(),
            underlines: &self.underlines,
            underlines_start: 0,
            underlines_iter: self.underlines.iter().peekable(),
            monochrome_sprites: &self.monochrome_sprites,
            monochrome_sprites_start: 0,
            monochrome_sprites_iter: self.monochrome_sprites.iter().peekable(),
            polychrome_sprites: &self.polychrome_sprites,
            polychrome_sprites_start: 0,
            polychrome_sprites_iter: self.polychrome_sprites.iter().peekable(),
            surfaces: &self.surfaces,
            surfaces_start: 0,
            surfaces_iter: self.surfaces.iter().peekable(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Default)]
#[cfg_attr(
    all(
        any(target_os = "linux", target_os = "freebsd"),
        not(any(feature = "x11", feature = "wayland"))
    ),
    allow(dead_code)
)]
#[doc(hidden)]
pub enum PrimitiveKind {
    Shadow,
    #[default]
    Quad,
    Path,
    Underline,
    MonochromeSprite,
    PolychromeSprite,
    Surface,
}

#[doc(hidden)]
pub enum PaintOperation {
    Primitive(PrimitiveRef),
    StartLayer(Bounds<ScaledPixels>),
    EndLayer,
    StartScale(PaintScale),
    EndScale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[doc(hidden)]
pub enum PrimitiveRef {
    Shadow(usize),
    Quad(usize),
    Path(usize),
    Underline(usize),
    MonochromeSprite(usize),
    PolychromeSprite(usize),
    Surface(usize),
    #[cfg(not(target_arch = "wasm32"))]
    Backdrop(usize),
    Scaled(usize),
}

impl PrimitiveRef {
    fn kind(self) -> PrimitiveRefKind {
        match self {
            Self::Shadow(_) => PrimitiveRefKind::Shadow,
            Self::Quad(_) => PrimitiveRefKind::Quad,
            Self::Path(_) => PrimitiveRefKind::Path,
            Self::Underline(_) => PrimitiveRefKind::Underline,
            Self::MonochromeSprite(_) => PrimitiveRefKind::MonochromeSprite,
            Self::PolychromeSprite(_) => PrimitiveRefKind::PolychromeSprite,
            Self::Surface(_) => PrimitiveRefKind::Surface,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Backdrop(_) => PrimitiveRefKind::Backdrop,
            Self::Scaled(_) => PrimitiveRefKind::Scaled,
        }
    }

    fn index_mut(&mut self) -> &mut usize {
        match self {
            Self::Shadow(index)
            | Self::Quad(index)
            | Self::Path(index)
            | Self::Underline(index)
            | Self::MonochromeSprite(index)
            | Self::PolychromeSprite(index)
            | Self::Surface(index)
            | Self::Scaled(index) => index,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Backdrop(index) => index,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[doc(hidden)]
pub enum PrimitiveRefKind {
    Shadow,
    Quad,
    Path,
    Underline,
    MonochromeSprite,
    PolychromeSprite,
    Surface,
    #[cfg(not(target_arch = "wasm32"))]
    Backdrop,
    Scaled,
}

fn sort_with_remap<T, K: Ord>(
    values: &mut Vec<T>,
    key: impl Fn(&T) -> K,
    paint_operations: &mut [PaintOperation],
    kind: PrimitiveRefKind,
) {
    if values.len() < 2 {
        return;
    }
    let mut order: Vec<usize> = (0..values.len()).collect();
    #[cfg(not(target_arch = "wasm32"))]
    order.sort_by_key(|&index| key(&values[index]));
    #[cfg(target_arch = "wasm32")]
    order.sort_unstable_by_key(|&index| key(&values[index]));

    let mut inverse = vec![0; values.len()];
    for (new_index, old_index) in order.iter().copied().enumerate() {
        inverse[old_index] = new_index;
    }
    let mut permutation = inverse.clone();
    for index in 0..values.len() {
        while permutation[index] != index {
            let next = permutation[index];
            values.swap(index, next);
            permutation.swap(index, next);
        }
    }
    for operation in paint_operations {
        if let PaintOperation::Primitive(reference) = operation
            && reference.kind() == kind
        {
            let index = reference.index_mut();
            *index = inverse[*index];
        }
    }
}

#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct PaintScale {
    pub center: Point<ScaledPixels>,
    pub factor: f32,
    /// Moves the scaled contents.
    pub shift: Point<ScaledPixels>,
    /// Multiplies the opacity of the contents.
    pub opacity: f32,
    pub clip: Bounds<ScaledPixels>,
}

impl PaintScale {
    fn point(self, point: Point<ScaledPixels>) -> Point<ScaledPixels> {
        self.center + self.shift + (point - self.center) * self.factor
    }

    fn fade(self, primitive: &mut Primitive) {
        if self.opacity >= 1.0 {
            return;
        }
        let opacity = self.opacity;
        match primitive {
            Primitive::Shadow(shadow) => shadow.color = shadow.color.opacity(opacity),
            Primitive::Quad(quad) => {
                quad.background = quad.background.opacity(opacity);
                quad.border_color = quad.border_color.opacity(opacity);
                quad.backdrop_filter[2] *= opacity;
            }
            Primitive::Path(path) => path.color = path.color.opacity(opacity),
            Primitive::Underline(line) => line.color = line.color.opacity(opacity),
            Primitive::MonochromeSprite(sprite) => {
                sprite.color = sprite.color.opacity(opacity);
                sprite.glyph_highlight_color = sprite.glyph_highlight_color.opacity(opacity);
            }
            Primitive::PolychromeSprite(sprite) => sprite.opacity *= opacity,
            Primitive::Surface(_) => {}
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => backdrop.opacity *= opacity,
        }
    }

    fn bounds(self, bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
        Bounds {
            origin: self.point(bounds.origin),
            size: bounds.size.map(|length| length * self.factor),
        }
    }

    fn mask(self, mask: &mut ContentMask<ScaledPixels>) {
        mask.bounds = self.bounds(mask.bounds).intersect(&self.clip);
    }

    fn apply(self, primitive: &mut Primitive) {
        if self.factor == 1.0 && self.shift == Point::default() {
            self.fade(primitive);
            let mask = primitive.content_mask_mut();
            mask.bounds = mask.bounds.intersect(&self.clip);
            return;
        }
        self.fade(primitive);
        let factor = self.factor;
        let (bounds, mask) = match primitive {
            Primitive::Shadow(shadow) => {
                shadow.blur_radius *= factor;
                shadow.corner_radii *= factor;
                {
                    shadow.interior = self.bounds(shadow.interior);
                    shadow.inset_hole = self.bounds(shadow.inset_hole);
                }
                (&mut shadow.bounds, &mut shadow.content_mask)
            }
            Primitive::Quad(quad) => {
                quad.corner_radii *= factor;
                quad.border_widths *= factor;
                {
                    quad.backdrop_filter[0] *= factor;
                }
                if quad.background.tag == crate::BackgroundTag::PatternSlash {
                    quad.background.gradient_angle_or_pattern_height *= factor;
                }
                (&mut quad.bounds, &mut quad.content_mask)
            }
            Primitive::Path(path) => {
                for vertex in &mut path.vertices {
                    vertex.xy_position = self.point(vertex.xy_position);
                }
                (&mut path.bounds, &mut path.content_mask)
            }
            Primitive::Underline(line) => {
                line.thickness *= factor;
                (&mut line.bounds, &mut line.content_mask)
            }
            Primitive::MonochromeSprite(sprite) => {
                let offset = self.center * (1.0 - factor) + self.shift;
                let scale = TransformationMatrix::unit()
                    .translate(offset)
                    .scale(Size::new(factor, factor));
                let inverse = TransformationMatrix::unit()
                    .scale(Size::new(1.0 / factor, 1.0 / factor))
                    .translate(offset * -1.0);
                sprite.transformation = scale.compose(sprite.transformation).compose(inverse);
                {
                    sprite.glyph_highlight_bounds = self.bounds(sprite.glyph_highlight_bounds);
                    sprite.glyph_highlight_offset *= factor;
                    sprite.glyph_edge_fade = self.edge_fade(sprite.glyph_edge_fade);
                }
                (&mut sprite.bounds, &mut sprite.content_mask)
            }
            Primitive::PolychromeSprite(sprite) => {
                sprite.corner_radii *= factor;
                {
                    sprite.glyph_edge_fade = self.edge_fade(sprite.glyph_edge_fade);
                }
                (&mut sprite.bounds, &mut sprite.content_mask)
            }
            Primitive::Surface(surface) => (&mut surface.bounds, &mut surface.content_mask),
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => {
                backdrop.corner_radii *= factor;
                backdrop.blur *= factor;
                (&mut backdrop.bounds, &mut backdrop.content_mask)
            }
        };
        *bounds = self.bounds(*bounds);
        self.mask(mask);
    }

    fn edge_fade(self, [left, right, start, end]: [f32; 4]) -> [f32; 4] {
        [
            self.point(Point::new(ScaledPixels(left), self.center.y))
                .x
                .0,
            self.point(Point::new(ScaledPixels(right), self.center.y))
                .x
                .0,
            start * self.factor,
            end * self.factor,
        ]
    }
}

/// One operation of a copied piece of a scene.
#[derive(Clone)]
#[doc(hidden)]
pub enum RecordedPaint {
    Primitive(Primitive),
    StartLayer(Bounds<ScaledPixels>),
    EndLayer,
    StartScale(PaintScale),
    EndScale,
}

#[derive(Clone)]
#[doc(hidden)]
pub enum Primitive {
    Shadow(Shadow),
    Quad(Quad),
    Path(Path<ScaledPixels>),
    Underline(Underline),
    MonochromeSprite(MonochromeSprite),
    PolychromeSprite(PolychromeSprite),
    Surface(PaintSurface),
    #[cfg(not(target_arch = "wasm32"))]
    Backdrop(Backdrop),
}

impl Primitive {
    pub fn bounds(&self) -> &Bounds<ScaledPixels> {
        match self {
            Primitive::Shadow(shadow) => &shadow.bounds,
            Primitive::Quad(quad) => &quad.bounds,
            Primitive::Path(path) => &path.bounds,
            Primitive::Underline(underline) => &underline.bounds,
            Primitive::MonochromeSprite(sprite) => &sprite.bounds,
            Primitive::PolychromeSprite(sprite) => &sprite.bounds,
            Primitive::Surface(surface) => &surface.bounds,
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => &backdrop.bounds,
        }
    }

    fn content_mask_mut(&mut self) -> &mut ContentMask<ScaledPixels> {
        match self {
            Primitive::Shadow(shadow) => &mut shadow.content_mask,
            Primitive::Quad(quad) => &mut quad.content_mask,
            Primitive::Path(path) => &mut path.content_mask,
            Primitive::Underline(underline) => &mut underline.content_mask,
            Primitive::MonochromeSprite(sprite) => &mut sprite.content_mask,
            Primitive::PolychromeSprite(sprite) => &mut sprite.content_mask,
            Primitive::Surface(surface) => &mut surface.content_mask,
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => &mut backdrop.content_mask,
        }
    }

    pub fn content_mask(&self) -> &ContentMask<ScaledPixels> {
        match self {
            Primitive::Shadow(shadow) => &shadow.content_mask,
            Primitive::Quad(quad) => &quad.content_mask,
            Primitive::Path(path) => &path.content_mask,
            Primitive::Underline(underline) => &underline.content_mask,
            Primitive::MonochromeSprite(sprite) => &sprite.content_mask,
            Primitive::PolychromeSprite(sprite) => &sprite.content_mask,
            Primitive::Surface(surface) => &surface.content_mask,
            #[cfg(not(target_arch = "wasm32"))]
            Primitive::Backdrop(backdrop) => &backdrop.content_mask,
        }
    }
}

#[cfg_attr(
    all(
        any(target_os = "linux", target_os = "freebsd"),
        not(any(feature = "x11", feature = "wayland"))
    ),
    allow(dead_code)
)]
struct BatchIterator<'a> {
    shadows: &'a [Shadow],
    shadows_start: usize,
    shadows_iter: Peekable<slice::Iter<'a, Shadow>>,
    quads: &'a [Quad],
    quads_start: usize,
    quads_iter: Peekable<slice::Iter<'a, Quad>>,
    paths: &'a [Path<ScaledPixels>],
    paths_start: usize,
    paths_iter: Peekable<slice::Iter<'a, Path<ScaledPixels>>>,
    underlines: &'a [Underline],
    underlines_start: usize,
    underlines_iter: Peekable<slice::Iter<'a, Underline>>,
    monochrome_sprites: &'a [MonochromeSprite],
    monochrome_sprites_start: usize,
    monochrome_sprites_iter: Peekable<slice::Iter<'a, MonochromeSprite>>,
    polychrome_sprites: &'a [PolychromeSprite],
    polychrome_sprites_start: usize,
    polychrome_sprites_iter: Peekable<slice::Iter<'a, PolychromeSprite>>,
    surfaces: &'a [PaintSurface],
    surfaces_start: usize,
    surfaces_iter: Peekable<slice::Iter<'a, PaintSurface>>,
}

impl<'a> Iterator for BatchIterator<'a> {
    type Item = PrimitiveBatch<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut orders_and_kinds = [
            (
                self.shadows_iter.peek().map(|s| s.order),
                PrimitiveKind::Shadow,
            ),
            (self.quads_iter.peek().map(|q| q.order), PrimitiveKind::Quad),
            (self.paths_iter.peek().map(|q| q.order), PrimitiveKind::Path),
            (
                self.underlines_iter.peek().map(|u| u.order),
                PrimitiveKind::Underline,
            ),
            (
                self.monochrome_sprites_iter.peek().map(|s| s.order),
                PrimitiveKind::MonochromeSprite,
            ),
            (
                self.polychrome_sprites_iter.peek().map(|s| s.order),
                PrimitiveKind::PolychromeSprite,
            ),
            (
                self.surfaces_iter.peek().map(|s| s.order),
                PrimitiveKind::Surface,
            ),
        ];
        orders_and_kinds.sort_by_key(|(order, kind)| (order.unwrap_or(u32::MAX), *kind));

        let first = orders_and_kinds[0];
        let second = orders_and_kinds[1];
        let (batch_kind, max_order_and_kind) = if first.0.is_some() {
            (first.1, (second.0.unwrap_or(u32::MAX), second.1))
        } else {
            return None;
        };

        match batch_kind {
            PrimitiveKind::Shadow => {
                let shadows_start = self.shadows_start;
                let mut shadows_end = shadows_start + 1;
                self.shadows_iter.next();
                while self
                    .shadows_iter
                    .next_if(|shadow| (shadow.order, batch_kind) < max_order_and_kind)
                    .is_some()
                {
                    shadows_end += 1;
                }
                self.shadows_start = shadows_end;
                Some(PrimitiveBatch::Shadows(
                    &self.shadows[shadows_start..shadows_end],
                ))
            }
            PrimitiveKind::Quad => {
                let quads_start = self.quads_start;
                let mut quads_end = quads_start + 1;
                self.quads_iter.next();
                while self
                    .quads_iter
                    .next_if(|quad| (quad.order, batch_kind) < max_order_and_kind)
                    .is_some()
                {
                    quads_end += 1;
                }
                self.quads_start = quads_end;
                Some(PrimitiveBatch::Quads(&self.quads[quads_start..quads_end]))
            }
            PrimitiveKind::Path => {
                let paths_start = self.paths_start;
                let mut paths_end = paths_start + 1;
                self.paths_iter.next();
                while self
                    .paths_iter
                    .next_if(|path| (path.order, batch_kind) < max_order_and_kind)
                    .is_some()
                {
                    paths_end += 1;
                }
                self.paths_start = paths_end;
                Some(PrimitiveBatch::Paths(&self.paths[paths_start..paths_end]))
            }
            PrimitiveKind::Underline => {
                let underlines_start = self.underlines_start;
                let mut underlines_end = underlines_start + 1;
                self.underlines_iter.next();
                while self
                    .underlines_iter
                    .next_if(|underline| (underline.order, batch_kind) < max_order_and_kind)
                    .is_some()
                {
                    underlines_end += 1;
                }
                self.underlines_start = underlines_end;
                Some(PrimitiveBatch::Underlines(
                    &self.underlines[underlines_start..underlines_end],
                ))
            }
            PrimitiveKind::MonochromeSprite => {
                let texture_id = self.monochrome_sprites_iter.peek().unwrap().tile.texture_id;
                let sprites_start = self.monochrome_sprites_start;
                let mut sprites_end = sprites_start + 1;
                self.monochrome_sprites_iter.next();
                while self
                    .monochrome_sprites_iter
                    .next_if(|sprite| {
                        (sprite.order, batch_kind) < max_order_and_kind
                            && sprite.tile.texture_id == texture_id
                    })
                    .is_some()
                {
                    sprites_end += 1;
                }
                self.monochrome_sprites_start = sprites_end;
                Some(PrimitiveBatch::MonochromeSprites {
                    texture_id,
                    sprites: &self.monochrome_sprites[sprites_start..sprites_end],
                })
            }
            PrimitiveKind::PolychromeSprite => {
                let texture_id = self.polychrome_sprites_iter.peek().unwrap().tile.texture_id;
                let sprites_start = self.polychrome_sprites_start;
                let mut sprites_end = self.polychrome_sprites_start + 1;
                self.polychrome_sprites_iter.next();
                while self
                    .polychrome_sprites_iter
                    .next_if(|sprite| {
                        (sprite.order, batch_kind) < max_order_and_kind
                            && sprite.tile.texture_id == texture_id
                    })
                    .is_some()
                {
                    sprites_end += 1;
                }
                self.polychrome_sprites_start = sprites_end;
                Some(PrimitiveBatch::PolychromeSprites {
                    texture_id,
                    sprites: &self.polychrome_sprites[sprites_start..sprites_end],
                })
            }
            PrimitiveKind::Surface => {
                let surfaces_start = self.surfaces_start;
                let mut surfaces_end = surfaces_start + 1;
                self.surfaces_iter.next();
                while self
                    .surfaces_iter
                    .next_if(|surface| (surface.order, batch_kind) < max_order_and_kind)
                    .is_some()
                {
                    surfaces_end += 1;
                }
                self.surfaces_start = surfaces_end;
                Some(PrimitiveBatch::Surfaces(
                    &self.surfaces[surfaces_start..surfaces_end],
                ))
            }
        }
    }
}

#[derive(Debug)]
#[cfg_attr(
    all(
        any(target_os = "linux", target_os = "freebsd"),
        not(any(feature = "x11", feature = "wayland"))
    ),
    allow(dead_code)
)]
#[doc(hidden)]
pub enum PrimitiveBatch<'a> {
    Shadows(&'a [Shadow]),
    Quads(&'a [Quad]),
    Paths(&'a [Path<ScaledPixels>]),
    Underlines(&'a [Underline]),
    MonochromeSprites {
        texture_id: AtlasTextureId,
        sprites: &'a [MonochromeSprite],
    },
    PolychromeSprites {
        texture_id: AtlasTextureId,
        sprites: &'a [PolychromeSprite],
    },
    Surfaces(&'a [PaintSurface]),
}

#[derive(Default, Debug, Clone)]
#[repr(C)]
#[doc(hidden)]
pub struct Quad {
    pub order: DrawOrder,
    pub border_style: BorderStyle,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub background: Background,
    pub border_color: Hsla,
    pub corner_radii: Corners<ScaledPixels>,
    pub border_widths: Edges<ScaledPixels>,
    pub smooth_corners: u32,
    pub backdrop_filter: [f32; 3],
}

impl From<Quad> for Primitive {
    fn from(quad: Quad) -> Self {
        Primitive::Quad(quad)
    }
}

#[derive(Debug, Clone)]
#[repr(C)]
#[doc(hidden)]
pub struct Underline {
    pub order: DrawOrder,
    pub pad: u32, // align to 8 bytes
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub color: Hsla,
    pub thickness: ScaledPixels,
    pub wavy: u32,
}

impl From<Underline> for Primitive {
    fn from(underline: Underline) -> Self {
        Primitive::Underline(underline)
    }
}

#[derive(Debug, Clone)]
#[repr(C)]
#[doc(hidden)]
pub struct Shadow {
    pub order: DrawOrder,
    pub blur_radius: ScaledPixels,
    pub bounds: Bounds<ScaledPixels>,
    pub corner_radii: Corners<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub color: Hsla,
    pub smooth_corners: u32,
    pub interior: Bounds<ScaledPixels>,
    pub inset_hole: Bounds<ScaledPixels>,
    pub inset: u32,
}

impl From<Shadow> for Primitive {
    fn from(shadow: Shadow) -> Self {
        Primitive::Shadow(shadow)
    }
}

/// The style of a border.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[repr(C)]
pub enum BorderStyle {
    /// A solid border.
    #[default]
    Solid = 0,
    /// A dashed border.
    Dashed = 1,
}

/// A data type representing a 2 dimensional transformation that can be applied to an element.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct TransformationMatrix {
    /// 2x2 matrix containing rotation and scale,
    /// stored row-major
    pub rotation_scale: [[f32; 2]; 2],
    /// translation vector
    pub translation: [f32; 2],
}

impl Eq for TransformationMatrix {}

impl TransformationMatrix {
    /// The unit matrix, has no effect.
    pub fn unit() -> Self {
        Self {
            rotation_scale: [[1.0, 0.0], [0.0, 1.0]],
            translation: [0.0, 0.0],
        }
    }

    /// Move the origin by a given point
    pub fn translate(mut self, point: Point<ScaledPixels>) -> Self {
        self.compose(Self {
            rotation_scale: [[1.0, 0.0], [0.0, 1.0]],
            translation: [point.x.0, point.y.0],
        })
    }

    /// Clockwise rotation in radians around the origin
    pub fn rotate(self, angle: Radians) -> Self {
        self.compose(Self {
            rotation_scale: [
                [angle.0.cos(), -angle.0.sin()],
                [angle.0.sin(), angle.0.cos()],
            ],
            translation: [0.0, 0.0],
        })
    }

    /// Scale around the origin
    pub fn scale(self, size: Size<f32>) -> Self {
        self.compose(Self {
            rotation_scale: [[size.width, 0.0], [0.0, size.height]],
            translation: [0.0, 0.0],
        })
    }

    /// Perform matrix multiplication with another transformation
    /// to produce a new transformation that is the result of
    /// applying both transformations: first, `other`, then `self`.
    #[inline]
    pub fn compose(self, other: TransformationMatrix) -> TransformationMatrix {
        if other == Self::unit() {
            return self;
        }
        // Perform matrix multiplication
        TransformationMatrix {
            rotation_scale: [
                [
                    self.rotation_scale[0][0] * other.rotation_scale[0][0]
                        + self.rotation_scale[0][1] * other.rotation_scale[1][0],
                    self.rotation_scale[0][0] * other.rotation_scale[0][1]
                        + self.rotation_scale[0][1] * other.rotation_scale[1][1],
                ],
                [
                    self.rotation_scale[1][0] * other.rotation_scale[0][0]
                        + self.rotation_scale[1][1] * other.rotation_scale[1][0],
                    self.rotation_scale[1][0] * other.rotation_scale[0][1]
                        + self.rotation_scale[1][1] * other.rotation_scale[1][1],
                ],
            ],
            translation: [
                self.translation[0]
                    + self.rotation_scale[0][0] * other.translation[0]
                    + self.rotation_scale[0][1] * other.translation[1],
                self.translation[1]
                    + self.rotation_scale[1][0] * other.translation[0]
                    + self.rotation_scale[1][1] * other.translation[1],
            ],
        }
    }

    /// Apply transformation to a point, mainly useful for debugging
    pub fn apply(&self, point: Point<Pixels>) -> Point<Pixels> {
        let input = [point.x.0, point.y.0];
        let mut output = self.translation;
        for (i, output_cell) in output.iter_mut().enumerate() {
            for (k, input_cell) in input.iter().enumerate() {
                *output_cell += self.rotation_scale[i][k] * *input_cell;
            }
        }
        Point::new(output[0].into(), output[1].into())
    }
}

impl Default for TransformationMatrix {
    fn default() -> Self {
        Self::unit()
    }
}

#[derive(Clone, Debug)]
#[repr(C)]
#[doc(hidden)]
pub struct MonochromeSprite {
    pub order: DrawOrder,
    pub pad: u32, // align to 8 bytes
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub color: Hsla,
    pub tile: AtlasTile,
    pub transformation: TransformationMatrix,
    pub glyph_highlight_bounds: Bounds<ScaledPixels>,
    pub glyph_highlight_color: Hsla,
    pub glyph_highlight_offset: f32,
    pub glyph_edge_fade: [f32; 4],
}

impl From<MonochromeSprite> for Primitive {
    fn from(sprite: MonochromeSprite) -> Self {
        Primitive::MonochromeSprite(sprite)
    }
}

#[derive(Clone, Debug)]
#[repr(C)]
#[doc(hidden)]
pub struct PolychromeSprite {
    pub order: DrawOrder,
    pub pad: u32, // align to 8 bytes
    pub grayscale: bool,
    pub opacity: f32,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub corner_radii: Corners<ScaledPixels>,
    pub tile: AtlasTile,
    pub glyph_edge_fade: [f32; 4],
}

impl From<PolychromeSprite> for Primitive {
    fn from(sprite: PolychromeSprite) -> Self {
        Primitive::PolychromeSprite(sprite)
    }
}

#[derive(Clone, Debug)]
#[doc(hidden)]
pub struct PaintSurface {
    pub order: DrawOrder,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    #[cfg(target_os = "macos")]
    pub image_buffer: core_video::pixel_buffer::CVPixelBuffer,
}

/// A CSS-style backdrop filter: what is already drawn under `bounds`,
/// blurred by `blur` device pixels and saturated by `saturation`, composited
/// at `opacity` inside the rounded rectangle.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default)]
#[doc(hidden)]
pub struct Backdrop {
    pub order: DrawOrder,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub corner_radii: Corners<ScaledPixels>,
    pub blur: f32,
    pub saturation: f32,
    pub opacity: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl From<Backdrop> for Primitive {
    fn from(backdrop: Backdrop) -> Self {
        Primitive::Backdrop(backdrop)
    }
}

impl From<PaintSurface> for Primitive {
    fn from(surface: PaintSurface) -> Self {
        Primitive::Surface(surface)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[doc(hidden)]
pub struct PathId(pub usize);

/// A line made up of a series of vertices and control points.
#[derive(Clone, Debug)]
pub struct Path<P: Clone + Debug + Default + PartialEq> {
    #[doc(hidden)]
    pub id: PathId,
    #[doc(hidden)]
    pub order: DrawOrder,
    #[doc(hidden)]
    pub bounds: Bounds<P>,
    #[doc(hidden)]
    pub content_mask: ContentMask<P>,
    #[doc(hidden)]
    pub vertices: Vec<PathVertex<P>>,
    #[doc(hidden)]
    pub color: Background,
    start: Point<P>,
    current: Point<P>,
    contour_count: usize,
}

impl Path<Pixels> {
    /// Create a new path with the given starting point.
    pub fn new(start: Point<Pixels>) -> Self {
        Self {
            id: PathId(0),
            order: DrawOrder::default(),
            vertices: Vec::new(),
            start,
            current: start,
            bounds: Bounds {
                origin: start,
                size: Default::default(),
            },
            content_mask: Default::default(),
            color: Default::default(),
            contour_count: 0,
        }
    }

    /// Scale this path by the given factor.
    pub fn scale(&self, factor: f32) -> Path<ScaledPixels> {
        Path {
            id: self.id,
            order: self.order,
            bounds: self.bounds.scale(factor),
            content_mask: self.content_mask.scale(factor),
            vertices: self
                .vertices
                .iter()
                .map(|vertex| vertex.scale(factor))
                .collect(),
            start: self.start.map(|start| start.scale(factor)),
            current: self.current.scale(factor),
            contour_count: self.contour_count,
            color: self.color,
        }
    }

    /// Move the start, current point to the given point.
    pub fn move_to(&mut self, to: Point<Pixels>) {
        self.contour_count += 1;
        self.start = to;
        self.current = to;
    }

    /// Draw a straight line from the current point to the given point.
    pub fn line_to(&mut self, to: Point<Pixels>) {
        self.contour_count += 1;
        if self.contour_count > 1 {
            self.push_triangle(
                (self.start, self.current, to),
                (point(0., 1.), point(0., 1.), point(0., 1.)),
            );
        }
        self.current = to;
    }

    /// Draw a curve from the current point to the given point, using the given control point.
    pub fn curve_to(&mut self, to: Point<Pixels>, ctrl: Point<Pixels>) {
        self.contour_count += 1;
        if self.contour_count > 1 {
            self.push_triangle(
                (self.start, self.current, to),
                (point(0., 1.), point(0., 1.), point(0., 1.)),
            );
        }

        self.push_triangle(
            (self.current, ctrl, to),
            (point(0., 0.), point(0.5, 0.), point(1., 1.)),
        );
        self.current = to;
    }

    /// Push a triangle to the Path.
    pub fn push_triangle(
        &mut self,
        xy: (Point<Pixels>, Point<Pixels>, Point<Pixels>),
        st: (Point<f32>, Point<f32>, Point<f32>),
    ) {
        self.bounds = self
            .bounds
            .union(&Bounds {
                origin: xy.0,
                size: Default::default(),
            })
            .union(&Bounds {
                origin: xy.1,
                size: Default::default(),
            })
            .union(&Bounds {
                origin: xy.2,
                size: Default::default(),
            });

        self.vertices.push(PathVertex {
            xy_position: xy.0,
            st_position: st.0,
            content_mask: Default::default(),
        });
        self.vertices.push(PathVertex {
            xy_position: xy.1,
            st_position: st.1,
            content_mask: Default::default(),
        });
        self.vertices.push(PathVertex {
            xy_position: xy.2,
            st_position: st.2,
            content_mask: Default::default(),
        });
    }
}

impl<T> Path<T>
where
    T: Clone + Debug + Default + PartialEq + PartialOrd + Add<T, Output = T> + Sub<Output = T>,
{
    #[allow(unused)]
    #[doc(hidden)]
    pub fn clipped_bounds(&self) -> Bounds<T> {
        self.bounds.intersect(&self.content_mask.bounds)
    }
}

impl From<Path<ScaledPixels>> for Primitive {
    fn from(path: Path<ScaledPixels>) -> Self {
        Primitive::Path(path)
    }
}

#[derive(Clone, Debug)]
#[repr(C)]
#[doc(hidden)]
pub struct PathVertex<P: Clone + Debug + Default + PartialEq> {
    pub xy_position: Point<P>,
    pub st_position: Point<f32>,
    pub content_mask: ContentMask<P>,
}

impl PathVertex<Pixels> {
    pub fn scale(&self, factor: f32) -> PathVertex<ScaledPixels> {
        PathVertex {
            xy_position: self.xy_position.scale(factor),
            st_position: self.st_position,
            content_mask: self.content_mask.scale(factor),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{px, size};

    #[test]
    fn paint_scale_replays_once_and_leaves_following_paint_unchanged() {
        let bounds = Bounds {
            origin: point(px(20.0), px(20.0)),
            size: size(px(40.0), px(20.0)),
        }
        .scale(1.0);
        let mut scene = Scene::default();
        scene.push_paint_scale(PaintScale {
            center: bounds.center(),
            factor: 0.5,
            shift: Point::default(),
            opacity: 1.0,
            clip: bounds,
        });
        let quad = Quad {
            bounds,
            content_mask: ContentMask { bounds },
            border_widths: Edges::all(px(2.0).scale(1.0)),
            ..Quad::default()
        };
        scene.insert_primitive(quad.clone());
        scene.pop_paint_scale();
        scene.insert_primitive(quad);

        let mut replay = Scene::default();
        replay.replay(0..scene.len(), &scene);

        let scaled = Bounds {
            origin: point(px(30.0), px(25.0)),
            size: size(px(20.0), px(10.0)),
        }
        .scale(1.0);
        for frame in [&scene, &replay] {
            assert_eq!(frame.quads[0].bounds, scaled);
            assert_eq!(frame.quads[0].content_mask.bounds, scaled);
            assert_eq!(frame.quads[0].border_widths, Edges::all(px(1.0).scale(1.0)));
            assert_eq!(frame.quads[1].bounds, bounds);
        }
    }
}
