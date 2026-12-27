//! Macos screen have a y axis that goings up from the bottom of the screen and
//! an origin at the bottom left of the main display.
mod cursor;
mod dispatcher;
mod display;
mod display_link;
mod dragged_pictures;
mod events;
mod frame_stats;
mod keyboard;

#[cfg(feature = "screen-capture")]
mod screen_capture;

mod attributed_string;

#[cfg(feature = "font-kit")]
mod open_type;

#[cfg(feature = "font-kit")]
mod text_system;

mod platform;
mod window;
mod window_appearance;

use crate::{DevicePixels, Pixels, Size, px, size};
use cocoa::{
    base::{id, nil},
    foundation::{NSAutoreleasePool, NSNotFound, NSRect, NSSize, NSString, NSUInteger},
};

use objc::runtime::{BOOL, NO, YES};
use std::{
    ffi::{CStr, c_char},
    ops::Range,
};

pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use display_link::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use window::*;

#[cfg(feature = "font-kit")]
pub(crate) use text_system::*;

trait BoolExt {
    fn to_objc(self) -> BOOL;
}

impl BoolExt for bool {
    fn to_objc(self) -> BOOL {
        if self { YES } else { NO }
    }
}

trait NSStringExt {
    unsafe fn to_str(&self) -> &str;
}

impl NSStringExt for id {
    unsafe fn to_str(&self) -> &str {
        unsafe {
            let cstr = self.UTF8String();
            if cstr.is_null() {
                ""
            } else {
                CStr::from_ptr(cstr as *mut c_char).to_str().unwrap()
            }
        }
    }
}

/// Run `f` on the main thread soon.
fn on_main_thread(f: impl FnOnce() + Send + 'static) {
    unsafe extern "C" fn call(context: *mut std::ffi::c_void) {
        // SAFETY: `context` is the box made below, and it is called once.
        let f = unsafe { Box::from_raw(context.cast::<Box<dyn FnOnce() + Send>>()) };
        f();
    }
    let f: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    unsafe {
        crate::dispatch_sys::dispatch_async_f(
            dispatch_get_main_queue(),
            Box::into_raw(f).cast(),
            Some(call),
        );
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct NSRange {
    pub location: NSUInteger,
    pub length: NSUInteger,
}

impl NSRange {
    fn invalid() -> Self {
        Self {
            location: NSNotFound as NSUInteger,
            length: 0,
        }
    }

    fn is_valid(&self) -> bool {
        self.location != NSNotFound as NSUInteger
    }

    fn to_range(self) -> Option<Range<usize>> {
        if self.is_valid() {
            let start = self.location as usize;
            let end = start + self.length as usize;
            Some(start..end)
        } else {
            None
        }
    }
}

impl From<Range<usize>> for NSRange {
    fn from(range: Range<usize>) -> Self {
        NSRange {
            location: range.start as NSUInteger,
            length: range.len() as NSUInteger,
        }
    }
}

unsafe impl objc::Encode for NSRange {
    fn encode() -> objc::Encoding {
        let encoding = format!(
            "{{NSRange={}{}}}",
            NSUInteger::encode().as_str(),
            NSUInteger::encode().as_str()
        );
        unsafe { objc::Encoding::from_str(&encoding) }
    }
}

unsafe fn ns_string(string: &str) -> id {
    unsafe { NSString::alloc(nil).init_str(string).autorelease() }
}

/// A conversion between a macOS type and a gpui one. Neither type belongs to
/// this package, so it cannot implement `From`.
pub(crate) trait Convert<T> {
    fn convert(self) -> T;
}

impl Convert<Size<Pixels>> for NSSize {
    fn convert(self) -> Size<Pixels> {
        Size {
            width: px(self.width as f32),
            height: px(self.height as f32),
        }
    }
}

impl Convert<Size<Pixels>> for NSRect {
    fn convert(self) -> Size<Pixels> {
        let NSSize { width, height } = self.size;
        size(width.into(), height.into())
    }
}

impl Convert<Size<DevicePixels>> for NSRect {
    fn convert(self) -> Size<DevicePixels> {
        let NSSize { width, height } = self.size;
        size(DevicePixels(width as i32), DevicePixels(height as i32))
    }
}
