use std::{num::NonZeroIsize, path::{Path, PathBuf}, sync::Arc};

use anyhow::{Context as _, Result};
use raw_window_handle::{Win32WindowHandle, WindowsDisplayHandle};
use ::windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::GetClientRect,
};

use crate::gpu_renderer::{GpuRenderer, atlas::WebAtlas};
use crate::{DevicePixels, GpuSpecs, PlatformAtlas, Scene, Size, size};

pub(crate) struct WindowsRenderer {
    gpu: GpuRenderer,
    atlas: Arc<WebAtlas>,
    preview_frame: Option<PathBuf>,
    timings: Option<std::io::BufWriter<std::fs::File>>,
}

impl WindowsRenderer {
    /// Called after CreateWindowExW succeeds and before the window is shown.
    pub(crate) fn new(hwnd: HWND) -> Result<Self> {
        let hwnd_raw = NonZeroIsize::new(hwnd.0 as isize).context("missing Win32 window handle")?;
        crate::gpu_renderer::mark_launch_event("windows.gpu.instance");
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // SAFETY: the Win32 window owns this renderer and drops it on the
        // foreground thread before it destroys the HWND.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_window_handle: Win32WindowHandle::new(hwnd_raw).into(),
                raw_display_handle: Some(WindowsDisplayHandle::new().into()),
            })
        }
        .context("create the Win32 DX12 presentation surface")?;
        crate::gpu_renderer::mark_launch_event("windows.gpu.adapter");
        let gpu = pollster::block_on(GpuRenderer::new(&instance, surface, client_size(hwnd)?))
            .context("initialize the Windows DX12 renderer")?;
        log::info!("gpui renderer: wgpu {}", gpu.describe());
        let preview_frame = std::env::var_os("DSH_WINDOWS_PREVIEW_FRAME")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let timings = std::env::var_os("DSH_WINDOWS_FRAME_TRACE")
            .filter(|path| !path.is_empty())
            .and_then(|path| std::fs::File::create(path).ok())
            .map(std::io::BufWriter::new);
        crate::gpu_renderer::mark_launch_event("windows.gpu.ready");
        Ok(Self { gpu, atlas: Arc::new(WebAtlas::new()), preview_frame, timings })
    }

    pub(crate) fn draw(&mut self, scene: &Scene, hwnd: HWND) -> Result<()> {
        let size = client_size(hwnd)?;
        let start = self.timings.as_ref().map(|_| std::time::Instant::now());
        self.gpu.draw(scene, &self.atlas, size);
        if let (Some(log), Some(start)) = (&mut self.timings, start) {
            use std::io::Write as _;
            let duration = start.elapsed();
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            let _ = writeln!(log, "{},{}", time.as_micros(), duration.as_micros());
            // The desktop can exit directly with the window still owned by GPUI.
            // Flush opt-in samples so the final scroll survives that exit path.
            let _ = log.flush();
        }
        if size.width.0 > 0 && size.height.0 > 0
            && let Some(path) = self.preview_frame.take()
        {
            self.gpu.capture_frame_png(scene, &self.atlas, size, &path)
                .context("capture the first Windows GPUI frame")?;
        }
        Ok(())
    }

    pub(crate) fn atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }

    pub(crate) fn capture(&mut self, scene: &Scene, hwnd: HWND, path: &Path) -> Result<()> {
        self.gpu.capture_frame_png(scene, &self.atlas, client_size(hwnd)?, path)
    }

    pub(crate) fn gpu_specs(&self) -> GpuSpecs {
        self.gpu.windows_gpu_specs()
    }
}

fn client_size(hwnd: HWND) -> Result<Size<DevicePixels>> {
    let mut rect = RECT::default();
    // SAFETY: hwnd is live and rect points to a writable RECT.
    unsafe { GetClientRect(hwnd, &mut rect) }?;
    Ok(size(DevicePixels(rect.right - rect.left), DevicePixels(rect.bottom - rect.top)))
}
