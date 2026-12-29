//! What filled the context of each Claude chat when Claude Code last told. The
//! files keep it for chats whose Claude Code has ended, also over a restart.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use dsh_subagent_subagent_claude_code::chat::context::Context;
use dsh_util_atomic_write::{WriteFileAtomicOptions, write_file_atomic};

pub struct Contexts {
    folder: PathBuf,
    known: Mutex<HashMap<String, Snapshot>>,
}

struct Snapshot {
    live: Context,
    saved: bool,
    writer: Option<Arc<()>>,
}

struct ContextWrite<'a> {
    contexts: &'a Contexts,
    chat: &'a str,
    writer: Arc<()>,
}

impl ContextWrite<'_> {
    fn owns(&self, entry: &Snapshot) -> bool {
        entry.writer.as_ref().is_some_and(|writer| Arc::ptr_eq(writer, &self.writer))
    }
}

impl Drop for ContextWrite<'_> {
    fn drop(&mut self) {
        if let Some(entry) = self.contexts.known().get_mut(self.chat).filter(|entry| self.owns(entry)) {
            entry.writer = None;
        }
    }
}

impl Contexts {
    pub fn new(state_root: &Path) -> Self {
        Self {
            folder: state_root.join("cache").join("claude-context"),
            known: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Snapshot>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` for an id that is no plain file name.
    fn file(&self, chat: &str) -> Option<PathBuf> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        (!chat.is_empty() && chat.chars().all(plain))
            .then(|| self.folder.join(format!("{chat}.json")))
    }

    pub async fn keep(&self, chat: &str, context: &Context) {
        let Some(file) = self.file(chat) else { return };
        let writer = {
            let mut known = self.known();
            let entry = known.entry(chat.to_owned()).or_insert_with(|| Snapshot {
                live: context.clone(), saved: false, writer: None,
            });
            if entry.live != *context {
                entry.live = context.clone();
                entry.saved = false;
            }
            if entry.saved || entry.writer.is_some() {
                return;
            }
            let writer = Arc::new(());
            entry.writer = Some(writer.clone());
            ContextWrite { contexts: self, chat, writer }
        };
        let options = WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: Some(0o700),
        };
        let mut current = context.clone();
        loop {
            let result = match serde_json::to_vec(&current) {
                Ok(text) => write_file_atomic(&file, text, options).await,
                Err(error) => Err(error.into()),
            };
            if let Err(error) = &result {
                tracing::warn!("the context of a Claude chat was not saved: {error}");
            }
            let mut known = self.known();
            let Some(entry) = known.get_mut(chat).filter(|entry| writer.owns(entry)) else { return };
            // Coalesce newer readings without racing another writer to the same file.
            if result.is_err() || entry.live == current {
                entry.saved = result.is_ok();
                entry.writer = None;
                return;
            }
            current = entry.live.clone();
        }
    }

    pub async fn last(&self, chat: &str) -> Option<Context> {
        let known = self.known().get(chat).map(|entry| entry.live.clone());
        if known.is_some() {
            return known;
        }
        let text = tokio::fs::read(self.file(chat)?).await.ok()?;
        serde_json::from_slice(&text).ok()
    }

    pub async fn forget(&self, chat: &str) {
        self.known().remove(chat);
        if let Some(file) = self.file(chat) {
            let _ = tokio::fs::remove_file(file).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_unchanged_context_is_retried_after_a_write_failure() {
        let state = tempfile::tempdir().unwrap();
        let blocker = state.path().join("cache");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let context = Context {
            used: 42,
            window: 500_000,
            rows: Vec::new(),
            compacts_at: None,
            chosen: None,
            fixed: false,
        };
        let live = Contexts::new(state.path());
        live.keep("session-1", &context).await;
        assert_eq!(live.last("session-1").await.as_ref(), Some(&context));
        assert_eq!(Contexts::new(state.path()).last("session-1").await, None);
        std::fs::remove_file(blocker).unwrap();
        live.keep("session-1", &context).await;
        assert_eq!(Contexts::new(state.path()).last("session-1").await, Some(context));
    }

    #[tokio::test]
    async fn the_last_numbers_of_a_chat_outlive_dsh_until_the_chat_is_deleted() {
        let state = tempfile::tempdir().unwrap();
        let context = Context {
            used: 17_876,
            window: 500_000,
            rows: Vec::new(),
            compacts_at: Some(467_000),
            chosen: Some(500_000),
            fixed: false,
        };
        Contexts::new(state.path())
            .keep("session-1", &context)
            .await;

        let reopened = Contexts::new(state.path());
        assert_eq!(reopened.last("session-1").await, Some(context));
        assert_eq!(reopened.last("session-2").await, None);
        assert_eq!(reopened.last("../claude-context/session-1").await, None);

        reopened.forget("session-1").await;
        assert_eq!(Contexts::new(state.path()).last("session-1").await, None);
    }
}
