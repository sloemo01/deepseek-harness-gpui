//! What a board tells its window, wherever that runs.
use super::document::Document;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How long after a change an unsaved board is kept on disk.
pub const CHECKPOINT: Duration = Duration::from_millis(1500);
pub(crate) const STALE: &str = "Sketch changed or is being edited; inspect again";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A batch or request that can be corrected; the run goes on.
    Batch,
    /// A request for another revision; the run goes on.
    Stale,
    DraftLimit,
    StorageLimit,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}
impl From<String> for Error {
    fn from(message: String) -> Self {
        Self { kind: Kind::Other, message }
    }
}
impl From<&str> for Error {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    #[default]
    Idle,
    Drawing,
    Finished,
    /// By the user: an agent cannot start again until they allow it.
    Stopped,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub id: String,
    pub name: String,
}

/// What the window shows of a board.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct View {
    #[serde(skip)]
    pub doc: Document,
    pub revision: u64,
    pub run: RunState,
    /// Counts the runs, so the window can open the board when one starts.
    pub runs: u64,
    pub saved: Option<Saved>,
    pub dirty: bool,
    /// The drawing was kept from a window that closed before it was saved.
    pub recovered: bool,
    pub undo: bool,
    pub redo: bool,
    pub replay: bool,
    /// Why the kept drawing could not be read.
    pub problem: Option<String>,
}

/// A saved draft, without its drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970.
    pub updated: u64,
    /// Bytes on disk.
    pub size: usize,
}
