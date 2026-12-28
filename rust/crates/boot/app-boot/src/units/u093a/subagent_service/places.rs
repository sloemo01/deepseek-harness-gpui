//! Waiting for a place when a chat starts more subagents than may work at once.

use super::{ChildRecord, NativeSubagentService};
use dsh_core::ids::SessionId;
use dsh_core_agent::Agent;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::{Mutex as AsyncMutex, Notify};
use dsh_prelude::tokio::time::timeout;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// How many of a chat's subagents work even while the system is short of
/// memory, so that the chat gets on.
const ALWAYS: usize = 8;
/// How many subagents of a chat start at the same time. The plugins hear of
/// each one before its first model request, and answer one call at a time:
/// with thousands at once their answers come too late.
pub(super) const STARTING: usize = 24;
/// A place can come free without a subagent of this process ending.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Places {
    /// A subagent ended or got to its model, or the limit changed.
    pub(super) freed: Notify,
    /// Starts that wait, in order, per chat.
    lines: Mutex<HashMap<SessionId, Weak<AsyncMutex<()>>>>,
}

impl Places {
    fn line(&self, chat: SessionId) -> Arc<AsyncMutex<()>> {
        let mut lines = self.lines.lock().expect("subagent lines poisoned");
        lines.retain(|_, line| line.strong_count() > 0);
        if let Some(line) = lines.get(&chat).and_then(Weak::upgrade) {
            return line;
        }
        let line = Arc::default();
        lines.insert(chat, Arc::downgrade(&line));
        line
    }
}

/// Whether a message of the person waits for the next step of `chat`, which
/// begins only after the tool calls of this one.
fn person_waits(chat: &Agent) -> bool {
    let unread = chat.inbox_state().next_step;
    unread
        .iter()
        .any(|message| message.as_value()["source"]["kind"] == "user")
}

impl NativeSubagentService {
    /// Whether the tree of `agent` can begin another child now.
    pub fn has_place(&self, agent: &Arc<Agent>) -> bool {
        self.may_grow(agent) && self.starting_in_tree(&self.root_id_for(agent)) < STARTING
    }

    /// Whether the tree of `agent` can take another working child.
    pub fn may_grow(&self, agent: &Arc<Agent>) -> bool {
        let working = self.active_in_tree(&self.root_id_for(agent));
        let short = || {
            self.residency
                .get()
                .is_some_and(|residency| residency.short_of_memory())
        };
        working < self.max_active() && (working < ALWAYS || !short())
    }

    fn starting_in_tree(&self, root: &SessionId) -> usize {
        let children = self.children.lock().expect("subagent children poisoned");
        children
            .values()
            .filter(|record| {
                !record.begun.load(Ordering::SeqCst) && record.root_id == *root && record.has_work()
            })
            .count()
    }

    /// Note when the first turn of `record` asks its model, or ends before.
    pub(super) fn follow_beginning(self: &Arc<Self>, record: &Arc<ChildRecord>) {
        let (service, child) = (Arc::downgrade(self), Arc::downgrade(record));
        record.agent.session().observe(Arc::new(move |event| {
            if !matches!(event.kind.as_str(), "request/header" | "turn/end") {
                return;
            }
            if let (Some(service), Some(child)) = (service.upgrade(), child.upgrade())
                && !child.begun.swap(true, Ordering::SeqCst)
            {
                service.announce_places();
            }
        }));
    }

    /// Hear that a subagent that waits may find a place now. The observer must
    /// not wait.
    pub fn observe_places(&self, observer: impl Fn() + Send + Sync + 'static) {
        self.place_observers
            .lock()
            .expect("subagent place observers poisoned")
            .push(Arc::new(observer));
    }

    pub(super) fn announce_places(&self) {
        self.places.freed.notify_waiters();
        let observers = self
            .place_observers
            .lock()
            .expect("subagent place observers poisoned")
            .clone();
        for observer in observers {
            observer();
        }
    }

    /// Like [`Self::start_activation`], for a tool call. When every place is
    /// taken, a call of the chat itself waits for one, where the TypeScript
    /// host refuses it. A subagent holds a place itself, so its calls are
    /// refused: all of them could wait for each other.
    pub async fn start_when_free(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
    ) -> Result<Value, String> {
        let is_chat = self
            .root_of(parent.clone())
            .is_ok_and(|root| Arc::ptr_eq(&root, &parent));
        let turn = parent.active_turn();
        if !is_chat || turn.is_none() || request["delivery"] != "parent" {
            return self.start_activation(parent, request).await;
        }
        let line = self.places.line(parent.id());
        // Starts run side by side until one has to wait.
        let mut first = None;
        loop {
            // Stopping the chat also ends subagents, whose places would go to
            // the starts that still wait.
            if parent.active_turn() != turn {
                return Err("the turn that asked for this subagent has ended".to_owned());
            }
            if self.has_place(&parent) && (first.is_some() || line.try_lock().is_ok()) {
                match self.start_activation(parent.clone(), request.clone()).await {
                    // Another start of the tree took the place meanwhile.
                    Err(_) if !self.may_grow(&parent) => continue,
                    started => return started,
                }
            }
            if first.is_none() {
                first = Some(line.lock().await);
                continue;
            }
            if !self.may_grow(&parent) && person_waits(&parent) {
                return Err(
                    "not started: every place for a subagent is taken, and the user sent a message; \
                     read it, and start this subagent again when others have finished"
                        .to_owned(),
                );
            }
            let _ = timeout(LOOK_AGAIN, self.places.freed.notified()).await;
        }
    }
}
