//! Tool approval prompts from the Host `$events` waterfall, presented as the
//! oracle `ApprovalCard` above the composer and answered through
//! `$events/result`.

use dsh_client_ui_core::interaction::{
    ApprovalDecision, MAX_PENDING_INTERACTIONS, RemoteEventDownlink, localized_text,
    parse_approval_request, parse_remote_event_downlink, remote_event_result_args,
};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*,
    px,
};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

pub(super) struct PendingApproval {
    event_id: String,
    agent_id: String,
    tool_name: String,
    call_id: Option<String>,
    text: SharedString,
    answered: bool,
}

#[derive(Default)]
pub(super) struct Approvals {
    client_id: Option<String>,
    pending: Vec<PendingApproval>,
}

impl Hero {
    /// Fold one `$events` frame. Returns whether the stream just became ready.
    pub(super) fn receive_remote_event(&mut self, value: &Value, cx: &mut Context<Self>) -> bool {
        match parse_remote_event_downlink(value) {
            Ok(RemoteEventDownlink::Ready { client_id }) => {
                self.approvals.client_id = Some(client_id);
                self.approvals.pending.clear();
                true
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
                    .and_then(|reason| localized_text(reason, "en"))
                    .or(request.reason.clone())
                    .unwrap_or_else(|| request.tool_name.clone());
                self.approvals
                    .pending
                    .retain(|row| row.event_id != invocation.event_id);
                if self.approvals.pending.len() >= MAX_PENDING_INTERACTIONS {
                    self.approvals.pending.remove(0);
                }
                self.approvals.pending.push(PendingApproval {
                    event_id: invocation.event_id,
                    agent_id: invocation.agent_id,
                    tool_name: request.tool_name,
                    call_id: request.call_id,
                    text: text.into(),
                    answered: false,
                });
                cx.notify();
                false
            }
            Ok(RemoteEventDownlink::Cancel { event_id }) => {
                self.approvals
                    .pending
                    .retain(|row| row.event_id != event_id);
                cx.notify();
                false
            }
            _ => false,
        }
    }

    pub(super) fn approval_pending(&self) -> bool {
        self.approvals.pending.iter().any(|row| !row.answered)
    }

    /// Answer the oldest unanswered approval from the approval-area keys:
    /// Enter allows once, Escape rejects. Returns whether one was answered.
    pub(super) fn answer_first_approval(
        &mut self,
        allow: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(event_id) = self
            .approvals
            .pending
            .iter()
            .find(|row| !row.answered)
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
            let result = transport::unary::<Value>("$events/result", args).await;
            let _ = this.update(cx, |this, cx| {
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
                cx.notify();
            });
        })
        .detach();
    }

    /// The oracle approval card for the current Session's oldest prompt.
    pub(super) fn approval_card(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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
            .find(|row| row.agent_id == session || self.approvals.pending.len() == 1)?;
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let command = row
            .call_id
            .as_deref()
            .and_then(|call| self.turn.command_of(call))
            .unwrap_or_else(|| row.tool_name.clone().into());
        let reject_id = row.event_id.clone();
        let allow_id = row.event_id.clone();
        let answered = row.answered;
        let button = |id: &'static str, label: SharedString, primary: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(10.0))
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .when(answered, |button| button.opacity(0.5))
                .map(|button| {
                    if primary {
                        button.bg(p.alias_label_primary).text_color(p.alias_bg_base)
                    } else {
                        button
                            .border_1()
                            .border_color(p.alias_border_l3)
                            .bg(p.alias_bg_base)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    }
                })
                .child(label)
        };
        Some(
            div()
                .flex()
                .flex_col()
                .w_full()
                .mb(px(8.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(p.alias_state_warn_primary)
                .bg(p.alias_bg_base)
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(38.0))
                        .px(px(16.0))
                        .bg(p.alias_state_warn_tertiary)
                        .text_size(px(13.0))
                        .text_color(p.alias_state_warn_primary)
                        .child(
                            div()
                                .size(px(6.0))
                                .rounded_full()
                                .bg(p.alias_state_warn_primary),
                        )
                        .child(cx.t("approval", "waiting")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .px(px(16.0))
                        .pt(px(12.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .line_height(px(24.0))
                                .text_color(p.alias_label_primary)
                                .child(row.text.clone()),
                        )
                        .child(
                            div()
                                .font_family(code)
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_tertiary)
                                .child(command),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .p(px(16.0))
                        .child(
                            button("approval-reject", cx.t("approval", "reject"), false).on_click(
                                cx.listener(move |hero, _, window, cx| {
                                    hero.answer_approval(
                                        reject_id.clone(),
                                        ApprovalDecision::Rejected,
                                        window,
                                        cx,
                                    )
                                }),
                            ),
                        )
                        .child(
                            button("approval-allow", cx.t("approval", "allowOnce"), true).on_click(
                                cx.listener(move |hero, _, window, cx| {
                                    hero.answer_approval(
                                        allow_id.clone(),
                                        ApprovalDecision::AllowedOnce,
                                        window,
                                        cx,
                                    )
                                }),
                            ),
                        ),
                ),
        )
    }
}
