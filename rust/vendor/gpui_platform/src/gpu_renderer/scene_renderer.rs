//! Scene drawing for [`super::GpuRenderer`] on `wgpu`, batch for batch.
//!
//! The frame is drawn into an intermediate texture, because backdrop filters
//! read back what is under them, then copied to the surface. Paths and
//! backdrop filters end the frame's render pass, draw offscreen, and resume it.

use super::atlas::{PendingUpload, TextureSpec, WebAtlas};
use super::glyph_upload::GlyphUpload;
use super::shared_buffers::SharedBuffers;
use crate::{
    AtlasTextureId, AtlasTextureKind, Background, Bounds, ContentMask, DevicePixels, Hsla,
    LinearColorStop, MonochromeSprite, Path, Point, PolychromeSprite, PrimitiveBatch, Quad,
    ScaledPixels, Scene, Shadow, Size, TransformationMatrix, Underline,
};
use std::mem::{offset_of, size_of};
use wgpu::util::DeviceExt as _;

/// Format of the intermediate frame and of the offscreen targets.
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Path MSAA sample count, as in the WebGL2 renderer.
const PATH_SAMPLE_COUNT: u32 = 4;
/// Size of the shader's `Globals` uniform.
const GLOBALS_SIZE: usize = 32;
/// Path coverage targets grow in steps of this many device pixels, so a
/// moving path does not reallocate them every frame.
const PATH_TARGET_STEP: i32 = 256;
/// Most device pixels of height that the paths of a frame share before the
/// next ones start over in the coverage targets.
const PATH_GROUP_HEIGHT: f32 = 2048.;
/// Drawn frames without a path, or without a backdrop filter, after which
/// the path targets, or the frame target, are freed.
const IDLE_TARGET_FRAMES: u32 = 10;
/// Drawn frames in a row that a path target, or the instance buffer, may stay
/// over twice (path target area) or four times (buffer bytes) what the frame
/// needs before it is reallocated at the needed size.
const OVERSIZED_FRAMES: u32 = 60;
/// Instance buffers at or below this size are never shrunk.
const INSTANCE_SHRINK_FLOOR: u64 = 1 << 20;
/// The longest side of a backdrop capture, in texels.
const MAX_BACKDROP_SIDE: i32 = 1024;
/// Size of the shader's `Backdrop` uniform.
const BACKDROP_UNIFORM_SIZE: usize = 112;

/// The shader's `Globals`: the target's viewport and the size of the path
/// coverage texture.
fn globals_bytes(viewport: [f32; 2], coverage: [f32; 2]) -> [u8; GLOBALS_SIZE] {
    let words = viewport
        .into_iter()
        .chain([0.; 2])
        .chain(coverage)
        .chain([0.; 2]);
    let mut bytes = [0; GLOBALS_SIZE];
    for (chunk, word) in bytes.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&word.to_ne_bytes());
    }
    bytes
}

/// Smallest rect of whole device pixels that contains `bounds`.
fn pixel_bounds(bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
    let left = bounds.origin.x.0.floor();
    let top = bounds.origin.y.0.floor();
    Bounds {
        origin: crate::point(ScaledPixels(left), ScaledPixels(top)),
        size: crate::size(
            ScaledPixels((bounds.origin.x.0 + bounds.size.width.0).ceil() - left),
            ScaledPixels((bounds.origin.y.0 + bounds.size.height.0).ceil() - top),
        ),
    }
}

/// One vertex of the path rasterization pass.
#[derive(Clone, Copy)]
#[repr(C)]
struct PathRasterizationVertex {
    xy_position: [f32; 2],
    st_position: [f32; 2],
    color: Background,
    bounds: Bounds<ScaledPixels>,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct PathSprite {
    bounds: Bounds<ScaledPixels>,
    /// Where the sprite's top-left corner lies in the coverage target.
    slot: Point<ScaledPixels>,
}

/// Paths in one batch from which they share one sprite: finding the paths that
/// overlap takes time quadratic in their number.
const MANY_PATHS: usize = 256;

/// Give every sprite a slot of its own in the coverage target, in rows from
/// the tallest to the smallest, and return the size that holds them all.
fn pack(sprites: &mut [PathSprite]) -> [f32; 2] {
    let side = |sprite: &PathSprite| (sprite.bounds.size.width.0, sprite.bounds.size.height.0);
    sprites.sort_unstable_by(|a, b| side(b).1.total_cmp(&side(a).1));
    let area: f32 = sprites.iter().map(|sprite| side(sprite).0 * side(sprite).1).sum();
    let row = sprites.iter().map(|sprite| side(sprite).0).fold(area.sqrt().ceil(), f32::max);
    let (mut x, mut y, mut tallest, mut widest) = (0., 0., 0., 0f32);
    for sprite in sprites {
        let (width, height) = side(sprite);
        if x + width > row {
            (x, y, tallest) = (0., y + tallest, 0.);
        }
        sprite.slot = crate::point(ScaledPixels(x), ScaledPixels(y));
        x += width;
        tallest = height.max(tallest);
        widest = widest.max(x);
    }
    [widest, y + tallest]
}

fn as_bytes<T>(items: &[T]) -> &[u8] {
    // SAFETY: only `#[repr(C)]` scene primitives built from 4-byte fields
    // (plus `PolychromeSprite`'s explicitly padded bool) are passed here.
    unsafe { std::slice::from_raw_parts(items.as_ptr().cast::<u8>(), std::mem::size_of_val(items)) }
}

fn texture_bytes(texture: &wgpu::Texture) -> usize {
    let block = texture.format().block_copy_size(None).unwrap_or(4) as usize;
    (0..texture.mip_level_count())
        .map(|level| {
            let side = |length: u32| (length >> level).max(1) as usize;
            side(texture.width()) * side(texture.height())
        })
        .sum::<usize>()
        * block
        * texture.sample_count() as usize
}

/// GPU memory held by the scene renderer, split by owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct MemoryStats {
    pub atlas_monochrome_bytes: usize,
    pub atlas_polychrome_bytes: usize,
    pub frame_target_bytes: usize,
    pub path_msaa_bytes: usize,
    pub path_resolve_bytes: usize,
    pub backdrop_capture_bytes: usize,
    pub backdrop_blur_bytes: usize,
    pub instance_buffer_bytes: usize,
    pub uniform_buffer_bytes: usize,
    pub scratch_capacity_bytes: usize,
    pub atlas_textures: [usize; 2],
    pub atlas_tiles: usize,
    pub atlas_evicted_tiles: u64,
}

impl MemoryStats {
    pub fn gpu_bytes(&self) -> usize {
        self.atlas_monochrome_bytes
            + self.atlas_polychrome_bytes
            + self.frame_target_bytes
            + self.path_msaa_bytes
            + self.path_resolve_bytes
            + self.backdrop_capture_bytes
            + self.backdrop_blur_bytes
            + self.instance_buffer_bytes
            + self.uniform_buffer_bytes
    }
}

/// Vertex attributes at consecutive shader locations.
fn attributes(list: &[(wgpu::VertexFormat, usize)]) -> Vec<wgpu::VertexAttribute> {
    list.iter()
        .enumerate()
        .map(|(location, &(format, offset))| wgpu::VertexAttribute {
            format,
            offset: offset as u64,
            shader_location: location as u32,
        })
        .collect()
}

/// Attributes for a `Background` that starts at `base` within its struct.
fn background_attributes(base: usize) -> [(wgpu::VertexFormat, usize); 7] {
    use wgpu::VertexFormat::{Float32, Float32x4, Uint32x2};
    let stop =
        |index: usize| base + offset_of!(Background, colors) + index * size_of::<LinearColorStop>();
    [
        (Uint32x2, base + offset_of!(Background, tag)),
        (Float32x4, base + offset_of!(Background, solid)),
        (
            Float32,
            base + offset_of!(Background, gradient_angle_or_pattern_height),
        ),
        (Float32x4, stop(0) + offset_of!(LinearColorStop, color)),
        (Float32, stop(0) + offset_of!(LinearColorStop, percentage)),
        (Float32x4, stop(1) + offset_of!(LinearColorStop, color)),
        (Float32, stop(1) + offset_of!(LinearColorStop, percentage)),
    ]
}

const NORMAL_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::SrcAlpha,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

const PREMULTIPLIED_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

/// Paths composite premultiplied color and add coverage.
const PATH_COMPOSITE_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

struct Pipelines {
    quads: wgpu::RenderPipeline,
    shadows: wgpu::RenderPipeline,
    underlines: wgpu::RenderPipeline,
    mono_sprites: wgpu::RenderPipeline,
    simple_mono_sprites: wgpu::RenderPipeline,
    poly_sprites: wgpu::RenderPipeline,
    path_rasterization: wgpu::RenderPipeline,
    paths: wgpu::RenderPipeline,
    backdrop_copy: wgpu::RenderPipeline,
    backdrop_reduce: wgpu::RenderPipeline,
    backdrop_blur: wgpu::RenderPipeline,
    backdrop_composite: wgpu::RenderPipeline,
    /// Draws a level of a picture's texture from the one above it.
    picture_mip: wgpu::RenderPipeline,
    present: wgpu::RenderPipeline,
}

struct Layouts {
    globals: wgpu::BindGroupLayout,
    texture: wgpu::BindGroupLayout,
    backdrop: wgpu::BindGroupLayout,
}

struct Samplers {
    /// Atlas sprites: linear, clamped.
    linear: wgpu::Sampler,
    /// Path coverage and the final copy: nearest, clamped.
    nearest: wgpu::Sampler,
    /// Backdrop captures: linear, mirrored at the edges like a CSS backdrop.
    mirror: wgpu::Sampler,
    /// Pictures with a texture of their own: linear between mip levels too.
    picture: wgpu::Sampler,
}

struct PathTargets {
    size: Size<DevicePixels>,
    msaa: Option<wgpu::TextureView>,
    resolve: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// The mip levels that take a capture down to `level`, each from the one
/// before it and at most four times smaller.
fn reductions(level: i32) -> impl Iterator<Item = i32> {
    (0..level).step_by(2).map(move |from| (from + 2).min(level))
}

/// A backdrop capture with its mip chain, and the two targets of the size of
/// its smallest level that a blur alternates between.
struct BackdropTargets {
    capture_size: [i32; 2],
    blur_size: [i32; 2],
    level: i32,
    capture: wgpu::Texture,
    blur: Option<[wgpu::Texture; 2]>,
    used: bool,
}

/// What the frame draws, in order. Instance data lives in `instances` at
/// `offset`. A backdrop leaves the main render pass, which a phone's GPU pays
/// for with the whole frame, written to memory and read again.
enum Op {
    Draw {
        kind: DrawKind,
        offset: u64,
        bytes: u64,
        instances: u32,
    },
    Paths {
        vertex_offset: u64,
        vertex_bytes: u64,
        vertices: u32,
        sprite_offset: u64,
        sprite_bytes: u64,
        sprites: u32,
        /// Batches of one group have places of their own in the coverage
        /// targets, so one pass draws the coverage of them all.
        group: u32,
    },
    Backdrop {
        targets: usize,
        /// First of this backdrop's uniform records: the copy, one per
        /// reduction, the two blur passes, then the composite.
        uniforms: u32,
        blurred: bool,
        copy: bool,
        copy_origin: [u32; 2],
        copy_size: [u32; 2],
    },
}

#[derive(Clone, Copy)]
enum DrawKind {
    Quads,
    Shadows,
    Underlines,
    MonoSprites(AtlasTextureId),
    SimpleMonoSprites(AtlasTextureId),
    PolySprites(AtlasTextureId),
}

#[derive(Clone)]
#[repr(C)]
struct SimpleMonochromeSprite {
    bounds: Bounds<ScaledPixels>,
    content_mask: ContentMask<ScaledPixels>,
    color: Hsla,
    tile_bounds: Bounds<DevicePixels>,
}

impl SimpleMonochromeSprite {
    fn new(sprite: &MonochromeSprite) -> Self {
        Self {
            bounds: sprite.bounds,
            content_mask: sprite.content_mask.clone(),
            color: sprite.color,
            tile_bounds: sprite.tile.bounds,
        }
    }
}

fn simple_mono_sprite(sprite: &MonochromeSprite) -> bool {
    sprite.transformation == TransformationMatrix::unit()
        && sprite.glyph_highlight_color.a <= 0.0
        && sprite.glyph_edge_fade == [0.; 4]
}

pub(super) struct SceneRenderer {
    pipelines: Pipelines,
    layouts: Layouts,
    samplers: Samplers,
    globals: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    /// `Globals` for the path coverage pass: its viewport is the coverage
    /// target.
    path_globals: wgpu::Buffer,
    path_globals_bind_group: wgpu::BindGroup,
    /// Size that holds the packed sprites of each of this frame's path
    /// batches, in device pixels.
    path_extent: Option<[f32; 2]>,
    /// The group that the next path batch joins, and the height it has filled.
    path_group: (u32, f32),
    /// Drawn frames since the last one with a path.
    frames_without_paths: u32,
    /// Drawn frames in a row whose paths needed under half the path target.
    oversized_path_frames: u32,
    /// Drawn frames in a row whose instances needed under a quarter of the
    /// instance buffer.
    oversized_instance_frames: u32,
    /// Format of the surface, and of `frame`.
    surface_format: wgpu::TextureFormat,
    /// Drawn frames since the last one with a backdrop filter.
    frames_without_backdrops: u32,
    /// `None` in the place of a picture that is gone.
    atlas_textures: [Vec<Option<(wgpu::Texture, wgpu::BindGroup)>>; 2],
    texture_limit: u32,
    dropped_textures: Vec<AtlasTextureId>,
    frame: Option<(
        Size<DevicePixels>,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::BindGroup,
    )>,
    path_targets: Option<PathTargets>,
    path_samples: u32,
    /// The longest side a texture can have.
    max_side: u32,
    backdrop_targets: Vec<BackdropTargets>,
    instance_buffer: Option<wgpu::Buffer>,
    /// The instance buffers, where the device shares memory with the CPU.
    shared: Option<SharedBuffers>,
    /// Writes glyphs into the atlas, where `shared` exists.
    glyph_upload: Option<GlyphUpload>,
    /// What the globals buffers hold: the viewport and the coverage size.
    written_globals: Option<([f32; 2], [f32; 2])>,
    written_coverage: Option<[f32; 2]>,
    backdrop_buffer: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    /// The bound buffer stays unmapped until different bytes replace it.
    backdrop_shared: Option<SharedBuffers>,
    written_backdrop_uniforms: Vec<u8>,
    uniform_stride: usize,
    instances: Vec<u8>,
    backdrop_uniforms: Vec<u8>,
    #[cfg(all(test, target_os = "macos"))]
    backdrop_writes: u32,
    ops: Vec<Op>,
    pending_textures: Vec<TextureSpec>,
    pending_uploads: Vec<PendingUpload>,
    path_vertices: Vec<PathRasterizationVertex>,
    path_sprites: Vec<PathSprite>,
    simple_sprites: Vec<SimpleMonochromeSprite>,
    /// Op kinds drawn so far, each logged once so A/B runs show which
    /// pipelines a scenario exercised.
    seen: collections::HashSet<String>,
    /// Frames drawn, and draw calls issued for the latest one.
    frames: u64,
    draw_calls: std::cell::Cell<u32>,
}

impl SceneRenderer {
    pub(super) fn new(
        device: &wgpu::Device,
        adapter: &wgpu::Adapter,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gpui shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let visible = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let uniform_entry = |dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: visible,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let layouts = Layouts {
            globals: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("globals"),
                entries: &[uniform_entry(false)],
            }),
            texture: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("texture"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: visible,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: visible,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            }),
            backdrop: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("backdrop"),
                entries: &[uniform_entry(true)],
            }),
        };
        let layout = |groups: &[&wgpu::BindGroupLayout]| {
            let groups: Vec<Option<&wgpu::BindGroupLayout>> =
                groups.iter().copied().map(Some).collect();
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            })
        };
        let plain_layout = layout(&[&layouts.globals]);
        let texture_layout = layout(&[&layouts.globals, &layouts.texture]);
        let backdrop_layout = layout(&[&layouts.globals, &layouts.texture, &layouts.backdrop]);

        let path_samples = if adapter
            .get_texture_format_features(TARGET_FORMAT)
            .flags
            .sample_count_supported(PATH_SAMPLE_COUNT)
        {
            PATH_SAMPLE_COUNT
        } else {
            1
        };

        struct Spec<'a> {
            name: &'a str,
            /// Vertex entry point when it is not `vs_{name}`.
            vertex: Option<&'a str>,
            layout: &'a wgpu::PipelineLayout,
            stride: usize,
            step_mode: wgpu::VertexStepMode,
            attributes: Vec<wgpu::VertexAttribute>,
            topology: wgpu::PrimitiveTopology,
            format: wgpu::TextureFormat,
            blend: Option<wgpu::BlendState>,
            samples: u32,
        }
        let pipeline = |spec: Spec| {
            let buffers = [Some(wgpu::VertexBufferLayout {
                array_stride: spec.stride as u64,
                step_mode: spec.step_mode,
                attributes: &spec.attributes,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(spec.name),
                layout: Some(spec.layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(
                        &spec
                            .vertex
                            .map_or_else(|| format!("vs_{}", spec.name), str::to_owned),
                    ),
                    compilation_options: Default::default(),
                    buffers: if spec.attributes.is_empty() {
                        &[]
                    } else {
                        &buffers
                    },
                },
                primitive: wgpu::PrimitiveState {
                    topology: spec.topology,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: spec.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(&format!("fs_{}", spec.name)),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: spec.format,
                        blend: spec.blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let instanced = |name, layout, stride, list: &[(wgpu::VertexFormat, usize)], blend| Spec {
            name,
            vertex: None,
            layout,
            stride,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: attributes(list),
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            // The frame draws into the surface, or into a frame target of
            // the same format when a backdrop filter reads it back.
            format: surface_format,
            blend: Some(blend),
            samples: 1,
        };
        let fullscreen = |name, layout, format, blend| Spec {
            name,
            vertex: Some("vs_backdrop"),
            layout,
            stride: 0,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: Vec::new(),
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            format,
            blend,
            samples: 1,
        };

        use wgpu::VertexFormat::{Float32, Float32x2, Float32x4, Sint32x4, Uint32};
        let mut quad_attributes = vec![
            (Uint32, offset_of!(Quad, border_style)),
            (Float32x4, offset_of!(Quad, bounds)),
            (Float32x4, offset_of!(Quad, content_mask)),
        ];
        quad_attributes.extend(background_attributes(offset_of!(Quad, background)));
        quad_attributes.extend([
            (Float32x4, offset_of!(Quad, border_color)),
            (Float32x4, offset_of!(Quad, corner_radii)),
            (Float32x4, offset_of!(Quad, border_widths)),
            (Uint32, offset_of!(Quad, smooth_corners)),
        ]);
        let mut path_attributes = vec![
            (Float32x2, offset_of!(PathRasterizationVertex, xy_position)),
            (Float32x2, offset_of!(PathRasterizationVertex, st_position)),
        ];
        path_attributes.extend(background_attributes(offset_of!(
            PathRasterizationVertex,
            color
        )));
        path_attributes.push((Float32x4, offset_of!(PathRasterizationVertex, bounds)));

        let pipelines = Pipelines {
            quads: pipeline(instanced(
                "quad",
                &plain_layout,
                size_of::<Quad>(),
                &quad_attributes,
                NORMAL_BLEND,
            )),
            shadows: pipeline(instanced(
                "shadow",
                &plain_layout,
                size_of::<Shadow>(),
                &[
                    (Float32, offset_of!(Shadow, blur_radius)),
                    (Float32x4, offset_of!(Shadow, bounds)),
                    (Float32x4, offset_of!(Shadow, corner_radii)),
                    (Float32x4, offset_of!(Shadow, content_mask)),
                    (Float32x4, offset_of!(Shadow, color)),
                    (Uint32, offset_of!(Shadow, smooth_corners)),
                    (Float32x4, offset_of!(Shadow, interior)),
                    (Float32x4, offset_of!(Shadow, inset_hole)),
                    (Uint32, offset_of!(Shadow, inset)),
                ],
                NORMAL_BLEND,
            )),
            underlines: pipeline(instanced(
                "underline",
                &plain_layout,
                size_of::<Underline>(),
                &[
                    (Float32x4, offset_of!(Underline, bounds)),
                    (Float32x4, offset_of!(Underline, content_mask)),
                    (Float32x4, offset_of!(Underline, color)),
                    (Float32, offset_of!(Underline, thickness)),
                    (Uint32, offset_of!(Underline, wavy)),
                ],
                NORMAL_BLEND,
            )),
            mono_sprites: pipeline(instanced(
                "mono_sprite",
                &texture_layout,
                size_of::<MonochromeSprite>(),
                &[
                    (Float32x4, offset_of!(MonochromeSprite, bounds)),
                    (Float32x4, offset_of!(MonochromeSprite, content_mask)),
                    (Float32x4, offset_of!(MonochromeSprite, color)),
                    (Sint32x4, offset_of!(MonochromeSprite, tile.bounds)),
                    (
                        Float32x4,
                        offset_of!(MonochromeSprite, transformation.rotation_scale),
                    ),
                    (
                        Float32x2,
                        offset_of!(MonochromeSprite, transformation.translation),
                    ),
                    (
                        Float32x4,
                        offset_of!(MonochromeSprite, glyph_highlight_bounds),
                    ),
                    (
                        Float32x4,
                        offset_of!(MonochromeSprite, glyph_highlight_color),
                    ),
                    (
                        Float32,
                        offset_of!(MonochromeSprite, glyph_highlight_offset),
                    ),
                    (Float32x4, offset_of!(MonochromeSprite, glyph_edge_fade)),
                ],
                NORMAL_BLEND,
            )),
            simple_mono_sprites: pipeline(instanced(
                "mono_sprite_simple",
                &texture_layout,
                size_of::<SimpleMonochromeSprite>(),
                &[
                    (Float32x4, offset_of!(SimpleMonochromeSprite, bounds)),
                    (Float32x4, offset_of!(SimpleMonochromeSprite, content_mask)),
                    (Float32x4, offset_of!(SimpleMonochromeSprite, color)),
                    (Sint32x4, offset_of!(SimpleMonochromeSprite, tile_bounds)),
                ],
                NORMAL_BLEND,
            )),
            poly_sprites: pipeline(instanced(
                "poly_sprite",
                &texture_layout,
                size_of::<PolychromeSprite>(),
                &[
                    // A bool; the shader masks off its padding bytes.
                    (Uint32, offset_of!(PolychromeSprite, grayscale)),
                    (Float32, offset_of!(PolychromeSprite, opacity)),
                    (Float32x4, offset_of!(PolychromeSprite, bounds)),
                    (Float32x4, offset_of!(PolychromeSprite, content_mask)),
                    (Float32x4, offset_of!(PolychromeSprite, corner_radii)),
                    (Sint32x4, offset_of!(PolychromeSprite, tile.bounds)),
                    (Float32x4, offset_of!(PolychromeSprite, glyph_edge_fade)),
                ],
                NORMAL_BLEND,
            )),
            path_rasterization: pipeline(Spec {
                name: "path_raster",
                vertex: None,
                layout: &plain_layout,
                stride: size_of::<PathRasterizationVertex>(),
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: attributes(&path_attributes),
                topology: wgpu::PrimitiveTopology::TriangleList,
                format: TARGET_FORMAT,
                blend: Some(PREMULTIPLIED_BLEND),
                samples: path_samples,
            }),
            paths: pipeline(instanced(
                "path",
                &texture_layout,
                size_of::<PathSprite>(),
                &[
                    (Float32x4, offset_of!(PathSprite, bounds)),
                    (Float32x2, offset_of!(PathSprite, slot)),
                ],
                PATH_COMPOSITE_BLEND,
            )),
            backdrop_copy: pipeline(fullscreen(
                "backdrop_copy",
                &backdrop_layout,
                surface_format,
                None,
            )),
            backdrop_reduce: pipeline(fullscreen(
                "backdrop_reduce",
                &backdrop_layout,
                surface_format,
                None,
            )),
            backdrop_blur: pipeline(fullscreen(
                "backdrop_blur",
                &backdrop_layout,
                surface_format,
                None,
            )),
            backdrop_composite: pipeline(fullscreen(
                "backdrop_composite",
                &backdrop_layout,
                surface_format,
                Some(NORMAL_BLEND),
            )),
            picture_mip: pipeline(Spec {
                vertex: None,
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..fullscreen("present", &texture_layout, wgpu::TextureFormat::Rgba8Unorm, None)
            }),
            present: pipeline(Spec {
                vertex: None,
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..fullscreen("present", &texture_layout, surface_format, None)
            }),
        };

        let sampler = |filter, address_mode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address_mode,
                address_mode_v: address_mode,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        };
        let samplers = Samplers {
            linear: sampler(wgpu::FilterMode::Linear, wgpu::AddressMode::ClampToEdge),
            nearest: sampler(wgpu::FilterMode::Nearest, wgpu::AddressMode::ClampToEdge),
            mirror: sampler(wgpu::FilterMode::Linear, wgpu::AddressMode::MirrorRepeat),
            picture: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        };
        let globals_buffer = |label: &str| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: &[0; GLOBALS_SIZE],
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layouts.globals,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            (buffer, bind_group)
        };
        let (globals, globals_bind_group) = globals_buffer("globals");
        let (path_globals, path_globals_bind_group) = globals_buffer("path globals");
        let alignment = device.limits().min_uniform_buffer_offset_alignment as usize;
        Self {
            pipelines,
            layouts,
            samplers,
            globals,
            globals_bind_group,
            path_globals,
            path_globals_bind_group,
            path_extent: None,
            path_group: (0, 0.),
            frames_without_paths: 0,
            oversized_path_frames: 0,
            oversized_instance_frames: 0,
            surface_format,
            frames_without_backdrops: 0,
            atlas_textures: [Vec::new(), Vec::new()],
            texture_limit: device.limits().max_texture_dimension_2d,
            dropped_textures: Vec::new(),
            frame: None,
            path_targets: None,
            path_samples,
            max_side: device.limits().max_texture_dimension_2d,
            backdrop_targets: Vec::new(),
            instance_buffer: None,
            shared: device.features().contains(SharedBuffers::FEATURE).then(Default::default),
            glyph_upload: device
                .features()
                .contains(SharedBuffers::FEATURE)
                .then(|| GlyphUpload::new(device)),
            written_globals: None,
            written_coverage: None,
            backdrop_buffer: None,
            backdrop_shared: (cfg!(target_os = "macos") && device.features().contains(SharedBuffers::FEATURE))
                .then(|| SharedBuffers::new(wgpu::BufferUsages::UNIFORM)),
            written_backdrop_uniforms: Vec::new(),
            uniform_stride: BACKDROP_UNIFORM_SIZE.next_multiple_of(alignment),
            instances: Vec::new(),
            backdrop_uniforms: Vec::new(),
            #[cfg(all(test, target_os = "macos"))]
            backdrop_writes: 0,
            ops: Vec::new(),
            pending_textures: Vec::new(),
            pending_uploads: Vec::new(),
            path_vertices: Vec::new(),
            path_sprites: Vec::new(),
            simple_sprites: Vec::new(),
            seen: Default::default(),
            frames: 0,
            draw_calls: std::cell::Cell::new(0),
        }
    }

    fn note_ops(&mut self) {
        for op in &self.ops {
            let label = match op {
                Op::Draw { kind, .. } => match kind {
                    DrawKind::Quads => "quads".to_owned(),
                    DrawKind::Shadows => "shadows".to_owned(),
                    DrawKind::Underlines => "underlines".to_owned(),
                    DrawKind::MonoSprites(_) => "monochrome sprites".to_owned(),
                    DrawKind::SimpleMonoSprites(_) => "simple monochrome sprites".to_owned(),
                    DrawKind::PolySprites(_) => "polychrome sprites".to_owned(),
                },
                Op::Paths { .. } => format!("paths ({} samples)", self.path_samples),
                Op::Backdrop {
                    targets, blurred, ..
                } => format!(
                    "backdrop (level {}, blurred {blurred})",
                    self.backdrop_targets[*targets].level
                ),
            };
            if !self.seen.contains(&label) {
                #[cfg(target_arch = "wasm32")]
                web_sys::console::log_1(&format!("gpui renderer: drew {label}").into());
                #[cfg(not(target_arch = "wasm32"))]
                log::info!("gpui renderer: drew {label}");
                self.seen.insert(label);
            }
        }
    }

    fn texture_bind_group(
        &self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layouts.texture,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn sync_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, atlas: &WebAtlas) {
        atlas.set_texture_limit(self.texture_limit);
        atlas.take_pending(
            &mut self.dropped_textures,
            &mut self.pending_textures,
            &mut self.pending_uploads,
        );
        for id in self.dropped_textures.drain(..) {
            if let Some(texture) = self.atlas_textures[id.kind as usize].get_mut(id.index as usize) {
                *texture = None;
            }
        }
        let mut pictures = Vec::new();
        for spec in std::mem::take(&mut self.pending_textures) {
            let format = match spec.id.kind {
                AtlasTextureKind::Monochrome => wgpu::TextureFormat::R8Unorm,
                // Rasterizers produce BGRA bytes on every target. They are
                // stored as RGBA and `fs_poly_sprite` swizzles them once, so a
                // BGRA texture here would swap red and blue.
                AtlasTextureKind::Polychrome => wgpu::TextureFormat::Rgba8Unorm,
            };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("atlas"),
                size: wgpu::Extent3d {
                    width: spec.size.width.0 as u32,
                    height: spec.size.height.0 as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: if spec.own {
                    (spec.size.width.0.max(spec.size.height.0) as u32).ilog2().max(1)
                } else {
                    1
                },
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | if spec.own
                        || spec.id.kind == AtlasTextureKind::Monochrome && self.glyph_upload.is_some()
                    {
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                    } else {
                        wgpu::TextureUsages::empty()
                    },
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&Default::default());
            let sampler = if spec.own { &self.samplers.picture } else { &self.samplers.linear };
            let bind_group = self.texture_bind_group(device, &view, sampler);
            if spec.own {
                pictures.push(texture.clone());
            }
            let textures = &mut self.atlas_textures[spec.id.kind as usize];
            let index = spec.id.index as usize;
            if textures.len() <= index {
                textures.resize_with(index + 1, || None);
            }
            textures[index] = Some((texture, bind_group));
        }
        if let (Some(glyphs), Some(shared)) = (&self.glyph_upload, &mut self.shared) {
            glyphs.draw(device, queue, shared, &mut self.pending_uploads, |id| {
                let texture = self.atlas_textures[id.kind as usize].get(id.index as usize)?;
                texture.as_ref().map(|(texture, _)| texture)
            });
        }
        for upload in self.pending_uploads.drain(..) {
            let Some((texture, _)) = &self.atlas_textures[upload.texture.kind as usize]
                [upload.texture.index as usize]
            else {
                continue;
            };
            let bytes_per_pixel = match upload.texture.kind {
                AtlasTextureKind::Monochrome => 1,
                AtlasTextureKind::Polychrome => 4,
            };
            let size = upload.bounds.size;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: upload.bounds.origin.x.0 as u32,
                        y: upload.bounds.origin.y.0 as u32,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &upload.bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width.0 as u32 * bytes_per_pixel),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: size.width.0 as u32,
                    height: size.height.0 as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        if !pictures.is_empty() {
            self.draw_mip_levels(device, queue, &pictures);
        }
    }

    /// Fill every level below the first, each from the one above it.
    fn draw_mip_levels(&self, device: &wgpu::Device, queue: &wgpu::Queue, pictures: &[wgpu::Texture]) {
        let mut encoder = device.create_command_encoder(&Default::default());
        for texture in pictures {
            let level = |level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            };
            for target in 1..texture.mip_level_count() {
                let source = self.texture_bind_group(device, &level(target - 1), &self.samplers.linear);
                let view = level(target);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("picture mip"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipelines.picture_mip);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &source, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit([encoder.finish()]);
    }

    fn target(
        device: &wgpu::Device,
        label: &str,
        format: wgpu::TextureFormat,
        size: [u32; 2],
        mip_level_count: u32,
        sample_count: u32,
    ) -> wgpu::Texture {
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if sample_count == 1 {
            usage |= wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        } else if cfg!(not(target_arch = "wasm32")) {
            // Only ever resolved within its pass, so it needs no memory of
            // its own on GPUs that draw in tiles.
            usage |= wgpu::TextureUsages::TRANSIENT_ATTACHMENT;
        }
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, size: Size<DevicePixels>) {
        let dimensions = [size.width.0 as u32, size.height.0 as u32];
        if self.frame.as_ref().is_none_or(|frame| frame.0 != size) {
            let texture = Self::target(device, "frame", self.surface_format, dimensions, 1, 1);
            let view = texture.create_view(&Default::default());
            let bind_group = self.texture_bind_group(device, &view, &self.samplers.mirror);
            self.frame = Some((size, texture, view, bind_group));
        }
    }

    /// Path coverage targets of at least `extent`: grown in steps, and
    /// reallocated smaller when they are over four times the area needed.
    fn ensure_path_targets(&mut self, device: &wgpu::Device, extent: [f32; 2]) {
        let step = |length: f32| {
            (((length.ceil() as i32).max(1) + PATH_TARGET_STEP - 1) / PATH_TARGET_STEP
                * PATH_TARGET_STEP)
                .min(self.max_side as i32)
        };
        let needed = Size {
            width: DevicePixels(step(extent[0])),
            height: DevicePixels(step(extent[1])),
        };
        let area = |size: Size<DevicePixels>| size.width.0 as i64 * size.height.0 as i64;
        if let Some(targets) = self.path_targets.as_ref()
            && targets.size.width >= needed.width
            && targets.size.height >= needed.height
            && area(targets.size) <= 4 * area(needed)
        {
            // Keep a target up to twice the needed area through short dips,
            // and give it back once paths have stayed small for a while.
            if area(targets.size) <= 2 * area(needed) {
                self.oversized_path_frames = 0;
                return;
            }
            self.oversized_path_frames += 1;
            if self.oversized_path_frames <= OVERSIZED_FRAMES {
                return;
            }
        }
        self.oversized_path_frames = 0;
        let size = needed;
        let dimensions = [size.width.0 as u32, size.height.0 as u32];
        let resolve = Self::target(device, "path coverage", TARGET_FORMAT, dimensions, 1, 1)
            .create_view(&Default::default());
        let msaa = (self.path_samples > 1).then(|| {
            Self::target(
                device,
                "path msaa",
                TARGET_FORMAT,
                dimensions,
                1,
                self.path_samples,
            )
            .create_view(&Default::default())
        });
        let bind_group = self.texture_bind_group(device, &resolve, &self.samplers.nearest);
        self.path_targets = Some(PathTargets {
            size,
            msaa,
            resolve,
            bind_group,
        });
    }

    /// Append `bytes` to the frame's instance data, aligned for a vertex
    /// buffer offset, and return their offset.
    fn push_instances(&mut self, bytes: &[u8]) -> u64 {
        let offset = self.instances.len().next_multiple_of(16);
        self.instances.resize(offset, 0);
        self.instances.extend_from_slice(bytes);
        offset as u64
    }

    fn push_draw(&mut self, kind: DrawKind, bytes: &[u8], instances: usize) {
        if instances == 0 {
            return;
        }
        let offset = self.push_instances(bytes);
        self.ops.push(Op::Draw {
            kind,
            offset,
            bytes: bytes.len() as u64,
            instances: instances as u32,
        });
    }

    /// Append one `Backdrop` uniform record.
    fn push_backdrop_uniform(
        &mut self,
        rect: [f32; 4],
        sample_rect: [f32; 4],
        step: [f32; 2],
        sigma: f32,
        level: f32,
        quad: Option<&Quad>,
    ) {
        let start = self.backdrop_uniforms.len();
        self.backdrop_uniforms
            .resize(start + self.uniform_stride, 0);
        let mut words = [0u32; BACKDROP_UNIFORM_SIZE / 4];
        let mut floats = Vec::with_capacity(28);
        let rect_of = |bounds: Bounds<ScaledPixels>| {
            [
                bounds.origin.x.0,
                bounds.origin.y.0,
                bounds.size.width.0,
                bounds.size.height.0,
            ]
        };
        let (bounds, clip, corners, material, smooth) = match quad {
            Some(quad) => {
                let c = quad.corner_radii;
                (
                    rect_of(quad.bounds),
                    rect_of(quad.content_mask.bounds),
                    [
                        c.top_left.0,
                        c.top_right.0,
                        c.bottom_right.0,
                        c.bottom_left.0,
                    ],
                    [quad.backdrop_filter[1], quad.backdrop_filter[2]],
                    quad.smooth_corners,
                )
            }
            None => ([0.; 4], [0.; 4], [0.; 4], [0.; 2], 0),
        };
        floats.extend(rect);
        floats.extend(sample_rect);
        floats.extend(bounds);
        floats.extend(clip);
        floats.extend(corners);
        floats.extend(step);
        floats.extend(material);
        floats.extend([sigma, level]);
        for (word, value) in words.iter_mut().zip(floats) {
            *word = value.to_bits();
        }
        words[26] = smooth;
        for (chunk, word) in self.backdrop_uniforms[start..]
            .chunks_exact_mut(4)
            .zip(words)
        {
            chunk.copy_from_slice(&word.to_ne_bytes());
        }
    }

    fn plan_backdrop(
        &mut self,
        device: &wgpu::Device,
        quad: &Quad,
        viewport: [f32; 2],
        surface_copy: bool,
    ) {
        let [sigma, _, _] = quad.backdrop_filter;
        let (x, y) = (quad.bounds.origin.x.0, quad.bounds.origin.y.0);
        let (width, height) = (quad.bounds.size.width.0, quad.bounds.size.height.0);
        let [vx, vy] = viewport;
        // Like a CSS backdrop filter, read only what the element covers and
        // mirror it at the edges.
        let left = x.floor().max(0.0);
        let right = (x + width).ceil().min(vx);
        let top = y.floor().max(0.0);
        let bottom = (y + height).ceil().min(vy);
        let span = [right - left, bottom - top];
        if span[0] <= 0.0 || span[1] <= 0.0 {
            return;
        }
        // Blur at a power-of-two scale that leaves sigma 4 to 8 texels wide.
        // The capture is halved at most once by its copy, where linear
        // filtering still averages every pixel; mip levels do the rest.
        let scale = (sigma / 4.0).max(1.0).log2().floor() as i32;
        let copy = surface_copy && span[0] * span[1] <= vx * vy / 2.0;
        let halved = if copy { 0 } else { scale.min(1) };
        let capture_size = if copy {
            span.map(|side| (side as i32).max(1))
        } else {
            span.map(|side| ((side as i32 + halved) >> halved).clamp(1, MAX_BACKDROP_SIDE))
        };
        let level = (scale - halved).min(capture_size[0].max(capture_size[1]).ilog2() as i32);
        let index = self
            .backdrop_targets
            .iter()
            .position(|t| {
                !t.used
                    && t.capture_size == capture_size
                    && t.level == level
                    && t.blur.is_some() == (sigma > 0.0)
            })
            .unwrap_or_else(|| {
                let blur_size = capture_size.map(|side| (side >> level).max(1));
                let as_u32 = |size: [i32; 2]| size.map(|side| side as u32);
                self.backdrop_targets.push(BackdropTargets {
                    capture_size,
                    blur_size,
                    level,
                    capture: Self::target(
                        device,
                        "backdrop capture",
                        self.surface_format,
                        as_u32(capture_size),
                        level as u32 + 1,
                        1,
                    ),
                    blur: (sigma > 0.0).then(|| {
                        [
                            Self::target(
                                device,
                                "backdrop blur",
                                self.surface_format,
                                as_u32(blur_size),
                                1,
                                1,
                            ),
                            Self::target(
                                device,
                                "backdrop blur",
                                self.surface_format,
                                as_u32(blur_size),
                                1,
                                1,
                            ),
                        ]
                    }),
                    used: true,
                });
                self.backdrop_targets.len() - 1
            });
        let targets = &mut self.backdrop_targets[index];
        targets.used = true;
        let blur_size = targets.blur_size;
        let full = [-1., -1., 1., 1.];
        let uniforms = (self.backdrop_uniforms.len() / self.uniform_stride) as u32;
        // The copy reads the covered region of the frame.
        self.push_backdrop_uniform(
            full,
            [left / vx, top / vy, span[0] / vx, span[1] / vy],
            [0.; 2],
            0.,
            0.,
            None,
        );
        let steps = [
            [1. / blur_size[0] as f32, 0.],
            [0., 1. / blur_size[1] as f32],
        ];
        // Every pass reads a few texels for each one that it writes. Joining
        // them would save passes and cost frames: a blur over the pixels
        // themselves reads tens of samples for each of them.
        for level in reductions(level) {
            let texel = capture_size.map(|side| 1. / (side >> level).max(1) as f32);
            self.push_backdrop_uniform(full, [0.; 4], texel, 0., 0., None);
        }
        if sigma > 0.0 {
            for (pass, step) in steps.into_iter().enumerate() {
                // Sigma in texels of the blur targets along this pass.
                let pass_sigma = sigma / (span[pass] * step[pass]);
                self.push_backdrop_uniform(full, [0.; 4], step, pass_sigma, 0., None);
            }
        }
        self.push_backdrop_uniform(
            [
                2. * x / vx - 1.,
                1. - 2. * (y + height) / vy,
                2. * (x + width) / vx - 1.,
                1. - 2. * y / vy,
            ],
            [left, top, span[0], span[1]],
            [0.; 2],
            0.,
            0.,
            Some(quad),
        );
        self.ops.push(Op::Backdrop {
            targets: index,
            uniforms,
            blurred: sigma > 0.0,
            copy,
            copy_origin: [left as u32, top as u32],
            copy_size: [span[0] as u32, span[1] as u32],
        });
    }

    fn plan_quads(
        &mut self,
        device: &wgpu::Device,
        quads: &[Quad],
        viewport: [f32; 2],
        surface_copy: bool,
    ) {
        let mut start = 0;
        for end in 0..=quads.len() {
            if end < quads.len() && quads[end].backdrop_filter[2] <= 0.0 {
                continue;
            }
            let batch = &quads[start..end];
            self.push_draw(DrawKind::Quads, as_bytes(batch), batch.len());
            if let Some(quad) = quads.get(end) {
                self.plan_backdrop(device, quad, viewport, surface_copy);
                start = end + 1;
            }
        }
    }

    fn plan_mono_sprites(&mut self, texture_id: AtlasTextureId, sprites: &[MonochromeSprite]) {
        let mut start = 0;
        while start < sprites.len() {
            let simple = simple_mono_sprite(&sprites[start]);
            let mut end = start + 1;
            while end < sprites.len() && simple_mono_sprite(&sprites[end]) == simple {
                end += 1;
            }
            let batch = &sprites[start..end];
            if simple {
                let mut converted = std::mem::take(&mut self.simple_sprites);
                converted.clear();
                converted.extend(batch.iter().map(SimpleMonochromeSprite::new));
                self.push_draw(
                    DrawKind::SimpleMonoSprites(texture_id),
                    as_bytes(&converted),
                    converted.len(),
                );
                self.simple_sprites = converted;
            } else {
                self.push_draw(
                    DrawKind::MonoSprites(texture_id),
                    as_bytes(batch),
                    batch.len(),
                );
            }
            start = end;
        }
    }

    fn plan_paths(&mut self, paths: &[Path<ScaledPixels>]) {
        // Every pixel of the coverage must be copied once: paths that overlap
        // share a sprite, and are drawn into it in their order.
        self.path_sprites.clear();
        let many = paths.len() > MANY_PATHS;
        for path in paths {
            // Edge pixels are only partly covered, and their centers can lie
            // outside the path's own bounds.
            let mut bounds = pixel_bounds(path.clipped_bounds());
            if bounds.is_empty() {
                continue;
            }
            while let Some(ix) = self
                .path_sprites
                .iter()
                .position(|sprite| many || sprite.bounds.intersects(&bounds))
            {
                bounds = bounds.union(&self.path_sprites.swap_remove(ix).bounds);
            }
            self.path_sprites.push(PathSprite { bounds, slot: Default::default() });
        }
        if self.path_sprites.is_empty() {
            return;
        }
        let [mut width, mut height] = pack(&mut self.path_sprites);
        // Rows of large sprites can be taller than the window. Their union is
        // not, and the window fits a texture.
        if width.max(height) > self.max_side as f32
            && let Some(bounds) = self.path_sprites.iter().map(|sprite| sprite.bounds).reduce(|a, b| a.union(&b))
        {
            self.path_sprites.clear();
            self.path_sprites.push(PathSprite { bounds, slot: Default::default() });
            [width, height] = [bounds.size.width.0, bounds.size.height.0];
        }
        let (mut group, mut filled) = self.path_group;
        if filled > 0. && filled + height > PATH_GROUP_HEIGHT.min(self.max_side as f32) {
            (group, filled) = (group + 1, 0.);
        }
        for sprite in &mut self.path_sprites {
            sprite.slot.y += ScaledPixels(filled);
        }
        self.path_group = (group, filled + height);
        let [widest, tallest] = self.path_extent.unwrap_or_default();
        self.path_extent = Some([width.max(widest), tallest.max(filled + height)]);
        self.path_vertices.clear();
        for path in paths {
            let mut bounds = path.clipped_bounds();
            let pixels = pixel_bounds(bounds);
            let Some(sprite) =
                self.path_sprites.iter().find(|sprite| sprite.bounds.intersects(&pixels))
            else {
                continue;
            };
            let by = sprite.slot - sprite.bounds.origin;
            bounds.origin = bounds.origin + by;
            self.path_vertices
                .extend(path.vertices.iter().map(|vertex| PathRasterizationVertex {
                    xy_position: [vertex.xy_position.x.0 + by.x.0, vertex.xy_position.y.0 + by.y.0],
                    st_position: [vertex.st_position.x, vertex.st_position.y],
                    color: path.color,
                    bounds,
                }));
        }
        let vertices = std::mem::take(&mut self.path_vertices);
        let sprites = std::mem::take(&mut self.path_sprites);
        let vertex_bytes = as_bytes(&vertices);
        let sprite_bytes = as_bytes(&sprites);
        let vertex_offset = self.push_instances(vertex_bytes);
        let sprite_offset = self.push_instances(sprite_bytes);
        self.ops.push(Op::Paths {
            vertex_offset,
            vertex_bytes: vertex_bytes.len() as u64,
            vertices: vertices.len() as u32,
            sprite_offset,
            sprite_bytes: sprite_bytes.len() as u64,
            sprites: sprites.len() as u32,
            group,
        });
        self.path_vertices = vertices;
        self.path_sprites = sprites;
    }

    /// Upload `data` into `buffer`, growing it geometrically.
    fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        buffer: &mut Option<wgpu::Buffer>,
        data: &[u8],
        usage: wgpu::BufferUsages,
    ) -> bool {
        let needed = (data.len() as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let mut grew = false;
        if buffer.as_ref().is_none_or(|buffer| buffer.size() < needed) {
            *buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: needed.next_power_of_two().max(4096),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            grew = true;
        }
        if !data.is_empty() {
            let padded;
            let data = if data.len() as u64 == needed {
                data
            } else {
                let mut bytes = data.to_vec();
                bytes.resize(needed as usize, 0);
                padded = bytes;
                &padded
            };
            queue.write_buffer(buffer.as_ref().expect("buffer exists"), 0, data);
        }
        grew
    }

    fn prepare_backdrop_uniforms(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if cfg!(target_os = "macos") && self.backdrop_buffer.is_some()
            && (self.backdrop_uniforms.is_empty() || self.backdrop_uniforms == self.written_backdrop_uniforms)
        {
            return;
        }
        #[cfg(all(test, target_os = "macos"))]
        if !self.backdrop_uniforms.is_empty() {
            self.backdrop_writes += 1;
        }
        let (mut buffer, mut bind_group) = self.backdrop_buffer.take().unzip();
        let replaced = if let Some(shared) = &mut self.backdrop_shared {
            let next = shared.write(device, &self.backdrop_uniforms);
            if let Some(old) = buffer.replace(next) {
                // Every use of the old buffer has been submitted. Mapping it
                // only completes after the GPU finishes reading it.
                drop(bind_group.take());
                shared.give_back(old);
            }
            true
        } else {
            Self::upload(device, queue, &mut buffer, &self.backdrop_uniforms, wgpu::BufferUsages::UNIFORM)
        };
        let buffer = buffer.expect("backdrop buffer exists");
        let bind_group = match (replaced, bind_group) {
            (false, Some(bind_group)) => bind_group,
            _ => device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("backdrop"),
                layout: &self.layouts.backdrop,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(BACKDROP_UNIFORM_SIZE as u64),
                    }),
                }],
            }),
        };
        self.backdrop_buffer = Some((buffer, bind_group));
        if cfg!(target_os = "macos") {
            self.written_backdrop_uniforms.clone_from(&self.backdrop_uniforms);
        }
    }

    /// Draw `scene` into `target`, a surface texture of `size` device pixels.
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        atlas: &WebAtlas,
        size: Size<DevicePixels>,
        target: &wgpu::TextureView,
        copy_source: Option<&wgpu::Texture>,
        transparent: bool,
    ) {
        atlas.finish_frame(
            scene
                .monochrome_sprites
                .iter()
                .map(|sprite| &sprite.tile)
                .chain(scene.polychrome_sprites.iter().map(|sprite| &sprite.tile)),
        );
        self.sync_atlas(device, queue, atlas);
        self.frames += 1;
        self.draw_calls.set(0);
        let viewport = [size.width.0 as f32, size.height.0 as f32];
        self.path_extent = None;
        self.path_group = (0, 0.);

        self.instances.clear();
        self.backdrop_uniforms.clear();
        self.ops.clear();
        // Ops index these targets, so only drop the ones the last frame left
        // unused before planning this one.
        self.backdrop_targets.retain(|targets| targets.used);
        for targets in &mut self.backdrop_targets {
            targets.used = false;
        }
        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Quads(quads) => {
                    self.plan_quads(device, quads, viewport, copy_source.is_some())
                }
                PrimitiveBatch::Shadows(shadows) => {
                    self.push_draw(DrawKind::Shadows, as_bytes(shadows), shadows.len())
                }
                PrimitiveBatch::Underlines(underlines) => {
                    self.push_draw(DrawKind::Underlines, as_bytes(underlines), underlines.len())
                }
                PrimitiveBatch::MonochromeSprites {
                    texture_id,
                    sprites,
                } => self.plan_mono_sprites(texture_id, sprites),
                PrimitiveBatch::PolychromeSprites {
                    texture_id,
                    sprites,
                } => self.push_draw(
                    DrawKind::PolySprites(texture_id),
                    as_bytes(sprites),
                    sprites.len(),
                ),
                PrimitiveBatch::Paths(paths) => {
                    if !paths.is_empty() {
                        self.plan_paths(paths);
                    }
                }
                // Surfaces carry platform video buffers; the browser has none.
                PrimitiveBatch::Surfaces(_) => {}
            }
        }
        self.note_ops();
        let mut coverage = [0.; 2];
        if let Some(extent) = self.path_extent {
            self.frames_without_paths = 0;
            self.ensure_path_targets(device, extent);
            let target = self.path_targets.as_ref().expect("path targets exist").size;
            coverage = [target.width.0 as f32, target.height.0 as f32];
            if self.written_coverage != Some(coverage) {
                self.written_coverage = Some(coverage);
                queue.write_buffer(&self.path_globals, 0, &globals_bytes(coverage, [0.; 2]));
            }
        } else {
            self.frames_without_paths = self.frames_without_paths.saturating_add(1);
            if self.frames_without_paths > IDLE_TARGET_FRAMES {
                self.path_targets = None;
            }
        }
        if self.written_globals != Some((viewport, coverage)) {
            self.written_globals = Some((viewport, coverage));
            queue.write_buffer(&self.globals, 0, &globals_bytes(viewport, coverage));
        }
        // A small backdrop can copy its covered region straight out of the
        // surface. One large backdrop still needs the fullscreen intermediate;
        // use that single path for every backdrop in the same frame so later
        // backdrops see earlier filtered pixels exactly as before.
        let needs_frame = self
            .ops
            .iter()
            .any(|op| matches!(op, Op::Backdrop { copy: false, .. }));
        if needs_frame {
            for op in &mut self.ops {
                if let Op::Backdrop { copy, .. } = op {
                    *copy = false;
                }
            }
        }
        let direct = !needs_frame;
        if direct {
            self.frames_without_backdrops = self.frames_without_backdrops.saturating_add(1);
            if self.frames_without_backdrops > IDLE_TARGET_FRAMES {
                self.frame = None;
            }
        } else {
            self.frames_without_backdrops = 0;
            self.ensure_targets(device, size);
        }
        if let Some(shared) = &mut self.shared {
            self.instance_buffer = Some(shared.write(device, &self.instances));
        } else {
            // The buffer grows to the largest frame; hand most of it back once
            // frames have stayed far smaller for a while.
            let instance_bytes = (self.instances.len() as u64)
                .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)
                .next_power_of_two()
                .max(4096);
            if self.instance_buffer.as_ref().is_some_and(|buffer| {
                buffer.size() > INSTANCE_SHRINK_FLOOR && buffer.size() > 4 * instance_bytes
            }) {
                self.oversized_instance_frames += 1;
                if self.oversized_instance_frames > OVERSIZED_FRAMES {
                    self.instance_buffer = None;
                    self.oversized_instance_frames = 0;
                }
            } else {
                self.oversized_instance_frames = 0;
            }
            Self::upload(
                device,
                queue,
                &mut self.instance_buffer,
                &self.instances,
                wgpu::BufferUsages::VERTEX,
            );
        }
        self.prepare_backdrop_uniforms(device, queue);
        let (_, backdrop_bind_group) = self.backdrop_buffer.as_ref().expect("backdrop buffer exists");

        let mut encoder = device.create_command_encoder(&Default::default());
        let clear_color = if transparent {
            wgpu::Color::TRANSPARENT
        } else {
            wgpu::Color::BLACK
        };
        let frame_view = if direct {
            target.clone()
        } else {
            self.frame.as_ref().expect("frame target exists").2.clone()
        };
        let mut index = 0;
        let mut resume: Option<usize> = None;
        let mut begun = false;
        // Coverage shows nothing of the frame, so the first group is drawn
        // before it and the frame goes on across its paths.
        let mut covered = 0;
        if self.path_extent.is_some() {
            self.encode_coverage(&mut encoder, covered);
        }
        loop {
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("frame"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &frame_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if std::mem::replace(&mut begun, true) {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(clear_color)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                if let Some(op) = resume.take() {
                    self.encode_composite(device, &mut pass, &self.ops[op], backdrop_bind_group);
                }
                while let Some(op) = self.ops.get(index) {
                    match op {
                        Op::Draw { .. } => self.encode_draw(&mut pass, op),
                        Op::Paths { group, .. } if *group == covered => {
                            self.encode_composite(device, &mut pass, op, backdrop_bind_group)
                        }
                        _ => break,
                    }
                    index += 1;
                }
            }
            let Some(op) = self.ops.get(index) else {
                break;
            };
            if let Op::Paths { group, .. } = op {
                covered = *group;
                self.encode_coverage(&mut encoder, covered);
                continue;
            }
            self.encode_offscreen(device, &mut encoder, op, backdrop_bind_group, copy_source);
            resume = Some(index);
            index += 1;
        }
        if !direct {
            let present_bind_group =
                self.texture_bind_group(device, &frame_view, &self.samplers.nearest);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines.present);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_bind_group(1, &present_bind_group, &[]);
            self.draw_calls.set(self.draw_calls.get() + 1);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
        if let Some(shared) = &mut self.shared
            && let Some(buffer) = self.instance_buffer.take()
        {
            shared.give_back(buffer);
        }
    }

    /// GPU memory held right now, split by texture and buffer kind.
    pub(super) fn memory_stats(&self, atlas: &WebAtlas) -> MemoryStats {
        let atlas_stats = atlas.stats();
        let mut stats = MemoryStats {
            scratch_capacity_bytes: self.instances.capacity()
                + self.backdrop_uniforms.capacity()
                + self.written_backdrop_uniforms.capacity()
                + self.path_vertices.capacity() * size_of::<PathRasterizationVertex>()
                + self.path_sprites.capacity() * size_of::<PathSprite>()
                + self.pending_textures.capacity() * size_of::<TextureSpec>()
                + self.pending_uploads.capacity() * size_of::<PendingUpload>(),
            atlas_textures: atlas_stats.textures,
            atlas_tiles: atlas_stats.tiles,
            atlas_evicted_tiles: atlas_stats.evicted_tiles,
            ..Default::default()
        };
        for (kind, textures) in self.atlas_textures.iter().enumerate() {
            let bytes = textures
                .iter()
                .flatten()
                .map(|(texture, _)| texture_bytes(texture))
                .sum();
            if kind == AtlasTextureKind::Monochrome as usize {
                stats.atlas_monochrome_bytes = bytes;
            } else {
                stats.atlas_polychrome_bytes = bytes;
            }
        }
        stats.frame_target_bytes = self
            .frame
            .as_ref()
            .map_or(0, |(_, texture, _, _)| texture_bytes(texture));
        if let Some(targets) = &self.path_targets {
            let pixels = targets.size.width.0 as usize * targets.size.height.0 as usize;
            stats.path_resolve_bytes = pixels * 4;
            stats.path_msaa_bytes = targets
                .msaa
                .as_ref()
                .map_or(0, |_| pixels * 4 * self.path_samples as usize);
        }
        for targets in &self.backdrop_targets {
            stats.backdrop_capture_bytes += texture_bytes(&targets.capture);
            if let Some(blur) = &targets.blur {
                stats.backdrop_blur_bytes += texture_bytes(&blur[0]) + texture_bytes(&blur[1]);
            }
        }
        stats.instance_buffer_bytes = self
            .instance_buffer
            .as_ref()
            .map_or(0, |b| b.size() as usize)
            + self.shared.as_ref().map_or(0, SharedBuffers::bytes);
        stats.uniform_buffer_bytes = self.globals.size() as usize
            + self.path_globals.size() as usize
            + self.backdrop_shared.as_ref().map_or(0, SharedBuffers::bytes)
            + self
                .backdrop_buffer
                .as_ref()
                .map_or(0, |(buffer, _)| buffer.size() as usize);
        stats
    }

    /// Counters in the WebGL2 renderer's terms, for the same smoke tests.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn stats(&self, atlas: &WebAtlas) -> crate::web::RendererStats {
        let memory = self.memory_stats(atlas);
        crate::web::RendererStats {
            frames: self.frames,
            draw_calls: self.draw_calls.get(),
            uploaded_bytes: self.instances.len() + self.backdrop_uniforms.len(),
            gpu_buffer_bytes: memory.instance_buffer_bytes + memory.uniform_buffer_bytes,
            gpu_atlas_texture_bytes: memory.atlas_monochrome_bytes + memory.atlas_polychrome_bytes,
            gpu_path_target_bytes: memory.path_msaa_bytes + memory.path_resolve_bytes,
            gpu_backdrop_target_bytes: memory.backdrop_capture_bytes + memory.backdrop_blur_bytes,
            scratch_capacity_bytes: memory.scratch_capacity_bytes,
            atlas_textures: memory.atlas_textures,
            atlas_tiles: memory.atlas_tiles,
            atlas_evicted_tiles: memory.atlas_evicted_tiles,
        }
    }

    fn instance_slice(&self, offset: u64, bytes: u64) -> wgpu::BufferSlice<'_> {
        self.instance_buffer
            .as_ref()
            .expect("instance buffer exists")
            .slice(offset..offset + bytes)
    }

    fn encode_draw(&self, pass: &mut wgpu::RenderPass<'_>, op: &Op) {
        let Op::Draw {
            kind,
            offset,
            bytes,
            instances,
        } = op
        else {
            return;
        };
        let (pipeline, texture) = match kind {
            DrawKind::Quads => (&self.pipelines.quads, None),
            DrawKind::Shadows => (&self.pipelines.shadows, None),
            DrawKind::Underlines => (&self.pipelines.underlines, None),
            DrawKind::MonoSprites(id) => (&self.pipelines.mono_sprites, Some(id)),
            DrawKind::SimpleMonoSprites(id) => (&self.pipelines.simple_mono_sprites, Some(id)),
            DrawKind::PolySprites(id) => (&self.pipelines.poly_sprites, Some(id)),
        };
        pass.set_pipeline(pipeline);
        if let Some(id) = texture {
            let Some((_, bind_group)) = &self.atlas_textures[id.kind as usize][id.index as usize]
            else {
                return;
            };
            pass.set_bind_group(1, bind_group, &[]);
        }
        pass.set_vertex_buffer(0, self.instance_slice(*offset, *bytes));
        self.draw_calls.set(self.draw_calls.get() + 1);
        pass.draw(0..4, 0..*instances);
    }

    /// Draw the coverage of the path batches of `group`.
    fn encode_coverage(&self, encoder: &mut wgpu::CommandEncoder, group: u32) {
        let targets = self.path_targets.as_ref().expect("path targets exist");
        let (view, resolve_target) = match &targets.msaa {
            Some(msaa) => (msaa, Some(&targets.resolve)),
            None => (&targets.resolve, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("paths"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: if resolve_target.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipelines.path_rasterization);
        pass.set_bind_group(0, &self.path_globals_bind_group, &[]);
        for op in &self.ops {
            if let Op::Paths { vertex_offset, vertex_bytes, vertices, group: its, .. } = op
                && *its == group
            {
                pass.set_vertex_buffer(0, self.instance_slice(*vertex_offset, *vertex_bytes));
                self.draw_calls.set(self.draw_calls.get() + 1);
                pass.draw(0..*vertices, 0..1);
            }
        }
    }

    /// Draw the offscreen part of a backdrop filter.
    fn encode_offscreen(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        op: &Op,
        backdrop_bind_group: &wgpu::BindGroup,
        copy_source: Option<&wgpu::Texture>,
    ) {
        match *op {
            Op::Backdrop {
                targets,
                uniforms,
                blurred,
                copy,
                copy_origin,
                copy_size,
            } => {
                let targets = &self.backdrop_targets[targets];
                let frame_bind_group = if copy {
                    None
                } else {
                    Some(&self.frame.as_ref().expect("frame target exists").3)
                };
                let level_view = |texture: &wgpu::Texture, level: u32| {
                    texture.create_view(&wgpu::TextureViewDescriptor {
                        base_mip_level: level,
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                };
                let mut record = uniforms;
                if copy {
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: copy_source.expect("copy-capable frame source"),
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: copy_origin[0],
                                y: copy_origin[1],
                                z: 0,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &targets.capture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: copy_size[0].max(1),
                            height: copy_size[1].max(1),
                            depth_or_array_layers: 1,
                        },
                    );
                    record += 1;
                }
                let mut pass = |label: &str,
                                view: &wgpu::TextureView,
                                source: &wgpu::BindGroup,
                                pipeline: &wgpu::RenderPipeline| {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some(label),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, source, &[]);
                    pass.set_bind_group(
                        2,
                        backdrop_bind_group,
                        &[record * self.uniform_stride as u32],
                    );
                    self.draw_calls.set(self.draw_calls.get() + 1);
                    pass.draw(0..4, 0..1);
                    record += 1;
                };
                let capture = &targets.capture;
                if let Some(frame_bind_group) = frame_bind_group {
                    pass(
                        "backdrop capture",
                        &level_view(capture, 0),
                        frame_bind_group,
                        &self.pipelines.backdrop_copy,
                    );
                }
                let mut from = 0;
                for level in reductions(targets.level) {
                    let source = self.texture_bind_group(
                        device,
                        &level_view(capture, from),
                        &self.samplers.mirror,
                    );
                    pass(
                        "backdrop reduce",
                        &level_view(capture, level as u32),
                        &source,
                        &self.pipelines.backdrop_reduce,
                    );
                    from = level as u32;
                }
                if blurred {
                    let blur = targets.blur.as_ref().expect("blur targets exist");
                    let sources = [
                        level_view(capture, targets.level as u32),
                        blur[0].create_view(&Default::default()),
                    ];
                    for (pass_index, source) in sources.iter().enumerate() {
                        let source = self.texture_bind_group(device, source, &self.samplers.mirror);
                        let target = blur[pass_index].create_view(&Default::default());
                        pass(
                            "backdrop blur",
                            &target,
                            &source,
                            &self.pipelines.backdrop_blur,
                        );
                    }
                }
            }
            Op::Draw { .. } | Op::Paths { .. } => {}
        }
    }

    /// Draw a path batch's or backdrop filter's result into the frame.
    fn encode_composite(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        op: &Op,
        backdrop_bind_group: &wgpu::BindGroup,
    ) {
        match *op {
            Op::Paths {
                sprite_offset,
                sprite_bytes,
                sprites,
                ..
            } => {
                let targets = self.path_targets.as_ref().expect("path targets exist");
                pass.set_pipeline(&self.pipelines.paths);
                pass.set_bind_group(1, &targets.bind_group, &[]);
                pass.set_vertex_buffer(0, self.instance_slice(sprite_offset, sprite_bytes));
                self.draw_calls.set(self.draw_calls.get() + 1);
                pass.draw(0..4, 0..sprites);
            }
            Op::Backdrop {
                targets,
                uniforms,
                blurred,
                ..
            } => {
                let targets = &self.backdrop_targets[targets];
                let reductions = reductions(targets.level).count() as u32;
                let record = uniforms + 1 + reductions + u32::from(blurred) * 2;
                let source = if blurred {
                    targets.blur.as_ref().expect("blur targets exist")[1]
                        .create_view(&Default::default())
                } else {
                    targets.capture.create_view(&wgpu::TextureViewDescriptor {
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                };
                let source = self.texture_bind_group(device, &source, &self.samplers.mirror);
                pass.set_pipeline(&self.pipelines.backdrop_composite);
                pass.set_bind_group(1, &source, &[]);
                pass.set_bind_group(
                    2,
                    backdrop_bind_group,
                    &[record * self.uniform_stride as u32],
                );
                self.draw_calls.set(self.draw_calls.get() + 1);
                pass.draw(0..4, 0..1);
            }
            Op::Draw { .. } => {}
        }
    }
}

/// Draws underlines offscreen and reads the pixels back: no app scenario
/// draws one yet, so this is what checks the underline pipeline.
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::{ContentMask, hsla, point, size};

    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 48;

    fn underline(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        wavy: bool,
        mask_right: f32,
    ) -> Underline {
        let px = ScaledPixels;
        Underline {
            order: 0,
            pad: 0,
            bounds: Bounds {
                origin: point(px(x), px(y)),
                size: size(px(width), px(height)),
            },
            content_mask: ContentMask {
                bounds: Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(mask_right), px(HEIGHT as f32)),
                },
            },
            color: hsla(0., 1., 0.5, 1.),
            thickness: px(2.),
            wavy: wavy as u32,
        }
    }

    /// The red channel of every pixel, row by row. The frame must look the
    /// same with instances in shared memory and without.
    fn draw(scene: &Scene) -> Option<Vec<u8>> {
        draw_glyphs(|_| (), scene)
    }

    /// [`draw`] with the tiles that `fill` puts into the atlas.
    fn draw_glyphs(fill: impl Fn(&WebAtlas), scene: &Scene) -> Option<Vec<u8>> {
        let draw_with = |scene, features| {
            let atlas = WebAtlas::new();
            fill(&atlas);
            draw_with(&atlas, scene, features)
        };
        let pixels = draw_with(scene, wgpu::Features::empty())?;
        if let Some(shared) = draw_with(scene, SharedBuffers::FEATURE) {
            assert!(shared == pixels, "shared memory changes the frame");
        }
        Some(pixels)
    }

    fn draw_with(
        atlas: &WebAtlas,
        scene: &Scene,
        required_features: wgpu::Features,
    ) -> Option<Vec<u8>> {
        draw_sized(atlas, scene, required_features, [WIDTH, HEIGHT], true)
    }

    fn metal(required_features: wgpu::Features) -> Option<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            futures::executor::block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) =
            futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features,
                ..Default::default()
            }))
            .ok()?;
        Some((adapter, device, queue))
    }

    fn color_target(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// The red channel of a frame of `size`, whose width is a multiple of 64.
    /// `copies` allows copies during rendering, not the final test readback.
    fn draw_sized(
        atlas: &WebAtlas,
        scene: &Scene,
        required_features: wgpu::Features,
        [width, height]: [u32; 2],
        copies: bool,
    ) -> Option<Vec<u8>> {
        let (adapter, device, queue) = metal(required_features)?;
        let mut renderer = SceneRenderer::new(&device, &adapter, wgpu::TextureFormat::Rgba8Unorm);
        let target = color_target(&device, [width, height]);
        let view = target.create_view(&Default::default());
        let frame = Size {
            width: DevicePixels(width as i32),
            height: DevicePixels(height as i32),
        };
        renderer.draw(
            &device,
            &queue,
            scene,
            atlas,
            frame,
            &view,
            copies.then_some(&target),
            false,
        );

        Some(read_pixels(&device, &queue, &target).chunks_exact(4).map(|pixel| pixel[0]).collect())
    }

    fn read_pixels(device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture) -> Vec<u8> {
        let (width, height) = (target.width(), target.height());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (width * 4 * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        queue.submit([encoder.finish()]);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.expect("map readback"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let bytes = readback
            .slice(..)
            .get_mapped_range()
            .expect("mapped readback");
        bytes.to_vec()
    }

    #[test]
    fn unchanged_mac_backdrops_do_not_write_uniforms_again() {
        assert_eq!(super::super::surface_usage(wgpu::TextureUsages::all()), wgpu::TextureUsages::RENDER_ATTACHMENT);
        let scenes = |shift: f32| {
            let frame = size(ScaledPixels(WIDTH as f32), ScaledPixels(HEIGHT as f32));
            let origin = point(ScaledPixels(0.), ScaledPixels(0.));
            let mask = ContentMask { bounds: Bounds { origin, size: frame } };
            let quad = |x, y, w, h| Quad {
                bounds: Bounds {
                    origin: point(ScaledPixels(x), ScaledPixels(y)),
                    size: size(ScaledPixels(w), ScaledPixels(h)),
                },
                content_mask: mask.clone(),
                ..Default::default()
            };
            let mut scene = Scene::default();
            scene.insert_primitive(Quad { background: hsla(0., 1., 0.5, 1.).into(), ..quad(0., 0., 28., 48.) });
            scene.insert_primitive(Quad { background: hsla(0.66, 1., 0.5, 1.).into(), ..quad(28., 0., 36., 48.) });
            scene.insert_primitive(Quad { backdrop_filter: [3., 1.2, 1.], ..quad(8. + shift, 2., 42., 32.) });
            scene.insert_primitive(Quad { backdrop_filter: [5., 1., 1.], ..quad(4., 20., 44., 23.) });
            scene.finish();
            scene
        };
        let still = scenes(0.);
        let moved = scenes(3.);
        let empty = Scene::default();
        let mut reference = None;
        for features in [wgpu::Features::empty(), SharedBuffers::FEATURE] {
            let Some((adapter, device, queue)) = metal(features) else {
                eprintln!("Metal device unavailable; skipped backdrop uniform test for {features:?}");
                return;
            };
            let mut renderer = SceneRenderer::new(&device, &adapter, wgpu::TextureFormat::Rgba8Unorm);
            let target = color_target(&device, [WIDTH, HEIGHT]);
            let view = target.create_view(&Default::default());
            let atlas = WebAtlas::new();
            let frame = size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32));
            let draw = |renderer: &mut SceneRenderer, scene: &Scene| {
                renderer.draw(&device, &queue, scene, &atlas, frame, &view, None, false);
            };
            draw(&mut renderer, &still);
            assert_eq!(renderer.backdrop_writes, 1);
            let usage = renderer.backdrop_buffer.as_ref().unwrap().0.usage();
            assert_eq!(usage.contains(wgpu::BufferUsages::MAP_WRITE), !features.is_empty());
            assert_eq!(usage.contains(wgpu::BufferUsages::COPY_DST), features.is_empty());
            draw(&mut renderer, &still);
            assert_eq!(renderer.backdrop_writes, 1, "identical bytes must not be uploaded again");
            let still_pixels = read_pixels(&device, &queue, &target);
            // Submit changed frames without a readback or a wait in between.
            draw(&mut renderer, &moved);
            draw(&mut renderer, &still);
            draw(&mut renderer, &moved);
            assert_eq!(renderer.backdrop_writes, 4);
            let moved_pixels = read_pixels(&device, &queue, &target);
            assert_ne!(moved_pixels, still_pixels);
            if let Some((still, moved)) = &reference {
                assert_eq!(&still_pixels, still);
                assert_eq!(&moved_pixels, moved);
            } else {
                reference = Some((still_pixels, moved_pixels));
            }
            assert!(renderer.frame.is_some());
            for _ in 0..=IDLE_TARGET_FRAMES {
                draw(&mut renderer, &empty);
            }
            assert!(renderer.frame.is_none());
            assert_eq!(renderer.backdrop_writes, 4);
            eprintln!("Metal {}: identical backdrop uniforms reused; moved cards rendered", adapter.get_info().name);
        }
    }

    #[test]
    fn drawing_after_an_idle_color_texture_drop_uses_the_new_pixels() {
        use crate::{AtlasKey, ImageId, PlatformAtlas, PolychromeSprite, RenderImageParams};
        use std::{borrow::Cow, time::Duration};

        let Some((adapter, device, queue)) = metal(wgpu::Features::empty()) else {
            eprintln!("no Metal adapter; skipped");
            return;
        };
        let atlas = WebAtlas::new();
        let start = crate::Instant::now();
        let insert = |id, bgra: [u8; 4]| {
            let edge = super::super::atlas::ATLAS_TEXTURE_SIZE;
            atlas.get_or_insert_with(&AtlasKey::Image(RenderImageParams { image_id: ImageId(id), frame_index: 0 }), &mut || {
                Ok(Some((size(DevicePixels(edge), DevicePixels(edge)), Cow::Owned(bgra.repeat((edge * edge) as usize)))))
            }).unwrap().unwrap()
        };
        let sprite = |tile| {
            let mut scene = Scene::default();
            let bounds = Bounds { origin: point(ScaledPixels(0.), ScaledPixels(0.)),
                size: size(ScaledPixels(WIDTH as f32), ScaledPixels(HEIGHT as f32)) };
            scene.insert_primitive(PolychromeSprite {
                order: 0, pad: 0, grayscale: false, opacity: 1., bounds,
                content_mask: ContentMask { bounds }, corner_radii: Default::default(), tile,
                glyph_edge_fade: [0.; 4],
            });
            scene.finish();
            scene
        };
        let mut renderer = SceneRenderer::new(&device, &adapter, wgpu::TextureFormat::Rgba8Unorm);
        let target = color_target(&device, [WIDTH, HEIGHT]);
        let view = target.create_view(&Default::default());
        let frame = size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32));
        let draw = |renderer: &mut SceneRenderer, scene: &Scene| {
            renderer.draw(&device, &queue, scene, &atlas, frame, &view, None, false);
        };
        let old = insert(1, [0, 0, 255, 255]);
        let slot = old.texture_id;
        draw(&mut renderer, &sprite(old));
        let center = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
        assert_eq!(&read_pixels(&device, &queue, &target)[center..center + 4], &[255, 0, 0, 255]);
        assert_eq!(renderer.memory_stats(&atlas).atlas_polychrome_bytes, 4 << 20);
        atlas.finish_frame_at(std::iter::empty(), start + Duration::from_secs(1));
        atlas.finish_frame_at(std::iter::empty(), start + Duration::from_secs(65));
        draw(&mut renderer, &Scene::default());
        assert_eq!(renderer.memory_stats(&atlas).atlas_polychrome_bytes, 0);

        let replacement = insert(2, [0, 255, 0, 255]);
        assert_eq!(replacement.texture_id, slot);
        draw(&mut renderer, &sprite(replacement));
        assert_eq!(&read_pixels(&device, &queue, &target)[center..center + 4], &[0, 255, 0, 255]);
        eprintln!("Metal {}: retired a 4 MiB color texture and drew new pixels in its slot", adapter.get_info().name);
    }

    /// Where a coordinate outside `0..length` falls on a line mirrored at its ends.
    fn mirrored(at: i32, length: i32) -> usize {
        let at = at.rem_euclid(2 * length);
        (if at < length { at } else { 2 * length - 1 - at }) as usize
    }

    /// `line` under a Gaussian that sees the line mirrored at its ends.
    fn blurred(line: &[f32], sigma: f32) -> Vec<f32> {
        let reach = (3. * sigma).ceil() as i32;
        let weights: Vec<f32> =
            (-reach..=reach).map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp()).collect();
        let sum: f32 = weights.iter().sum();
        let length = line.len() as i32;
        (0..length)
            .map(|x| {
                let seen = (-reach..=reach).zip(&weights);
                seen.map(|(i, weight)| line[mirrored(x + i, length)] * weight).sum::<f32>() / sum
            })
            .collect()
    }

    /// A backdrop filter looks like a Gaussian blur of what it covers, however
    /// far its capture is reduced for that and whichever way it is taken.
    #[test]
    fn a_backdrop_looks_like_an_exact_blur() {
        const FRAME: [u32; 2] = [512, 384];
        let quad = |[x, y, width, height]: [i32; 4]| {
            let px = |value: i32| ScaledPixels(value as f32);
            Quad {
                bounds: Bounds { origin: point(px(x), px(y)), size: size(px(width), px(height)) },
                content_mask: ContentMask {
                    bounds: Bounds {
                        origin: point(px(0), px(0)),
                        size: size(px(FRAME[0] as i32), px(FRAME[1] as i32)),
                    },
                },
                ..Default::default()
            }
        };
        // An edge from top to bottom, a bar across it, and strokes as thin as text.
        let mut shapes = vec![[0, 0, 210, 384], [210, 170, 302, 24]];
        shapes.extend((0..20).map(|stroke| [230 + stroke * 7, 220, 2, 90]));
        let below: Vec<f32> = (0..FRAME[0] * FRAME[1])
            .map(|at| {
                let (x, y) = ((at % FRAME[0]) as i32, (at / FRAME[0]) as i32);
                let inside = shapes.iter().any(|[left, top, width, height]| {
                    (*left..left + width).contains(&x) && (*top..top + height).contains(&y)
                });
                if inside { 255. } else { 0. }
            })
            .collect();
        // Small enough for a copy out of the target, and too large for it.
        let (small, large) = ([117, 90, 230, 181], [9, 6, 495, 371]);
        for (area, sigma) in [(small, 80.), (large, 40.), (small, 24.), (small, 10.), (small, 3.)] {
            let mut scene = Scene::default();
            for shape in &shapes {
                scene.insert_primitive(Quad {
                    background: hsla(0., 1., 0.5, 1.).into(),
                    ..quad(*shape)
                });
            }
            scene.insert_primitive(Quad { backdrop_filter: [sigma, 1., 1.], ..quad(area) });
            scene.finish();
            let atlas = WebAtlas::new();
            let [left, top, width, height] = area.map(|side| side as usize);
            let row = |y: usize| (top + y) * FRAME[0] as usize + left;
            let rows: Vec<_> =
                (0..height).map(|y| blurred(&below[row(y)..row(y) + width], sigma)).collect();
            let columns: Vec<_> = (0..width)
                .map(|x| blurred(&rows.iter().map(|row| row[x]).collect::<Vec<_>>(), sigma))
                .collect();
            for copies in [true, false] {
                let Some(red) = draw_sized(&atlas, &scene, wgpu::Features::empty(), FRAME, copies) else {
                    eprintln!("no Metal adapter; skipped");
                    return;
                };
                if let Some(shared) = draw_sized(&atlas, &scene, SharedBuffers::FEATURE, FRAME, copies) {
                    assert!(red == shared, "mapped memory changes the blur at sigma {sigma}, copies {copies}");
                } else {
                    eprintln!("Metal mappable primary buffers unavailable; skipped shared comparison");
                }
                let (mut most, mut sum) = (0f32, 0f32);
                for (x, column) in columns.iter().enumerate() {
                    for (y, exact) in column.iter().enumerate() {
                        let off = (red[row(y) + x] as f32 - exact).abs();
                        most = most.max(off);
                        sum += off;
                    }
                }
                let mean = sum / (width * height) as f32;
                eprintln!("sigma {sigma} over {width}x{height}, copies {copies}: off by {mean:.2}, at most {most:.1}");
                assert!(most <= 6. && mean <= 1., "sigma {sigma} over {width}x{height}, copies {copies}");
            }
        }
    }

    /// Glyphs whose rows end between words reach the atlas byte for byte.
    #[test]
    fn draws_glyphs_of_any_width() {
        let glyphs = [(5, 7, 3., 4.), (13, 3, 20., 9.), (1, 11, 50., 30.), (8, 8, 30., 30.)];
        let coverage = |glyph: usize, x: i32, y: i32| (40 + glyph as i32 * 31 + x * 7 + y * 13) as u8;
        let tile = |atlas: &WebAtlas, glyph: usize| {
            let (width, height, ..) = glyphs[glyph];
            let key = crate::RenderSvgParams {
                path: format!("glyph {glyph}").into(),
                size: size(DevicePixels(width), DevicePixels(height)),
            };
            let bytes = (0..height).flat_map(|y| (0..width).map(move |x| coverage(glyph, x, y)));
            let tile = crate::PlatformAtlas::get_or_insert_with(atlas, &key.into(), &mut || {
                Ok(Some((size(DevicePixels(width), DevicePixels(height)), bytes.clone().collect())))
            });
            tile.expect("the atlas has room").expect("the glyph has pixels")
        };
        let fill = |atlas: &WebAtlas| (0..glyphs.len()).for_each(|glyph| _ = tile(atlas, glyph));
        let placed = WebAtlas::new();
        let mut scene = Scene::default();
        for (glyph, &(width, height, x, y)) in glyphs.iter().enumerate() {
            let px = ScaledPixels;
            scene.insert_primitive(MonochromeSprite {
                order: 0,
                pad: 0,
                bounds: Bounds {
                    origin: point(px(x), px(y)),
                    size: size(px(width as f32), px(height as f32)),
                },
                content_mask: ContentMask {
                    bounds: Bounds {
                        origin: point(px(0.), px(0.)),
                        size: size(px(WIDTH as f32), px(HEIGHT as f32)),
                    },
                },
                color: hsla(0., 1., 0.5, 1.),
                tile: tile(&placed, glyph),
                transformation: Default::default(),
                glyph_highlight_bounds: Default::default(),
                glyph_highlight_color: Default::default(),
                glyph_highlight_offset: 0.,
                glyph_edge_fade: [0.; 4],
            });
        }
        scene.finish();
        let Some(pixels) = draw_glyphs(fill, &scene) else { return };
        for (glyph, &(width, height, left, top)) in glyphs.iter().enumerate() {
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                let at = (top as i32 + y) * WIDTH as i32 + left as i32 + x;
                assert_eq!(pixels[at as usize], coverage(glyph, x, y), "glyph {glyph} at {x},{y}");
            }
        }
    }

    #[test]
    fn sprites_are_packed_without_overlap() {
        let sprite = |x: f32, y: f32, width: f32, height: f32| PathSprite {
            bounds: Bounds {
                origin: point(ScaledPixels(x), ScaledPixels(y)),
                size: size(ScaledPixels(width), ScaledPixels(height)),
            },
            slot: Default::default(),
        };
        // Two small shapes in opposite corners of a window, and a wide one.
        let mut sprites =
            [sprite(30., 40., 28., 28.), sprite(2400., 1600., 26., 30.), sprite(0., 800., 90., 4.)];
        let [width, height] = pack(&mut sprites);
        assert!(width <= 90. && height <= 64., "{width} x {height}");
        let slots = sprites.map(|sprite| Bounds { origin: sprite.slot, size: sprite.bounds.size });
        for (ix, slot) in slots.iter().enumerate() {
            assert!(slot.origin.x.0 + slot.size.width.0 <= width);
            assert!(slot.origin.y.0 + slot.size.height.0 <= height);
            assert!(slots[ix + 1..].iter().all(|other| !other.intersects(slot)));
        }
    }

    /// Coverage is drawn at a slot and copied to the path's own place.
    #[test]
    fn draws_a_path_away_from_the_origin() {
        let px = crate::px;
        let mut path = crate::Path::new(point(px(40.), px(24.)));
        path.move_to(point(px(40.), px(24.)));
        path.line_to(point(px(60.), px(24.)));
        path.line_to(point(px(60.), px(40.)));
        path.line_to(point(px(40.), px(40.)));
        path.line_to(point(px(40.), px(24.)));
        path.color = hsla(0., 1., 0.5, 1.).into();
        let mut path = path.scale(1.);
        path.content_mask = ContentMask {
            bounds: Bounds {
                origin: point(ScaledPixels(0.), ScaledPixels(0.)),
                size: size(ScaledPixels(WIDTH as f32), ScaledPixels(HEIGHT as f32)),
            },
        };
        let mut scene = Scene::default();
        scene.insert_primitive(path);
        scene.finish();
        let Some(red) = draw(&scene) else {
            eprintln!("no Metal adapter; skipped");
            return;
        };
        let at = |x: u32, y: u32| red[(y * WIDTH + x) as usize];
        assert!(
            at(41, 25) > 240 && at(58, 38) > 240 && at(50, 32) > 240,
            "path filled"
        );
        assert!(at(38, 32) < 16 && at(62, 32) < 16 && at(50, 22) < 16 && at(50, 42) < 16);
        assert!(at(5, 5) < 16, "nothing drawn at the origin");
    }

    /// A filled rectangle as a path, `red` or black.
    fn block([x, y, width, height]: [f32; 4], red: bool) -> crate::Path<ScaledPixels> {
        let corner = |right: f32, down: f32| point(crate::px(x + right * width), crate::px(y + down * height));
        let mut path = crate::Path::new(corner(0., 0.));
        for (right, down) in [(1., 0.), (1., 1.), (0., 1.), (0., 0.)] {
            path.line_to(corner(right, down));
        }
        path.color = hsla(0., 1., if red { 0.5 } else { 0. }, 1.).into();
        let mut path = path.scale(1.);
        path.content_mask = ContentMask {
            bounds: Bounds {
                origin: point(ScaledPixels(0.), ScaledPixels(0.)),
                size: size(ScaledPixels(1024.), ScaledPixels(4096.)),
            },
        };
        path
    }

    #[test]
    fn paths_keep_their_order_among_other_things() {
        let mut scene = Scene::default();
        // Each lies over the one before, with an underline between them.
        scene.insert_primitive(block([4., 4., 40., 30.], true));
        scene.insert_primitive(underline(4., 10., 40., 6., false, WIDTH as f32));
        scene.insert_primitive(block([10., 8., 20., 20.], false));
        scene.insert_primitive(underline(12., 16., 10., 4., false, WIDTH as f32));
        scene.insert_primitive(block([16., 14., 4., 8.], false));
        scene.finish();
        let Some(red) = draw(&scene) else {
            eprintln!("no Metal adapter; skipped");
            return;
        };
        let at = |x: u32, y: u32| red[(y * WIDTH + x) as usize];
        assert!(at(6, 30) > 240 && at(40, 20) > 240, "the first");
        assert!(at(12, 10) < 16 && at(28, 26) < 16, "the second over it");
        assert!(at(13, 18) > 240, "the underline over that");
        assert!(at(17, 18) < 16 && at(18, 21) < 16, "the last over the underline");
        assert!(at(50, 40) < 16, "nothing beside them");
    }

    #[test]
    fn paths_too_tall_for_one_target_are_all_drawn() {
        const FRAME: [u32; 2] = [64, 3072];
        let mut scene = Scene::default();
        for row in 0..3 {
            let top = 1000. * row as f32;
            scene.insert_primitive(block([8., top, 40., 990.], true));
            scene.insert_primitive(underline(8., top, 4., 4., false, 64.));
            scene.insert_primitive(block([20., top + 20., 10., 900.], false));
        }
        scene.finish();
        let Some(red) = draw_sized(&WebAtlas::new(), &scene, wgpu::Features::empty(), FRAME, true) else {
            eprintln!("no Metal adapter; skipped");
            return;
        };
        let at = |x: u32, y: u32| red[(y * 64 + x) as usize];
        for row in 0..3 {
            let top = 1000 * row;
            assert!(at(12, top + 500) > 240 && at(44, top + 980) > 240, "row {row}");
            assert!(at(24, top + 500) < 16 && at(60, top + 500) < 16, "row {row}");
        }
    }

    #[test]
    fn draws_straight_wavy_and_clipped_underlines() {
        let mut scene = Scene::default();
        scene.insert_primitive(underline(10., 4., 40., 2., false, WIDTH as f32));
        scene.insert_primitive(underline(4., 16., 56., 8., true, WIDTH as f32));
        scene.insert_primitive(underline(10., 36., 40., 2., false, 20.));
        scene.finish();
        let Some(red) = draw(&scene) else {
            eprintln!("no Metal adapter; skipped");
            return;
        };
        let at = |x: u32, y: u32| red[(y * WIDTH + x) as usize];

        // Straight: fills its bounds and nothing around them.
        assert!(
            at(10, 4) > 240 && at(49, 5) > 240,
            "straight underline drawn"
        );
        assert!(at(9, 4) < 16 && at(50, 4) < 16 && at(30, 3) < 16 && at(30, 6) < 16);

        // Wavy: ink stays inside its bounds and its centre moves along x.
        let mut centres = Vec::new();
        for x in 4..60 {
            let column: Vec<(u32, u32)> = (0..HEIGHT)
                .map(|y| (y, at(x, y) as u32))
                .filter(|(y, _)| (14..26).contains(y))
                .collect();
            let ink: u32 = column.iter().map(|(_, red)| red).sum();
            assert!(ink > 200, "wavy underline has ink at x={x}");
            centres.push(column.iter().map(|(y, red)| y * red).sum::<u32>() as f32 / ink as f32);
        }
        assert!(
            (14..26).all(|y| at(2, y) < 16),
            "no ink left of the wavy underline"
        );
        let (low, high) = centres
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), c| (l.min(*c), h.max(*c)));
        assert!(high - low > 1.5, "wave moves: centres {low}..{high}");

        // Clipped: the content mask cuts it at x = 20.
        assert!(at(15, 36) > 240 && at(19, 37) > 240);
        assert!(
            at(20, 36) < 16 && at(40, 36) < 16,
            "content mask clips the underline"
        );
    }
}
