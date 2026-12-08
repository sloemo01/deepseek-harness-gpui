//! Scene drawing for [`super::GpuRenderer`]: the WebGL2 renderer's pipelines
//! (`platform/web/renderer.rs`) on `wgpu`, batch for batch.
//!
//! The frame is drawn into an intermediate texture, because backdrop filters
//! read back what is under them, then copied to the surface. Paths and
//! backdrop filters end the frame's render pass, draw offscreen, and resume it.

use super::atlas::{PendingUpload, TextureSpec, WebAtlas};
use crate::{
    AtlasTextureId, AtlasTextureKind, Background, Bounds, ContentMask, DevicePixels, Hsla,
    LinearColorStop, MonochromeSprite, Path, PolychromeSprite, PrimitiveBatch, Quad, ScaledPixels,
    Scene, Shadow, Size, TransformationMatrix, Underline,
};
use std::mem::{offset_of, size_of};
use wgpu::util::DeviceExt as _;

/// Format of the intermediate frame and of the offscreen targets.
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Path MSAA sample count, as in the WebGL2 renderer.
const PATH_SAMPLE_COUNT: u32 = 4;
/// Size of the shader's `Globals` uniform.
const GLOBALS_SIZE: usize = 48;
/// Path coverage targets grow in steps of this many device pixels, so a
/// moving path does not reallocate them every frame.
const PATH_TARGET_STEP: i32 = 256;
/// Drawn frames without a path, or without a backdrop filter, after which
/// the path targets, or the frame target, are freed.
const IDLE_TARGET_FRAMES: u32 = 10;
/// The longest side of a backdrop capture, in texels.
const MAX_BACKDROP_SIDE: i32 = 1024;
/// Size of the shader's `Backdrop` uniform.
const BACKDROP_UNIFORM_SIZE: usize = 112;

/// The shader's `Globals`: the target's viewport and window origin, and the
/// window rect the path coverage texture covers.
fn globals_bytes(viewport: [f32; 2], origin: [f32; 2], coverage: [f32; 4]) -> [u8; GLOBALS_SIZE] {
    let words = viewport
        .into_iter()
        .chain([0.; 2])
        .chain(origin)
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
    backdrop_blur: wgpu::RenderPipeline,
    backdrop_downsample_blur: wgpu::RenderPipeline,
    backdrop_composite: wgpu::RenderPipeline,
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
}

struct PathTargets {
    size: Size<DevicePixels>,
    msaa: Option<wgpu::TextureView>,
    resolve: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// A backdrop capture with its mip chain. Blurs too small to use a mip level
/// also keep the two small targets their blur alternates between.
struct BackdropTargets {
    capture_size: [i32; 2],
    blur_size: [i32; 2],
    level: i32,
    capture: wgpu::Texture,
    blur: Option<[wgpu::Texture; 2]>,
    used: bool,
}

/// What the frame draws, in order. Instance data lives in `instances` at
/// `offset`; paths and backdrops leave the main render pass.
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
    },
    Backdrop {
        targets: usize,
        /// First of this backdrop's uniform records: the copy, one per mip
        /// level, the two blur passes, then the composite.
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
    /// target, placed at the frame's path region.
    path_globals: wgpu::Buffer,
    path_globals_bind_group: wgpu::BindGroup,
    /// Union of this frame's path sprites, in device pixels.
    path_region: Option<Bounds<ScaledPixels>>,
    /// Drawn frames since the last one with a path.
    frames_without_paths: u32,
    /// Format of the surface, and of `frame`.
    surface_format: wgpu::TextureFormat,
    /// Drawn frames since the last one with a backdrop filter.
    frames_without_backdrops: u32,
    atlas_textures: [Vec<(wgpu::Texture, wgpu::BindGroup)>; 2],
    frame: Option<(
        Size<DevicePixels>,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::BindGroup,
    )>,
    path_targets: Option<PathTargets>,
    path_samples: u32,
    backdrop_targets: Vec<BackdropTargets>,
    instance_buffer: Option<wgpu::Buffer>,
    backdrop_buffer: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    uniform_stride: usize,
    instances: Vec<u8>,
    backdrop_uniforms: Vec<u8>,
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
                &[(Float32x4, offset_of!(PathSprite, bounds))],
                PATH_COMPOSITE_BLEND,
            )),
            backdrop_copy: pipeline(fullscreen(
                "backdrop_copy",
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
            backdrop_downsample_blur: pipeline(fullscreen(
                "backdrop_downsample_blur",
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
            path_region: None,
            frames_without_paths: 0,
            surface_format,
            frames_without_backdrops: 0,
            atlas_textures: [Vec::new(), Vec::new()],
            frame: None,
            path_targets: None,
            path_samples,
            backdrop_targets: Vec::new(),
            instance_buffer: None,
            backdrop_buffer: None,
            uniform_stride: BACKDROP_UNIFORM_SIZE.next_multiple_of(alignment),
            instances: Vec::new(),
            backdrop_uniforms: Vec::new(),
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
        atlas.take_pending(&mut self.pending_textures, &mut self.pending_uploads);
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
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&Default::default());
            let bind_group = self.texture_bind_group(device, &view, &self.samplers.linear);
            let textures = &mut self.atlas_textures[spec.id.kind as usize];
            debug_assert_eq!(textures.len(), spec.id.index as usize);
            textures.push((texture, bind_group));
        }
        for upload in self.pending_uploads.drain(..) {
            let (texture, _) =
                &self.atlas_textures[upload.texture.kind as usize][upload.texture.index as usize];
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

    /// Path coverage targets that hold `region`, the frame's path sprites:
    /// grown in steps, and reallocated smaller when they are over four times
    /// the area needed.
    fn ensure_path_targets(&mut self, device: &wgpu::Device, region: Bounds<ScaledPixels>) {
        let step = |length: f32| {
            ((length.ceil() as i32).max(1) + PATH_TARGET_STEP - 1) / PATH_TARGET_STEP
                * PATH_TARGET_STEP
        };
        let needed = Size {
            width: DevicePixels(step(region.size.width.0)),
            height: DevicePixels(step(region.size.height.0)),
        };
        if self.path_targets.as_ref().is_some_and(|targets| {
            let area = |size: Size<DevicePixels>| size.width.0 as i64 * size.height.0 as i64;
            targets.size.width >= needed.width
                && targets.size.height >= needed.height
                && area(targets.size) <= 4 * area(needed)
        }) {
            return;
        }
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
            .position(|t| !t.used && t.capture_size == capture_size && t.level == level)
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
                    blur: (level == 0).then(|| {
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
        let pass_sigma = |pass: usize| sigma / (span[pass] * steps[pass][pass]);
        let fused = sigma > 0.0 && level > 0;
        if fused {
            self.push_backdrop_uniform(
                full,
                [0.; 4],
                steps[0],
                pass_sigma(0),
                2f32.powi(level),
                None,
            );
        } else {
            for _ in 1..=level {
                self.push_backdrop_uniform(full, [0., 0., 1., 1.], [0.; 2], 0., 0., None);
            }
        }
        if sigma > 0.0 && !fused {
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
            if fused { steps[1] } else { [0.; 2] },
            if fused { pass_sigma(1) } else { 0. },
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
        self.path_vertices.clear();
        for path in paths {
            let bounds = path.clipped_bounds();
            self.path_vertices
                .extend(path.vertices.iter().map(|vertex| PathRasterizationVertex {
                    xy_position: [vertex.xy_position.x.0, vertex.xy_position.y.0],
                    st_position: [vertex.st_position.x, vertex.st_position.y],
                    color: path.color,
                    bounds: bounds.clone(),
                }));
        }
        // Every pixel of the coverage must be copied once: disjoint
        // same-order paths copy their own bounds, mixed orders one span.
        self.path_sprites.clear();
        let first = &paths[0];
        if paths.last().is_some_and(|last| last.order == first.order) {
            for path in paths {
                // Edge pixels are only partly covered, and their centers can
                // lie outside the path's own bounds.
                let mut bounds = pixel_bounds(path.clipped_bounds());
                while let Some(ix) = self
                    .path_sprites
                    .iter()
                    .position(|sprite| sprite.bounds.intersects(&bounds))
                {
                    bounds = bounds.union(&self.path_sprites.swap_remove(ix).bounds);
                }
                self.path_sprites.push(PathSprite { bounds });
            }
        } else {
            let mut bounds = first.clipped_bounds();
            for path in &paths[1..] {
                bounds = bounds.union(&path.clipped_bounds());
            }
            self.path_sprites.push(PathSprite {
                bounds: pixel_bounds(bounds),
            });
        }
        for sprite in &self.path_sprites {
            self.path_region = Some(match self.path_region {
                Some(region) => region.union(&sprite.bounds),
                None => sprite.bounds,
            });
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
        self.path_region = None;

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
        let mut coverage = [0.; 4];
        if let Some(region) = self.path_region {
            self.frames_without_paths = 0;
            self.ensure_path_targets(device, region);
            let target = self.path_targets.as_ref().expect("path targets exist").size;
            coverage = [
                region.origin.x.0,
                region.origin.y.0,
                target.width.0 as f32,
                target.height.0 as f32,
            ];
            queue.write_buffer(
                &self.path_globals,
                0,
                &globals_bytes(
                    [coverage[2], coverage[3]],
                    [coverage[0], coverage[1]],
                    [0.; 4],
                ),
            );
        } else {
            self.frames_without_paths = self.frames_without_paths.saturating_add(1);
            if self.frames_without_paths > IDLE_TARGET_FRAMES {
                self.path_targets = None;
            }
        }
        queue.write_buffer(
            &self.globals,
            0,
            &globals_bytes(viewport, [0.; 2], coverage),
        );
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
        Self::upload(
            device,
            queue,
            &mut self.instance_buffer,
            &self.instances,
            wgpu::BufferUsages::VERTEX,
        );
        let (mut backdrop_buffer, old_bind_group) = self.backdrop_buffer.take().unzip();
        let grew = Self::upload(
            device,
            queue,
            &mut backdrop_buffer,
            &self.backdrop_uniforms,
            wgpu::BufferUsages::UNIFORM,
        );
        let backdrop_buffer = backdrop_buffer.expect("backdrop buffer exists");
        let backdrop_bind_group = match (grew, old_bind_group) {
            (false, Some(bind_group)) => bind_group,
            _ => device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("backdrop"),
                layout: &self.layouts.backdrop,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &backdrop_buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(BACKDROP_UNIFORM_SIZE as u64),
                    }),
                }],
            }),
        };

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
        loop {
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("frame"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &frame_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if resume.is_some() {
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
                    self.encode_composite(device, &mut pass, &self.ops[op], &backdrop_bind_group);
                }
                while let Some(op) = self.ops.get(index) {
                    if !matches!(op, Op::Draw { .. }) {
                        break;
                    }
                    self.encode_draw(&mut pass, op);
                    index += 1;
                }
            }
            let Some(op) = self.ops.get(index) else {
                break;
            };
            self.encode_offscreen(device, &mut encoder, op, &backdrop_bind_group, copy_source);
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
        self.backdrop_buffer = Some((backdrop_buffer, backdrop_bind_group));
    }

    /// GPU memory held right now, split by texture and buffer kind.
    pub(super) fn memory_stats(&self, atlas: &WebAtlas) -> MemoryStats {
        let atlas_stats = atlas.stats();
        let mut stats = MemoryStats {
            scratch_capacity_bytes: self.instances.capacity()
                + self.backdrop_uniforms.capacity()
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
            .map_or(0, |b| b.size() as usize);
        stats.uniform_buffer_bytes = self.globals.size() as usize
            + self.path_globals.size() as usize
            + self
                .backdrop_buffer
                .as_ref()
                .map_or(0, |(buffer, _)| buffer.size() as usize);
        stats
    }

    /// Counters in the WebGL2 renderer's terms, for the same smoke tests.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn stats(&self, atlas: &WebAtlas) -> crate::platform::web::RendererStats {
        let memory = self.memory_stats(atlas);
        crate::platform::web::RendererStats {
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
            let (_, bind_group) = &self.atlas_textures[id.kind as usize][id.index as usize];
            pass.set_bind_group(1, bind_group, &[]);
        }
        pass.set_vertex_buffer(0, self.instance_slice(*offset, *bytes));
        self.draw_calls.set(self.draw_calls.get() + 1);
        pass.draw(0..4, 0..*instances);
    }

    /// Draw the offscreen part of a path batch or backdrop filter.
    fn encode_offscreen(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        op: &Op,
        backdrop_bind_group: &wgpu::BindGroup,
        copy_source: Option<&wgpu::Texture>,
    ) {
        match *op {
            Op::Paths {
                vertex_offset,
                vertex_bytes,
                vertices,
                ..
            } => {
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
                pass.set_vertex_buffer(0, self.instance_slice(vertex_offset, vertex_bytes));
                self.draw_calls.set(self.draw_calls.get() + 1);
                pass.draw(0..vertices, 0..1);
            }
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
                let fused = blurred && targets.level > 0;
                if fused {
                    let source = self.texture_bind_group(
                        device,
                        &level_view(capture, 0),
                        &self.samplers.mirror,
                    );
                    pass(
                        "backdrop downsample blur",
                        &level_view(capture, targets.level as u32),
                        &source,
                        &self.pipelines.backdrop_downsample_blur,
                    );
                } else {
                    for level in 1..=targets.level as u32 {
                        let source = self.texture_bind_group(
                            device,
                            &level_view(capture, level - 1),
                            &self.samplers.mirror,
                        );
                        pass(
                            "backdrop mip",
                            &level_view(capture, level),
                            &source,
                            &self.pipelines.backdrop_copy,
                        );
                    }
                }
                if blurred && !fused {
                    let blur = targets.blur.as_ref().expect("full-size blur targets exist");
                    let sources = [
                        level_view(capture, 0),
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
            Op::Draw { .. } => {}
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
                let fused = blurred && targets.level > 0;
                let blur_records = u32::from(blurred && !fused) * 2;
                let mip_records = if fused { 1 } else { targets.level as u32 };
                let record = uniforms + 1 + mip_records + blur_records;
                let source = if fused {
                    targets.capture.create_view(&wgpu::TextureViewDescriptor {
                        base_mip_level: targets.level as u32,
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                } else if blurred {
                    targets.blur.as_ref().expect("full-size blur targets exist")[1]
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

    /// The red channel of every pixel, row by row.
    fn draw(scene: &Scene) -> Option<Vec<u8>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            futures::executor::block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) =
            futures::executor::block_on(adapter.request_device(&Default::default())).ok()?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = SceneRenderer::new(&device, &adapter, format);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test target"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&Default::default());
        let frame = Size {
            width: DevicePixels(WIDTH as i32),
            height: DevicePixels(HEIGHT as i32),
        };
        renderer.draw(
            &device,
            &queue,
            scene,
            &WebAtlas::new(),
            frame,
            &view,
            Some(&target),
        );

        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (WIDTH * 4 * HEIGHT) as u64,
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
                    bytes_per_row: Some(WIDTH * 4),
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
        Some(bytes.chunks(4).map(|pixel| pixel[0]).collect())
    }

    /// The path coverage target covers only the frame's path region, so a
    /// path away from the origin checks the region's offset.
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
