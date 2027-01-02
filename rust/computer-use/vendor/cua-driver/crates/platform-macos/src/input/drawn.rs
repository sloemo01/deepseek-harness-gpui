//! Background input for a window that draws its own controls.
//!
//! A 3D, audio or game application reads the mouse and the keyboard by itself.
//! It keeps its own pointer, its own list of held modifiers and its own active
//! window, and takes the real pointer's place when that window becomes active.
//! Input reaches it only in the order of a person's hand: the window is
//! active, the pointer moves to its place, the modifiers go down, then the key
//! or the button.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use core_foundation::base::{CFRelease, CFTypeRef};

use crate::ax::bindings as ax;

/// How long an answer about a window holds. One that lists controls now may
/// still be starting, and a start screen can give way to a canvas.
const LOOK_AGAIN: Duration = Duration::from_secs(5);
/// How long the application gets to become active after the focus record.
const ACTIVE_WAIT: Duration = Duration::from_millis(200);
/// How long AppKit takes to handle one record.
const SETTLE: Duration = Duration::from_millis(30);
/// A point of the window where nothing is drawn.
const OUTSIDE: (f64, f64) = (-40.0, -40.0);
const MOST_WINDOWS: usize = 256;

#[derive(Clone, Copy, Default)]
struct Known {
    draws: Option<(Instant, bool)>,
    /// It got the key status from [`enter`] once, and keeps it from then on
    /// whenever its application is active.
    keyed: bool,
    /// Where the virtual pointer was last, in points of the window.
    pointer: Option<(f64, f64)>,
}

static WINDOWS: Mutex<BTreeMap<u32, Known>> = Mutex::new(BTreeMap::new());

fn known<T>(wid: u32, change: impl FnOnce(&mut Known) -> T) -> T {
    let mut windows = WINDOWS.lock().unwrap_or_else(|error| error.into_inner());
    if windows.len() >= MOST_WINDOWS && !windows.contains_key(&wid) {
        windows.clear();
    }
    change(windows.entry(wid).or_default())
}

/// Remember where an event left the pointer in a window.
pub(super) fn pointer_at(wid: u32, local: (f64, f64)) {
    known(wid, |window| window.pointer = Some(local));
}

/// One child of a window, as far as [`only_a_frame`] asks.
struct Part {
    role: String,
    subrole: Option<String>,
    children: usize,
}

/// Whether a window lists nothing but its frame: the title, its buttons and
/// empty containers.
fn only_a_frame(parts: &[Part]) -> bool {
    parts.iter().all(|part| match part.role.as_str() {
        "AXButton" => matches!(
            part.subrole.as_deref(),
            Some("AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton")
        ),
        "AXStaticText" | "AXUnknown" | "AXGroup" | "AXImage" => part.children == 0,
        _ => false,
    })
}

fn parts_of(pid: i32, wid: u32) -> Option<Vec<Part>> {
    // SAFETY: every element is retained by the call that returns it and
    // released once here.
    unsafe {
        let app = ax::AXUIElementCreateApplication(pid);
        if app.is_null() {
            return None;
        }
        let mut parts = None;
        for window in ax::copy_ax_windows(app) {
            if parts.is_none() && ax::ax_get_window_id(window) == Some(wid) {
                parts = ax::copy_children_checked(window).ok().map(|children| {
                    children
                        .into_iter()
                        .map(|child| {
                            let inner = ax::copy_children(child);
                            let part = Part {
                                role: ax::copy_string_attr(child, "AXRole").unwrap_or_default(),
                                subrole: ax::copy_string_attr(child, "AXSubrole"),
                                children: inner.len(),
                            };
                            for element in inner.into_iter().chain([child]) {
                                CFRelease(element as CFTypeRef);
                            }
                            part
                        })
                        .collect()
                });
            }
            CFRelease(window as CFTypeRef);
        }
        CFRelease(app as CFTypeRef);
        parts
    }
}

/// Whether `wid` is a window of a native application that draws its own
/// controls, so its input needs the order this module gives it.
pub fn draws_itself(pid: i32, wid: u32) -> bool {
    if let Some((at, draws)) = known(wid, |window| window.draws) {
        if at.elapsed() < LOOK_AGAIN {
            return draws;
        }
    }
    let draws = super::mouse::native_pointer(pid)
        && super::keyboard::key_forwarder_for_pid(pid).is_none()
        && parts_of(pid, wid).is_some_and(|parts| !parts.is_empty() && only_a_frame(&parts));
    known(wid, |window| window.draws = Some((Instant::now(), draws)));
    draws
}

fn focused_in(pid: i32, wid: u32) -> bool {
    ax::focused_window_id_of_pid(pid).is_some_and(|window| window.own == wid)
}

/// Make the window active for its application, without raising it or taking
/// the keyboard from the person. False when macOS refused.
///
/// An application that is active already keeps its pointer, so nothing is sent
/// to it then. The records that give a window the key status arrive as a press
/// of the button, which counts at the last place of the pointer: they go out
/// once for a window, with the pointer outside of it.
pub fn enter(pid: i32, wid: u32) -> bool {
    if crate::apps::frontmost_pid() == Some(pid) {
        return true;
    }
    let keyed = known(wid, |window| window.keyed);
    if keyed && ax::app_counts_itself_active(pid) && focused_in(pid, wid) {
        return true;
    }
    if !super::skylight::activate_without_raise_with(pid as libc::pid_t, wid, false) {
        return false;
    }
    let end = Instant::now() + ACTIVE_WAIT;
    while !ax::app_counts_itself_active(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(SETTLE);
    if !keyed || !focused_in(pid, wid) {
        move_to(pid, wid, OUTSIDE);
        super::skylight::post_make_key_records(pid as libc::pid_t, wid);
        std::thread::sleep(SETTLE);
        known(wid, |window| window.keyed = true);
    }
    true
}

/// Send a pointer move to `local`, without remembering the place.
fn move_to(pid: i32, wid: u32, local: (f64, f64)) -> bool {
    let Some(frame) = crate::windows::window_bounds_by_id(wid) else {
        return false;
    };
    let rest = known(wid, |window| window.pointer);
    let sent = super::mouse::move_in_window(pid, wid, (frame.x + local.0, frame.y + local.1), local);
    known(wid, |window| window.pointer = rest);
    sent.is_ok()
}

/// Put the pointer back where the agent left it, or in the middle of a window
/// it never pointed at.
fn place(pid: i32, wid: u32) -> anyhow::Result<()> {
    let frame = crate::windows::window_bounds_by_id(wid)
        .ok_or_else(|| anyhow::anyhow!("window {wid} has no frame to point in"))?;
    let middle = (frame.width / 2.0, frame.height / 2.0);
    let at = known(wid, |window| *window.pointer.get_or_insert(middle));
    super::mouse::move_in_window(pid, wid, (frame.x + at.0, frame.y + at.1), at)
}

fn ready(pid: i32, wid: u32) -> anyhow::Result<()> {
    anyhow::ensure!(enter(pid, wid), "macOS did not make window {wid} active, so nothing was sent");
    place(pid, wid)
}

/// Move the virtual pointer to `local` in the window.
pub fn hover(pid: i32, wid: u32, local: (f64, f64)) -> anyhow::Result<()> {
    pointer_at(wid, local);
    ready(pid, wid)
}

/// Keep the pointer out of the window while another route makes it active, for
/// a chord that may be a menu command.
pub fn step_aside(pid: i32, wid: u32) {
    if draws_itself(pid, wid) && enter(pid, wid) {
        move_to(pid, wid, OUTSIDE);
    }
}

/// Press a key or chord at the virtual pointer.
pub fn press_key(pid: i32, wid: u32, key: &str, modifiers: &[&str]) -> anyhow::Result<()> {
    ready(pid, wid)?;
    with_modifiers(pid, modifiers, || super::keyboard::press_key(pid, key, modifiers))
}

/// Type text as the keys that type it. Returns how many characters went out.
pub fn type_text(pid: i32, wid: u32, text: &str, delay_ms: u64) -> anyhow::Result<usize> {
    ready(pid, wid)?;
    super::keyboard::type_text_while_keys(pid, text, delay_ms, || true)
}

/// Hold `modifiers` as keys of their own around `input`.
pub fn with_modifiers<T>(
    pid: i32,
    modifiers: &[&str],
    input: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    super::keyboard::with_pid_modifier_keys(pid, modifiers, input)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(role: &str, subrole: Option<&str>, children: usize) -> Part {
        Part { role: role.into(), subrole: subrole.map(Into::into), children }
    }

    #[test]
    fn a_window_that_lists_only_its_frame_draws_itself() {
        let mut parts = vec![
            part("AXButton", Some("AXCloseButton"), 0),
            part("AXButton", Some("AXFullScreenButton"), 1),
            part("AXButton", Some("AXMinimizeButton"), 0),
            part("AXStaticText", None, 0),
        ];
        assert!(only_a_frame(&parts));
        parts.push(part("AXGroup", None, 0));
        assert!(only_a_frame(&parts), "an empty container holds no control");
        parts.push(part("AXGroup", None, 3));
        assert!(!only_a_frame(&parts), "a page or a view with controls");
    }

    #[test]
    fn a_window_with_a_control_does_not_draw_itself() {
        for (role, subrole) in [
            ("AXButton", None),
            ("AXTextField", None),
            ("AXScrollArea", None),
            ("AXToolbar", None),
            ("AXWebArea", None),
        ] {
            assert!(!only_a_frame(&[part(role, subrole, 0)]), "{role}");
        }
    }

    #[test]
    fn the_pointer_stays_where_an_event_left_it() {
        let wid = u32::MAX - 7;
        pointer_at(wid, (12.0, 34.0));
        assert_eq!(known(wid, |window| window.pointer), Some((12.0, 34.0)));
    }
}
