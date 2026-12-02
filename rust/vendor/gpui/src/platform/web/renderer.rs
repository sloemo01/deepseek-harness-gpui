use super::{
    atlas::{PendingUpload, TextureSpec, WebAtlas},
    shaders,
};
use crate::{
    AtlasTextureId, AtlasTextureKind, Background, Bounds, DevicePixels, LinearColorStop,
    MonochromeSprite, Path, PolychromeSprite, PrimitiveBatch, Quad, ScaledPixels, Scene, Shadow,
    Size, Underline,
};
use glow::HasContext as _;
use std::mem::{offset_of, size_of};

/// Font gamma used by the native renderers when `ZED_FONTS_GAMMA` is unset.
const FONTS_GAMMA: f32 = 1.8;
/// Grayscale contrast boost used by the native renderers by default.
const GRAYSCALE_ENHANCED_CONTRAST: f32 = 1.0;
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

/// Path MSAA sample count requested from WebGL2 (clamped to `MAX_SAMPLES`).
const PATH_SAMPLE_COUNT: i32 = 4;

/// Per-frame renderer counters, exposed for memory and performance smoke tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct RendererStats {
    /// Frames drawn since the renderer was created.
    pub frames: u64,
    /// Draw calls issued for the most recent frame.
    pub draw_calls: u32,
    /// Instance and vertex bytes uploaded for the most recent frame.
    pub uploaded_bytes: usize,
    /// Bytes of GPU buffer storage currently allocated for instance data.
    pub gpu_buffer_bytes: usize,
    /// Bytes of GPU texture storage held by atlas textures.
    pub gpu_atlas_texture_bytes: usize,
    /// Bytes of GPU storage held by the path intermediate targets.
    pub gpu_path_target_bytes: usize,
    /// Bytes of GPU storage held by backdrop filter intermediate targets.
    pub gpu_backdrop_target_bytes: usize,
    /// Capacity in bytes of the renderer's reusable CPU scratch buffers.
    pub scratch_capacity_bytes: usize,
    /// Atlas textures per kind: monochrome, polychrome.
    pub atlas_textures: [usize; 2],
    /// Resident atlas tiles.
    pub atlas_tiles: usize,
    /// Atlas tiles evicted since startup.
    pub atlas_evicted_tiles: u64,
}

/// Global, gamma ratios for brightening/darkening glyph edges; identical to the
/// table in `platform/blade/blade_renderer.rs`.
fn gamma_ratios(gamma: f32) -> [f32; 4] {
    const GAMMA_INCORRECT_TARGET_RATIOS: [[f32; 4]; 13] = [
        [0.0000 / 4.0, 0.0000 / 4.0, 0.0000 / 4.0, 0.0000 / 4.0],
        [0.0166 / 4.0, -0.0807 / 4.0, 0.2227 / 4.0, -0.0751 / 4.0],
        [0.0350 / 4.0, -0.1760 / 4.0, 0.4325 / 4.0, -0.1370 / 4.0],
        [0.0543 / 4.0, -0.2821 / 4.0, 0.6302 / 4.0, -0.1876 / 4.0],
        [0.0739 / 4.0, -0.3963 / 4.0, 0.8167 / 4.0, -0.2287 / 4.0],
        [0.0933 / 4.0, -0.5161 / 4.0, 0.9926 / 4.0, -0.2616 / 4.0],
        [0.1121 / 4.0, -0.6395 / 4.0, 1.1588 / 4.0, -0.2877 / 4.0],
        [0.1300 / 4.0, -0.7649 / 4.0, 1.3159 / 4.0, -0.3080 / 4.0],
        [0.1469 / 4.0, -0.8911 / 4.0, 1.4644 / 4.0, -0.3234 / 4.0],
        [0.1627 / 4.0, -1.0170 / 4.0, 1.6051 / 4.0, -0.3347 / 4.0],
        [0.1773 / 4.0, -1.1420 / 4.0, 1.7385 / 4.0, -0.3426 / 4.0],
        [0.1908 / 4.0, -1.2652 / 4.0, 1.8650 / 4.0, -0.3476 / 4.0],
        [0.2031 / 4.0, -1.3864 / 4.0, 1.9851 / 4.0, -0.3501 / 4.0],
    ];
    const NORM13: f32 = ((0x10000 as f64) / (255.0 * 255.0) * 4.0) as f32;
    const NORM24: f32 = ((0x100 as f64) / (255.0) * 4.0) as f32;
    let index = ((gamma * 10.0).round() as usize).clamp(10, 22) - 10;
    let ratios = GAMMA_INCORRECT_TARGET_RATIOS[index];
    [
        ratios[0] * NORM13,
        ratios[1] * NORM24,
        ratios[2] * NORM13,
        ratios[3] * NORM24,
    ]
}

/// One vertex of the path rasterization pass; mirrors
/// `PathRasterizationVertex` in the blade renderer.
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

#[derive(Clone, Copy)]
enum AttributeType {
    Float(i32),
    Int(i32),
    Uint(i32),
    UnsignedByte,
}

struct Attribute {
    location: u32,
    ty: AttributeType,
    offset: usize,
}

const fn float(location: u32, components: i32, offset: usize) -> Attribute {
    Attribute {
        location,
        ty: AttributeType::Float(components),
        offset,
    }
}

const fn int(location: u32, components: i32, offset: usize) -> Attribute {
    Attribute {
        location,
        ty: AttributeType::Int(components),
        offset,
    }
}

const fn uint(location: u32, components: i32, offset: usize) -> Attribute {
    Attribute {
        location,
        ty: AttributeType::Uint(components),
        offset,
    }
}

const fn byte(location: u32, offset: usize) -> Attribute {
    Attribute {
        location,
        ty: AttributeType::UnsignedByte,
        offset,
    }
}

/// Attributes for a `Background` that starts at `base` within its struct.
fn background_attributes(first_location: u32, base: usize) -> [Attribute; 7] {
    let stop =
        |index: usize| base + offset_of!(Background, colors) + index * size_of::<LinearColorStop>();
    [
        uint(first_location, 2, base + offset_of!(Background, tag)),
        float(first_location + 1, 4, base + offset_of!(Background, solid)),
        float(
            first_location + 2,
            1,
            base + offset_of!(Background, gradient_angle_or_pattern_height),
        ),
        float(
            first_location + 3,
            4,
            stop(0) + offset_of!(LinearColorStop, color),
        ),
        float(
            first_location + 4,
            1,
            stop(0) + offset_of!(LinearColorStop, percentage),
        ),
        float(
            first_location + 5,
            4,
            stop(1) + offset_of!(LinearColorStop, color),
        ),
        float(
            first_location + 6,
            1,
            stop(1) + offset_of!(LinearColorStop, percentage),
        ),
    ]
}

/// A linked program with a VAO describing its instance (or vertex) layout
/// and a reusable GPU buffer that grows geometrically.
struct Pipeline {
    program: glow::Program,
    vao: glow::VertexArray,
    buffer: glow::Buffer,
    buffer_capacity: usize,
    viewport_size: Option<glow::UniformLocation>,
    premultiplied_alpha: Option<glow::UniformLocation>,
    sprite: Option<glow::UniformLocation>,
    gamma_ratios: Option<glow::UniformLocation>,
    grayscale_enhanced_contrast: Option<glow::UniformLocation>,
}

unsafe fn compile_program(gl: &glow::Context, vertex: &str, fragment: &str) -> glow::Program {
    unsafe {
        let program = gl.create_program().expect("create_program failed");
        let mut shaders = Vec::with_capacity(2);
        for (kind, body) in [
            (glow::VERTEX_SHADER, vertex),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind).expect("create_shader failed");
            let source = format!("{}{}", shaders::COMMON, body);
            gl.shader_source(shader, &source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                panic!(
                    "web renderer shader compilation failed: {}",
                    gl.get_shader_info_log(shader)
                );
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            panic!(
                "web renderer program link failed: {}",
                gl.get_program_info_log(program)
            );
        }
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        program
    }
}

impl Pipeline {
    unsafe fn new(
        gl: &glow::Context,
        vertex: &str,
        fragment: &str,
        stride: usize,
        attributes: &[Attribute],
        instanced: bool,
    ) -> Self {
        unsafe {
            let program = compile_program(gl, vertex, fragment);
            let vao = gl
                .create_vertex_array()
                .expect("create_vertex_array failed");
            let buffer = gl.create_buffer().expect("create_buffer failed");
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            let stride = stride as i32;
            for attribute in attributes {
                gl.enable_vertex_attrib_array(attribute.location);
                let offset = attribute.offset as i32;
                match attribute.ty {
                    AttributeType::Float(size) => gl.vertex_attrib_pointer_f32(
                        attribute.location,
                        size,
                        glow::FLOAT,
                        false,
                        stride,
                        offset,
                    ),
                    AttributeType::Int(size) => gl.vertex_attrib_pointer_i32(
                        attribute.location,
                        size,
                        glow::INT,
                        stride,
                        offset,
                    ),
                    AttributeType::Uint(size) => gl.vertex_attrib_pointer_i32(
                        attribute.location,
                        size,
                        glow::UNSIGNED_INT,
                        stride,
                        offset,
                    ),
                    AttributeType::UnsignedByte => gl.vertex_attrib_pointer_i32(
                        attribute.location,
                        1,
                        glow::UNSIGNED_BYTE,
                        stride,
                        offset,
                    ),
                }
                if instanced {
                    gl.vertex_attrib_divisor(attribute.location, 1);
                }
            }
            gl.bind_vertex_array(None);
            let uniform = |name: &str| gl.get_uniform_location(program, name);
            Self {
                viewport_size: uniform("u_viewport_size"),
                premultiplied_alpha: uniform("u_premultiplied_alpha"),
                sprite: uniform("u_sprite"),
                gamma_ratios: uniform("u_gamma_ratios"),
                grayscale_enhanced_contrast: uniform("u_grayscale_enhanced_contrast"),
                program,
                vao,
                buffer,
                buffer_capacity: 0,
            }
        }
    }

    /// Binds the pipeline and uploads `bytes` into its buffer, growing the
    /// GPU allocation geometrically.
    unsafe fn bind_with_data(&mut self, gl: &glow::Context, viewport: [f32; 2], bytes: &[u8]) {
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.viewport_size.as_ref(), viewport[0], viewport[1]);
            gl.uniform_1_i32(self.premultiplied_alpha.as_ref(), 0);
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            if bytes.len() > self.buffer_capacity {
                let capacity = bytes.len().next_power_of_two().max(4096);
                gl.buffer_data_size(glow::ARRAY_BUFFER, capacity as i32, glow::DYNAMIC_DRAW);
                self.buffer_capacity = capacity;
            }
            gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, 0, bytes);
        }
    }
}

fn as_bytes<T>(items: &[T]) -> &[u8] {
    // SAFETY: only `#[repr(C)]` scene primitives built from 4-byte fields
    // (plus `PolychromeSprite`'s explicitly padded bool) are passed here.
    unsafe { std::slice::from_raw_parts(items.as_ptr().cast::<u8>(), std::mem::size_of_val(items)) }
}

struct PathTargets {
    size: Size<DevicePixels>,
    texture: glow::Texture,
    framebuffer: glow::Framebuffer,
    msaa: Option<(glow::Renderbuffer, glow::Framebuffer)>,
}

/// The longest side of a backdrop capture, in texels.
const MAX_BACKDROP_SIDE: i32 = 1024;

/// A backdrop capture with its mip chain, and the two small targets its blur
/// alternates between. Every blurred surface on screen keeps its own.
struct BackdropTargets {
    capture_size: [i32; 2],
    blur_size: [i32; 2],
    level: i32,
    /// The capture, then the two blur targets.
    textures: [glow::Texture; 3],
    framebuffers: [glow::Framebuffer; 3],
    used: bool,
}

impl BackdropTargets {
    unsafe fn new(gl: &glow::Context, capture_size: [i32; 2], level: i32) -> Self {
        let blur_size = capture_size.map(|side| (side >> level).max(1));
        let targets = [(capture_size, level + 1), (blur_size, 1), (blur_size, 1)].map(
            |(size, levels)| unsafe {
                let texture = gl.create_texture().expect("create backdrop texture");
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_storage_2d(glow::TEXTURE_2D, levels, glow::RGBA8, size[0], size[1]);
                for (parameter, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_NEAREST),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::MIRRORED_REPEAT),
                    (glow::TEXTURE_WRAP_T, glow::MIRRORED_REPEAT),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
                }
                let framebuffer = gl
                    .create_framebuffer()
                    .expect("create backdrop framebuffer");
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(framebuffer));
                gl.framebuffer_texture_2d(
                    glow::DRAW_FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                (texture, framebuffer)
            },
        );
        Self {
            capture_size,
            blur_size,
            level,
            textures: targets.map(|(texture, _)| texture),
            framebuffers: targets.map(|(_, framebuffer)| framebuffer),
            used: true,
        }
    }

    fn bytes(&self) -> usize {
        let texels = |[width, height]: [i32; 2]| width as usize * height as usize;
        let capture: usize = (0..=self.level)
            .map(|level| texels(self.capture_size.map(|side| (side >> level).max(1))))
            .sum();
        4 * (capture + 2 * texels(self.blur_size))
    }

    unsafe fn delete(self, gl: &glow::Context) {
        unsafe {
            for texture in self.textures {
                gl.delete_texture(texture);
            }
            for framebuffer in self.framebuffers {
                gl.delete_framebuffer(framebuffer);
            }
        }
    }
}

struct Pipelines {
    quads: Pipeline,
    shadows: Pipeline,
    underlines: Pipeline,
    mono_sprites: Pipeline,
    poly_sprites: Pipeline,
    path_rasterization: Pipeline,
    paths: Pipeline,
}

/// WebGL2 scene renderer.
pub(crate) struct WebRenderer {
    gl: glow::Context,
    pipelines: Pipelines,
    textures: [Vec<glow::Texture>; 2],
    atlas_texture_bytes: usize,
    path_targets: Option<PathTargets>,
    backdrop_targets: Vec<BackdropTargets>,
    backdrop_program: Option<glow::Program>,
    path_samples: i32,
    gamma_ratios: [f32; 4],
    pending_textures: Vec<TextureSpec>,
    pending_uploads: Vec<PendingUpload>,
    path_vertices: Vec<PathRasterizationVertex>,
    path_sprites: Vec<PathSprite>,
    stats: RendererStats,
}

impl WebRenderer {
    pub(crate) fn new(context: web_sys::WebGl2RenderingContext) -> Self {
        let gl = glow::Context::from_webgl2_context(context);
        unsafe {
            let max_samples = gl.get_parameter_i32(glow::MAX_SAMPLES);
            let quad_stride = size_of::<Quad>();
            let quad_background = offset_of!(Quad, background);
            let mut quad_attributes = vec![
                uint(0, 1, offset_of!(Quad, border_style)),
                float(1, 4, offset_of!(Quad, bounds)),
                float(2, 4, offset_of!(Quad, content_mask)),
            ];
            quad_attributes.extend(background_attributes(3, quad_background));
            quad_attributes.extend([
                float(10, 4, offset_of!(Quad, border_color)),
                float(11, 4, offset_of!(Quad, corner_radii)),
                float(12, 4, offset_of!(Quad, border_widths)),
                uint(13, 1, offset_of!(Quad, smooth_corners)),
            ]);
            let quads = Pipeline::new(
                &gl,
                shaders::QUAD_VERTEX,
                shaders::QUAD_FRAGMENT,
                quad_stride,
                &quad_attributes,
                true,
            );
            let shadows = Pipeline::new(
                &gl,
                shaders::SHADOW_VERTEX,
                shaders::SHADOW_FRAGMENT,
                size_of::<Shadow>(),
                &[
                    float(0, 1, offset_of!(Shadow, blur_radius)),
                    float(1, 4, offset_of!(Shadow, bounds)),
                    float(2, 4, offset_of!(Shadow, corner_radii)),
                    float(3, 4, offset_of!(Shadow, content_mask)),
                    float(4, 4, offset_of!(Shadow, color)),
                    uint(5, 1, offset_of!(Shadow, smooth_corners)),
                    float(6, 4, offset_of!(Shadow, interior)),
                    float(7, 4, offset_of!(Shadow, inset_hole)),
                    uint(8, 1, offset_of!(Shadow, inset)),
                ],
                true,
            );
            let underlines = Pipeline::new(
                &gl,
                shaders::UNDERLINE_VERTEX,
                shaders::UNDERLINE_FRAGMENT,
                size_of::<Underline>(),
                &[
                    float(0, 4, offset_of!(Underline, bounds)),
                    float(1, 4, offset_of!(Underline, content_mask)),
                    float(2, 4, offset_of!(Underline, color)),
                    float(3, 1, offset_of!(Underline, thickness)),
                    uint(4, 1, offset_of!(Underline, wavy)),
                ],
                true,
            );
            let mono_sprites = Pipeline::new(
                &gl,
                shaders::MONO_SPRITE_VERTEX,
                shaders::MONO_SPRITE_FRAGMENT,
                size_of::<MonochromeSprite>(),
                &[
                    float(0, 4, offset_of!(MonochromeSprite, bounds)),
                    float(1, 4, offset_of!(MonochromeSprite, content_mask)),
                    float(2, 4, offset_of!(MonochromeSprite, color)),
                    int(3, 4, offset_of!(MonochromeSprite, tile.bounds)),
                    float(
                        4,
                        4,
                        offset_of!(MonochromeSprite, transformation.rotation_scale),
                    ),
                    float(
                        5,
                        2,
                        offset_of!(MonochromeSprite, transformation.translation),
                    ),
                    float(6, 4, offset_of!(MonochromeSprite, glyph_highlight_bounds)),
                    float(7, 4, offset_of!(MonochromeSprite, glyph_highlight_color)),
                    float(8, 1, offset_of!(MonochromeSprite, glyph_highlight_offset)),
                    float(9, 4, offset_of!(MonochromeSprite, glyph_edge_fade)),
                ],
                true,
            );
            let poly_sprites = Pipeline::new(
                &gl,
                shaders::POLY_SPRITE_VERTEX,
                shaders::POLY_SPRITE_FRAGMENT,
                size_of::<PolychromeSprite>(),
                &[
                    byte(0, offset_of!(PolychromeSprite, grayscale)),
                    float(1, 1, offset_of!(PolychromeSprite, opacity)),
                    float(2, 4, offset_of!(PolychromeSprite, bounds)),
                    float(3, 4, offset_of!(PolychromeSprite, content_mask)),
                    float(4, 4, offset_of!(PolychromeSprite, corner_radii)),
                    int(5, 4, offset_of!(PolychromeSprite, tile.bounds)),
                    float(6, 4, offset_of!(PolychromeSprite, glyph_edge_fade)),
                ],
                true,
            );
            let mut path_attributes = vec![
                float(0, 2, offset_of!(PathRasterizationVertex, xy_position)),
                float(1, 2, offset_of!(PathRasterizationVertex, st_position)),
            ];
            path_attributes.extend(background_attributes(
                2,
                offset_of!(PathRasterizationVertex, color),
            ));
            path_attributes.push(float(9, 4, offset_of!(PathRasterizationVertex, bounds)));
            let path_rasterization = Pipeline::new(
                &gl,
                shaders::PATH_RASTER_VERTEX,
                shaders::PATH_RASTER_FRAGMENT,
                size_of::<PathRasterizationVertex>(),
                &path_attributes,
                false,
            );
            let paths = Pipeline::new(
                &gl,
                shaders::PATH_VERTEX,
                shaders::PATH_FRAGMENT,
                size_of::<PathSprite>(),
                &[float(0, 4, offset_of!(PathSprite, bounds))],
                true,
            );
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            Self {
                gl,
                pipelines: Pipelines {
                    quads,
                    shadows,
                    underlines,
                    mono_sprites,
                    poly_sprites,
                    path_rasterization,
                    paths,
                },
                textures: [Vec::new(), Vec::new()],
                atlas_texture_bytes: 0,
                path_targets: None,
                backdrop_targets: Vec::new(),
                backdrop_program: None,
                path_samples: PATH_SAMPLE_COUNT.min(max_samples.max(0)),
                gamma_ratios: gamma_ratios(FONTS_GAMMA),
                pending_textures: Vec::new(),
                pending_uploads: Vec::new(),
                path_vertices: Vec::new(),
                path_sprites: Vec::new(),
                stats: RendererStats::default(),
            }
        }
    }

    pub(crate) fn stats(&self, atlas: &WebAtlas) -> RendererStats {
        let atlas_stats = atlas.stats();
        let pipelines = [
            &self.pipelines.quads,
            &self.pipelines.shadows,
            &self.pipelines.underlines,
            &self.pipelines.mono_sprites,
            &self.pipelines.poly_sprites,
            &self.pipelines.path_rasterization,
            &self.pipelines.paths,
        ];
        let path_target_bytes = self.path_targets.as_ref().map_or(0, |targets| {
            let pixels = targets.size.width.0 as usize * targets.size.height.0 as usize;
            pixels * 4 * (1 + targets.msaa.is_some() as usize * self.path_samples as usize)
        });
        RendererStats {
            gpu_buffer_bytes: pipelines.iter().map(|p| p.buffer_capacity).sum(),
            gpu_atlas_texture_bytes: self.atlas_texture_bytes,
            gpu_path_target_bytes: path_target_bytes,
            gpu_backdrop_target_bytes: self
                .backdrop_targets
                .iter()
                .map(BackdropTargets::bytes)
                .sum(),
            scratch_capacity_bytes: self.path_vertices.capacity()
                * size_of::<PathRasterizationVertex>()
                + self.path_sprites.capacity() * size_of::<PathSprite>()
                + self.pending_textures.capacity() * size_of::<TextureSpec>()
                + self.pending_uploads.capacity() * size_of::<PendingUpload>(),
            atlas_textures: atlas_stats.textures,
            atlas_tiles: atlas_stats.tiles,
            atlas_evicted_tiles: atlas_stats.evicted_tiles,
            ..self.stats
        }
    }

    fn texture(&self, id: AtlasTextureId) -> glow::Texture {
        self.textures[id.kind as usize][id.index as usize]
    }

    unsafe fn sync_atlas(&mut self, atlas: &WebAtlas) {
        atlas.take_pending(&mut self.pending_textures, &mut self.pending_uploads);
        let gl = &self.gl;
        unsafe {
            for spec in self.pending_textures.drain(..) {
                let texture = gl.create_texture().expect("create_texture failed");
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                let (internal, format, bytes_per_pixel) = match spec.id.kind {
                    AtlasTextureKind::Monochrome => (glow::R8, glow::RED, 1),
                    AtlasTextureKind::Polychrome => (glow::RGBA8, glow::RGBA, 4),
                };
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal as i32,
                    spec.size.width.0,
                    spec.size.height.0,
                    0,
                    format,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                for (parameter, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
                }
                self.atlas_texture_bytes +=
                    spec.size.width.0 as usize * spec.size.height.0 as usize * bytes_per_pixel;
                let textures = &mut self.textures[spec.id.kind as usize];
                debug_assert_eq!(textures.len(), spec.id.index as usize);
                textures.push(texture);
            }
            for upload in self.pending_uploads.drain(..) {
                let texture =
                    self.textures[upload.texture.kind as usize][upload.texture.index as usize];
                let format = match upload.texture.kind {
                    AtlasTextureKind::Monochrome => glow::RED,
                    AtlasTextureKind::Polychrome => glow::RGBA,
                };
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    upload.bounds.origin.x.0,
                    upload.bounds.origin.y.0,
                    upload.bounds.size.width.0,
                    upload.bounds.size.height.0,
                    format,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&upload.bytes)),
                );
            }
        }
    }

    unsafe fn ensure_path_targets(&mut self, size: Size<DevicePixels>) {
        if self
            .path_targets
            .as_ref()
            .is_some_and(|targets| targets.size == size)
        {
            return;
        }
        let gl = &self.gl;
        unsafe {
            if let Some(old) = self.path_targets.take() {
                gl.delete_texture(old.texture);
                gl.delete_framebuffer(old.framebuffer);
                if let Some((renderbuffer, framebuffer)) = old.msaa {
                    gl.delete_renderbuffer(renderbuffer);
                    gl.delete_framebuffer(framebuffer);
                }
            }
            let texture = gl.create_texture().expect("create_texture failed");
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size.width.0,
                size.height.0,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
            }
            let framebuffer = gl.create_framebuffer().expect("create_framebuffer failed");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let msaa = (self.path_samples > 1).then(|| {
                let renderbuffer = gl
                    .create_renderbuffer()
                    .expect("create_renderbuffer failed");
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(renderbuffer));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    self.path_samples,
                    glow::RGBA8,
                    size.width.0,
                    size.height.0,
                );
                let framebuffer = gl.create_framebuffer().expect("create_framebuffer failed");
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(renderbuffer),
                );
                (renderbuffer, framebuffer)
            });
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.path_targets = Some(PathTargets {
                size,
                texture,
                framebuffer,
                msaa,
            });
        }
    }

    unsafe fn draw_paths(
        &mut self,
        paths: &[Path<ScaledPixels>],
        size: Size<DevicePixels>,
        viewport: [f32; 2],
    ) {
        unsafe {
            self.ensure_path_targets(size);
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
            let targets = self.path_targets.as_ref().expect("path targets exist");
            let raster_target = targets.msaa.map_or(targets.framebuffer, |(_, fb)| fb);
            let resolve_target = targets.framebuffer;
            let has_msaa = targets.msaa.is_some();
            let texture = targets.texture;
            let gl = &self.gl;

            // Rasterize every path of the batch into the intermediate target.
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(raster_target));
            gl.viewport(0, 0, size.width.0, size.height.0);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let bytes = as_bytes(&self.path_vertices);
            self.pipelines
                .path_rasterization
                .bind_with_data(gl, viewport, bytes);
            gl.draw_arrays(glow::TRIANGLES, 0, self.path_vertices.len() as i32);
            self.stats.draw_calls += 1;
            self.stats.uploaded_bytes += bytes.len();
            if has_msaa {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(raster_target));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(resolve_target));
                gl.blit_framebuffer(
                    0,
                    0,
                    size.width.0,
                    size.height.0,
                    0,
                    0,
                    size.width.0,
                    size.height.0,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
            }

            // Composite the intermediate onto the canvas. Every pixel must be
            // copied once: disjoint same-order paths copy their own bounds,
            // mixed orders copy one spanning rect.
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, size.width.0, size.height.0);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE);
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
            let bytes = as_bytes(&self.path_sprites);
            self.pipelines.paths.bind_with_data(gl, viewport, bytes);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.uniform_1_i32(self.pipelines.paths.sprite.as_ref(), 0);
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, self.path_sprites.len() as i32);
            self.stats.draw_calls += 1;
            self.stats.uploaded_bytes += bytes.len();
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }
    }

    unsafe fn draw_backdrop(&mut self, quad: &Quad, viewport: [f32; 2]) {
        let [sigma, saturation, opacity] = quad.backdrop_filter;
        let rect = |bounds: Bounds<ScaledPixels>| {
            [
                bounds.origin.x.0,
                bounds.origin.y.0,
                bounds.size.width.0,
                bounds.size.height.0,
            ]
        };
        let [x, y, width, height] = rect(quad.bounds);
        let [vx, vy] = viewport;
        // Like a CSS backdrop filter, read only what the element covers and
        // mirror it at the edges.
        let left = x.floor().max(0.0);
        let right = (x + width).ceil().min(vx);
        let bottom = (vy - y - height).floor().max(0.0);
        let top = (vy - y).ceil().min(vy);
        let span = [right - left, top - bottom];
        if span[0] <= 0.0 || span[1] <= 0.0 {
            return;
        }
        // Blur at a power-of-two scale that leaves sigma 4 to 8 texels wide. The
        // capture is halved at most once by its copy, where a linear blit still
        // averages every pixel; mip levels do the rest.
        let scale = (sigma / 4.0).max(1.0).log2().floor() as i32;
        let halved = scale.min(1);
        let capture_size =
            span.map(|side| ((side as i32 + halved) >> halved).clamp(1, MAX_BACKDROP_SIDE));
        let level = (scale - halved).min(capture_size[0].max(capture_size[1]).ilog2() as i32);
        let gl = &self.gl;
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            let index = self
                .backdrop_targets
                .iter()
                .position(|t| !t.used && t.capture_size == capture_size && t.level == level)
                .unwrap_or_else(|| {
                    self.backdrop_targets
                        .push(BackdropTargets::new(gl, capture_size, level));
                    self.backdrop_targets.len() - 1
                });
            let targets = &mut self.backdrop_targets[index];
            targets.used = true;
            let program = self.backdrop_program.get_or_insert_with(|| {
                compile_program(gl, shaders::BACKDROP_VERTEX, shaders::BACKDROP_FRAGMENT)
            });
            let uniform = |name: &str| gl.get_uniform_location(*program, name);
            gl.bind_vertex_array(None);
            gl.use_program(Some(*program));
            gl.uniform_1_i32(uniform("u_image").as_ref(), 0);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(targets.framebuffers[0]));
            gl.blit_framebuffer(
                left as i32,
                bottom as i32,
                right as i32,
                top as i32,
                0,
                0,
                capture_size[0],
                capture_size[1],
                glow::COLOR_BUFFER_BIT,
                glow::LINEAR,
            );
            gl.bind_texture(glow::TEXTURE_2D, Some(targets.textures[0]));
            if level > 0 {
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            gl.disable(glow::BLEND);
            let [blur_width, blur_height] = targets.blur_size;
            gl.viewport(0, 0, blur_width, blur_height);
            let rect_uniform = uniform("u_rect");
            let sigma_uniform = uniform("u_sigma");
            let step_uniform = uniform("u_step");
            let level_uniform = uniform("u_level");
            gl.uniform_4_f32(rect_uniform.as_ref(), -1., -1., 1., 1.);
            let steps = [[1. / blur_width as f32, 0.], [0., 1. / blur_height as f32]];
            for (pass, step) in steps.into_iter().enumerate().filter(|_| sigma > 0.0) {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(targets.framebuffers[pass + 1]));
                gl.bind_texture(glow::TEXTURE_2D, Some(targets.textures[pass]));
                let source_level = if pass == 0 { level } else { 0 };
                gl.uniform_1_f32(level_uniform.as_ref(), source_level as f32);
                gl.uniform_2_f32(step_uniform.as_ref(), step[0], step[1]);
                // Sigma in texels of the blur targets along this pass.
                gl.uniform_1_f32(sigma_uniform.as_ref(), sigma / (span[pass] * step[pass]));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, vx as i32, vy as i32);
            gl.enable(glow::BLEND);
            let blurred = if sigma > 0.0 { 2 } else { 0 };
            gl.bind_texture(glow::TEXTURE_2D, Some(targets.textures[blurred]));
            gl.uniform_4_f32(
                rect_uniform.as_ref(),
                2. * x / vx - 1.,
                1. - 2. * (y + height) / vy,
                2. * (x + width) / vx - 1.,
                1. - 2. * y / vy,
            );
            gl.uniform_1_f32(sigma_uniform.as_ref(), 0.);
            gl.uniform_1_f32(level_uniform.as_ref(), 0.);
            gl.uniform_2_f32(uniform("u_viewport_size").as_ref(), vx, vy);
            gl.uniform_4_f32(uniform("u_sample").as_ref(), left, bottom, span[0], span[1]);
            gl.uniform_4_f32_slice(uniform("u_bounds").as_ref(), &rect(quad.bounds));
            gl.uniform_4_f32_slice(uniform("u_clip").as_ref(), &rect(quad.content_mask.bounds));
            let c = quad.corner_radii;
            gl.uniform_4_f32(
                uniform("u_corners").as_ref(),
                c.top_left.0,
                c.top_right.0,
                c.bottom_right.0,
                c.bottom_left.0,
            );
            gl.uniform_2_f32(uniform("u_material").as_ref(), saturation, opacity);
            gl.uniform_1_i32(uniform("u_smooth").as_ref(), quad.smooth_corners as i32);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
        self.stats.draw_calls += if sigma > 0.0 { 3 } else { 1 };
    }

    unsafe fn draw_quads(&mut self, quads: &[Quad], viewport: [f32; 2]) {
        let mut start = 0;
        for end in 0..=quads.len() {
            if end < quads.len() && quads[end].backdrop_filter[2] <= 0.0 {
                continue;
            }
            if start < end {
                let batch = &quads[start..end];
                let bytes = as_bytes(batch);
                unsafe {
                    self.pipelines
                        .quads
                        .bind_with_data(&self.gl, viewport, bytes);
                    self.gl
                        .draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, batch.len() as i32);
                }
                self.stats.draw_calls += 1;
                self.stats.uploaded_bytes += bytes.len();
            }
            if let Some(quad) = quads.get(end) {
                unsafe { self.draw_backdrop(quad, viewport) };
                start = end + 1;
            }
        }
    }

    /// Draws `scene` into the canvas's default framebuffer of `size` device pixels.
    pub(crate) fn draw(&mut self, scene: &Scene, atlas: &WebAtlas, size: Size<DevicePixels>) {
        if size.width.0 <= 0 || size.height.0 <= 0 {
            return;
        }
        atlas.finish_frame(
            scene
                .monochrome_sprites
                .iter()
                .map(|sprite| &sprite.tile)
                .chain(scene.polychrome_sprites.iter().map(|sprite| &sprite.tile)),
        );
        self.stats.frames += 1;
        self.stats.draw_calls = 0;
        self.stats.uploaded_bytes = 0;
        let viewport = [size.width.0 as f32, size.height.0 as f32];
        unsafe {
            self.sync_atlas(atlas);
            let gl = &self.gl;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, size.width.0, size.height.0);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
            for batch in scene.batches() {
                let gl = &self.gl;
                match batch {
                    PrimitiveBatch::Quads(quads) => {
                        self.draw_quads(quads, viewport);
                        continue;
                    }
                    PrimitiveBatch::Shadows(shadows) => {
                        let bytes = as_bytes(shadows);
                        self.pipelines.shadows.bind_with_data(gl, viewport, bytes);
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, shadows.len() as i32);
                        self.stats.uploaded_bytes += bytes.len();
                    }
                    PrimitiveBatch::Underlines(underlines) => {
                        let bytes = as_bytes(underlines);
                        self.pipelines
                            .underlines
                            .bind_with_data(gl, viewport, bytes);
                        gl.draw_arrays_instanced(
                            glow::TRIANGLE_STRIP,
                            0,
                            4,
                            underlines.len() as i32,
                        );
                        self.stats.uploaded_bytes += bytes.len();
                    }
                    PrimitiveBatch::MonochromeSprites {
                        texture_id,
                        sprites,
                    } => {
                        let texture = self.texture(texture_id);
                        let bytes = as_bytes(sprites);
                        let pipeline = &mut self.pipelines.mono_sprites;
                        pipeline.bind_with_data(gl, viewport, bytes);
                        gl.active_texture(glow::TEXTURE0);
                        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                        gl.uniform_1_i32(pipeline.sprite.as_ref(), 0);
                        let ratios = self.gamma_ratios;
                        gl.uniform_4_f32(
                            pipeline.gamma_ratios.as_ref(),
                            ratios[0],
                            ratios[1],
                            ratios[2],
                            ratios[3],
                        );
                        gl.uniform_1_f32(
                            pipeline.grayscale_enhanced_contrast.as_ref(),
                            GRAYSCALE_ENHANCED_CONTRAST,
                        );
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, sprites.len() as i32);
                        self.stats.uploaded_bytes += bytes.len();
                    }
                    PrimitiveBatch::PolychromeSprites {
                        texture_id,
                        sprites,
                    } => {
                        let texture = self.texture(texture_id);
                        let bytes = as_bytes(sprites);
                        let pipeline = &mut self.pipelines.poly_sprites;
                        pipeline.bind_with_data(gl, viewport, bytes);
                        gl.active_texture(glow::TEXTURE0);
                        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                        gl.uniform_1_i32(pipeline.sprite.as_ref(), 0);
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, sprites.len() as i32);
                        self.stats.uploaded_bytes += bytes.len();
                    }
                    PrimitiveBatch::Paths(paths) => {
                        if !paths.is_empty() {
                            self.draw_paths(paths, size, viewport);
                        }
                        continue;
                    }
                    // Surfaces carry platform video buffers; the browser has none.
                    PrimitiveBatch::Surfaces(_) => continue,
                }
                self.stats.draw_calls += 1;
            }
            self.gl.bind_vertex_array(None);
            let (used, idle) = std::mem::take(&mut self.backdrop_targets)
                .into_iter()
                .partition(|targets| targets.used);
            self.backdrop_targets = used;
            for targets in &mut self.backdrop_targets {
                targets.used = false;
            }
            let idle: Vec<BackdropTargets> = idle;
            for targets in idle {
                targets.delete(&self.gl);
            }
        }
    }
}
