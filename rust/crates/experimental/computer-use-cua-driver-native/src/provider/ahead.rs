//! Drawing that goes on after its call has answered. The agent plans the next
//! strokes meanwhile; its next call waits for the drawing and begins with how
//! it went.

use std::cell::RefCell;
use std::collections::HashMap;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::*;
use crate::interrupt::Asked;

/// How often a drawing looks whether the chat may still use the application.
const LOOK: Duration = Duration::from_millis(50);

type Drawn = Result<Vec<Value>, HarnessError>;
type Going = Arc<tokio::sync::Mutex<Option<JoinHandle<Drawn>>>>;

/// The drawings that go on, by chat.
#[derive(Default)]
pub(super) struct Ahead(Mutex<HashMap<String, Going>>);

/// What a drawing says once it is under way.
pub(super) struct Began {
    pub strokes: usize,
    pub takes: Duration,
}

tokio::task_local! {
    static BEGAN: RefCell<Option<oneshot::Sender<Began>>>;
}

/// The strokes are planned, and the first one shows where that is checked:
/// a call that draws ahead answers now.
pub(super) fn began(strokes: usize, takes: Duration) {
    _ = BEGAN.try_with(|began| {
        if let Some(began) = began.borrow_mut().take() {
            _ = began.send(Began { strokes, takes });
        }
    });
}

/// Resolves when the chat of `call` may send no more input: its turn ended,
/// it was stopped, or the person took over.
async fn ended(call: &live::Call) {
    while call.ready_for_input().is_ok() {
        tokio::time::sleep(LOOK).await;
    }
}

impl ComputerUse {
    /// Begin the drawing `arguments` ask for and answer while it goes on. One
    /// that fails before it is under way answers with its error.
    pub(super) async fn draw_ahead(
        self: &Arc<Self>,
        application: &Application,
        mut arguments: Value,
        agent: &Arc<Agent>,
    ) -> Drawn {
        if arguments["picture"].is_null() && arguments["closeup"].is_null() {
            arguments["picture"] = json!(false);
        }
        let session = agent.id().to_string();
        let call = Arc::new(live::Call::enter(self, agent, DRAW).await?);
        let operation =
            apps::Operation::begin(self, agent, self.host.root_chat(agent), application);
        let (sender, began) = oneshot::channel();
        let work = tokio::spawn({
            let (provider, agent, application, session) = (
                self.clone(),
                agent.clone(),
                application.clone(),
                session.clone(),
            );
            async move {
                let _operation = operation;
                let window = arguments["window_id"].as_i64();
                let tool = catalog::tool(DRAW).expect("draw is a tool");
                let interrupt = Interrupt::default();
                let stop = tokio::spawn({
                    let (call, interrupt) = (call.clone(), interrupt.clone());
                    async move {
                        ended(&call).await;
                        interrupt.raise(Asked::Now);
                    }
                });
                let drawing = provider.access.during(
                    &session,
                    &application,
                    provider.reach(tool, &application, arguments, Some(&call), None),
                );
                let result = interrupt
                    .scope(BEGAN.scope(RefCell::new(Some(sender)), drawing))
                    .await;
                stop.abort();
                if let Some(window) = window {
                    hint::work(&provider, &agent, window);
                }
                result
            }
        });
        let Ok(Began { strokes, takes }) = began.await else {
            return joined_work(work.await);
        };
        let mut chats = self.ahead.0.lock().unwrap();
        // A chat whose drawing was waited for has nothing here any more.
        chats.retain(|_, going| going.try_lock().map_or(true, |going| going.is_some()));
        chats.insert(session, Arc::new(tokio::sync::Mutex::new(Some(work))));
        Ok(vec![text(&format!(
            "Drawing {strokes} stroke{}, about {:.0} s. Plan what comes next now: your next call waits for this and begins with how it went. It stops if your turn ends first.",
            if strokes == 1 { "" } else { "s" },
            takes.as_secs_f64().max(1.0),
        ))])
    }

    /// How the drawing that this chat left going went, once it has ended.
    pub(super) async fn drawn_ahead(&self, session: &str) -> Option<Drawn> {
        let going = self.ahead.0.lock().unwrap().get(session).cloned()?;
        let mut going = going.lock().await;
        // A call that is dropped while it waits leaves the drawing for the next.
        let result = joined_work(going.as_mut()?.await);
        *going = None;
        Some(result)
    }
}

fn joined_work(work: Result<Drawn, tokio::task::JoinError>) -> Drawn {
    work.map_err(|error| failed(error.to_string()))?
}
