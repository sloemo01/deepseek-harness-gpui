//! Tool approval prompts from the Host `$events` waterfall, presented as the
//! oracle `ApprovalCard` above the composer and answered through
//! `$events/result`.

use dsh_client_ui_core::interaction::{
    ApprovalDecision, AskingSubagent, RemoteEventDownlink, localized_text, parse_approval_request,
    parse_remote_event_downlink, remote_event_result_args,
};
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_client_ui_subagent::units::u156a::{SubagentAddress, SubagentMode};
use dsh_ui_prelude::metrics::{composer as cm, radius};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    BoxShadow, Context, FocusHandle, FontWeight, Instant, IntoElement, ParentElement, SharedString, Styled,
    Window, div, point, prelude::*, px,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::time::Duration;

use super::Hero;
use super::cards::{ButtonVariant, button};
use crate::transport;

/// How long a card is on screen before it takes an answer. The next card
/// appears in the same place right after an answer, so the second press of a
/// double press would answer a request nobody has read.
const READ_FIRST: Duration = Duration::from_millis(500);

pub(super) struct PendingApproval {
    event_id: String,
    agent_id: String,
    call_id: Option<String>,
    text: SharedString,
    offers_session: bool,
    subagent: Option<AskingSubagent>,
    answered: bool,
}

impl PendingApproval {
    /// A subagent's question also shows in the chat that started it.
    fn shows_in(&self, session: &str) -> bool {
        self.agent_id == session || self.started_by(session).is_some()
    }

    fn started_by(&self, session: &str) -> Option<&AskingSubagent> {
        self.subagent.as_ref().filter(|subagent| subagent.parent == session)
    }
}

#[derive(Default)]
pub(super) struct Approvals {
    client_id: Option<String>,
    pending: Vec<PendingApproval>,
    /// The card's focus; Enter and Escape answer only while it holds focus,
    /// as the oracle's keydown checks `currentTarget.contains(activeElement)`.
    focus: Option<FocusHandle>,
    /// The request whose card is on screen, and since when.
    shown: RefCell<Option<(String, Instant)>>,
}

impl Approvals {
    /// Notes which request the composer's card asks about, at each draw.
    pub(super) fn note_shown(&self, id: Option<&str>) {
        let mut shown = self.shown.borrow_mut();
        if shown.as_ref().map(|(id, _)| id.as_str()) != id {
            *shown = id.map(|id| (id.to_owned(), Instant::now()));
        }
    }

    /// Whether the card of `id` is on screen, long enough to have been read.
    pub(super) fn was_read(&self, id: &str) -> bool {
        self.shown
            .borrow()
            .as_ref()
            .is_some_and(|(shown, since)| shown == id && since.elapsed() >= READ_FIRST)
    }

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
                self.approvals.focus.get_or_insert_with(|| cx.focus_handle());
                self.approvals.pending.push(PendingApproval {
                    event_id: invocation.event_id,
                    agent_id: invocation.agent_id,
                    call_id: request.call_id,
                    text,
                    offers_session: request.offers_session,
                    subagent: request.subagent,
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
        self.approvals.pending.iter().any(|row| row.shows_in(session) && !row.answered)
    }

    /// Even after an answer is sent, the card owns the composer until the
    /// Host acknowledges it. Keep this predicate aligned with `approval_card`.
    pub(super) fn approval_card_present_for(&self, session: &str) -> bool {
        self.approvals.pending.iter().any(|row| row.shows_in(session))
    }

    /// The approval whose card the open chat shows, the oldest one. It stays
    /// until the Host has its answer.
    fn shown_approval(&self) -> Option<&PendingApproval> {
        let session = self.turn.session.as_deref()?;
        self.approvals.pending.iter().find(|row| row.shows_in(session))
    }

    pub(super) fn shown_approval_id(&self) -> Option<&str> {
        self.shown_approval().map(|row| row.event_id.as_str())
    }

    /// Answer the shown approval from the approval-card keys: Enter allows
    /// once, Escape rejects. A card that waits for the Host takes no key.
    fn answer_shown_approval(&mut self, allow: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(event_id) = self.shown_approval_id().map(str::to_owned) else {
            return;
        };
        let decision = if allow {
            ApprovalDecision::AllowedOnce
        } else {
            ApprovalDecision::Rejected
        };
        self.answer_approval(event_id, decision, window, cx);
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
        if !self.approvals.was_read(&event_id) {
            return;
        }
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
        let row = self.shown_approval()?;
        let subagent = row.started_by(session);
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let command = row
            .call_id
            .as_deref()
            .and_then(|call| self.turn.command_of(call))
            .or_else(|| Some(subagent?.command.clone()?.into()));
        let heading = subagent.map_or_else(
            || cx.t("approval", "waiting"),
            |subagent| asks_from(&subagent.title, cx),
        );
        let child = subagent.map(|_| SubagentAddress {
            parent_session_id: session.to_owned(),
            child_session_id: row.agent_id.clone(),
            mode: SubagentMode::Continuable,
        });
        let reject_id = row.event_id.clone();
        let allow_id = row.event_id.clone();
        let session_id = row.offers_session.then(|| row.event_id.clone());
        let answered = row.answered;
        // A side chat narrows the composer clearance to 8px and lets the card
        // take its column less 32px, up to 880px.
        let column = self.column_width(window);
        let (clearance, content_width) = if self.embedded() {
            let inner = column - super::composer::scroll_gutter() - 2.0 * (8.0 + 16.0);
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
        let allow_session = session_id.map(|id| {
            button(
                "approval-allow-session",
                always_allow(cx).into(),
                ButtonVariant::Outline,
                answered,
                cx,
            )
            .when(!answered, |button| {
                button.on_click(cx.listener(move |hero, _, window, cx| {
                    hero.answer_approval(id.clone(), ApprovalDecision::AllowedSession, window, cx)
                }))
            })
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
                                        hero.answer_shown_approval(allow, window, cx);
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
                                .rounded_t(px(radius::XL - 1.0))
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
                                .child(match child {
                                    None => div().min_w_0().child(heading).into_any_element(),
                                    Some(child) => div()
                                        .id("approval-subagent")
                                        .min_w_0()
                                        .cursor_pointer()
                                        .hover(|name| name.underline())
                                        .child(heading)
                                        .on_click(cx.listener(move |hero, _, window, cx| {
                                            cx.stop_propagation();
                                            hero.subagents.know(&child);
                                            hero.open_session(Some(&child.child_session_id), window, cx);
                                        }))
                                        .into_any_element(),
                                }),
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
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.0))
                                .px(px(16.0))
                                .py(px(14.0))
                                .child(reject)
                                .children(allow_session)
                                .child(allow),
                        ),
                ),
        )
    }
}

/// In the original no subagent asks, so its tables have no text for it.
fn asks_from(title: &str, cx: &gpui::App) -> SharedString {
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    let text = match locale.code() {
        "de" => "Genehmigung nötig für „{title}“",
        "es" => "«{title}» necesita permiso",
        "fr" => "« {title} » demande une autorisation",
        "ja" => "「{title}」が許可を求めています",
        "pt" => "“{title}” precisa de permissão",
        "ru" => "Требуется разрешение для «{title}»",
        "zh" => "“{title}”需要授权",
        _ => "Approval needed from {title}",
    };
    text.replace("{title}", title).into()
}

/// The original has no such choice, so its tables have no text for it.
fn always_allow(cx: &gpui::App) -> &'static str {
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    match locale.code() {
        "de" => "In dieser Sitzung immer zulassen",
        "es" => "Permitir siempre en esta sesión",
        "fr" => "Toujours autoriser dans cette session",
        "ja" => "このセッションでは常に許可",
        "pt" => "Permitir sempre nesta sessão",
        "ru" => "Всегда разрешать в этом сеансе",
        "zh" => "本会话始终允许",
        _ => "Always allow this session",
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
    }

    fn asks(id: &str, chat: &str) -> Value {
        json!({"type":"waterfall", "event":"approval/request", "eventId":id, "agentId":chat,
            "request":{"toolName":"bash"}})
    }

    #[gpui::test]
    fn a_double_press_answers_only_the_request_that_was_read(cx: &mut TestAppContext) {
        init(cx);
        let (hero, cx) = cx.add_window_view(Hero::new);
        hero.update_in(cx, |hero, window, cx| {
            hero.approvals.client_id = Some("window".into());
            hero.receive_remote_event(&asks("e1", "chat"), window, cx);
            hero.receive_remote_event(&asks("e2", "chat"), window, cx);
            hero.turn.session = Some("chat".into());
            let draw = |hero: &Hero| hero.approvals.note_shown(hero.shown_approval_id());
            let read = |hero: &Hero| hero.approvals.shown.borrow_mut().as_mut().unwrap().1 -= READ_FIRST;
            let answered = |hero: &Hero| hero.approvals.pending.iter().map(|row| row.answered).collect::<Vec<_>>();

            draw(hero);
            hero.answer_shown_approval(true, window, cx);
            assert_eq!(answered(hero), [false, false], "nobody can have read it yet");
            read(hero);
            hero.answer_shown_approval(true, window, cx);
            assert_eq!(answered(hero), [true, false]);
            // The first card stays until the Host has the answer.
            draw(hero);
            hero.answer_shown_approval(true, window, cx);
            assert_eq!(answered(hero), [true, false]);

            hero.approvals.pending.remove(0);
            draw(hero);
            hero.answer_shown_approval(true, window, cx);
            assert_eq!(answered(hero), [false], "the next card came up under the same key");
            draw(hero);
            read(hero);
            hero.answer_shown_approval(false, window, cx);
            assert_eq!(answered(hero), [true]);
        });
    }

    #[gpui::test]
    fn every_request_stays_until_it_is_answered(cx: &mut TestAppContext) {
        init(cx);
        let (hero, cx) = cx.add_window_view(Hero::new);
        hero.update_in(cx, |hero, window, cx| {
            for at in 0..40 {
                hero.receive_remote_event(&asks(&format!("e{at}"), &format!("chat{at}")), window, cx);
            }
            for at in 0..40 {
                assert!(hero.approval_card_present_for(&format!("chat{at}")), "{at}");
            }
        });
    }

    #[gpui::test]
    fn a_subagents_question_shows_in_the_chat_that_started_it(cx: &mut TestAppContext) {
        init(cx);
        let (hero, cx) = cx.add_window_view(Hero::new);
        hero.update_in(cx, |hero, window, cx| {
            let asks = json!({"type":"waterfall", "event":"approval/request", "eventId":"e1", "agentId":"child",
                "request":{"toolName":"bash", "callId":"c1",
                    "subagent":{"parent":"lead", "title":"Tests", "command":"make install"}}});
            hero.receive_remote_event(&asks, window, cx);
            for (session, shows) in [("lead", true), ("child", true), ("other", false)] {
                assert_eq!(hero.approval_pending_for(session), shows, "{session}");
                assert_eq!(hero.approval_card_present_for(session), shows, "{session}");
                hero.turn.session = Some(session.into());
                assert_eq!(hero.approval_card(window, cx).is_some(), shows, "{session}");
            }
            let row = &hero.approvals.pending[0];
            assert_eq!(row.started_by("lead").unwrap().command.as_deref(), Some("make install"));
            assert!(row.started_by("child").is_none());
            assert_eq!(asks_from("Tests", cx), "Approval needed from Tests");
        });
    }
}
