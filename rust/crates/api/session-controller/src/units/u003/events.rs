//! Conversation-facing contiguous event window.
//!
//! The TypeScript implementation uses persistent immutable arrays for cheap
//! publication. Rust keeps the same externally visible delta, ordering,
//! revision, and settlement semantics with reference-counted immutable window
//! vectors; append/settlement mutate copy-on-write only while a consumer holds
//! an older snapshot.

use super::wire::{LlmAttemptId, SessionWireEvent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, RwLock};

pub type Listener = Arc<dyn Fn() + Send + Sync + 'static>;

/// Client-only live chunk presentation; `seq` orders the transient row between durable Session seqs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantLiveChunkEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub seq: f64,
    pub time: i64,
    pub data: AssistantLiveChunkData,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantLiveChunkData {
    pub attempt_id: LlmAttemptId,
    pub turn: u32,
    pub step: u32,
    pub chunk: Value,
}

impl AssistantLiveChunkEvent {
    pub fn new(
        seq: f64,
        time: i64,
        attempt_id: LlmAttemptId,
        turn: u32,
        step: u32,
        chunk: Value,
    ) -> Self {
        Self {
            event_type: "assistant/live-chunk".to_owned(),
            seq,
            time,
            data: AssistantLiveChunkData {
                attempt_id,
                turn,
                step,
                chunk,
            },
        }
    }
}

/// Client history entry retaining its coarse transport discriminator.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEventLikeEntry {
    Event(SessionWireEvent),
    Transient(AssistantLiveChunkEvent),
}

impl SessionEventLikeEntry {
    pub fn seq(&self) -> f64 {
        match self {
            Self::Event(event) => event.seq as f64,
            Self::Transient(event) => event.seq,
        }
    }

    pub fn event_type(&self) -> &str {
        match self {
            Self::Event(event) => &event.event_type,
            Self::Transient(event) => &event.event_type,
        }
    }

    pub fn as_event(&self) -> Option<&SessionWireEvent> {
        match self {
            Self::Event(event) => Some(event),
            Self::Transient(_) => None,
        }
    }
}

/// Exact delta that produced the latest event-window revision.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEventChange {
    Replace {
        entries: Arc<Vec<SessionEventLikeEntry>>,
    },
    Prepend {
        entries: Arc<Vec<SessionEventLikeEntry>>,
    },
    Append {
        entries: Arc<Vec<SessionEventLikeEntry>>,
    },
    SettleAssistant {
        attempt_id: LlmAttemptId,
        entry: Option<SessionWireEvent>,
    },
}

/// Current contiguous event window and its latest synchronous delta.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionEventWindow {
    pub entries: Arc<Vec<SessionEventLikeEntry>>,
    pub has_more: bool,
    pub revision: u64,
    pub change: SessionEventChange,
}

impl Default for SessionEventWindow {
    fn default() -> Self {
        Self {
            entries: Arc::new(Vec::new()),
            has_more: false,
            revision: 0,
            change: SessionEventChange::Replace {
                entries: Arc::new(Vec::new()),
            },
        }
    }
}

#[derive(Default)]
struct EventSourceInner {
    snapshot: SessionEventWindow,
    listeners: Vec<Listener>,
}

/// Session-owned event feed; every accepted window mutation publishes synchronously.
#[derive(Clone, Default)]
pub struct MutableSessionEventSource {
    inner: Arc<RwLock<EventSourceInner>>,
}

impl MutableSessionEventSource {
    pub fn new() -> Self {
        Self::default()
    }

    /// Current cached event-window snapshot.
    pub fn snapshot(&self) -> SessionEventWindow {
        self.inner
            .read()
            .expect("event source lock poisoned")
            .snapshot
            .clone()
    }

    /// Subscribe to synchronous window publication.
    pub fn subscribe(&self, listener: Listener) -> impl Fn() + use<> {
        self.inner
            .write()
            .expect("event source lock poisoned")
            .listeners
            .push(listener.clone());
        let inner = Arc::clone(&self.inner);
        move || {
            inner
                .write()
                .expect("event source lock poisoned")
                .listeners
                .retain(|candidate| !Arc::ptr_eq(candidate, &listener));
        }
    }

    /// Replace the complete contiguous window.
    pub fn replace(&self, entries: Vec<SessionEventLikeEntry>, has_more: bool) {
        let entries = Arc::new(entries);
        self.publish(
            has_more,
            SessionEventChange::Replace {
                entries: entries.clone(),
            },
            |snapshot| {
                snapshot.entries = entries;
            },
        );
    }

    /// Prepend one older contiguous page.
    pub fn prepend(&self, entries: Vec<SessionEventLikeEntry>, has_more: bool) {
        let entries = Arc::new(entries);
        self.publish(
            has_more,
            SessionEventChange::Prepend {
                entries: entries.clone(),
            },
            |snapshot| {
                let mut next = (*entries).clone();
                next.extend(snapshot.entries.iter().cloned());
                snapshot.entries = Arc::new(next);
            },
        );
    }

    /// Append one contiguous live entry.
    pub fn append(&self, entry: SessionEventLikeEntry) {
        let entries = Arc::new(vec![entry.clone()]);
        self.publish_with_current_has_more(SessionEventChange::Append { entries }, |snapshot| {
            Arc::make_mut(&mut snapshot.entries).push(entry);
        });
    }

    /// Replace one attempt's transient rows with its committed durable settlement.
    pub fn settle_assistant(&self, attempt_id: &LlmAttemptId, entry: Option<SessionWireEvent>) {
        self.publish_with_current_has_more(
            SessionEventChange::SettleAssistant {
                attempt_id: attempt_id.clone(),
                entry: entry.clone(),
            },
            |snapshot| {
                let entries = Arc::make_mut(&mut snapshot.entries);
                entries.retain(|candidate| match candidate {
                    SessionEventLikeEntry::Transient(event) => &event.data.attempt_id != attempt_id,
                    SessionEventLikeEntry::Event(_) => true,
                });
                if let Some(entry) = entry {
                    let position = entries
                        .iter()
                        .position(|candidate| candidate.seq() > entry.seq as f64);
                    match position {
                        Some(index) => entries.insert(index, SessionEventLikeEntry::Event(entry)),
                        None => entries.push(SessionEventLikeEntry::Event(entry)),
                    }
                }
            },
        );
    }

    fn publish_with_current_has_more(
        &self,
        change: SessionEventChange,
        mutate: impl FnOnce(&mut SessionEventWindow),
    ) {
        let has_more = self.snapshot().has_more;
        self.publish(has_more, change, mutate);
    }

    fn publish(
        &self,
        has_more: bool,
        change: SessionEventChange,
        mutate: impl FnOnce(&mut SessionEventWindow),
    ) {
        let listeners = {
            let mut inner = self.inner.write().expect("event source lock poisoned");
            mutate(&mut inner.snapshot);
            inner.snapshot.has_more = has_more;
            inner.snapshot.revision += 1;
            inner.snapshot.change = change;
            inner.listeners.clone()
        };
        for listener in listeners {
            listener();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn transient(seq: f64) -> SessionEventLikeEntry {
        SessionEventLikeEntry::Transient(AssistantLiveChunkEvent::new(
            seq,
            1_700_000_000_000,
            LlmAttemptId::new("attempt"),
            1,
            1,
            json!({ "type": "text-delta", "text": "x" }),
        ))
    }

    #[test]
    fn replace_shares_one_immutable_window_allocation_with_its_delta() {
        let source = MutableSessionEventSource::new();
        source.replace(vec![transient(1.0)], false);
        let snapshot = source.snapshot();
        let SessionEventChange::Replace { entries } = &snapshot.change else {
            panic!("replace publishes a replace delta");
        };
        assert!(Arc::ptr_eq(&snapshot.entries, entries));
    }

    #[test]
    fn append_preserves_prior_snapshots_without_rewriting_them() {
        let source = MutableSessionEventSource::new();
        source.append(transient(1.0));
        let first = source.snapshot();
        source.append(transient(2.0));
        let latest = source.snapshot();
        assert_eq!(first.entries.len(), 1);
        assert_eq!(latest.entries.len(), 2);
        assert_eq!(first.entries[0], latest.entries[0]);
        assert!(!Arc::ptr_eq(&first.entries, &latest.entries));
    }
}
