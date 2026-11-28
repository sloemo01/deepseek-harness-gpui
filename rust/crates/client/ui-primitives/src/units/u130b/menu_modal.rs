//! Menu-submenu and modal-layer behavior models.
//!
//! Browser hit-testing/focus are represented as host-provided facts. Ownership,
//! focus restoration, pointer grace, paging, and key routing match the hooks.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubmenuState {
    pub open_key: Option<String>,
    pub hidden: bool,
    pub needs_page: bool,
    pub page: usize,
    pub pointer: Option<(f32, f32)>,
    pub pointer_grace_until_ms: u64,
}

impl Default for SubmenuState {
    fn default() -> Self {
        Self {
            open_key: None,
            hidden: false,
            needs_page: false,
            page: 0,
            pointer: None,
            pointer_grace_until_ms: 0,
        }
    }
}

pub const SUBMENU_POINTER_GRACE_MS: u64 = 200;
/// Gap between parent and child menu cards (`SUBMENU_GAP`).
pub const SUBMENU_GAP: f32 = 4.0;
/// Layout viewport margin shared by menu cards (`SUBMENU_MARGIN`).
pub const SUBMENU_MARGIN: f32 = 12.0;

/// True when neither side of the parent card can hold the child card.
/// This is the exact width-based decision from `menu-submenu-position.ts`.
pub fn submenu_needs_page(parent: Rect, width: f32, viewport_width: f32) -> bool {
    let right = parent.right + SUBMENU_GAP + width <= viewport_width - SUBMENU_MARGIN;
    let left = parent.left - SUBMENU_GAP - width >= SUBMENU_MARGIN;
    !right && !left
}

impl SubmenuState {
    pub fn open_child(&mut self, key: impl Into<String>) {
        self.open_key = Some(key.into());
        self.hidden = false;
    }

    pub fn close(&mut self) {
        self.open_key = None;
        self.hidden = false;
        self.page = 0;
    }

    /// Measure whether the child must replace its parent as one page. The
    /// oracle decides this from horizontal side-card fit, never child height.
    pub fn measure(&mut self, parent: Rect, width: f32, viewport_width: f32) {
        self.needs_page = submenu_needs_page(parent, width, viewport_width);
        if !self.needs_page {
            self.page = 0;
        }
    }

    pub fn set_pointer(&mut self, x: f32, y: f32, now_ms: u64) {
        self.pointer = Some((x, y));
        self.pointer_grace_until_ms = now_ms + SUBMENU_POINTER_GRACE_MS;
    }

    pub fn within_grace(&self, now_ms: u64) -> bool {
        now_ms <= self.pointer_grace_until_ms
    }

    /// Collapse only from a root-row pointer hit; moving inside the submenu or
    /// the diagonal grace corridor retains the open child.
    pub fn collapse_from(
        &mut self,
        x: f32,
        y: f32,
        now_ms: u64,
        in_root_row: bool,
        in_submenu: bool,
    ) -> bool {
        if in_root_row && !in_submenu && !self.within_grace(now_ms) {
            self.close();
            true
        } else {
            let _ = (x, y);
            false
        }
    }
}

pub const MENU_POPUP_SELECTOR: &str = "[data-menu-popup], [role=\"menu\"]";
pub const MODAL_SELECTOR: &str =
    "[role=\"dialog\"][aria-modal=\"true\"], [data-menu-popup], [role=\"menu\"]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerKind {
    Modal,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalTabTarget {
    None,
    Dialog,
    Focusable(usize),
}

/// Focus location supplied by the host for the exact modal Tab contract.
/// DOM containment and menu-popup membership cannot be derived inside GPUI's
/// retained element tree, so the integration resolves them once per key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalFocusPosition {
    Dialog,
    Focusable(usize),
    NonFocusable,
    Outside,
    MenuPopup,
}

/// Initial focus selection from `useModalLayer`: an explicit
/// `data-modal-autofocus` control wins, then the first focusable control, then
/// the dialog itself. Focus already inside the dialog is never moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalInitialTarget {
    AlreadyInside,
    Autofocus,
    FirstFocusable,
    Dialog,
}

pub fn modal_initial_target(
    active_inside: bool,
    has_autofocus: bool,
    has_focusable: bool,
) -> ModalInitialTarget {
    if active_inside {
        ModalInitialTarget::AlreadyInside
    } else if has_autofocus {
        ModalInitialTarget::Autofocus
    } else if has_focusable {
        ModalInitialTarget::FirstFocusable
    } else {
        ModalInitialTarget::Dialog
    }
}

/// Targets computed when the top modal unregisters. The immediate target is
/// the oracle cleanup focus; the deferred target is revalidated after the close
/// render because focus may still be inside the retained dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModalFocusRestoration {
    pub immediate_target: Option<u64>,
    pub deferred_target: Option<u64>,
}

/// Revalidate the deferred restoration exactly as the post-close layout effect:
/// retained-dialog focus returns only to a connected target that is not inert,
/// hidden, or behind another modal.
pub fn deferred_restore_target(
    target: Option<u64>,
    focus_inside_dialog: bool,
    target_connected: bool,
    target_inert_or_hidden: bool,
    target_behind_modal: bool,
) -> Option<u64> {
    if focus_inside_dialog && target_connected && !target_inert_or_hidden && !target_behind_modal {
        target
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerEntry {
    pub id: u64,
    pub kind: LayerKind,
    pub foreground: bool,
}

/// Per-window modal/menu stack. Menus above a modal own dismissal first;
/// `close_top_modal` refuses when a menu is foreground or a menu sits higher.
#[derive(Clone, Debug, Default)]
pub struct ModalLayerModel {
    pub next_id: u64,
    pub stack: Vec<LayerEntry>,
    pub focused_before: HashMap<u64, u64>,
    pub focused_inside: HashMap<u64, u64>,
}

impl ModalLayerModel {
    pub fn register(&mut self, kind: LayerKind) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.stack.push(LayerEntry {
            id,
            kind,
            foreground: true,
        });
        id
    }

    /// Compatibility form for hosts that know the captured pre-modal control is
    /// still connected. Prefer [`Self::unregister_exact`], whose connectivity
    /// fact decides the oracle's fallback to the next underlying modal.
    pub fn unregister(&mut self, id: u64) -> Option<u64> {
        self.unregister_exact(id, true).immediate_target
    }

    /// Unregister using the exact `useModalLayer` cleanup selection. Only a
    /// top layer restores focus; a disconnected invoker falls back to the
    /// topmost underlying registered modal element, never to a control merely
    /// remembered inside the closing dialog.
    pub fn unregister_exact(&mut self, id: u64, previous_connected: bool) -> ModalFocusRestoration {
        let was_top = self.stack.last().is_some_and(|entry| entry.id == id);
        let previous = self.focused_before.remove(&id);
        self.focused_inside.remove(&id);
        let underlying_modal = self
            .stack
            .iter()
            .rev()
            .find(|entry| entry.id != id && entry.kind == LayerKind::Modal)
            .map(|entry| entry.id);
        self.stack.retain(|entry| entry.id != id);
        let target = if was_top {
            previous.filter(|_| previous_connected).or(underlying_modal)
        } else {
            None
        };
        ModalFocusRestoration {
            immediate_target: target,
            deferred_target: target,
        }
    }

    pub fn remember_previous_focus(&mut self, modal: u64, focus: u64) {
        self.focused_before.insert(modal, focus);
    }

    pub fn remember_modal_focus(&mut self, modal: u64, focus: u64) {
        self.focused_inside.insert(modal, focus);
    }

    pub fn top(&self) -> Option<&LayerEntry> {
        self.stack.last()
    }

    pub fn top_modal(&self) -> Option<&LayerEntry> {
        self.stack
            .iter()
            .rev()
            .find(|entry| entry.kind == LayerKind::Modal)
    }

    pub fn is_top_modal(&self, id: u64) -> bool {
        self.top_modal().is_some_and(|entry| entry.id == id)
    }

    /// The oracle closes only the topmost foreground modal. Higher nested menu
    /// layers consume Escape first and therefore prevent closing.
    pub fn close_top_modal(&mut self) -> Option<u64> {
        let top = self.top()?.clone();
        if top.kind != LayerKind::Modal || !top.foreground {
            return None;
        }
        self.stack.pop();
        Some(top.id)
    }

    pub fn is_behind_modal(&self, id: u64) -> bool {
        let Some(position) = self.stack.iter().position(|entry| entry.id == id) else {
            return false;
        };
        self.stack[position + 1..]
            .iter()
            .any(|entry| entry.kind == LayerKind::Modal)
    }

    /// Escape guard: composing, repeated, or modified keystrokes do not close.
    pub fn escape_allowed(
        composing: bool,
        repeat: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
        shift: bool,
    ) -> bool {
        !(composing || repeat || ctrl || alt || meta || shift)
    }

    /// Focus-trap Tab cycling across the ordered focusables supplied by the host.
    /// This compatibility form cannot represent the dialog fallback used when
    /// the dialog contains no focusable controls; prefer [`Self::trap_tab_target`].
    pub fn trap_tab(current: Option<usize>, count: usize, shift: bool) -> Option<usize> {
        match Self::trap_tab_target(current, count, shift) {
            ModalTabTarget::None => None,
            ModalTabTarget::Dialog => None,
            ModalTabTarget::Focusable(index) => Some(index),
        }
    }

    /// Exact Tab target. A control-free dialog traps focus on the dialog itself
    /// instead of allowing focus to escape the modal layer.
    pub fn trap_tab_target(current: Option<usize>, count: usize, shift: bool) -> ModalTabTarget {
        if count == 0 {
            return ModalTabTarget::Dialog;
        }
        let position = current.map_or(ModalFocusPosition::Dialog, ModalFocusPosition::Focusable);
        Self::trap_tab_position(position, count, shift)
    }

    /// Exact position-aware Tab trap. A portaled menu owns traversal while it
    /// contains focus; otherwise the browser handler traps only from the dialog,
    /// outside the dialog, or at the first/last focusable edge.
    pub fn trap_tab_position(
        position: ModalFocusPosition,
        count: usize,
        shift: bool,
    ) -> ModalTabTarget {
        if position == ModalFocusPosition::MenuPopup {
            return ModalTabTarget::None;
        }
        if count == 0 {
            return match position {
                ModalFocusPosition::Dialog | ModalFocusPosition::Outside => ModalTabTarget::Dialog,
                _ => ModalTabTarget::None,
            };
        }
        let first = 0;
        let last = count - 1;
        let at_edge = match position {
            ModalFocusPosition::Dialog | ModalFocusPosition::Outside => true,
            ModalFocusPosition::Focusable(index) if shift => index == first,
            ModalFocusPosition::Focusable(index) => index == last,
            ModalFocusPosition::NonFocusable | ModalFocusPosition::MenuPopup => false,
        };
        if !at_edge {
            return ModalTabTarget::None;
        }
        ModalTabTarget::Focusable(if shift { last } else { first })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_escape_ownership_is_stack_exact() {
        let mut model = ModalLayerModel::default();
        let modal = model.register(LayerKind::Modal);
        let menu = model.register(LayerKind::Menu);
        assert_eq!(model.close_top_modal(), None);
        assert_eq!(model.unregister(menu), None);
        assert_eq!(model.close_top_modal(), Some(modal));
        assert!(model.stack.is_empty());
    }

    #[test]
    fn focus_trap_cycles_both_directions() {
        assert_eq!(ModalLayerModel::trap_tab(None, 3, false), Some(0));
        assert_eq!(ModalLayerModel::trap_tab(None, 3, true), Some(2));
        assert_eq!(ModalLayerModel::trap_tab(Some(2), 3, false), Some(0));
        assert_eq!(ModalLayerModel::trap_tab(Some(0), 3, true), Some(2));
    }

    #[test]
    fn submenu_collapses_only_from_root_after_grace() {
        let mut state = SubmenuState::default();
        state.open_child("child");
        state.set_pointer(10.0, 10.0, 100);
        assert!(!state.collapse_from(1.0, 1.0, 200, true, false));
        assert!(state.collapse_from(1.0, 1.0, 301, true, false));
        assert_eq!(state.open_key, None);
    }

    #[test]
    fn submenu_page_measurement_is_horizontal_side_fit() {
        let parent = Rect {
            left: 100.0,
            right: 300.0,
            top: 0.0,
            bottom: 100.0,
        };
        assert!(!submenu_needs_page(parent, 200.0, 800.0));
        assert!(submenu_needs_page(parent, 700.0, 800.0));
        let mut state = SubmenuState::default();
        state.measure(parent, 700.0, 800.0);
        assert!(state.needs_page);
    }

    #[test]
    fn control_free_modal_traps_tab_on_the_dialog_and_restore_is_top_only() {
        assert_eq!(
            ModalLayerModel::trap_tab_target(None, 0, false),
            ModalTabTarget::Dialog
        );
        assert_eq!(
            ModalLayerModel::trap_tab_target(Some(0), 0, true),
            ModalTabTarget::Dialog
        );
        let mut model = ModalLayerModel::default();
        let first = model.register(LayerKind::Modal);
        let second = model.register(LayerKind::Modal);
        model.remember_previous_focus(first, 10);
        model.remember_previous_focus(second, 20);
        assert_eq!(model.unregister(first), None);
        assert_eq!(model.unregister(second), Some(20));
    }

    #[test]
    fn focus_position_trap_matches_menu_dialog_edge_and_midlist_ownership() {
        assert_eq!(
            ModalLayerModel::trap_tab_position(ModalFocusPosition::MenuPopup, 3, false),
            ModalTabTarget::None
        );
        assert_eq!(
            ModalLayerModel::trap_tab_position(ModalFocusPosition::Focusable(1), 3, false),
            ModalTabTarget::None
        );
        assert_eq!(
            ModalLayerModel::trap_tab_position(ModalFocusPosition::Focusable(2), 3, false),
            ModalTabTarget::Focusable(0)
        );
        assert_eq!(
            ModalLayerModel::trap_tab_position(ModalFocusPosition::Outside, 3, true),
            ModalTabTarget::Focusable(2)
        );
        assert_eq!(
            ModalLayerModel::trap_tab_position(ModalFocusPosition::NonFocusable, 0, false),
            ModalTabTarget::None
        );
    }

    #[test]
    fn restoration_falls_back_to_underlying_modal_and_revalidates_deferred_target() {
        let mut model = ModalLayerModel::default();
        let first = model.register(LayerKind::Modal);
        let second = model.register(LayerKind::Modal);
        model.remember_previous_focus(second, 20);
        let restoration = model.unregister_exact(second, false);
        assert_eq!(restoration.immediate_target, Some(first));
        assert_eq!(restoration.deferred_target, Some(first));
        assert_eq!(
            deferred_restore_target(restoration.deferred_target, true, true, false, false),
            Some(first)
        );
        assert_eq!(
            deferred_restore_target(restoration.deferred_target, true, true, true, false),
            None
        );
        assert_eq!(
            deferred_restore_target(restoration.deferred_target, false, true, false, false),
            None
        );
    }

    #[test]
    fn initial_focus_prefers_autofocus_then_first_control_then_dialog() {
        assert_eq!(
            modal_initial_target(true, true, true),
            ModalInitialTarget::AlreadyInside
        );
        assert_eq!(
            modal_initial_target(false, true, true),
            ModalInitialTarget::Autofocus
        );
        assert_eq!(
            modal_initial_target(false, false, true),
            ModalInitialTarget::FirstFocusable
        );
        assert_eq!(
            modal_initial_target(false, false, false),
            ModalInitialTarget::Dialog
        );
    }
}
