//! Tool approval prompts from the Host `$events` waterfall, presented as the
//! oracle `ApprovalCard` above the composer and answered through
//! `$events/result`.

use dsh_client_ui_core::interaction::{
    ApprovalDecision, MAX_PENDING_INTERACTIONS, RemoteEventDownlink, localized_text,
    parse_approval_request, parse_remote_event_downlink, remote_event_result_args,
};
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::metrics::{composer as cm, radius};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    BoxShadow, Context, FocusHandle, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    point, prelude::*, px,
};
use serde_json::{Value, json};

use super::Hero;
use super::cards::{ButtonVariant, button};
use crate::transport;

pub(super) struct PendingApproval {
    event_id: String,
    agent_id: String,
    call_id: Option<String>,
    text: SharedString,
    answered: bool,
}

#[derive(Default)]
pub(super) struct Approvals {
    client_id: Option<String>,
    pending: Vec<PendingApproval>,
    /// The card's focus; Enter and Escape answer only while it holds focus,
    /// as the oracle's keydown checks `currentTarget.contains(activeElement)`.
    focus: Option<FocusHandle>,
}

impl Approvals {
    /// Whether any approval question waits for an answer.
    #[cfg(target_os = "macos")]
    pub(super) fn waiting(&self) -> bool {
        self.pending.iter().any(|row| !row.answered)
    }
}

impl Hero {
    /// Fold one `$events` frame. Returns whether the stream just became ready.
    pub(super) fn receive_remote_event(
        &mut self,
        value: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match parse_remote_event_downlink(value) {
            Ok(RemoteEventDownlink::Ready { client_id }) => {
                self.approvals.client_id = Some(client_id);
                self.approvals.pending.clear();
                self.questions.clear();
                true
            }
            Ok(RemoteEventDownlink::Waterfall(invocation))
                if invocation.event == "user-questions/request" =>
            {
                self.receive_question(invocation, window, cx);
                false
            }
            Ok(RemoteEventDownlink::Waterfall(invocation))
                if invocation.event == "approval/request" =>
            {
                let Some(request) = parse_approval_request(&invocation.request) else {
                    return false;
                };
                let text = request
                    .display_reason
                    .as_ref()
                    .and_then(|reason| {
                        let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
                        localized_text(reason, locale.code())
                    })
                    .or(request.reason.clone())
                    .map(SharedString::from)
                    .unwrap_or_else(|| {
                        cx.t_with(
                            "approval",
                            "escalation",
                            &[("toolName", &request.tool_name)],
                        )
                    });
                self.approvals
                    .pending
                    .retain(|row| row.event_id != invocation.event_id);
                if self.approvals.pending.len() >= MAX_PENDING_INTERACTIONS {
                    self.approvals.pending.remove(0);
                }
                self.approvals.focus.get_or_insert_with(|| cx.focus_handle());
                self.approvals.pending.push(PendingApproval {
                    event_id: invocation.event_id,
                    agent_id: invocation.agent_id,
                    call_id: request.call_id,
                    text,
                    answered: false,
                });
                cx.notify();
                false
            }
            Ok(RemoteEventDownlink::Cancel { event_id }) => {
                self.approvals
                    .pending
                    .retain(|row| row.event_id != event_id);
                self.questions.cancel(&event_id);
                cx.notify();
                false
            }
            _ => false,
        }
    }

    pub(super) fn approval_pending(&self) -> bool {
        self.approvals.pending.iter().any(|row| !row.answered)
    }

    pub(super) fn approval_pending_for(&self, session: &str) -> bool {
        self.approvals.pending.iter().any(|row| row.agent_id == session && !row.answered)
    }

    /// Even after an answer is sent, the card owns the composer until the
    /// Host acknowledges it. Keep this predicate aligned with `approval_card`.
    pub(super) fn approval_card_present_for(&self, session: &str) -> bool {
        self.approvals.pending.iter().any(|row| row.agent_id == session)
    }

    /// Answer the shown approval from the approval-card keys: Enter allows
    /// once, Escape rejects. Returns whether one was answered.
    pub(super) fn answer_first_approval(
        &mut self,
        allow: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let session = self.turn.session.as_deref();
        let Some(event_id) = self
            .approvals
            .pending
            .iter()
            .find(|row| Some(row.agent_id.as_str()) == session && !row.answered)
            .map(|row| row.event_id.clone())
        else {
            return false;
        };
        let decision = if allow {
            ApprovalDecision::AllowedOnce
        } else {
            ApprovalDecision::Rejected
        };
        self.answer_approval(event_id, decision, window, cx);
        true
    }

    /// The `$events` client identity once the stream is ready.
    pub(super) fn approvals_client_id(&self) -> Option<String> {
        self.approvals.client_id.clone()
    }

    fn answer_approval(
        &mut self,
        event_id: String,
        decision: ApprovalDecision,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(client_id) = self.approvals.client_id.clone() else {
            return;
        };
        let Some(row) = self
            .approvals
            .pending
            .iter_mut()
            .find(|row| row.event_id == event_id && !row.answered)
        else {
            return;
        };
        row.answered = true;
        cx.notify();
        let args = remote_event_result_args(&client_id, &event_id, json!(decision.wire_value()));
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call("$events/result", args).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(_) => this
                        .approvals
                        .pending
                        .retain(|row| row.event_id != event_id),
                    Err(error) => {
                        log::warn!("{error}");
                        if let Some(row) = this
                            .approvals
                            .pending
                            .iter_mut()
                            .find(|row| row.event_id == event_id)
                        {
                            row.answered = false;
                        }
                    }
                }
                this.publish_sessions(window, cx);
            });
        })
        .detach();
    }

    /// The oracle `ApprovalCard` for the current Session's oldest prompt.
    pub(super) fn approval_card(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        crate::diagnostics::set_pending_approvals(
            self.approvals
                .pending
                .iter()
                .filter(|row| !row.answered)
                .count(),
        );
        let session = self.turn.session.as_deref()?;
        let row = self
            .approvals
            .pending
            .iter()
            .find(|row| row.agent_id == session)?;
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let command = row
            .call_id
            .as_deref()
            .and_then(|call| self.turn.command_of(call));
        let reject_id = row.event_id.clone();
        let allow_id = row.event_id.clone();
        let answered = row.answered;
        // A side chat narrows the composer clearance to 8px and lets the card
        // take its column less 32px, up to 880px.
        let column = self.column_width(window);
        let (clearance, content_width) = if self.embedded() {
            let inner = column - super::composer::SCROLL_GUTTER - 2.0 * (8.0 + 16.0);
            (8.0, (inner - 32.0).clamp(0.0, 880.0))
        } else {
            (
                self.seat_clearance().0,
                dsh_ui_prelude::metrics::conversation::chat_content_width(column),
            )
        };
        // An explicit width, so that the card's height is measured with the
        // text wrapped as it is drawn.
        let (side, gutter) = self.seat_clearance();
        let seat = (self.card_width(window) + 2.0 * side).min(column - gutter);
        let card_width = content_width
            .min(seat - 2.0 * (clearance + 16.0))
            .max(0.0);
        let shadow = vec![
            BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.02),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(12.0),
                spread_radius: px(0.0),
            },
            BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.04),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
            },
        ];
        let reject = button(
            "approval-reject",
            cx.t("approval", "reject"),
            ButtonVariant::DangerOutline,
            answered,
            cx,
        )
        .on_hover(super::steps::track_hover("approval-reject"))
        .when(
            !answered && super::steps::hot("approval-reject"),
            |button| button.text_color(p.alias_state_error_primary),
        )
        .when(!answered, |button| {
            button.on_click(cx.listener(move |hero, _, window, cx| {
                hero.answer_approval(reject_id.clone(), ApprovalDecision::Rejected, window, cx)
            }))
        });
        let allow = button(
            "approval-allow",
            cx.t("approval", "allowOnce"),
            ButtonVariant::Primary,
            answered,
            cx,
        )
        .when(!answered, |button| {
            button.on_click(cx.listener(move |hero, _, window, cx| {
                hero.answer_approval(allow_id.clone(), ApprovalDecision::AllowedOnce, window, cx)
            }))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(8.0))
                .pb(px(12.0))
                .px(px(clearance + 16.0))
                .child(
                    div()
                        .id("approval-card")
                        .when_some(self.approvals.focus.clone(), |card, focus| {
                            card.track_focus(&focus)
                                .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
                                    focus.focus(window)
                                })
                                .on_key_down(cx.listener(
                                    |hero, event: &gpui::KeyDownEvent, window, cx| {
                                        let keystroke = &event.keystroke;
                                        let allow = match keystroke.key.as_str() {
                                            "enter" => true,
                                            "escape" => false,
                                            _ => return,
                                        };
                                        let m = keystroke.modifiers;
                                        if event.is_held
                                            || m.control
                                            || m.platform
                                            || m.alt
                                            || m.shift
                                        {
                                            return;
                                        }
                                        cx.stop_propagation();
                                        hero.stop_press = None;
                                        hero.answer_first_approval(allow, window, cx);
                                    },
                                ))
                        })
                        .flex()
                        .flex_col()
                        .w(px(card_width))
                        .overflow_hidden()
                        .border_1()
                        .border_color(p.alias_state_warn_secondary)
                        .rounded(px(radius::XL))
                        .bg(p.specific_input_major)
                        .shadow(shadow)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(16.0))
                                .py(px(10.0))
                                .bg(p.alias_state_warn_tertiary)
                                .text_size(px(13.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_state_warn_primary)
                                .child(state_dot(
                                    if answered {
                                        StateDotState::Ongoing
                                    } else {
                                        StateDotState::Warning
                                    },
                                    None,
                                    StateDotAppearance::Dot,
                                    super::motion::reduced(),
                                    "approval-dot",
                                    cx,
                                ))
                                .child(cx.t("approval", "waiting")),
                        )
                        .child(super::tool_cards::capped(
                            format!("approval-{}", row.event_id),
                            cm::TEXT_MAX_HEIGHT,
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .px(px(16.0))
                                .pt(px(12.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .line_height(px(24.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.alias_label_primary)
                                        .child(row.text.clone()),
                                )
                                .when_some(command, |body, command| {
                                    body.child(
                                        div()
                                            .font_family(code)
                                            .text_size(px(13.0))
                                            .line_height(px(20.0))
                                            .text_color(p.alias_label_tertiary)
                                            .child(break_anywhere(&command)),
                                    )
                                }),
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .px(px(16.0))
                                .py(px(14.0))
                                .child(reject)
                                .child(allow),
                        ),
                ),
        )
    }
}

/// `word-break: break-all`: lines fill up and break between any characters.
fn break_anywhere(text: &str) -> SharedString {
    let mut out = String::with_capacity(text.len() * 4);
    for c in text.chars() {
        out.push(c);
        out.push('\u{200B}');
    }
    out.into()
}
