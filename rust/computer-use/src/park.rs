//! Parking: a window the agent works in, moved off the person's screens onto
//! a display only the agent uses, and put back afterwards.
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
            _ => Err("park action must be park, restore or restore_all".into()),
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
                let display = virtual_display::create(DISPLAY_WIDTH, DISPLAY_HEIGHT, DISPLAY_NAME)?;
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
        let result = found.map(act).ok_or_else(|| format!("window {window} has no accessibility element"));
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
