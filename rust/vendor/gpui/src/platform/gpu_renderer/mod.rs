//! The `wgpu` renderer shared by the browser (WebGPU, or WebGL2 through
//! `wgpu`'s GL backend) and macOS (Metal through `wgpu`). It draws the scene
//! batch by batch in the order the WebGL2 renderer does, from the same CPU
//! atlas (`web/atlas.rs`).

use crate::{DevicePixels, Scene, Size};
use anyhow::{Context as _, Result};

#[cfg(target_arch = "wasm32")]
pub(crate) use super::web::atlas;
/// The browser's CPU atlas, shared so native frames rasterize and upload
/// glyphs exactly as the browser does.
#[cfg(not(target_arch = "wasm32"))]
#[path = "../web/atlas.rs"]
pub(crate) mod atlas;
mod scene_renderer;


#[cfg(not(target_arch = "wasm32"))]
fn mark_first_frame_presented() {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicBool, Ordering};
    static PRESENTED: AtomicBool = AtomicBool::new(false);
    if PRESENTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Ok(path) = std::env::var("DSH_LAUNCH_TRACE") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{{\"event\":\"frame.first.presented\",\"time\":{millis}}}");
    }
}

/// A `wgpu` device drawing into one window's surface.
pub(crate) struct GpuRenderer {
    surface: ::wgpu::Surface<'static>,
    device: ::wgpu::Device,
    queue: ::wgpu::Queue,
    config: ::wgpu::SurfaceConfiguration,
    adapter_info: ::wgpu::AdapterInfo,
    scene: scene_renderer::SceneRenderer,
    log_memory_stats: bool,
    last_memory_stats: Option<scene_renderer::MemoryStats>,
}

impl GpuRenderer {
    /// Set up a device for `surface`, created on `instance`.
    pub(crate) async fn new(
        instance: &::wgpu::Instance,
        surface: ::wgpu::Surface<'static>,
        size: Size<DevicePixels>,
    ) -> Result<Self> {
        let adapter = instance
            .request_adapter(&::wgpu::RequestAdapterOptions {
                power_preference: ::wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .context("no graphics adapter for the window")?;
        let (device, queue) = adapter
            .request_device(&::wgpu::DeviceDescriptor {
                label: Some("gpui"),
                required_limits: ::wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .context("the graphics adapter refused a device")?;
        let capabilities = surface.get_capabilities(&adapter);
        // A linear (not sRGB) format, so colors blend exactly as the WebGL2
        // renderer blends them.
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| *format == format.remove_srgb_suffix())
            .unwrap_or(capabilities.formats[0]);
        let config = ::wgpu::SurfaceConfiguration {
            usage: ::wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.0.max(1) as u32,
            height: size.height.0.max(1) as u32,
            present_mode: ::wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode: ::wgpu::CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
            color_space: ::wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        let scene = scene_renderer::SceneRenderer::new(&device, &adapter, format);
        Ok(Self {
            scene,
            surface,
            device,
            queue,
            config,
            adapter_info: adapter.get_info(),
            log_memory_stats: std::env::var_os("DSH_RENDERER_STATS")
                .is_some_and(|value| value == "1"),
            last_memory_stats: None,
        })
    }

    /// Which adapter and backend `wgpu` picked.
    pub(crate) fn describe(&self) -> String {
        format!(
            "{:?} {} ({:?})",
            self.adapter_info.backend, self.adapter_info.name, self.config.format
        )
    }

    /// Counters for the latest frame, as the WebGL2 renderer reports them.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn stats(&self, atlas: &atlas::WebAtlas) -> crate::platform::web::RendererStats {
        self.scene.stats(atlas)
    }

    fn surface_bytes(&self) -> usize {
        let block = self.config.format.block_copy_size(None).unwrap_or(4) as usize;
        self.config.width as usize
            * self.config.height as usize
            * block
            * (self.config.desired_maximum_frame_latency as usize + 1)
    }

    fn log_memory_stats(&mut self, atlas: &atlas::WebAtlas) {
        if !self.log_memory_stats {
            return;
        }
        let stats = self.scene.memory_stats(atlas);
        if self.last_memory_stats == Some(stats) {
            return;
        }
        self.last_memory_stats = Some(stats);
        eprintln!(
            "gpui renderer memory: total={} surface_max={} atlas_mono={} atlas_poly={} frame={} path_msaa={} path_resolve={} backdrop_capture={} backdrop_blur={} instance_buffers={} uniform_buffers={} scratch_capacity={} atlas_textures={:?} atlas_tiles={} atlas_evicted={}",
            stats.gpu_bytes(),
            self.surface_bytes(),
            stats.atlas_monochrome_bytes,
            stats.atlas_polychrome_bytes,
            stats.frame_target_bytes,
            stats.path_msaa_bytes,
            stats.path_resolve_bytes,
            stats.backdrop_capture_bytes,
            stats.backdrop_blur_bytes,
            stats.instance_buffer_bytes,
            stats.uniform_buffer_bytes,
            stats.scratch_capacity_bytes,
            stats.atlas_textures,
            stats.atlas_tiles,
            stats.atlas_evicted_tiles,
        );
    }

    /// Draw `scene` into a frame of `size` device pixels.
    pub(crate) fn draw(
        &mut self,
        scene: &Scene,
        atlas: &atlas::WebAtlas,
        size: Size<DevicePixels>,
    ) {
        if size.width.0 <= 0 || size.height.0 <= 0 {
            return;
        }
        let (width, height) = (size.width.0 as u32, size.height.0 as u32);
        if (self.config.width, self.config.height) != (width, height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
        let frame = match self.surface.get_current_texture() {
            ::wgpu::CurrentSurfaceTexture::Success(frame)
            | ::wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        self.scene
            .draw(&self.device, &self.queue, scene, atlas, size, &view);
        self.log_memory_stats(atlas);
        self.queue.present(frame);
        #[cfg(not(target_arch = "wasm32"))]
        mark_first_frame_presented();
    }
}
