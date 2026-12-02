//! Composer takeover cards for `user-questions/request` waterfalls: the oracle
//! `QuestionComposer` flow and its `PlanReviewPanel`, answered through
//! `$events/result`, plus the shared oracle `Button` geometry.

use dsh_client_ui_core::interaction::{
    MAX_PENDING_INTERACTIONS, PlanReview, QuestionDraftAnswer, QuestionItem, RemoteEventInvocation,
    choose_option, edit_custom, initial_question_drafts, markdown_plain_text, parse_question_items,
    parse_recommended_label, plan_review_of, question_answer_value, remote_event_rejection_args,
    remote_event_result_args, skip_draft,
};
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::metrics::{composer as cm, radius};
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString,
    Stateful, Styled, Subscription, Window, div, prelude::*, px,
};
use serde_json::Value;

use super::Hero;
use crate::transport;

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
            if disabled {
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
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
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
        .child(icon(glyph).size(size))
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
    event_id: String,
    agent_id: String,
    questions: Vec<QuestionItem>,
    review: Option<PlanReview>,
    drafts: Vec<QuestionDraftAnswer>,
    index: usize,
    minimized: bool,
    review_opened: bool,
    busy: Option<Busy>,
    feedback: Option<Feedback>,
    /// Free-text answer field for the shown question.
    input: Entity<ComposerInput>,
    _input_events: Subscription,
    window: gpui::AsyncWindowContext,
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

    pub(super) fn pending_review(&self, session: &str) -> Option<bool> {
        self.pending
            .iter()
            .rev()
            .find(|row| row.agent_id == session)
            .map(|row| row.review.is_some())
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
        let input = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(""), cx.t(NS, "custom.placeholder"), cx);
            input.use_accent_caret();
            input.set_can_submit(|draft| !draft.text().trim().is_empty());
            input
        });
        let subscribed = event_id.clone();
        let input_events = cx.subscribe(&input, move |hero, input, event, cx| {
            let text = input.read(cx).draft().text().to_owned();
            hero.question_input(
                &subscribed,
                text,
                matches!(event, ComposerInputEvent::Submit { .. }),
                cx,
            );
        });
        let review_opened = self
            .question_mut(&event_id)
            .is_some_and(|row| row.review_opened);
        self.questions.cancel(&event_id);
        if self.questions.pending.len() >= MAX_PENDING_INTERACTIONS {
            self.questions.pending.remove(0);
        }
        self.questions.pending.push(PendingQuestion {
            event_id,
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
            _input_events: input_events,
            window: window.to_async(cx),
        });
        cx.notify();
    }

    fn question_mut(&mut self, event_id: &str) -> Option<&mut PendingQuestion> {
        self.questions
            .pending
            .iter_mut()
            .find(|row| row.event_id == event_id)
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

    fn question_input(
        &mut self,
        event_id: &str,
        text: String,
        submit: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.question_mut(event_id) else {
            return;
        };
        if row.busy.is_none() {
            let index = row.index;
            if row.drafts[index].custom != text {
                edit_custom(&row.questions[index], &mut row.drafts[index], text);
                row.feedback = None;
            }
        }
        if submit {
            self.continue_question(event_id.to_owned(), cx);
        }
        cx.notify();
    }

    /// Show question `index`, carrying its custom draft into the field.
    fn goto_question(&mut self, event_id: &str, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(event_id) else {
            return;
        };
        if index >= row.questions.len() {
            return;
        }
        let changed = row.index != index;
        row.index = index;
        if changed {
            let custom = row.drafts[index].custom.clone();
            row.input
                .update(cx, |input, cx| input.set_draft(Draft::new(&custom), cx));
        }
        cx.notify();
    }

    fn choose_question_option(&mut self, event_id: String, label: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&event_id) else {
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
            self.goto_question(&event_id, index + 1, cx);
        }
        cx.notify();
    }

    fn skip_question(&mut self, event_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&event_id) else {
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
            self.goto_question(&event_id, index + 1, cx);
        } else {
            self.submit_question(event_id, cx);
        }
        cx.notify();
    }

    fn continue_question(&mut self, event_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&event_id) else {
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
            self.goto_question(&event_id, index + 1, cx);
            return;
        }
        self.submit_question(event_id, cx);
    }

    fn submit_question(&mut self, event_id: String, cx: &mut Context<Self>) {
        let Some(row) = self.question_mut(&event_id) else {
            return;
        };
        match question_answer_value(&row.questions, &row.drafts) {
            Ok(answer) => self.settle_question(event_id, Ok(answer), cx),
            Err(missing) => {
                row.feedback = Some(Feedback::Key("error.incomplete"));
                self.goto_question(&event_id, missing, cx);
            }
        }
    }

    /// Send the batch answer, or `Err(code)` to reject the waterfall.
    fn settle_question(
        &mut self,
        event_id: String,
        outcome: Result<Value, &'static str>,
        cx: &mut Context<Self>,
    ) {
        let Some(client_id) = self.approvals_client_id() else {
            if let Some(row) = self.question_mut(&event_id) {
                row.feedback = Some(Feedback::Key("error.unavailable"));
            }
            cx.notify();
            return;
        };
        let Some(row) = self.question_mut(&event_id) else {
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
            Ok(answer) => remote_event_result_args(&client_id, &event_id, answer),
            Err(code) => remote_event_rejection_args(
                &client_id,
                &event_id,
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
                        Ok(_) => hero.questions.cancel(&event_id),
                        Err(error) => {
                            log::warn!("$events/result: {error}");
                            if let Some(row) = hero.question_mut(&event_id) {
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
        if let Some(card) = self.approval_card(window, cx) {
            return Some(card.into_any_element());
        }
        let session = self.turn.session.as_deref()?;
        let row = self
            .questions
            .pending
            .iter()
            .rev()
            .find(|row| row.agent_id == session)?;
        let card = match &row.review {
            Some(review) => self.plan_review_card(row, review, cx).into_any_element(),
            None => self.question_card(row, window, cx).into_any_element(),
        };
        Some(
            div()
                .flex()
                .justify_center()
                .pt(px(6.0))
                .pb(px(10.0))
                .px(px(cm::SIDE_CLEARANCE + 16.0))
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
        let id = row.event_id.clone();
        let max_height = (f32::from(window.viewport_size().height) * 0.6).min(520.0);

        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .flex_none()
            .pt(px(20.0))
            .pr(px(20.0))
            .pl(px(24.0))
            .when(row.minimized, |header| header.pb(px(14.0)))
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
                                    .text_size(px(16.0))
                                    .line_height(px(22.0))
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
                    .ml_auto()
                    .child(
                        icon_button(
                            "question-minimize",
                            if row.minimized {
                                "chevron-up-outline"
                            } else {
                                "chevron-down-outline"
                            },
                            18.0,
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
                dsh_ui_prelude::metrics::conversation::chat_content_width(super::column_width(
                    window,
                )),
            ))
            .when(!row.minimized, |card| {
                card.max_h(px(max_height)).pb(px(10.0))
            })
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
        let options = question.options.iter().enumerate().map(|(ix, option)| {
            let selected = draft.selected.contains(&option.label);
            let (label, recommended) = parse_recommended_label(&option.label);
            let value = option.label.clone();
            let id = id.clone();
            div()
                .id(("question-option", ix))
                .flex()
                .items_start()
                .gap(px(8.0))
                .w_full()
                .min_h(px(40.0))
                .flex_none()
                .pt(px(8.0))
                .pb(px(8.0))
                .pl(px(8.0))
                .pr(px(12.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(gpui::transparent_black())
                .rounded(px(radius::MD))
                .when(selected && !multi, |row| {
                    row.bg(p.alias_interactive_bg_hover)
                        .border_color(p.alias_border_l2)
                })
                .when(!busy, |row| {
                    row.cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |hero, _, _, cx| {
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
                    div()
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap_x(px(6.0))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_baseline()
                                .max_w_full()
                                .gap_x(px(6.0))
                                .gap_y(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(24.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(label),
                                )
                                .when(recommended, |line| {
                                    line.child(
                                        div()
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
                        .when_some(
                            option
                                .description
                                .clone()
                                .filter(|text| !text.trim().is_empty()),
                            |copy, description| {
                                copy.child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(13.0))
                                        .line_height(px(20.0))
                                        .text_color(p.alias_label_tertiary)
                                        .line_clamp(2)
                                        .child(description),
                                )
                            },
                        ),
                )
        });

        let has_options = !question.options.is_empty();
        let custom_active = !draft.custom.is_empty();
        let field = div()
            .flex_1()
            .min_w_0()
            .text_size(px(14.0))
            .line_height(px(24.0))
            .max_h(px(144.0))
            .child(row.input.clone());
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
                .pl(px(8.0))
                .pr(px(12.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(gpui::transparent_black())
                .rounded(px(radius::MD))
                .when(custom_active && !yielded, |row| {
                    row.bg(p.alias_interactive_bg_hover)
                        .border_color(p.alias_border_l2)
                })
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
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
                .border_color(p.alias_border_l4)
                .rounded(px(radius::LG))
                .bg(p.alias_bg_module_platform)
                .child(field)
        };

        let body = div()
            .id("question-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex_none()
                    .mt(px(5.0))
                    .mx(px(24.0))
                    .text_size(px(16.0))
                    .line_height(px(22.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(question.question.clone()),
            )
            .when_some(question.detail.clone(), |body, detail| {
                body.child(
                    div()
                        .flex_none()
                        .mx(px(24.0))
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
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .mt(px(8.0))
                    .px(px(12.0))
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
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .flex_none()
            .mt(px(12.0))
            .pl(px(19.0))
            .pr(px(24.0))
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
                            16.0,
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
                            .px(px(4.0))
                            .text_size(px(14.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_secondary)
                            .whitespace_nowrap()
                            .child(format!("{} / {}", index + 1, total)),
                    )
                    .child(
                        icon_button(
                            "question-next",
                            "chevron-right-outline",
                            16.0,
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
            .child(
                div()
                    .flex_1()
                    .min_h(px(16.0))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_state_error_primary)
                    .text_right()
                    .children(feedback),
            )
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
                    .gap(px(12.0))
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

        card.child(body).child(footer)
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
        let discuss_id = row.event_id.clone();
        let approve_id = row.event_id.clone();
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
                        true,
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
