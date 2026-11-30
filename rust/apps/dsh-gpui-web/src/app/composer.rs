//! Composer submission and transcript presentation over the Host Session API.

use dsh_client_ui_conversation::units::u119c::InputBarVariant;
use dsh_client_ui_core::conversation::browser::{
    SessionFollowFrame, TranscriptProjection, TranscriptRowContent, TranscriptRowKind,
};
use dsh_ui_prelude::{ActiveTheme, Localize, locale::ns, metrics::composer as cm};
use gpui::{
    App, Context, IntoElement, ParentElement, ScrollHandle, SharedString, Styled, Window, div,
    prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, column_width};
use crate::transport::{self, Mux};

const FOLLOW: &str = "session/follow";
const MAX_PROMPT_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedSession {
    session_id: String,
}

#[derive(Deserialize)]
struct AcceptedPrompt {
    accepted: bool,
}

struct Line {
    key: String,
    text: SharedString,
    kind: TranscriptRowKind,
}

pub(super) struct Turn {
    pub(super) draft: String,
    pub(super) error: Option<SharedString>,
    draft_revision: u64,
    submission_generation: u64,
    pub(super) session: Option<String>,
    follow_generation: u64,
    carrier: Option<Mux>,
    snapshot_ready: bool,
    queued: Option<String>,
    sending: bool,
    wait_for_end: bool,
    transcript: TranscriptProjection,
    lines: Vec<Line>,
    scroll: ScrollHandle,
}

impl Turn {
    pub(super) fn new() -> Self {
        let scroll = ScrollHandle::new();
        crate::diagnostics::set_transcript_scroll(scroll.clone());
        Self {
            draft: String::new(),
            error: None,
            draft_revision: 0,
            submission_generation: 0,
            session: None,
            follow_generation: 0,
            carrier: None,
            snapshot_ready: false,
            queued: None,
            sending: false,
            wait_for_end: false,
            transcript: TranscriptProjection::default(),
            lines: Vec::new(),
            scroll,
        }
    }

    fn locked(&self) -> bool {
        self.queued.is_some() || self.sending || self.wait_for_end
    }

    pub(super) fn has_rows(&self) -> bool {
        !self.lines.is_empty()
    }

    fn sync_lines(&mut self) {
        let visible = self.transcript.rows.iter().filter_map(|row| {
            let text = match (&row.kind, &row.content) {
                (TranscriptRowKind::User, TranscriptRowContent::UserMessage { text, .. })
                | (TranscriptRowKind::Assistant, TranscriptRowContent::Raw(text)) => text,
                (TranscriptRowKind::Error, TranscriptRowContent::AgentError { message }) => {
                    message.as_ref()?
                }
                _ => return None,
            };
            Some((row, text))
        });
        let mut count = 0;
        for (row, text) in visible {
            if let Some(previous) = self.lines.get_mut(count) {
                if previous.key != row.key || previous.text.as_ref() != text.as_str() {
                    previous.key.clone_from(&row.key);
                    previous.text = SharedString::from(text.clone());
                    previous.kind = row.kind.clone();
                }
            } else {
                self.lines.push(Line {
                    key: row.key.clone(),
                    text: SharedString::from(text.clone()),
                    kind: row.kind.clone(),
                });
            }
            count += 1;
        }
        self.lines.truncate(count);
    }
}

impl Hero {
    pub(super) fn open_session(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.locked() {
            return;
        }
        self.sessions.open = false;
        if self.turn.session.as_deref() != id || id.is_none() {
            let previous_follow = self.turn.follow_generation;
            let previous_submission = self.turn.submission_generation;
            let next_draft = self.turn.draft_revision + 1;
            self.turn = Turn::new();
            self.turn.follow_generation = previous_follow + 1;
            self.turn.submission_generation = previous_submission + 1;
            self.turn.draft_revision = next_draft;
            if let Some(id) = id {
                self.turn.session = Some(id.to_owned());
                self.follow_session(id.to_owned(), window, cx);
            }
            self.panels.reset();
            crate::diagnostics::set_panel_data(0, 0);
            crate::diagnostics::reset_transcript();
            self.sync_composer(window, cx);
            self.publish_sessions(window, cx);
        }
        cx.notify();
    }

    pub(super) fn sync_composer(&self, window: &Window, cx: &mut Context<Self>) {
        let mut props = Self::composer_props(column_width(window), cx);
        props.facts.draft.clone_from(&self.turn.draft);
        props.facts.draft_rev = self.turn.draft_revision;
        props.facts.session_present = self.turn.session.is_some();
        props.facts.inert = self.turn.locked();
        props.facts.submission_pending = self.turn.locked();
        props.facts.cancel_denied = true;
        if self.turn.has_rows() {
            props.variant = InputBarVariant::Docked;
        }
        self.composer
            .update(cx, |input, cx| input.update(props, cx));
        crate::diagnostics::set_draft_bytes(self.turn.draft.len());
    }

    pub(super) fn submit(&mut self, draft: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.locked() || draft.trim().is_empty() {
            return;
        }
        if draft.len() > MAX_PROMPT_BYTES {
            self.turn_failed(
                format!("prompt exceeded {MAX_PROMPT_BYTES} bytes"),
                window,
                cx,
            );
            return;
        }
        self.turn.error = None;
        self.turn.submission_generation += 1;
        self.turn.queued = Some(draft.trim().to_owned());
        self.sync_composer(window, cx);
        if let Some(id) = self.turn.session.clone() {
            if self.turn.snapshot_ready {
                self.send_prompt(window, cx);
            } else {
                self.follow_session(id, window, cx);
            }
            return;
        }
        let mut request = json!({});
        if let Some(workspace) = &self.selected_workspace {
            request["workspaceId"] = json!(workspace);
        }
        if !self.presets.current.is_empty() {
            request["agentPreset"] = json!(self.presets.current);
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<CreatedSession>("session/create", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(session) => {
                    this.turn.session = Some(session.session_id.clone());
                    this.follow_session(session.session_id, window, cx);
                }
                Err(error) => this.turn_failed(error, window, cx),
            });
        })
        .detach();
    }

    fn follow_session(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.turn.follow_generation += 1;
        let generation = self.turn.follow_generation;
        let owner = cx.weak_entity();
        let failed_owner = owner.clone();
        let target = window.to_async(cx);
        let failed_target = target.clone();
        let args = json!({
            "request": {
                "address": { "kind": "session", "sessionId": id },
                "activate": true,
                "assistantStream": true,
                "maxMessages": 48,
            }
        });
        let result = Mux::open(
            &[(FOLLOW, args)],
            move |_, value| {
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.receive_session(value, window, cx);
                        }
                    });
                });
            },
            move |error| {
                let _ = failed_target.clone().update(|window, cx| {
                    let _ = failed_owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.turn.snapshot_ready = false;
                            this.turn_failed(error, window, cx);
                        }
                    });
                });
            },
        );
        match result {
            Ok(carrier) => self.turn.carrier = Some(carrier),
            Err(error) => self.turn_failed(error, window, cx),
        }
    }

    fn receive_session(&mut self, mut value: Value, window: &mut Window, cx: &mut Context<Self>) {
        if value.get("type").and_then(Value::as_str) == Some("snapshot")
            && let Some(records) = value.get_mut("records").and_then(Value::as_array_mut)
        {
            for record in records.iter_mut().filter_map(Value::as_object_mut) {
                record
                    .entry("type")
                    .or_insert_with(|| Value::String("event".into()));
            }
        }
        let frame: SessionFollowFrame = match serde_json::from_value(value) {
            Ok(frame) => frame,
            Err(error) => {
                self.turn.snapshot_ready = false;
                self.turn_failed(format!("{FOLLOW}: {error}"), window, cx);
                return;
            }
        };
        let opened = matches!(frame, SessionFollowFrame::Snapshot { .. });
        let ended = matches!(&frame, SessionFollowFrame::Event { event }
            if event.event_type == "turn/end");
        let had_rows = self.turn.has_rows();
        self.turn.transcript.apply_frame(frame);
        self.turn.sync_lines();
        if ended {
            self.turn.wait_for_end = false;
            crate::diagnostics::mark_turn_completed();
            if self.sessions.open {
                self.refresh_sessions(window, cx);
            }
        }
        if opened {
            self.turn.snapshot_ready = true;
            self.send_prompt(window, cx);
        }
        if ended || self.turn.has_rows() != had_rows {
            self.sync_composer(window, cx);
        }
        cx.notify();
    }

    fn send_prompt(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        let Some(text) = self.turn.queued.take() else {
            return;
        };
        let generation = self.turn.submission_generation;
        self.turn.sending = true;
        self.turn.wait_for_end = true;
        let request = json!({
            "requestId": uuid::Uuid::new_v4().to_string(),
            "sessionId": session_id,
            "mode": "queue",
            "content": [{ "type": "text", "text": text }],
        });
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<AcceptedPrompt>("session/prompt", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| {
                // A detached carrier can fail before the unary reply arrives.
                // Its reply must leave a newer submission's state alone.
                if this.turn.submission_generation != generation {
                    return;
                }
                this.turn.sending = false;
                match result {
                    Ok(AcceptedPrompt { accepted: true }) => {
                        this.turn.draft.clear();
                        this.turn.draft_revision += 1;
                        this.sync_composer(window, cx);
                    }
                    Ok(_) => this.turn_failed("Host did not accept the prompt".into(), window, cx),
                    Err(error) => this.turn_failed(error, window, cx),
                }
            });
        })
        .detach();
    }

    fn turn_failed(&mut self, error: String, window: &mut Window, cx: &mut Context<Self>) {
        log::warn!("{error}");
        self.turn.queued = None;
        self.turn.sending = false;
        self.turn.wait_for_end = false;
        self.turn.error = Some(cx.t(ns::COMMON, "load.failed"));
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn conversation(&self, window: &Window, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let width = cm::card_max_width(column_width(window)) + 2.0 * cm::SIDE_CLEARANCE;
        crate::diagnostics::set_assistant_bytes(
            self.turn
                .lines
                .iter()
                .filter(|line| line.kind == TranscriptRowKind::Assistant)
                .map(|line| line.text.len())
                .sum(),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.alias_bg_base)
            .font_family(theme.typography.text_family.clone())
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .id("transcript")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.turn.scroll)
                    .child(
                        div()
                            .mx_auto()
                            .w_full()
                            .max_w(px(width))
                            .px(px(24.0))
                            .py(px(32.0))
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .children(self.turn.lines.iter().map(|line| {
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .whitespace_normal()
                                    .when(line.kind == TranscriptRowKind::User, |row| {
                                        row.bg(p.alias_bg_layer_1).rounded(px(12.0)).p(px(12.0))
                                    })
                                    .when(line.kind == TranscriptRowKind::Error, |row| {
                                        row.text_color(p.alias_state_error_primary)
                                    })
                                    .child(line.text.clone())
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .max_w(px(width))
                    .mx_auto()
                    .pb(px(20.0))
                    .child(self.composer.clone())
                    .when_some(self.turn.error.clone(), |composer, error| {
                        composer.child(div().text_color(p.alias_state_error_primary).child(error))
                    }),
            )
    }
}
