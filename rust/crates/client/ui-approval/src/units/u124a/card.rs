use std::rc::Rc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{self, AnyElement, App, Window, div, px};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

use super::locales::ApprovalCopy;

/// Decision buttons/keys exposed by the shared card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecisionRequest {
    Allow,
    Reject,
    Always,
}

/// Synchronous dispatch face. The owning controller performs the asynchronous
/// host answer and updates `answered`; render code stays pure.
pub type ApprovalAction = Rc<dyn Fn(ApprovalDecisionRequest, &mut Window, &mut App)>;

/// Toolkit-neutral key facts used by the browser approval card's Enter/Escape
/// shortcut filter.
///
/// The booleans are intentionally explicit rather than browser Event objects:
/// native hosts can lower their own focus, editable-target, IME-composition,
/// and key-code facts without weakening the exact rejection ordering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalKeyboardEvent {
    pub key: String,
    pub default_prevented: bool,
    /// Whether focus is inside the approval root (`currentTarget.contains`).
    pub focus_within: bool,
    /// Whether the event target is or is inside input/textarea/select/contenteditable.
    pub target_editable: bool,
    /// Whether the event target is or is inside a button, link, or role=button.
    pub target_activation: bool,
    pub control: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
    pub repeat: bool,
    /// Composition is currently open (`compositionstart` observed).
    pub composing: bool,
    /// A composition just ended and its trailing keyup has not yet been seen.
    pub composition_ended: bool,
    /// The platform/native-event composing bit.
    pub native_composing: bool,
    /// Legacy key code; 229 is the IME sentinel on engines without composition bits.
    pub key_code: u32,
}

impl ApprovalKeyboardEvent {
    pub fn key(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            default_prevented: false,
            focus_within: true,
            target_editable: false,
            target_activation: false,
            control: false,
            meta: false,
            alt: false,
            shift: false,
            repeat: false,
            composing: false,
            composition_ended: false,
            native_composing: false,
            key_code: 0,
        }
    }
}

/// Browser-exact effect of the approval keydown filter. `Consume` is distinct
/// from `Ignore` because the oracle prevents default and stops propagation
/// before rejecting repeat/IME key events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalKeyboardEffect {
    Ignore,
    Consume,
    Answer(ApprovalDecisionRequest),
}

/// Exact approval keydown filter from `ApprovalCard.tsx`. Enter answers allow
/// and Escape answers reject only for an unmodified, non-repeated,
/// non-composing key inside the card that did not originate in an editable or
/// activation target.
pub fn approval_keyboard_effect(event: &ApprovalKeyboardEvent) -> ApprovalKeyboardEffect {
    if event.default_prevented || !event.focus_within || event.target_editable {
        return ApprovalKeyboardEffect::Ignore;
    }
    let enter = event.key == "Enter";
    let escape = event.key == "Escape";
    if !enter && !escape {
        return ApprovalKeyboardEffect::Ignore;
    }
    if enter && event.target_activation {
        return ApprovalKeyboardEffect::Ignore;
    }
    if event.control || event.meta || event.alt || event.shift {
        return ApprovalKeyboardEffect::Ignore;
    }
    if event.repeat
        || event.composing
        || event.composition_ended
        || event.native_composing
        || event.key_code == 229
    {
        return ApprovalKeyboardEffect::Consume;
    }
    ApprovalKeyboardEffect::Answer(if enter {
        ApprovalDecisionRequest::Allow
    } else {
        ApprovalDecisionRequest::Reject
    })
}

/// Decision projection for hosts that only need the answer half of
/// [`approval_keyboard_effect`].
pub fn approval_keyboard_decision(
    event: &ApprovalKeyboardEvent,
) -> Option<ApprovalDecisionRequest> {
    match approval_keyboard_effect(event) {
        ApprovalKeyboardEffect::Answer(decision) => Some(decision),
        ApprovalKeyboardEffect::Ignore | ApprovalKeyboardEffect::Consume => None,
    }
}

fn browser_key(key: &str) -> String {
    match key {
        "enter" => "Enter".to_owned(),
        "escape" => "Escape".to_owned(),
        other => other.to_owned(),
    }
}

/// Subject metadata for human recognition; never an authorization identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalSubject {
    pub name: String,
    /// Native image resource key/URL. The current GPUI shell renders the
    /// neutral plug glyph when the resource has not been registered locally.
    pub icon: Option<String>,
}

/// Caller-localized warning copy; paragraphs are separated by blank lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalWarningCopy {
    pub label: String,
    pub title: String,
    pub detail: String,
}

/// Data and decisions accepted by the shared approval card.
pub struct ApprovalCardInput {
    /// Identity whose change resets pending submission in the owning controller.
    pub request_key: String,
    pub title: String,
    pub description: Option<String>,
    pub warning: Option<ApprovalWarningCopy>,
    pub subject: Option<ApprovalSubject>,
    /// Already-rendered caller-owned tool detail.
    pub detail: Option<AnyElement>,
    pub allow_label: Option<String>,
    pub can_answer: bool,
    /// Whether a decision submission is in flight.
    pub answered: bool,
    pub has_always: bool,
    pub copy: ApprovalCopy,
}

/// Submission lock semantics of the browser `ApprovalFlow`: one answer is
/// visible immediately, repeat gestures cannot double-settle, and failure can
/// reopen the same still-answerable request.
#[derive(Debug, Default)]
pub struct ApprovalCardController {
    answered: bool,
    waiting: bool,
    active: bool,
}

impl ApprovalCardController {
    pub fn new() -> Self {
        Self {
            answered: false,
            waiting: false,
            active: true,
        }
    }

    pub fn answered(&self) -> bool {
        self.answered
    }

    /// Attempt to start a decision. Returns false while another submission is
    /// waiting or the caller says the request is no longer answerable.
    pub fn begin(&mut self, can_answer: bool) -> bool {
        if self.waiting || !can_answer {
            return false;
        }
        self.waiting = true;
        self.answered = true;
        true
    }

    /// Keep the terminal disabled state after successful settlement.
    pub fn finish_success(&mut self) {
        self.waiting = false;
    }

    /// Reopen the request when submission failed and it is still answerable.
    pub fn finish_failure(&mut self, can_answer: bool) {
        self.waiting = false;
        if self.active && can_answer {
            self.answered = false;
        }
    }

    pub fn deactivate(&mut self) {
        self.active = false;
    }
}

fn button(
    id: &'static str,
    label: String,
    primary: bool,
    danger_hover: bool,
    disabled: bool,
    decision: ApprovalDecisionRequest,
    dispatch: ApprovalAction,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let text = if primary {
        p.alias_label_primary_inverted
    } else {
        p.alias_label_primary
    };
    let fill = if primary {
        p.alias_button_primary_fill
    } else {
        gpui::rgba(0x00000000)
    };
    let hover_fill = if primary {
        p.alias_button_primary_hover
    } else if danger_hover {
        p.alias_interactive_bg_hover_danger
    } else {
        p.alias_interactive_bg_hover
    };
    let hover_text = if danger_hover && !primary {
        p.alias_state_error_primary
    } else {
        text
    };
    let mut element = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(32.0))
        .px(px(12.0))
        .rounded(px(radius::MD))
        .border(px(1.0))
        .border_color(if primary {
            gpui::rgba(0x00000000)
        } else {
            p.alias_border_l2
        })
        .bg(fill)
        .text_size(px(13.0))
        .line_height(px(18.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if disabled { p.alias_label_dimmed } else { text })
        .child(label);
    if disabled {
        element = element.cursor_default().opacity(0.55);
    } else {
        element = element
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| style.bg(hover_fill).text_color(hover_text))
            .on_click(move |_, window, cx| dispatch(decision, window, cx));
    }
    element.into_any_element()
}

fn warning_tag(warning: &ApprovalWarningCopy, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .id("approval-warning")
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(22.0))
        .px(px(6.0))
        .rounded(px(radius::SM))
        .bg(p.alias_state_warn_tertiary)
        .text_color(p.alias_state_warn_primary)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .cursor_pointer()
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .tooltip({
            let detail = warning.detail.clone();
            let title = warning.title.clone();
            move |_, cx| {
                let detail = detail.clone();
                let title = title.clone();
                cx.new(|_| WarningTooltip { title, detail }).into()
            }
        })
        .child(
            icon("warning-outline")
                .size(12.0)
                .color(p.alias_state_warn_primary),
        )
        .child(warning.label.clone())
        .into_any_element()
}

struct WarningTooltip {
    title: String,
    detail: String,
}

impl Render for WarningTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let mut body = div()
            .flex()
            .flex_col()
            .w(px(420.0))
            .max_w(px(420.0))
            .max_h(px(560.0))
            .overflow_hidden()
            .p(px(24.0))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_2)
            .text_color(p.alias_label_secondary)
            .text_size(px(13.0))
            .line_height(px(20.0))
            .child(
                div()
                    .text_color(p.alias_label_primary)
                    .text_size(px(15.0))
                    .line_height(px(24.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(self.title.clone()),
            );
        let paragraphs = self
            .detail
            .split("\n\n")
            .filter(|part| !part.trim().is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let last = paragraphs.len().saturating_sub(1);
        for (index, paragraph) in paragraphs.into_iter().enumerate() {
            let mut row = div().pt(px(16.0)).child(paragraph);
            if index == last && index > 0 {
                row = row
                    .border_t(px(0.5))
                    .border_color(p.alias_border_l2)
                    .text_color(p.alias_label_primary)
                    .font_weight(gpui::FontWeight::MEDIUM);
            }
            body = body.child(row);
        }
        body
    }
}

/// Native GPUI rendering of `ApprovalCard`. Metrics mirror
/// `ApprovalPanel.module.css`: 8/16/12 outer padding, warning strip 10/16,
/// body 12/16 with 6px gaps and actions 14/16 with 8px gaps.
pub fn approval_card(input: ApprovalCardInput, dispatch: ApprovalAction, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let answered = input.answered || !input.can_answer;
    let mut body = div()
        .id("approval-detail")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .max_h(px(240.0))
        .overflow_hidden()
        .px(px(16.0))
        .pt(px(12.0))
        .focusable()
        .tab_index(0)
        .focus_ring(cx);

    if let Some(subject) = &input.subject {
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .text_color(p.alias_label_primary)
                .text_size(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(40.0))
                        .child(
                            icon("puzzle-outline")
                                .size(28.0)
                                .color(p.alias_label_secondary),
                        ),
                )
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(subject.name.clone()),
                ),
        );
    }

    let mut heading = div().flex().items_center().flex_wrap().gap(px(8.0)).child(
        div()
            .text_color(p.alias_label_primary)
            .text_size(px(15.0))
            .line_height(px(24.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .child(input.title.clone()),
    );
    if let Some(warning) = &input.warning {
        heading = heading.child(warning_tag(warning, cx));
    }
    body = body.child(heading);

    if let Some(description) = &input.description {
        body = body.child(
            div()
                .text_color(p.alias_label_secondary)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(description.clone()),
        );
    }
    if let Some(detail) = input.detail {
        body = body.child(
            div()
                .text_color(p.alias_label_tertiary)
                .font_family(cx.theme().typography.code_family.clone())
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(detail),
        );
    }

    let allow_label = input
        .allow_label
        .clone()
        .unwrap_or_else(|| input.copy.allow_once.to_owned());
    let actions = div()
        .flex()
        .justify_end()
        .flex_wrap()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(14.0))
        .child(button(
            "approval-reject",
            input.copy.reject.to_owned(),
            false,
            true,
            answered,
            ApprovalDecisionRequest::Reject,
            dispatch.clone(),
            cx,
        ))
        .child(button(
            "approval-allow",
            allow_label,
            !input.has_always,
            false,
            answered,
            ApprovalDecisionRequest::Allow,
            dispatch.clone(),
            cx,
        ))
        .children(input.has_always.then(|| {
            button(
                "approval-always",
                input.copy.allow_always.to_owned(),
                true,
                false,
                answered,
                ApprovalDecisionRequest::Always,
                dispatch.clone(),
                cx,
            )
        }));

    let key_dispatch = dispatch.clone();
    div()
        .flex()
        .flex_col()
        .items_center()
        .px(px(16.0))
        .pt(px(8.0))
        .pb(px(12.0))
        .on_key_down(move |event, window, cx| {
            let modifiers = event.keystroke.modifiers;
            let mut key_event = ApprovalKeyboardEvent::key(browser_key(&event.keystroke.key));
            key_event.repeat = event.is_held;
            key_event.control = modifiers.control;
            key_event.meta = modifiers.platform;
            key_event.alt = modifiers.alt;
            key_event.shift = modifiers.shift;
            match approval_keyboard_effect(&key_event) {
                ApprovalKeyboardEffect::Ignore => {}
                ApprovalKeyboardEffect::Consume => {
                    window.prevent_default();
                    cx.stop_propagation();
                }
                ApprovalKeyboardEffect::Answer(decision) => {
                    window.prevent_default();
                    cx.stop_propagation();
                    key_dispatch(decision, window, cx);
                }
            }
        })
        .child(
            div()
                .w_full()
                .max_w(px(760.0))
                .overflow_hidden()
                .rounded(px(radius::XL))
                .border(px(1.0))
                .border_color(p.alias_state_warn_secondary)
                .bg(p.specific_input_major)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .bg(p.alias_state_warn_tertiary)
                        .text_color(p.alias_state_warn_primary)
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .child(div().size(px(8.0)).rounded_full().bg(if answered {
                            p.alias_state_business_primary
                        } else {
                            p.alias_state_warn_primary
                        }))
                        .child(input.copy.waiting),
                )
                .child(body)
                .child(actions),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_and_escape_map_to_allow_and_reject() {
        assert_eq!(
            approval_keyboard_decision(&ApprovalKeyboardEvent::key("Enter")),
            Some(ApprovalDecisionRequest::Allow)
        );
        assert_eq!(
            approval_keyboard_decision(&ApprovalKeyboardEvent::key("Escape")),
            Some(ApprovalDecisionRequest::Reject)
        );
        assert_eq!(
            approval_keyboard_decision(&ApprovalKeyboardEvent::key("a")),
            None
        );
    }

    #[test]
    fn exact_key_filter_rejects_editable_activation_modifier_repeat_and_ime() {
        for case in 0..=12 {
            let mut event = ApprovalKeyboardEvent::key("Enter");
            match case {
                0 => event.default_prevented = true,
                1 => event.focus_within = false,
                2 => event.target_editable = true,
                3 => event.target_activation = true,
                4 => event.control = true,
                5 => event.meta = true,
                6 => event.alt = true,
                7 => event.shift = true,
                8 => event.repeat = true,
                9 => event.composing = true,
                10 => event.composition_ended = true,
                11 => event.native_composing = true,
                12 => event.key_code = 229,
                _ => unreachable!(),
            }
            assert_eq!(approval_keyboard_decision(&event), None, "case {case}");
        }

        // Escape is allowed from an activation target; only Enter is reserved
        // for the focused button/link's own activation.
        let mut event = ApprovalKeyboardEvent::key("Escape");
        event.target_activation = true;
        assert_eq!(
            approval_keyboard_decision(&event),
            Some(ApprovalDecisionRequest::Reject)
        );
    }

    #[test]
    fn repeat_and_ime_keys_are_consumed_without_answering() {
        for repeat in [true, false] {
            let mut event = ApprovalKeyboardEvent::key("Enter");
            event.repeat = repeat;
            event.native_composing = !repeat;
            assert_eq!(
                approval_keyboard_effect(&event),
                ApprovalKeyboardEffect::Consume
            );
            assert_eq!(approval_keyboard_decision(&event), None);
        }
    }
}
