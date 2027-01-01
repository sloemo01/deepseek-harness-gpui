//! The desktop with its icons, and the Dock. Added for DSH.
//!
//! WindowServer lists both as windows, of Finder and of the Dock, on levels of
//! their own. Accessibility does not: their controls hang directly off the
//! application, without an `AXWindow`, so a read of such a window found no
//! rows, and looked for the window on other Spaces for seconds first.

use crate::windows::{described_in_read, desktop_windows, WindowDescription, WindowInfo};

const FINDER: &str = "com.apple.finder";
const DOCK: &str = "com.apple.dock";
/// The level of the Dock itself. Its other windows, such as the ones of
/// Mission Control, are on other levels.
const DOCK_LEVEL: i32 = 20;

/// A part of the screen that is a window only to WindowServer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    Desktop,
    Dock,
}

impl Surface {
    fn from_level(bundle: &str, layer: i32) -> Option<Self> {
        match bundle {
            FINDER if layer < 0 => Some(Self::Desktop),
            DOCK if layer == DOCK_LEVEL => Some(Self::Dock),
            _ => None,
        }
    }

    /// Its `kind` in a window list.
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Dock => "dock",
        }
    }

    /// The role of the top-level element that holds its controls.
    pub(crate) fn root(self) -> &'static str {
        match self {
            Self::Desktop => "AXScrollArea",
            Self::Dock => "AXList",
        }
    }
}

/// The process that `query`, a name or bundle ID, means when it is a part of
/// the screen and no application of that name.
pub fn process_meant(query: &str) -> Option<i32> {
    let bundle = bundle_meant(query)?;
    let is = |pid: &i32| crate::apps::bundle_id_for_pid(*pid).as_deref() == Some(bundle);
    if bundle == FINDER {
        return crate::apps::list_running_apps().iter().map(|app| app.pid).find(is);
    }
    // The Dock is left out of the running applications.
    let listed = crate::windows::all_windows_any_layer();
    listed.iter().filter(|window| window.layer == DOCK_LEVEL).map(|window| window.pid).find(is)
}

fn bundle_meant(query: &str) -> Option<&'static str> {
    let query = query.trim();
    if query == DOCK || query.eq_ignore_ascii_case("dock") {
        Some(DOCK)
    } else {
        query.eq_ignore_ascii_case("desktop").then_some(FINDER)
    }
}

fn of_owner(pid: i32, layer: i32) -> Option<Surface> {
    // Most windows are on the level of ordinary ones: no need to ask whose.
    (layer < 0 || layer == DOCK_LEVEL)
        .then(|| crate::apps::bundle_id_for_pid(pid))
        .flatten()
        .and_then(|bundle| Surface::from_level(&bundle, layer))
}

/// What the window with this id is, when it is no ordinary one.
pub(crate) fn by_id(window_id: u32) -> Option<Surface> {
    described_in_read(window_id).as_ref().and_then(of_description)
}

pub(crate) fn of_description(window: &WindowDescription) -> Option<Surface> {
    of_owner(window.pid, window.layer)
}

/// What a listed window is, when it is no ordinary one.
pub(crate) fn of(window: &WindowInfo) -> Option<Surface> {
    of_owner(window.pid, window.layer)
}

/// The desktops of `pid`, one for each display, when it is Finder: the other
/// window lists leave them out.
pub(crate) fn desktops(pid: i32) -> Vec<WindowInfo> {
    if crate::apps::bundle_id_for_pid(pid).as_deref() != Some(FINDER) {
        return Vec::new();
    }
    desktop_windows(pid).into_iter().filter(|window| window.layer < 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_finders_desktop_and_the_dock_itself_are_surfaces() {
        assert_eq!(Surface::from_level(FINDER, -2_147_483_603), Some(Surface::Desktop));
        assert_eq!(Surface::from_level(DOCK, 20), Some(Surface::Dock));
        assert_eq!(Surface::from_level(FINDER, 0), None, "a folder's window");
        assert_eq!(Surface::from_level(DOCK, 18), None, "Mission Control");
        assert_eq!(Surface::from_level("com.example.app", -2_147_483_603), None);
        assert_eq!(bundle_meant(" Desktop "), Some(FINDER));
        assert_eq!(bundle_meant("com.apple.dock"), Some(DOCK));
        assert_eq!(bundle_meant("Docker Desktop"), None);
    }
}
