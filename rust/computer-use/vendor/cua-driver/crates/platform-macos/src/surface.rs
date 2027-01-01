//! The desktop with its icons, and the Dock. Added for DSH.
//!
//! WindowServer lists both as windows, of Finder and of the Dock, on levels of
//! their own. Accessibility does not: their controls hang directly off the
//! application, without an `AXWindow`, so a read of such a window found no
//! rows, and looked for the window on other Spaces for seconds first.

use crate::ax::bindings::{kAXErrorAttributeUnsupported, AXError, AXUIElementRef};
use crate::ax::exact_target::{parent_of, role_of};
use crate::ax::snapshot::RetainedElement;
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

    /// Whether `element` is one of its controls. They name no window, so what
    /// tells is the element they hang off the application by.
    ///
    /// # Safety
    ///
    /// `element` must be a valid `AXUIElementRef` for the duration of the call.
    pub(crate) unsafe fn holds(self, element: AXUIElementRef) -> bool {
        let element = RetainedElement::retain(element as usize);
        top_role(element, role_of, parent_of).as_deref() == Some(self.root())
    }

    /// What to add to the result when an icon was asked to open and `err`
    /// came back. Finder opens an icon of the desktop and answers with this
    /// error all the same, so it does not tell whether the icon opened.
    pub(crate) fn opened_despite(self, err: AXError) -> Option<&'static str> {
        (self == Self::Desktop && err == kAXErrorAttributeUnsupported).then_some(
            "the desktop answers with an error also when an icon opened; list the windows to see \
             what did",
        )
    }

    /// Why pointer and key input is refused here, and what works instead.
    pub(crate) fn takes_elements_only(self) -> &'static str {
        match self {
            Self::Desktop => {
                "the desktop takes no pointer or key input in the background; act on one of its \
                 icons by element_token: double_click opens it"
            }
            Self::Dock => {
                "the Dock takes no pointer or key input in the background; act on one of its \
                 items by element_token: click presses it"
            }
        }
    }
}

/// How far up from a control its surface is looked for.
const MAX_DEPTH: usize = 16;

/// The role of the element right below the application that `element` is in.
/// `None` when a read fails on the way.
fn top_role<E>(
    element: E,
    role: impl Fn(&E) -> Option<String>,
    parent: impl Fn(&E) -> Option<E>,
) -> Option<String> {
    let mut below = role(&element)?;
    let mut current = element;
    for _ in 0..MAX_DEPTH {
        current = parent(&current)?;
        let above = role(&current)?;
        if above == "AXApplication" {
            return Some(below);
        }
        below = above;
    }
    None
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

/// Whether `pid` is Finder or the Dock.
pub(crate) fn owned_by(pid: i32) -> bool {
    matches!(crate::apps::bundle_id_for_pid(pid).as_deref(), Some(FINDER | DOCK))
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

    #[test]
    fn only_the_desktops_own_error_leaves_an_open_undecided() {
        assert!(Surface::Desktop.opened_despite(kAXErrorAttributeUnsupported).is_some());
        assert!(Surface::Desktop.opened_despite(crate::ax::bindings::kAXErrorCannotComplete).is_none());
        assert!(Surface::Dock.opened_despite(kAXErrorAttributeUnsupported).is_none());
    }

    #[test]
    fn a_control_belongs_to_the_surface_it_hangs_off_the_application_by() {
        // (role, parent)
        let nodes = [
            ("AXApplication", None),
            ("AXList", Some(0)),
            ("AXDockItem", Some(1)),
            ("AXScrollArea", Some(0)),
            ("AXGroup", Some(3)),
            ("AXImage", Some(4)),
            ("AXWindow", Some(0)),
            ("AXScrollArea", Some(6)),
            ("AXImage", Some(7)),
            ("AXImage", None),
            ("AXGroup", Some(10)),
        ];
        let top = |element: usize| {
            top_role(element, |&i| Some(nodes[i].0.to_owned()), |&i| nodes[i].1)
        };
        assert_eq!(top(2).as_deref(), Some(Surface::Dock.root()));
        assert_eq!(top(5).as_deref(), Some(Surface::Desktop.root()));
        assert_eq!(top(8).as_deref(), Some("AXWindow"), "an icon in a folder's window");
        assert_eq!(top(9), None, "a parent that cannot be read");
        assert_eq!(top(10), None, "a cycle ends");
        assert_eq!(top(0), None, "the application itself");
    }
}
