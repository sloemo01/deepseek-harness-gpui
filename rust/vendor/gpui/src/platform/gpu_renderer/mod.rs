//! The `wgpu` renderer shared by the browser (WebGPU, or WebGL2 through
//! `wgpu`'s GL backend) and macOS (Metal through `wgpu`). It draws the scene
//! batch by batch in the order the WebGL2 renderer does, from the same CPU
//! atlas (`web/atlas.rs`).

use crate::{DevicePixels, Scene, Size};
use anyhow::{Context as _, Result};

#[cfg(target_arch = "wasm32")]
pub(crate) use super::web::atlas;
// Scene pipelines read wasm-only scene fields until native shares them.
#[cfg(target_arch = "wasm32")]
mod scene_renderer;

/// A `wgpu` device drawing into one window's surface.
pub(crate) struct GpuRenderer {
    surface: ::wgpu::Surface<'static>,
    device: ::wgpu::Device,
    queue: ::wgpu::Queue,
    config: ::wgpu::SurfaceConfiguration,
    adapter_info: ::wgpu::AdapterInfo,
    #[cfg(target_arch = "wasm32")]
    scene: scene_renderer::SceneRenderer,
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
            desired_maximum_frame_latency: 2,
            alpha_mode: ::wgpu::CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
            color_space: ::wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        #[cfg(target_arch = "wasm32")]
        let scene = scene_renderer::SceneRenderer::new(&device, &adapter, format);
        Ok(Self {
            #[cfg(target_arch = "wasm32")]
            scene,
            surface,
            device,
            queue,
            config,
            adapter_info: adapter.get_info(),
        })
    }

    /// Which adapter and backend `wgpu` picked.
    pub(crate) fn describe(&self) -> String {
        format!(
            "{:?} {} ({:?})",
            self.adapter_info.backend, self.adapter_info.name, self.config.format
        )
    }

    /// Draw `scene` into a frame of `size` device pixels.
    pub(crate) fn draw(
        &mut self,
        scene: &Scene,
        #[cfg(target_arch = "wasm32")] atlas: &atlas::WebAtlas,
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
        #[cfg(target_arch = "wasm32")]
        self.scene
            .draw(&self.device, &self.queue, scene, atlas, size, &view);
        #[cfg(not(target_arch = "wasm32"))]
        self.clear(scene, &view);
        self.queue.present(frame);
    }

    /// Until native scenes share the wasm layout, macOS frames are a clear in
    /// a colour no UI uses.
    #[cfg(not(target_arch = "wasm32"))]
    fn clear(&self, _scene: &Scene, view: &::wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&::wgpu::RenderPassDescriptor {
            label: Some("frame"),
            color_attachments: &[Some(::wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: ::wgpu::Operations {
                    load: ::wgpu::LoadOp::Clear(::wgpu::Color {
                        r: 0.6,
                        g: 0.1,
                        b: 0.6,
                        a: 1.0,
                    }),
                    store: ::wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.queue.submit([encoder.finish()]);
    }
}
