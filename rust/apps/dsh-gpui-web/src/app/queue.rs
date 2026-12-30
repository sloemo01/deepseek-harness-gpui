//! The queue strip above the composer — the oracle `QueueDock` — and its
//! `session/updateQueue` actions. The rows replay the Session log's
//! `agent/inbox/spliced` events; an action changes them only through the
//! splice the Host logs for it.

use std::rc::Rc;

use dsh_client_ui_conversation::units::u125a::file_size_text;
use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, ScrollHandle, SharedString, Stateful,
    Subscription, Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::live_mark::live_mark;
use super::Hero;
use super::message_images::{self, Attached, Picture, from_blocks};
use crate::transport::{self, UnaryFailure};

/// Six text lines plus the editor's padding and border.
const EDITOR_MAX_HEIGHT: f32 = 127.0;
const LIST_MAX_HEIGHT: f32 = 180.0;
const TOOLTIP_DELAY_MS: u64 = 500;

/// One message waiting for the running turn to end.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Queued {
    pub(super) id: SharedString,
    /// Request that submitted it, for messages this kind of client sent.
    pub(super) request: Option<String>,
    /// A person wrote it, not a subagent or DSH itself.
    pub(super) by_person: bool,
    /// The lane retains this position even though the strip hides the note.
    progress_note: bool,
    pub(super) text: SharedString,
    /// Only a text-only message can be edited.
    editable: bool,
    images: Vec<Picture>,
    files: Vec<(SharedString, u64)>,
    /// Sent, but not yet in the Host's queue.
    pub(super) sending: bool,
}

impl Queued {
    pub(super) fn from_wire(message: &Value) -> Option<Self> {
        let source_kind = message.pointer("/source/kind").and_then(Value::as_str);
        let blocks = message["content"].as_array().map_or(&[][..], Vec::as_slice);
        let text = blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<String>();
        Some(Self {
            id: message["id"].as_str()?.to_owned().into(),
            request: message
                .pointer("/source/rpcId")
                .and_then(Value::as_str)
                .map(str::to_owned),
            by_person: source_kind == Some("user"),
            progress_note: super::context_row::is_progress_source(source_kind),
            text: text.into(),
            editable: blocks.iter().all(|block| block["type"] == "text"),
            images: from_blocks(blocks)
                .iter()
                .filter_map(|item| match item {
                    Attached::Image(picture) => Some(picture.clone()),
                    Attached::File { .. } => None,
                })
                .collect(),
            files: blocks
                .iter()
                .filter(|block| block["type"] == "file")
                .filter_map(|block| {
                    let file = &block["attachment"];
                    Some((
                        file["name"].as_str()?.to_owned().into(),
                        file["bytes"].as_u64().unwrap_or_default(),
                    ))
                })
                .collect(),
            sending: false,
        })
    }

    pub(super) fn attached(&self) -> Rc<[Attached]> {
        let pictures = self.images.iter().cloned().map(Attached::Image);
        let files = self.files.iter().map(|(name, bytes)| Attached::File {
            name: name.clone(),
            bytes: *bytes,
        });
        pictures.chain(files).collect()
    }

    fn from_echo(echo: &super::chat::Echo) -> Self {
        Self {
            id: echo.request.clone().into(),
            request: Some(echo.request.clone()),
            by_person: true,
            progress_note: false,
            text: echo.text.clone(),
            editable: false,
            images: echo
                .attached
                .iter()
                .filter_map(|item| match item {
                    Attached::Image(picture) => Some(picture.clone()),
                    Attached::File { .. } => None,
                })
                .collect(),
            files: echo
                .attached
                .iter()
                .filter_map(|item| match item {
                    Attached::File { name, bytes } => Some((name.clone(), *bytes)),
                    Attached::Image(_) => None,
                })
                .collect(),
            sending: true,
        }
    }
}

/// Longest lane a splice can reach into.
const LANE_LIMIT: usize = 10_000;

/// The `next-turn` inbox lane, in delivery order. `None` holds the place of a
/// message that waits but was queued before the loaded events.
#[derive(Clone, Default)]
pub(super) struct Queue(Vec<Option<Queued>>);

impl Queue {
    /// Replay one `agent/inbox/spliced` event of this lane. A loaded window
    /// that starts after a message was queued can name rows it never saw, so
    /// positions count those too. Returns the rows that left the lane.
    pub(super) fn splice(&mut self, data: &Value) -> Vec<Queued> {
        let index = |value: &Value| {
            value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or_default()
        };
        let start = index(&data["start"]).min(LANE_LIMIT);
        if start > self.0.len() {
            self.0.resize(start, None);
        }
        let end = start
            .saturating_add(index(&data["removedCount"]))
            .min(self.0.len());
        let inserted = data["inserted"]
            .as_array()
            .into_iter()
            .flatten()
            .map(Queued::from_wire)
            .collect::<Vec<_>>();
        let ids: Vec<_> = inserted.iter().flatten().map(|row| row.id.clone()).collect();
        let mut left: Vec<_> = self.0.splice(start..end, inserted).flatten().collect();
        // An edited row leaves and comes back.
        left.retain(|row| !ids.contains(&row.id));
        left
    }

    /// A message in the transcript is no longer waiting.
    pub(super) fn delivered(&mut self, id: &str) {
        self.0.retain(|row| row.as_ref().is_none_or(|row| row.id != id));
    }

    /// The waiting rows, without the message that opens a turn itself.
    pub(super) fn rows(&self, opening: Option<&str>) -> Vec<Queued> {
        self.0
            .iter()
            .flatten()
            .filter(|row| !row.progress_note && (opening.is_none() || row.request.as_deref() != opening))
            .cloned()
            .collect()
    }
}

struct Edit {
    id: SharedString,
    input: Entity<ComposerInput>,
    scroll: ScrollHandle,
    _events: Subscription,
}

/// Local state of the strip.
#[derive(Default)]
pub(super) struct QueueDock {
    open: bool,
    edit: Option<Edit>,
    busy: Option<SharedString>,
    /// The call that sends the waiting messages on is under way.
    pub(super) resuming: bool,
}

#[derive(Clone)]
enum Action {
    Edit(String),
    Remove,
    Steer,
}

impl Action {
    fn wire(&self) -> Value {
        match self {
            Self::Edit(text) => {
                json!({ "kind": "edit", "content": [{ "type": "text", "text": text }] })
            }
            Self::Remove => json!({ "kind": "remove" }),
            Self::Steer => json!({ "kind": "steer" }),
        }
    }

    fn failure(&self) -> &'static str {
        match self {
            Self::Edit(_) => "queue.editFailed",
            Self::Remove => "queue.removeFailed",
            Self::Steer => "queue.steerFailed",
        }
    }
}

async fn update(session: &str, item: &str, action: &Action) -> Result<(), UnaryFailure> {
    transport::unary_result::<Value>(
        "session/updateQueue",
        json!({ "request": { "sessionId": session, "itemId": item, "action": action.wire() } }),
    )
    .await
    .map(|_| ())
}

impl Hero {
    pub(super) fn queued_rows(&self) -> Vec<Queued> {
        self.turn
            .activity
            .queue()
            .rows(self.turn.opening_request.as_deref())
    }

    /// Messages on their way to the queue.
    pub(super) fn sending_rows(&self, queued: &[Queued]) -> Vec<Queued> {
        self.turn
            .echoes
            .iter()
            .filter(|echo| {
                echo.queued
                    && !queued
                        .iter()
                        .any(|row| row.request.as_deref() == Some(&echo.request))
            })
            .map(Queued::from_echo)
            .collect()
    }

    /// Follow a queue change: an emptied strip folds, and an edit ends with
    /// its row.
    pub(super) fn sync_queue(&mut self) {
        let rows = self.queued_rows();
        self.turn.echoes.retain(|echo| {
            !echo.queued
                || !rows
                    .iter()
                    .any(|row| row.request.as_deref() == Some(&echo.request))
        });
        if rows.is_empty() && self.sending_rows(&rows).is_empty() {
            self.dock.queue.open = false;
        }
        if let Some(edit) = &self.dock.queue.edit
            && !rows.iter().any(|row| row.id == edit.id)
        {
            self.dock.queue.edit = None;
        }
    }

    /// Escape in the row editor. Returns whether it had the focus.
    pub(super) fn cancel_queue_edit(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let focused = self.dock.queue.edit.as_ref().is_some_and(|edit| {
            gpui::Focusable::focus_handle(edit.input.read(cx), cx).is_focused(window)
        });
        if focused {
            self.dock.queue.edit = None;
            cx.notify();
        }
        focused
    }

    /// Steer every waiting message into the running turn, in order.
    pub(super) fn steer_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let rows = self.queued_rows();
        cx.spawn_in(window, async move |owner, cx| {
            for row in rows {
                let Err(error) = update(&session, &row.id, &Action::Steer).await else {
                    continue;
                };
                // The turn ended, or the agent already took the message.
                if let UnaryFailure::Remote(error) = &error
                    && matches!(
                        error["code"].as_str(),
                        Some("session/steer-unavailable" | "session/queue-item-not-found")
                    )
                {
                    return;
                }
                let _ = owner.update_in(cx, |hero, window, cx| {
                    let text = cx.t(ns::CONVERSATION, Action::Steer.failure());
                    hero.show_composer_toast(text, window, cx);
                });
                return;
            }
        })
        .detach();
    }

    fn queue_action(
        &mut self,
        id: SharedString,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.dock.queue.busy.is_some() {
            return;
        }
        self.dock.queue.busy = Some(id.clone());
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = update(&session, &id, &action).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_deref() != Some(&session) {
                    return;
                }
                hero.dock.queue.busy = None;
                if result.is_err() {
                    let text = cx.t(ns::CONVERSATION, action.failure());
                    hero.show_composer_toast(text, window, cx);
                } else if matches!(action, Action::Edit(_)) {
                    hero.dock.queue.edit = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn edit_queued(&mut self, row: &Queued, window: &mut Window, cx: &mut Context<Self>) {
        let scroll = ScrollHandle::new();
        let input = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(&row.text), "", cx);
            input.set_can_submit(|draft| !draft.text().trim().is_empty());
            input.inherit_text_size();
            input.follow_caret(scroll.clone());
            input
        });
        let events = cx.subscribe_in(&input, window, |hero, _, event, window, cx| match event {
            ComposerInputEvent::Submit { .. } => hero.save_queued(window, cx),
            ComposerInputEvent::DraftChanged => cx.notify(),
        });
        window.focus(&gpui::Focusable::focus_handle(input.read(cx), cx));
        self.dock.queue.edit = Some(Edit {
            id: row.id.clone(),
            input,
            scroll,
            _events: events,
        });
        cx.notify();
    }

    fn save_queued(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.dock.queue.edit else {
            return;
        };
        let (id, text) = (
            edit.id.clone(),
            edit.input.read(cx).draft().text().to_owned(),
        );
        if !text.trim().is_empty() {
            self.queue_action(id, Action::Edit(text), window, cx);
        }
    }

    /// The strip over `rows`, whose open bottom tucks under the input card.
    pub(super) fn queue_dock(
        &self,
        rows: Vec<Queued>,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let dock = &self.dock.queue;
        let held = dock.edit.is_some() || dock.busy.is_some();
        let single = rows.len() == 1;
        let leaving = rows.iter().any(|row| row.sending);
        let open = dock.open || held;
        let count = cx.t_with(
            ns::CONVERSATION,
            "queue.count",
            &[("n", &rows.len().to_string())],
        );
        div()
            .id("queue-dock")
            .flex_none()
            .w(px(width))
            .py(px(2.0))
            .overflow_hidden()
            .rounded_t(px(radius::LG))
            .border_t(hairline())
            .border_l(hairline())
            .border_r(hairline())
            .border_color(p.alias_border_l1)
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.specific_menu)
            .when(!single, |panel| {
                panel.child(
                    div()
                        .id("queue-header")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .w_full()
                        .h(px(36.0))
                        .px(px(12.0))
                        .when(!held, |header| {
                            header
                                .cursor_pointer()
                                .on_click(cx.listener(|hero, _, _, cx| {
                                    hero.dock.queue.open = !hero.dock.queue.open;
                                    cx.notify();
                                }))
                        })
                        .child(lead("queue", leaving, cx))
                        .child(
                            truncated(count)
                                .flex_1()
                                .text_size(px(13.0))
                                .line_height(px(24.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary),
                        )
                        .when(!open && rows.iter().any(|row| row.sending), |header| {
                            header.child(sending(cx))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(14.0))
                                .text_color(p.alias_label_tertiary)
                                .child(
                                    super::motion::turning_chevron("queue-fold", !open, 180, 14.0, p.alias_label_tertiary),
                                ),
                        ),
                )
            })
            .when(single || open, |panel| {
                panel.child(
                    div()
                        .id("queue-list")
                        .flex()
                        .flex_col()
                        .max_h(px(LIST_MAX_HEIGHT))
                        .overflow_y_scroll()
                        .children(
                            rows.iter()
                                .enumerate()
                                .map(|(ix, row)| self.queue_row(ix, row, single, window, cx))
                                .collect::<Vec<_>>(),
                        ),
                )
            })
            .into_any_element()
    }

    fn queue_row(
        &self,
        ix: usize,
        row: &Queued,
        single: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let dock = &self.dock.queue;
        let busy = dock.busy.is_some() || row.sending;
        let line = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .min_h(px(36.0))
            .py(px(4.0))
            .pl(px(12.0))
            .pr(px(5.0))
            .when(ix > 0, |line| {
                line.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(1.0))
                        .bg(p.alias_border_l1),
                )
            })
            .when(single, |line| line.child(lead(&row.id, row.sending, cx)));
        let actions = div().flex().flex_none().items_center().gap(px(dsh_ui_prelude::touch::pick(8.0, 12.0)));
        if let Some(edit) = dock.edit.as_ref().filter(|edit| edit.id == row.id) {
            let empty = edit.input.read(cx).draft().text().trim().is_empty();
            let focused = gpui::Focusable::focus_handle(edit.input.read(cx), cx).is_focused(window);
            return line
                .child(
                    div()
                        .id("queue-editor")
                        .flex_1()
                        .min_w_0()
                        .min_h(px(28.0))
                        .max_h(px(EDITOR_MAX_HEIGHT))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(radius::SM))
                        .border(hairline())
                        .border_color(if focused {
                            p.alias_state_business_primary
                        } else {
                            p.alias_border_l4
                        })
                        .bg(p.alias_bg_base)
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_primary)
                        .overflow_y_scroll()
                        .track_scroll(&edit.scroll)
                        .child(edit.input.clone()),
                )
                .child(
                    actions
                        .child(
                            button("save", "check-outline", row, busy || empty, cx).when(
                                !busy && !empty,
                                |button| {
                                    button.on_click(cx.listener(|hero, _, window, cx| {
                                        hero.save_queued(window, cx)
                                    }))
                                },
                            ),
                        )
                        .child(button("cancelEdit", "close-outline", row, busy, cx).when(
                            !busy,
                            |button| {
                                button.on_click(cx.listener(|hero, _, _, cx| {
                                    hero.dock.queue.edit = None;
                                    cx.notify();
                                }))
                            },
                        )),
                )
                .into_any_element();
        }
        let steerable = self.turn_running();
        let owner = cx.weak_entity();
        let act = |action: Action| {
            let (id, owner) = (row.id.clone(), owner.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |hero, cx| {
                    hero.queue_action(id.clone(), action.clone(), window, cx)
                });
            }
        };
        let preview = super::secrets::shortened(&row.text).split_whitespace().collect::<Vec<_>>().join(" ");
        let edited = Rc::new(row.clone());
        line.when(!row.images.is_empty() || !row.files.is_empty(), |line| {
            line.child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(4.0))
                    .max_w(gpui::relative(0.55))
                    .overflow_hidden()
                    .children(row.images.iter().map(|picture| {
                        message_images::queued(picture, self.turn.session.as_deref(), cx)
                    }))
                    .children(row.files.iter().map(|(name, bytes)| file(name, *bytes, cx))),
            )
        })
        .child(
            truncated(preview)
                .flex_1()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary_dimmed),
        )
        .when(row.sending, |line| line.child(sending(cx)))
        .child(
            actions
                .child(
                    button("edit", "edit-outline", row, busy || !row.editable, cx).when(
                        !busy && row.editable,
                        |button| {
                            button.on_click(cx.listener(move |hero, _, window, cx| {
                                hero.edit_queued(&edited, window, cx)
                            }))
                        },
                    ),
                )
                .child(
                    button("remove", "trash-outline", row, busy, cx)
                        .when(!busy, |button| button.on_click(act(Action::Remove))),
                )
                .child(
                    button("steer", "send-outline", row, busy || !steerable, cx)
                        .when(!busy && steerable, |button| {
                            button.on_click(act(Action::Steer))
                        }),
                ),
        )
        .into_any_element()
    }
}

fn sending(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(cx.t(ns::CONVERSATION, "queue.sending"))
}

/// The bubble, written in while `row` is on its way.
fn lead(row: &str, sending: bool, cx: &App) -> gpui::Div {
    let color = cx.theme().palette.alias_label_tertiary;
    div()
        .flex()
        .flex_none()
        .child(live_mark(row, "queue-outline", sending, 14.0, color.into()))
}

/// Oracle `.action`: a 28px round ghost button. `verb` names its label key.
fn button(
    verb: &'static str,
    glyph: &'static str,
    row: &Queued,
    disabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let label = match verb {
        _ if row.sending => "queue.sending".to_owned(),
        "edit" if !row.editable => "queue.edit.unsupported".to_owned(),
        "steer" if disabled => "queue.steer.unavailable".to_owned(),
        verb => format!("queue.{verb}"),
    };
    let id = SharedString::from(format!("queue-{verb}-{}", row.id));
    div()
        .id(id.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), px(dsh_ui_prelude::touch::pick(0.0, 4.0)))
        .rounded_full()
        .text_color(p.alias_label_tertiary)
        .map(|button| {
            if disabled {
                button.opacity(0.45)
            } else {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            }
        })
        .child(icon(glyph).size(14.0))
        .child(hint(id, cx.t(ns::CONVERSATION, &label), Side::Bottom).delay(TOOLTIP_DELAY_MS))
}

fn file(name: &SharedString, bytes: u64, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .min_w(px(74.0))
        .max_w(px(180.0))
        .h(px(24.0))
        .px(px(6.0))
        .overflow_hidden()
        .rounded(px(radius::SM))
        .border(hairline())
        .border_color(p.alias_border_l1)
        .bg(p.alias_bg_base)
        .child(
            div()
                .flex_none()
                .size(px(16.0))
                .child(FileTypeIcon::path(name.to_string()).size(16.0).render(cx)),
        )
        .child(
            truncated(name.clone())
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary_dimmed),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(10.0))
                .text_color(p.alias_label_tertiary)
                .child(file_size_text(bytes)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, text: &str) -> Value {
        json!({
            "id": id,
            "content": [{ "type": "text", "text": text }],
            "source": { "kind": "user", "rpcId": format!("rpc-{id}") },
        })
    }

    fn ids(queue: &Queue, opening: Option<&str>) -> Vec<String> {
        queue
            .rows(opening)
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    }

    #[test]
    fn splices_replay_into_delivery_order() {
        let mut queue = Queue::default();
        queue.splice(&json!({ "start": 0, "inserted": [message("a", "one")] }));
        queue.splice(&json!({ "start": 1, "inserted": [message("b", "two")] }));
        queue.splice(&json!({ "start": 0, "removedCount": 1, "inserted": [message("a", "new")] }));
        assert_eq!(ids(&queue, None), ["a", "b"]);
        assert_eq!(queue.rows(None)[0].text, "new");
        queue.splice(&json!({ "start": 0, "removedCount": 1, "inserted": [] }));
        assert_eq!(ids(&queue, None), ["b"]);
    }

    #[test]
    fn the_message_that_opens_a_turn_is_not_a_queue_row() {
        let mut queue = Queue::default();
        queue.splice(&json!({ "start": 0, "inserted": [message("a", "one")] }));
        assert!(ids(&queue, Some("rpc-a")).is_empty());
        assert_eq!(ids(&queue, Some("rpc-b")), ["a"]);
    }

    #[test]
    fn progress_notes_are_hidden_without_changing_the_inbox_positions() {
        let mut queue = Queue::default();
        let mut note = message("note", "Continue the work");
        note["source"] = json!({"kind":"progress-continuation", "turn":4});
        queue.splice(&json!({"start":0,"inserted":[note, message("a", "Please run the tests")]}));
        assert_eq!(ids(&queue, None), ["a"]);
        queue.splice(&json!({"start":0,"removedCount":1,"inserted":[]}));
        assert_eq!(ids(&queue, None), ["a"]);
    }

    #[test]
    fn a_window_without_the_insertion_leaves_no_stale_rows() {
        let mut queue = Queue::default();
        queue.splice(&json!({ "start": 2, "removedCount": 1, "inserted": [message("c", "x")] }));
        assert_eq!(ids(&queue, None), ["c"]);
        queue.delivered("c");
        assert!(ids(&queue, None).is_empty());
    }

    #[test]
    fn only_text_messages_are_editable() {
        let mut wire = message("a", "look");
        wire["content"].as_array_mut().unwrap().push(json!({
            "type": "file", "attachment": { "name": "notes.md", "bytes": 2048 },
        }));
        let row = Queued::from_wire(&wire).unwrap();
        assert!(!row.editable);
        assert_eq!(row.text, "look");
        assert_eq!(row.files, [("notes.md".into(), 2048)]);
    }
}
