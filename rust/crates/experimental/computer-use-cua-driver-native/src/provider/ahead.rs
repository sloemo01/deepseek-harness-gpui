//! Work that goes on after its call has answered: a drawing, a batch of steps,
//! a gesture or code in Blender. The agent plans what comes next meanwhile; its
//! next call waits for the work and begins with how it went.

use std::cell::RefCell;
use std::collections::HashMap;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::*;
use crate::interrupt::Asked;

/// How often the work looks whether the chat may still use the application.
const LOOK: Duration = Duration::from_millis(50);

/// Work other than a drawing answers in full when it is done within this.
const QUICK: Duration = Duration::from_millis(300);

pub(super) type Went = Result<Vec<Value>, HarnessError>;
type Going = Arc<tokio::sync::Mutex<Option<JoinHandle<Went>>>>;

/// The work that goes on and its tool, by chat.
#[derive(Default)]
pub(super) struct Ahead(Mutex<HashMap<String, (&'static str, Going)>>);

/// What the answers call the work of `tool`.
fn called(tool: &str) -> &'static str {
    match tool {
        DRAW => "drawing",
        GESTURE => "gesture",
        MODEL_3D => "code in Blender",
        _ => "batch",
    }
}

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
    /// Begin what `arguments` ask of `tool` and answer while it goes on.
    pub(super) async fn act_ahead(
        self: &Arc<Self>,
        tool: &Tool,
        application: &Application,
        mut arguments: Value,
        agent: &Arc<Agent>,
    ) -> Went {
        let tool = catalog::tool(tool.name).expect("a tool of the catalog");
        if arguments["picture"].is_null() && arguments["closeup"].is_null() {
            arguments["picture"] = json!(false);
        }
        let begins = match tool.name {
            STEPS => match arguments["steps"].as_array().map_or(0, Vec::len) {
                1 => "Running 1 step.".to_owned(),
                steps => format!("Running {steps} steps."),
            },
            _ => "Making the gesture.".to_owned(),
        };
        let window = arguments["window_id"].as_i64();
        let (provider, chat, used) = (self.clone(), agent.clone(), application.clone());
        self.go_ahead(tool.name, application, window, agent, begins, move |call| async move {
            let session = chat.id().to_string();
            let run = provider
                .access
                .during(&session, &used, provider.reach(tool, &used, arguments, Some(&call), None));
            if tool.name == STEPS {
                interrupt::until_message(&chat, run).await
            } else {
                run.await
            }
        })
        .await
    }

    /// Answer `begins` once `work` is under way, and keep how it goes for the
    /// next call. Work that ends before that answers itself.
    pub(super) async fn go_ahead<W>(
        self: &Arc<Self>,
        tool: &'static str,
        application: &Application,
        window: Option<i64>,
        agent: &Arc<Agent>,
        begins: String,
        work: impl FnOnce(Arc<live::Call>) -> W,
    ) -> Went
    where
        W: Future<Output = Went> + Send + 'static,
    {
        let session = agent.id().to_string();
        let call = Arc::new(live::Call::enter(self, agent, tool).await?);
        let operation =
            apps::Operation::begin(self, agent, self.host.root_chat(agent), application);
        let (sender, began) = oneshot::channel();
        let work = tokio::spawn({
            let (provider, agent) = (self.clone(), agent.clone());
            let work = work(call.clone());
            async move {
                let _operation = operation;
                let interrupt = Interrupt::default();
                let stop = tokio::spawn({
                    let (call, interrupt) = (call.clone(), interrupt.clone());
                    async move {
                        ended(&call).await;
                        interrupt.raise(Asked::Now);
                    }
                });
                let result = interrupt
                    .scope(BEGAN.scope(RefCell::new(Some(sender)), work))
                    .await;
                stop.abort();
                if let Some(window) = window {
                    hint::work(&provider, &agent, window);
                }
                result
            }
        });
        let under_way = async {
            if tool == DRAW {
                return began.await.ok().map(|Began { strokes, takes }| format!(
                    "Drawing {strokes} stroke{}, about {:.0} s.",
                    if strokes == 1 { "" } else { "s" },
                    takes.as_secs_f64().max(1.0),
                ));
            }
            // The other end goes away with the work.
            tokio::select! {
                biased;
                _ = began => None,
                () = tokio::time::sleep(QUICK) => Some(begins),
            }
        };
        let Some(begins) = under_way.await else {
            return joined_work(work.await);
        };
        let mut chats = self.ahead.0.lock().unwrap();
        // A chat whose work was waited for has nothing here any more.
        chats.retain(|_, (_, going)| going.try_lock().map_or(true, |going| going.is_some()));
        chats.insert(session, (called(tool), Arc::new(tokio::sync::Mutex::new(Some(work)))));
        Ok(vec![text(&format!(
            "{begins} Plan what comes next now: your next call waits for this and begins with how it went. It stops if your turn ends first."
        ))])
    }

    /// What this chat left going, and how it went, once it has ended.
    pub(super) async fn went_ahead(&self, session: &str) -> Option<(&'static str, Went)> {
        let (what, going) = self.ahead.0.lock().unwrap().get(session).cloned()?;
        let mut going = going.lock().await;
        // A call that is dropped while it waits leaves the work for the next.
        let result = joined_work(going.as_mut()?.await);
        *going = None;
        Some((what, result))
    }
}

fn joined_work(work: Result<Went, tokio::task::JoinError>) -> Went {
    work.map_err(|error| failed(error.to_string()))?
}
