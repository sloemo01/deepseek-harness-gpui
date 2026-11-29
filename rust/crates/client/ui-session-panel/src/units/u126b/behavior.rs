//! Toolkit-neutral interaction state machines from `SessionPanel.tsx`: overlay
//! dismissal and composition guards, focus return, entrance/exit motion, and
//! section reordering.

use super::sections::ENVIRONMENT_SECTION_ID;
use super::visibility::SessionPanelPresentation;

/// What the panel showed at its last render, and the entrance or exit it is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelMotion {
    pub presentation: SessionPanelPresentation,
    pub fits: bool,
    pub phase: Option<MotionPhase>,
    pub leaving: Option<SessionPanelPresentation>,
}

impl PanelMotion {
    pub const fn new(presentation: SessionPanelPresentation, fits: bool) -> Self {
        Self {
            presentation,
            fits,
            phase: None,
            leaving: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPhase {
    Enter,
    Exit,
}

/// Decide motion exactly as `motionAfter`: a press-caused visibility change
/// animates only when the room answer did not also change and reduced motion is off.
pub fn motion_after(
    motion: PanelMotion,
    presentation: SessionPanelPresentation,
    fits: bool,
    reduced_motion: bool,
) -> PanelMotion {
    let before = motion.presentation;
    if before.is_hidden() == presentation.is_hidden() {
        return PanelMotion {
            presentation,
            fits,
            phase: motion.phase,
            leaving: motion.leaving,
        };
    }
    if motion.fits != fits || reduced_motion {
        return PanelMotion::new(presentation, fits);
    }
    if before.is_hidden() {
        PanelMotion {
            presentation,
            fits,
            phase: Some(MotionPhase::Enter),
            leaving: None,
        }
    } else {
        PanelMotion {
            presentation,
            fits,
            phase: Some(MotionPhase::Exit),
            leaving: Some(before),
        }
    }
}

/// Presentation whose body renders this frame; a leaving panel keeps its prior presentation.
pub fn rendered_presentation(
    presentation: SessionPanelPresentation,
    motion: PanelMotion,
) -> SessionPanelPresentation {
    if presentation.is_hidden() {
        motion.leaving.unwrap_or(presentation)
    } else {
        presentation
    }
}

/// End the panel's own entrance or exit. Events from rows do not call this.
pub fn end_motion(motion: PanelMotion) -> PanelMotion {
    PanelMotion::new(motion.presentation, motion.fits)
}

/// Composition lifetime for local keyboard handlers, including a late closing keydown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompositionGuard {
    composing: bool,
    ended: bool,
}

impl CompositionGuard {
    pub fn composition_start(&mut self) {
        self.composing = true;
    }

    pub fn composition_end(&mut self) {
        self.composing = false;
        self.ended = true;
    }

    pub fn key_up(&mut self) {
        self.ended = false;
    }

    pub fn blur(&mut self) {
        self.composing = false;
        self.ended = false;
    }

    /// Whether this keydown belongs to an input method. The one-shot `ended`
    /// flag is consumed even when the key is not Escape, as in the oracle.
    pub fn guards(&mut self, is_composing: bool, key_code_229: bool) -> bool {
        let guarded = self.composing || self.ended || is_composing || key_code_229;
        self.ended = false;
        guarded
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeDecision {
    Close { refocus_toggle: bool },
    Ignore,
}

/// Escape closes an open overlay only unmodified, unconsumed, outside an IME,
/// and not behind a modal. Focus returns to the toggle only when it was inside the panel.
pub fn overlay_escape_decision(
    key: &str,
    composition_guarded: bool,
    default_prevented: bool,
    behind_modal: bool,
    focus_inside_panel: bool,
) -> EscapeDecision {
    if key != "Escape" || composition_guarded || default_prevented || behind_modal {
        EscapeDecision::Ignore
    } else {
        EscapeDecision::Close {
            refocus_toggle: focus_inside_panel,
        }
    }
}

/// Whether a pointer target counts as inside the overlay dismissal boundary.
/// The panel, its toggle, and open menus count as inside.
pub fn overlay_pointer_inside(
    target_in_panel: bool,
    target_in_toggle: bool,
    target_in_menu: bool,
) -> bool {
    target_in_panel || target_in_toggle || target_in_menu
}

/// Tracks whether keyboard focus is inside the panel across focus moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelFocusReturn {
    inside: bool,
}

impl PanelFocusReturn {
    pub fn on_focus(&mut self) {
        self.inside = true;
    }

    /// `related_inside` names whether the next target remains in the panel. A
    /// removal with no next target (`None`) does not leave the panel, matching the oracle.
    pub fn on_blur(&mut self, related_inside: Option<bool>) {
        if related_inside == Some(false) {
            self.inside = false;
        }
    }

    /// When the panel hides, returns whether focus must move to the toggle.
    pub fn hidden(&mut self) -> bool {
        let inside = self.inside;
        if inside {
            self.inside = false;
        }
        inside
    }
}

/// The half of a section the pointer is over, which is the side a dropped section lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPlacement {
    Before,
    After,
}

impl DropPlacement {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

pub fn section_half(client_y: f32, section_top: f32, section_height: f32) -> DropPlacement {
    if client_y < section_top + section_height / 2.0 {
        DropPlacement::Before
    } else {
        DropPlacement::After
    }
}

/// Environment always receives dropped sections after it.
pub fn placement_over(
    id: &str,
    client_y: f32,
    section_top: f32,
    section_height: f32,
) -> DropPlacement {
    if id == ENVIRONMENT_SECTION_ID {
        DropPlacement::After
    } else {
        section_half(client_y, section_top, section_height)
    }
}

/// At least two shown movable sections must exist before dragging can reorder.
pub fn can_reorder(shown_movable_sections: usize) -> bool {
    shown_movable_sections >= 2
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropTarget {
    pub placement: DropPlacement,
}

/// Browser-drag-equivalent section reorder state. The host adapter owns actual
/// pointer drag pixels; this state owns every ordering and marking decision.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SectionReorder {
    pub dragged: Option<String>,
    pub target: Option<(String, DropPlacement)>,
}

impl SectionReorder {
    /// Start a drag from a non-Environment title row. Returns false when the
    /// host must prevent the drag because fewer than two shown sections can move.
    pub fn drag_start(&mut self, id: &str, shown_movable_sections: usize) -> bool {
        if id == ENVIRONMENT_SECTION_ID || !can_reorder(shown_movable_sections) {
            return false;
        }
        self.dragged = Some(id.to_owned());
        true
    }

    /// Update the target over one section. Returns true when the host must
    /// prevent default and use the move drop effect; over the dragged section
    /// itself there is nowhere to land.
    pub fn drag_over(
        &mut self,
        id: &str,
        client_y: f32,
        section_top: f32,
        section_height: f32,
    ) -> bool {
        let Some(dragged) = self.dragged.clone() else {
            return false;
        };
        if dragged == id {
            self.target = None;
            return true;
        }
        let placement = placement_over(id, client_y, section_top, section_height);
        if self.target.as_ref() != Some(&(id.to_owned(), placement)) {
            self.target = Some((id.to_owned(), placement));
        }
        true
    }

    /// Clear this section's target only when the pointer truly left its rectangle.
    pub fn drag_leave(
        &mut self,
        id: &str,
        client_x: f32,
        client_y: f32,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    ) {
        let inside = client_x >= left
            && client_x < left + width
            && client_y >= top
            && client_y < top + height;
        if !inside && self.target.as_ref().is_some_and(|(target, _)| target == id) {
            self.target = None;
        }
    }

    /// Complete a drop. Returns `(dragged, target, placement)` for `moveSection`.
    pub fn drop(
        &mut self,
        id: &str,
        client_y: f32,
        section_top: f32,
        section_height: f32,
    ) -> Option<(String, String, DropPlacement)> {
        let dragged = self.dragged.clone()?;
        if dragged == id {
            self.end();
            return None;
        }
        let placement = placement_over(id, client_y, section_top, section_height);
        self.end();
        Some((dragged, id.to_owned(), placement))
    }

    pub fn end(&mut self) {
        self.dragged = None;
        self.target = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_only_for_visibility_change_at_same_room_without_reduced_motion() {
        let hidden = PanelMotion::new(SessionPanelPresentation::Hidden, true);
        let enter = motion_after(hidden, SessionPanelPresentation::Docked, true, false);
        assert_eq!(enter.phase, Some(MotionPhase::Enter));
        let exit = motion_after(
            PanelMotion::new(SessionPanelPresentation::Docked, true),
            SessionPanelPresentation::Hidden,
            true,
            false,
        );
        assert_eq!(exit.phase, Some(MotionPhase::Exit));
        assert_eq!(exit.leaving, Some(SessionPanelPresentation::Docked));
        assert_eq!(
            motion_after(hidden, SessionPanelPresentation::Docked, false, false).phase,
            None
        );
        assert_eq!(
            motion_after(hidden, SessionPanelPresentation::Docked, true, true).phase,
            None
        );
    }

    #[test]
    fn composition_guards_until_release() {
        let mut composition = CompositionGuard::default();
        composition.composition_start();
        assert!(composition.guards(true, false));
        composition.composition_end();
        assert!(composition.guards(false, false));
        assert!(!composition.guards(false, false));
        composition.composition_end();
        composition.key_up();
        assert!(!composition.guards(false, false));
    }

    #[test]
    fn focus_return_tracks_real_exit_and_consumes_once() {
        let mut focus = PanelFocusReturn::default();
        focus.on_focus();
        focus.on_blur(None);
        assert!(focus.hidden());
        assert!(!focus.hidden());
        focus.on_focus();
        focus.on_blur(Some(false));
        assert!(!focus.hidden());
    }

    #[test]
    fn reorder_marks_edges_and_lands_after_environment() {
        let mut reorder = SectionReorder::default();
        assert!(!reorder.drag_start(ENVIRONMENT_SECTION_ID, 3));
        assert!(reorder.drag_start("jobs", 3));
        assert!(reorder.drag_over("change-requests", 150.0, 140.0, 40.0));
        assert_eq!(
            reorder.target,
            Some(("change-requests".into(), DropPlacement::Before))
        );
        reorder.drag_over("change-requests", 170.0, 140.0, 40.0);
        assert_eq!(
            reorder.target,
            Some(("change-requests".into(), DropPlacement::After))
        );
        reorder.drag_leave("change-requests", 150.0, 160.0, 0.0, 140.0, 300.0, 40.0);
        assert_eq!(
            reorder.target,
            Some(("change-requests".into(), DropPlacement::After))
        );
        reorder.drag_leave("change-requests", -1.0, 160.0, 0.0, 140.0, 300.0, 40.0);
        assert_eq!(reorder.target, None);
        assert_eq!(
            reorder.drop("environment", 105.0, 100.0, 40.0),
            Some(("jobs".into(), "environment".into(), DropPlacement::After))
        );
        assert_eq!(reorder, SectionReorder::default());
    }
}
