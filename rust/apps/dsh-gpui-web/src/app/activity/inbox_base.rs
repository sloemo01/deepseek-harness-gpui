//! The messages that wait, as the Host sends them with a chat. The event that
//! queued one can lie before the loaded page.

use std::{collections::HashMap, rc::Rc};

use serde_json::{Value, json};

use super::{Activity, SteeringInbox};
use crate::app::queue::Queue;

/// The Host's `inbox` projection, and the sequence it holds at.
pub(super) struct InboxBase {
    as_of: i64,
    pub(super) queue: Queue,
    pub(super) steering: SteeringInbox,
}

impl InboxBase {
    fn read(projections: &Value) -> Option<Self> {
        let as_of = projections["asOfSeq"].as_i64()?;
        let lanes = projections["values"]["inbox"].as_object()?;
        let all = |lane: &str| json!({ "start": 0, "inserted": lanes.get(lane) });
        let mut queue = Queue::default();
        queue.splice(&all("next-turn"));
        let mut steering = SteeringInbox::default();
        steering.splice(&all("next-step"), None);
        Some(Self {
            as_of,
            queue,
            steering,
        })
    }

    /// The projection has no send times. Take those the loaded events show.
    fn learn_times(&mut self, seen: &SteeringInbox) {
        let times: HashMap<_, _> = seen.pending.iter().flatten()
            .filter_map(|(id, waiting)| Some((id.as_str(), waiting.as_ref()?.time?)))
            .collect();
        for (id, waiting) in self.steering.pending.iter_mut().flatten() {
            let Some(waiting) = waiting else { continue };
            if let Some(&time) = times.get(id.as_str()) {
                waiting.time = Some(time);
            }
        }
    }
}

/// A small record before the first loaded row. It is never folded into the transcript.
#[derive(Clone, serde::Deserialize)]
pub(super) struct HistoryInboxRecord {
    #[serde(rename = "type")]
    kind: String,
    pub(super) seq: i64,
    time: i64,
    data: Value,
}

impl Activity {
    pub(super) fn seed_inbox_history(&mut self, prefix: &[HistoryInboxRecord]) {
        for event in prefix {
            let data = &event.data;
            match event.kind.as_str() {
                "agent/inbox/spliced" if data["target"] == "next-step" => {
                    for message in data["inserted"].as_array().into_iter().flatten() {
                        if let Some(request) = super::request_of(message) {
                            super::super::message_images::arrived(&request, &message["content"]);
                            self.requests.insert(request);
                        }
                    }
                    self.steering_inbox.splice(data, Some(event.time));
                }
                "agent/inbox/spliced" if data["target"] == "next-turn" => {
                    let left = self.queue.splice(data);
                    if self.unopened && data["outcome"] != "canceled" {
                        self.opening.extend(left.into_iter().filter(|row| row.by_person));
                    }
                }
                "turn/start" | "turn/end" => {
                    self.unopened = event.kind == "turn/start";
                    self.opening.clear();
                    self.steering_inbox.taken.clear();
                    self.steering_inbox.claimed.clear();
                    self.steering_inbox.first_human = None;
                    self.process_evidence = None;
                }
                "step/start" => self.unopened = false,
                "tool/call" | "llm/retry" | "assistant/message" => {
                    if let Some(turn) = data["turn"].as_u64() {
                        self.process_evidence = Some(turn);
                    }
                }
                "user/message" => {
                    if let Some(id) = data["id"].as_str() {
                        self.queue.delivered(id);
                        self.opening.retain(|row| row.id != id);
                        self.steering_inbox.taken.retain(|(taken, _)| taken != id);
                    }
                }
                _ => {}
            }
        }
    }

    /// A prepend can now show the insertion of a message from the Host baseline.
    pub(in crate::app) fn refresh_inbox_times(&mut self) {
        if !self.inbox_adopted && let Some(base) = self.inbox_base.as_mut().and_then(Rc::get_mut) {
            base.learn_times(&self.steering_inbox);
        }
    }

    /// Take what waits from the `projections` of a follow snapshot, after its
    /// records. A history page and an older Host have none.
    pub(in crate::app) fn set_inbox(&mut self, projections: &Value) {
        let base = InboxBase::read(projections).map(|mut base| {
            base.learn_times(&self.steering_inbox);
            Rc::new(base)
        });
        if let Some(steered) = projections["values"]["inbox"]["next-step"].as_array() {
            self.requests
                .extend(steered.iter().filter_map(super::request_of));
        }
        self.hold_inbox(base);
    }

    pub(super) fn hold_inbox(&mut self, base: Option<Rc<InboxBase>>) {
        self.inbox_base = base;
        self.inbox_adopted = false;
    }

    /// Up to the sequence of the base, the loaded events only replay what led
    /// to it. The first later one changes the base's lanes.
    pub(super) fn adopt_inbox(&mut self, event: &Value) {
        if self.inbox_adopted {
            return;
        }
        let Some(base) = &self.inbox_base else { return };
        if event["seq"].as_i64().is_none_or(|seq| seq <= base.as_of) {
            return;
        }
        self.refresh_inbox_times();
        let base = self.inbox_base.as_ref().expect("the inbox baseline was retained");
        self.queue = base.queue.clone();
        self.steering_inbox.pending = base.steering.pending.clone();
        self.inbox_adopted = true;
    }

    /// The base, while no event after it arrived.
    pub(super) fn unadopted_inbox(&self) -> Option<&InboxBase> {
        self.inbox_base.as_deref().filter(|_| !self.inbox_adopted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str) -> Value {
        json!({"id": id, "source": {"kind": "user"}, "content": [{"type": "text", "text": id}]})
    }

    fn seed(activity: &mut Activity, records: Vec<Value>) {
        let prefix: Vec<HistoryInboxRecord> = records.into_iter()
            .map(|value| serde_json::from_value(value).unwrap()).collect();
        activity.seed_inbox_history(&prefix);
    }

    #[test]
    fn an_older_page_learns_the_steering_send_time_without_changing_the_baseline() {
        let mut activity = Activity::default();
        activity.set_inbox(&json!({"asOfSeq": 30, "values": {"inbox": {
            "next-turn": [], "next-step": [message("waiting")],
        }}}));
        assert_eq!(activity.waiting_steering().next().unwrap().1.time, None);
        activity.clear();
        activity.apply(&json!({"type": "agent/inbox/spliced", "seq": 20, "time": 200,
            "data": {"target": "next-step", "start": 0, "inserted": [message("waiting")],
        }}));
        activity.refresh_inbox_times();
        assert_eq!(activity.waiting_steering().next().unwrap().1.time, Some(200));
        assert_eq!(activity.waiting_steering().count(), 1);
    }

    #[test]
    fn a_cut_keeps_the_message_claimed_at_the_turn_start() {
        let mut activity = Activity::default();
        seed(&mut activity, vec![json!({"type": "agent/inbox/spliced", "seq": 8, "time": 80,
            "data": {"target": "next-turn", "start": 0, "inserted": [message("unread")],
        }})]);
        activity.apply(&json!({"type": "turn/start", "seq": 10, "time": 100, "data": {"turn": 2}}));
        activity.apply(&json!({"type": "agent/inbox/spliced", "seq": 11, "time": 110,
            "data": {"target": "next-turn", "start": 0, "removedCount": 1, "inserted": [],
        }}));
        activity.apply(&json!({"type": "turn/end", "seq": 12, "time": 120,
            "data": {"turn": 2, "reason": {"kind": "aborted"}},
        }));
        assert_eq!(activity.unread[&2][0].id.as_ref(), "unread");
    }

    #[test]
    fn a_steer_claimed_before_the_page_retires_its_local_echo() {
        let mut activity = Activity::default();
        let mut steered = message("steer");
        steered["source"]["rpcId"] = json!("local-request");
        seed(&mut activity, vec![
            json!({"type": "agent/inbox/spliced", "seq": 8, "time": 80,
                "data": {"target": "next-step", "start": 0, "inserted": [steered]}}),
            json!({"type": "agent/inbox/spliced", "seq": 9, "time": 90,
                "data": {"target": "next-step", "start": 0, "removedCount": 1, "inserted": []}}),
        ]);
        activity.set_inbox(&json!({"asOfSeq": 9, "values": {"inbox": {"next-step": [], "next-turn": []}}}));
        assert_eq!(activity.waiting_steering().count(), 1, "only the Host's claimed steer is waiting");
        assert!(activity.observed("local-request"), "the optimistic echo is no longer needed");
        assert!(!activity.observed("a-different-request"));
    }

    #[test]
    fn a_cut_keeps_the_claim_that_places_an_admitted_steer_after_the_work() {
        let mut activity = Activity::default();
        activity.begin_leading_turn(3);
        seed(&mut activity, vec![
            json!({"type": "agent/inbox/spliced", "seq": 8, "time": 80,
                "data": {"target": "next-step", "start": 0, "inserted": [message("steer")]}}),
            json!({"type": "tool/call", "seq": 9, "time": 90, "data": {"turn": 3}}),
        ]);
        activity.apply(&json!({"type": "agent/inbox/spliced", "seq": 12, "time": 120,
            "data": {"target": "next-step", "start": 0, "removedCount": 1, "inserted": [],
        }}));
        activity.apply(&json!({"type": "user/message", "seq": 13, "time": 130,
            "surfaceOp": "append", "data": message("steer"),
        }));
        let steering = activity.steering(13).unwrap();
        assert_eq!(steering.turn, 3);
        assert!(steering.after_process && steering.batch_start);
    }
}
