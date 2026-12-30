//! After Stop the waiting messages stay where they are. The main button of the
//! empty composer sends them on through `session/resumeQueue`.

use dsh_client_ui_conversation::units::u119c::InputBarFacts;
use dsh_ui_prelude::Catalog;
use gpui::{App, Context, SharedString, Window};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use super::activity::TurnOutcome;
use crate::transport;

/// The `inbox` projection. The strip is built from the loaded events only,
/// so it can lack messages which the Host knows to be waiting.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(super) struct Waiting {
    #[serde(default, rename = "next-turn")]
    next_turn: Vec<Value>,
    #[serde(default, rename = "next-step")]
    next_step: Vec<Value>,
}

impl Waiting {
    /// A message for the next turn, or one a person steered that was not read.
    /// Notes of DSH itself for the next step send nothing on their own.
    fn any(&self) -> bool {
        fn kind(message: &Value) -> Option<&str> {
            message.pointer("/source/kind").and_then(Value::as_str)
        }
        self.next_turn
            .iter()
            .any(|message| !super::context_row::is_progress_source(kind(message)))
            || self
                .next_step
                .iter()
                .any(|message| kind(message) == Some("user"))
    }
}

/// A value this version cannot read counts as none, and the others stay.
pub(super) fn read_waiting<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<Waiting>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(value)?).ok())
}

/// Button name and failure notice, from the original's dictionaries.
fn copy(language: &str) -> (&'static str, &'static str) {
    match language {
        "zh" => ("继续发送队列", "继续发送失败，请重试"),
        "ja" => (
            "キューを再開",
            "キューの再開に失敗しました。再試行してください。",
        ),
        "es" => (
            "Reanudar cola",
            "No se pudo reanudar la cola. Inténtalo de nuevo.",
        ),
        "fr" => (
            "Reprendre la file",
            "Échec de la reprise de la file. Réessayez.",
        ),
        "de" => (
            "Warteschlange fortsetzen",
            "Warteschlange konnte nicht fortgesetzt werden. Erneut versuchen.",
        ),
        "ru" => (
            "Возобновить очередь",
            "Не удалось возобновить очередь. Попробуйте снова.",
        ),
        "pt" => ("Retomar fila", "Falha ao retomar a fila. Tente novamente."),
        _ => ("Resume queue", "Failed to resume queue. Try again."),
    }
}

fn language(cx: &App) -> &'static str {
    cx.global::<Catalog>().locale().code()
}

impl Hero {
    /// Whether the chat stands still after a Stop or a failure with messages
    /// left. After a turn that completed, the Host takes the next one itself,
    /// so the button must not show in between.
    fn queue_can_resume(&self) -> bool {
        let activity = &self.turn.activity;
        let halted = activity.settled().is_some_and(|turn| {
            matches!(
                activity.outcome(turn),
                Some(TurnOutcome::Stopped | TurnOutcome::Error { .. })
            )
        });
        halted
            && (!self.queued_rows().is_empty()
                || self
                    .turn
                    .projections
                    .borrow()
                    .inbox
                    .as_ref()
                    .is_some_and(Waiting::any))
    }

    pub(super) fn queue_resume_facts(&self, facts: &mut InputBarFacts, cx: &App) {
        facts.resume_available = self.turn.session.is_some() && self.queue_can_resume();
        facts.resuming_queue = self.dock.queue.resuming;
        facts.resume_label = copy(language(cx)).0.into();
    }

    /// Ask the Host to go on with the waiting messages. It sends each one once,
    /// however often it is asked.
    pub(super) fn resume_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.dock.queue.resuming {
            return;
        }
        self.dock.queue.resuming = true;
        self.sync_composer(window, cx);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary_result::<Value>(
                "session/resumeQueue",
                json!({ "request": { "sessionId": session } }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_deref() != Some(&session) {
                    return;
                }
                hero.dock.queue.resuming = false;
                if result.is_err() {
                    let text = SharedString::from(copy(language(cx)).1);
                    hero.show_composer_toast(text, window, cx);
                }
                hero.sync_composer(window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn only_a_stopped_or_failed_chat_offers_its_waiting_messages(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(Hero::new);
        let waiting = (
            "agent/inbox/spliced",
            json!({"target": "next-turn", "start": 0, "removedCount": 0,
            "inserted": [{"id": "w", "role": "user", "content": [{"type": "text", "text": "later"}],
                "source": {"kind": "user"}}]}),
        );
        for (kind, offered) in [("aborted", true), ("error", true), ("completed", false)] {
            // Once with the message in the loaded events, once known to the Host alone.
            for loaded in [true, false] {
                let mut events = vec![("turn/start", json!({"turn": 1}))];
                events.extend(loaded.then(|| waiting.clone()));
                events.push((
                    "turn/end",
                    json!({"turn": 1, "reason": {"kind": kind, "error": {}}}),
                ));
                let records: Vec<_> = (1..)
                    .zip(&events)
                    .map(|(seq, (kind, data))| {
                        json!({"type": "event", "event":
                            {"seq": seq, "time": seq, "type": kind, "surfaceOp": "append", "data": data}})
                    })
                    .collect();
                chat.update_in(cx, |chat, window, cx| {
                    chat.turn = super::super::Turn::new();
                    chat.turn.session = Some("s".into());
                    chat.receive_session(
                        json!({"type": "snapshot", "cursor": records.len(), "hasMore": false,
                            "records": records, "projections": {}}),
                        window,
                        cx,
                    );
                    if !loaded {
                        assert!(!chat.queue_can_resume(), "{kind}: nothing waits");
                        chat.turn.projections.borrow_mut().inbox = Some(
                            serde_json::from_value(
                                json!({"next-turn": [{"source": {"kind": "user"}}]}),
                            )
                            .unwrap(),
                        );
                    }
                    assert_eq!(chat.queue_can_resume(), offered, "{kind}, loaded: {loaded}");
                });
            }
        }
    }

    #[test]
    fn a_note_of_dsh_alone_is_nothing_to_send_on() {
        let waiting = |value: Value| serde_json::from_value::<Waiting>(value).unwrap().any();
        let message = |kind: &str| json!({ "source": { "kind": kind } });
        assert!(!waiting(json!({})));
        assert!(!waiting(
            json!({ "next-turn": [], "next-step": [message("job")] })
        ));
        assert!(waiting(json!({ "next-turn": [message("user")] })));
        assert!(waiting(json!({ "next-step": [message("user")] })));
    }
}
