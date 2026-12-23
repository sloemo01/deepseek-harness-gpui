//! The page's Chat tab: a conversation about one change request in a blank
//! Session, with suggested prompts above it. The Host binds the change request
//! to the Session at its next message.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::components::hairline;
use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::super::Hero;
use super::super::changes_view::Quote;
use super::super::forge_panel;
use super::{Detail, ReviewPage, Tab};
use crate::transport;

/// Suggested prompts, and whether each asks for a worktree first.
const PROMPTS: [(&str, bool); 3] = [
    ("reviewPage.chat.prompt.review", false),
    ("reviewPage.chat.prompt.test", true),
    ("reviewPage.chat.prompt.checks", false),
];

/// The conversation of the change request that shows.
#[derive(Default)]
pub(super) struct Chat {
    hero: Option<(String, Entity<Hero>)>,
    connecting: bool,
    failed: bool,
    /// What to quote once the conversation is there.
    waiting: Vec<Quote>,
}

/// A message being written, with its quotes.
pub(super) type Message = (String, Vec<super::super::quotes::QuoteAnchor>);

/// Where a conversation starts: an empty Session of a Workspace, or none yet.
pub(in crate::app) struct Destination {
    pub(in crate::app) workspace: String,
    pub(in crate::app) blank: Option<String>,
    pub(in crate::app) preset: String,
}

/// The folder a path names, in lower case.
pub(in crate::app) fn folder_name(path: &str) -> String {
    path.split(['/', '\\'])
        .rfind(|part| !part.is_empty())
        .unwrap_or_default()
        .to_lowercase()
}

/// Resolve the empty Session of a destination, making one when it has none.
async fn connect(destination: &Destination) -> Result<String, String> {
    let mut request = json!({ "workspaceId": destination.workspace });
    if !destination.preset.is_empty() {
        request["agentPreset"] = json!(destination.preset);
    }
    if let Some(blank) = &destination.blank {
        request["sessionId"] = json!(blank);
    }
    transport::unary::<Value>("session/create", json!({ "request": request }))
        .await
        .map_err(|error| error.to_string())?
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "session/create returned no Session".to_owned())
}

impl ReviewPage {
    /// The conversation on screen, for the window's keyboard commands.
    pub(in crate::app) fn chat(&self) -> Option<Entity<Hero>> {
        let (_, hero) = self.detail.as_ref()?.chat.hero.as_ref()?;
        Some(hero.clone())
    }

    /// Bind the change request to the Session at its next message, or forget it.
    fn stage(&self, session: String, url: Option<String>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let args = json!({ "sessionId": session, "url": url });
            if let Err(failure) = forge_panel::call("forgePanel/reviewStage", args).await {
                log::warn!("forgePanel/reviewStage failed: {}", failure.message);
                let _ = this.update(cx, |page, cx| {
                    page.notice("reviewPage.chat.stageFailed", &[], false, cx);
                });
            }
        })
        .detach();
    }

    /// Show the change request's conversation, starting one when there is none.
    pub(super) fn open_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let Some(frame) = detail
            .frame
            .as_ref()
            .filter(|_| detail.chat.hero.is_none() && !detail.chat.connecting)
        else {
            return;
        };
        detail.chat.failed = false;
        let url = detail.url.clone();
        if let Some(session) = self.conversations.get(&url).cloned() {
            self.hold(session, None, window, cx);
            return;
        }
        let repository = frame.r#ref.repository.name.clone();
        let destination = self
            .hero
            .read_with(cx, |hero, _| hero.review_destination(&repository))
            .ok()
            .flatten();
        let Some(destination) = destination else {
            detail.chat.failed = true;
            self.quote_waiting(cx);
            cx.notify();
            return;
        };
        detail.chat.connecting = true;
        cx.spawn_in(window, async move |this, cx| {
            let connected = connect(&destination).await;
            let _ = this.update_in(cx, |page, window, cx| {
                let shown = page.detail.as_mut().filter(|detail| detail.url == url);
                let here = shown.is_some();
                if let Some(detail) = shown {
                    detail.chat.connecting = false;
                    detail.chat.failed = connected.is_err();
                }
                match connected {
                    Ok(session) => {
                        page.stage(session.clone(), Some(url.clone()), cx);
                        page.conversations.insert(url, session.clone());
                        if here {
                            page.hold(session, Some(destination.workspace), window, cx);
                        }
                    }
                    Err(error) => {
                        log::warn!("review conversation: {error}");
                        if here {
                            page.quote_waiting(cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Show `session` in the tab. A Session made in `workspace` just now gets
    /// the change request quoted in its message box.
    fn hold(
        &mut self,
        session: String,
        workspace: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(host), Some(detail)) = (self.hero.upgrade(), &self.detail) else {
            return;
        };
        let copy = forge_panel::copy(cx);
        let name = short_name(detail, cx);
        let repository = detail
            .frame
            .as_ref()
            .map(|frame| frame.r#ref.repository.name.clone())
            .unwrap_or_default();
        let headline = copy.t_with(
            "reviewPage.chat.headline",
            &[("name", &format!("{repository} {name}"))],
        );
        let quote = quote_of(detail, cx);
        let page = cx.weak_entity();
        let moved: Rc<dyn Fn(String, &mut Window, &mut App)> =
            Rc::new(move |workspace, window, cx| {
                let page = page.clone();
                window.defer(cx, move |window, cx| {
                    let _ = page.update(cx, |page, cx| page.move_chat(workspace, window, cx));
                });
            });
        let focused = window.focused(cx);
        let chat = host.update(cx, |host, cx| {
            host.new_review_chat(session.clone(), workspace, headline, moved, window, cx)
        });
        let unsent = self.unsent.remove(&session);
        chat.update(cx, |chat, cx| {
            if let Some(message) = unsent {
                chat.put_message(message, window, cx);
            }
            chat.quote_first(&name, &quote, window, cx);
        });
        // A conversation another tab started leaves the keyboard there.
        if self.choices.tab != Tab::Chat {
            match focused {
                Some(focused) => window.focus(&focused),
                None => window.blur(),
            }
        }
        if let Some(detail) = &mut self.detail {
            detail.chat.hero = Some((session, chat));
        }
        self.quote_waiting(cx);
        cx.notify();
    }

    /// Quote a thread or lines in the conversation, starting one when there is
    /// none. The tab that shows stays.
    pub(super) fn quote(&mut self, quote: Quote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.chat.waiting.push(quote);
        if detail.chat.hero.is_some() {
            self.quote_waiting(cx);
        } else {
            self.open_chat(window, cx);
        }
    }

    /// Quote what waits, or say that the conversation takes none.
    fn quote_waiting(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let url = detail.url.clone();
        let chat = detail.chat.hero.as_ref().map(|(_, chat)| chat.clone());
        let mut refused = false;
        let changes = detail.changes.clone();
        for quote in std::mem::take(&mut detail.chat.waiting) {
            let taken = chat.as_ref().is_some_and(|chat| {
                let write = |number| quote.text(&url, number);
                chat.update(cx, |chat, cx| {
                    chat.quote_numbered(quote.label(), quote.heading(), write, cx)
                })
            });
            // The form of the lines closes, or keeps its text and says why.
            if let Quote::Lines { lines, record } = &quote
                && let Some(changes) = &changes
            {
                changes.update(cx, |changes, cx| {
                    changes.lines_quoted(lines, *record, taken, cx);
                });
            }
            if !taken {
                refused |= matches!(quote, Quote::Thread { .. });
            } else if self.choices.tab != Tab::Chat {
                *self.unseen_quotes.entry(url.clone()).or_default() += 1;
            }
        }
        if refused {
            self.notice("reviewPage.addToChatFailed", &[], false, cx);
        }
        cx.notify();
    }

    /// Keep the message being written for when its conversation shows again.
    pub(super) fn keep_message(&mut self, cx: &mut Context<Self>) {
        let held = self
            .detail
            .as_mut()
            .and_then(|detail| detail.chat.hero.take());
        let Some((session, chat)) = held else {
            return;
        };
        let message = chat.update(cx, |chat, _| chat.take_message());
        if !message.0.trim().is_empty() || !message.1.is_empty() {
            self.unsent.insert(session, message);
        }
    }

    /// Continue the conversation that has not started in another Workspace,
    /// with the message written so far.
    fn move_chat(&mut self, workspace: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some((url, (left, chat))) = self
            .detail
            .as_ref()
            .and_then(|detail| Some((detail.url.clone(), detail.chat.hero.clone()?)))
        else {
            return;
        };
        let destination = self
            .hero
            .read_with(cx, |hero, _| hero.blank_destination(&workspace))
            .ok()
            .flatten();
        let Some(destination) = destination else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let connected = connect(&destination).await;
            let _ = this.update_in(cx, |page, window, cx| {
                let held = page
                    .detail
                    .as_ref()
                    .and_then(|detail| detail.chat.hero.as_ref());
                if held.is_none_or(|(session, _)| session != &left) {
                    return;
                }
                let session = match connected {
                    Ok(session) if session != left => session,
                    Ok(_) => return,
                    Err(message) => {
                        page.notice(
                            "reviewPage.chat.workspaceFailed",
                            &[("message", &message)],
                            false,
                            cx,
                        );
                        return;
                    }
                };
                let written = chat.update(cx, |chat, _| chat.take_message());
                page.stage(left, None, cx);
                page.stage(session.clone(), Some(url.clone()), cx);
                page.conversations.insert(url, session.clone());
                page.hold(session, Some(destination.workspace), window, cx);
                if let Some(chat) = page.chat() {
                    chat.update(cx, |chat, cx| chat.put_message(written, window, cx));
                }
            });
        })
        .detach();
    }

    /// Leave this conversation and start another.
    fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((session, _)) = self.detail.as_mut().and_then(|detail| {
            self.conversations.remove(&detail.url);
            detail.chat.hero.take()
        }) else {
            return;
        };
        self.stage(session, None, cx);
        self.open_chat(window, cx);
    }

    pub(super) fn chat_tab(&self, detail: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let copy = forge_panel::copy(cx);
        if detail.chat.failed {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(copy.t("reviewPage.chat.unavailable"))
                .into_any_element();
        }
        let Some((session, chat)) = detail.chat.hero.clone() else {
            return div().into_any_element();
        };
        let (name, quote) = (short_name(detail, cx), quote_of(detail, cx));
        let mut prompts = div().flex().flex_1().flex_wrap().min_w_0().gap(px(6.0));
        for (key, worktree) in PROMPTS {
            let text = copy.t(key);
            let (chat, name, quote, prompt) =
                (chat.clone(), name.clone(), quote.clone(), text.to_string());
            prompts = prompts.child(button(
                SharedString::from(key),
                text,
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                    chat.update(cx, |chat, cx| {
                        if worktree {
                            chat.ask_for_worktree(window, cx);
                        }
                        chat.suggest(&prompt, &name, &quote, window, cx);
                    });
                })),
                cx,
            ));
        }
        let page = cx.weak_entity();
        let fresh = button(
            "review-chat-new",
            copy.t("reviewPage.chat.new"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            None,
            false,
            Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = page.update(cx, |page, cx| page.new_chat(window, cx));
            })),
            cx,
        );
        let host = self.hero.clone();
        let main = button(
            "review-chat-main",
            copy.t("reviewPage.chat.openMain"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            None,
            false,
            Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                let session = session.clone();
                let _ = host.update(cx, |hero, cx| hero.open_session(Some(&session), window, cx));
            })),
            cx,
        );
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(20.0))
                    .py(px(10.0))
                    .border_b(hairline())
                    .border_color(p.alias_border_l3)
                    .child(prompts)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(4.0))
                            .child(fresh)
                            .child(main),
                    ),
            )
            .child(div().flex_1().min_h_0().w_full().child(chat))
            .into_any_element()
    }
}

/// The change request's number as its code host writes it, such as `#41`.
fn short_name(detail: &Detail, cx: &App) -> String {
    let number = detail
        .frame
        .as_ref()
        .map(|frame| frame.r#ref.number.to_string());
    forge_panel::copy(cx)
        .t_with("change.number", &[("number", &number.unwrap_or_default())])
        .to_string()
}

/// The change request as the conversation's message box quotes it.
fn quote_of(detail: &Detail, cx: &App) -> String {
    let title = detail
        .frame
        .as_ref()
        .and_then(|frame| frame.snapshot.as_ref())
        .map_or(detail.url.as_str(), |snapshot| snapshot.title.as_str());
    forge_panel::copy(cx)
        .t_with(
            "reviewPage.chat.reference",
            &[
                ("name", &short_name(detail, cx)),
                ("title", title),
                ("url", &detail.url),
            ],
        )
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::folder_name;

    #[test]
    fn a_workspace_is_named_by_its_last_folder() {
        assert_eq!(folder_name("/Users/robin/code/Greeter/"), "greeter");
        assert_eq!(folder_name("C:\\code\\Website"), "website");
        assert_eq!(folder_name("/"), "");
    }
}
