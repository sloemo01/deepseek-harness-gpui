//! The boards of this process, for the window beside its host.
use dsh_experimental_codex_sketch::{Act, Document, Error};
pub(super) use dsh_experimental_codex_sketch::{Board, Boards, boards};
use gpui::{BackgroundExecutor, Task};
use serde_json::Value;
use std::{future::Future, sync::Arc};

/// The board of a chat that has used one.
pub(super) fn find(_: &mut Option<Arc<Board>>, session: &str) -> Option<Arc<Board>> {
    boards()?.find(session)
}
/// The first look at a board may read it from disk.
pub(super) async fn open(boards: &'static Boards, session: String) -> Option<Arc<Board>> {
    Some(boards.get(&session))
}
pub(super) async fn ask(board: Arc<Board>, act: Act) -> Result<Value, Error> {
    board.perform(act)
}
pub(super) async fn versions(board: Arc<Board>) -> Vec<Document> {
    board.versions()
}
pub(super) async fn letters(_: Arc<Board>) -> bool {
    false
}
/// Does work beside the window.
pub(super) fn aside<T: Send + 'static>(on: &BackgroundExecutor, work: impl Future<Output = T> + Send + 'static) -> Task<T> {
    on.spawn(work)
}
/// Work that can run beside the window.
pub(super) trait Aside: Send {}
impl<T: Send> Aside for T {}
