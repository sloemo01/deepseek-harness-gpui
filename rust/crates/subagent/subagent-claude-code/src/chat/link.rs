//! What DSH knows about one running Claude Code: the messages it was given, the
//! calls it runs and the questions it waits for.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, Weak},
    time::{Duration, Instant},
};

use dsh_core_agent::{CancelCause, CancelSource};
use dsh_prelude::serde_json::Value;
use tokio::sync::{Notify, mpsc, oneshot, watch};
use uuid::Uuid;

use super::{
    agent::AgentWork,
    process::Process,
    session::{Decision, Host, Work},
    wire::{
        self, AgentDone, AgentLine, AgentNotice, Ask, Limit, MessageState, Piece, Received,
        ToolDone,
    },
};

/// How long a call may run on before a message that nobody typed moves it.
const GRACE: Duration = Duration::from_secs(3);
/// Claude Code knows a call only a few seconds after it started.
const MOVE_AGAIN: Duration = Duration::from_secs(1);
const MOVE_TRIES: u8 = 15;
/// How long Claude Code gets to stop its work before it is ended.
const STOP_WAIT: Duration = Duration::from_secs(10);

pub(super) struct Link {
    pub process: Process,
    host: Arc<dyn Host>,
    usage_generation: Option<u64>,
    state: Mutex<State>,
    /// The person wrote something while only other messages waited.
    hurry: Arc<Notify>,
}

#[derive(Default)]
struct State {
    /// Wire versions by DSH log id, oldest first. Only the last can be reused.
    given: HashMap<String, Vec<Given>>,
    /// How many messages were given.
    gives: u64,
    calls: HashMap<String, watch::Sender<Call>>,
    /// The calls without a result, in the order Claude made them.
    running: Vec<Running>,
    /// Claude can still add calls to the last reply.
    writing: bool,
    /// Whether [`Link::clear_way`] runs, and if so whether for a typed message.
    clearing: Option<bool>,
    answers: HashMap<String, oneshot::Sender<Result<Value, String>>>,
    /// Questions about something else than a call in DSH's log: those of
    /// Claude's own agents, and those of a command that wants to go online.
    other_asks: HashMap<String, CancelSource>,
    session: Option<String>,
    /// The title Claude Code knows the conversation by.
    title: Option<String>,
    /// Rounds of work that started and whose end no reply has read yet.
    rounds: usize,
    /// The usage limit, while Claude refuses requests because of it.
    limit: Option<Limit>,
    /// Claude's own agents and commands, by their id.
    tasks: HashMap<String, Task>,
    /// The calls of Claude's own agents.
    of_agents: HashMap<String, OfAgent>,
    finished_agent: Option<AgentNotice>,
    planning: bool,
    /// A round started that nobody asked for, and nothing came of it so far.
    unasked: bool,
    /// The work was stopped, and Claude Code ends with it.
    stopping: bool,
    ended: bool,
}

struct Task {
    /// As it was first named.
    notice: AgentNotice,
    /// Whether Claude goes on without waiting for it.
    background: watch::Sender<bool>,
    /// Who hears of its end, once DSH knows of it.
    ended: Option<oneshot::Sender<AgentDone>>,
    /// Who hears what an agent says and does.
    lines: Option<mpsc::UnboundedSender<AgentLine>>,
}

struct PendingAnswer<'a> {
    link: &'a Link,
    request: &'a str,
}

impl Drop for PendingAnswer<'_> {
    fn drop(&mut self) {
        self.link.state().answers.remove(self.request);
    }
}

/// A call of one of Claude's own agents.
struct OfAgent {
    /// The call that started the agent.
    agent: String,
    command: Option<String>,
}

struct Running {
    call: String,
    command: Option<String>,
    /// Calls of one reply can depend on each other.
    reply: String,
    movable: bool,
    since: Instant,
    tries: u8,
}

struct Given {
    /// The id Claude Code knows the message by. It takes each id only once.
    id: String,
    /// The exact content of the current version. Superseded versions only keep wire state.
    content: Option<Value>,
    stage: Stage,
    /// It was part of a request, not only sent ahead while Claude worked.
    asked: bool,
    /// The person wrote it.
    typed: bool,
    /// The calls that run are moved out of its way.
    clears: bool,
    /// Claude Code has it. Until then it is still being read for Claude.
    sent: bool,
    withdrawn: bool,
    /// Fences the asynchronous preparation of this version's content.
    give: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    Reading,
    Answered,
    Cancelled,
    /// The request that carried it failed.
    Failed,
}

impl Given {
    fn busy(&self) -> bool {
        matches!(self.stage, Stage::Waiting | Stage::Reading)
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Call {
    pub ask: Option<Ask>,
    pub done: Option<ToolDone>,
}

impl Link {
    pub fn new(process: Process, host: Arc<dyn Host>, usage_generation: Option<u64>) -> Arc<Self> {
        Arc::new(Self {
            process,
            host,
            usage_generation,
            state: Mutex::default(),
            hurry: Arc::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("Claude Code's state poisoned")
    }

    /// Takes in Claude Code's messages until it ends, and passes on to `reply`
    /// what belongs into one.
    pub async fn listen(
        link: Weak<Self>,
        mut messages: mpsc::UnboundedReceiver<Received>,
        reply: mpsc::UnboundedSender<Received>,
    ) {
        while let Some(message) = messages.recv().await {
            let Some(link) = link.upgrade() else { return };
            if let Some(message) = link.receive(message) {
                let _ = reply.send(message);
            }
        }
        if let Some(link) = link.upgrade() {
            let mut state = link.state();
            state.ended = true;
            // Dropping the senders tells whoever waits.
            state.calls.clear();
            state.answers.clear();
            state.other_asks.clear();
            state.tasks.clear();
        }
    }

    fn receive(self: &Arc<Self>, message: Received) -> Option<Received> {
        let mut state = self.state();
        let shown = match &message {
            Received::Ended(ended) => ended.is_error,
            Received::Piece(_) | Received::Written { .. } => true,
            Received::Output(_) | Received::Failed { .. } => true,
            _ => false,
        };
        if shown && std::mem::take(&mut state.unasked) && !state.asked() {
            let agent = state.finished_agent.take();
            drop(state);
            self.host.went_on(agent.as_ref());
            state = self.state();
        }
        match message {
            Received::Answer { request, outcome } => {
                if let Some(waits) = state.answers.remove(&request) {
                    let _ = waits.send(outcome);
                }
                None
            }
            Received::Ask(ask) if ask.agent.is_some() || ask.host().is_some() => {
                let (source, signal) = CancelSource::new();
                state.other_asks.insert(ask.request.clone(), source);
                drop(state);
                let link = Arc::downgrade(self);
                let host = self.host.clone();
                tokio::spawn(async move {
                    let decision = host.decide(&ask, &signal).await;
                    let Some(link) = link.upgrade() else { return };
                    if link.state().other_asks.remove(&ask.request).is_some() {
                        link.decide(&ask, decision);
                    }
                });
                None
            }
            Received::Ask(ask) => {
                let call = ask.call.clone();
                state.call(&call).send_modify(|call| call.ask = Some(ask));
                None
            }
            Received::AskWithdrawn { request } => {
                if let Some(source) = state.other_asks.remove(&request) {
                    source.cancel(CancelCause::Parent);
                }
                for call in state.calls.values() {
                    call.send_if_modified(|call| {
                        call.ask.take_if(|ask| ask.request == request).is_some()
                    });
                }
                None
            }
            Received::ToolServer { request, message } => {
                drop(state);
                let link = Arc::downgrade(self);
                let host = self.host.clone();
                tokio::spawn(async move {
                    let id = message["id"].clone();
                    let result = host.tool_server(message).await;
                    if let Some(link) = link.upgrade() {
                        link.process.send(wire::tool_server(&request, &id, result));
                    }
                });
                None
            }
            Received::ToolResults(results) => {
                for done in results {
                    let call = done.call.clone();
                    state.running.retain(|running| running.call != call);
                    state.call(&call).send_modify(|call| call.done = Some(done));
                }
                None
            }
            Received::Agent(notice) => {
                let started = state.task(notice);
                drop(state);
                if let Some(started) = started {
                    self.host.works_on(started);
                }
                None
            }
            Received::OfAgent { call, line } => {
                state.of_agent(&call, line);
                None
            }
            Received::Piece(ref piece) => {
                match piece {
                    Piece::Begin { .. } => state.writing = true,
                    Piece::End => state.writing = false,
                    _ => {}
                }
                Some(message)
            }
            Received::Written {
                ref reply,
                ref calls,
                ..
            } => {
                state.running.extend(calls.iter().map(|started| Running {
                    call: started.call.clone(),
                    command: started.command.clone(),
                    reply: reply.clone(),
                    movable: started.movable,
                    since: Instant::now(),
                    tries: 0,
                }));
                Some(message)
            }
            Received::Planning(planning) => {
                state.planning = planning;
                None
            }
            Received::Limit(limit) => {
                state.limit = limit.reached.then(|| limit.clone());
                drop(state);
                if let Some(generation) = self.usage_generation {
                    self.host.usage_sample(generation, &limit);
                }
                None
            }
            Received::Started { ref session, .. } => {
                state.session = Some(session.clone());
                state.rounds += 1;
                state.unasked = !state.asked() && !state.stopping;
                Some(message)
            }
            Received::Message { ref id, state: now } => {
                let (versions, at) = state.given.values_mut().find_map(|versions| {
                    let at = versions.iter().position(|given| given.id == *id)?;
                    Some((versions, at))
                })?;
                let superseded = at + 1 < versions.len();
                let given = &mut versions[at];
                match (now, given.stage) {
                    (MessageState::Started, Stage::Waiting) => given.stage = Stage::Reading,
                    (MessageState::Completed, Stage::Waiting | Stage::Reading) => {
                        given.stage = Stage::Answered;
                    }
                    (MessageState::Cancelled, Stage::Waiting) => {
                        given.stage = Stage::Cancelled;
                        given.content = None;
                    }
                    (MessageState::Cancelled, Stage::Reading) => given.stage = Stage::Answered,
                    _ => {}
                }
                if superseded && !given.busy() {
                    versions.remove(at);
                }
                Some(message)
            }
            // Claude Code had every message of the round before.
            Received::Ended(ref ended) if state.unasked && !ended.is_error => {
                state.unasked = false;
                state.rounds -= 1;
                None
            }
            Received::Ended(ref ended) => {
                state.running.clear();
                state.writing = false;
                for versions in state.given.values_mut() {
                    for given in versions.iter_mut() {
                        if given.stage == Stage::Reading {
                            given.stage = if ended.is_error { Stage::Failed } else { Stage::Answered };
                        }
                    }
                    if let Some(current) = versions.pop() {
                        versions.retain(Given::busy);
                        versions.push(current);
                    }
                }
                if let Some(generation) = self.usage_generation.filter(|_| !ended.is_error && !state.stopping) {
                    drop(state);
                    let link = Arc::downgrade(self);
                    self.host.usage_after_reply(generation, Box::pin(async move {
                        use super::usage;
                        let link = link.upgrade().filter(|link| link.open())
                            .ok_or_else(|| "Claude Code has ended.".to_owned())?;
                        let answer = tokio::time::timeout(usage::LIVE_ANSWER, link.change(wire::usage))
                            .await.map_err(|_| "Claude Code did not answer.".to_owned())??;
                        usage::from_answer(&answer)
                    }));
                }
                Some(message)
            }
            message => Some(message),
        }
    }

    /// Gives Claude Code this version of `id`, unless it has that version already.
    /// `asked` is false for a message that is sent ahead, `typed` for one the
    /// person did not write. `wanted` is false once the person took it back.
    /// Returns the id Claude Code knows it by, or `None` when it is not for Claude.
    pub async fn give(
        &self,
        id: &str,
        version: &Value,
        asked: bool,
        typed: bool,
        wanted: impl Fn() -> bool,
        content: impl Future<Output = Option<Vec<Value>>>,
    ) -> Option<String> {
        if !wanted() {
            return None;
        }
        let version = version.clone();
        let (own, give) = {
            let mut state = self.state();
            if state.ended || state.stopping || !wanted() {
                return None;
            }
            if let Some(given) = state.given.get_mut(id).and_then(|versions| versions.last_mut())
                && !given.withdrawn
                && !matches!(given.stage, Stage::Failed | Stage::Cancelled)
                && given.content.as_ref() == Some(&version)
            {
                if given.sent {
                    given.asked |= asked;
                    return Some(given.id.clone());
                }
                if !asked {
                    return None;
                }
                // A request can claim a message while the send-ahead task still prepares it.
            }
            // A retry or edit may not reuse an id the program has already seen.
            let own = Uuid::parse_str(id).ok().filter(|_| !state.given.contains_key(id));
            let own = own.unwrap_or_else(Uuid::new_v4).to_string();
            state.gives += 1;
            let give = state.gives;
            let given = Given {
                id: own.clone(),
                content: Some(version),
                stage: Stage::Waiting,
                asked,
                typed,
                clears: false,
                sent: false,
                withdrawn: false,
                give,
            };
            let versions = state.given.entry(id.to_owned()).or_default();
            if let Some(mut superseded) = versions.pop() {
                self.withdraw_version(&mut superseded);
                if superseded.sent && superseded.busy() {
                    versions.push(superseded);
                }
            }
            versions.push(given);
            (own, give)
        };
        let content = content.await;
        // The message and a cancel for it leave in this order: both hold the state.
        let mut state = self.state();
        let open = !state.ended && !state.stopping;
        let given = state.given.get_mut(id)?.last_mut().filter(|given| given.give == give)?;
        let Some(content) = content.filter(|_| open && !given.withdrawn && wanted()) else {
            given.stage = Stage::Cancelled;
            given.content = None;
            return None;
        };
        given.sent = true;
        self.process.send(wire::user(&own, content));
        Some(own)
    }

    /// Moves the calls that Claude waits for to the background until it has read
    /// the message `id`, which it does after the calls. A message that nobody
    /// typed can wait a moment.
    pub fn make_way(self: &Arc<Self>, id: &str) {
        let mut state = self.state();
        let Some(given) = state.given.values_mut().flatten().find(|given| given.id == id) else {
            return;
        };
        given.clears = true;
        let typed = given.typed;
        match state.clearing {
            None => {
                state.clearing = Some(typed);
                tokio::spawn(Self::clear_way(Arc::downgrade(self), self.hurry.clone()));
            }
            Some(false) if typed => {
                state.clearing = Some(true);
                self.hurry.notify_one();
            }
            Some(_) => {}
        }
    }

    /// Clears the way for all messages that wait: thousands of subagents can
    /// report while Claude waits for its calls.
    async fn clear_way(link: Weak<Self>, hurry: Arc<Notify>) {
        loop {
            {
                let Some(link) = link.upgrade() else { return };
                let Some(calls) = link.in_the_way() else {
                    return;
                };
                for call in calls {
                    let answer = link.change(|request| wire::to_background(request, &call));
                    if answer.await.is_ok_and(|answer| answer["moved"] == true) {
                        let mut state = link.state();
                        state.running.retain(|running| running.call != call);
                    }
                }
            }
            let _ = tokio::time::timeout(MOVE_AGAIN, hurry.notified()).await;
        }
    }

    /// The calls to move for the messages that wait. `None` once none waits.
    fn in_the_way(&self) -> Option<Vec<String>> {
        let mut state = self.state();
        let state = &mut *state;
        let given = state.given.values().flatten();
        let waiting = given.filter(|given| given.clears && !given.withdrawn && given.stage == Stage::Waiting);
        let typed = waiting
            .map(|given| given.typed)
            .reduce(|one, other| one || other);
        state.clearing = typed.filter(|_| !state.stopping && !state.ended);
        let typed = state.clearing?;
        if state.writing {
            return Some(Vec::new());
        }
        let mut replies = HashSet::new();
        let mut calls = Vec::new();
        for running in state.running.iter_mut().rev() {
            // Claude Code would start the next call of the reply at once.
            let last = replies.insert(running.reply.as_str());
            let due = typed || running.since.elapsed() >= GRACE;
            if running.movable && last && due && running.tries < MOVE_TRIES {
                running.tries += 1;
                calls.push(running.call.clone());
            }
        }
        calls.reverse();
        Some(calls)
    }

    /// Takes a message back that was sent ahead, unless Claude has read it.
    pub fn take_back(&self, id: &str) {
        let mut state = self.state();
        if let Some(given) = state.given.get_mut(id).and_then(|versions| versions.last_mut()) {
            self.withdraw_version(given);
        }
    }

    fn withdraw_version(&self, given: &mut Given) {
        if std::mem::replace(&mut given.withdrawn, true) {
            return;
        }
        given.content = None;
        if !given.sent {
            given.stage = Stage::Cancelled;
        } else if given.stage == Stage::Waiting {
            let request = Uuid::new_v4().to_string();
            self.process.send(wire::cancel_message(&request, &given.id));
        }
    }

    /// Claude Code was started with this title.
    pub fn named(&self, title: Option<String>) {
        self.state().title = title;
    }

    pub fn rename(&self, title: &str) {
        let known = self.state().title.replace(title.to_owned());
        if known.as_deref() != Some(title) {
            let request = Uuid::new_v4().to_string();
            self.process.send(wire::rename(&request, title));
        }
    }

    /// Stops all work and ends Claude Code: what it runs in the background would
    /// go on, and Claude would answer the end of that. The next request
    /// continues the conversation in a new process.
    pub fn stop(self: &Arc<Self>) {
        {
            let mut state = self.state();
            let busy = state.asked() || state.rounds > 0 || state.background();
            if !busy || state.stopping || state.ended {
                return;
            }
            state.stopping = true;
            // A message that still waits would start new work after the stop.
            for given in state.given.values().flatten() {
                if given.sent && !given.withdrawn && given.stage == Stage::Waiting {
                    let request = Uuid::new_v4().to_string();
                    self.process.send(wire::cancel_message(&request, &given.id));
                }
            }
        }
        let link = self.clone();
        let stop = async move {
            let _ = tokio::time::timeout(STOP_WAIT, link.change(wire::interrupt)).await;
            link.process.finish().await;
        };
        // Without a runtime DSH is ending, and Claude Code with it.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(stop);
        }
    }

    /// Whether Claude Code runs and was not stopped.
    pub fn open(&self) -> bool {
        let state = self.state();
        !state.ended && !state.stopping
    }

    /// Whether something runs that a new process would not have.
    pub fn holds_work(&self) -> bool {
        self.state().background()
    }

    /// Asks Claude Code for a change and waits for its answer.
    pub async fn change(&self, make: impl FnOnce(&str) -> Value) -> Result<Value, String> {
        let request = Uuid::new_v4().to_string();
        let (sender, answer) = oneshot::channel();
        {
            let mut state = self.state();
            if state.ended {
                return Err("Claude Code has ended.".to_owned());
            }
            state.answers.insert(request.clone(), sender);
        }
        let _pending = PendingAnswer { link: self, request: &request };
        self.process.send(make(&request));
        let answer = answer.await;
        answer.unwrap_or_else(|_| Err("Claude Code ended before it answered.".to_owned()))
    }

    pub fn decide(&self, ask: &Ask, decision: Decision) {
        self.process.send(match decision {
            Decision::Allow { input, for_session } => wire::allow(ask, input, for_session),
            Decision::Deny { message } => wire::deny(ask, &message),
        });
    }

    pub fn call(&self, id: &str) -> Option<watch::Receiver<Call>> {
        let mut state = self.state();
        (!state.ended).then(|| state.call(id).subscribe())
    }

    pub fn forget_call(&self, id: &str) {
        self.state().calls.remove(id);
    }

    pub fn session(&self) -> Option<String> {
        self.state().session.clone()
    }

    pub fn round_read(&self) {
        let mut state = self.state();
        state.rounds = state.rounds.saturating_sub(1);
    }

    pub fn limit(&self) -> Option<Limit> {
        self.state().limit.clone()
    }

    /// Whether the person wrote something that Claude has not read yet.
    pub fn person_waits(&self) -> bool {
        let state = self.state();
        let mut given = state.given.values().flatten();
        !state.stopping
            && !state.ended
            && given.any(|given| given.typed && !given.withdrawn && given.stage == Stage::Waiting)
    }

    pub fn rounds(&self) -> usize {
        self.state().rounds
    }

    /// Whether Claude has stopped in plan mode.
    pub fn planned(&self) -> bool {
        let state = self.state();
        state.planning && state.rounds == 0
    }

    /// Whether Claude or something it started works.
    pub fn works(&self) -> bool {
        let state = self.state();
        let ends = state.ended || state.stopping;
        !ends && (state.rounds > 0 || state.background())
    }

    /// Whether the message `own` was only sent ahead.
    pub fn sent_ahead(&self, own: &str) -> bool {
        let state = self.state();
        let mut given = state.given.values().flatten();
        given.any(|given| given.id == own && !given.asked)
    }
}

impl State {
    /// Takes in how a task goes on. Returns a command or an agent that starts.
    fn task(&mut self, notice: AgentNotice) -> Option<Work> {
        if let Some(done) = &notice.done {
            let task = self.tasks.remove(&notice.id)?;
            if let Some(ended) = task.ended {
                let _ = ended.send(done.clone());
            }
            if *task.background.borrow() && done.status != "stopped" {
                // Only the first notice says what it was.
                self.finished_agent = Some(AgentNotice {
                    title: task.notice.title,
                    prompt: task.notice.prompt,
                    workflow: task.notice.workflow,
                    ..notice
                });
            }
            return None;
        }
        let (id, background) = (notice.id.clone(), notice.background);
        let task = self.tasks.entry(id.clone()).or_insert_with(|| Task {
            notice,
            background: watch::Sender::new(background),
            ended: None,
            lines: None,
        });
        if background {
            task.background.send_replace(true);
        }
        if task.ended.is_some() {
            return None;
        }
        let AgentNotice {
            call,
            prompt,
            title,
            workflow,
            ..
        } = &task.notice;
        let of_agent = self.of_agents.get(call);
        let command = match of_agent {
            Some(of_agent) => of_agent.command.clone(),
            None => {
                let mut running = self.running.iter();
                let running = running.find(|running| running.call == *call);
                running.and_then(|running| running.command.clone())
            }
        };
        // Anything else that Claude waits for is a call in the chat and no more.
        if command.is_none() && prompt.is_none() && !background {
            return None;
        }
        let (ends, ended) = oneshot::channel();
        task.ended = Some(ends);
        let agent = prompt.clone().map(|prompt| {
            let (says, lines) = mpsc::unbounded_channel();
            task.lines = Some(says);
            AgentWork { prompt, lines }
        });
        Some(Work {
            id,
            call: call.clone(),
            parent: of_agent.map(|call| call.agent.clone()),
            title: command.unwrap_or_else(|| title.clone()),
            background: task.background.subscribe(),
            agent,
            workflow: *workflow,
            session: self.session.clone().unwrap_or_default(),
            ended,
        })
    }

    fn of_agent(&mut self, call: &str, line: AgentLine) {
        match &line {
            AgentLine::Said { blocks, .. } => {
                let calls = blocks.iter().filter(|block| block["type"] == "tool_use");
                self.of_agents.extend(calls.filter_map(|block| {
                    let of_agent = OfAgent {
                        agent: call.to_owned(),
                        command: wire::command(block),
                    };
                    Some((block["id"].as_str()?.to_owned(), of_agent))
                }));
            }
            AgentLine::Results(results) => {
                for done in results {
                    self.of_agents.remove(&done.call);
                }
            }
        }
        let mut tasks = self.tasks.values();
        let agent = tasks.find(|task| task.notice.call == call);
        if let Some(lines) = agent.and_then(|task| task.lines.as_ref()) {
            let _ = lines.send(line);
        }
    }

    fn background(&self) -> bool {
        self.tasks.values().any(|task| *task.background.borrow())
    }

    /// Whether Claude Code has a message it is not done with.
    fn asked(&self) -> bool {
        self.given.values().flatten().any(Given::busy)
    }

    fn call(&mut self, id: &str) -> &watch::Sender<Call> {
        self.calls
            .entry(id.to_owned())
            .or_insert_with(|| watch::Sender::new(Call::default()))
    }
}
