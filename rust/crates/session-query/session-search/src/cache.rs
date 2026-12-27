//! The searchable text of each chat on disk, one file per chat.
//!
//! A file says which state of the chat's log it was made from. A chat whose log
//! changed, or whose file is damaged or from another version, reads as missing
//! and is made again from the log. Deleting the folder loses nothing.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::extract::ChatText;

/// Raised when what a file holds changes.
const MARK: &[u8] = b"dsh-chat-text 1\n";
const ENDING: &str = "text";

/// The folder of the prepared texts.
#[derive(Debug, Clone)]
pub struct TextCache {
    folder: PathBuf,
}

impl TextCache {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The text of a chat whose log is in state `revision`.
    pub fn read(&self, chat: &str, revision: &str) -> Option<ChatText> {
        let bytes = fs::read(self.file(chat)?).ok()?;
        let rest = bytes.strip_prefix(MARK)?;
        let (length, rest) = rest.split_at_checked(4)?;
        let length = u32::from_le_bytes(length.try_into().ok()?) as usize;
        let (made_from, text) = rest.split_at_checked(length)?;
        if made_from != revision.as_bytes() {
            return None;
        }
        ChatText::from_bytes(text.to_vec())
    }

    /// Keep the text of a chat whose log is in state `revision`. Only this
    /// account can read the file.
    pub fn write(&self, chat: &str, revision: &str, text: &ChatText) -> io::Result<()> {
        let Some(file) = self.file(chat) else {
            return Err(io::Error::other("the chat's id is no file name"));
        };
        private_folder(&self.folder)?;
        let part = file.with_extension(format!("{}.part", std::process::id()));
        let written = private_file(&part).and_then(|mut out| {
            out.write_all(MARK)?;
            out.write_all(&(revision.len() as u32).to_le_bytes())?;
            out.write_all(revision.as_bytes())?;
            out.write_all(text.bytes())
        });
        let moved = written.and_then(|()| fs::rename(&part, &file));
        if moved.is_err() {
            let _ = fs::remove_file(&part);
        }
        moved
    }

    /// Remove the text of a deleted chat.
    pub fn forget(&self, chat: &str) {
        if let Some(file) = self.file(chat) {
            let _ = fs::remove_file(file);
        }
    }

    /// Remove the texts of chats that are not among `chats`.
    pub fn keep_only(&self, chats: &HashSet<&str>) {
        let Ok(files) = fs::read_dir(&self.folder) else {
            return;
        };
        for file in files.flatten().map(|file| file.path()) {
            let chat = file.file_stem().and_then(|stem| stem.to_str());
            if file.extension().is_some_and(|ending| ending == ENDING)
                && chat.is_some_and(|chat| !chats.contains(chat))
            {
                let _ = fs::remove_file(file);
            }
        }
    }

    fn file(&self, chat: &str) -> Option<PathBuf> {
        let plain = !chat.is_empty()
            && chat.len() <= 200
            && !chat.starts_with('.')
            && chat.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
            });
        plain.then(|| self.folder.join(format!("{chat}.{ENDING}")))
    }
}

#[cfg(unix)]
fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

#[cfg(not(unix))]
fn private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

fn private_file(file: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(title: &str) -> ChatText {
        let mut text = ChatText::default();
        text.add("session/title", 1, 2, &json!({ "title": title }));
        text
    }

    #[test]
    fn a_text_reads_back_only_for_the_same_log() {
        let folder = tempfile::tempdir().expect("a folder");
        let cache = TextCache::new(folder.path().join("deep/er"));
        assert_eq!(cache.read("session-1", "a"), None);
        cache
            .write("session-1", "a", &text("one"))
            .expect("written");
        assert_eq!(cache.read("session-1", "a"), Some(text("one")));
        assert_eq!(cache.read("session-1", "b"), None);
        cache
            .write("session-1", "b", &text("two"))
            .expect("written again");
        assert_eq!(cache.read("session-1", "b"), Some(text("two")));
    }

    #[test]
    fn a_damaged_file_reads_as_missing() {
        let folder = tempfile::tempdir().expect("a folder");
        let cache = TextCache::new(folder.path());
        cache
            .write("session-1", "a", &text("one"))
            .expect("written");
        let file = folder.path().join("session-1.text");
        let bytes = fs::read(&file).expect("there");
        fs::write(&file, &bytes[..bytes.len() - 2]).expect("cut");
        assert_eq!(cache.read("session-1", "a"), None);
    }

    #[test]
    fn deleted_chats_leave_no_text() {
        let folder = tempfile::tempdir().expect("a folder");
        let cache = TextCache::new(folder.path());
        for chat in ["a", "b", "c"] {
            cache.write(chat, "1", &text(chat)).expect("written");
        }
        cache.forget("a");
        cache.keep_only(&HashSet::from(["c"]));
        let left: Vec<_> = fs::read_dir(folder.path())
            .expect("there")
            .flatten()
            .map(|file| file.file_name())
            .collect();
        assert_eq!(left, ["c.text"]);
    }

    #[test]
    fn an_id_never_leaves_the_folder() {
        let cache = TextCache::new("/nowhere");
        for chat in ["", "..", "../a", "a/b", "a\\b"] {
            assert!(cache.write(chat, "1", &text("x")).is_err(), "{chat}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_this_account_reads_the_texts() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("a folder");
        let cache = TextCache::new(folder.path().join("texts"));
        cache.write("a", "1", &text("x")).expect("written");
        let mode = |file: &Path| fs::metadata(file).expect("there").permissions().mode() & 0o777;
        assert_eq!(mode(&folder.path().join("texts")), 0o700);
        assert_eq!(mode(&folder.path().join("texts/a.text")), 0o600);
    }
}
