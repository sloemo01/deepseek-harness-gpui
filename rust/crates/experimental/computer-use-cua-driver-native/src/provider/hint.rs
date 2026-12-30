//! What the helper is told for the border around the window a chat works in:
//! where it works, when it waits for the person and when its turn is over.

use super::*;
use dsh_core_session::EventEnvelope;
use dsh_core_session::units::u023a::LiveSession;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::{LazyLock, Weak};

/// The tools whose running call is a question to the person.
const QUESTIONS: [&str; 2] = ["ask_user_question", "exit_plan_mode"];

struct Chat {
    agent: Weak<Agent>,
    session: LiveSession,
    observer: u64,
    provider: Weak<ComputerUse>,
    runtime: tokio::runtime::Handle,
    /// What the chat waits for now.
    waits: HashSet<String>,
}

static CHATS: LazyLock<Mutex<HashMap<String, Chat>>> = LazyLock::new(Mutex::default);
/// Messages may pass each other; the helper ignores an older one.
static NUMBER: AtomicU64 = AtomicU64::new(1);
static LANGUAGE: Mutex<String> = Mutex::new(String::new());

/// The interface language, by its code, for the words of the hint.
pub fn set_language(code: &str) {
    code.clone_into(&mut LANGUAGE.lock().unwrap());
}

/// The chat of `agent` acts in `window` now.
pub(super) fn work(provider: &Arc<ComputerUse>, agent: &Arc<Agent>, window: i64) {
    let session = agent.id().to_string();
    watch(provider, agent, &session);
    tell(&session, json!({ "action": "work", "window_id": window }));
}

/// The chat starts or stops waiting for `what`.
pub(super) fn wait(session: &str, what: &str, waiting: bool) {
    let changed = {
        let mut chats = CHATS.lock().unwrap();
        let Some(chat) = chats.get_mut(session) else { return };
        let before = chat.waits.is_empty();
        if waiting {
            chat.waits.insert(what.to_owned());
        } else {
            chat.waits.remove(what);
        }
        before != chat.waits.is_empty()
    };
    if changed {
        tell(session, json!({ "action": "wait", "waiting": waiting }));
    }
}

/// The chat's turn is over, or its control ended: its border goes.
pub(super) fn end(session: &str) {
    match CHATS.lock().unwrap().get_mut(session) {
        Some(chat) => chat.waits.clear(),
        None => return,
    }
    tell(session, json!({ "action": "end" }));
}

fn tell(session: &str, mut message: Value) {
    let Some((provider, runtime)) = CHATS
        .lock()
        .unwrap()
        .get(session)
        .and_then(|chat| Some((chat.provider.upgrade()?, chat.runtime.clone())))
    else {
        return;
    };
    message["method"] = json!("window_hint");
    message["chat"] = json!(session);
    message["number"] = json!(NUMBER.fetch_add(1, Ordering::Relaxed));
    message["language"] = json!(LANGUAGE.lock().unwrap().as_str());
    // A session's events can come from a thread outside the runtime.
    let _inside = runtime.enter();
    provider.helper.send_detached(message);
}

/// Follow the events and the end of `agent`, once.
fn watch(provider: &Arc<ComputerUse>, agent: &Arc<Agent>, id: &str) {
    let this = Arc::downgrade(agent);
    if let Some(chat) = CHATS
        .lock()
        .unwrap()
        .get_mut(id)
        .filter(|chat| chat.agent.ptr_eq(&this))
    {
        chat.provider = Arc::downgrade(provider);
        return;
    }
    let session = agent.session();
    let observed = id.to_owned();
    let observer = session.observe(Arc::new(move |event: &EventEnvelope| on_event(&observed, event)));
    let chat = Chat {
        agent: this.clone(),
        session,
        observer,
        provider: Arc::downgrade(provider),
        runtime: tokio::runtime::Handle::current(),
        waits: HashSet::new(),
    };
    let before = CHATS.lock().unwrap().insert(id.to_owned(), chat);
    if let Some(before) = before {
        before.session.unobserve(before.observer);
    }
    let id = id.to_owned();
    agent.effect(move || async move {
        // The chat may be open again with a new agent.
        let current = CHATS
            .lock()
            .unwrap()
            .get(&id)
            .is_some_and(|chat| chat.agent.ptr_eq(&this));
        if !current {
            return;
        }
        end(&id);
        let gone = CHATS.lock().unwrap().remove(&id);
        if let Some(chat) = gone {
            chat.session.unobserve(chat.observer);
        }
    });
}

fn on_event(session: &str, event: &EventEnvelope) {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    match event.kind.as_str() {
        "approval/asked" => wait(session, &text(&event.data["id"]), true),
        // After a cancelled wait it stays grey until the turn ends.
        "approval/decided" if event.data["outcome"] != "cancelled" => {
            wait(session, &text(&event.data["id"]), false);
        }
        "tool/call" if QUESTIONS.iter().any(|name| event.data["name"] == *name) => {
            wait(session, &text(&event.data["callId"]), true);
        }
        "tool/result" if event.data["error"]["code"] != TOOL_ABORTED => {
            wait(session, &text(&event.data["message"]["source"]["callId"]), false);
        }
        "turn/end" => end(session),
        _ => {}
    }
}

/// A host whose questions turn the border grey while they are open.
pub(super) struct Waiting(pub(super) Arc<dyn Host>);

/// One open question, until its answer or its end.
struct Question<'a> {
    session: String,
    id: String,
    exec: &'a ToolRunContext,
}

impl<'a> Question<'a> {
    fn open(agent: &Arc<Agent>, exec: &'a ToolRunContext) -> Self {
        let id = format!("question {}", NUMBER.fetch_add(1, Ordering::Relaxed));
        let session = agent.id().to_string();
        wait(&session, &id, true);
        Self { session, id, exec }
    }
}

impl Drop for Question<'_> {
    fn drop(&mut self) {
        // A stopped call ends the turn: stay grey until then.
        if !self.exec.signal().aborted() {
            wait(&self.session, &self.id, false);
        }
    }
}

#[async_trait]
impl Host for Waiting {
    fn timed_foreground(&self) -> bool {
        self.0.timed_foreground()
    }

    // A notice about computer use itself, before any window.
    async fn first_use(&self, agent: &Arc<Agent>, exec: &ToolRunContext, question: Value) -> Result<bool, AskFailure> {
        self.0.first_use(agent, exec, question).await
    }

    async fn ask_application(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
        attended: bool,
    ) -> Result<Value, AskFailure> {
        let _open = Question::open(agent, exec);
        self.0.ask_application(agent, exec, question, attended).await
    }

    async fn ask(&self, agent: &Arc<Agent>, exec: &ToolRunContext, question: Value) -> Result<Value, AskFailure> {
        let _open = Question::open(agent, exec);
        self.0.ask(agent, exec, question).await
    }

    fn root_chat(&self, agent: &Arc<Agent>) -> Option<String> {
        self.0.root_chat(agent)
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        self.0.attachments()
    }
}
