use std::cell::Cell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, Animation, AnimationExt, AnyElement, App, Hsla, SharedString, Window, canvas, div, point,
    px,
};
use dsh_ui_prelude::metrics::{composer, conversation, motion, radius};
use dsh_ui_prelude::{ActiveTheme, Appearance, FocusRing, icon};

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

/// Capture-phase composition state maintained by the browser card. A
/// composition-end suppresses Enter/Escape through the next keyup, matching the
/// oracle's trailing IME candidate-key guard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApprovalCompositionState {
    composing: bool,
    ended: bool,
}

impl ApprovalCompositionState {
    pub fn new() -> Self {
        Self::default()
    }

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

    pub fn apply_to(&self, event: &mut ApprovalKeyboardEvent) {
        event.composing = self.composing;
        event.composition_ended = self.ended;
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

    /// Keep the terminal disabled state after successful settlement. The
    /// browser flow never reopens `waiting` on success; even a stale
    /// `canAnswer` true cannot produce a second submission.
    pub fn finish_success(&mut self) {}

    /// Reopen the request when submission failed and it is still active and
    /// answerable. Like the oracle catch path, an inactive or already
    /// unanswerable request returns before either lock is touched.
    pub fn finish_failure(&mut self, can_answer: bool) {
        if !self.active || !can_answer {
            return;
        }
        self.waiting = false;
        self.answered = false;
    }

    pub fn deactivate(&mut self) {
        self.active = false;
    }
}

fn button(
    id: impl Into<gpui::ElementId>,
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
        p.alias_label_primary_foreground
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
    let hover_border = if danger_hover && !primary {
        gpui::rgba(0x00000000)
    } else {
        p.alias_border_l3
    };
    let mut element = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .text_size(px(14.0))
        .line_height(px(22.0))
        .text_color(text)
        .bg(fill);
    if !primary {
        // Browser outlined buttons draw the hairline as an inset shadow over a
        // layout-neutral transparent border; GPUI's hairline border is the
        // same visual stroke at integral layout size.
        element = element.border(px(0.5)).border_color(p.alias_border_l3);
    }
    element = element.child(label);
    if disabled {
        element = element.cursor_default().opacity(0.4);
    } else {
        let key_dispatch = dispatch.clone();
        element = element
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| {
                style
                    .bg(hover_fill)
                    .text_color(hover_text)
                    .border_color(hover_border)
            })
            .on_click(move |_, window, cx| dispatch(decision, window, cx))
            .on_key_down(move |event, window, cx| {
                if event.is_held || !matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                key_dispatch(decision, window, cx);
            });
    }
    element.into_any_element()
}

fn approval_state_dot(answered: bool, id: impl Into<gpui::ElementId>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    if !answered {
        // Solid oracle states reserve a 10px layout slot and paint a centered
        // 6px currentColor core (`inset: 20%`).
        return div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(10.0))
            .child(
                div()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(p.alias_state_warn_primary),
            )
            .into_any_element();
    }

    let edge = 14.0;
    let color: Hsla = p.alias_label_tertiary.into();
    let progress = Rc::new(Cell::new(0.0_f32));
    let paint_progress = progress.clone();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            paint_approval_spinner(bounds, paint_progress.get(), color, window);
        },
    )
    .size(px(edge))
    .flex_none()
    .with_animation(
        id.into(),
        Animation::new(Duration::from_millis(1500)).repeat(),
        move |element, _delta| {
            progress.set(gpui::cycle_at(approval_spinner_epoch(), Duration::from_millis(1500)));
            element
        },
    )
    .into_any_element()
}

fn approval_spinner_epoch() -> gpui::Instant {
    static EPOCH: OnceLock<gpui::Instant> = OnceLock::new();
    *EPOCH.get_or_init(gpui::Instant::now)
}

fn approval_circle_point(
    bounds: gpui::Bounds<gpui::Pixels>,
    radius: f32,
    degrees: f32,
) -> gpui::Point<gpui::Pixels> {
    let radians = degrees.to_radians();
    point(
        bounds.origin.x + bounds.size.width / 2.0 + px(radius * radians.cos()),
        bounds.origin.y + bounds.size.height / 2.0 + px(radius * radians.sin()),
    )
}

fn paint_approval_spinner(
    bounds: gpui::Bounds<gpui::Pixels>,
    progress: f32,
    color: Hsla,
    window: &mut Window,
) {
    let width: f32 = bounds.size.width.into();
    let scale = width / 24.0;
    let radius = 9.5 * scale;
    let stroke = 2.0 * scale;
    let point_at = |degrees| approval_circle_point(bounds, radius, degrees);
    let track_color = Hsla {
        a: color.a * 0.25,
        ..color
    };
    let mut track = gpui::PathBuilder::stroke(px(stroke));
    track.move_to(point_at(0.0));
    track.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        true,
        true,
        point_at(180.0),
    );
    track.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        true,
        true,
        point_at(360.0),
    );
    if let Ok(path) = track.build() {
        window.paint_path(path, track_color);
    }

    let circumference = 2.0 * std::f32::consts::PI * 9.5;
    let dash_units = if progress < 0.5 {
        12.0 + 12.0 * motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), progress * 2.0)
    } else {
        12.0 + 12.0 * (1.0 - motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), (progress - 0.5) * 2.0))
    };
    let arc_degrees = dash_units / circumference * 360.0;
    let center_degrees = progress * 360.0 + 6.0 / circumference * 360.0;
    let start = center_degrees - arc_degrees / 2.0;
    let end = start + arc_degrees.min(359.999);
    let mut arc = gpui::PathBuilder::stroke(px(stroke));
    arc.move_to(point_at(start));
    arc.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        arc_degrees > 180.0,
        true,
        point_at(end),
    );
    if let Ok(path) = arc.build() {
        window.paint_path(path, color);
    }
    for degrees in [start, end] {
        let center = point_at(degrees);
        let cap_radius = stroke / 2.0;
        let mut cap = gpui::PathBuilder::fill();
        cap.move_to(point(center.x + px(cap_radius), center.y));
        cap.arc_to(
            point(px(cap_radius), px(cap_radius)),
            px(0.0),
            true,
            true,
            point(center.x - px(cap_radius), center.y),
        );
        cap.arc_to(
            point(px(cap_radius), px(cap_radius)),
            px(0.0),
            true,
            true,
            point(center.x + px(cap_radius), center.y),
        );
        if let Ok(path) = cap.build() {
            window.paint_path(path, color);
        }
    }
}

fn warning_tint(color: impl Into<Hsla>, percent: f32) -> Hsla {
    let color = color.into();
    gpui::hsla(color.h, color.s, color.l, color.a * percent)
}

fn warning_tag(warning: &ApprovalWarningCopy, request_key: &str, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    // Group wiring mirrors the oracle's descendant selectors: hover or press
    // anywhere on the 28px trigger retints the inner pill (18%/22% color-mix).
    let group = format!("approval-warning-trigger-{request_key}");
    div()
        .id(SharedString::from(format!(
            "approval-warning-{request_key}"
        )))
        .group(group.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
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
            div()
                .id(SharedString::from(format!(
                    "approval-warning-pill-{request_key}"
                )))
                .flex()
                .flex_none()
                .items_center()
                .rounded(px(radius::PILL))
                .py(px(1.0))
                .px(px(8.0))
                .bg(warning_tint(p.alias_state_warn_primary, 0.12))
                .group_hover(group.clone(), move |style| {
                    style.bg(warning_tint(p.alias_state_warn_primary, 0.18))
                })
                .group_active(group, move |style| {
                    style.bg(warning_tint(p.alias_state_warn_primary, 0.22))
                })
                .text_color(p.alias_state_warn_primary)
                .text_size(px(11.0))
                .line_height(px(17.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .whitespace_nowrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            icon("warning-outline")
                                .size(12.0)
                                .color(p.alias_state_warn_primary),
                        )
                        .child(warning.label.clone()),
                ),
        )
        .into_any_element()
}

struct WarningTooltip {
    title: String,
    detail: String,
}

impl Render for WarningTooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let viewport_width = f32::from(window.viewport_size().width);
        let viewport_height = f32::from(window.viewport_size().height);
        let stroke = if cx.theme().appearance == Appearance::Dark {
            p.alias_border_l3
        } else {
            p.alias_border_l4
        };
        let mut body = div()
            .id("approval-warning-popover")
            .flex()
            .flex_col()
            .w(px(420.0))
            .max_w(px((viewport_width - 24.0).max(0.0)))
            .max_h(px((viewport_height - 24.0).max(0.0)))
            .overflow_y_scroll()
            .p(px(24.0))
            .rounded(px(radius::LG))
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.menu_surface_fill)
            .shadow(cx.theme().elevation_panel(stroke))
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
        let paragraphs = self.detail.split("\n\n").collect::<Vec<_>>();
        let last = paragraphs.len().saturating_sub(1);
        for (index, paragraph) in paragraphs.into_iter().enumerate() {
            let mut row = div().pt(px(16.0)).child(paragraph.to_owned());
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

fn approval_shadow_lv2() -> Vec<gpui::BoxShadow> {
    fn drop(y: f32, blur: f32, alpha: f32) -> gpui::BoxShadow {
        gpui::BoxShadow {
            color: gpui::Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: alpha,
            }
            .into(),
            offset: point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
        }
        .into()
    }
    vec![drop(4.0, 12.0, 0.02), drop(2.0, 8.0, 0.04)]
}

/// CSS-variable geometry consumed by the approval card. Hosts derive the first
/// two values from the live composer column rather than freezing them at the
/// widest desktop breakpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ApprovalCardGeometry {
    /// `calc(var(--dsh-composer-side-clearance) + 16px)`.
    pub side_padding: f32,
    /// `var(--dsh-chat-content-width)`.
    pub chat_content_width: f32,
    /// `var(--dsh-composer-text-max-height)`.
    pub body_max_height: f32,
}

impl ApprovalCardGeometry {
    pub fn for_composer_column(column_width: f32) -> Self {
        Self {
            side_padding: composer::SIDE_CLEARANCE + 16.0,
            chat_content_width: conversation::chat_content_width(column_width),
            body_max_height: composer::TEXT_MAX_HEIGHT,
        }
    }

    pub const fn widest() -> Self {
        Self {
            side_padding: composer::SIDE_CLEARANCE + 16.0,
            chat_content_width: conversation::CHAT_CONTENT_MAX,
            body_max_height: composer::TEXT_MAX_HEIGHT,
        }
    }
}

/// Native GPUI rendering of `ApprovalCard`. Metrics mirror
/// `ApprovalPanel.module.css`: 8/16/12 outer padding, warning strip 10/16,
/// body 12/16 with 6px gaps and actions 14/16 with 8px gaps.
pub fn approval_card_with_geometry(
    input: ApprovalCardInput,
    dispatch: ApprovalAction,
    geometry: ApprovalCardGeometry,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let answered = input.answered || !input.can_answer;
    let request_key = input.request_key.clone();
    let mut body = div()
        .id(SharedString::from(format!("approval-detail-{request_key}")))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .max_h(px(geometry.body_max_height))
        .overflow_y_scroll()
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
                .children(subject.icon.as_ref().map(|source| {
                    gpui::img(SharedString::from(source.clone()))
                        .size(px(40.0))
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element()
                }))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(subject.name.clone()),
                ),
        );
    }

    let mut heading = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap_x(px(8.0))
        .gap_y(px(4.0))
        .child(
            div()
                .text_color(p.alias_label_primary)
                .text_size(px(15.0))
                .line_height(px(24.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(input.title.clone()),
        );
    if let Some(warning) = &input.warning {
        heading = heading.child(warning_tag(warning, &request_key, cx));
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
        .when(input.subject.is_some(), |row| row.flex_wrap())
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(14.0))
        .child(button(
            SharedString::from(format!("approval-reject-{request_key}")),
            input.copy.reject.to_owned(),
            false,
            true,
            answered,
            ApprovalDecisionRequest::Reject,
            dispatch.clone(),
            cx,
        ))
        .child(button(
            SharedString::from(format!("approval-allow-{request_key}")),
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
                SharedString::from(format!("approval-always-{request_key}")),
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
        .px(px(geometry.side_padding))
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
                .max_w(px(geometry.chat_content_width))
                .overflow_hidden()
                .rounded(px(radius::XL))
                .border(px(1.0))
                .border_color(p.alias_state_warn_secondary)
                .bg(p.specific_input_major)
                .shadow(approval_shadow_lv2())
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
                        .child(approval_state_dot(
                            answered,
                            SharedString::from(format!("approval-state-{request_key}")),
                            cx,
                        ))
                        .child(input.copy.waiting),
                )
                .child(body)
                .child(actions),
        )
        .into_any_element()
}

/// Compatibility render entry using the widest desktop CSS variables. New
/// hosts should call [`approval_card_with_geometry`] with live composer-column
/// geometry so narrow layouts follow the oracle exactly.
pub fn approval_card(input: ApprovalCardInput, dispatch: ApprovalAction, cx: &App) -> AnyElement {
    approval_card_with_geometry(input, dispatch, ApprovalCardGeometry::widest(), cx)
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
    fn geometry_derives_oracle_css_variables() {
        let wide = ApprovalCardGeometry::for_composer_column(2000.0);
        assert_eq!(wide.side_padding, 32.0);
        assert_eq!(wide.chat_content_width, conversation::CHAT_CONTENT_MAX);
        assert_eq!(wide.body_max_height, 336.0);
        assert_eq!(
            ApprovalCardGeometry::for_composer_column(1000.0).chat_content_width,
            680.0
        );
        assert_eq!(ApprovalCardGeometry::widest(), wide);
    }

    #[test]
    fn answer_lock_matches_browser_success_and_failure_lifetimes() {
        let mut controller = ApprovalCardController::new();
        assert!(controller.begin(true));
        assert!(!controller.begin(true));
        controller.finish_success();
        assert!(
            !controller.begin(true),
            "success never reopens the wait lock"
        );
        assert!(controller.answered());

        let mut failed = ApprovalCardController::new();
        assert!(failed.begin(true));
        failed.finish_failure(true);
        assert!(!failed.answered());
        assert!(failed.begin(true));

        let mut withdrawn = ApprovalCardController::new();
        assert!(withdrawn.begin(true));
        withdrawn.finish_failure(false);
        assert!(withdrawn.answered());
        assert!(!withdrawn.begin(true));

        let mut inactive = ApprovalCardController::new();
        assert!(inactive.begin(true));
        inactive.deactivate();
        inactive.finish_failure(true);
        assert!(inactive.answered());
        assert!(!inactive.begin(true));
    }

    #[test]
    fn composition_state_suppresses_until_the_next_keyup() {
        let mut composition = ApprovalCompositionState::new();
        composition.composition_start();
        let mut event = ApprovalKeyboardEvent::key("Enter");
        composition.apply_to(&mut event);
        assert_eq!(
            approval_keyboard_effect(&event),
            ApprovalKeyboardEffect::Consume
        );

        composition.composition_end();
        let mut event = ApprovalKeyboardEvent::key("Escape");
        composition.apply_to(&mut event);
        assert_eq!(
            approval_keyboard_effect(&event),
            ApprovalKeyboardEffect::Consume
        );

        composition.key_up();
        let mut event = ApprovalKeyboardEvent::key("Enter");
        composition.apply_to(&mut event);
        assert_eq!(
            approval_keyboard_effect(&event),
            ApprovalKeyboardEffect::Answer(ApprovalDecisionRequest::Allow)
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
