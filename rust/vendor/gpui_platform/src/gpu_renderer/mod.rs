//! The `wgpu` renderer shared by the browser (WebGPU, or WebGL2 through
//! `wgpu`'s GL backend) and macOS (Metal through `wgpu`). It draws the scene
//! batch by batch in the order the WebGL2 renderer does, from the same CPU
//! atlas (`web/atlas.rs`).

use crate::{DevicePixels, Scene, Size};
use anyhow::{Context as _, Result};
use ::wgpu::TextureUsages;

#[cfg(target_arch = "wasm32")]
pub(crate) use super::web::atlas;
/// The browser's CPU atlas, shared so native frames rasterize and upload
/// glyphs exactly as the browser does.
#[cfg(not(target_arch = "wasm32"))]
#[path = "../web/atlas.rs"]
pub(crate) mod atlas;
mod glyph_upload;
mod scene_renderer;
mod shared_buffers;


#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn mark_launch_event(event: &str) {
    use std::io::Write as _;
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
        let row = format!("{{\"event\":\"{event}\",\"time\":{millis}}}\n");
        let _ = file.write_all(row.as_bytes());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn mark_first_frame_presented() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static PRESENTED: AtomicBool = AtomicBool::new(false);
    if PRESENTED.swap(true, Ordering::Relaxed) {
        return;
    }
    mark_launch_event("frame.first.presented");
}

fn surface_usage(supported: TextureUsages) -> TextureUsages {
    // On Metal a per-frame copy retains driver buffers. With no copy source
    // the renderer samples its own frame texture before presenting it.
    if cfg!(target_os = "macos") {
        TextureUsages::RENDER_ATTACHMENT
    } else {
        TextureUsages::RENDER_ATTACHMENT | (supported & TextureUsages::COPY_SRC)
    }
}

/// A `wgpu` device drawing into one window's surface.
pub(crate) struct GpuRenderer {
    surface: ::wgpu::Surface<'static>,
    device: ::wgpu::Device,
    queue: ::wgpu::Queue,
    config: ::wgpu::SurfaceConfiguration,
    adapter_info: ::wgpu::AdapterInfo,
    premultiplied_alpha: bool,
    scene: scene_renderer::SceneRenderer,
    #[cfg(target_os = "macos")]
    waited: std::time::Duration,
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
        // Only offered off the web, where the GPU may share memory with the CPU.
        let required_features = adapter.features() & shared_buffers::SharedBuffers::FEATURE;
        let mut required_limits =
            ::wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        if !required_features.is_empty() {
            required_limits.max_storage_buffers_per_shader_stage = 1;
            required_limits.max_storage_buffer_binding_size =
                adapter.limits().max_storage_buffer_binding_size;
        }
        let (device, queue) = adapter
            .request_device(&::wgpu::DeviceDescriptor {
                label: Some("gpui"),
                required_limits,
                required_features,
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
        let premultiplied_alpha = capabilities
            .alpha_modes
            .contains(&::wgpu::CompositeAlphaMode::PreMultiplied);
        let config = ::wgpu::SurfaceConfiguration {
            usage: surface_usage(capabilities.usages),
            format,
            width: size.width.0.max(1) as u32,
            height: size.height.0.max(1) as u32,
            present_mode: ::wgpu::PresentMode::Fifo,
            // With a single frame in flight, each frame would hold the main
            // thread until the display gives the one before it back.
            desired_maximum_frame_latency: 2,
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
            premultiplied_alpha,
            #[cfg(target_os = "macos")]
            waited: Default::default(),
            log_memory_stats: std::env::var_os("DSH_RENDERER_STATS")
                .is_some_and(|value| value == "1"),
            last_memory_stats: None,
        })
    }

    /// How long the latest frame waited for the display to return a drawable.
    #[cfg(target_os = "macos")]
    pub(crate) fn waited(&self) -> std::time::Duration {
        self.waited
    }

    /// Wait until the GPU has drawn everything it was given.
    #[cfg(target_os = "macos")]
    pub(crate) fn finish(&self) {
        let _ = self.device.poll(::wgpu::PollType::wait_indefinitely());
    }

    /// Which adapter and backend `wgpu` picked.
    pub(crate) fn describe(&self) -> String {
        format!(
            "{:?} {} ({:?})",
            self.adapter_info.backend, self.adapter_info.name, self.config.format
        )
    }

    /// Call `failed` for errors of the WebGPU device that nothing else handles,
    /// with whether the device is gone. `false` on WebGL2, which has none.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn watch(&self, failed: fn(bool, String)) -> bool {
        if self.adapter_info.backend != ::wgpu::Backend::BrowserWebGpu {
            return false;
        }
        self.device.on_uncaptured_error(std::sync::Arc::new(move |error: ::wgpu::Error| {
            failed(false, error.to_string());
        }));
        self.device.set_device_lost_callback(move |reason, message| {
            if reason != ::wgpu::DeviceLostReason::Destroyed {
                failed(true, message);
            }
        });
        true
    }

    /// Counters for the latest frame, as the WebGL2 renderer reports them.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn stats(&self, atlas: &atlas::WebAtlas) -> crate::web::RendererStats {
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

    /// Let the window compositor see through unpainted pixels. Metal output is
    /// already premultiplied, so use the matching surface alpha mode.
    pub(crate) fn set_transparent(&mut self, transparent: bool) {
        let alpha_mode = if transparent && self.premultiplied_alpha {
            ::wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            ::wgpu::CompositeAlphaMode::Opaque
        };
        if self.config.alpha_mode != alpha_mode {
            self.config.alpha_mode = alpha_mode;
            self.surface.configure(&self.device, &self.config);
        }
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
        #[cfg(target_os = "macos")]
        let waiting = std::time::Instant::now();
        let frame = self.surface.get_current_texture();
        #[cfg(target_os = "macos")]
        {
            self.waited = waiting.elapsed();
        }
        let frame = match frame {
            ::wgpu::CurrentSurfaceTexture::Success(frame)
            | ::wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let copies = self.config.usage.contains(::wgpu::TextureUsages::COPY_SRC);
        self.scene.draw(
            &self.device,
            &self.queue,
            scene,
            atlas,
            size,
            &view,
            copies.then_some(&frame.texture),
            self.config.alpha_mode != ::wgpu::CompositeAlphaMode::Opaque,
        );
        self.log_memory_stats(atlas);
        self.queue.present(frame);
        #[cfg(not(target_arch = "wasm32"))]
        {
            mark_first_frame_presented();
            for observer in &scene.presentation_observers {
                observer();
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn capture_frame_png(
        &mut self,
        scene: &Scene,
        atlas: &atlas::WebAtlas,
        size: Size<DevicePixels>,
        path: &std::path::Path,
    ) -> Result<()> {
        use ::wgpu::*;

        let (width, height) = (size.width.0, size.height.0);
        anyhow::ensure!(width > 0 && height > 0, "empty frame");
        let (width, height) = (width as u32, height as u32);
        let bgra = match self.config.format {
            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => true,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => false,
            format => anyhow::bail!("PNG capture does not support {format:?}"),
        };
        let target = self.device.create_texture(&TextureDescriptor {
            label: Some("inspection frame"),
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&Default::default());
        self.scene.draw(
            &self.device,
            &self.queue,
            scene,
            atlas,
            size,
            &view,
            Some(&target),
            false,
        );
        self.log_memory_stats(atlas);

        let row_bytes = width * 4;
        let stride = row_bytes.div_ceil(COPY_BYTES_PER_ROW_ALIGNMENT) * COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: Some("inspection readback"),
            size: u64::from(stride) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            target.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        buffer.slice(..).map_async(MapMode::Read, move |result| { let _ = tx.send(result); });
        self.device.poll(PollType::wait_indefinitely())?;
        rx.try_recv()??;
        let data = buffer.slice(..).get_mapped_range()?;
        let mut rgba = Vec::with_capacity(row_bytes as usize * height as usize);
        for row in data.chunks_exact(stride as usize) {
            rgba.extend_from_slice(&row[..row_bytes as usize]);
        }
        for pixel in rgba.chunks_exact_mut(4) {
            if bgra {
                pixel.swap(0, 2);
            }
            pixel[3] = 255;
        }
        image::save_buffer_with_format(path, &rgba, width, height, image::ColorType::Rgba8, image::ImageFormat::Png)?;
        Ok(())
    }
}
