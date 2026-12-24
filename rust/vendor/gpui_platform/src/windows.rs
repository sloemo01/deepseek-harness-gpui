//! GPUI's Win32 window and input layer with DSH's shared renderer and text system.

mod clipboard;
mod destination_list;
mod dispatcher;
mod display;
mod events;
mod keyboard;
mod platform;
mod renderer;
mod system_settings;
mod util;
mod vsync;
mod window;
mod wrapper;

#[path = "web/text_system.rs"]
mod text_system;

pub(crate) use clipboard::*;
pub(crate) use destination_list::*;
pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use events::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use renderer::*;
pub(crate) use system_settings::*;
pub(crate) use text_system::WebTextSystem as WindowsTextSystem;
pub(crate) use util::*;
pub(crate) use vsync::*;
pub(crate) use window::*;
pub(crate) use wrapper::*;

pub(crate) use ::windows::Win32::Foundation::HWND;
pub(crate) use crate::gpu_renderer::atlas;
