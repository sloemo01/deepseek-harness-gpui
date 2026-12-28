//! One of Claude's own agents as a chat of its own. Claude Code runs the agent;
//! the chat writes down what it says and does.
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};

use dsh_core_agent_loop::{
    BlockType, Cancellation, ContentBlock, Failure, FinishReason, ModelAdapter, ModelRequest,
    ModelRoute, ModelStream, PreparedModel, StreamChunk, ToolOutcome, ToolRequest,
};
use dsh_prelude::{
    async_trait,
    futures::{StreamExt, stream},
    serde_json::Value,
};
use tokio::sync::{Mutex as AsyncMutex, mpsc, oneshot};

use super::{
    session::{failure, known_name, outcome, plain_error, usage},
    wire::{AgentDone, AgentLine, Tokens, ToolDone},
};

/// Claude Code writes a line for each call of a reply. After this long without
/// another one the reply is taken as finished.
const TOGETHER: Duration = Duration::from_millis(150);

/// What an agent was asked, and what it says and does from then on. The lines
/// end when it does.
#[derive(Debug)]
pub struct AgentWork {
    pub prompt: String,
    pub lines: mpsc::UnboundedReceiver<AgentLine>,
}

type Act = Box<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct AgentChat(Arc<Shared>);

struct Shared {
    lines: AsyncMutex<Lines>,
    /// Ends the agent, because its chat was stopped.
    stop: Act,
    /// Ends the chat's turn, because the agent was stopped.
    stopped: Act,
}

struct Lines {
    next: mpsc::UnboundedReceiver<AgentLine>,
    ended: Option<oneshot::Receiver<AgentDone>>,
    /// Read while a call waited for its result.
    said: VecDeque<AgentLine>,
    results: HashMap<String, ToolDone>,
}

impl AgentChat {
    pub fn new(
        work: AgentWork,
        ended: oneshot::Receiver<AgentDone>,
        stop: impl Fn() + Send + Sync + 'static,
        stopped: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Shared {
            lines: AsyncMutex::new(Lines {
                next: work.lines,
                ended: Some(ended),
                said: VecDeque::new(),
                results: HashMap::new(),
            }),
            stop: Box::new(stop),
            stopped: Box::new(stopped),
        }))
    }

    /// Waits for the result of a call, which Claude Code runs.
    pub async fn run(&self, call: &ToolRequest, signal: &Cancellation) -> ToolOutcome {
        let mut lines = self.0.lines.lock().await;
        loop {
            if let Some(done) = lines.results.remove(call.id.as_str()) {
                return outcome(done);
            }
            let line = tokio::select! {
                biased;
                _ = signal.cancelled() => {
                    (self.0.stop)();
                    return ToolOutcome::Interrupted;
                }
                line = lines.next.recv() => line,
            };
            match line {
                Some(AgentLine::Results(done)) => lines.keep(done),
                Some(said) => lines.said.push_back(said),
                None => return ToolOutcome::Failed(plain_error("The subagent ended before this.")),
            }
        }
    }
}

impl Lines {
    fn keep(&mut self, results: Vec<ToolDone>) {
        let results = results.into_iter().map(|done| (done.call.clone(), done));
        self.results.extend(results);
    }
}

#[async_trait]
impl ModelAdapter for AgentChat {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(Prepared {
            chat: self.0.clone(),
            route: route.clone(),
        }))
    }
}

struct Prepared {
    chat: Arc<Shared>,
    route: ModelRoute,
}

impl PreparedModel for Prepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn context_window(&self) -> Option<u64> {
        None
    }

    fn stream(
        self: Box<Self>,
        _: ModelRequest,
        signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let reply = Reply {
            chat: self.chat,
            signal,
            chunks: VecDeque::new(),
            message: None,
            tokens: Tokens::default(),
            blocks: 0,
            calls: false,
            over: false,
        };
        let chunks = stream::unfold(reply, |mut reply| async {
            let chunk = reply.next().await?;
            Some((chunk, reply))
        });
        Ok(chunks.boxed())
    }
}

/// One step of the agent: what it says up to its next calls or its end.
struct Reply {
    chat: Arc<Shared>,
    signal: Cancellation,
    chunks: VecDeque<StreamChunk>,
    /// The API message the last blocks are from.
    message: Option<String>,
    tokens: Tokens,
    blocks: u64,
    calls: bool,
    /// The last chunk was given out, or an error.
    over: bool,
}

impl Reply {
    async fn next(&mut self) -> Option<Result<StreamChunk, Failure>> {
        let chat = self.chat.clone();
        loop {
            if let Some(chunk) = self.chunks.pop_front() {
                return Some(Ok(chunk));
            }
            if self.over {
                return None;
            }
            let mut lines = chat.lines.lock().await;
            let line = match lines.said.pop_front() {
                Some(line) => Some(line),
                None => tokio::select! {
                    biased;
                    _ = self.signal.cancelled() => return None,
                    line = lines.next.recv() => line,
                    _ = tokio::time::sleep(TOGETHER), if self.calls => {
                        self.finish(FinishReason::ToolCalls);
                        continue;
                    }
                },
            };
            match line {
                Some(AgentLine::Said { ref message, .. })
                    if self.calls && self.message.as_ref() != Some(message) =>
                {
                    lines.said.extend(line);
                    self.finish(FinishReason::ToolCalls);
                }
                Some(AgentLine::Said {
                    message,
                    blocks,
                    tokens,
                }) => {
                    self.message = Some(message);
                    self.tokens = tokens;
                    blocks.iter().for_each(|block| self.block(block));
                }
                Some(AgentLine::Results(done)) => {
                    lines.keep(done);
                    if self.calls {
                        self.finish(FinishReason::ToolCalls);
                    }
                }
                None if self.calls => self.finish(FinishReason::ToolCalls),
                None => {
                    let Some(ended) = lines.ended.take() else {
                        self.over = true;
                        return Some(Err(failure("agent-over", OVER)));
                    };
                    match ended.await {
                        Ok(done) if done.status == "completed" => {
                            if self.blocks == 0 {
                                self.text(done.summary);
                            }
                            self.finish(FinishReason::Stop);
                        }
                        Ok(done) if done.status == "failed" => {
                            self.over = true;
                            return Some(Err(failure("agent-failed", done.summary)));
                        }
                        _ => {
                            (chat.stopped)();
                            self.signal.cancelled().await;
                            self.over = true;
                            return None;
                        }
                    }
                }
            }
        }
    }

    fn block(&mut self, block: &Value) {
        let text = |field: &str| block[field].as_str().unwrap_or_default().to_owned();
        match block["type"].as_str() {
            Some("text") => self.text(text("text")),
            Some("thinking") if !text("thinking").is_empty() => {
                let text = text("thinking");
                let index = self.blocks;
                let delta = StreamChunk::ReasoningDelta {
                    index,
                    text: text.clone(),
                };
                self.push(
                    BlockType::Reasoning,
                    delta,
                    ContentBlock::Reasoning { text },
                );
            }
            Some("tool_use") => {
                self.calls = true;
                let call = ToolRequest {
                    id: text("id").into(),
                    name: known_name(text("name")),
                    arguments: block["input"].to_string(),
                };
                let delta = StreamChunk::ToolCallDelta {
                    index: self.blocks,
                    id: call.id.clone(),
                    name: Some(call.name.clone()),
                    arguments_delta: call.arguments.clone(),
                };
                self.push(BlockType::ToolCall, delta, ContentBlock::ToolCall(call));
            }
            _ => {}
        }
    }

    fn text(&mut self, text: String) {
        let index = self.blocks;
        let delta = StreamChunk::TextDelta {
            index,
            text: text.clone(),
        };
        self.push(BlockType::Text, delta, ContentBlock::Text { text });
    }

    fn push(&mut self, block_type: BlockType, delta: StreamChunk, block: ContentBlock) {
        let index = self.blocks;
        self.blocks += 1;
        self.chunks.extend([
            StreamChunk::BlockStart { index, block_type },
            delta,
            StreamChunk::BlockEnd { index, block },
        ]);
    }

    fn finish(&mut self, reason: FinishReason) {
        let usage = usage(self.tokens);
        self.chunks.extend([
            StreamChunk::Usage { usage },
            StreamChunk::Finish {
                reason,
                replay_state: None,
            },
        ]);
        self.over = true;
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if !self.over {
            (self.chat.stop)();
        }
    }
}

const OVER: &str = "Claude ran this subagent and it has ended. Write to Claude in its own chat.";
