//! The macOS and browser platforms of the vendored gpui and the GPU renderer
//! they share. gpui defines the platform traits and the scene; this package
//! implements them, and [`install`] makes gpui use it.

// The modules were written inside gpui and name its items as `crate::…`.
#[allow(unused_imports)]
pub(crate) use gpui::*;

#[cfg(any(target_arch = "wasm32", target_os = "macos", windows))]
pub(crate) mod gpu_renderer;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) mod shared_text;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub(crate) use mac::*;
#[cfg(windows)]
pub(crate) use windows::*;

/// Make gpui applications run on this platform. Call it before the first
/// `gpui::Application` is created.
pub fn install() {
    #[cfg(target_os = "macos")]
    gpui::set_platform_factory(|headless| std::rc::Rc::new(MacPlatform::new(headless)));
    #[cfg(target_arch = "wasm32")]
    gpui::set_platform_factory(|_| std::rc::Rc::new(web::WebPlatform::new()));
    #[cfg(windows)]
    gpui::set_platform_factory(|_| {
        std::rc::Rc::new(WindowsPlatform::new().expect("initialize the Windows GPUI platform"))
    });
}

/// Pin the window preview's appearance without changing the desktop theme.
#[cfg(windows)]
pub fn set_windows_preview_theme(dark: bool) {
    let _ = windows::PREVIEW_APPEARANCE.set(if dark {
        gpui::WindowAppearance::Dark
    } else {
        gpui::WindowAppearance::Light
    });
}

/// The operating system's text system without an app, which only the main
/// thread can create. Measurements in tests use it.
#[cfg(target_os = "macos")]
pub fn native_text_system() -> gpui::TextSystem {
    gpui::TextSystem::new(std::sync::Arc::new(MacTextSystem::new()))
}
