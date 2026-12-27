//! What filled the context of each Claude chat when Claude Code last told. The
//! files keep it for chats whose Claude Code has ended, also over a restart.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use dsh_subagent_subagent_claude_code::chat::context::Context;
use dsh_util_atomic_write::{WriteFileAtomicOptions, write_file_atomic};

pub struct Contexts {
    folder: PathBuf,
    known: Mutex<HashMap<String, Context>>,
}

impl Contexts {
    pub fn new(state_root: &Path) -> Self {
        Self {
            folder: state_root.join("cache").join("claude-context"),
            known: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Context>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` for an id that is no plain file name.
    fn file(&self, chat: &str) -> Option<PathBuf> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        (!chat.is_empty() && chat.chars().all(plain))
            .then(|| self.folder.join(format!("{chat}.json")))
    }

    pub async fn keep(&self, chat: &str, context: &Context) {
        let before = self.known().insert(chat.to_owned(), context.clone());
        let Some(file) = self.file(chat).filter(|_| before.as_ref() != Some(context)) else {
            return;
        };
        let options = WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: Some(0o700),
        };
        let text = serde_json::to_vec(context).unwrap_or_default();
        if let Err(error) = write_file_atomic(file, text, options).await {
            tracing::warn!("the context of a Claude chat was not saved: {error}");
        }
    }

    pub async fn last(&self, chat: &str) -> Option<Context> {
        let known = self.known().get(chat).cloned();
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
