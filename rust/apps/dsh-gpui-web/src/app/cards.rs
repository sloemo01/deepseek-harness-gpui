//! Composer takeover cards for `user-questions/request` waterfalls: the oracle
//! `QuestionComposer` flow and its `PlanReviewPanel`, answered through
//! `$events/result`, plus the shared oracle `Button` geometry.

use std::collections::HashSet;

use dsh_client_ui_core::interaction::{
    PlanReview, QuestionDraftAnswer, QuestionItem, RemoteEventInvocation,
    choose_option, edit_custom, initial_question_drafts, markdown_plain_text, parse_question_items,
    parse_recommended_label, plan_review_of, question_answer_value, remote_event_rejection_args,
    remote_event_result_args, skip_draft,
};
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::hover_fade::hover_fade_bg;
use dsh_ui_prelude::metrics::{composer as cm, radius, scrollbar};
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon, locale::ns};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, IntoElement,
    KeyDownEvent, ParentElement, ScrollHandle, SharedString, Stateful, Styled, Subscription,
    TextStyle, Window, div, point, prelude::*, px,
};
use serde_json::Value;

use super::{Hero, wheel};
use crate::transport;

mod first_use;
mod question_timeout;
use question_timeout::Observation;

const NS: &str = "question";

/// Oracle `Button` variants used by the takeover cards.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ButtonVariant {
    Primary,
    Outline,
    DangerOutline,
}

/// Oracle `Button` at size `md` with a text label.
pub(super) fn button(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    variant: ButtonVariant,
    disabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    button_frame(id, variant, disabled, cx).child(label)
}

/// Oracle `Button` at size `md`: 36px tall, 14px side padding, radius-md.
pub(super) fn button_frame(
    id: impl Into<gpui::ElementId>,
    variant: ButtonVariant,
    disabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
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
        .whitespace_nowrap()
        .map(|button| match variant {
            ButtonVariant::Primary => button
                .bg(p.alias_button_primary_fill)
                .text_color(p.alias_label_primary_foreground)
                .when(!disabled, |button| {
                    button.hover(move |style| style.bg(p.alias_button_primary_hover))
                }),
            ButtonVariant::Outline | ButtonVariant::DangerOutline => button
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .text_color(p.alias_label_primary)
                .when(!disabled, |button| {
                    button.hover(move |style| match variant {
                        ButtonVariant::DangerOutline => style
                            .bg(p.alias_interactive_bg_hover_danger)
                            .text_color(p.alias_state_error_primary)
                            .border_color(gpui::transparent_black()),
                        _ => style.bg(p.alias_interactive_bg_hover),
                    })
                }),
        })
        .map(|button| {
            if disabled && variant == ButtonVariant::Primary {
                // The browser fades the button as one layer, so its label
                // does not mix with its fill.
                let surface = Hsla::from(p.specific_input_major);
                let label = Hsla::from(p.alias_label_primary_foreground);
                button
                    .bg(Hsla::from(p.alias_button_primary_fill).opacity(0.4))
                    .text_color(surface.blend(label.opacity(0.4)))
            } else if disabled {
                button.opacity(0.4)
            } else {
                button.cursor_pointer()
            }
        })
}

/// Oracle question-card `.iconButton`: a 24px radius-sm ghost square.
fn icon_button(
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
    size: f32,
    disabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    glyph_button(id, icon(glyph).size(size), disabled, cx)
}

/// The same button around any mark that takes the color of its text.
fn glyph_button(
    id: impl Into<gpui::ElementId>,
    glyph: impl IntoElement,
    disabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 4.0)), dsh_ui_prelude::touch::slop(24.0))
        .rounded(px(radius::SM))
        .text_color(if disabled {
            p.alias_label_dimmed
        } else {
            p.alias_label_tertiary
        })
        .when(!disabled, |button| {
            button.cursor_pointer().hover(move |style| {
                style
                    .bg(p.alias_interactive_bg_hover)
                    .text_color(p.alias_label_primary)
            })
        })
        .child(glyph)
}

#[derive(Clone, Copy, PartialEq)]
enum Busy {
    Answer,
    Cancel,
}

/// Displayed card feedback: a `question` key or a finished wire message.
#[derive(Clone)]
enum Feedback {
    Key(&'static str),
    Text(SharedString),
}

/// One forwarded `user-questions/request` awaiting this client's answer.
pub(super) struct PendingQuestion {
    /// Only the Host sees this id. A redelivery may reuse it.
    event_id: String,
    /// Each delivery owns a fresh input entity, even if its wire id is reused.
    /// Callbacks from earlier draws must never address the replacement row.
    row_id: String,
    agent_id: String,
    questions: Vec<QuestionItem>,
    remembered: bool,
    first_use: Option<first_use::Notice>,
    timeout: Option<Observation>,
    review: Option<PlanReview>,
    drafts: Vec<QuestionDraftAnswer>,
    index: usize,
    minimized: bool,
    review_opened: bool,
    busy: Option<Busy>,
    feedback: Option<Feedback>,
    /// Free-text answer field for the shown question.
    input: Entity<ComposerInput>,
    field: Scroller,
    body: Scroller,
    /// Long copy the user opened, for the shown question.
    expanded: HashSet<Copy>,
    /// Takes the keyboard after a click on an option, so Enter submits.
    options: FocusHandle,
    /// Optionless questions that already took the keyboard once.
    focused: HashSet<usize>,
    _input_events: Subscription,
    window: gpui::AsyncWindowContext,
}

#[derive(Clone, Default)]
struct Scroller {
    handle: ScrollHandle,
    bar: Scrollbar,
}

/// Copy of the question card that collapses when it is long.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Copy {
    Question,
    /// The description of the option at this index.
    Option(usize),
}

#[derive(Default)]
pub(super) struct Questions {
    pending: Vec<PendingQuestion>,
}

impl Questions {
    pub(super) fn clear(&mut self) {
        self.pending.clear();
    }

    pub(super) fn cancel(&mut self, event_id: &str) {
        self.pending.retain(|row| row.event_id != event_id);
    }

    /// Unanswered requests, for diagnostics.
    pub(super) fn count(&self) -> usize {
        self.pending.len()
    }

    fn latest(&self, session: &str) -> Option<&PendingQuestion> {
        self.pending.iter().rev().find(|row| row.agent_id == session)
    }

    pub(super) fn pending_review(&self, session: &str) -> Option<bool> {
        self.latest(session).map(|row| row.review.is_some())
    }
}

impl Hero {
    /// Adopt one `user-questions/request` waterfall invocation.
    pub(super) fn receive_question(
        &mut self,
        invocation: RemoteEventInvocation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(questions) =
            parse_question_items(invocation.request.get("questions").unwrap_or(&Value::Null))
        else {
            return;
        };
        if questions.is_empty() {
            return;
        }
        let event_id = invocation.event_id;
        let field = Scroller::default();
        let caret = field.handle.clone();
        let input = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(""), cx.t(NS, "custom.placeholder"), cx);
            input.use_accent_caret();
            input.inherit_text_size();
            input.follow_caret(caret);
            input.set_can_submit(|draft| !draft.text().trim().is_empty());
            input
        });
        let row_id = input.entity_id().to_string();
        let subscribed = row_id.clone();
        let input_events = cx.subscribe(&input, move |hero, input, event, cx| {
            let text = input.read(cx).draft().text().to_owned();
            hero.question_input(
                &subscribed,
                text,
                matches!(event, ComposerInputEvent::Submit { .. }),
                cx,
            );
        });
        let review_opened = self.questions.pending.iter().any(|row| {
            row.event_id == event_id && row.agent_id == invocation.agent_id && row.review_opened
        });
        self.questions.cancel(&event_id);
        let visible = self.pages.active.is_none()
            && self.turn.session.as_deref() == Some(invocation.agent_id.as_str());
        let timeout = Observation::watch(&row_id, &invocation.agent_id, &invocation.request, visible, window, cx);
        self.questions.pending.push(PendingQuestion {
            remembered: false,
            first_use: first_use::select(&invocation.request),
            timeout,
            event_id,
            row_id,
            agent_id: invocation.agent_id,
            review: plan_review_of(&questions),
            drafts: initial_question_drafts(&questions),
            questions,
            index: 0,
            minimized: false,
            review_opened,
            busy: None,
            feedback: None,
            input,
            field,
            body: Scroller::default(),
            expanded: HashSet::new(),
            options: cx.focus_handle(),
            focused: HashSet::new(),
            _input_events: input_events,
            window: window.to_async(cx),
        });
        cx.notify();
    }

    // Re-elect at click time, before testing busy or checkbox state. A newer
    // row still owns the seat while busy, even if an older one is actionable.
    fn current_question(&self, row_id: &str) -> Option<&PendingQuestion> {
        let session = self.turn.session.as_deref()?;
        if self.pages.active.is_some()
            || super::plugin_bridge::full_client_active()
            || self.approval_card_present_for(session)
        {
            return None;
        }
        self.questions.latest(session).filter(|row| row.row_id == row_id && row.busy.is_none())
    }

    pub(super) fn question_choice_current(&self, row_id: &str, remembered: bool) -> bool {
        self.current_question(row_id).is_some_and(|row| row.remembered == remembered)
    }

    pub(super) fn remember_question(&mut self, row_id: &str, checked: bool, cx: &mut Context<Self>) {
        if self.question_choice_current(row_id, !checked)
            && let Some(row) = self.question_mut(row_id)
        {
            row.remembered = checked;
            cx.notify();
        }
    }

    fn question_mut(&mut self, row_id: &str) -> Option<&mut PendingQuestion> {
        self.questions
            .pending
            .iter_mut()
            .find(|row| row.row_id == row_id)
    }

    pub(super) fn open_pending_plan_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pages.active.is_some() || self.approval_pending() {
            return;
        }
        let Some(session) = self.turn.session.as_deref() else {
            return;
        };
        let Some(row) = self
            .questions
            .pending
            .iter_mut()
            .rev()
            .find(|row| row.agent_id == session)
        else {
            return;
        };
        if let Some(review) = &row.review
            && !row.review_opened
        {
            row.review_opened = true;
            let plan = review.plan.clone().into();
            self.open_plan_tab(plan, window, cx);
        }
    }

    /// Give the keyboard to the answer field of an optionless question the
    /// first time it shows.
    pub(super) fn focus_pending_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.turn.session.as_deref().filter(|_| self.pages.active.is_none());
        let mut revealed = Vec::new();
        for row in &mut self.questions.pending {
            if let Some(timer) = &mut row.timeout
                && timer.revealed(visible == Some(row.agent_id.as_str()))
            {
                revealed.push(row.row_id.clone());
            }
        }
        for event in revealed {
            self.hold_question(&event, cx);
        }
        if self.pages.active.is_some() || self.approval_pending() {
            return;
        }
        let Some(session) = self.turn.session.as_deref() else {
            return;
        };
        let Some(row) = self
            .questions
            .pending
            .iter_mut()
            .rev()
            .find(|row| row.agent_id == session)
        else {
            return;
        };
        if row.review.is_none()
            && row.timeout.is_none()
            && !row.minimized
            && row.questions[row.index].options.is_empty()
            // A Computer Use decision is drawn without the answer field.
            && super::cua_authorize::approval::select(&row.questions, "en").is_none()
            && row.focused.insert(row.index)
        {
            window.focus(&row.input.read(cx).focus_handle(cx));
        }
    }

    fn toggle_copy(&mut self, row_id: &str, copy: Copy, cx: &mut Context<Self>) {
        if let Some(row) = self.question_mut(row_id)
            && !row.expanded.remove(&copy)
        {
            row.expanded.insert(copy);
        }
        cx.notify();
    }

    fn question_input(
        &mut self,
        row_id: &str,
        text: String,
        submit: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.question_mut(row_id) else {
            return;
        };
        if row.busy.is_none() {
            let index = row.index;
            if row.drafts[index].custom != text {
                edit_custom(&row.questions[index], &mut row.drafts[index], text);
                row.feedback = None;
                // The field is the last row: keep it in view while it grows.
                row.body.handle.scroll_to_bottom();
            }
        }
        if submit {
            self.continue_question(row_id.to_owned(), cx);
        }
        cx.notify();
    }

    /// Show question `index`, carrying its custom draft into the field.
    fn goto_question(&mut self, row_id: &str, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(row_id) else {
            return;
        };
        if index >= row.questions.len() {
            return;
        }
        let changed = row.index != index;
        row.index = index;
        if changed {
            row.body.handle.set_offset(point(px(0.0), px(0.0)));
            row.expanded.clear();
            let custom = row.drafts[index].custom.clone();
            row.input
                .update(cx, |input, cx| input.set_draft(Draft::new(&custom), cx));
        }
        cx.notify();
    }

    fn choose_question_option(&mut self, row_id: String, label: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&row_id) else {
            return;
        };
        if row.busy.is_some() {
            return;
        }
        let index = row.index;
        let question = &row.questions[index];
        choose_option(question, &mut row.drafts[index], &label);
        row.feedback = None;
        let advance = !question.multi_select && index + 1 < row.questions.len();
        let cleared = !question.multi_select;
        if cleared {
            row.input
                .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
        }
        if advance {
            self.goto_question(&row_id, index + 1, cx);
        }
        cx.notify();
    }

    fn skip_question(&mut self, row_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&row_id) else {
            return;
        };
        if row.busy.is_some() {
            return;
        }
        let index = row.index;
        skip_draft(&mut row.drafts[index]);
        row.feedback = None;
        row.input
            .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
        if index + 1 < row.questions.len() {
            self.goto_question(&row_id, index + 1, cx);
        } else {
            self.submit_question(row_id, cx);
        }
        cx.notify();
    }

    fn continue_question(&mut self, row_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&row_id) else {
            return;
        };
        if row.busy.is_some() {
            return;
        }
        let index = row.index;
        if !row.drafts[index].answered() {
            row.feedback = Some(Feedback::Key("error.unanswered"));
            cx.notify();
            return;
        }
        if index + 1 < row.questions.len() {
            row.feedback = None;
            self.goto_question(&row_id, index + 1, cx);
            return;
        }
        self.submit_question(row_id, cx);
    }

    fn submit_question(&mut self, row_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&row_id) else {
            return;
        };
        match question_answer_value(&row.questions, &row.drafts) {
            Ok(answer) => self.settle_question(row_id, Ok(answer), cx),
            Err(missing) => {
                row.feedback = Some(Feedback::Key("error.incomplete"));
                self.goto_question(&row_id, missing, cx);
            }
        }
    }

    /// Send the batch answer, or `Err(code)` to reject the waterfall.
    pub(super) fn settle_question(
        &mut self,
        row_id: String,
        outcome: Result<Value, &'static str>,
        cx: &mut Context<Self>,
    ) {
        if self.current_question(&row_id).is_none() {
            return;
        }
        let Some(client_id) = self.approvals_client_id() else {
            if let Some(row) = self.question_mut(&row_id) {
                row.feedback = Some(Feedback::Key("error.unavailable"));
            }
            cx.notify();
            return;
        };
        let Some(row) = self.question_mut(&row_id) else {
            return;
        };
        row.busy = Some(if outcome.is_ok() {
            Busy::Answer
        } else {
            Busy::Cancel
        });
        row.feedback = None;
        let mut window = row.window.clone();
        let args = match outcome {
            Ok(answer) => remote_event_result_args(&client_id, &row.event_id, answer),
            Err(code) => remote_event_rejection_args(
                &client_id,
                &row.event_id,
                code,
                "the user cancelled ask_user_question",
            ),
        };
        cx.notify();
        cx.spawn(async move |this, _| {
            let result = transport::call("$events/result", args).await;
            let _ = window.update(|window, cx| {
                let _ = this.update(cx, |hero, cx| {
                    match result {
                        Ok(_) => hero.questions.pending.retain(|row| row.row_id != row_id),
                        Err(error) => {
                            log::warn!("$events/result: {error}");
                            if let Some(row) = hero.question_mut(&row_id) {
                                row.busy = None;
                                row.feedback = Some(Feedback::Text(error.into()));
                            }
                        }
                    }
                    hero.publish_sessions(window, cx);
                });
            });
        })
        .detach();
    }

    /// The oracle composer takeover for the current Session: an approval
    /// first, then the newest question request.
    pub(super) fn takeover(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::diagnostics::clear_plan_review_bounds();
        crate::diagnostics::set_card_count("pendingQuestions", self.questions.count());
        let session = self.turn.session.as_deref();
        let question = || Some(self.questions.latest(session?)?.row_id.as_str());
        self.approvals.note_shown(self.shown_approval_id().or_else(question));
        if let Some(card) = self.approval_card(window, cx) {
            return Some(card.into_any_element());
        }
        let session = self.turn.session.as_deref()?;
        let row = self.questions.latest(session)?;
        let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
        let card = match &row.review {
            Some(review) => self.plan_review_card(row, review, cx).into_any_element(),
            None if row.first_use.is_some() => self.first_use_card(row, window, cx),
            // Computer Use decisions take the approval card (oracle
            // `conversation.composer` entry at priority -1).
            None => match super::cua_authorize::approval::select(&row.questions, locale.code()) {
                Some(approval) => {
                    let feedback = row.feedback.clone().map(|feedback| match feedback {
                        Feedback::Key(key) => cx.t(NS, key),
                        Feedback::Text(text) => text,
                    });
                    self.cua_approval_card(
                        &row.row_id,
                        &approval,
                        row.remembered,
                        row.timeout.as_ref().and_then(Observation::seconds),
                        row.busy.is_some(),
                        feedback,
                        cx,
                    )
                }
                None => self.question_card(row, window, cx).into_any_element(),
            },
        };
        Some(
            div()
                .flex()
                .justify_center()
                .pt(px(if row.first_use.is_some() { 8.0 } else { 6.0 }))
                .pb(px(if row.first_use.is_some() { 12.0 } else { 10.0 }))
                .px(px(super::composer::text_side()))
                .when_some(row.timeout.as_ref(), |wrapper, timeout| {
                    let event = row.row_id.clone();
                    let pressed = event.clone();
                    wrapper.track_focus(&timeout.focus)
                        .on_mouse_move(cx.listener(move |hero, _: &gpui::MouseMoveEvent, _, cx| {
                            hero.hold_question(&event, cx);
                        }))
                        .capture_key_down(cx.listener(move |hero, _: &KeyDownEvent, _, cx| {
                            hero.hold_question(&pressed, cx);
                        }))
                })
                .child(card)
                .into_any_element(),
        )
    }

    fn question_card(
        &self,
        row: &PendingQuestion,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_panel(p.alias_border_l2_darkmode_thin);
        let question = &row.questions[row.index];
        let draft = &row.drafts[row.index];
        let busy = row.busy.is_some();
        let last = row.index + 1 == row.questions.len();
        let id = row.row_id.clone();
        let max_height = (f32::from(window.viewport_size().height) * 0.6).min(520.0);
        let narrow = f32::from(window.viewport_size().width) <= 720.0;
        let column = self.column_width(window);
        let width = dsh_ui_prelude::metrics::conversation::chat_content_width(column)
            .min(column - 2.0 * super::composer::text_side());
        let (title_size, title_line) = if narrow { (15.0, 21.0) } else { (16.0, 22.0) };

        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .flex_none()
            .map(|header| {
                if narrow {
                    header.pt(px(10.0)).pr(px(12.0)).pl(px(18.0))
                } else {
                    header.pt(px(20.0)).pr(px(20.0)).pl(px(24.0))
                }
            })
            .when(row.minimized, |header| header.pb(px(14.0)))
            .when(question.header.is_none() && !row.minimized, |header| header.child(div().flex_1()))
            .when(question.header.is_some() || row.minimized, |header| {
                header.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when_some(question.header.clone(), |block, eyebrow| {
                            block.child(
                                div()
                                    .mb(px(5.0))
                                    .text_size(px(11.0))
                                    .line_height(px(16.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(eyebrow),
                            )
                        })
                        .when(row.minimized, |block| {
                            block.child(
                                div()
                                    .text_size(px(title_size))
                                    .line_height(px(title_line))
                                    .font_weight(FontWeight::MEDIUM)
                                    .line_clamp(2)
                                    .child(question.question.clone()),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .flex_none()
                    .when_some(row.timeout.as_ref().and_then(Observation::seconds), |actions, seconds| {
                        actions.child(div().text_size(px(12.0)).line_height(px(24.0))
                            .text_color(p.alias_label_secondary)
                            .child(cx.t_with(NS, "wait.rejectCountdown", &[("seconds", &seconds.to_string())])))
                    })
                    .child(
                        glyph_button(
                            "question-minimize",
                            dsh_ui_prelude::icons::disclosure("chevron", row.minimized, 18.0),
                            busy,
                            cx,
                        )
                        .when(!busy, |button| {
                            let id = id.clone();
                            button.on_click(cx.listener(move |hero, _, _, cx| {
                                if let Some(row) = hero.question_mut(&id) {
                                    row.minimized = !row.minimized;
                                }
                                cx.notify();
                            }))
                        }),
                    )
                    .child(
                        icon_button("question-cancel", "close-outline", 15.0, busy, cx).when(
                            !busy,
                            |button| {
                                let id = id.clone();
                                button.on_click(cx.listener(move |hero, _, _, cx| {
                                    hero.settle_question(id.clone(), Err("ASK_CANCELLED"), cx);
                                }))
                            },
                        ),
                    ),
            );

        let card = div()
            .id("question-card")
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(
                dsh_ui_prelude::metrics::conversation::chat_content_width(
                    self.column_width(window),
                ),
            ))
            .pb(px(10.0))
            .when(!row.minimized, |card| card.max_h(px(max_height)))
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .rounded(px(radius::XL))
            .bg(p.specific_input_major)
            .shadow(shadow)
            .text_color(p.alias_label_primary)
            .overflow_hidden()
            .child(header);
        if row.minimized {
            return card;
        }

        let multi = question.multi_select;
        let scrolls = row.body.handle.max_offset().height > px(0.5);
        let bar = if scrolls { scrollbar::WIDTH } else { 0.0 };
        let side = if narrow { 8.0 } else { 12.0 };
        let (pad_left, pad_right) = if narrow { (6.0, 6.0) } else { (8.0, 12.0) };
        let hairline = f32::from(dsh_ui_prelude::components::hairline());
        let copy_width = width - bar - 2.0 * (side + hairline) - pad_left - pad_right - 20.0 - 8.0;
        let surface = Hsla::from(p.specific_input_major);
        let hovered = surface.blend(p.alias_interactive_bg_hover.into());
        let options = question.options.iter().enumerate().map(|(ix, option)| {
            let selected = draft.selected.contains(&option.label);
            let (label, recommended) = parse_recommended_label(&option.label);
            let value = option.label.clone();
            let advances = !multi && !last;
            let id = id.clone();
            let copy = Copy::Option(ix);
            let expanded = row.expanded.contains(&copy);
            let description = option
                .description
                .clone()
                .filter(|text| !text.trim().is_empty())
                .map(SharedString::from);
            let long = description.as_ref().is_some_and(|text| {
                line_count(text, 13.0, FontWeight::NORMAL, copy_width, window, cx) > 2
            });
            let fits = line_count(&label, 14.0, FontWeight::MEDIUM, copy_width, window, cx) == 1;
            let group = SharedString::from(format!("question-option-{ix}"));
            let rest = if selected && !multi { hovered } else { surface };
            div()
                .id(("question-option", ix))
                .group(group.clone())
                .relative()
                .flex()
                .items_start()
                .gap(px(8.0))
                .w_full()
                .min_h(px(40.0))
                .flex_none()
                .pt(px(8.0))
                .pb(px(if expanded { 32.0 } else { 8.0 }))
                .pl(px(pad_left))
                .pr(px(pad_right))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(gpui::transparent_black())
                .rounded(px(radius::MD))
                .when(selected && !multi, |row| {
                    row.bg(p.alias_interactive_bg_hover)
                        .border_color(p.alias_border_l2)
                })
                .when(!busy && !(selected && !multi), |row| {
                    // `.optionRow` fades `background-color` over 120 ms.
                    hover_fade_bg(
                        row,
                        format!("question-option-fade-{ix}"),
                        gpui::transparent_black(),
                        p.alias_interactive_bg_hover.into(),
                        super::motion::reduced(),
                        window,
                    )
                })
                .when(!busy, |row| {
                    row.cursor_pointer()
                        .on_click(cx.listener(move |hero, _, window, cx| {
                            if !advances && let Some(row) = hero.question_mut(&id) {
                                window.focus(&row.options);
                            }
                            hero.choose_question_option(id.clone(), value.clone(), cx)
                        }))
                })
                .child(if multi {
                    checkbox(selected, cx)
                } else {
                    number(
                        SharedString::from((ix + 1).to_string()).into_any_element(),
                        cx,
                    )
                })
                .child(
                    // A definite width, so that the card's height is not
                    // measured with this row wrapped differently.
                    div()
                        .flex()
                        .items_start()
                        .w(px(copy_width))
                        .map(|copy| {
                            if long {
                                copy.flex_col()
                            } else {
                                copy.flex_wrap().gap_x(px(6.0))
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .max_w_full()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(14.0))
                                        .line_height(px(24.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .when(fits, |label| label.h(px(24.0)).whitespace_nowrap())
                                        .child(label),
                                )
                                .when(recommended, |line| {
                                    line.child(
                                        div()
                                            .flex_none()
                                            .mt(px(4.0))
                                            .h(px(18.0))
                                            .whitespace_nowrap()
                                            .px(px(4.0))
                                            .rounded(px(radius::XS))
                                            .bg(p.specific_sidebar_nav_item_active_accent)
                                            .text_color(p.alias_button_info_fill)
                                            .text_size(px(11.0))
                                            .line_height(px(18.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(cx.t(NS, "option.recommended")),
                                    )
                                }),
                        )
                        .when_some(description, |copy, description| {
                            copy.child(
                                div()
                                    .min_w_0()
                                    .max_w_full()
                                    .map(|copy| {
                                        if long {
                                            copy.w_full()
                                        } else {
                                            copy.mt(px(3.0))
                                        }
                                    })
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(if long && !expanded {
                                        clipped(description, 1, 20.0, rest, Some((group, hovered)))
                                    } else {
                                        div().child(description)
                                    }),
                            )
                        }),
                )
                .when(long, |option| {
                    option.child(
                        self.copy_toggle(row, copy, cx)
                            .right(px(if narrow { 2.0 } else { 8.0 }))
                            .bottom(px(6.0)),
                    )
                })
        });

        let has_options = !question.options.is_empty();
        let custom_active = !draft.custom.is_empty();
        let focused = row.input.read(cx).focus_handle(cx).is_focused(window);
        let scrolled = row.field.handle.clone();
        // Text gets a definite width wherever the card holds it: measured
        // without one it wraps differently, and the card takes that height.
        let field_width = if has_options {
            copy_width
        } else {
            width - bar - 2.0 * (side + 24.0 + hairline)
        };
        let field = div()
            .relative()
            .flex_none()
            .w(px(field_width))
            .text_size(px(14.0))
            .line_height(px(24.0))
            .child(
                div()
                    .id("question-field")
                    .max_h(px(144.0))
                    .overflow_hidden()
                    .track_scroll(&row.field.handle)
                    .on_scroll_wheel(move |event, window, cx| {
                        wheel::scroll("question-field", &scrolled, event, window, cx);
                    })
                    .child(div().flex_none().child(row.input.clone())),
            )
            .child(
                row.field
                    .bar
                    .always(
                        &row.field.handle,
                        theme.scrollbar_thumb(Elevation::L2, false),
                        theme.scrollbar_thumb(Elevation::L2, true),
                    )
                    .right_0(),
            );
        let custom = if has_options {
            let yielded = !multi && !draft.selected.is_empty();
            div()
                .id("question-custom")
                .flex()
                .items_start()
                .gap(px(8.0))
                .w_full()
                .min_h(px(40.0))
                .flex_none()
                .pt(px(8.0))
                .pb(px(8.0))
                .pl(px(pad_left))
                .pr(px(pad_right))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(gpui::transparent_black())
                .rounded(px(radius::MD))
                .when(custom_active || (focused && !yielded), |row| {
                    row.bg(p.alias_interactive_bg_hover)
                        .border_color(p.alias_border_l2)
                })
                .when(!(custom_active || (focused && !yielded)), |row| {
                    // `.customRow` fades `background-color` over 120 ms.
                    hover_fade_bg(
                        row,
                        "question-custom-fade",
                        gpui::transparent_black(),
                        p.alias_interactive_bg_hover.into(),
                        super::motion::reduced(),
                        window,
                    )
                })
                .child(if multi {
                    checkbox(custom_active, cx)
                } else {
                    number(icon("edit-outline").size(12.0).into_any_element(), cx)
                })
                .child(field)
        } else {
            div()
                .id("question-custom")
                .flex()
                .min_h(px(64.0))
                .flex_none()
                .mx(px(12.0))
                .px(px(12.0))
                .py(px(8.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(if focused {
                    p.alias_state_business_primary
                } else {
                    p.alias_border_l4
                })
                .rounded(px(radius::LG))
                .bg(p.alias_bg_module_platform)
                .child(field)
        };

        let title_expanded = row.expanded.contains(&Copy::Question);
        let title_width = width - bar - 48.0;
        let title_long = line_count(
            &question.question,
            title_size,
            FontWeight::MEDIUM,
            title_width,
            window,
            cx,
        ) > 3;
        let text = SharedString::from(question.question.clone());
        let scrolled = row.body.handle.clone();
        let submit_id = id.clone();
        let body = div()
            .id("question-body")
            .flex()
            .flex_col()
            .flex_auto()
            .min_h_0()
            .pr(px(bar))
            .overflow_hidden()
            .track_scroll(&row.body.handle)
            .on_scroll_wheel(move |event, window, cx| {
                wheel::scroll("question-body", &scrolled, event, window, cx);
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .mt(px(5.0))
                    .mx(px(24.0))
                    .w(px(title_width))
                    .text_size(px(title_size))
                    .line_height(px(title_line))
                    .font_weight(FontWeight::MEDIUM)
                    .when(title_expanded, |title| title.pb(px(24.0)))
                    .child(if title_long && !title_expanded {
                        clipped(text, 2, title_line, surface, None)
                    } else {
                        div().child(text)
                    })
                    .when(title_long, |title| {
                        title.child(
                            self.copy_toggle(row, Copy::Question, cx)
                                .right(px(-4.0))
                                .bottom(px(-1.0)),
                        )
                    }),
            )
            .when_some(question.detail.clone(), |body, detail| {
                body.child(
                    div()
                        .flex_none()
                        .mx(px(24.0))
                        .w(px(title_width))
                        .mb(px(8.0))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .child(super::md::render(
                            &SharedString::from(detail),
                            "question-detail",
                            &Default::default(),
                            cx,
                        )),
                )
            })
            .child(
                div()
                    .track_focus(&row.options)
                    .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, window, cx| {
                        let Some(row) = hero.question_mut(&submit_id) else {
                            return;
                        };
                        if event.keystroke.key == "enter"
                            && row.busy.is_none()
                            && row.options.is_focused(window)
                        {
                            hero.submit_question(submit_id.clone(), cx);
                            cx.stop_propagation();
                        }
                    }))
                    .flex()
                    .flex_none()
                    .flex_col()
                    .gap(px(1.0))
                    .mt(px(8.0))
                    .px(px(side))
                    .py(px(4.0))
                    .children(options)
                    .child(custom),
            );

        let feedback = row.feedback.clone().map(|feedback| match feedback {
            Feedback::Key(key) => cx.t(NS, key),
            Feedback::Text(text) => text,
        });
        let total = row.questions.len();
        let index = row.index;
        let note = div()
            .min_h(px(16.0))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(p.alias_state_error_primary);
        // Beside the buttons there is no room for it on a phone.
        let (above, beside) = if narrow {
            (feedback.map(|text| note.w_full().px(px(4.0)).child(text)), None)
        } else {
            (None, Some(note.flex_1().text_right().children(feedback)))
        };
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(if narrow { 8.0 } else { 12.0 }))
            .flex_none()
            .mt(px(12.0))
            .children(above)
            .map(|footer| {
                if narrow {
                    footer.flex_wrap().px(px(10.0))
                } else {
                    footer.pl(px(19.0)).pr(px(24.0))
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .child(
                        icon_button(
                            "question-prev",
                            "chevron-left-outline",
                            14.0,
                            index == 0 || busy,
                            cx,
                        )
                        .when(index > 0 && !busy, |button| {
                            let id = id.clone();
                            button.on_click(cx.listener(move |hero, _, _, cx| {
                                if let Some(row) = hero.question_mut(&id) {
                                    row.feedback = None;
                                }
                                hero.goto_question(&id, index - 1, cx);
                            }))
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(2.0))
                            .px(px(4.0))
                            .text_size(px(14.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_secondary)
                            .whitespace_nowrap()
                            .child((index + 1).to_string())
                            .child("/")
                            .child(total.to_string()),
                    )
                    .child(
                        icon_button(
                            "question-next",
                            "chevron-right-outline",
                            14.0,
                            last || busy,
                            cx,
                        )
                        .when(!last && !busy, |button| {
                            let id = id.clone();
                            button.on_click(cx.listener(move |hero, _, _, cx| {
                                if let Some(row) = hero.question_mut(&id) {
                                    row.feedback = None;
                                }
                                hero.goto_question(&id, index + 1, cx);
                            }))
                        }),
                    ),
            )
            .children(beside)
            .child({
                let answered = draft.answered();
                let next_label = if row.busy == Some(Busy::Answer) {
                    cx.t(ns::COMMON, "submitting")
                } else if last {
                    cx.t(ns::COMMON, "submit")
                } else {
                    cx.t(NS, "action.next")
                };
                let skip_id = id.clone();
                let next_id = id.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 8.0 } else { 12.0 }))
                    .flex_none()
                    .child(
                        button(
                            "question-skip",
                            cx.t(NS, "action.skip"),
                            ButtonVariant::Outline,
                            busy,
                            cx,
                        )
                        .when(!busy, |button| {
                            button.on_click(cx.listener(move |hero, _, _, cx| {
                                hero.skip_question(skip_id.clone(), cx)
                            }))
                        }),
                    )
                    .child(
                        button(
                            "question-next-action",
                            next_label,
                            ButtonVariant::Primary,
                            busy || !answered,
                            cx,
                        )
                        .when(!busy && answered, |button| {
                            button.on_click(cx.listener(move |hero, _, _, cx| {
                                hero.continue_question(next_id.clone(), cx)
                            }))
                        }),
                    )
            });

        let body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_auto()
            .min_h_0()
            .child(body)
            .child(
                row.body
                    .bar
                    .always(
                        &row.body.handle,
                        theme.scrollbar_thumb(Elevation::L2, false),
                        theme.scrollbar_thumb(Elevation::L2, true),
                    )
                    .right_0(),
            )
            // The rows are narrower while the bar shows; lay them out again
            // when that changes.
            .child({
                let handle = row.body.handle.clone();
                gpui::canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        if (handle.max_offset().height > px(0.5)) != scrolls {
                            window.request_frame_here();
                        }
                    },
                )
                .absolute()
                .size_0()
            });
        card.child(body).child(footer)
    }

    /// The button that opens or closes long copy. The caller places it.
    fn copy_toggle(
        &self,
        row: &PendingQuestion,
        copy: Copy,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let expanded = row.expanded.contains(&copy);
        let id = row.row_id.clone();
        let key = SharedString::from(match copy {
            Copy::Question => "question-copy".to_owned(),
            Copy::Option(ix) => format!("question-copy-{ix}"),
        });
        let label = cx.t(
            NS,
            if expanded {
                "text.collapse"
            } else {
                "text.expand"
            },
        );
        glyph_button(
            key.clone(),
            dsh_ui_prelude::icons::disclosure("chevron", expanded, 14.0),
            false,
            cx,
        )
        .absolute()
        .on_click(cx.listener(move |hero, _, _, cx| {
            cx.stop_propagation();
            hero.toggle_copy(&id, copy, cx);
        }))
        .child(hint(key, label, Side::Top).live())
    }

    fn plan_review_card(
        &self,
        row: &PendingQuestion,
        review: &PlanReview,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_panel(p.alias_border_l2);
        let busy = row.busy.is_some();
        let title = markdown_plain_text(&review.plan, "first-line");
        let description = markdown_plain_text(&review.plan, "first-paragraph");
        let description = (description != title).then_some(description);
        let feedback = row.feedback.clone().map(|feedback| match feedback {
            Feedback::Key(key) => cx.t(NS, key),
            Feedback::Text(text) => text,
        });
        let discuss_id = row.row_id.clone();
        let approve_id = row.row_id.clone();
        let review_id = review.id.clone();
        let full_plan: SharedString = review.plan.clone().into();
        let approve_label = review.approve.label.clone();
        let action_bounds = |approve| {
            gpui::canvas(
                |_, _, _| (),
                move |bounds, (), _, _| crate::diagnostics::plan_review_bounds(approve, bounds),
            )
            .absolute()
            .inset_0()
        };
        div()
            .id("plan-review-card")
            .flex()
            .flex_col()
            .w_full()
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(p.specific_input_major)
            .shadow(shadow)
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .bg(p.alias_state_warn_tertiary)
                    .text_color(p.alias_state_warn_primary)
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .child(state_dot(
                        if busy {
                            StateDotState::Ongoing
                        } else {
                            StateDotState::Warning
                        },
                        None,
                        StateDotAppearance::Dot,
                        super::motion::reduced(),
                        "plan-review-dot",
                        cx,
                    ))
                    .child(cx.t(NS, "plan.header"))
                    .child(
                        div()
                            .id("plan-view-full")
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_color(p.alias_label_secondary)
                            .hover(move |link| link.text_color(p.alias_label_primary))
                            .cursor_pointer()
                            .on_click(cx.listener(move |hero, _, window, cx| {
                                hero.open_plan_tab(full_plan.clone(), window, cx);
                            }))
                            .child(cx.t("plan", "preview.full"))
                            .child(icon("chevron-right-outline").size(14.0)),
                    ),
            )
            .child(
                div()
                    .min_w_0()
                    .pt(px(14.0))
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .line_height(px(22.0))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title),
                    )
                    .when_some(description, |summary, description| {
                        summary.child(
                            div()
                                .mt(px(8.0))
                                .text_size(px(14.0))
                                .line_height(px(24.0))
                                .text_color(p.alias_label_secondary)
                                .line_clamp(2)
                                .child(description),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .gap(px(12.0))
                    .pt(px(8.0))
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(
                        div()
                            .min_h(px(16.0))
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(p.alias_state_error_primary)
                            .children(feedback),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_none()
                            .gap(px(8.0))
                            .child(
                                button_frame("plan-review-discuss", ButtonVariant::Outline, busy, cx)
                                    .relative()
                                    .child(action_bounds(false))
                                    .gap(px(6.0))
                                    .child(icon("edit-outline").size(14.0))
                                    .child(cx.t(NS, "plan.discuss"))
                                .when(!busy, |button| {
                                    button.on_click(cx.listener(move |hero, _, _, cx| {
                                        hero.settle_question(
                                            discuss_id.clone(),
                                            Err("ASK_CANCELLED"),
                                            cx,
                                        )
                                    }))
                                }),
                            )
                            .child(
                                button(
                                    "plan-review-approve",
                                    cx.t(NS, "plan.approve"),
                                    ButtonVariant::Primary,
                                    busy,
                                    cx,
                                )
                                .relative()
                                .child(action_bounds(true))
                                .when(!busy, |button| {
                                    button.on_click(cx.listener(move |hero, _, _, cx| {
                                        let answer = serde_json::json!({
                                            "answers": [{ "id": review_id, "selected": [approve_label] }],
                                        });
                                        hero.settle_question(approve_id.clone(), Ok(answer), cx)
                                    }))
                                }),
                            ),
                    ),
            )
    }
}

/// Lines `text` takes at `width`.
fn line_count(
    text: &str,
    size: f32,
    weight: FontWeight,
    width: f32,
    window: &Window,
    cx: &App,
) -> usize {
    let style = TextStyle {
        font_family: cx.theme().typography.text_family.clone(),
        font_weight: weight,
        ..TextStyle::default()
    };
    window
        .text_system()
        .shape_text(
            SharedString::from(text.to_owned()),
            px(size),
            &[style.to_run(text.len())],
            Some(px(width)),
            None,
        )
        .map_or(1, |lines| {
            lines
                .iter()
                .map(|line| line.wrap_boundaries().len() + 1)
                .sum()
        })
}

/// The first `lines` lines of `text`, fading out before the expand button.
/// `surface` is the opaque color behind the text; `hover` names the group
/// that changes it and the color it changes to.
fn clipped(
    text: SharedString,
    lines: usize,
    line_height: f32,
    surface: Hsla,
    hover: Option<(SharedString, Hsla)>,
) -> gpui::Div {
    let fade = |color: Hsla| {
        gpui::linear_gradient(
            90.0,
            gpui::linear_color_stop(color.opacity(0.0), 0.0),
            gpui::linear_color_stop(color, 1.0),
        )
    };
    let cover = |div: gpui::Div, rest: gpui::Background, hovered: Option<gpui::Background>| {
        div.h_full().w(px(28.0)).bg(rest).when_some(
            hover.as_ref().zip(hovered),
            |div, ((group, _), hovered)| {
                div.group_hover(group.clone(), move |style| style.bg(hovered))
            },
        )
    };
    let over = hover.as_ref().map(|(_, color)| *color);
    div()
        .relative()
        .h(px(lines as f32 * line_height))
        .overflow_hidden()
        .child(text)
        .child(
            div()
                .absolute()
                .right_0()
                .bottom_0()
                .h(px(line_height))
                .flex()
                .child(cover(div(), fade(surface), over.map(fade)))
                .child(cover(div(), surface.into(), over.map(Into::into))),
        )
}

/// Oracle `.number` indicator seat: 20px radius-xs chip.
fn number(content: AnyElement, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .mt(px(2.0))
        .rounded(px(radius::XS))
        .bg(p.alias_bg_module_platform)
        .text_color(p.alias_label_secondary)
        .text_size(px(12.0))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .child(content)
        .into_any_element()
}

/// Oracle multi-select `.checkbox`: a 14px box centered in a 20px seat.
fn checkbox(checked: bool, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .mt(px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(14.0))
                .rounded(px(radius::XS))
                .border(dsh_ui_prelude::components::hairline())
                .map(|box_| {
                    if checked {
                        box_.border_color(p.alias_label_primary)
                            .bg(p.alias_label_primary)
                            .text_color(p.alias_label_primary_foreground)
                            .child(icon("check-outline").size(12.0))
                    } else {
                        box_.border_color(p.alias_border_l4)
                    }
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use serde_json::json;

    // No ready frame, timer or transport: a stale submission must not even
    // reach the disconnected-channel fallback that annotates the card.
    fn deliver(
        hero: &mut Hero,
        session: &str,
        event: &str,
        window: &mut Window,
        cx: &mut Context<Hero>,
    ) -> String {
        hero.receive_question(
            RemoteEventInvocation {
                event: "user-questions/request".into(),
                event_id: event.into(),
                agent_id: session.into(),
                request: json!({"questions": [{
                    "id": "cua-app-access", "question": "Allow example?",
                    "intent": {"kind":"approval", "approve":"Yes", "reject":"No",
                        "remember":{"approve":"Always", "reject":"Never"}}
                }]}),
            },
            window,
            cx,
        );
        hero.questions.latest(session).unwrap().row_id.clone()
    }

    #[gpui::test]
    fn only_the_latest_visible_question_can_change_or_submit_a_choice(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("a".into());
            let old = deliver(hero, "a", "old", window, cx);
            let other = deliver(hero, "b", "other", window, cx);
            assert!(hero.question_choice_current(&old, false));
            assert!(!hero.question_choice_current(&other, false));
            let top = deliver(hero, "a", "top", window, cx);
            assert!(!hero.question_choice_current(&old, false));
            hero.remember_question(&old, true, cx);
            hero.settle_question(old.clone(), Ok(Value::Null), cx);
            let hidden = hero.question_mut(&old).unwrap();
            assert!(!hidden.remembered && hidden.busy.is_none() && hidden.feedback.is_none());
            hero.question_mut(&top).unwrap().busy = Some(Busy::Answer);
            assert!(!hero.question_choice_current(&top, false));
            assert!(!hero.question_choice_current(&old, false));
            hero.question_mut(&top).unwrap().busy = None;
            hero.remember_question(&top, true, cx);
            assert!(!hero.question_choice_current(&top, false));
            assert!(hero.question_choice_current(&top, true));

            hero.pages.active = Some(crate::app::pages::Panel::Plugins);
            assert!(!hero.question_choice_current(&top, true));
            hero.remember_question(&top, false, cx);
            hero.pages.active = None;
            hero.turn.session = Some("b".into());
            assert!(!hero.question_choice_current(&top, true));
            assert!(hero.question_choice_current(&other, false));
            hero.receive_remote_event(&json!({"type":"waterfall", "event":"approval/request",
                "eventId":"overlay", "agentId":"a", "request":{"toolName":"example"}}), window, cx);
            assert!(hero.question_choice_current(&other, false));
            hero.turn.session = Some("a".into());
            assert!(!hero.question_choice_current(&top, true));
            hero.receive_remote_event(&json!({"type":"cancel","eventId":"overlay"}), window, cx);
            assert!(hero.question_choice_current(&top, true));

            // The wire id can be delivered again with a new subject or labels.
            let replacement = deliver(hero, "a", "top", window, cx);
            assert_ne!(replacement, top);
            assert!(!hero.question_choice_current(&top, false));
            assert!(hero.question_choice_current(&replacement, false));
            hero.questions.cancel("top");
            assert!(!hero.question_choice_current(&replacement, false));
            assert!(hero.question_choice_current(&old, false));
            hero.turn.session = None;
            assert!(!hero.question_choice_current(&old, false));
            hero.questions.clear();
        });
    }
}
