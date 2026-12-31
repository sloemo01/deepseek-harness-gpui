//! Control Center, the panel behind the menu bar item of the same name.
//!
//! It is no ordinary application: it runs all the time without a window,
//! opening its bundle does nothing, and its panel exists only while it is
//! open. The menu bar item opens and closes the panel. Up to macOS 26 the item
//! belongs to Control Center itself, later to MenuBarAgent.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;

use crate::apps::AppInfo;
use crate::ax::bindings::{
    copy_children, copy_string_attr, kAXErrorSuccess, perform_action, AXUIElementCreateApplication,
    AXUIElementRef,
};
use crate::windows::{pid_on_screen_windows_any_layer, WindowInfo};

pub const BUNDLE_ID: &str = "com.apple.controlcenter";
pub const NAME: &str = "Control Center";
const PATH: &str = "/System/Library/CoreServices/ControlCenter.app";
const ITEM: &str = "com.apple.menuextra.controlcenter";
/// Whose menu bar can hold the item.
const HOSTS: [&str; 2] = ["com.apple.MenuBarAgent", BUNDLE_ID];
/// Levels between an application and its menu bar items.
const DEPTH: usize = 6;
/// The height of the menu bar and more: a smaller window is a menu bar item.
const MIN_PANEL_HEIGHT: f64 = 60.0;
/// The `kind` of the panel in a window list. Its level is that of menus.
pub(crate) const PANEL_KIND: &str = "control_center";
const OPENS_WITHIN: Duration = Duration::from_secs(2);
const CLOSES_WITHIN: Duration = Duration::from_secs(1);
/// From the details of a control, the item first leads back to all controls.
const CLOSING_PRESSES: usize = 3;
/// The action that the details of a control list for going back to all controls.
/// The panel accepts it and stays as it is. macOS translates its name; in
/// another language it is an action like any other.
pub(crate) const LEAVES_DETAILS: &str = "hide details";
/// How long the panel takes to follow an action, and more.
const FOLLOWS_WITHIN: Duration = Duration::from_millis(500);
/// The item toggles the panel, so two callers at once would undo each other.
static TOGGLING: Mutex<()> = Mutex::new(());

/// Whether `query`, a name, bundle ID or path, means Control Center. macOS
/// spells the name differently by region and translates it.
pub fn is_meant(query: &str) -> bool {
    let query = query.trim();
    let plain: String = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    query == BUNDLE_ID
        || query.trim_end_matches('/') == PATH
        || ["controlcenter", "controlcentre"].contains(&plain.as_str())
        || shown_name().is_some_and(|name| name.to_lowercase() == query.to_lowercase())
}

/// Its row in the list of applications, while it runs.
pub(crate) fn info() -> Option<AppInfo> {
    Some(AppInfo {
        name: NAME.into(),
        pid: running(BUNDLE_ID)?.0,
        bundle_id: Some(BUNDLE_ID.into()),
        running: true,
        active: false,
        launch_path: Some(PATH.into()),
        kind: Some("desktop".into()),
        last_used: None,
    })
}

/// Open the panel and return the process with its window. One that is open
/// stays open. Blocks until the window is there.
///
/// # Errors
/// The menu bar has no such item, or no panel came.
pub fn open() -> anyhow::Result<(i32, Vec<WindowInfo>)> {
    let _alone = alone();
    let pid = pid()?;
    let mut panels = panels(pid);
    if panels.is_empty() {
        press_item()?;
        panels = wait(OPENS_WITHIN, || {
            Some(self::panels(pid)).filter(|panels| !panels.is_empty())
        })
        .ok_or_else(|| anyhow::anyhow!("Control Center did not open."))?;
    }
    Ok((pid, panels))
}

/// Close the panel if it is open.
///
/// # Errors
/// The menu bar has no such item, or the panel stayed.
pub fn close() -> anyhow::Result<()> {
    let _alone = alone();
    let pid = pid()?;
    let closed = || panels(pid).is_empty().then_some(());
    for _ in 0..CLOSING_PRESSES {
        if closed().is_some() {
            return Ok(());
        }
        press_item()?;
        wait(CLOSES_WITHIN, closed);
    }
    closed().ok_or_else(|| anyhow::anyhow!("Control Center did not close."))
}

/// After [`LEAVES_DETAILS`]: when `stayed` still says after a moment that the
/// details are open, the menu bar item leads back to all controls. Returns
/// whether it did.
///
/// # Errors
/// The menu bar has no such item, or the panel did not come back.
pub fn back_unless_followed(stayed: impl Fn() -> bool) -> anyhow::Result<bool> {
    if wait(FOLLOWS_WITHIN, || (!stayed()).then_some(())).is_some() {
        return Ok(false);
    }
    {
        let _alone = alone();
        press_item()?;
        wait(FOLLOWS_WITHIN, || (!stayed()).then_some(()));
    }
    // It closes a panel that showed all controls already.
    open()?;
    Ok(true)
}

/// Whether `pid` is Control Center.
pub fn is(pid: i32) -> bool {
    running(BUNDLE_ID).is_some_and(|(own, _)| own == pid)
}

fn alone() -> MutexGuard<'static, ()> {
    TOGGLING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pid() -> anyhow::Result<i32> {
    running(BUNDLE_ID)
        .map(|(pid, _)| pid)
        .ok_or_else(|| anyhow::anyhow!("Control Center is not running."))
}

fn running(bundle: &str) -> Option<(i32, Option<String>)> {
    let apps = unsafe {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle))
    };
    (0..apps.count())
        .map(|index| unsafe { apps.objectAtIndex(index) })
        .find(|app| unsafe { !app.isTerminated() })
        .map(|app| unsafe {
            (
                app.processIdentifier(),
                app.localizedName().map(|name| name.to_string()),
            )
        })
}

fn shown_name() -> Option<String> {
    running(BUNDLE_ID)?.1
}

fn panels(pid: i32) -> Vec<WindowInfo> {
    let mut windows = pid_on_screen_windows_any_layer(pid);
    windows.retain(|window| is_panel_of(window, pid));
    windows
}

/// Whether `window` is the panel. Only a window above the ordinary ones is
/// looked up.
pub(crate) fn is_panel(window: &WindowInfo) -> bool {
    window.layer > 0 && running(BUNDLE_ID).is_some_and(|(pid, _)| is_panel_of(window, pid))
}

fn is_panel_of(window: &WindowInfo, pid: i32) -> bool {
    window.pid == pid && window.bounds.height > MIN_PANEL_HEIGHT
}

fn wait<T>(within: Duration, mut done: impl FnMut() -> Option<T>) -> Option<T> {
    let started = Instant::now();
    loop {
        if let Some(value) = done() {
            return Some(value);
        }
        if started.elapsed() >= within {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn press_item() -> anyhow::Result<()> {
    for (host, _) in HOSTS.iter().filter_map(|bundle| running(bundle)) {
        let root = unsafe { AXUIElementCreateApplication(host) };
        if root.is_null() {
            continue;
        }
        // `press_below` releases `root` with the rest of what it walks.
        if let Some(result) = unsafe { press_below(root, DEPTH) } {
            anyhow::ensure!(
                result == kAXErrorSuccess,
                "The Control Center menu bar item could not be pressed ({result})."
            );
            return Ok(());
        }
    }
    anyhow::bail!("The menu bar shows no Control Center item.")
}

/// Press the item at or below `element`, which this releases. `None` when it
/// is not there.
unsafe fn press_below(element: AXUIElementRef, depth: usize) -> Option<i32> {
    let mut result = None;
    if copy_string_attr(element, "AXIdentifier").as_deref() == Some(ITEM) {
        result = Some(perform_action(element, "AXPress"));
    } else if depth > 0 {
        for child in copy_children(element) {
            if result.is_none() {
                result = press_below(child, depth - 1);
            } else {
                core_foundation::base::CFRelease(child as _);
            }
        }
    }
    core_foundation::base::CFRelease(element as _);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_meant_by_each_of_its_names_and_by_nothing_else() {
        for name in [
            "Control Center",
            "control centre",
            "ControlCenter",
            BUNDLE_ID,
            PATH,
            "/System/Library/CoreServices/ControlCenter.app/",
        ] {
            assert!(is_meant(name), "{name}");
        }
        for name in [
            "Notification Center",
            "Control",
            "Center",
            "com.apple.controlcenter.helper",
            "",
        ] {
            assert!(!is_meant(name), "{name}");
        }
    }
}
