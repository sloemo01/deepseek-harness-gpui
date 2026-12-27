//! The sketch board for DSH's browser page. The boards are the Host's, the same
//! an agent draws on; `dsh_experimental_codex_sketch::remote` says what is sent.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
use dsh_experimental_codex_sketch::{Act, Board, Boards, Feed, boards};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{bad_request, decode, internal, job_frames, register_stream, register_unary, require_owner};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Watch {
    session_id: String,
    /// The name the page gives this watch; its acts carry it too.
    window: String,
    /// Opens a board the Session does not have yet, or no longer.
    #[serde(default)]
    open: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ask {
    session_id: String,
    window: String,
    act: Act,
}

pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher) {
    fn known() -> Result<&'static Boards, RemoteFailure> {
        boards().ok_or_else(|| bad_request("this Host has no sketch boards"))
    }
    register_unary(dispatcher, "sketchBoard", "act", vec!["request"], Arc::new(|args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "sketchBoard/act")?;
            let ask: Ask = decode(&args, 0, "request")?;
            let boards = known()?;
            // Drafts are files, and a picture has to be unpacked.
            tokio::task::spawn_blocking(move || answer(boards, ask)).await.map_err(|error| internal(error.to_string()))
        })
    }));
    register_stream(dispatcher, "sketchBoard", "watch", vec!["request"], Arc::new(|args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "sketchBoard/watch")?;
            let watch: Watch = decode(&args, 0, "request")?;
            Ok(job_frames(told(known()?, watch), invocation.signal.clone()))
        })
    }));
}

/// The open watches, each with the board its page keeps an agent out of.
static WINDOWS: LazyLock<Mutex<HashMap<String, Option<Arc<Board>>>>> = LazyLock::new(Mutex::default);
fn windows() -> MutexGuard<'static, HashMap<String, Option<Arc<Board>>>> {
    WINDOWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
/// A page that goes away in the middle of a stroke gives the board back.
struct Window(String);
impl Window {
    fn open(name: String) -> Self {
        windows().insert(name.clone(), None);
        Self(name)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        if let Some(Some(board)) = windows().remove(&self.0) {
            board.end_edit();
        }
    }
}

fn answer(boards: &Boards, ask: Ask) -> Value {
    let board = boards.get(&ask.session_id);
    let holds = match ask.act {
        Act::Hold => Some(true),
        Act::Release => Some(false),
        _ => None,
    };
    let mut windows = holds.is_some().then(windows);
    let window = windows.as_mut().map(|windows| windows.get_mut(&ask.window));
    if matches!(window, Some(None)) {
        // Nobody would give the board back.
        return json!({ "done": null });
    }
    match board.perform(ask.act) {
        Ok(done) => {
            if let (Some(Some(held)), Some(holds)) = (window, holds) {
                *held = holds.then_some(board);
            }
            json!({ "done": done })
        }
        Err(error) => json!({ "refused": error }),
    }
}

/// What the board becomes, once the Session has one.
fn told(boards: &'static Boards, watch: Watch) -> impl futures::Stream<Item = Result<Value, String>> + Send + 'static {
    async_stream::stream! {
        let _window = Window::open(watch.window);
        let mut activity = boards.activity();
        let board = if watch.open {
            boards.get(&watch.session_id)
        } else {
            loop {
                activity.borrow_and_update();
                if let Some(board) = boards.find(&watch.session_id) {
                    break board;
                }
                if activity.changed().await.is_err() {
                    return;
                }
            }
        };
        let (mut view, mut feed) = (board.watch(), Feed::default());
        loop {
            let next = feed.tell(&view.borrow_and_update());
            yield Ok(next);
            if view.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_codex_sketch::{Mirror, RunState};
    use futures::StreamExt as _;
    use std::time::Duration;

    fn ask(boards: &Boards, window: &str, act: Value) -> Value {
        let request = json!({ "sessionId": "chat", "window": window, "act": act });
        answer(boards, serde_json::from_value(request).unwrap())
    }
    /// Open windows are known to the whole process, so each test names its own.
    fn watch(window: &str, open: bool) -> Watch {
        serde_json::from_value(json!({ "sessionId": "chat", "window": window, "open": open })).unwrap()
    }

    #[tokio::test]
    async fn a_page_hears_of_a_board_and_lets_go_of_it_when_it_closes() {
        let folder = tempfile::tempdir().unwrap();
        let boards: &'static Boards = Box::leak(Box::new(Boards::new(folder.path().into())));
        let mut page = Mirror::default();
        // Looking does not make a board; an agent that draws does.
        let mut feed = Box::pin(told(boards, watch("page", false)));
        assert!(tokio::time::timeout(Duration::from_millis(20), feed.next()).await.is_err());
        let agent = boards.get("chat");
        agent.execute(&json!({ "action": "inspect" }), "Untitled").unwrap();
        assert!(page.hear(&feed.next().await.unwrap().unwrap()));
        assert_eq!(page.view().run, RunState::Drawing);
        assert!(ask(boards, "page", json!({ "act": "hold" }))["refused"]["message"].is_string());
        assert_eq!(ask(boards, "page", json!({ "act": "stop" })), json!({ "done": null }));
        assert!(page.hear(&feed.next().await.unwrap().unwrap()));
        assert_eq!(page.view().run, RunState::Stopped);
        ask(boards, "page", json!({ "act": "resume" }));

        // While the page draws no agent can, until the page has gone.
        ask(boards, "page", json!({ "act": "hold" }));
        assert!(agent.execute(&json!({ "action": "inspect" }), "Untitled").is_err());
        drop(feed);
        assert!(agent.execute(&json!({ "action": "inspect" }), "Untitled").is_ok());
        agent.resume();
        ask(boards, "page", json!({ "act": "hold" }));
        assert!(agent.execute(&json!({ "action": "inspect" }), "Untitled").is_ok(), "a closed page holds nothing");
    }

    #[tokio::test]
    async fn an_opened_board_is_told_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let boards: &'static Boards = Box::leak(Box::new(Boards::new(folder.path().into())));
        let first = Box::pin(told(boards, watch("opened", true))).next().await.unwrap().unwrap();
        assert!(Mirror::default().hear(&first) && boards.find("chat").is_some());
    }
}
