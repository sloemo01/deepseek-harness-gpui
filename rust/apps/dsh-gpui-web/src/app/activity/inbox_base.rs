//! The messages that wait, as the Host sends them with a chat. The event that
//! queued one can lie before the loaded page.

use std::rc::Rc;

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
        for (id, waiting) in self.steering.pending.iter_mut().flatten() {
            let Some(waiting) = waiting else { continue };
            waiting.time = seen
                .pending
                .iter()
                .flatten()
                .find(|(seen, _)| seen == id)
                .and_then(|(_, seen)| seen.as_ref()?.time);
        }
    }
}

impl Activity {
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
        self.queue = base.queue.clone();
        self.steering_inbox.pending = base.steering.pending.clone();
        self.inbox_adopted = true;
    }

    /// The base, while no event after it arrived.
    pub(super) fn unadopted_inbox(&self) -> Option<&InboxBase> {
        self.inbox_base.as_deref().filter(|_| !self.inbox_adopted)
    }
}
