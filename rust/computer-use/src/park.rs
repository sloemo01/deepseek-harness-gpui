//! Parking: a window the agent works in, moved off the person's screens onto
//! a display only the agent uses, and put back afterwards.
//!
//! The hidden display touches the person's screens in one corner only, so the
//! pointer does not slip onto it over the edge of a screen.
//!
//! A minimized window is moved first and then restored, so it opens on the
//! hidden display. Putting it back moves it to its saved frame and minimizes
//! it again if it was minimized. Every parked window is put back when DSH
//! asks, and when the helper exits. If the helper dies instead, the hidden
//! display ends with it and macOS moves its windows to a remaining display.

use std::collections::HashMap;
use std::time::Duration;

use cua_driver_core::batch_stop::Stop;
use platform_macos::ax::bindings::{
    AXUIElementCreateApplication, AXUIElementRef, AXUIElementSetMessagingTimeout, ax_get_window_id, copy_bool_attr,
    copy_ax_windows_including, kAXErrorSuccess, set_bool_attr, set_point_attr, set_size_attr,
};
use platform_macos::virtual_display;
use platform_macos::windows::{WindowOwner, resolve_window_owner, window_bounds_by_id};
use serde_json::{Value, json};

use crate::macos::NOT_SENT;

/// The hidden display's size in points.
const DISPLAY_WIDTH: u32 = 1920;
const DISPLAY_HEIGHT: u32 = 1200;
const DISPLAY_NAME: &str = "DSH agent display";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Saved {
    frame: Frame,
    minimized: bool,
}

#[derive(Default)]
pub struct Parks {
    display: Option<virtual_display::DisplayInfo>,
    windows: HashMap<(i32, u32), Saved>,
}

impl Drop for Parks {
    fn drop(&mut self) {
        self.restore_all();
    }
}

impl Parks {
    /// Answer one `park` request: `action` is `park`, `restore` or
    /// `restore_all`.
    /// A stop ends parking, with the window back in its place; putting a
    /// window back is never stopped.
    pub fn handle(&mut self, request: &Value, stop: &Stop) -> Result<Value, String> {
        let action = request["action"].as_str().unwrap_or_default();
        if action == "restore_all" {
            return Ok(json!({ "restored": self.restore_all() }));
        }
        let pid = request["pid"].as_i64().and_then(|pid| i32::try_from(pid).ok()).filter(|pid| *pid > 0);
        let window = request["window_id"].as_u64().and_then(|id| u32::try_from(id).ok()).filter(|id| *id > 0);
        let (Some(pid), Some(window)) = (pid, window) else {
            return Err("park needs pid and window_id".into());
        };
        match action {
            "park" if stop.asked_now() => Err(NOT_SENT.into()),
            "park" => {
                let parked = self.park(pid, window, stop);
                if stop.asked_now() && parked.is_ok() {
                    self.restore(pid, window);
                    return Err("stopped; the window is back in its place".into());
                }
                parked
            }
            "restore" => Ok(json!({ "restored": self.restore(pid, window) })),
            "uncover" => Ok(json!({ "moved": self.uncover(window, request) })),
            _ => Err("park action must be park, uncover, restore or restore_all".into()),
        }
    }

    fn park(&mut self, pid: i32, window: u32, stop: &Stop) -> Result<Value, String> {
        if pid == std::process::id() as i32 {
            return Err("cannot park the helper's own window".into());
        }
        if resolve_window_owner(pid, window) != WindowOwner::SamePid {
            return Err(format!("window {window} does not belong to process {pid}"));
        }
        let display = match &self.display {
            Some(display) => display.clone(),
            None => {
                let screens = screens();
                let display = virtual_display::create(DISPLAY_WIDTH, DISPLAY_HEIGHT, DISPLAY_NAME)?;
                let display = set_aside(display, &screens);
                self.display = Some(display.clone());
                display
            }
        };
        let place = with_window(pid, window, |element| {
            let minimized = unsafe { copy_bool_attr(element, "AXMinimized") }.unwrap_or(false);
            let frame = window_bounds_by_id(window).map(|b| Frame { x: b.x, y: b.y, width: b.width, height: b.height });
            let saved = self.windows.get(&(pid, window)).map(|saved| saved.frame).or(frame);
            let Some(saved) = saved else {
                return Err(format!("could not read the frame of window {window}"));
            };
            let target = Frame {
                x: display.x,
                y: display.y,
                width: saved.width.min(display.width),
                height: saved.height.min(display.height),
            };
            // Move first, so a minimized window opens on the hidden display.
            move_to(element, target);
            if minimized {
                unsafe { set_bool_attr(element, "AXMinimized", false) };
                stop.wait_blocking(Duration::from_millis(400));
                move_to(element, target);
            }
            Ok((saved, minimized, target))
        })??;
        let (saved, minimized, target) = place;
        self.windows.entry((pid, window)).or_insert(Saved { frame: saved, minimized });
        Ok(json!({
            "display_id": display.display_id,
            "x": target.x, "y": target.y, "width": target.width, "height": target.height,
            "was_minimized": minimized,
        }))
    }

    /// Parked windows lie on top of each other. Move this one so that the place
    /// `x`, `y` of it, as fractions, is beside the parked window `beside`, from
    /// which something is dropped there. Nobody sees the hidden display, and the
    /// window's own place stays saved.
    fn uncover(&self, window: u32, request: &Value) -> bool {
        let (Some(x), Some(y)) = (request["x"].as_f64(), request["y"].as_f64()) else { return false };
        let beside = request["beside"].as_u64().unwrap_or_default();
        let parked = |id: u64| self.windows.keys().find(|(_, window)| u64::from(*window) == id);
        let frame = |id: u32| window_bounds_by_id(id).map(|b| Frame { x: b.x, y: b.y, width: b.width, height: b.height });
        let Some(display) = self.display.as_ref().filter(|_| parked(beside).is_some()) else {
            return false;
        };
        let Some((pid, _)) = parked(window.into()) else { return false };
        let display = Frame { x: display.x, y: display.y, width: display.width, height: display.height };
        let (Some(moved), Some(other)) = (frame(window), frame(beside as u32)) else { return false };
        let Some((left, top)) = clear_of(display, other, moved, (x, y)) else { return false };
        // A busy application takes the position and moves later, or not at all.
        for _ in 0..3 {
            _ = with_window(*pid, window, |element| unsafe { set_point_attr(element, "AXPosition", left, top) });
            for _ in 0..20 {
                if frame(window).is_some_and(|now| beside_it(other, now, (x, y))) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        false
    }

    /// Put one parked window back. Removes the hidden display once nothing is
    /// parked on it.
    fn restore(&mut self, pid: i32, window: u32) -> bool {
        let Some(saved) = self.windows.remove(&(pid, window)) else { return false };
        _ = with_window(pid, window, |element| {
            move_to(element, saved.frame);
            if saved.minimized {
                std::thread::sleep(Duration::from_millis(150));
                unsafe { set_bool_attr(element, "AXMinimized", true) };
            }
        });
        if self.windows.is_empty()
            && let Some(display) = self.display.take()
        {
            _ = virtual_display::remove(display.display_id);
        }
        true
    }

    fn restore_all(&mut self) -> usize {
        let parked: Vec<_> = self.windows.keys().copied().collect();
        parked.into_iter().filter(|(pid, window)| self.restore(*pid, *window)).count()
    }
}

/// Whether the place `at` of `window`, as fractions, is not under `other`.
fn beside_it(other: Frame, window: Frame, at: (f64, f64)) -> bool {
    let (x, y) = (window.x + window.width * at.0, window.y + window.height * at.1);
    x < other.x || x >= other.x + other.width || y < other.y || y >= other.y + other.height
}

/// The corner for `window` on `display` at which its place `at`, as fractions,
/// is not under `other`: beside it, or else below it.
fn clear_of(display: Frame, other: Frame, window: Frame, at: (f64, f64)) -> Option<(f64, f64)> {
    const GAP: f64 = 8.0;
    let (x, y) = (window.width * at.0, window.height * at.1);
    let (right, bottom) = (other.x + other.width + GAP, other.y + other.height + GAP);
    if right.max(display.x + x) < display.x + display.width - GAP {
        return Some(((right - x).max(right.min(display.x + display.width - window.width)), display.y));
    }
    (bottom.max(display.y + y) < display.y + display.height - GAP).then(|| (display.x, (bottom - y).max(display.y)))
}

/// Where the displays in use are.
fn screens() -> Vec<Frame> {
    let mut ids = [0u32; 32];
    let mut count = 0;
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) } != 0 {
        return Vec::new();
    }
    let frame = |id: &u32| {
        let at = virtual_display::bounds_of(*id);
        Frame { x: at.x, y: at.y, width: at.width, height: at.height }
    };
    ids[..count as usize].iter().map(frame).collect()
}

/// The top left corner for a display `width` wide that meets `screens` only in
/// the lower left corner of one of them: to the left of all of them, and below
/// those that reach as far.
fn corner(screens: &[Frame], width: f64) -> Option<(f64, f64)> {
    let left = screens.iter().map(|screen| screen.x).min_by(f64::total_cmp)?;
    let reaching = screens.iter().filter(|screen| screen.x == left);
    let bottom = reaching.map(|screen| screen.y + screen.height).max_by(f64::total_cmp)?;
    Some((left - width, bottom))
}

/// Move the hidden display from beside the person's screen, where macOS puts a
/// new one, to its [`corner`]. Where macOS refuses, it stays there.
fn set_aside(display: virtual_display::DisplayInfo, screens: &[Frame]) -> virtual_display::DisplayInfo {
    let Some((x, y)) = corner(screens, display.width) else { return display };
    unsafe {
        let mut change = std::ptr::null_mut();
        if CGBeginDisplayConfiguration(&mut change) != 0 {
            return display;
        }
        if CGConfigureDisplayOrigin(change, display.display_id, x as i32, y as i32) != 0 {
            CGCancelDisplayConfiguration(change);
            return display;
        }
        CGCompleteDisplayConfiguration(change, WHILE_THIS_PROGRAM_RUNS);
    }
    virtual_display::bounds_of(display.display_id)
}

/// `kCGConfigureForAppOnly`.
const WHILE_THIS_PROGRAM_RUNS: u32 = 0;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(most: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGBeginDisplayConfiguration(change: *mut *mut std::ffi::c_void) -> i32;
    fn CGConfigureDisplayOrigin(change: *mut std::ffi::c_void, display: u32, x: i32, y: i32) -> i32;
    fn CGCompleteDisplayConfiguration(change: *mut std::ffi::c_void, option: u32) -> i32;
    fn CGCancelDisplayConfiguration(change: *mut std::ffi::c_void) -> i32;
}

/// Run `act` with the accessibility element of `window` in `pid`.
fn with_window<T>(pid: i32, window: u32, act: impl FnOnce(AXUIElementRef) -> T) -> Result<T, String> {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return Err(format!("no accessibility element for process {pid}"));
        }
        AXUIElementSetMessagingTimeout(app, 2.0);
        let windows = copy_ax_windows_including(app, pid, window);
        let found = windows.iter().copied().find(|element| ax_get_window_id(*element) == Some(window));
        let result = found.map(act).ok_or_else(|| format!(
            "window {window} is not on screen and its application does not list it, as with a tab that is not open. Open that tab or window first, then park it."
        ));
        for element in windows {
            core_foundation_release(element);
        }
        core_foundation_release(app);
        result
    }
}

fn move_to(element: AXUIElementRef, frame: Frame) {
    unsafe {
        if set_point_attr(element, "AXPosition", frame.x, frame.y) != kAXErrorSuccess {
            return;
        }
        _ = set_size_attr(element, "AXSize", frame.width, frame.height);
    }
}

unsafe extern "C" {
    fn CFRelease(value: *const std::ffi::c_void);
}

unsafe fn core_foundation_release(element: AXUIElementRef) {
    unsafe { CFRelease(element as *const std::ffi::c_void) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hidden_display_meets_the_screens_in_one_corner_only() {
        let at = |x: f64, y: f64, width: f64, height: f64| Frame { x, y, width, height };
        let laptop = at(0.0, 0.0, 1800.0, 1169.0);
        for (screens, place) in [
            (vec![laptop], (-1920.0, 1169.0)),
            (vec![laptop, at(1800.0, -200.0, 2560.0, 1440.0)], (-1920.0, 1169.0)),
            (vec![laptop, at(-2560.0, -300.0, 2560.0, 1440.0)], (-4480.0, 1140.0)),
            (vec![laptop, at(0.0, -1440.0, 2560.0, 1440.0)], (-1920.0, 1169.0)),
        ] {
            assert_eq!(corner(&screens, 1920.0), Some(place));
            let hidden = at(place.0, place.1, 1920.0, 1200.0);
            for screen in &screens {
                let beside = hidden.x + hidden.width >= screen.x && hidden.y + hidden.height > screen.y && hidden.y < screen.y + screen.height;
                let over = hidden.y + hidden.height >= screen.y && hidden.y <= screen.y + screen.height && hidden.x + hidden.width > screen.x;
                assert!(!beside && !over, "{hidden:?} shares an edge with {screen:?}");
            }
        }
        assert_eq!(corner(&[], 1920.0), None);
    }

    #[test]
    fn a_drop_into_another_parked_window_is_not_covered() {
        let at = |x: f64, y: f64, width: f64, height: f64| Frame { x, y, width, height };
        let display = at(-1920.0, 1169.0, 1920.0, 1200.0);
        for (other, window) in [
            (at(-1920.0, 1169.0, 900.0, 800.0), at(-1920.0, 1169.0, 700.0, 600.0)),
            (at(-1920.0, 1169.0, 1500.0, 1200.0), at(-1920.0, 1169.0, 1400.0, 900.0)),
            (at(-1920.0, 1169.0, 1920.0, 800.0), at(-1920.0, 1169.0, 1400.0, 900.0)),
        ] {
            for place in [(0.0, 0.0), (0.5, 0.5), (0.9, 0.95)] {
                let (x, y) = clear_of(display, other, window, place).unwrap();
                assert!(beside_it(other, Frame { x, y, ..window }, place));
                let (x, y) = (x + window.width * place.0, y + window.height * place.1);
                assert!(x > other.x + other.width || y > other.y + other.height, "{place:?} at {x}, {y}");
                assert!(x < display.x + display.width && y < display.y + display.height, "{place:?} at {x}, {y}");
            }
        }
        assert_eq!(clear_of(display, display, at(-1920.0, 1169.0, 700.0, 600.0), (0.5, 0.5)), None);
    }

    #[test]
    fn a_request_without_a_window_or_with_another_action_is_refused() {
        let mut parks = Parks::default();
        let never = Stop::default();
        assert!(parks.handle(&json!({ "action": "park" }), &never).is_err());
        assert!(parks.handle(&json!({ "action": "fly", "pid": 1, "window_id": 2 }), &never).is_err());
        assert_eq!(parks.handle(&json!({ "action": "restore", "pid": 1, "window_id": 2 }), &never).unwrap()["restored"], false);
        assert_eq!(parks.handle(&json!({ "action": "restore_all" }), &never).unwrap()["restored"], 0);
        // A stop that arrived while another request ran moves no window.
        never.now();
        let park = json!({ "action": "park", "pid": 1, "window_id": 2 });
        assert_eq!(parks.handle(&park, &never), Err(NOT_SENT.into()));
    }
}
