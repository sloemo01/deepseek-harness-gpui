//! A chat of DSH that Claude Code answers. Claude Code keeps the conversation
//! and runs its own tools; DSH's log gets what was said and done.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

use dsh_core::events::{Message, MessageRole};
use dsh_core_agent_loop::{
    BlockType, Cancellation, ContentBlock, Failure, FinishReason, ModelAdapter, ModelMessage,
    ModelRequest, ModelRoute, ModelStream, PreparedModel, ReplayState, StepPosition, StreamChunk,
    TokenUsage, ToolError, ToolOutcome, ToolRequest,
};
use dsh_prelude::{
    async_trait,
    futures::{StreamExt, stream},
    serde_json::{Value, json},
};
use tokio::{
    runtime::Handle,
    sync::{Mutex as AsyncMutex, OwnedMutexGuard, mpsc, oneshot, watch},
    task::JoinSet,
};
use uuid::Uuid;

use super::context::Context;
use super::{
    agent::AgentWork,
    helper::Helper,
    link::Link,
    permission::{ASKS, FULL_ACCESS, Folders, Permission, Writes},
    process::{Conversation, Process, Start},
    usage,
    wire::{
        self, AgentDone, AgentNotice, Ask, Block, Compaction, MessageState, Piece, Received, Retry,
        Tokens, ToolDone,
    },
};

/// The mark of this program's replies in DSH's log.
const PROGRAM: &str = "claude-code";
/// The name under which Claude sees the host's tools.
const TOOL_SERVER: &str = "dsh";

/// Where Claude Code runs, with its whole environment.
#[derive(Clone)]
pub struct Place {
    pub helper: Helper,
    /// The person's own Claude Code.
    pub program: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
    pub folder: PathBuf,
    /// The chat's title. Without one Claude makes its own.
    pub title: Option<String>,
    /// More folders Claude may read files in.
    pub folders: Vec<PathBuf>,
    /// Added to Claude Code's own instructions.
    pub instructions: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Runs the call with this input.
    Allow {
        input: Value,
        /// And further calls of this kind while Claude Code runs.
        for_session: bool,
    },
    /// Claude reads the message as the call's result.
    Deny { message: String },
}

/// One of Claude's own agents, a command or a workflow.
#[derive(Debug)]
pub struct Work {
    pub id: String,
    /// The call that started it.
    pub call: String,
    /// The call that started the agent whose work this is. `None` for Claude's.
    pub parent: Option<String>,
    /// The command itself, or what Claude calls the agent or the workflow.
    pub title: String,
    /// Whether Claude goes on without waiting for it. Keeps its last value.
    pub background: watch::Receiver<bool>,
    /// `None` for a command or a workflow.
    pub agent: Option<AgentWork>,
    pub workflow: bool,
    /// Claude Code's id of the conversation.
    pub session: String,
    /// How it ended. It closes without an answer when Claude Code ends.
    pub ended: oneshot::Receiver<AgentDone>,
}

/// DSH's side of one chat.
#[async_trait]
pub trait Host: Send + Sync + 'static {
    fn place(&self) -> Result<Place, Failure>;

    /// What Claude may do now without a question.
    fn permission(&self) -> Permission;

    /// Whether Claude plans its work for many agents. `None` when nobody chose.
    fn ultracode(&self) -> Option<bool> {
        None
    }

    /// The message in the form of the Messages API, or `None` when it is not for
    /// Claude.
    async fn content(&self, message: &Message) -> Option<Vec<Value>>;

    /// Asks the person about a call. Dropping the future withdraws the question.
    async fn decide(&self, ask: &Ask, signal: &Cancellation) -> Decision;

    /// The result of one JSON-RPC message to the host's own tools.
    async fn tool_server(&self, message: Value) -> Value;

    /// Claude started to work without a message, after background work had
    /// finished: an agent, or a command when the notice has no prompt. The reply
    /// waits until the chat asks for one.
    fn went_on(&self, finished: Option<&AgentNotice>);

    /// The request of the step at `at` failed, and `retry` comes after a wait.
    fn retries(&self, at: StepPosition, id: &str, retry: &Retry);

    /// The wait before attempt `attempt` is over.
    fn retried(&self, at: StepPosition, id: &str, attempt: u64);

    /// Claude Code shortens the conversation during the step at `at`. `Started`
    /// is always followed by one of the others with the same id.
    fn compacts(&self, at: StepPosition, id: &str, state: &Compaction);

    /// An agent starts, or a command that takes more than a moment.
    fn works_on(&self, work: Work);

    /// The person stopped the turn, also while Claude ran a call.
    fn stopped(&self);

    /// The account that a newly started program can report on.
    fn usage_generation(&self) -> Option<u64> { None }

    /// A sample sent on its own by a program of that generation.
    fn usage_sample(&self, _generation: u64, _limit: &wire::Limit) {}

    /// After an answer, ask for a full reading only when the host needs one.
    fn usage_after_reply(&self, _generation: u64, _ask: usage::Request) {}

    /// The context window of `model`, for as long as no reply told it.
    async fn context_window(&self, _model: &str) -> Option<u64> {
        None
    }

    /// How long after its last work Claude Code ends. `None` keeps it running as
    /// long as the chat is there.
    fn rests_after(&self) -> Option<Duration> {
        None
    }
}

/// Claude Code starts with the first message and ends with the last clone.
#[derive(Clone)]
pub struct Chat(Arc<Shared>);

/// Knows a chat without keeping its Claude Code running.
#[derive(Clone)]
pub struct WeakChat(Weak<Shared>);

impl WeakChat {
    pub fn upgrade(&self) -> Option<Chat> {
        self.0.upgrade().map(Chat)
    }
}

struct Shared {
    /// The chat's id in DSH.
    id: String,
    host: Arc<dyn Host>,
    /// Held by the reply that reads Claude Code's messages.
    line: Arc<AsyncMutex<Line>>,
    link: Mutex<Option<Arc<Link>>>,
    /// The context windows Claude Code reported, by model.
    windows: Mutex<HashMap<String, u64>>,
}

#[derive(Default)]
struct Line {
    running: Option<Running>,
    /// Claude Code's own id of the conversation.
    session: Option<String>,
    /// How many replies were begun.
    replies: u64,
}

struct Running {
    link: Arc<Link>,
    messages: mpsc::UnboundedReceiver<Received>,
    /// The start of a reply that belongs to the next step.
    kept: Option<Received>,
    /// What `messages` said so far about the messages Claude Code was given, by
    /// its own ids: those it started to read, and those it is done with.
    read: HashSet<String>,
    done: HashSet<String>,
    /// Stops Claude with the turn of the last request, also between its replies.
    stop: JoinSet<()>,
    model: String,
    effort: Option<String>,
    ultracode: Option<bool>,
    mode: String,
    full_access: bool,
    folders: Folders,
    /// The settings that Claude Code has for the limits of the permission.
    limits: Value,
}

/// Where Claude's conversation stands after a reply, kept with the reply.
struct Saved {
    chat: String,
    session: String,
    message: Option<String>,
}

impl Saved {
    fn read(response: &Value) -> Option<Self> {
        let text = |name: &str| response[name].as_str().map(str::to_owned);
        (response["program"] == PROGRAM).then_some(())?;
        Some(Self {
            chat: text("chat")?,
            session: text("session")?,
            message: text("message"),
        })
    }

    fn write(self) -> ReplayState {
        ReplayState {
            response: json!({
                "program": PROGRAM,
                "chat": self.chat,
                "session": self.session,
                "message": self.message,
            }),
            blocks: None,
        }
    }
}

/// Claude Code's own id of the conversation behind a reply in the log of `chat`,
/// by the `replayState` kept with it. `None` for a reply that `chat` copied from
/// another chat, whose conversation it is.
pub fn conversation_of(chat: &str, replay_state: &Value) -> Option<String> {
    let saved = Saved::read(&replay_state["response"]).filter(|saved| saved.chat == chat)?;
    Uuid::parse_str(&saved.session).ok()?;
    Some(saved.session)
}

/// Whether the person wrote `message`, and not a subagent that reports.
fn by_person(message: &Message) -> bool {
    let source = message.source.as_ref();
    source.is_none_or(|source| source["kind"] == "user")
}

/// Whether `message` is the command for the size of the automatic compaction,
/// which Claude Code carries out without asking the model.
fn sets_size(message: &Message) -> bool {
    let text = match message.content.as_array() {
        Some(parts) => parts.iter().find_map(|part| part["text"].as_str()),
        None => message.content.as_str(),
    };
    text.and_then(|text| text.split_whitespace().next()) == Some("/autocompact")
}

/// Where Claude's conversation stands, and the messages Claude has not answered.
/// The command for the size goes alone: a message whose turn failed waits for the
/// person's next one.
fn unanswered(messages: &[ModelMessage]) -> (Option<Saved>, Vec<&Message>) {
    let mut saved = None;
    let mut new = Vec::<&Message>::new();
    for ModelMessage {
        message,
        replay_state,
        ..
    } in messages
    {
        let reply = replay_state
            .as_ref()
            .and_then(|state| Saved::read(&state.response));
        if reply.is_some() {
            saved = reply;
            if new.last().is_some_and(|message| sets_size(message)) {
                new.retain(|message| !sets_size(message));
            } else {
                new.clear();
            }
        } else if message.role == MessageRole::User {
            new.push(message);
        }
    }
    if let Some(command) = new.last().copied().filter(|message| sets_size(message)) {
        new = vec![command];
    }
    (saved, new)
}

const TOO_MANY: &str = "The Claude API got too many requests. Try again later.";
const OVERLOADED: &str = "The Claude API is overloaded. Try again shortly.";
/// How long Claude Code may say nothing while the chat waits for it.
const SILENCE: Duration = Duration::from_secs(600);
const SILENT: &str =
    "Claude sent nothing for 10 minutes. Its API does not answer, or a gateway in front of it.";

pub(super) fn failure(code: &str, message: impl Into<String>) -> Failure {
    Failure::new(format!("claude-code/{code}"), message)
}

fn gone() -> Failure {
    failure("ended", "Claude Code ended before it was done.")
}

impl Chat {
    pub fn new(id: String, host: Arc<dyn Host>) -> Self {
        Self(Arc::new(Shared {
            id,
            host,
            line: Arc::default(),
            link: Mutex::default(),
            windows: Mutex::default(),
        }))
    }

    pub fn downgrade(&self) -> WeakChat {
        WeakChat(Arc::downgrade(&self.0))
    }

    /// Sends a message ahead while Claude works, which then reads it after the
    /// calls that run. Without work it is left to the next request. `wanted` is
    /// false once the person took it back.
    pub async fn steer(&self, message: &Message, wanted: impl Fn() -> bool) {
        if let (Some(link), Some(id)) = (self.0.link(), &message.id)
            && link.rounds() > 0
        {
            let typed = by_person(message);
            let content = self.0.host.content(message);
            if let Some(wire_id) = link.give(id, &message.content, false, typed, wanted, content).await {
                link.make_way(&wire_id);
            }
        }
    }

    /// Whether the person wrote something that Claude has not read yet. Claude
    /// reads it after the calls that run.
    pub fn person_waits(&self) -> bool {
        self.0.link().is_some_and(|link| link.person_waits())
    }

    /// Takes a message back that was sent ahead.
    pub fn withdraw(&self, id: &str) {
        if let Some(link) = self.0.link() {
            link.take_back(id);
        }
    }

    /// Stops Claude and what it runs in the background, also without a request.
    pub fn stop(&self) {
        if let Some(link) = self.0.link() {
            link.stop();
        }
    }

    /// Stops one agent or command.
    pub fn stop_task(&self, id: &str) {
        if let Some(link) = self.0.link() {
            let request = Uuid::new_v4().to_string();
            link.process.send(wire::stop_task(&request, id));
        }
    }

    /// Has Claude Code list the conversation under this title from now on.
    pub fn rename(&self, title: &str) {
        if let Some(link) = self.0.link() {
            link.rename(title);
        }
    }

    /// What fills the context, while Claude Code runs.
    pub async fn context(&self) -> Option<Context> {
        let answer = self.0.link()?.change(wire::context_usage).await;
        Context::read(&answer.ok()?)
    }

    /// Ends Claude Code and waits until it is gone. The next message starts it
    /// again, with the same conversation.
    pub async fn close(&self) {
        let mut line = self.0.line.lock().await;
        self.0.end(&mut line).await;
    }

    /// Whether Claude or one of its own agents works, also without a request.
    pub fn works(&self) -> bool {
        self.0.link().is_some_and(|link| link.works())
    }

    /// Waits for the result of a call of the last reply, which Claude Code runs,
    /// and answers its question about the call.
    pub async fn run(&self, call: &ToolRequest, signal: &Cancellation) -> ToolOutcome {
        let ended = || match signal.cause().is_some() {
            true => ToolOutcome::Interrupted,
            false => ToolOutcome::Failed(plain_error("Claude Code ended while it ran this.")),
        };
        let Some(link) = self.0.link() else {
            return ended();
        };
        let id = call.id.as_str();
        let Some(mut state) = link.call(id) else {
            return ended();
        };
        let mut answered = None;
        loop {
            let now = state.borrow_and_update().clone();
            if let Some(done) = now.done {
                link.forget_call(id);
                return outcome(done);
            }
            let ask = now
                .ask
                .filter(|ask| answered.as_ref() != Some(&ask.request));
            let decision = async {
                match &ask {
                    Some(ask) => (ask, self.0.host.decide(ask, signal).await),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                _ = signal.cancelled() => return ToolOutcome::Interrupted,
                changed = state.changed() => {
                    if changed.is_err() {
                        return ended();
                    }
                }
                (ask, decision) = decision => {
                    link.decide(ask, decision);
                    answered = Some(ask.request.clone());
                }
            }
        }
    }
}

pub(super) fn plain_error(text: &str) -> ToolError {
    ToolError::new(text, vec![json!({ "type": "text", "text": text })])
}

pub(super) fn outcome(done: ToolDone) -> ToolOutcome {
    if done.is_error {
        let texts: Vec<_> = done
            .content
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect();
        return ToolOutcome::Failed(ToolError::new(texts.join("\n"), done.content.clone()));
    }
    ToolOutcome::Success {
        output: done.content.into(),
        concludes_turn: false,
    }
}

#[async_trait]
impl ModelAdapter for Chat {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        let window = match self.0.window(&route.model) {
            Some(window) => Some(window),
            None => self.0.host.context_window(&route.model).await,
        };
        Ok(Box::new(Prepared {
            chat: self.0.clone(),
            route: route.clone(),
            window,
        }))
    }
}

struct Prepared {
    chat: Arc<Shared>,
    route: ModelRoute,
    window: Option<u64>,
}

impl PreparedModel for Prepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn context_window(&self) -> Option<u64> {
        self.window
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let reply = async move {
            match Reply::open(self.chat, &self.route, &request, signal).await {
                Ok(reply) => stream::unfold(reply, |mut reply| async {
                    let chunk = reply.next().await?;
                    Some((chunk, reply))
                })
                .boxed(),
                Err(failure) => stream::iter([Err(failure)]).boxed(),
            }
        };
        Ok(stream::once(reply).flatten().boxed())
    }
}

impl Shared {
    fn link(&self) -> Option<Arc<Link>> {
        let link = self.link.lock().expect("Claude Code's link poisoned");
        link.clone().filter(|link| link.open())
    }

    /// The context window that a reply of `model` told.
    fn window(&self, model: &str) -> Option<u64> {
        let windows = self.windows.lock().expect("context windows poisoned");
        windows.get(model).copied()
    }

    /// Ends Claude Code, which keeps the conversation for its next start.
    async fn end(&self, line: &mut Line) {
        let Some(running) = &line.running else {
            return;
        };
        running.link.process.finish().await;
        line.session = running.link.session().or(line.session.take());
        line.running = None;
        *self.link.lock().expect("Claude Code's link poisoned") = None;
    }

    /// Ends Claude Code once it has done nothing for `wait` since the reply that
    /// was the chat's `replies`th.
    async fn rest(chat: Weak<Self>, replies: u64, wait: Duration) {
        loop {
            tokio::time::sleep(wait).await;
            let Some(chat) = chat.upgrade() else { return };
            // A reply that begins now may still fail before it changes anything.
            let Ok(mut line) = chat.line.clone().try_lock_owned() else {
                continue;
            };
            if line.replies != replies {
                return;
            }
            if chat.link().is_none_or(|link| !link.works()) {
                chat.end(&mut line).await;
                return;
            }
        }
    }

    /// Has Claude Code running for `route` and the chat's permissions.
    async fn ready(
        &self,
        line: &mut Line,
        route: &ModelRoute,
        saved: Option<Saved>,
        by_person: bool,
    ) -> Result<(), Failure> {
        let permission = self.host.permission();
        let ultracode = self.host.ultracode();
        let full_access = permission.mode == FULL_ACCESS;
        if let Some(running) = &mut line.running {
            // Without an effort the person's own setting counts, which Claude
            // Code reads only when it starts.
            let restart = (running.effort.is_some() && route.reasoning_effort.is_none())
                || (full_access && !running.full_access);
            let open = running.link.open();
            if open && restart && running.link.rounds() == 0 && running.link.holds_work() {
                return Err(failure(
                    "busy",
                    "Claude has work in the background that this change would end. Wait for it or stop it, then send the message again.",
                ));
            }
            if !open || (restart && !running.link.works()) {
                self.end(line).await;
            } else {
                return running
                    .change(route, ultracode, permission, by_person)
                    .await;
            }
        }
        let conversation = match (line.session.clone(), saved) {
            (Some(session), _) => Conversation::Resume(session),
            (None, Some(saved)) if saved.chat == self.id => Conversation::Resume(saved.session),
            (None, Some(saved)) => Conversation::Fork {
                from: saved.session,
                until: saved.message,
                id: Uuid::new_v4().to_string(),
            },
            (None, None) => Conversation::New(Uuid::new_v4().to_string()),
        };
        let place = self.host.place()?;
        let mut environment = place.environment.iter();
        let home = environment.find(|(name, _)| name == "HOME");
        let home = home.map(|(_, home)| PathBuf::from(home));
        let folders = Folders::new(&place.folder, &place.folders, home);
        let start = Start {
            helper: place.helper,
            program: place.program,
            environment: place.environment,
            folder: place.folder,
            title: place.title,
            folders: place.folders,
            instructions: place.instructions,
            conversation,
            model: route.model.clone(),
            effort: route.reasoning_effort.clone(),
            ultracode,
            permission_mode: permission.mode.clone(),
            tool_server: Some(TOOL_SERVER.to_owned()),
        };
        let usage_generation = self.host.usage_generation();
        let (process, received) = Process::start(&start).map_err(|error| {
            failure("not-started", format!("Claude Code did not start: {error}"))
        })?;
        process.send(wire::initialize(&Uuid::new_v4().to_string()));
        let link = Link::new(process, self.host.clone(), usage_generation);
        let (reply, messages) = mpsc::unbounded_channel();
        tokio::spawn(Link::listen(Arc::downgrade(&link), received, reply));
        match (&start.conversation, start.title) {
            // An older conversation keeps the title it has, whatever the start says.
            (Conversation::Resume(_) | Conversation::Fork { .. }, Some(title)) => {
                link.rename(&title)
            }
            (_, title) => link.named(title),
        }
        *self.link.lock().expect("Claude Code's link poisoned") = Some(link.clone());
        let running = line.running.insert(Running {
            link,
            messages,
            kept: None,
            read: HashSet::new(),
            done: HashSet::new(),
            stop: JoinSet::new(),
            model: start.model,
            effort: start.effort,
            ultracode,
            full_access,
            limits: no_limits(&folders),
            folders,
            mode: permission.mode.clone(),
        });
        running.limit(&permission).await
    }
}

/// The settings of a permission without limits.
fn no_limits(folders: &Folders) -> Value {
    let permission = Permission {
        mode: ASKS.to_owned(),
        writes: Writes::Anywhere,
        asks: true,
    };
    permission.settings(folders)
}

impl Running {
    async fn change(
        &mut self,
        route: &ModelRoute,
        ultracode: Option<bool>,
        permission: Permission,
        by_person: bool,
    ) -> Result<(), Failure> {
        let refused = |error| failure("not-changed", error);
        if self.model != route.model {
            let model = &route.model;
            let change = |request: &str| wire::set_model(request, model);
            self.link.change(change).await.map_err(refused)?;
            self.model.clone_from(model);
        }
        let effort = route.reasoning_effort.as_deref();
        let effort = effort.filter(|effort| self.effort.as_deref() != Some(*effort));
        if effort.is_some() || self.ultracode != ultracode {
            let change = |request: &str| wire::set_effort(request, effort, ultracode);
            self.link.change(change).await.map_err(refused)?;
            self.effort = effort.map(str::to_owned).or(self.effort.take());
            self.ultracode = ultracode;
        }
        // Claude can turn plan mode on itself and stays in it when its plan is
        // refused. Only the person's next message lets it go on.
        let mode = &permission.mode;
        let planned = by_person && mode != wire::PLANNING && self.link.planned();
        if mode == FULL_ACCESS && !self.full_access {
            // The next start gives it.
            return Ok(());
        }
        self.limit(&permission).await?;
        if self.mode != *mode || planned {
            let change = |request: &str| wire::set_permission_mode(request, mode);
            let changed = self.link.change(change).await;
            if changed.is_err() && planned && mode == FULL_ACCESS {
                // An organization can forbid full access.
                let change = |request: &str| wire::set_permission_mode(request, ASKS);
                self.link.change(change).await.map_err(refused)?;
            } else {
                changed.map_err(refused)?;
            }
            self.mode.clone_from(mode);
        }
        Ok(())
    }

    /// Has Claude Code hold the limits of `permission` before it reads on.
    async fn limit(&mut self, permission: &Permission) -> Result<(), Failure> {
        let limits = permission.settings(&self.folders);
        if self.limits != limits {
            let change = |request: &str| wire::set_settings(request, limits.clone());
            let changed = self.link.change(change).await;
            changed.map_err(|error| failure("not-changed", error))?;
            self.limits = limits;
        }
        Ok(())
    }
}

/// One reply of DSH's log. It ends with calls or with Claude's work.
struct Reply {
    chat: Arc<Shared>,
    line: OwnedMutexGuard<Line>,
    link: Arc<Link>,
    signal: Cancellation,
    model: String,
    chunks: VecDeque<StreamChunk>,
    /// The open blocks, by Claude's index within its current message.
    blocks: HashMap<u64, Open>,
    next_block: u64,
    /// The messages of this request that Claude Code was given.
    asked: HashSet<String>,
    reading: bool,
    calls: bool,
    message: Option<String>,
    stopped: Option<String>,
    tokens: Tokens,
    failed: Option<Failure>,
    /// Where the request stands in the chat.
    at: StepPosition,
    /// The failed attempts of the open request: their id, and the last of them.
    retry: Option<(String, u64)>,
    /// Until when Claude Code waits before it tries again.
    waits_until: Option<Instant>,
    /// The id of the compaction that is going on.
    compaction: Option<String>,
    /// The last chunk was given out, or an error.
    over: bool,
}

struct Open {
    index: u64,
    block: ContentBlock,
}

impl Reply {
    async fn open(
        chat: Arc<Shared>,
        route: &ModelRoute,
        request: &ModelRequest,
        signal: Cancellation,
    ) -> Result<Self, Failure> {
        let mut line = chat.line.clone().lock_owned().await;
        let (saved, new) = unanswered(&request.messages);
        let by_person = new
            .iter()
            .any(|message| by_person(message) && !sets_size(message));
        chat.ready(&mut line, route, saved, by_person).await?;
        let Some(running) = &mut line.running else {
            return Err(gone());
        };
        let link = running.link.clone();
        running.stop = JoinSet::new();
        let (stopped, stops) = (signal.clone(), Arc::downgrade(&link));
        let host = chat.host.clone();
        running.stop.spawn(async move {
            stopped.cancelled().await;
            if let Some(link) = stops.upgrade() {
                link.stop();
                host.stopped();
            }
        });
        let mut asked = HashSet::new();
        for message in &new {
            if let Some(id) = &message.id {
                let typed = self::by_person(message);
                let content = chat.host.content(message);
                asked.extend(link.give(id, &message.content, true, typed, || true, content).await);
            }
        }
        asked.retain(|id| !running.read.contains(id) && !running.done.contains(id));
        line.replies += 1;
        let mut reply = Self {
            model: route.model.clone(),
            asked,
            chat,
            line,
            link,
            signal,
            chunks: VecDeque::new(),
            blocks: HashMap::new(),
            next_block: 0,
            reading: false,
            calls: false,
            message: None,
            stopped: None,
            tokens: Tokens::default(),
            failed: None,
            at: request.position,
            retry: None,
            waits_until: None,
            compaction: None,
            over: false,
        };
        if !reply.expects() {
            // Claude may have answered a message that was sent ahead already.
            if new.is_empty() {
                reply.over = true;
                return Err(failure(
                    "nothing-new",
                    "There is no new message for Claude.",
                ));
            }
            reply.finish(FinishReason::Stop);
        }
        Ok(reply)
    }

    /// Whether more of Claude's messages belong to this reply.
    fn expects(&self) -> bool {
        let Some(running) = &self.line.running else {
            return false;
        };
        let waits = |id: &String| !running.read.contains(id) && !running.done.contains(id);
        self.reading
            || self.link.rounds() > 0
            || running.kept.is_some()
            || self.asked.iter().any(waits)
    }

    async fn next(&mut self) -> Option<Result<StreamChunk, Failure>> {
        loop {
            if let Some(chunk) = self.chunks.pop_front() {
                return Some(Ok(chunk));
            }
            if self.over {
                return None;
            }
            let running = self.line.running.as_mut()?;
            let message = match running.kept.take() {
                Some(message) => Some(message),
                None => {
                    let retries = self.waits_until.map(|until| until - Instant::now());
                    tokio::select! {
                        biased;
                        _ = self.signal.cancelled() => return None,
                        message = running.messages.recv() => message,
                        _ = tokio::time::sleep(retries.unwrap_or(SILENCE)) => {
                            if retries.is_some() {
                                self.tries();
                                continue;
                            }
                            self.over = true;
                            self.link.stop();
                            return Some(Err(failure("silent", SILENT)));
                        }
                    }
                }
            };
            let taken = match message {
                Some(message) => self.take(message),
                None => Err(self.failed.take().unwrap_or_else(gone)),
            };
            if let Err(failure) = taken {
                self.over = true;
                return Some(Err(failure));
            }
        }
    }

    /// Claude Code sends the failed request again.
    fn tries(&mut self) {
        let waited = self.waits_until.take();
        if let Some((id, attempt)) = self.retry.as_ref().filter(|_| waited.is_some()) {
            self.chat.host.retried(self.at, id, *attempt);
        }
    }

    fn compacts(&mut self, state: Compaction) {
        let id = match state {
            Compaction::Started if self.compaction.is_some() => return,
            Compaction::Started => {
                let id = Uuid::new_v4().to_string();
                self.compaction = Some(id.clone());
                Some(id)
            }
            _ => self.compaction.take(),
        };
        if let Some(id) = id {
            self.chat.host.compacts(self.at, &id, &state);
        }
    }

    fn take(&mut self, message: Received) -> Result<(), Failure> {
        if let Received::Message { id, state } = message {
            let Some(running) = &mut self.line.running else {
                return Err(gone());
            };
            match state {
                MessageState::Queued => return Ok(()),
                MessageState::Started => {
                    self.reading = true;
                    running.read.insert(id);
                }
                MessageState::Completed | MessageState::Cancelled => {
                    running.done.insert(id);
                }
            }
            // Claude Code does not answer a message twice, which can happen after
            // DSH ended before it wrote the answer down.
            if !self.expects() {
                self.finish(FinishReason::Stop);
            }
            return Ok(());
        }
        match message {
            Received::Retry(retry) => {
                self.tries();
                let id = self.retry.take().map(|(id, _)| id);
                let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
                self.chat.host.retries(self.at, &id, &retry);
                self.waits_until = Some(Instant::now() + Duration::from_millis(retry.wait_ms));
                self.retry = Some((id, retry.attempt));
            }
            Received::Compaction(state) => self.compacts(state),
            Received::Piece(piece) => {
                self.tries();
                self.retry = None;
                self.piece(piece);
            }
            Received::Written { id, plan, .. } => {
                self.message = Some(id);
                if let Some(plan) = plan {
                    self.plan(plan);
                }
            }
            Received::Output(text) => self.text(text),
            Received::Failed { kind, text } => self.failed = Some(refused(&kind, text)),
            Received::Ended(ended) => {
                self.tries();
                self.link.round_read();
                self.reading = false;
                if let Some(window) = ended.context_window {
                    let mut windows = self.chat.windows.lock().expect("context windows poisoned");
                    windows.insert(self.model.clone(), window);
                }
                if ended.is_error {
                    let failed = self.failed.take();
                    let mut failure = match (self.link.limit(), ended.status) {
                        (Some(limit), _) => failure("limit", limit.to_string()),
                        (None, Some(429)) => failure("limit", TOO_MANY),
                        (None, Some(529)) => failure("overloaded", OVERLOADED),
                        _ => failed.unwrap_or_else(|| refused("", ended.text)),
                    };
                    failure.provider.status = ended.status;
                    return Err(failure);
                }
                if !self.expects() {
                    let cut = self.stopped.as_deref() == Some("max_tokens");
                    self.finish(if cut {
                        FinishReason::MaxTokens { max_tokens: None }
                    } else {
                        FinishReason::Stop
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn piece(&mut self, piece: Piece) {
        match piece {
            Piece::Begin { tokens } => {
                if self.next_block > 0 && self.begins_after_a_steered_message() {
                    if let Some(running) = &mut self.line.running {
                        running.kept = Some(Received::Piece(piece));
                    }
                    return self.finish(FinishReason::Stop);
                }
                self.blocks.clear();
                self.tokens = Tokens {
                    output: self.tokens.output,
                    ..tokens
                };
            }
            Piece::Block { index, kind } => {
                let (block_type, block) = match kind {
                    Block::Text => (
                        BlockType::Text,
                        ContentBlock::Text {
                            text: String::new(),
                        },
                    ),
                    Block::Thinking => {
                        let text = String::new();
                        (BlockType::Reasoning, ContentBlock::Reasoning { text })
                    }
                    Block::Tool { id, name } => {
                        let call = ToolRequest {
                            id: id.into(),
                            name: known_name(name),
                            arguments: String::new(),
                        };
                        (BlockType::ToolCall, ContentBlock::ToolCall(call))
                    }
                    Block::Other => return,
                };
                let own = self.next_block;
                self.next_block += 1;
                self.chunks.push_back(StreamChunk::BlockStart {
                    index: own,
                    block_type,
                });
                if let ContentBlock::ToolCall(call) = &block {
                    self.calls = true;
                    self.chunks.push_back(StreamChunk::ToolCallDelta {
                        index: own,
                        id: call.id.clone(),
                        name: Some(call.name.clone()),
                        arguments_delta: String::new(),
                    });
                }
                self.blocks.insert(index, Open { index: own, block });
            }
            Piece::Text { index, text: part }
            | Piece::Thinking { index, text: part }
            | Piece::Input { index, json: part } => {
                let Some(open) = self.blocks.get_mut(&index) else {
                    return;
                };
                let index = open.index;
                self.chunks.push_back(match &mut open.block {
                    ContentBlock::Text { text } => {
                        text.push_str(&part);
                        StreamChunk::TextDelta { index, text: part }
                    }
                    ContentBlock::Reasoning { text } => {
                        text.push_str(&part);
                        StreamChunk::ReasoningDelta { index, text: part }
                    }
                    // Its arguments come whole, with the plan.
                    ContentBlock::ToolCall(call) if call.name == PLAN_CALL => return,
                    ContentBlock::ToolCall(call) => {
                        call.arguments.push_str(&part);
                        StreamChunk::ToolCallDelta {
                            index,
                            id: call.id.clone(),
                            name: None,
                            arguments_delta: part,
                        }
                    }
                });
            }
            Piece::BlockEnd { index } => {
                let Some(Open { index, mut block }) = self.blocks.remove(&index) else {
                    return;
                };
                if let ContentBlock::ToolCall(call) = &mut block
                    && call.arguments.is_empty()
                {
                    call.arguments = "{}".to_owned();
                }
                self.chunks
                    .push_back(StreamChunk::BlockEnd { index, block });
            }
            Piece::Stopped { reason, tokens } => {
                self.stopped = reason;
                self.tokens.output += tokens.output;
            }
            Piece::End if self.calls => self.finish(FinishReason::ToolCalls),
            Piece::End => {}
        }
    }

    /// A text that was not streamed.
    fn text(&mut self, text: String) {
        let index = self.next_block;
        self.next_block += 1;
        let block = ContentBlock::Text { text: text.clone() };
        self.chunks.extend([
            StreamChunk::BlockStart {
                index,
                block_type: BlockType::Text,
            },
            StreamChunk::TextDelta { index, text },
            StreamChunk::BlockEnd { index, block },
        ]);
    }

    fn plan(&mut self, arguments: String) {
        for open in self.blocks.values_mut() {
            if let ContentBlock::ToolCall(call) = &mut open.block
                && call.name == PLAN_CALL
            {
                call.arguments.clone_from(&arguments);
                self.chunks.push_back(StreamChunk::ToolCallDelta {
                    index: open.index,
                    id: call.id.clone(),
                    name: None,
                    arguments_delta: arguments,
                });
                return;
            }
        }
    }

    /// DSH has a message that was sent ahead still among its waiting ones. Its
    /// place in the log is before the reply to it, so that is a step of its own.
    fn begins_after_a_steered_message(&self) -> bool {
        let running = self.line.running.as_ref();
        running.is_some_and(|running| running.read.iter().any(|id| self.link.sent_ahead(id)))
    }

    fn finish(&mut self, reason: FinishReason) {
        let usage = usage(self.tokens);
        self.chunks.push_back(StreamChunk::Usage { usage });
        let session = self.link.session();
        self.chunks.push_back(StreamChunk::Finish {
            reason,
            replay_state: session.map(|session| {
                let chat = self.chat.id.clone();
                let message = self.message.take();
                Saved {
                    chat,
                    session,
                    message,
                }
                .write()
            }),
        });
        self.over = true;
    }
}

pub(super) fn usage(tokens: Tokens) -> TokenUsage {
    let Tokens {
        input,
        output,
        cache_read,
        cache_write,
    } = tokens;
    TokenUsage {
        input_tokens: input,
        output_tokens: output,
        total_tokens: Some(input + output + cache_read + cache_write),
        cache_read_tokens: Some(cache_read),
        cache_write_tokens: Some(cache_write),
        reasoning_tokens: None,
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.compacts(Compaction::Failed("The compaction was stopped.".to_owned()));
        if !self.over || !self.chunks.is_empty() {
            self.link.stop();
        }
        if let (Some(wait), Ok(runtime)) = (self.chat.host.rests_after(), Handle::try_current()) {
            let chat = Arc::downgrade(&self.chat);
            runtime.spawn(Shared::rest(chat, self.line.replies, wait));
        }
    }
}

/// DSH's name for the call that hands a plan over.
const PLAN_CALL: &str = "exit_plan_mode";

/// DSH's name for a tool of Claude Code that does the same, for the title and
/// icon of its calls. Any other tool keeps its name.
pub(super) fn known_name(name: String) -> String {
    let known = match name.as_str() {
        "Bash" => "bash",
        "Read" => "read",
        "Write" => "write",
        "Edit" => "edit",
        "Grep" => "grep",
        "Glob" => "glob",
        "WebFetch" => "web_fetch",
        "WebSearch" => "web_search",
        "TodoWrite" => "todo_write",
        "Agent" | "Task" => "subagent",
        "AskUserQuestion" => "ask_user_question",
        "ExitPlanMode" => PLAN_CALL,
        "Workflow" => "workflow",
        _ => return name,
    };
    known.to_owned()
}

fn refused(kind: &str, text: String) -> Failure {
    if kind == "authentication_failed" {
        let message = "Claude Code is not signed in. Sign in under Settings > Claude Agent.";
        return failure("not-signed-in", message);
    }
    if text.starts_with("No conversation found") {
        let message = "Claude Code no longer has this conversation. Start a new chat.";
        return failure("no-conversation", message);
    }
    let text = if text.is_empty() {
        "Claude Code did not say why.".to_owned()
    } else {
        text
    };
    failure("refused", text)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
