//! Durable review records, pending-review drafts, and uncertain outgoing writes.

use serde::{Deserialize, Serialize};

use super::review::{ReviewSelection, ReviewSource};
use crate::units::u044::types::{ForgeReviewEvent, ForgeReviewRequest};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ReviewRecord {
    Agent {
        selection: ReviewSelection,
    },
    Published {
        selection: ReviewSelection,
        url: String,
    },
}

impl ReviewRecord {
    pub fn selection(&self) -> &ReviewSelection {
        match self {
            Self::Agent { selection } | Self::Published { selection, .. } => selection,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewThread {
    Pending {
        key: u64,
        selection: ReviewSelection,
    },
    Agent {
        key: u64,
        selection: ReviewSelection,
    },
    Published {
        key: u64,
        selection: ReviewSelection,
        url: String,
    },
}

impl ReviewThread {
    pub fn key(&self) -> u64 {
        match self {
            Self::Pending { key, .. } | Self::Agent { key, .. } | Self::Published { key, .. } => {
                *key
            }
        }
    }
    pub fn selection(&self) -> &ReviewSelection {
        match self {
            Self::Pending { selection, .. }
            | Self::Agent { selection, .. }
            | Self::Published { selection, .. } => selection,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileReviewState {
    pub threads: Vec<ReviewThread>,
    pub locked: bool,
    pub error: Option<ReviewQueueError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewQueueError {
    Load,
    Save,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewQueueState {
    pub comments: Vec<ReviewSelection>,
    #[serde(default)]
    pub records: Vec<ReviewRecord>,
    pub body: String,
    pub event: ForgeReviewEvent,
    pub uncertain: Option<ForgeReviewRequest>,
    #[serde(skip)]
    pub error: Option<ReviewQueueErrorSerde>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewQueueErrorSerde {
    Load,
    Save,
}

impl Default for ReviewQueueState {
    fn default() -> Self {
        Self {
            comments: vec![],
            records: vec![],
            body: String::new(),
            event: ForgeReviewEvent::Comment,
            uncertain: None,
            error: None,
        }
    }
}

/// Persistence boundary replacing browser `localStorage` in the native implementation.
pub trait KeyValueStore {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&mut self, key: &str, value: &str) -> Result<(), String>;
    fn remove(&mut self, key: &str) -> Result<(), String>;
}

/// One review tab's drafts and records, retained until its occurrence closes.
pub struct ReviewQueue<S: KeyValueStore> {
    key: String,
    store: S,
    closed: bool,
    state: ReviewQueueState,
    listeners: Vec<Box<dyn FnMut() + Send>>,
}

impl<S: KeyValueStore> ReviewQueue<S> {
    pub fn new(key: impl Into<String>, store: S) -> Self {
        let key = key.into();
        let (state, load_error) = match store.get(&key) {
            Some(raw) => match serde_json::from_str::<ReviewQueueState>(&raw) {
                Ok(state) => (state, false),
                Err(_) => (ReviewQueueState::default(), true),
            },
            None => (ReviewQueueState::default(), false),
        };
        let mut state = state;
        if load_error {
            state.error = Some(ReviewQueueErrorSerde::Load)
        }
        Self {
            key,
            store,
            closed: false,
            state,
            listeners: vec![],
        }
    }

    pub fn snapshot(&self) -> &ReviewQueueState {
        &self.state
    }

    pub fn subscribe(&mut self, listener: Box<dyn FnMut() + Send>) {
        self.listeners.push(listener);
    }

    fn emit(&mut self) {
        for listener in &mut self.listeners {
            listener()
        }
    }

    /// Clear this tab's records and refuse later completions.
    pub fn close(&mut self) -> bool {
        self.closed = true;
        self.state = ReviewQueueState::default();
        self.emit();
        self.listeners.clear();
        self.store.remove(&self.key).is_ok()
    }

    /// Add or replace a pending comment occurrence.
    pub fn add(&mut self, selection: ReviewSelection) -> bool {
        self.settled(|state| {
            let same = |item: &&mut ReviewSelection| same_occurrence(item, &selection);
            if let Some(existing) = state.comments.iter_mut().find(same) {
                *existing = selection;
            } else {
                state.comments.push(selection);
            }
        })
    }

    /// Edit one pending occurrence by zero-based position; `None` removes it.
    pub fn edit(&mut self, index: usize, body: Option<String>) -> bool {
        if index >= self.state.comments.len() {
            return false;
        }
        self.settled(|state| match body {
            Some(body) => state.comments[index].comment.body = body,
            None => {
                state.comments.remove(index);
            }
        })
    }

    /// Keep a comment the chat accepted at the lines it was written on.
    pub fn record_agent(&mut self, selection: ReviewSelection) -> bool {
        self.save(|state| state.records.push(ReviewRecord::Agent { selection }))
    }

    /// Keep a published comment, and settle its write in the same save.
    pub fn published(&mut self, selection: ReviewSelection, url: String) -> bool {
        self.save(|state| {
            state.uncertain = None;
            state
                .records
                .push(ReviewRecord::Published { selection, url });
        })
    }

    /// Forget the record at `index`, for `restore_record`. A published comment
    /// stays on the code host. `None` when there is none or it was not saved.
    pub fn remove_record(&mut self, index: usize) -> Option<ReviewRecord> {
        let record = self.state.records.get(index)?.clone();
        self.save(|state| {
            state.records.remove(index);
        })
        .then_some(record)
    }

    /// Put a removed record back where it was, or after those that are left.
    pub fn restore_record(&mut self, index: usize, record: ReviewRecord) -> bool {
        self.save(|state| {
            let index = index.min(state.records.len());
            state.records.insert(index, record);
        })
    }

    pub fn summarize(&mut self, body: String, event: ForgeReviewEvent) -> bool {
        self.settled(|state| {
            state.body = body;
            state.event = event;
        })
    }

    /// Persist the outgoing request before network dispatch.
    pub fn begin(&mut self, request: ForgeReviewRequest) -> bool {
        self.settled(|state| state.uncertain = Some(request))
    }

    /// Clear the write after a known result or explicit reconciliation. A
    /// review that was submitted takes its summary and comments along, which
    /// `url` keeps as records.
    pub fn finish(&mut self, submitted: bool, url: Option<&str>) -> bool {
        self.save(|state| {
            if !submitted {
                state.uncertain = None;
                return;
            }
            let mut records = std::mem::take(&mut state.records);
            if let Some(url) = url {
                let comments = std::mem::take(&mut state.comments).into_iter();
                records.extend(comments.map(|selection| ReviewRecord::Published {
                    selection,
                    url: url.to_owned(),
                }));
            }
            *state = ReviewQueueState {
                records,
                ..ReviewQueueState::default()
            };
        })
    }

    /// Comments of one file, pending first in insertion order and then retained records.
    pub fn file_comments(&self, path: &str) -> Vec<ReviewSelection> {
        self.state
            .comments
            .iter()
            .filter(|item| item.comment.path == path)
            .cloned()
            .chain(self.state.records.iter().filter_map(|record| match record {
                ReviewRecord::Agent { selection } | ReviewRecord::Published { selection, .. }
                    if selection.comment.path == path =>
                {
                    Some(selection.clone())
                }
                _ => None,
            }))
            .collect()
    }

    /// Change what waits, unless the outcome of a write is not known.
    fn settled(&mut self, change: impl FnOnce(&mut ReviewQueueState)) -> bool {
        self.state.uncertain.is_none() && self.save(change)
    }

    /// Apply a change once it is stored. Otherwise the state stays as it was.
    fn save(&mut self, change: impl FnOnce(&mut ReviewQueueState)) -> bool {
        if self.closed || self.state.error == Some(ReviewQueueErrorSerde::Load) {
            return false;
        }
        let mut next = self.state.clone();
        next.error = None;
        change(&mut next);
        let stored =
            serde_json::to_string(&next).is_ok_and(|json| self.store.set(&self.key, &json).is_ok());
        if stored {
            self.state = next;
        } else {
            self.state.error = Some(ReviewQueueErrorSerde::Save);
        }
        self.emit();
        stored
    }
}

fn same_occurrence(left: &ReviewSelection, right: &ReviewSelection) -> bool {
    left.comment.path == right.comment.path
        && left.comment.side == right.comment.side
        && left.comment.start_line == right.comment.start_line
        && left.comment.end_line == right.comment.end_line
        && same_source(&left.source, &right.source)
}

/// Compare review identity while allowing records from an older head to remain visible.
pub fn same_source(left: &ReviewSource, right: &ReviewSource) -> bool {
    match (left, right) {
        (
            ReviewSource::Change {
                url: a,
                commits: ac,
                ..
            },
            ReviewSource::Change {
                url: b,
                commits: bc,
                ..
            },
        ) => a == b && ac == bc,
        (
            ReviewSource::Local {
                scope: a,
                base_ref: ar,
                commits: ac,
                head: ah,
                ..
            },
            ReviewSource::Local {
                scope: b,
                base_ref: br,
                commits: bc,
                head: bh,
                ..
            },
        ) => {
            a == b
                && ar == br
                && ac == bc
                && ah.as_ref().map(|head| head.key.as_str())
                    == bh.as_ref().map(|head| head.key.as_str())
        },
        _ => false,
    }
}

#[derive(Default)]
pub struct MemoryStore(pub std::collections::HashMap<String, String>);
impl KeyValueStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
    fn remove(&mut self, key: &str) -> Result<(), String> {
        self.0.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::review::{ReviewComment, ReviewHead, ReviewSource};
    use super::*;
    use crate::units::u044::types::DiffSide;
    fn sel() -> ReviewSelection {
        ReviewSelection {
            source: ReviewSource::Local {
                scope: "unstaged".into(),
                base: None,
                base_ref: None,
                commits: None,
                head: None,
            },
            comment: ReviewComment {
                path: "x".into(),
                side: DiffSide::R,
                start_line: 1,
                end_line: 1,
                hunk: "@@".into(),
                body: String::new(),
            },
        }
    }
    #[test]
    fn persists_begin_and_finish() {
        let mut q = ReviewQueue::new("k", MemoryStore::default());
        assert!(q.add(sel()));
        assert!(q.summarize("b".into(), ForgeReviewEvent::Approve));
    }

    /// A store that refuses once `full`.
    #[derive(Default)]
    struct Full(MemoryStore, bool);
    impl KeyValueStore for Full {
        fn get(&self, key: &str) -> Option<String> {
            self.0.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
            if self.1 {
                return Err("full".into());
            }
            self.0.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), String> {
            self.0.remove(key)
        }
    }

    fn at(line: u32) -> ReviewSelection {
        let mut selection = sel();
        selection.comment.end_line = line;
        selection
    }

    fn lines<S: KeyValueStore>(queue: &ReviewQueue<S>) -> Vec<u32> {
        let records = queue.snapshot().records.iter();
        records
            .map(|record| record.selection().comment.end_line)
            .collect()
    }

    #[test]
    fn a_removed_record_returns_to_its_place() {
        let mut queue = ReviewQueue::new("k", MemoryStore::default());
        assert!(queue.summarize("words".into(), ForgeReviewEvent::Approve));
        for line in 1..=3 {
            assert!(queue.record_agent(at(line)));
        }
        let removed = queue.remove_record(1).unwrap();
        assert_eq!(lines(&queue), [1, 3]);
        assert!(queue.restore_record(1, removed.clone()));
        assert_eq!(lines(&queue), [1, 2, 3]);
        for _ in 0..3 {
            queue.remove_record(0).unwrap();
        }
        assert!(queue.remove_record(0).is_none());
        assert!(queue.restore_record(7, removed));
        assert_eq!(lines(&queue), [2]);
        assert_eq!(queue.snapshot().body, "words");
    }

    /// A publication clears its write and leaves the summary.
    #[test]
    fn a_published_comment_is_kept() {
        let mut queue = ReviewQueue::new("k", MemoryStore::default());
        assert!(queue.summarize("words".into(), ForgeReviewEvent::Comment));
        let request = serde_json::json!({
            "kind": "comment",
            "headSha": "a",
            "comment": {"path": "x", "side": "R", "startLine": 1, "endLine": 1, "body": "b"},
        });
        assert!(queue.begin(serde_json::from_value(request).unwrap()));
        assert!(!queue.summarize("other".into(), ForgeReviewEvent::Comment));
        assert!(queue.published(at(1), "https://example.com".into()));
        assert!(queue.snapshot().uncertain.is_none());
        assert_eq!(queue.snapshot().body, "words");
        assert_eq!(lines(&queue), [1]);
    }

    #[test]
    fn a_change_that_is_not_stored_is_not_shown() {
        let mut queue = ReviewQueue::new("k", Full::default());
        assert!(queue.record_agent(at(1)));
        queue.store.1 = true;
        assert!(queue.remove_record(0).is_none());
        assert!(!queue.record_agent(at(2)));
        assert_eq!(lines(&queue), [1]);
        assert_eq!(queue.snapshot().error, Some(ReviewQueueErrorSerde::Save));
        queue.store.1 = false;
        assert!(queue.record_agent(at(2)));
        assert_eq!(queue.snapshot().error, None);
    }

    fn local(head: Option<&str>, base_ref: Option<&str>) -> ReviewSource {
        ReviewSource::Local {
            scope: "branch".into(),
            base: None,
            base_ref: base_ref.map(str::to_owned),
            commits: None,
            head: head.map(|key| ReviewHead {
                key: key.into(),
                name: key.rsplit('/').next().unwrap_or(key).into(),
                root: None,
            }),
        }
    }

    #[test]
    fn a_local_comment_identity_includes_the_head_key() {
        assert!(same_source(&local(None, None), &local(None, None)));
        assert!(!same_source(&local(Some("refs/heads/a"), None), &local(None, None)));
        assert!(!same_source(
            &local(Some("refs/heads/a"), None),
            &local(Some("refs/heads/b"), None)
        ));
        assert!(!same_source(
            &local(Some("refs/heads/a"), Some("refs/heads/main")),
            &local(Some("refs/heads/a"), Some("refs/heads/next"))
        ));
        // The worktree location is not part of the identity, only the branch ref.
        let moved = ReviewSource::Local {
            scope: "branch".into(),
            base: None,
            base_ref: None,
            commits: None,
            head: Some(ReviewHead {
                key: "refs/heads/a".into(),
                name: "a".into(),
                root: Some("/repo/a".into()),
            }),
        };
        assert!(same_source(&local(Some("refs/heads/a"), None), &moved));
    }
}
