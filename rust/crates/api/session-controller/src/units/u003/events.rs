//! Conversation-facing contiguous event window.
//!
//! The TypeScript implementation uses a persistent concat tree for cheap
//! prepend/append publication.  Rust keeps the same externally visible delta,
//! ordering, revision, and settlement semantics with a contiguous event vector.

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
        entries: Vec<SessionEventLikeEntry>,
    },
    Prepend {
        entries: Vec<SessionEventLikeEntry>,
    },
    Append {
        entries: Vec<SessionEventLikeEntry>,
    },
    SettleAssistant {
        attempt_id: LlmAttemptId,
        entry: Option<SessionWireEvent>,
    },
}

/// Current contiguous event window and its latest synchronous delta.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionEventWindow {
    pub entries: Vec<SessionEventLikeEntry>,
    pub has_more: bool,
    pub revision: u64,
    pub change: SessionEventChange,
}

impl Default for SessionEventWindow {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            has_more: false,
            revision: 0,
            change: SessionEventChange::Replace {
                entries: Vec::new(),
            },
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum SessionEventWindowUpdate {
    Unchanged,
    TransientTail {
        revision: u64,
        entries: Vec<SessionEventLikeEntry>,
    },
    Snapshot(SessionEventWindow),
}

#[derive(Default)]
struct EventSourceInner {
    snapshot: SessionEventWindow,
    last_non_transient_revision: u64,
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

    /// Read the suffix since a published revision if only transient appends
    /// intervened; settlement and history changes require resynchronization.
    pub fn update_since(&self, revision: u64) -> SessionEventWindowUpdate {
        let inner = self.inner.read().expect("event source lock poisoned");
        let current = &inner.snapshot;
        if revision == current.revision {
            return SessionEventWindowUpdate::Unchanged;
        }
        if revision >= inner.last_non_transient_revision
            && let Some(count) = current.revision.checked_sub(revision)
            && let Ok(count) = usize::try_from(count)
            && let Some(start) = current.entries.len().checked_sub(count)
        {
            return SessionEventWindowUpdate::TransientTail {
                revision: current.revision,
                entries: current.entries[start..].to_vec(),
            };
        }
        SessionEventWindowUpdate::Snapshot(current.clone())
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
        self.publish(
            Some(has_more),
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
        self.publish(
            Some(has_more),
            SessionEventChange::Prepend {
                entries: entries.clone(),
            },
            |snapshot| {
                let mut next = entries;
                next.extend(snapshot.entries.iter().cloned());
                snapshot.entries = next;
            },
        );
    }

    /// Append one contiguous live entry.
    pub fn append(&self, entry: SessionEventLikeEntry) {
        let entries = vec![entry.clone()];
        self.publish_with_current_has_more(SessionEventChange::Append { entries }, |snapshot| {
            snapshot.entries.push(entry);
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
                snapshot.entries.retain(|candidate| match candidate {
                    SessionEventLikeEntry::Transient(event) => &event.data.attempt_id != attempt_id,
                    SessionEventLikeEntry::Event(_) => true,
                });
                if let Some(entry) = entry {
                    let position = snapshot
                        .entries
                        .iter()
                        .position(|candidate| candidate.seq() > entry.seq as f64);
                    match position {
                        Some(index) => snapshot
                            .entries
                            .insert(index, SessionEventLikeEntry::Event(entry)),
                        None => snapshot.entries.push(SessionEventLikeEntry::Event(entry)),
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
        self.publish(None, change, mutate);
    }

    fn publish(
        &self,
        has_more: Option<bool>,
        change: SessionEventChange,
        mutate: impl FnOnce(&mut SessionEventWindow),
    ) {
        let listeners = {
            let mut inner = self.inner.write().expect("event source lock poisoned");
            mutate(&mut inner.snapshot);
            if let Some(has_more) = has_more {
                inner.snapshot.has_more = has_more;
            }
            inner.snapshot.revision += 1;
            if !matches!(
                &change,
                SessionEventChange::Append { entries }
                    if matches!(entries.as_slice(), [SessionEventLikeEntry::Transient(_)])
            ) {
                inner.last_non_transient_revision = inner.snapshot.revision;
            }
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

    #[test]
    fn coalesced_transient_updates_read_only_the_new_suffix_until_settlement() {
        let source = MutableSessionEventSource::new();
        source.replace(Vec::new(), true);
        let attempt = LlmAttemptId::from("attempt");
        let entry = |seq| {
            SessionEventLikeEntry::Transient(AssistantLiveChunkEvent::new(
                seq,
                0,
                attempt.clone(),
                1,
                1,
                json!({"type": "reasoning-delta", "index": 0, "text": "delta"}),
            ))
        };
        source.append(entry(1.1));
        source.append(entry(1.2));
        source.append(entry(1.3));
        assert_eq!(
            source.update_since(2),
            SessionEventWindowUpdate::TransientTail {
                revision: 4,
                entries: vec![entry(1.2), entry(1.3)],
            }
        );
        assert_eq!(source.update_since(4), SessionEventWindowUpdate::Unchanged);
        source.settle_assistant(&attempt, None);
        source.append(entry(2.1));
        let SessionEventWindowUpdate::Snapshot(window) = source.update_since(4) else {
            panic!("settlement must invalidate the previous append suffix");
        };
        assert!(window.has_more);
        assert_eq!(window.entries, vec![entry(2.1)]);
        assert_eq!(window.revision, 6);
    }
}
