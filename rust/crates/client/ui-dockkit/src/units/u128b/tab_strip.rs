//! Pure tab-strip interaction rules, ported from `components/TabPanel.tsx`.
//!
//! GPUI owns elements, focus, scrolling, and menus; these functions own the
//! exact decisions so the native renderer does not rederive them by hand.

use super::adapter::DockLabels;
use super::render::SplitBlock;
use crate::units::u128b::types::{PaneId, PaneNode, TabId};
use crate::units::u128c::geometry::Rect;

/// The chip a navigation key moves focus to, in the WAI-ARIA tabs pattern
/// with manual activation: Left and Right step through the strip and wrap,
/// Home and End jump to its ends.
pub fn chip_to_focus(key: &str, tabs: &[TabId], tab_id: &TabId) -> Option<TabId> {
    let count = tabs.len();
    let index = tabs.iter().position(|id| id == tab_id)?;
    match key {
        "ArrowLeft" => tabs.get((index + count.saturating_sub(1)) % count).cloned(),
        "ArrowRight" => tabs.get((index + 1) % count).cloned(),
        "Home" => tabs.first().cloned(),
        "End" => tabs.last().cloned(),
        _ => None,
    }
}

/// Whether a key selects the focused chip.
pub fn selects(key: &str) -> bool {
    key == "Enter" || key == " "
}

/// What a key press on a chip itself does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ChipKeyAction {
    /// Move focus to another chip without selecting it.
    FocusChip(TabId),
    /// Select the pressed chip.
    SelectTab,
    /// Not a chip key, or a key event the oracle ignores.
    Ignore,
}

/// The oracle's chip-key gate: events retargeted from a nested control,
/// modified keys, and composing input are ignored. Navigation moves focus only;
/// Enter and Space select.
pub fn chip_key_action(
    key: &str,
    tabs: &[TabId],
    tab_id: &TabId,
    target_is_current: bool,
    alt_key: bool,
    ctrl_key: bool,
    meta_key: bool,
    shift_key: bool,
    composing: bool,
) -> ChipKeyAction {
    if !target_is_current || alt_key || ctrl_key || meta_key || shift_key || composing {
        return ChipKeyAction::Ignore;
    }
    if let Some(next) = chip_to_focus(key, tabs, tab_id) {
        return ChipKeyAction::FocusChip(next);
    }
    if selects(key) {
        return ChipKeyAction::SelectTab;
    }
    ChipKeyAction::Ignore
}

/// The strip claims window dragging only while no pane floats.
pub fn strip_window_drag_claimed(float_count: usize) -> bool {
    float_count == 0
}

/// Whether clicking a pane body records pane focus.
pub fn pane_click_focuses(active_pane_id: &PaneId, pane_id: &PaneId) -> bool {
    active_pane_id != pane_id
}

/// Whether the embedder hides rather than disables a blocked split control.
pub fn split_control_hidden(hide_split_when_blocked: bool, block: Option<SplitBlock>) -> bool {
    hide_split_when_blocked && block.is_some()
}

/// Whether clicking a chip produces a focus intent. The active pane's selected
/// chip changes nothing and records nothing.
pub fn activation_changes(active_pane_id: &PaneId, pane: &PaneNode, tab_id: &TabId) -> bool {
    !(active_pane_id == &pane.id && pane.active_tab_id.as_ref() == Some(tab_id))
}

/// Whether a middle auxiliary click closes a tab. The oracle requires the
/// middle button, every mouse button released at aux-click time, and the
/// embedder's close eligibility; it never selects the tab first.
pub fn middle_click_closes(button: i32, buttons: u32, closable: bool) -> bool {
    button == 1 && buttons == 0 && closable
}

/// A pane's lone unclosable chip is quiet: a label, not a choice.
pub fn quiet_chip(closable: bool, tab_count: usize) -> bool {
    !closable && tab_count == 1
}

/// Why the split control cannot act right now.
pub fn split_blocked_title<'a>(labels: &'a DockLabels, block: SplitBlock) -> &'a str {
    match block {
        SplitBlock::Budget => &labels.split_pane_disabled,
        SplitBlock::Width => &labels.split_pane_narrow,
    }
}

/// Width of the chip box's fade at a hidden side; mirrors the stylesheet's 24px.
pub const STRIP_FADE: f64 = 24.0;

/// Which sides of the chip box hold chips scrolled out of view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HiddenSides {
    /// Chips hidden before the start only.
    Start,
    /// Chips hidden past the end only.
    End,
    /// Chips hidden on both sides.
    StartEnd,
}

impl HiddenSides {
    /// The exact `data-dockkit-strip-scroll` value.
    pub fn as_attribute(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::StartEnd => "start end",
        }
    }
}

/// Which sides are hidden, using the browser rule that a side counts only past
/// one whole pixel. `None` while every chip is in view.
pub fn hidden_sides(scroll_left: f64, client_width: f64, scroll_width: f64) -> Option<HiddenSides> {
    let start = scroll_left > 1.0;
    let end = scroll_left + client_width < scroll_width - 1.0;
    match (start, end) {
        (true, true) => Some(HiddenSides::StartEnd),
        (true, false) => Some(HiddenSides::Start),
        (false, true) => Some(HiddenSides::End),
        (false, false) => None,
    }
}

/// Scroll delta that brings the active chip into view with the 24px fade band
/// cleared. Zero when it is already visible.
pub fn active_chip_scroll_delta(box_rect: &Rect, chip_rect: &Rect) -> f64 {
    if chip_rect.x < box_rect.x {
        chip_rect.x - box_rect.x - STRIP_FADE
    } else if chip_rect.x + chip_rect.width > box_rect.x + box_rect.width {
        chip_rect.x + chip_rect.width - (box_rect.x + box_rect.width) + STRIP_FADE
    } else {
        0.0
    }
}

/// How the chip box reaches the active chip. `initial_jump` restores a
/// pane's recorded strip offset before the visibility delta; `jump_final`
/// marks the oracle's first-placement jump when no offset exists.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ActiveChipScroll {
    /// Immediate offset restoration, when a strip first appears for a pane
    /// with a recorded position.
    pub initial_jump: Option<f64>,
    /// Final scroll offset after the visibility delta.
    pub final_left: f64,
    /// Whether the final assignment is immediate rather than a smooth glide.
    pub jump_final: bool,
}

/// The scroll positions for the active chip. On a first placement a recorded
/// pane offset is restored immediately; without one, the visibility correction
/// itself jumps. Otherwise only the delta is applied, leaving the host's smooth
/// scrolling to glide there.
pub fn active_chip_scroll_left(
    box_rect: &Rect,
    chip_rect: &Rect,
    current_left: f64,
    first_placement: bool,
    recorded_offset: Option<f64>,
) -> ActiveChipScroll {
    let initial_jump = first_placement.then_some(recorded_offset).flatten();
    let base = initial_jump.unwrap_or(current_left);
    let delta = active_chip_scroll_delta(box_rect, chip_rect);
    ActiveChipScroll {
        initial_jump,
        final_left: base + delta,
        jump_final: first_placement && recorded_offset.is_none() && delta != 0.0,
    }
}
