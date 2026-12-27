//! The boards of a page are its Host's. A page follows the board of the chat it
//! shows and sends what the user does there, one act after the other.
use crate::transport::{self, Mux};
use dsh_experimental_codex_sketch::{Act, Document, Error, Mirror, RunState, View, learn, unpack_all, wanted};
use futures::{StreamExt as _, channel::{mpsc, oneshot}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    future::Future,
    sync::{Arc, Weak},
};
use tokio::sync::watch;

/// How long after a lost watch the page asks for a new one.
const RETRY_MS: i32 = 3000;
/// The largest answer to an act: a replay has every version of the drawing.
const ANSWER: u32 = 64 * 1024 * 1024;

type Answer = oneshot::Sender<Result<Value, Error>>;

pub(crate) struct Board {
    session: String,
    mirror: RefCell<Mirror>,
    view: watch::Sender<View>,
    /// The Host's word on the board, with the name this page gave it.
    watch: RefCell<Option<(String, Mux)>>,
    /// Whether the user opened the board, so the Host has to have one.
    opened: Cell<bool>,
    lost: Cell<bool>,
    acts: mpsc::UnboundedSender<(Act, Answer)>,
}

#[derive(Clone, Copy)]
pub(crate) struct Boards;
thread_local! {
    static BOARDS: RefCell<HashMap<String, Weak<Board>>> = RefCell::default();
    static ACTIVITY: watch::Sender<u64> = watch::Sender::new(0);
}
pub(crate) fn boards() -> Option<Boards> {
    Some(Boards)
}
impl Boards {
    /// Changes when an agent starts or stops drawing on a board that is followed.
    pub(crate) fn activity(self) -> watch::Receiver<u64> {
        ACTIVITY.with(watch::Sender::subscribe)
    }
    /// Follows the board of a chat while the caller keeps it.
    fn follow(self, session: &str) -> Arc<Board> {
        let known = BOARDS.with_borrow(|boards| boards.get(session).and_then(Weak::upgrade));
        known.unwrap_or_else(|| {
            let board = Board::new(session);
            BOARDS.with_borrow_mut(|boards| {
                boards.retain(|_, board| board.strong_count() > 0);
                boards.insert(session.to_owned(), Arc::downgrade(&board));
            });
            board.listen();
            board
        })
    }
}

#[derive(Deserialize)]
struct Answered {
    #[serde(default)]
    done: Value,
    refused: Option<Error>,
}

impl Board {
    fn new(session: &str) -> Arc<Self> {
        let (acts, queue) = mpsc::unbounded();
        let board = Arc::new(Self {
            session: session.to_owned(),
            mirror: RefCell::default(),
            view: watch::Sender::new(View::default()),
            watch: RefCell::default(),
            opened: Cell::new(false),
            lost: Cell::new(false),
            acts,
        });
        wasm_bindgen_futures::spawn_local(Self::work(Arc::downgrade(&board), queue));
        board
    }
    /// Whether the Host has told of the board.
    fn known(&self) -> bool {
        self.mirror.borrow().known()
    }
    pub(crate) fn watch(&self) -> watch::Receiver<View> {
        self.view.subscribe()
    }
    fn show(&self) {
        self.view.send_replace(self.mirror.borrow().view().clone());
    }

    /// Asks the Host to tell of the board from the start.
    fn listen(self: &Arc<Self>) {
        let window = uuid::Uuid::new_v4().to_string();
        let request = json!({ "request": { "sessionId": self.session, "window": window, "open": self.opened.get() } });
        let (heard, lost) = (Arc::downgrade(self), Arc::downgrade(self));
        let (first, second) = (window.clone(), window.clone());
        self.mirror.borrow_mut().restart();
        let mux = Mux::open(
            &[("sketchBoard/watch", request)],
            move |_, told| {
                if let Some(board) = heard.upgrade().filter(|board| board.listens(&first)) {
                    board.hear(&told);
                }
            },
            move |error| {
                if let Some(board) = lost.upgrade().filter(|board| board.listens(&second)) {
                    log::warn!("sketch board: {error}");
                    board.lose();
                }
            },
        );
        match mux {
            Ok(mux) => *self.watch.borrow_mut() = Some((window, mux)),
            Err(error) => {
                log::warn!("sketch board: {error}");
                self.lose();
            }
        }
    }
    fn listens(&self, window: &str) -> bool {
        self.watch.borrow().as_ref().is_some_and(|(open, _)| open == window)
    }
    fn hear(self: &Arc<Self>, told: &Value) {
        let run = |board: &Self| (board.mirror.borrow().view().run, board.mirror.borrow().view().runs);
        let before = run(self);
        if !self.mirror.borrow_mut().hear(told) {
            log::warn!("sketch board: the Host told something this page cannot read");
            return self.listen();
        }
        self.lost.set(false);
        self.show();
        if run(self) != before {
            ACTIVITY.with(|activity| activity.send_modify(|count| *count += 1));
        }
    }
    fn lose(self: &Arc<Self>) {
        *self.watch.borrow_mut() = None;
        self.lost.set(true);
        self.show();
        let board = Arc::downgrade(self);
        wasm_bindgen_futures::spawn_local(async move {
            let wait = js_sys::Promise::new(&mut |done, _| {
                if let Some(window) = web_sys::window() {
                    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, RETRY_MS);
                }
            });
            let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
            if let Some(board) = board.upgrade().filter(|board| board.watch.borrow().is_none()) {
                board.listen();
            }
        });
    }

    async fn work(board: Weak<Self>, mut queue: mpsc::UnboundedReceiver<(Act, Answer)>) {
        while let Some((act, answer)) = queue.next().await {
            let Some(request) = board.upgrade().map(|board| {
                let watch = board.watch.borrow();
                let window = watch.as_ref().map_or("", |(window, _)| window);
                json!({ "request": { "sessionId": board.session, "window": window, "act": act } })
            }) else {
                break;
            };
            let answered = transport::unary_within::<Answered>("sketchBoard/act", request, ANSWER).await;
            let result = answered.map_err(Error::from).and_then(|answered| answered.refused.map_or(Ok(answered.done), Err));
            let Some(board) = board.upgrade() else { break };
            match &result {
                Err(error) if matches!(act, Act::Commit { .. }) => {
                    board.mirror.borrow_mut().refused(error);
                    // What was drawn on top of it has nothing to stand on.
                    while let Ok((_, answer)) = queue.try_recv() {
                        let _ = answer.send(Err(error.clone()));
                    }
                    board.listen();
                }
                _ => board.mirror.borrow_mut().answered(),
            }
            board.show();
            let _ = answer.send(result);
        }
    }
    fn send(&self, act: Act) -> oneshot::Receiver<Result<Value, Error>> {
        let (answer, answered) = oneshot::channel();
        self.mirror.borrow_mut().asked();
        let _ = self.acts.unbounded_send((act, answer));
        answered
    }
    /// Sends what needs no answer.
    fn tell(&self, act: Act) {
        drop(self.send(act));
    }

    // What the window does at once, as with a board of its own process.

    pub(crate) fn begin_edit(&self) -> bool {
        let free = self.known() && self.view.borrow().run != RunState::Drawing;
        if free {
            self.tell(Act::Hold);
        }
        free
    }
    pub(crate) fn end_edit(&self) {
        self.tell(Act::Release);
    }
    pub(crate) fn commit(&self, revision: u64, doc: Document) -> Result<(), Error> {
        let act = self.mirror.borrow_mut().commit(revision, doc)?;
        self.show();
        self.tell(act);
        Ok(())
    }
    pub(crate) fn stop(&self) {
        self.tell(Act::Stop);
    }
    pub(crate) fn resume(&self) {
        self.tell(Act::Resume);
    }
    pub(crate) fn dismiss_recovered(&self) {
        self.tell(Act::DismissRecovered);
    }
}

/// The board of a chat if the Host has one. `kept` is where the window follows it.
pub(super) fn find(kept: &mut Option<Arc<Board>>, session: &str) -> Option<Arc<Board>> {
    let board = kept.take().filter(|board| board.session == session).unwrap_or_else(|| Boards.follow(session));
    kept.insert(board).known().then(|| kept.clone())?
}
/// Opens the board of a chat; none when the Host does not answer.
pub(super) async fn open(boards: Boards, session: String) -> Option<Arc<Board>> {
    let board = boards.follow(&session);
    board.lost.set(false);
    if !board.opened.replace(true) && !board.known() {
        board.listen();
    }
    let mut view = board.watch();
    while !board.known() {
        if board.lost.get() || view.changed().await.is_err() {
            return None;
        }
    }
    Some(board)
}
pub(super) async fn ask(board: Arc<Board>, act: Act) -> Result<Value, Error> {
    let answered = board.send(act);
    // The board stays until the Host has answered.
    let result = answered.await;
    drop(board);
    result.unwrap_or_else(|_| Err("The connection was lost".into()))
}
pub(super) async fn versions(board: Arc<Board>) -> Vec<Document> {
    let told = ask(board, Act::Timeline).await;
    told.ok().and_then(|told| unpack_all(&told)).unwrap_or_default()
}
/// Fetches the letters the last picture was painted without; false when it had
/// all, or the Host has none.
pub(super) async fn letters(board: Arc<Board>) -> bool {
    let text = wanted();
    !text.is_empty() && ask(board, Act::Letters { text }).await.is_ok_and(|told| learn(&told))
}
/// A page has one thread, and its calls stay on it.
pub(super) fn aside<T>(_: &gpui::BackgroundExecutor, work: impl Future<Output = T>) -> impl Future<Output = T> {
    work
}
pub(super) trait Aside {}
impl<T> Aside for T {}
