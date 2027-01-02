//! Moving a window of a background application by its title bar.
//!
//! WindowServer moves a window by its title bar itself, along with the real
//! pointer, so a drag that goes to the application only does nothing. The
//! window gets the positions such a drag gives it through accessibility.

use crate::ax::bindings::{
    ax_get_window_id, copy_ax_windows_including, copy_element_attr, copy_string_attr, element_at_screen_position,
    element_screen_rect, kAXErrorSuccess, set_point_attr, AXUIElementCreateApplication, AXUIElementRef,
    AXUIElementSetMessagingTimeout,
};
use crate::windows::WindowBounds;
use core_foundation::base::{CFRelease, CFTypeRef};
use core_graphics::display::CGDisplay;

pub(super) struct TitleDrag {
    window: AXUIElementRef,
    /// The window's corner when the press began, and where that was.
    corner: (f64, f64),
    press: (f64, f64),
    /// The display the press was on. The window stays there.
    display: Option<WindowBounds>,
    pub(super) moved: bool,
}

impl TitleDrag {
    /// The drag that a press at `press` begins, or `None` where it is on no
    /// part of the title bar that moves the window.
    pub(super) fn begin(pid: i32, wid: u32, bounds: &WindowBounds, press: (f64, f64)) -> Option<Self> {
        // The upper edge resizes the window. What draws its own controls may
        // have some up there.
        if !(EDGE..TALLEST).contains(&(press.1 - bounds.y)) || super::drawn::draws_itself(pid, wid) {
            return None;
        }
        let window = window_element(pid, wid)?;
        let drag = Self {
            window,
            corner: (bounds.x, bounds.y),
            press,
            display: display_at(press),
            moved: false,
        };
        (press.1 - bounds.y < title_height(window, bounds)? && moves_the_window(pid, press)).then_some(drag)
    }

    /// Move the window as a pointer that came to `point` moves it.
    pub(super) fn to(&mut self, point: (f64, f64)) -> bool {
        let to = corner_for(self.corner, self.press, point, self.display.as_ref());
        self.moved = unsafe { set_point_attr(self.window, "AXPosition", to.0, to.1) } == kAXErrorSuccess || self.moved;
        self.moved
    }
}

impl Drop for TitleDrag {
    fn drop(&mut self) {
        unsafe { CFRelease(self.window as CFTypeRef) };
    }
}

/// Where a window's corner goes when the pointer that pressed at `press` is at
/// `point`. A pointer does not leave the displays.
fn corner_for(corner: (f64, f64), press: (f64, f64), point: (f64, f64), display: Option<&WindowBounds>) -> (f64, f64) {
    let (x, y) = match display {
        Some(d) => (point.0.clamp(d.x, d.x + d.width - 1.0), point.1.clamp(d.y, d.y + d.height - 1.0)),
        None => point,
    };
    (corner.0 + x - press.0, corner.1 + y - press.1)
}

/// No title bar or toolbar is taller, in points.
const TALLEST: f64 = 90.0;
const EDGE: f64 = 4.0;

fn window_element(pid: i32, wid: u32) -> Option<AXUIElementRef> {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return None;
        }
        AXUIElementSetMessagingTimeout(app, 1.0);
        let mut found = None;
        for window in copy_ax_windows_including(app, pid, wid) {
            if found.is_none() && ax_get_window_id(window) == Some(wid) {
                found = Some(window);
            } else {
                CFRelease(window as CFTypeRef);
            }
        }
        CFRelease(app as CFTypeRef);
        found
    }
}

/// The title bar reaches as far below the close button as the button is below
/// the window's edge.
fn title_height(window: AXUIElementRef, bounds: &WindowBounds) -> Option<f64> {
    unsafe {
        let close = copy_element_attr(window, "AXCloseButton")?;
        let rect = element_screen_rect(close);
        CFRelease(close as CFTypeRef);
        let [_, y, _, height] = rect?;
        Some((y - bounds.y) * 2.0 + height)
    }
}

/// Whether what is at `point` is the title bar itself, not a control in it.
fn moves_the_window(pid: i32, (x, y): (f64, f64)) -> bool {
    unsafe {
        let Some(element) = element_at_screen_position(pid, x, y) else { return false };
        let role = copy_string_attr(element, "AXRole");
        // The title is a text of the window itself; a page that reaches up
        // there has texts of its own, such as on its tabs.
        let titled = role.as_deref() == Some("AXStaticText")
            && copy_element_attr(element, "AXParent").is_some_and(|parent| {
                let role = copy_string_attr(parent, "AXRole");
                CFRelease(parent as CFTypeRef);
                role.as_deref() == Some("AXWindow")
            });
        CFRelease(element as CFTypeRef);
        titled || matches!(role.as_deref(), Some("AXWindow" | "AXToolbar"))
    }
}

fn display_at((x, y): (f64, f64)) -> Option<WindowBounds> {
    CGDisplay::active_displays().ok()?.into_iter().map(|id| CGDisplay::new(id).bounds()).find_map(|rect| {
        let bounds = WindowBounds {
            x: rect.origin.x,
            y: rect.origin.y,
            width: rect.size.width,
            height: rect.size.height,
        };
        (x >= bounds.x && x < bounds.x + bounds.width && y >= bounds.y && y < bounds.y + bounds.height)
            .then_some(bounds)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_follows_the_pointer_and_stays_on_its_display() {
        let display = WindowBounds { x: 0.0, y: 0.0, width: 1800.0, height: 1169.0 };
        let to = |point| corner_for((100.0, 50.0), (300.0, 60.0), point, Some(&display));
        assert_eq!(to((350.0, 260.0)), (150.0, 250.0));
        assert_eq!(to((-500.0, 5000.0)), (-200.0, 1158.0));
        assert_eq!(corner_for((100.0, 50.0), (300.0, 60.0), (-500.0, 60.0), None), (-700.0, 50.0));
    }
}
