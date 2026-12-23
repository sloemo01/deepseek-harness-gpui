//! Toolkit-neutral interaction controller for `ApprovalWarning`.
//!
//! The browser component keeps this state in React refs/effects. Keeping the
//! transition rules here lets GPUI, tests, and any shell adapter share the same
//! ordering without translating DOM event objects into business logic again.

/// Grace before a pointer-dismissed warning closes (`POINTER_GRACE_MS`).
pub const WARNING_POINTER_GRACE_MS: u64 = 200;

/// Pointer categories needed by the oracle's hover/touch split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningPointerType {
    Mouse,
    Touch,
    Pen,
    Other,
}

impl WarningPointerType {
    pub fn is_touch(self) -> bool {
        self == Self::Touch
    }
}

/// Facts of the warning popover's capture-phase Escape filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WarningEscapeEvent {
    pub repeat: bool,
    pub default_prevented: bool,
    pub composing: bool,
    pub behind_modal: bool,
    pub control: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
    /// Whether focus is inside the popover and therefore returns to the trigger.
    pub panel_focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningEscapeEffect {
    Ignore,
    /// Default is prevented and propagation stops, but a repeated key does not close.
    Consume,
    Close {
        restore_trigger_focus: bool,
    },
}

/// Exact open/close transition state. `close_armed` represents the one pending
/// 200ms pointer-grace timer; shell adapters replace it when re-armed and drop
/// it when canceled or unmounted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApprovalWarningController {
    open: bool,
    close_armed: bool,
}

impl ApprovalWarningController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn close_armed(&self) -> bool {
        self.close_armed
    }

    pub fn cancel_close(&mut self) {
        self.close_armed = false;
    }

    /// Trigger click or keyboard-focus activation. A modal layer suppresses the
    /// show before the browser cancels an already armed pointer close.
    pub fn show(&mut self, behind_modal: bool) -> bool {
        if behind_modal {
            return false;
        }
        self.cancel_close();
        let changed = !self.open;
        self.open = true;
        changed
    }

    /// Hover entry opens only on hover-capable non-touch input.
    pub fn pointer_enter(
        &mut self,
        pointer_type: WarningPointerType,
        any_hover: bool,
        behind_modal: bool,
    ) -> bool {
        if pointer_type.is_touch() || !any_hover {
            return false;
        }
        self.show(behind_modal)
    }

    /// Touch never starts the gap-crossing close timer; other pointers arm it.
    pub fn pointer_leave(&mut self, pointer_type: WarningPointerType) {
        if !pointer_type.is_touch() {
            self.close_armed = true;
        }
    }

    /// Fire the armed grace timer. Keyboard-visible focus in either surface
    /// keeps the popover readable; the timer itself is consumed either way.
    pub fn grace_elapsed(&mut self, trigger_focus_visible: bool, panel_focus_visible: bool) {
        self.close_armed = false;
        if trigger_focus_visible || panel_focus_visible {
            return;
        }
        self.open = false;
    }

    /// Shared blur rule for trigger and popover: focus movement inside either
    /// surface is not a dismissal.
    pub fn blur(&mut self, focus_remains_within: bool) {
        if focus_remains_within {
            return;
        }
        self.cancel_close();
        self.open = false;
    }

    /// Pointer-down or focusin outside both surfaces closes immediately.
    pub fn outside_activation(&mut self) {
        self.cancel_close();
        self.open = false;
    }

    pub fn window_blur(&mut self) {
        self.cancel_close();
        self.open = false;
    }

    pub fn visibility_changed(&mut self, hidden: bool) {
        if hidden {
            self.window_blur();
        }
    }

    /// Capture-phase Escape ordering from `ApprovalWarning.tsx`: composition,
    /// modal ownership, prior default prevention, modifiers, and non-Escape keys
    /// all leave the event alone; then the event is consumed; only a repeat is
    /// swallowed without closing.
    pub fn escape(&mut self, event: WarningEscapeEvent) -> WarningEscapeEffect {
        if event.composing
            || event.behind_modal
            || event.default_prevented
            || event.control
            || event.alt
            || event.meta
            || event.shift
        {
            return WarningEscapeEffect::Ignore;
        }
        if event.repeat {
            return WarningEscapeEffect::Consume;
        }
        self.cancel_close();
        self.open = false;
        WarningEscapeEffect::Close {
            restore_trigger_focus: event.panel_focused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_open_crosses_the_pointer_gap_and_touch_does_not_arm_close() {
        let mut warning = ApprovalWarningController::new();
        assert!(!warning.pointer_enter(WarningPointerType::Touch, true, false));
        assert!(!warning.is_open());
        assert!(warning.pointer_enter(WarningPointerType::Mouse, true, false));
        warning.pointer_leave(WarningPointerType::Mouse);
        assert!(warning.close_armed());
        assert!(!warning.show(false));
        assert!(!warning.close_armed());
        warning.pointer_leave(WarningPointerType::Mouse);
        warning.grace_elapsed(false, false);
        assert!(!warning.is_open());

        assert!(warning.show(false));
        warning.pointer_leave(WarningPointerType::Touch);
        assert!(!warning.close_armed());
        assert!(warning.is_open());
    }

    #[test]
    fn keyboard_visible_focus_survives_pointer_grace() {
        let mut warning = ApprovalWarningController::new();
        warning.show(false);
        warning.pointer_leave(WarningPointerType::Mouse);
        warning.grace_elapsed(true, false);
        assert!(warning.is_open());
        warning.pointer_leave(WarningPointerType::Mouse);
        warning.grace_elapsed(false, true);
        assert!(warning.is_open());
        warning.pointer_leave(WarningPointerType::Mouse);
        warning.grace_elapsed(false, false);
        assert!(!warning.is_open());
    }

    #[test]
    fn blur_inside_is_not_dismissal_but_outside_activation_is() {
        let mut warning = ApprovalWarningController::new();
        warning.show(false);
        warning.blur(true);
        assert!(warning.is_open());
        warning.blur(false);
        assert!(!warning.is_open());
        warning.show(false);
        warning.outside_activation();
        assert!(!warning.is_open());
    }

    #[test]
    fn escape_is_consumed_before_repeat_filter_and_restores_only_panel_focus() {
        let mut warning = ApprovalWarningController::new();
        warning.show(false);
        assert_eq!(
            warning.escape(WarningEscapeEvent {
                repeat: true,
                ..Default::default()
            }),
            WarningEscapeEffect::Consume
        );
        assert!(warning.is_open());
        assert_eq!(
            warning.escape(WarningEscapeEvent {
                panel_focused: true,
                ..Default::default()
            }),
            WarningEscapeEffect::Close {
                restore_trigger_focus: true
            }
        );
        assert!(!warning.is_open());
    }

    #[test]
    fn escape_ignores_composition_modal_default_and_modifiers() {
        for case in 0..7 {
            let mut warning = ApprovalWarningController::new();
            warning.show(false);
            let mut event = WarningEscapeEvent::default();
            match case {
                0 => event.composing = true,
                1 => event.behind_modal = true,
                2 => event.default_prevented = true,
                3 => event.control = true,
                4 => event.alt = true,
                5 => event.meta = true,
                6 => event.shift = true,
                _ => unreachable!(),
            }
            assert_eq!(
                warning.escape(event),
                WarningEscapeEffect::Ignore,
                "case {case}"
            );
            assert!(warning.is_open(), "case {case}");
        }
    }

    #[test]
    fn modal_suppressed_show_does_not_cancel_an_armed_close() {
        let mut warning = ApprovalWarningController::new();
        warning.show(false);
        warning.pointer_leave(WarningPointerType::Mouse);
        assert!(warning.close_armed());
        assert!(!warning.show(true));
        assert!(warning.close_armed());
    }

    #[test]
    fn window_blur_and_hidden_tab_close_without_focus_restore() {
        for hidden in [false, true] {
            let mut warning = ApprovalWarningController::new();
            warning.show(false);
            warning.visibility_changed(hidden);
            assert_eq!(warning.is_open(), !hidden);
        }
        let mut warning = ApprovalWarningController::new();
        warning.show(false);
        warning.window_blur();
        assert!(!warning.is_open());
    }
}
