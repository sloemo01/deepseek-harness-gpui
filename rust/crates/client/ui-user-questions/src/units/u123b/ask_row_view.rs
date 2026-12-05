//! Native GPUI `ask_user_question` transcript row.
//!
//! Structure, interaction, and geometry are derived from `QuestionToolRow.tsx`,
//! `AskQuestionCard.tsx`, `DisclosureRow.tsx`, and their CSS modules. In
//! particular the disclosure target is only the leading glyph: unlike the
//! generic tool row, the question row body is not itself a toggle.

use std::rc::Rc;
use std::time::Instant;

use crate::units::u123c::ask_row::{
    AskQuestionCardModel, AskQuestionRowModel, AskRowAction, AskToolLifecycle,
};
use crate::units::u123c::cards::UserQuestionRecord;
use dsh_ui_prelude::gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, IntoElement, KeyDownEvent, Render, Rgba,
    ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px,
};
use dsh_ui_prelude::metrics::{motion, radius};
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

/// Panel verb invoked by the pill. The boolean is the oracle's panel-provider
/// result: `false` falls back to opening the row transcript.
pub type AskPanelCallback =
    Rc<dyn Fn(AskRowAction, Option<UserQuestionRecord>, &mut Window, &mut App) -> bool>;
pub type AskInspectCallback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct AskQuestionRowActions {
    pub panel: Option<AskPanelCallback>,
    pub inspect: Option<AskInspectCallback>,
}

/// Locale-resolved chrome copy. The row model already carries localized state
/// copy; these are the fixed labels of the question row itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskQuestionRowCopy {
    pub title: String,
    pub running_status: String,
    pub input_label: String,
    pub output_label: String,
    pub inspect_label: String,
}

#[derive(Clone, Copy)]
struct Hover {
    start: Instant,
    from: f32,
    over: bool,
}

impl Hover {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            from: 0.0,
            over: false,
        }
    }

    fn value(&self, now: Instant, reduced: bool) -> f32 {
        let target = f32::from(u8::from(self.over));
        if reduced {
            return target;
        }
        let t = now.duration_since(self.start).as_secs_f32() / motion::FAST.as_secs_f32();
        self.from + (target - self.from) * motion::cubic_bezier((0.25, 0.1, 0.25, 1.0), t)
    }

    fn set(&mut self, over: bool, reduced: bool) {
        let now = Instant::now();
        self.from = self.value(now, reduced);
        self.start = now;
        self.over = over;
    }
}

fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let channel = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

fn shimmering(state: AskToolLifecycle) -> bool {
    state == AskToolLifecycle::Running
}

/// Stateful question row. Construction is the React row's remount boundary;
/// `update` is its rerender and retains independent disclosure state.
pub struct AskQuestionRowEntity {
    key: String,
    model: AskQuestionRowModel,
    copy: AskQuestionRowCopy,
    body_raw: Option<String>,
    output: Option<String>,
    actions: AskQuestionRowActions,
    disclosure_focus: FocusHandle,
    panel_focus: FocusHandle,
    inspect_focus: FocusHandle,
    scroll: ScrollHandle,
    expanded: bool,
    hovered: Hover,
    reduced_motion: bool,
    hover_available: bool,
    shimmer_since: Option<Instant>,
}

impl AskQuestionRowEntity {
    pub fn new(
        key: impl Into<String>,
        model: AskQuestionRowModel,
        copy: AskQuestionRowCopy,
        body_raw: Option<String>,
        output: Option<String>,
        actions: AskQuestionRowActions,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            shimmer_since: shimmering(model.state).then(Instant::now),
            key: key.into(),
            model,
            copy,
            body_raw,
            output,
            actions,
            disclosure_focus: cx.focus_handle(),
            panel_focus: cx.focus_handle(),
            inspect_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            expanded: false,
            hovered: Hover::new(),
            reduced_motion: false,
            hover_available: true,
        }
    }

    /// Replace call/projection data without replacing disclosure state.
    pub fn update(
        &mut self,
        model: AskQuestionRowModel,
        body_raw: Option<String>,
        output: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if model.state != self.model.state {
            self.shimmer_since = shimmering(model.state).then(Instant::now);
        }
        self.model = model;
        self.body_raw = body_raw;
        self.output = output;
        if self.expanded && !self.expandable() {
            self.expanded = false;
            self.scroll = ScrollHandle::new();
        }
        cx.notify();
    }

    /// Supply host-resolved reduced-motion and hover media facts.
    pub fn set_environment(
        &mut self,
        reduced_motion: bool,
        hover_available: bool,
        cx: &mut Context<Self>,
    ) {
        self.reduced_motion = reduced_motion;
        self.hover_available = hover_available;
        cx.notify();
    }

    pub fn expandable(&self) -> bool {
        self.body_raw.is_some() || self.output.is_some() || self.model.transcript.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.expanded && self.expandable()
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.expandable() {
            self.expanded = !self.expanded;
            if !self.expanded {
                self.scroll = ScrollHandle::new();
            }
            cx.notify();
        }
    }

    /// Activate the panel pill with the oracle fallback: a provider miss is not
    /// a no-op; it toggles the row's own record open.
    fn activate_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.model.action else {
            return;
        };
        let opened = self
            .actions
            .panel
            .as_ref()
            .is_some_and(|panel| panel(action, self.model.record.clone(), window, cx));
        if !opened {
            self.toggle(cx);
        }
    }
}

/// Render the answered/unanswered transcript card exactly in the oracle's card
/// metrics. The caller owns the scroll handle so a collapse fully releases the
/// retained scroll position rather than accumulating row-local state.
pub fn ask_question_transcript_card(
    card: &AskQuestionCardModel,
    scroll: &ScrollHandle,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let ty = &cx.theme().typography;
    let size = ty.content_font_size;
    let line_height = 24.0 + ty.delta();
    let mut root = div()
        .id("ask-question-card-scroll")
        .flex()
        .flex_col()
        .gap(px(16.0))
        .max_h(px(360.0))
        .mt(px(4.0))
        .mb(px(4.0))
        .ml(px(4.0))
        .py(px(16.0))
        .px(px(20.0))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .border(px(0.5))
        .border_color(p.alias_border_l1)
        .rounded(px(radius::LG))
        .bg(p.alias_bg_base);
    match card {
        AskQuestionCardModel::Answered {
            questions,
            skipped_label,
        } => {
            for question in questions {
                let mut item = div().flex().flex_col().gap(px(2.0)).min_w_0().child(
                    div()
                        .text_size(px(size))
                        .line_height(px(line_height))
                        .text_color(p.alias_label_tertiary)
                        .child(question.question.clone()),
                );
                if question.answers.is_empty() {
                    item = item.child(
                        div()
                            .text_size(px(size))
                            .line_height(px(line_height))
                            .text_color(p.alias_label_tertiary)
                            .child(skipped_label.clone()),
                    );
                } else {
                    for answer in &question.answers {
                        item = item.child(
                            div()
                                .text_size(px(size))
                                .line_height(px(line_height))
                                .text_color(p.alias_label_primary)
                                .child(answer.clone()),
                        );
                    }
                }
                root = root.child(item);
            }
        }
        AskQuestionCardModel::Unanswered { questions, verdict } => {
            root = root.child(
                div()
                    .text_size(px(size))
                    .line_height(px(line_height))
                    .text_color(p.alias_label_primary)
                    .child(verdict.clone()),
            );
            let mut list = div().flex().flex_col().gap(px(8.0)).pl(px(20.0));
            for question in questions {
                list = list.child(
                    div()
                        .text_size(px(size))
                        .line_height(px(line_height))
                        .text_color(p.alias_label_tertiary)
                        .child(format!("• {}", question.question)),
                );
            }
            root = root.child(list);
        }
    }
    root
}

fn io_section(label: &str, text: &str, error: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    let ty = &cx.theme().typography;
    div()
        .flex()
        .items_start()
        .gap(px(14.0))
        .px(px(16.0))
        .py(px(12.0))
        .max_h(px(150.0))
        .overflow_hidden()
        .font_family(ty.code_family.clone())
        .text_size(px(11.0))
        .line_height(px(18.0))
        .child(
            div()
                .flex_none()
                .text_color(p.alias_label_caption)
                .child(label.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(if error {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_secondary
                })
                .child(text.to_owned()),
        )
}

fn generic_io_card(input: Option<&str>, output: Option<&str>, error: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    let mut card = div()
        .flex()
        .flex_col()
        .mt(px(4.0))
        .mb(px(4.0))
        .ml(px(4.0))
        .border(px(0.5))
        .border_color(p.alias_border_l1)
        .rounded(px(radius::LG))
        .bg(p.alias_markdown_code_block);
    if let Some(input) = input {
        card = card.child(io_section("IN", input, false, cx));
    }
    if input.is_some() && output.is_some() {
        card = card.child(div().h(px(0.5)).bg(p.alias_border_l2));
    }
    if let Some(output) = output {
        card = card.child(io_section("OUT", output, error, cx));
    }
    card
}

impl Render for AskQuestionRowEntity {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let hover = if self.hover_available {
            self.hovered.value(now, self.reduced_motion)
        } else {
            0.0
        };
        let theme = cx.theme();
        let p = theme.palette;
        let ty = &theme.typography;
        let delta = ty.delta();
        let secondary = ty.secondary_size();
        let row_height = 24.0 + delta;
        let leading_box = 16.0 + delta;
        let glyph = 14.0 + delta;
        let open = self.is_open();
        let expandable = self.expandable();
        let ink = mix(p.alias_label_tertiary, p.alias_label_secondary, hover);
        let running = self.model.state == AskToolLifecycle::Running;
        let sweep = self
            .shimmer_since
            .filter(|_| running && !self.reduced_motion)
            .and_then(|start| {
                let elapsed = now.duration_since(start).as_secs_f32();
                window.request_animation_frame();
                (elapsed >= 0.3).then(|| {
                    let step = (((elapsed - 0.3) % 1.5) * 32.0).floor();
                    step / 16.0 - 1.0
                })
            });
        if !self.reduced_motion
            && self.hover_available
            && now.duration_since(self.hovered.start) < motion::FAST
        {
            window.request_animation_frame();
        }
        let shimmer = |color: Rgba, position: f32| {
            let strength = sweep.map_or(0.0, |x| {
                ((0.5 - (x + 0.5 - position).abs()) / 0.4).clamp(0.0, 1.0)
            });
            mix(color, p.alias_label_shimmer, strength)
        };

        let mut leading = div()
            .id(SharedString::from(format!(
                "ask-question-toggle-{}",
                self.key
            )))
            .relative()
            .flex_none()
            .size(px(leading_box))
            .mr(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .opacity(if open {
                        0.0
                    } else if expandable {
                        1.0 - hover
                    } else {
                        1.0
                    })
                    .child(icon("question-outline").size(glyph).color(ink)),
            );
        if expandable {
            leading = leading.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if open { 1.0 } else { hover })
                    .child(
                        icon(if open {
                            "chevron-up-outline"
                        } else {
                            "chevron-down-outline"
                        })
                        .size(glyph)
                        .color(ink),
                    ),
            );
        }

        let mut row_content = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(px(secondary))
                    .line_height(px(row_height))
                    .text_color(shimmer(ink, 0.2))
                    .child(self.copy.title.clone()),
            );
        if !self.model.summary.is_empty() {
            row_content = row_content
                .child(
                    div()
                        .flex_none()
                        .size(px(2.0))
                        .rounded(px(1.0))
                        .mx(px(8.0))
                        .bg(shimmer(p.alias_label_caption, 0.45)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .whitespace_nowrap()
                        .text_size(px(secondary))
                        .line_height(px(row_height))
                        .text_color(shimmer(ink, 0.72))
                        .child(self.model.summary.clone()),
                );
        } else {
            row_content = row_content.child(div().flex_1().min_w_0());
        }

        if let (Some(action), Some(label)) = (self.model.action, self.model.action_label.clone()) {
            let panel_action = action;
            row_content = row_content.child(
                div()
                    .id(SharedString::from(format!(
                        "ask-question-panel-{}",
                        self.key
                    )))
                    .flex_none()
                    .ml(px(8.0))
                    .h(px(22.0 + delta))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .rounded_full()
                    .bg(p.alias_button_floating_fill)
                    .text_color(p.alias_label_primary)
                    .text_size(px(secondary - 1.0))
                    .line_height(px(secondary - 1.0))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .track_focus(&self.panel_focus)
                    .tab_index(0)
                    .focus_ring(cx)
                    .map(|panel| {
                        dsh_ui_prelude::hover_fade::fade_bg_detached(
                            panel,
                            format!("ask-question-panel-fade-{}", self.key),
                            p.alias_button_floating_fill.into(),
                            p.alias_button_floating_hover.into(),
                            100,
                        )
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if !event.is_keyboard() {
                            this.activate_panel(window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if !event.is_held
                            && matches!(event.keystroke.key.as_str(), "enter" | "space")
                        {
                            cx.stop_propagation();
                            let _ = panel_action;
                            this.activate_panel(window, cx);
                        }
                    }))
                    .child(icon("question-outline").size(13.0))
                    .child(label),
            );
        }

        let mut row = div()
            .id(SharedString::from(format!("ask-question-row-{}", self.key)))
            .flex()
            .items_center()
            .min_w_0()
            .h(px(row_height))
            .overflow_hidden()
            .font_family(ty.text_family.clone())
            .text_color(ink)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.hovered.set(*over, this.reduced_motion);
                cx.notify();
            }));
        if expandable {
            leading = leading
                .cursor_pointer()
                .track_focus(&self.disclosure_focus)
                .tab_index(0)
                .focus_ring(cx)
                .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    if !event.is_keyboard() {
                        this.toggle(cx);
                    }
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.toggle(cx);
                    }
                }));
        }
        row = row.child(leading).child(row_content);

        let mut root = div().flex().flex_col().w_full().min_w_0();
        if running {
            root = root.child(
                div()
                    .absolute()
                    .size(px(1.0))
                    .overflow_hidden()
                    .child(self.copy.running_status.clone()),
            );
        }
        root = root.child(div().flex().items_center().min_w_0().child(row));

        if open {
            let mut body = div().flex().flex_col();
            if let Some(card) = &self.model.transcript {
                body = body.child(ask_question_transcript_card(card, &self.scroll, cx));
            } else {
                let input = self.body_raw.as_deref();
                let output = self.output.as_deref();
                if input.is_some() || output.is_some() {
                    body = body.child(generic_io_card(
                        input,
                        output,
                        self.model.state == AskToolLifecycle::Error,
                        cx,
                    ));
                }
            }
            if self.actions.inspect.is_some() {
                let inspect_label = self.copy.inspect_label.clone();
                body = body.child(
                    div()
                        .id(SharedString::from(format!(
                            "ask-question-inspect-{}",
                            self.key
                        )))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .mt(px(4.0))
                        .mb(px(2.0))
                        .ml(px(4.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .border(px(0.5))
                        .border_color(p.alias_border_l3)
                        .rounded_full()
                        .bg(p.alias_bg_base)
                        .text_color(p.alias_label_secondary)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .cursor_pointer()
                        .opacity(hover)
                        .track_focus(&self.inspect_focus)
                        .tab_index(0)
                        .focus_ring(cx)
                        .hover(move |style| {
                            style
                                .bg(p.alias_interactive_bg_hover)
                                .text_color(p.alias_label_primary)
                        })
                        .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                            if !event.is_keyboard()
                                && let Some(inspect) = this.actions.inspect.clone()
                            {
                                inspect(window, cx);
                            }
                        }))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if !event.is_held
                                && matches!(event.keystroke.key.as_str(), "enter" | "space")
                                && let Some(inspect) = this.actions.inspect.clone()
                            {
                                cx.stop_propagation();
                                inspect(window, cx);
                            }
                        }))
                        .child(icon("inspect-outline").size(13.0))
                        .child(inspect_label),
                );
            }
            root = root.child(body);
        }
        root
    }
}

/// Constructor convenience matching the migration crate's other GPUI adapters.
pub fn create_ask_question_row_entity(
    key: impl Into<String>,
    model: AskQuestionRowModel,
    copy: AskQuestionRowCopy,
    body_raw: Option<String>,
    output: Option<String>,
    actions: AskQuestionRowActions,
    cx: &mut App,
) -> Entity<AskQuestionRowEntity> {
    cx.new(|cx| AskQuestionRowEntity::new(key, model, copy, body_raw, output, actions, cx))
}

/// Exact disclosure/font arithmetic of the oracle for host-side verification.
pub fn ask_row_metrics(content_font_size: f32) -> (f32, f32, f32, f32, f32) {
    let delta = content_font_size - 14.0;
    let secondary = (content_font_size - 1.0).min((content_font_size - 2.0).max(13.0));
    (
        24.0 + delta,
        16.0 + delta,
        14.0 + delta,
        secondary,
        22.0 + delta,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_metrics_follow_the_css_axis() {
        assert_eq!(ask_row_metrics(14.0), (24.0, 16.0, 14.0, 13.0, 22.0));
        assert_eq!(ask_row_metrics(18.0), (28.0, 20.0, 18.0, 16.0, 26.0));
        assert_eq!(ask_row_metrics(10.0), (20.0, 12.0, 10.0, 9.0, 18.0));
    }

    #[test]
    fn shimmer_is_exactly_running_not_preparing() {
        assert!(shimmering(AskToolLifecycle::Running));
        assert!(!shimmering(AskToolLifecycle::Preparing));
        assert!(!shimmering(AskToolLifecycle::Ok));
    }
}
