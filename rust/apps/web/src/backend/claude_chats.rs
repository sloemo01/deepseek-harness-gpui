//! Chats that the person's own Claude Code answers. It appears as the provider
//! "Claude Agent": its models are in the model menu, and its questions about
//! permissions, answers and plans use the cards of DSH.
mod contexts;
mod plan_usage;
pub mod ultracode;

use self::{contexts::Contexts, plan_usage::PlanUsage};
use super::*;
use base64::Engine as _;
use dsh_api_session_controller::units::u002::agent_program::{AgentProgram, ProgramChat};
use dsh_attachment_attachment::units::u009a::{
    FileAttachmentRef, ImageAttachmentRef, ImageRequestTarget,
};
use dsh_boot_app_boot::units::u093a::program_questions::{ask_user, planning};
use dsh_cordis::WeakServices;
use dsh_core::{
    events::{EventEnvelope, Message},
    ids::{SessionId, ToolCallId},
};
use dsh_core_agent::{Agent, Cancellation, InboxNotification, UserMessage};
use dsh_core_agent_loop::{
    Failure, ModelAdapter, ModelRoute, PreparedModel, ReasoningEffortSelector, StepPosition,
    ToolOutcome, ToolRequest,
};
use dsh_core_tools::units::u022b::ToolSignal;
use dsh_interaction_permission_presets::units::u006b::{AUTO_PRESET, ApprovalPolicy, SandboxMode};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalAgent, ApprovalOutcome, ApprovalRequest, ApprovalService, DisplayReason,
};
use dsh_interaction_user_questions::units::u006c::{AskUserQuestionAnswer, AskUserQuestionItem};
use dsh_llm_llm::units::{
    u085b::types::{
        ContentBlock, FinishReason as LlmFinish, GenerateOptions, LlmModelInfo,
        LlmModelReasoningInfo, LlmProviderInfo, LlmReasoningEffortInfo, LlmResolvedModelInfo,
        ModelModality, StreamChunk as LlmChunk,
    },
    u085c::{
        content::file_handle_text,
        error::LlmError,
        runtime::{LlmAdapter, LlmStream},
    },
};
use dsh_subagent_subagent_claude_code::chat::context::Context;
use dsh_subagent_subagent_claude_code::chat::{
    about::{About, Command, about},
    agent::{AgentChat, AgentWork},
    helper::Helper,
    once::{SMALL, once},
    permission::{ASKS, EDITS, FULL_ACCESS, Permission, REVIEWS, Writes},
    session::{Chat, Decision, Host, Place, WeakChat, Work, conversation_of},
    usage::{Request as UsageRequest, usage},
    wire::{AgentNotice, Ask, Compaction, Limit, PLANNING, Retry},
};
use std::{
    ffi::{OsStr, OsString},
    sync::{OnceLock, Weak},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

use super::{
    claude_jobs,
    subagent_desk::{Caller, SubagentDesk, instructions, tools},
};
use dsh_boot_app_boot::units::u093a::jobs_factories::JobsService;

pub const PROVIDER: &str = "claude-code";
/// Protocol versions of the tool server, the newest first.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// How long the Claude Code of a subagent stays after its last work. It takes
/// some 60 MB, also when the subagent is done.
const SUBAGENT_RESTS_AFTER: Duration = Duration::from_secs(120);
/// How long an answer of Claude Code's is used before it is asked again.
const KNOWN_FOR: Duration = Duration::from_secs(600);
/// How long Claude Code may take to tell what fills the context.
const CONTEXT_ANSWER: Duration = Duration::from_secs(5);
/// Commands of Claude Code that DSH has its own controls or rows for. After
/// `/clear` Claude would no longer know what the chat shows.
const OWN: [&str; 5] = ["clear", "effort", "file", "fork", "model"];
/// The largest picture Claude takes among many: its longer side, and its bytes
/// before they are written as text.
const LONGEST_SIDE: u32 = 2_000;
const PICTURE_BYTES: u64 = 3_700_000;

const NOT_NOW: &str = "DSH cannot ask the user now.";
const NO_PLAN: &str = "The plan file is empty. Write the plan to it, then call ExitPlanMode again.";
const PLANNED: &str = "DSH shows your plan to the user. Stop here and wait: their next message says what to change, or tells you to carry it out.";
const PLAN_MODE_ON: &str = "They turned plan mode on themselves. Before you can carry it out, they have to turn it off with the Plan button in the message box: tell them so.";

fn failed(code: &str, message: impl Into<String>) -> Failure {
    Failure::new(format!("claude-code/{code}"), message)
}

type AboutEntries = HashMap<PathBuf, Arc<tokio::sync::OnceCell<(Instant, About)>>>;

pub struct ClaudeChats {
    /// Empty until the profile has started.
    services: Arc<SyncMutex<Option<WeakServices>>>,
    attachments: Arc<dyn AttachmentStore>,
    helper: Helper,
    home: PathBuf,
    backend: OnceLock<Weak<BrowserBackend>>,
    /// What Claude Code said about itself, by the folder it was asked in.
    known: AsyncMutex<AboutEntries>,
    usage: Arc<PlanUsage>,
    open: SyncMutex<HashMap<String, WeakChat>>,
    /// The context windows of Claude's models, also when `known` is outdated.
    windows: SyncMutex<HashMap<String, u64>>,
    contexts: Contexts,
    /// Held while conversations are deleted.
    forgetting: AsyncMutex<()>,
    /// Claude's own agents, by the id of the chat that is about to show each.
    agents: SyncMutex<HashMap<String, AgentChat>>,
}

impl ClaudeChats {
    /// `None` when this DSH comes without the Agent SDK.
    pub fn new(
        services: Arc<SyncMutex<Option<WeakServices>>>,
        attachments: Arc<dyn AttachmentStore>,
        state_root: &Path,
    ) -> Option<Arc<Self>> {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let sdk = folder("DSH_RUNTIME_DIR")?.join("claude-agent-sdk/sdk.mjs");
        let node = folder("DSH_NODE_EXECUTABLE")?;
        sdk.is_file().then(|| {
            Arc::new(Self {
                services,
                attachments,
                helper: Helper::new(node, sdk),
                home: folder("HOME").unwrap_or_default(),
                backend: OnceLock::new(),
                known: AsyncMutex::default(),
                usage: Arc::default(),
                open: SyncMutex::default(),
                windows: SyncMutex::default(),
                contexts: Contexts::new(state_root),
                forgetting: AsyncMutex::default(),
                agents: SyncMutex::default(),
            })
        })
    }

    pub fn bind(&self, backend: &Arc<BrowserBackend>) {
        let _ = self.backend.set(Arc::downgrade(backend));
    }

    fn services(&self) -> Option<WeakServices> {
        self.services
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn backend(&self) -> Option<Arc<BrowserBackend>> {
        self.backend.get()?.upgrade()
    }

    fn agents(&self) -> std::sync::MutexGuard<'_, HashMap<String, AgentChat>> {
        self.agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Ends what Claude does in the chat, also between two turns.
    pub fn stop(&self, chat: &str) {
        let open = self
            .open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(chat) = open.get(chat).and_then(WeakChat::upgrade) {
            chat.stop();
        }
    }

    /// Whether Claude works in the chat, also between two turns.
    pub fn works(&self, chat: &str) -> bool {
        let open = self
            .open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        open.get(chat)
            .and_then(WeakChat::upgrade)
            .is_some_and(|chat| chat.works())
    }

    /// The context window of `model`. The first one asks Claude Code.
    async fn window_of(&self, model: &str) -> Option<u64> {
        let known = || {
            let windows = self.windows.lock();
            let windows = windows.unwrap_or_else(|poisoned| poisoned.into_inner());
            (windows.get(model).copied(), windows.is_empty())
        };
        match known() {
            (None, true) => {
                self.about().await.ok()?;
                known().0
            }
            (window, _) => window,
        }
    }

    /// What fills the context of `chat`, and whether Claude Code told it just
    /// now. Once that has ended this is its last answer.
    pub async fn context(&self, chat: &str) -> Option<(Context, bool)> {
        let open = self
            .open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(chat)
            .and_then(WeakChat::upgrade);
        let now = match open {
            Some(open) => tokio::time::timeout(CONTEXT_ANSWER, open.context()).await,
            None => Ok(None),
        };
        let Some(now) = now.ok().flatten() else {
            return Some((self.contexts.last(chat).await?, false));
        };
        self.contexts.keep(chat, &now).await;
        Some((now, true))
    }

    pub async fn forget_context(&self, chat: &str) {
        self.contexts.forget(chat).await;
    }

    /// Those of `chats` that may have Claude Code running.
    pub fn open_ones(&self, chats: &[SessionId]) -> Vec<Chat> {
        let open = self
            .open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let chats = chats.iter().filter_map(|id| open.get(id.as_str()));
        chats.filter_map(WeakChat::upgrade).collect()
    }

    /// Deletes what Claude Code keeps of `conversations`, after the Claude Code
    /// of the stopped chats `open` has ended, which writes until then.
    pub async fn forget(&self, open: Vec<Chat>, conversations: Vec<String>) {
        futures::future::join_all(open.iter().map(Chat::close)).await;
        if conversations.is_empty() {
            return;
        }
        let _one = self.forgetting.lock().await;
        if let Err(error) = self.helper.forget(&conversations, environment()).await {
            tracing::warn!("Claude Code keeps conversations of deleted subagents: {error}");
        }
    }

    fn place(&self, folder: PathBuf) -> Result<Place, Failure> {
        let program = crate::webhost::claude_code::program_in(&self.home).ok_or_else(|| {
            failed(
                "not-installed",
                "Claude Code is not installed. Install it, then open Settings > Claude Agent to sign in.",
            )
        })?;
        Ok(Place {
            helper: self.helper.clone(),
            program,
            environment: environment(),
            folder,
            title: None,
            folders: Vec::new(),
            instructions: None,
        })
    }

    async fn about(&self) -> Result<About, LlmError> {
        self.about_in(self.home.clone()).await
    }

    async fn about_in(&self, folder: PathBuf) -> Result<About, LlmError> {
        cached_about(&self.known, &self.windows, folder.clone(), async {
            let place = self.place(folder).map_err(|failure| LlmError::new(failure.message, failure.code))?;
            about(place).await.map_err(|message| LlmError::new(message, "claude-code/not-started"))
        }).await
    }

    /// What a message beginning with `/` can run in a chat of `folder`, besides
    /// DSH's own commands `ours`.
    pub async fn commands(&self, folder: PathBuf, ours: &[String]) -> Vec<Command> {
        match self.about_in(folder).await {
            Ok(about) => offered(about.commands, ours),
            Err(error) => {
                tracing::warn!("the commands of Claude Code are not known: {error}");
                Vec::new()
            }
        }
    }

    /// How much of the plan is used. Cache-only callers never launch Claude Code.
    pub async fn usage(&self, fresh: bool, cached_only: bool) -> Value {
        if cached_only {
            return self.usage.cached().await;
        }
        let ask = async {
            let place = self.place(self.home.clone());
            usage(place.map_err(|failure| failure.message)?).await
        };
        self.usage.read(fresh, ask).await
    }

    pub fn forget_usage(&self) {
        self.usage.forget();
    }

    /// Has the models asked for again, such as after a sign-in.
    pub async fn forget_models(&self) {
        self.known.lock().await.clear();
    }
}

async fn cached_about(
    known: &AsyncMutex<AboutEntries>,
    windows: &SyncMutex<HashMap<String, u64>>,
    folder: PathBuf,
    ask: impl Future<Output = Result<About, LlmError>>,
) -> Result<About, LlmError> {
    let entry = {
        let mut known = known.lock().await;
        known.retain(|_, entry| match entry.get() {
            Some((asked, _)) => asked.elapsed() < KNOWN_FOR,
            None => Arc::strong_count(entry) > 1,
        });
        Arc::clone(known.entry(folder.clone()).or_default())
    };
    let (_, found) = entry.get_or_try_init(|| async {
        let found = ask.await?;
        let known = known.lock().await;
        // An account change can remove the entry while its helper is answering.
        if known.get(&folder).is_some_and(|current| Arc::ptr_eq(current, &entry)) {
            windows.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend(found.models.iter().filter_map(|model| Some((model.id.clone(), model.context_window?))));
        }
        Ok::<_, LlmError>((Instant::now(), found))
    }).await?;
    Ok(found.clone())
}

/// Those of Claude Code's `commands` that a chat lists beside DSH's own, `ours`.
fn offered(mut commands: Vec<Command>, ours: &[String]) -> Vec<Command> {
    commands
        .retain(|command| !OWN.contains(&command.name.as_str()) && !ours.contains(&command.name));
    commands
}

/// The model for the titles of Claude chats where Claude is the default too.
pub fn title_model() -> (String, String) {
    (PROVIDER.to_owned(), SMALL.to_owned())
}

/// The instructions and the message of a request for a title, and `None` for any
/// other request.
fn title_request(options: &GenerateOptions) -> Option<(String, String)> {
    let asks = options.messages.iter().any(|message| {
        let source = message.message().map(|message| json!(message.source()));
        source.is_some_and(|source| source["kind"] == "dsh-session-title-llm")
    });
    let said = |role: &str| {
        let messages = options.messages.iter();
        let blocks = messages
            .filter(|message| message.role() == role)
            .flat_map(|message| message.content());
        let texts = blocks.filter_map(|block| match block {
            ContentBlock::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    let mut instructions = said("system");
    instructions.extend(options.system.as_deref());
    asks.then(|| (instructions.join("\n\n"), said("user").join("\n\n")))
}

/// A reply that arrives in one piece.
fn whole(text: String) -> [LlmChunk; 4] {
    let block = ContentBlock::Text {
        text: text.clone(),
        extra: Default::default(),
    };
    [
        LlmChunk::BlockStart {
            index: 0.0,
            block_type: "text".to_owned(),
        },
        LlmChunk::TextDelta { index: 0.0, text },
        LlmChunk::BlockEnd { index: 0.0, block },
        LlmChunk::Finish {
            reason: LlmFinish::Stop,
            replay_state: None,
        },
    ]
}

/// Whether `name` tells a program that it runs inside a session of Claude Code,
/// as when DSH was opened from one. The chats of DSH are none of its parts.
fn of_another_session(name: &OsStr) -> bool {
    const NAMES: [&str; 12] = [
        "CLAUDECODE",
        "CLAUDE_AGENT_SDK_VERSION",
        "CLAUDE_CODE_CHILD_SESSION",
        "CLAUDE_CODE_DESKTOP_APP_VERSION",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_EXECPATH",
        "CLAUDE_CODE_HOST_SESSION_ID",
        "CLAUDE_CODE_MESSAGING_SOCKET",
        "CLAUDE_CODE_SESSION_ATTENDED",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_EFFORT",
        "CLAUDE_PID",
    ];
    NAMES.iter().any(|own| name == *own)
}

/// The environment of Claude Code.
fn environment() -> Vec<(OsString, OsString)> {
    dsh_subprocess_subprocess::units::u111c::environment::scrubbed_parent_env()
        .into_iter()
        .filter(|(name, _)| !of_another_session(name))
        .chain(claude_settings())
        .collect()
}

/// Claude Code's own ids of the conversations behind the log of `chat`.
pub fn conversations(chat: &str, events: &[EventEnvelope]) -> Vec<String> {
    let replies = events
        .iter()
        .filter(|event| event.kind == "assistant/message");
    let found: BTreeSet<_> = replies
        .filter_map(|event| conversation_of(chat, &event.data["message"]["source"]["replayState"]))
        .collect();
    found.into_iter().collect()
}

/// Names DSH as the app of a chat the person started, so that Claude Code lists
/// the chat, such as in `/resume`. Its lists leave out chats under the Agent
/// SDK's own name, which subagents keep.
fn app_name(is_subagent: bool) -> Option<(OsString, OsString)> {
    (!is_subagent).then(|| ("CLAUDE_CODE_ENTRYPOINT".into(), "dsh".into()))
}

/// How the person reaches Claude, which the scrub of credentials takes out. DSH
/// hands these on and keeps none of them.
fn claude_settings() -> impl Iterator<Item = (OsString, OsString)> {
    std::env::vars_os().filter(|(name, _)| {
        name.to_str().is_some_and(|name| {
            name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE_CODE_USE_")
        })
    })
}

#[async_trait]
impl LlmAdapter for ClaudeChats {
    fn provider_info(&self, provider: &str) -> LlmProviderInfo {
        LlmProviderInfo {
            id: provider.to_owned(),
            name: "Claude Agent".to_owned(),
        }
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
        // Without Claude Code there is no such provider to show.
        if crate::webhost::claude_code::program_in(&self.home).is_none() {
            return Ok(Vec::new());
        }
        let about = self.about().await?;
        let models = about.models.into_iter().map(|model| LlmModelInfo {
            provider: provider.to_owned(),
            id: model.id,
            name: model.name,
            description: model.description,
            input_modalities: Some(vec![ModelModality::Text, ModelModality::Image]),
            badge: None,
        });
        Ok(models.collect())
    }

    async fn resolve_model(
        &self,
        provider: &str,
        model: &str,
        _signal: Option<CancellationToken>,
    ) -> Result<LlmResolvedModelInfo, LlmError> {
        let about = self.about().await?;
        let found = about.models.into_iter().find(|known| known.id == model);
        let efforts = found
            .as_ref()
            .map(|found| found.efforts.clone())
            .unwrap_or_default();
        Ok(LlmResolvedModelInfo {
            provider: provider.to_owned(),
            id: model.to_owned(),
            name: found.as_ref().map_or(model, |found| &found.name).to_owned(),
            description: found.and_then(|found| found.description),
            input_modalities: Some(vec![ModelModality::Text, ModelModality::Image]),
            badge: None,
            context: None,
            default_max_tokens: None,
            reasoning: (!efforts.is_empty()).then(|| LlmModelReasoningInfo {
                efforts: efforts
                    .into_iter()
                    .map(|id| LlmReasoningEffortInfo {
                        name: id.clone(),
                        id: id.into(),
                        description: None,
                    })
                    .collect(),
                default_effort: None,
            }),
            system_prompt_update: None,
            tool_update: None,
        })
    }

    /// Only whole chats run through Claude Code, and of the single requests the
    /// one for a chat's title.
    fn stream(&self, options: GenerateOptions) -> LlmStream {
        let Some((instructions, message)) = title_request(&options) else {
            let refused = LlmError::new(
                "Claude Code answers chats only. Select another model for this.",
                "claude-code/chats-only",
            );
            return futures::stream::iter([Err(refused)]).boxed();
        };
        let place = self.place(self.home.clone());
        let answer = async move {
            let mut place =
                place.map_err(|failure| LlmError::new(failure.message, failure.code))?;
            place.instructions = Some(instructions);
            let text = once(place, options.model, options.reasoning_effort, message)
                .await
                .map_err(|message| LlmError::new(message, "claude-code/not-answered"))?;
            Ok(whole(text))
        };
        futures::stream::once(answer)
            .flat_map(|answer: Result<_, LlmError>| match answer {
                Ok(chunks) => futures::stream::iter(Vec::from(chunks.map(Ok))),
                Err(error) => futures::stream::iter(vec![Err(error)]),
            })
            .boxed()
    }
}

/// The provider's side of the turn composition.
pub struct Program(pub Arc<ClaudeChats>);

#[derive(Default)]
struct SteeringVersions {
    next: u64,
    pending: HashMap<String, u64>,
}

impl SteeringVersions {
    fn start(&mut self, id: &str) -> u64 {
        self.next += 1;
        self.pending.insert(id.to_owned(), self.next);
        self.next
    }

    fn current(&self, id: &str, version: u64) -> bool {
        self.pending.get(id) == Some(&version)
    }

    fn invalidate(&mut self, id: &str) {
        self.pending.remove(id);
    }

    fn finish(&mut self, id: &str, version: u64) {
        if self.current(id, version) {
            self.invalidate(id);
        }
    }
}

impl AgentProgram for Program {
    fn provider(&self) -> &str {
        PROVIDER
    }

    fn open(&self, agent: &Arc<Agent>) -> Arc<dyn ProgramChat> {
        let id = agent.id().to_string();
        if let Some(own) = self.0.agents().remove(&id) {
            return Arc::new(Own(own));
        }
        let seat = Seat {
            chats: self.0.clone(),
            agent: Arc::downgrade(agent),
            id: id.clone(),
            shown: SyncMutex::default(),
        };
        let chat = Chat::new(id.clone(), Arc::new(seat));
        {
            let open = self.0.open.lock();
            let mut open = open.unwrap_or_else(|poisoned| poisoned.into_inner());
            open.retain(|_, chat| chat.upgrade().is_some());
            open.insert(id, chat.downgrade());
        }
        let weak = chat.downgrade();
        let chats = Arc::downgrade(&self.0);
        let versions = Arc::new(SyncMutex::new(SteeringVersions::default()));
        agent.observe_inbox(move |notice| {
            let Some(chat) = weak.upgrade() else { return };
            let pending = || versions.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match notice {
                InboxNotification::Inserted(message) => {
                    let Ok(message) = serde_json::from_value::<Message>(message.as_value().clone())
                    else {
                        return;
                    };
                    let Some(id) = message.id.clone() else { return };
                    let version = pending().start(&id);
                    let (chats, versions) = (chats.clone(), versions.clone());
                    tokio::spawn(async move {
                        let pending = || versions.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        chat.steer(&message, || pending().current(&id, version)).await;
                        pending().finish(&id, version);
                        // A call that waits for subagents ends, so Claude reads it now.
                        if let Some(backend) = chats.upgrade().and_then(|chats| chats.backend()) {
                            backend.subagent_desk().look();
                        }
                    });
                }
                InboxNotification::Discarded(message) => {
                    pending().invalidate(message.id());
                    chat.withdraw(message.id());
                }
                InboxNotification::Claimed { message, .. } => {
                    pending().invalidate(message.id());
                }
            }
        });
        let weak = chat.downgrade();
        agent.session().observe(Arc::new(move |event| {
            if event.kind == "session/title"
                && let Some(title) = event.data["title"].as_str()
                && let Some(chat) = weak.upgrade()
            {
                chat.rename(title);
            }
        }));
        Arc::new(Open(chat))
    }
}

struct Open(Chat);

#[async_trait]
impl ModelAdapter for Open {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        self.0.prepare(route, signal).await
    }

    async fn prepare_selecting_effort(
        &self,
        route: &ModelRoute,
        select: &ReasoningEffortSelector,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        self.0.prepare_selecting_effort(route, select, signal).await
    }
}

#[async_trait]
impl ProgramChat for Open {
    async fn run(&self, call: &ToolRequest, signal: &Cancellation) -> ToolOutcome {
        self.0.run(call, signal).await
    }
}

/// The chat of one of Claude's own agents.
struct Own(AgentChat);

#[async_trait]
impl ModelAdapter for Own {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        self.0.prepare(route, signal).await
    }
}

#[async_trait]
impl ProgramChat for Own {
    async fn run(&self, call: &ToolRequest, signal: &Cancellation) -> ToolOutcome {
        self.0.run(call, signal).await
    }
}

/// What one chat's Claude Code asks of DSH.
struct Seat {
    chats: Arc<ClaudeChats>,
    agent: Weak<Agent>,
    id: String,
    /// The chats of Claude's own agents, by the call that started the agent and
    /// by the agent's id.
    shown: SyncMutex<HashMap<String, String>>,
}

impl Seat {
    fn desk(&self) -> Option<Arc<SubagentDesk>> {
        Some(self.chats.backend()?.subagent_desk())
    }

    /// Whether the person wrote something here that Claude has not read yet.
    fn person_waits(&self) -> bool {
        let open = self.chats.open.lock();
        let open = open.unwrap_or_else(|poisoned| poisoned.into_inner());
        let chat = open.get(&self.id).and_then(WeakChat::upgrade);
        drop(open);
        chat.is_some_and(|chat| chat.person_waits())
    }

    fn log(&self, kind: &str, row: Value) {
        let Some(chat) = self.agent.upgrade() else {
            return;
        };
        if let Err(error) = chat.append_event(kind, row) {
            tracing::warn!("a {kind} of Claude is not in the chat: {error}");
        }
    }

    fn chat(&self) -> Option<WeakChat> {
        let open = self.chats.open.lock();
        let open = open.unwrap_or_else(|poisoned| poisoned.into_inner());
        open.get(&self.id).cloned()
    }

    /// Gives one of Claude's own agents a chat below the one that started it.
    fn show(&self, work: Work, agent: AgentWork) {
        let service = self
            .chats
            .backend()
            .and_then(|backend| backend.settings.subagents());
        let (Some(service), Some(chat)) = (service, self.agent.upgrade()) else {
            return;
        };
        let id = uuid::Uuid::new_v4().to_string();
        let above = {
            let shown = self.shown.lock();
            let mut shown = shown.unwrap_or_else(|poisoned| poisoned.into_inner());
            shown.insert(work.call, id.clone());
            shown.insert(work.id.clone(), id.clone());
            work.parent.and_then(|call| shown.get(&call).cloned())
        };
        let parent = above.and_then(|above| service.exact_live_by_id(&above).ok());
        let prompt = agent.prompt.clone();
        let (claude, task) = (self.chat(), work.id);
        let stop = move || {
            if let Some(claude) = claude.as_ref().and_then(WeakChat::upgrade) {
                claude.stop_task(&task);
            }
        };
        let (ends, ended) = (Arc::downgrade(&service), id.clone());
        let stopped = move || {
            if let Some(service) = ends.upgrade()
                && let Err(error) = service.interrupt(&ended)
            {
                tracing::warn!("the chat of a stopped agent of Claude goes on: {error}");
            }
        };
        let own = AgentChat::new(agent, work.ended, stop, stopped);
        self.chats.agents().insert(id.clone(), own);
        let chats = self.chats.clone();
        tokio::spawn(async move {
            let parent = parent.unwrap_or(chat);
            let started = service.show_run(parent, &id, &work.title, &prompt).await;
            if let Err(error) = started {
                chats.agents().remove(&id);
                tracing::warn!("an agent of Claude has no chat: {error}");
            }
        });
    }

    async fn picture(&self, part: &Value) -> Option<Value> {
        let reference: ImageAttachmentRef =
            serde_json::from_value(part["attachment"].clone()).ok()?;
        let longer = reference.width.max(reference.height).max(1);
        let scale = f64::from(LONGEST_SIDE.min(longer)) / f64::from(longer);
        let side = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
        let target = ImageRequestTarget {
            width: side(reference.width),
            height: side(reference.height),
            max_image_bytes: PICTURE_BYTES,
            image_target_bytes: PICTURE_BYTES,
        };
        let picture = self
            .chats
            .attachments
            .read_image_request(&reference, target)
            .await
            .ok()?;
        Some(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": picture.media_type,
                "data": base64::engine::general_purpose::STANDARD.encode(&picture.data),
            },
        }))
    }

    async fn part(&self, part: &Value) -> Option<Value> {
        let text = |text: String| Some(json!({ "type": "text", "text": text }));
        match part["type"].as_str()? {
            "text" => part["text"]
                .as_str()
                .filter(|words| !words.is_empty())
                .and_then(|words| text(words.to_owned())),
            "image" => match self.picture(part).await {
                Some(picture) => Some(picture),
                None => text("[A picture was attached here, but it could not be read.]".to_owned()),
            },
            "file" => {
                let reference: FileAttachmentRef =
                    serde_json::from_value(part["attachment"].clone()).ok()?;
                let path = self.chats.attachments.file_host_path(&reference);
                text(file_handle_text(&reference, path.as_deref()))
            }
            _ => None,
        }
    }

    async fn questions(&self, agent: &Arc<Agent>, ask: &Ask, signal: &Cancellation) -> Decision {
        let asked = ask.input["questions"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let items: Vec<AskUserQuestionItem> = asked
            .iter()
            .enumerate()
            .filter_map(|(at, question)| {
                serde_json::from_value(json!({
                    "id": at.to_string(),
                    "question": question["question"],
                    "header": question["header"],
                    "options": question["options"].as_array().map(|options| {
                        options
                            .iter()
                            .map(|option| json!({ "label": option["label"], "description": option["description"] }))
                            .collect::<Vec<_>>()
                    }),
                    "multiSelect": question["multiSelect"].as_bool().unwrap_or_default(),
                }))
                .ok()
            })
            .collect();
        let Some(services) = self.chats.services() else {
            return Decision::Deny {
                message: NOT_NOW.to_owned(),
            };
        };
        match ask_user(&services, agent, signal, items).await {
            Ok(answer) => Decision::Allow {
                input: answered(&ask.input, &answer),
                for_session: false,
            },
            Err(message) => Decision::Deny { message },
        }
    }

    /// The chat of the agent of Claude's own that has this id or was started by
    /// this call.
    fn chat_of(&self, agent: &str) -> Option<String> {
        let shown = self.shown.lock();
        let shown = shown.unwrap_or_else(|poisoned| poisoned.into_inner());
        shown.get(agent).cloned()
    }

    /// Whose job a command is: the chat of the agent that runs it while that is
    /// open, or this one.
    fn owner_of(&self, work: &Work) -> String {
        let agent = work.parent.as_deref().and_then(|call| self.chat_of(call));
        let service = self
            .chats
            .backend()
            .and_then(|backend| backend.settings.subagents());
        let open = |id: &String| {
            let service = service.as_ref();
            service.is_some_and(|service| service.exact_live_by_id(id).is_ok())
        };
        agent.filter(open).unwrap_or_else(|| self.id.clone())
    }

    /// The chat of the agent of Claude's own that asks, once it has the call.
    async fn asking_agent(&self, ask: &Ask) -> Option<Arc<Agent>> {
        let id = self.chat_of(ask.agent.as_deref()?)?;
        let service = self.chats.backend()?.settings.subagents()?;
        if ask.host().is_some() {
            return service.exact_live_by_id(&id).ok();
        }
        for _ in 0..100 {
            if let Ok(agent) = service.exact_live_by_id(&id) {
                let events = agent.events();
                let mut latest = events.iter().rev();
                if latest
                    .any(|event| event.kind == "tool/call" && event.data["callId"] == *ask.call)
                {
                    return Some(agent);
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        None
    }

    async fn permission(&self, agent: Arc<Agent>, ask: &Ask, signal: &Cancellation) -> Decision {
        let deny = |message: &str| Decision::Deny {
            message: message.to_owned(),
        };
        let approval = self
            .chats
            .services()
            .and_then(|services| services.get::<ApprovalService>("approval"));
        let Some(approval) = approval else {
            return deny(NOT_NOW);
        };
        let mut request = ApprovalRequest::new(agent as Arc<dyn ApprovalAgent>, ask.tool.clone())
            .with_signal(ToolSignal::linked_with(signal.clone()));
        if let Some(host) = ask.host() {
            let shown = goes_online(host);
            request = request
                .with_reason(shown.en.clone())
                .with_display_reason(shown);
        } else {
            request = request.with_call_id(ToolCallId::from(ask.call.as_str()));
            // The input of a workflow is its whole script.
            let about = || ask.about.clone().filter(|_| ask.tool == "Workflow");
            if let Some(reason) = subject(&ask.tool, &ask.input).or_else(about) {
                request = request.with_reason(reason);
            }
        }
        if ask.standing {
            request = request.offering_session();
        }
        match approval.request(request.clone()).await {
            Ok(ApprovalOutcome::AllowedOnce) => Decision::Allow {
                input: ask.input.clone(),
                for_session: request.allowed_for_session(),
            },
            Ok(ApprovalOutcome::Rejected) => deny("User declined tool execution."),
            Ok(ApprovalOutcome::Cancelled) => deny("User stopped the turn."),
            _ => deny("DSH could not ask the user for permission."),
        }
    }
}

/// Whether `line` is a command of DSH that Claude Code answers in its own chats:
/// it keeps their conversation, so only it can shorten that.
pub fn runs_itself(agent: &Agent, line: &str) -> bool {
    let is_claude = agent
        .model_current()
        .is_some_and(|model| model.provider == PROVIDER);
    is_claude && line.split_whitespace().next() == Some("/compact")
}

/// What Claude may do in a chat with `preset`, whose tools of DSH are held to
/// `limits`. Without known limits it asks before every change.
fn permission_of(
    preset: Option<&str>,
    limits: Option<(SandboxMode, ApprovalPolicy)>,
    planning: bool,
) -> Permission {
    let asks = !matches!(limits, Some((_, ApprovalPolicy::Never)));
    let (mode, writes) = match limits {
        _ if preset == Some(AUTO_PRESET) => (REVIEWS, Writes::Anywhere),
        Some((SandboxMode::ReadOnly, _)) => (ASKS, Writes::Nowhere),
        Some((SandboxMode::WorkspaceWrite, _)) => (EDITS, Writes::InFolder),
        Some((SandboxMode::DangerFullAccess, ApprovalPolicy::Never)) => {
            (FULL_ACCESS, Writes::Anywhere)
        }
        _ => (ASKS, Writes::Anywhere),
    };
    let (mode, writes) = match writes {
        _ if !planning => (mode, writes),
        Writes::InFolder => (PLANNING, Writes::Nowhere),
        writes => (PLANNING, writes),
    };
    Permission {
        mode: mode.to_owned(),
        writes,
        asks,
    }
}

/// What a card says about a command that wants to reach `host`.
fn goes_online(host: &str) -> DisplayReason {
    let in_other = [
        ("zh", "允许命令连接到 {host}"),
        ("ja", "コマンドが {host} に接続することを許可"),
        ("es", "Permitir que un comando se conecte a {host}"),
        ("fr", "Autoriser une commande à se connecter à {host}"),
        ("de", "Einem Befehl erlauben, sich mit {host} zu verbinden"),
        ("ru", "Разрешить команде подключиться к {host}"),
        ("pt", "Permitir que um comando se conecte a {host}"),
    ];
    let mut reason = DisplayReason::english(format!("Allow a command to connect to {host}"));
    let in_other = in_other.map(|(code, text)| (code.to_owned(), text.replace("{host}", host)));
    reason.localized.extend(in_other);
    reason
}

/// The message under which Claude goes on by itself.
fn continues(finished: Option<&AgentNotice>) -> Value {
    let mut source = json!({ "kind": "claude-code-continues" });
    let done = finished.and_then(|work| work.done.as_ref());
    if let (Some(work), Some(done)) = (finished, done) {
        source["work"] = json!(if work.prompt.is_some() {
            "agent"
        } else if work.workflow {
            "workflow"
        } else {
            "command"
        });
        source["stopReason"] = json!(match done.status.as_str() {
            "failed" => "error",
            "stopped" => "aborted",
            status => status,
        });
    }
    let text = done.map_or("Claude goes on.", |done| done.summary.as_str());
    json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "role": "user",
        "content": [{ "type": "text", "text": text }],
        "source": source,
    })
}

/// What the card says above the call: Claude's own words for a command, or the
/// tool and what it would touch.
fn subject(tool: &str, input: &Value) -> Option<String> {
    let text = |key: &str| input[key].as_str().filter(|text| !text.trim().is_empty());
    if let Some(command) = text("command") {
        return Some(text("description").unwrap_or(command).to_owned());
    }
    ["file_path", "notebook_path", "url", "query", "description"]
        .into_iter()
        .find_map(text)
        .map(|touched| format!("{tool} · {touched}"))
}

/// Claude Code expects each answer under the words of its question.
fn answered(input: &Value, answer: &AskUserQuestionAnswer) -> Value {
    let mut answers = serde_json::Map::new();
    for item in &answer.answers {
        let question = item
            .id
            .parse::<usize>()
            .ok()
            .and_then(|at| input["questions"][at]["question"].as_str());
        let Some(question) = question else { continue };
        let words: Vec<_> = item
            .selected
            .iter()
            .cloned()
            .chain(item.custom.clone())
            .collect();
        answers.insert(question.to_owned(), words.join(", ").into());
    }
    json!({ "questions": input["questions"], "answers": answers })
}

/// Which messages of a chat Claude reads: the person's, and those of the
/// subagents it started. Notes that DSH writes for its own models are not among
/// them.
fn is_for_claude(message: &Message) -> bool {
    let kind = message
        .source
        .as_ref()
        .and_then(|source| source["kind"].as_str());
    matches!(
        kind,
        None | Some(
            "user"
                | "subagent-settled"
                | "agent-message"
                | "goal"
                | "schedule"
                | "webhook"
                | "retry"
        )
    )
}

#[async_trait]
impl Host for Seat {
    fn rests_after(&self) -> Option<Duration> {
        let agent = self.agent.upgrade()?;
        agent.is_subagent().then_some(SUBAGENT_RESTS_AFTER)
    }

    fn usage_generation(&self) -> Option<u64> {
        Some(self.chats.usage.generation())
    }

    fn usage_sample(&self, generation: u64, limit: &Limit) {
        self.chats.usage.sample(generation, limit);
    }

    fn usage_after_reply(&self, generation: u64, ask: UsageRequest) {
        self.chats.usage.after_reply(generation, ask);
    }

    fn place(&self) -> Result<Place, Failure> {
        let agent = self
            .agent
            .upgrade()
            .ok_or_else(|| failed("ended", "The chat was closed."))?;
        let folder = agent
            .header()
            .cwd
            .map_or_else(|| self.chats.home.clone(), PathBuf::from);
        let mut place = self.chats.place(folder)?;
        // Files of the messages are outside the chat's folder.
        place.folders.extend(
            self.chats
                .backend()
                .map(|backend| backend.attachment_root.clone()),
        );
        place.environment.extend(app_name(agent.is_subagent()));
        // Without a title, Claude Code asks the chat's own model for one.
        place.title = crate::title_plane::title_of(&agent.events());
        if agent.is_subagent() {
            place.title.get_or_insert_with(|| "Subagent".to_owned());
        }
        place.instructions = Some(instructions(true));
        Ok(place)
    }

    async fn context_window(&self, model: &str) -> Option<u64> {
        self.chats.window_of(model).await
    }

    fn permission(&self) -> Permission {
        let Some(agent) = self.agent.upgrade() else {
            return permission_of(None, None, false);
        };
        let services = self.chats.services();
        let planning = services.is_some_and(|services| planning(&services, &agent));
        let backend = self.chats.backend();
        let Some(presets) = backend.and_then(|backend| backend.permission_presets().ok()) else {
            return permission_of(None, None, planning);
        };
        let id = SessionId::from(self.id.as_str());
        let preset = presets.current_for(&id);
        permission_of(preset.as_deref(), presets.limits_for(&id), planning)
    }

    fn ultracode(&self) -> Option<bool> {
        ultracode::chosen(&*self.agent.upgrade()?)
    }

    async fn content(&self, message: &Message) -> Option<Vec<Value>> {
        if !is_for_claude(message) {
            return None;
        }
        if let Some(words) = message.content.as_str() {
            return Some(vec![json!({ "type": "text", "text": words })]);
        }
        let mut parts = Vec::new();
        for part in message.content.as_array()? {
            parts.extend(self.part(part).await);
        }
        (!parts.is_empty()).then_some(parts)
    }

    async fn decide(&self, ask: &Ask, signal: &Cancellation) -> Decision {
        let Some(agent) = self.agent.upgrade() else {
            return Decision::Deny {
                message: "The chat was closed.".to_owned(),
            };
        };
        match ask.tool.as_str() {
            "AskUserQuestion" => self.questions(&agent, ask, signal).await,
            // The chat shows the plan of the call, so the answer can wait for
            // the person's next message.
            "ExitPlanMode" => {
                let plan = ask.input["plan"].as_str().unwrap_or_default();
                let services = self.chats.services();
                let message = if plan.trim().is_empty() {
                    NO_PLAN.to_owned()
                } else if services.is_some_and(|services| planning(&services, &agent)) {
                    format!("{PLANNED} {PLAN_MODE_ON}")
                } else {
                    PLANNED.to_owned()
                };
                Decision::Deny { message }
            }
            _ => {
                let asks = self.asking_agent(ask).await.unwrap_or(agent);
                self.permission(asks, ask, signal).await
            }
        }
    }

    async fn tool_server(&self, message: Value) -> Value {
        let params = &message["params"];
        match message["method"].as_str() {
            Some("initialize") => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                json!({
                    "protocolVersion": VERSIONS.iter().find(|version| **version == asked).unwrap_or(&VERSIONS[0]),
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "dsh", "title": "DSH", "version": env!("CARGO_PKG_VERSION") },
                })
            }
            Some("tools/list") => json!({ "tools": tools(true) }),
            Some("tools/call") => {
                let name = params["name"].as_str().unwrap_or_default();
                let unread = || self.person_waits();
                let caller = Caller::Inside { unread: &unread };
                let answer = match self.desk() {
                    Some(desk) => {
                        desk.call(&self.id, caller, name, &params["arguments"])
                            .await
                    }
                    None => Err(failure("session/agent-unavailable", "DSH is closing")),
                };
                let (text, is_error) = match answer {
                    Ok(answer) => (answer.to_string(), false),
                    Err(error) => (error.message, true),
                };
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
            }
            _ => json!({}),
        }
    }

    fn went_on(&self, finished: Option<&AgentNotice>) {
        let Some(chat) = self.agent.upgrade() else {
            return;
        };
        // The message only starts a turn: Claude already knows what it says.
        let message = UserMessage::from_value(continues(finished))
            .map_err(|error| error.to_string())
            .and_then(|message| chat.followup(message).map_err(|error| error.to_string()));
        if let Err(error) = message {
            tracing::warn!("a reply of Claude has no turn: {error}");
        }
    }

    fn retries(&self, at: StepPosition, id: &str, retry: &Retry) {
        self.log(
            "llm/retry",
            json!({
                "retryId": id,
                "turn": at.turn,
                "step": at.step,
                "provider": PROVIDER,
                "mode": "normal",
                // Claude Code counts the attempts, so DSH's own rules never apply.
                "policyKey": PROVIDER,
                "retry": retry.attempt,
                "maxRetries": retry.attempts,
                "delayMs": retry.wait_ms,
                "failure": { "code": "claude-code/api", "message": retry.reason },
            }),
        );
    }

    fn retried(&self, at: StepPosition, id: &str, attempt: u64) {
        let row = json!({ "retryId": id, "turn": at.turn, "step": at.step, "retry": attempt });
        self.log("llm/retry-started", row);
    }

    fn compacts(&self, at: StepPosition, id: &str, state: &Compaction) {
        let mut row = json!({ "compactionId": id, "turn": at.turn });
        if let Compaction::Failed(message) = state {
            row["error"] = json!(message);
        }
        let started = *state == Compaction::Started;
        self.log(
            if started {
                "compaction/start"
            } else {
                "compaction/end"
            },
            row,
        );
    }

    fn works_on(&self, mut work: Work) {
        if let Some(agent) = work.agent.take() {
            return self.show(work, agent);
        }
        let jobs = self
            .chats
            .services()
            .and_then(|services| services.get::<JobsService>("jobs"));
        let Some(jobs) = jobs else {
            return;
        };
        let owner = self.owner_of(&work);
        if let Err(error) = claude_jobs::follow(&jobs, &owner, self.chat(), work) {
            tracing::warn!("a command of Claude is not among the jobs: {error}");
        }
    }

    fn stopped(&self) {
        let (Some(desk), id) = (self.desk(), self.id.clone()) else {
            return;
        };
        tokio::spawn(async move { desk.stop_all(&id).await });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_subagent_subagent_claude_code::chat::wire::AgentDone;

    #[test]
    fn an_inbox_edit_does_not_revalidate_an_older_steering_task() {
        let mut versions = SteeringVersions::default();
        let first = versions.start("same-message");
        versions.invalidate("same-message");
        let second = versions.start("same-message");
        versions.invalidate("same-message");
        let last = versions.start("same-message");
        assert!(!versions.current("same-message", first));
        assert!(!versions.current("same-message", second));
        versions.finish("same-message", first);
        versions.finish("same-message", second);
        assert!(versions.current("same-message", last));
        versions.finish("same-message", last);
        assert!(versions.pending.is_empty());
    }

    #[tokio::test]
    async fn a_slow_folder_does_not_block_a_cached_folder() {
        use std::task::Poll;

        let known = AsyncMutex::default();
        let windows = SyncMutex::default();
        let cached = PathBuf::from("cached");
        let answer = About { signed_in: true, models: Vec::new(), commands: Vec::new() };
        cached_about(&known, &windows, cached.clone(), async { Ok(answer.clone()) }).await.unwrap();
        let mut slow = std::pin::pin!(cached_about(&known, &windows, PathBuf::from("slow"), std::future::pending()));
        let first = std::future::poll_fn(|cx| Poll::Ready(slow.as_mut().poll(cx))).await;
        assert!(first.is_pending());

        let read = cached_about(&known, &windows, cached, async { panic!("the cached folder was asked again") });
        let found = tokio::time::timeout(Duration::from_secs(5), read)
            .await.expect("a cached folder must not wait for another folder").unwrap();
        assert_eq!(found, answer);
    }

    #[tokio::test]
    async fn old_account_metadata_does_not_refill_the_cache() {
        use dsh_subagent_subagent_claude_code::chat::about::Model;
        use std::task::Poll;

        let known = AsyncMutex::default();
        let windows = SyncMutex::default();
        let folder = PathBuf::from("project");
        let (send, receive) = tokio::sync::oneshot::channel();
        let mut old = std::pin::pin!(cached_about(&known, &windows, folder.clone(), async {
            Ok(receive.await.unwrap())
        }));
        let mut waiter = std::pin::pin!(cached_about(&known, &windows, folder.clone(), async {
            panic!("requests for the same folder must share a pending read")
        }));
        assert!(std::future::poll_fn(|cx| Poll::Ready(old.as_mut().poll(cx))).await.is_pending());
        assert!(std::future::poll_fn(|cx| Poll::Ready(waiter.as_mut().poll(cx))).await.is_pending());
        known.lock().await.clear();
        let current = About { signed_in: true, models: Vec::new(), commands: Vec::new() };
        cached_about(&known, &windows, folder.clone(), async { Ok(current.clone()) }).await.unwrap();
        let previous = About {
            signed_in: true,
            models: vec![Model {
                id: "old".into(), name: "Old".into(), description: None, efforts: Vec::new(), context_window: Some(42),
            }],
            commands: Vec::new(),
        };
        send.send(previous.clone()).unwrap();
        assert_eq!(old.await.unwrap(), previous);
        assert_eq!(waiter.await.unwrap(), previous);
        assert!(windows.lock().unwrap().is_empty());
        let latest = cached_about(&known, &windows, folder, async { panic!("the current account is cached") });
        assert_eq!(latest.await.unwrap(), current);
    }

    fn message(kind: Option<&str>) -> Message {
        serde_json::from_value(json!({
            "role": "user",
            "content": "hello",
            "source": kind.map(|kind| json!({ "kind": kind })),
        }))
        .unwrap()
    }

    #[test]
    fn claude_reads_the_person_and_its_subagents_only() {
        for kind in [
            None,
            Some("user"),
            Some("subagent-settled"),
            Some("agent-message"),
        ] {
            assert!(is_for_claude(&message(kind)), "{kind:?}");
        }
        for kind in ["claude-code-continues", "system-prompt", "tool-jobs"] {
            assert!(!is_for_claude(&message(Some(kind))), "{kind}");
        }
    }

    #[test]
    fn a_chat_lists_no_command_twice_and_none_that_would_lose_it() {
        let command = |name: &str| Command {
            name: name.to_owned(),
            description: String::new(),
        };
        let theirs = ["review", "clear", "compact", "model"].map(command);
        let listed = offered(theirs.into(), &["compact".to_owned()]);
        assert_eq!(listed, [command("review")]);
    }

    #[test]
    fn of_single_requests_only_the_one_for_a_title_goes_to_claude() {
        let request = |kind: &str| {
            let message = |id: &str, role: &str, text: &str| {
                json!({
                    "id": id,
                    "role": role,
                    "content": [{ "type": "text", "text": text }],
                    "source": { "kind": kind },
                })
            };
            let messages = [
                message("1", "system", "Be short."),
                message("2", "user", "Name it."),
            ];
            let request = json!({ "provider": PROVIDER, "model": SMALL, "messages": messages });
            title_request(&serde_json::from_value(request).unwrap())
        };
        let title = Some(("Be short.".to_owned(), "Name it.".to_owned()));
        assert_eq!(request("dsh-session-title-llm"), title);
        assert_eq!(request("dsh-compaction"), None);
    }

    #[test]
    fn claude_code_lists_the_chats_of_the_person_but_no_subagents() {
        let name = ("CLAUDE_CODE_ENTRYPOINT".into(), "dsh".into());
        assert_eq!(app_name(false), Some(name));
        assert_eq!(app_name(true), None);
    }

    #[test]
    fn only_the_own_conversations_of_a_chat_are_found_in_its_log() {
        let [own, later, copied] = [
            "2946bedc-ba2c-4e0f-8237-a3874cd43790",
            "72054926-b772-4dea-984b-860adbc0463a",
            "a52ea3f1-7b17-4280-882f-1c2d8c7a15a3",
        ];
        let reply = |program: &str, chat: &str, session: &str| {
            let kept = json!({ "program": program, "chat": chat, "session": session });
            let source = json!({ "replayState": { "response": kept } });
            let event = json!({
                "type": "assistant/message", "seq": 0, "time": 0,
                "data": { "message": { "source": source } },
            });
            serde_json::from_value::<EventEnvelope>(event).unwrap()
        };
        let events = [
            reply(PROVIDER, "the original", copied),
            reply(PROVIDER, "child", own),
            reply(PROVIDER, "child", own),
            reply("codex", "child", copied),
            reply(PROVIDER, "child", later),
        ];
        assert_eq!(conversations("child", &events), [own, later]);
        assert!(conversations("parent", &events).is_empty());
    }

    #[test]
    fn a_chat_is_no_part_of_the_session_dsh_was_opened_from() {
        for name in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_CODE_SESSION_ID",
        ] {
            assert!(of_another_session(name.as_ref()), "{name}");
        }
        for name in ["CLAUDE_CONFIG_DIR", "PATH", "ANTHROPIC_BASE_URL"] {
            assert!(!of_another_session(name.as_ref()), "{name}");
        }
    }

    #[test]
    fn answers_go_back_under_the_words_of_their_question() {
        let input = json!({ "questions": [
            { "question": "Which one?", "options": [{ "label": "A" }, { "label": "B" }] },
            { "question": "Anything else?", "options": [] },
        ] });
        let answer = serde_json::from_value(json!({ "answers": [
            { "id": "1", "selected": [], "custom": "No" },
            { "id": "0", "selected": ["A", "B"] },
            { "id": "7", "selected": ["A"] },
        ] }))
        .unwrap();
        let given = answered(&input, &answer);
        assert_eq!(given["questions"], input["questions"]);
        assert_eq!(
            given["answers"],
            json!({ "Which one?": "A, B", "Anything else?": "No" })
        );
    }

    #[test]
    fn a_turn_claude_starts_says_how_its_work_ended() {
        let finished = |status: &str, prompt: Option<&str>| AgentNotice {
            id: "a1".to_owned(),
            call: "toolu_1".to_owned(),
            title: "Look around".to_owned(),
            prompt: prompt.map(str::to_owned),
            workflow: false,
            background: true,
            done: Some(AgentDone {
                status: status.to_owned(),
                summary: "Looked around".to_owned(),
            }),
        };
        for (status, reason) in [
            ("completed", "completed"),
            ("failed", "error"),
            ("stopped", "aborted"),
        ] {
            let message = continues(Some(&finished(status, Some("Please look"))));
            assert_eq!(message["source"]["work"], "agent");
            assert_eq!(message["source"]["stopReason"], reason);
            assert_eq!(message["content"][0]["text"], "Looked around");
        }
        let workflow = AgentNotice {
            workflow: true,
            ..finished("completed", None)
        };
        assert_eq!(continues(Some(&workflow))["source"]["work"], "workflow");
        let command = continues(Some(&finished("completed", None)));
        assert_eq!(command["source"]["work"], "command");
        assert_eq!(
            continues(None)["source"],
            json!({ "kind": "claude-code-continues" })
        );
    }

    #[test]
    fn a_card_shows_what_the_call_would_touch() {
        let shown = |tool: &str, input: Value| subject(tool, &input);
        let command = json!({ "description": "List files", "command": "ls" });
        assert_eq!(shown("Bash", command).as_deref(), Some("List files"));
        let unexplained = json!({ "description": "", "command": "ls" });
        assert_eq!(shown("Bash", unexplained).as_deref(), Some("ls"));
        let file = json!({ "file_path": "/a/b", "content": "x" });
        assert_eq!(shown("Write", file).as_deref(), Some("Write · /a/b"));
        assert_eq!(shown("Grep", json!({ "pattern": "x" })), None);
    }

    #[test]
    fn a_permission_means_for_claude_what_it_means_in_dsh() {
        use ApprovalPolicy::{Ask as Asks, Never};
        use SandboxMode::{DangerFullAccess, ReadOnly, WorkspaceWrite};
        let of = |preset, limits, planning| {
            let Permission { mode, writes, asks } = permission_of(preset, limits, planning);
            (mode, writes, asks)
        };
        let is = |mode: &str, writes, asks| (mode.to_owned(), writes, asks);
        for (preset, limits, expected) in [
            (
                "read-only",
                (ReadOnly, Asks),
                is(ASKS, Writes::Nowhere, true),
            ),
            (
                "workspace-write",
                (WorkspaceWrite, Asks),
                is(EDITS, Writes::InFolder, true),
            ),
            (
                "danger-full-access",
                (DangerFullAccess, Never),
                is(FULL_ACCESS, Writes::Anywhere, false),
            ),
            (
                "auto",
                (DangerFullAccess, Asks),
                is(REVIEWS, Writes::Anywhere, true),
            ),
            // Subagents never ask.
            (
                "custom",
                (WorkspaceWrite, Never),
                is(EDITS, Writes::InFolder, false),
            ),
            (
                "custom",
                (ReadOnly, Never),
                is(ASKS, Writes::Nowhere, false),
            ),
            (
                "custom",
                (DangerFullAccess, Asks),
                is(ASKS, Writes::Anywhere, true),
            ),
        ] {
            assert_eq!(
                of(Some(preset), Some(limits), false),
                expected,
                "{preset} {limits:?}"
            );
        }
        assert_eq!(of(None, None, false), is(ASKS, Writes::Anywhere, true));

        // A plan changes nothing, also where changes need no question.
        let planned = of(Some("workspace-write"), Some((WorkspaceWrite, Asks)), true);
        assert_eq!(planned, is(PLANNING, Writes::Nowhere, true));
    }

    #[test]
    fn a_card_names_the_host_in_every_language() {
        let shown = goes_online("example.com");
        let texts = shown.localized.values().chain([&shown.en]);
        let named = texts.filter(|text| text.contains("example.com"));
        assert_eq!(named.count(), 8);
    }
}
