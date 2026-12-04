//! Composer next-prompt suggestions published by the Host after each
//! completed turn (`prompt-suggestion/ready`, `promptSuggestion/latest`).

use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

impl Hero {
    /// Record a `prompt-suggestion/ready` frame for its session.
    pub(super) fn prompt_suggestion_event(
        &mut self,
        frame: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if frame["event"].as_str() != Some("prompt-suggestion/ready") {
            return;
        }
        self.store_prompt_suggestion(&frame["args"][0], window, cx);
    }

    fn store_prompt_suggestion(&mut self, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(session), Some(text)) = (value["sessionId"].as_str(), value["text"].as_str())
        else {
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        self.prompt_suggestions
            .insert(session.to_owned(), text.to_owned());
        if self.turn.session.as_deref() == Some(session) {
            self.sync_composer(window, cx);
            cx.notify();
        }
    }

    /// Ask the Host for the open session's suggestion; covers frames sent
    /// before this client subscribed.
    pub(super) fn fetch_prompt_suggestion(&mut self, session: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Some(value)) = transport::unary_result::<Value>(
                "promptSuggestion/latest",
                json!({ "sessionId": session }),
            )
            .await
            else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.store_prompt_suggestion(&value, window, cx)
            });
        })
        .detach();
    }

    /// The suggestion the open session's composer shows, if any.
    pub(super) fn shown_prompt_suggestion(&self) -> Option<&str> {
        let session = self.turn.session.as_deref()?;
        if self.turn_running() || !self.turn.attachments.is_empty() {
            return None;
        }
        self.prompt_suggestions.get(session).map(String::as_str)
    }

    /// Drop the open session's suggestion once the user sends anything.
    pub(super) fn clear_prompt_suggestion(&mut self) {
        if let Some(session) = &self.turn.session {
            self.prompt_suggestions.remove(session);
        }
    }

    /// Tab accepted the suggestion: it becomes the editable draft.
    pub(super) fn accept_prompt_suggestion(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.turn.draft = text;
        self.turn.draft_revision += 1;
        self.sync_composer(window, cx);
        cx.notify();
    }
}
