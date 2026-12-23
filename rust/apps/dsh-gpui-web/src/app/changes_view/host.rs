//! Where the view reads and writes: the review page, which belongs to no
//! Session, or the Session whose right sidebar shows it.

use dsh_experimental_client_ui_forge::units::u048a::review::{format_review_comment, review_range};
use dsh_experimental_client_ui_forge::units::u050c::review_threads::{
    format_thread_quote, thread_quote_summary,
};
use dsh_experimental_client_ui_forge::units::u051c::mount::{
    REVIEW_THREAD_HEADING, USER_COMMENT_HEADING,
};
use gpui::{Context, Entity, Subscription};
use serde_json::{Value, json};

use super::{ChangesView, Quote};
use crate::app::forge_panel::model::CheckoutFacts;
use crate::app::forge_panel::{ForgePanel, Source, model};

/// What the view asks the Host about a change request.
#[derive(Clone, Copy, Debug)]
pub(super) enum Call {
    Diff,
    Commits,
    Text,
    Viewed,
    SetViewed,
    Threads,
    WriteThread,
    Submit,
}

impl Call {
    /// The methods that serve the call on the review page and in a Session.
    fn methods(self) -> (&'static str, &'static str) {
        match self {
            Self::Diff => ("forgePanel/reviewDiff", "forgePanel/changeRequestDiff"),
            Self::Commits => (
                "forgePanel/reviewCommits",
                "forgePanel/changeRequestCommits",
            ),
            Self::Text => ("forgePanel/reviewText", "forgePanel/changeRequestText"),
            Self::Viewed => ("forgePanel/reviewViewed", "forgePanel/changeRequestViewed"),
            Self::SetViewed => ("forgePanel/reviewSetViewed", "forgePanel/setFileViewed"),
            Self::Threads => ("forgePanel/reviewThreads", "forgePanel/changeRequestReview"),
            Self::WriteThread => (
                "forgePanel/reviewThreadWrite",
                "forgePanel/changeRequestReviewWrite",
            ),
            Self::Submit => ("forgePanel/reviewSubmit", "forgePanel/submitReview"),
        }
    }
}

/// What a quote action is called, which depends on the chat it quotes into.
pub(super) struct QuoteCopy {
    pub(super) add: &'static str,
    pub(super) added: &'static str,
    pub(super) failed: &'static str,
}

const PAGE_QUOTES: QuoteCopy = QuoteCopy {
    add: "reviewPage.addToChat",
    added: "reviewPage.addedToChat",
    failed: "reviewPage.addToChatFailed",
};

const INPUT_QUOTES: QuoteCopy = QuoteCopy {
    add: "review.addToInput",
    added: "review.quoted",
    failed: "review.inputFailed",
};

/// The Session a view belongs to, with the state the Host streams for it.
pub(super) struct Session {
    pub(super) id: String,
    pub(super) panel: Entity<ForgePanel>,
    /// The local changes as of the latest state, which a later state can repeat.
    pub(super) local: String,
    /// Whether any state arrived.
    pub(super) known: bool,
    _state: Subscription,
}

impl Session {
    pub(super) fn new(
        id: String,
        panel: Entity<ForgePanel>,
        cx: &mut Context<ChangesView>,
    ) -> Self {
        let state = cx.observe(&panel, |view, _, cx| {
            view.follow(cx);
            cx.notify();
        });
        Self {
            id,
            panel,
            local: String::new(),
            known: false,
            _state: state,
        }
    }
}

impl ChangesView {
    pub(super) fn quote_copy(&self) -> &'static QuoteCopy {
        if self.session.is_some() {
            &INPUT_QUOTES
        } else {
            &PAGE_QUOTES
        }
    }

    /// The method that serves `call` here, with what it takes beside `args`.
    pub(super) fn remote(&self, call: Call, mut args: Value) -> (&'static str, Value) {
        let (page, session) = call.methods();
        match &self.session {
            Some(own) => {
                args["sessionId"] = json!(own.id);
                (session, args)
            }
            None => (page, args),
        }
    }

    /// The read of a file's new text, as of the shown changes.
    pub(super) fn text_request(&self, path: &str) -> Option<(&'static str, Value)> {
        match &self.source {
            Source::Change(url) => {
                let commit = self.current()?.head_sha.clone()?;
                let args = json!({"url": url, "commit": commit, "path": path});
                Some(self.remote(Call::Text, args))
            }
            Source::Local(scope) => {
                let session = &self.session.as_ref()?.id;
                let base = if *scope == crate::app::forge_panel::Scope::Branch {
                    self.base_ref()
                } else {
                    None
                };
                let scope = scope.wire_with(
                    self.head_ref(),
                    base,
                    self.commits.chosen.range(),
                );
                let args = json!({"sessionId": session, "scope": scope, "path": path});
                Some(("forgePanel/localText", args))
            }
        }
    }

    /// Take the latest state of the Session. The reads it asks for start when
    /// the view draws, so that a tab that does not show reads nothing.
    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        let panel = session.panel.read(cx);
        session.known = panel.state.is_some();
        match &self.source {
            Source::Change(_) => {
                self.entry = panel.change_request(&self.source).cloned();
                self.place_again();
            }
            Source::Local(_) => {
                let local = panel.wire.as_ref().map(|wire| &wire.local);
                session.local = format!("{local:?}");
            }
        }
    }

    /// The checkout the Session works in, once the Host inspected it.
    pub(super) fn checkout<'a>(&self, cx: &'a gpui::App) -> Option<&'a CheckoutFacts> {
        let panel = self.session.as_ref()?.panel.read(cx);
        match &panel.state.as_ref()?.checkout {
            model::Checkout::Ready { checkout } => Some(checkout),
            _ => None,
        }
    }

    /// Whether the Session's state stopped before any of it arrived.
    pub(super) fn cut_off(&self, cx: &gpui::App) -> bool {
        self.session.as_ref().is_some_and(|session| {
            let panel = session.panel.read(cx);
            panel.disconnected && panel.state.is_none()
        })
    }

    /// The Session whose sidebar shows the view.
    pub(in crate::app) fn session_id(&self) -> Option<&str> {
        self.session.as_ref().map(|session| session.id.as_str())
    }

    pub(in crate::app) fn source(&self) -> &Source {
        &self.source
    }
}

impl Quote {
    /// What the chip of the quote says.
    pub(in crate::app) fn label(&self) -> String {
        match self {
            Self::Thread { thread, range } => {
                thread_quote_summary(thread, range.as_ref().map(|range| range.as_ref())).label
            }
            Self::Lines { lines, .. } => {
                let path = &lines.comment.path;
                let name = path.rsplit('/').next().unwrap_or(path);
                format!("{name} {}", review_range(&lines.comment))
            }
        }
    }

    /// The heading the quotes of its kind are numbered under.
    pub(in crate::app) fn heading(&self) -> &'static str {
        match self {
            Self::Thread { .. } => REVIEW_THREAD_HEADING,
            Self::Lines { .. } => USER_COMMENT_HEADING,
        }
    }

    /// The quote as the `number`th of its kind. A thread names the change
    /// request at `url`.
    pub(in crate::app) fn text(&self, url: &str, number: usize) -> String {
        match self {
            Self::Thread { thread, .. } => format_thread_quote(thread, url, number),
            Self::Lines { lines, .. } => format_review_comment(lines, number),
        }
    }
}
