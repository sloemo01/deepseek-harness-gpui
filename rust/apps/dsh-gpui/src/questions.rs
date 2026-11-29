use std::collections::BTreeMap;

use dsh_client_ui_core::interaction::{
    RemoteEventDownlink, parse_remote_event_downlink, remote_event_rejection_args,
    remote_event_result_args,
};
use dsh_client_ui_user_questions::units::{
    u123b::{QuestionComposerEntity, create_question_draft_store},
    u123c::{PendingQuestion, QuestionItem, QuestionWaterfallRejection, create_waterfall_request},
};
use dsh_ui_prelude::gpui::{AppContext, Context, Entity};
use serde_json::{Value, json};

use crate::HarnessShell;

#[derive(Default)]
pub(super) struct Questions {
    client_id: Option<String>,
    pending: BTreeMap<String, (PendingQuestion, Entity<QuestionComposerEntity>)>,
}

impl Questions {
    pub(super) fn composer(&self, session_id: &str) -> Option<Entity<QuestionComposerEntity>> {
        self.pending
            .values()
            .find(|(card, _)| card.session_id == session_id)
            .map(|(_, composer)| composer.clone())
    }

    fn remove(&mut self, event_id: &str) {
        if let Some((card, _)) = self.pending.remove(event_id) {
            card.close();
            card.delegate();
        }
    }

    fn reset(&mut self, client_id: Option<String>) {
        for (_, (card, _)) in std::mem::take(&mut self.pending) {
            card.close();
            card.delegate();
        }
        self.client_id = client_id;
    }
}

pub(super) fn apply(shell: &mut HarnessShell, value: Value, cx: &mut Context<HarnessShell>) {
    let frame = parse_remote_event_downlink(&value);
    match frame {
        Err(_) if value.is_null() => shell.questions.reset(None),
        Ok(RemoteEventDownlink::Ready { client_id }) => shell.questions.reset(Some(client_id)),
        Ok(RemoteEventDownlink::Cancel { event_id }) => shell.questions.remove(&event_id),
        Ok(RemoteEventDownlink::Waterfall(event)) => {
            let Some(client_id) = shell.questions.client_id.clone() else {
                return;
            };
            let event_id = event.event_id;
            if shell.questions.pending.contains_key(&event_id) {
                return;
            }
            let bridge = shell.host_bridge.clone();
            let questions =
                serde_json::from_value::<Vec<QuestionItem>>(event.request["questions"].clone());
            let next = json!({ "clientId": client_id, "eventId": event_id, "outcome": { "kind": "next" } });
            if event.event != "user-questions/request"
                || !matches!(&questions, Ok(items) if !items.is_empty())
            {
                cx.spawn(async move |_, _| {
                    let _ = bridge.rpc_local_object("$events/result", next).await;
                })
                .detach();
                return;
            }
            let mut card = PendingQuestion::new(
                &event.agent_id,
                questions.expect("valid questions"),
                event.request["callId"].as_str().map(str::to_owned),
                None,
                None,
            );
            card.dismissal = dsh_client_ui_user_questions::units::u123c::QuestionDismissal::Cancel;
            let detached = card.clone();
            let request = create_waterfall_request(None, None, move |channel| {
                detached.detach_waterfall(&channel);
            });
            card.attach_waterfall(request.channel);
            let store = create_question_draft_store().create(Some(&card.session_id));
            let locale = cx.global::<crate::Catalog>().locale();
            let composer =
                cx.new(|cx| QuestionComposerEntity::new(card.clone(), store, locale, cx));
            shell
                .questions
                .pending
                .insert(event_id.clone(), (card, composer));
            cx.spawn(async move |shell, cx| {
                let result = request.result.await;
                let current = shell
                    .update(cx, |shell, _| {
                        shell.questions.client_id.as_deref() == Some(client_id.as_str())
                            && shell.questions.pending.contains_key(&event_id)
                    })
                    .unwrap_or(false);
                if !current {
                    return;
                }
                let args = match result {
                    Ok(answer) => remote_event_result_args(&client_id, &event_id, json!(answer)),
                    Err(error) => match error.as_ref() {
                        QuestionWaterfallRejection::Delegated => next,
                        QuestionWaterfallRejection::UserQuestion(error) => {
                            remote_event_rejection_args(
                                &client_id,
                                &event_id,
                                error.code.as_str(),
                                &error.message,
                            )
                        }
                    },
                };
                if let Err(error) = bridge.rpc_local_object("$events/result", args).await {
                    eprintln!("desktop question settlement failed: {}", error.message);
                }
                let _ = shell.update(cx, |shell, cx| {
                    shell.questions.remove(&event_id);
                    cx.notify();
                });
            })
            .detach();
        }
        _ => return,
    }
    cx.notify();
}
