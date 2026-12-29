//! The messages between DSH and a running
//! `claude -p --input-format stream-json --output-format stream-json`, one JSON
//! value per line.

use dsh_prelude::serde_json::{Map, Value, json};

/// One message of Claude Code that a chat acts on.
#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    /// The answer to a request of the host.
    Answer {
        request: String,
        outcome: Result<Value, String>,
    },
    /// Claude Code waits for a decision about a tool call.
    Ask(Ask),
    /// That decision is no longer needed.
    AskWithdrawn { request: String },
    /// A JSON-RPC message to the host's own tool server, answered with [`tool_server`].
    ToolServer { request: String, message: Value },
    /// An agent of Claude's own or a command started or finished. After one that
    /// finished in the background Claude Code can work without a new message.
    Agent(AgentNotice),
    /// One of Claude's own agents said or did something.
    OfAgent {
        /// The call that started it.
        call: String,
        line: AgentLine,
    },
    /// A request to the API failed, and Claude Code sends it again.
    Retry(Retry),
    /// Claude Code shortens the conversation.
    Compaction(Compaction),
    /// What became of a user message, by the id the host gave it.
    Message { id: String, state: MessageState },
    /// Claude Code starts to work on its input.
    Started { session: String, model: String },
    /// A part of the reply that is being written.
    Piece(Piece),
    /// What a command of Claude Code itself answered, whole.
    Output(String),
    /// The permission mode changed: whether it is plan mode now.
    Planning(bool),
    /// A block of the reply is in Claude's conversation under this id.
    Written {
        id: String,
        /// The arguments of a call that hands a plan over.
        plan: Option<String>,
        /// The API message that the block belongs to.
        reply: String,
        calls: Vec<Started>,
    },
    /// Claude Code ran these calls.
    ToolResults(Vec<ToolDone>),
    /// The state of the account's usage limit.
    Limit(Limit),
    /// A message in place of a reply, such as a missing sign-in.
    Failed { kind: String, text: String },
    /// Claude Code finished its work on the input.
    Ended(Ended),
    /// Anything a chat does not show, messages of Claude's own agents included.
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub request: String,
    pub tool: String,
    pub call: String,
    pub input: Value,
    /// What the call does, as Claude Code puts it.
    pub about: Option<String>,
    /// Permission changes that would spare the next question of this kind.
    pub suggestions: Vec<Value>,
    /// The answer may count for the whole session.
    pub standing: bool,
    /// The agent of Claude's own that asks. `None` for Claude itself.
    pub agent: Option<String>,
}

impl Ask {
    /// The host that a command in the sandbox wants to reach. Such a question
    /// names no call of Claude's.
    pub fn host(&self) -> Option<&str> {
        let asks = self.tool == "SandboxNetworkAccess";
        asks.then(|| self.input["host"].as_str()).flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compaction {
    Started,
    Done,
    /// The conversation stays as it was.
    Failed(String),
}

/// A call of Claude's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub call: String,
    /// What a shell is to run.
    pub command: Option<String>,
    /// Claude Code can let it go on in the background.
    pub movable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentLine {
    /// Blocks of one API message, which can come in several lines.
    Said {
        message: String,
        blocks: Vec<Value>,
        tokens: Tokens,
    },
    Results(Vec<ToolDone>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retry {
    pub attempt: u64,
    pub attempts: u64,
    /// How long Claude Code waits before it.
    pub wait_ms: u64,
    /// Why the request failed, in a sentence.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentNotice {
    pub id: String,
    /// The call that started it.
    pub call: String,
    /// What Claude calls it. Only the first notice says it.
    pub title: String,
    /// What one of Claude's own agents was asked. `None` for a command or a
    /// workflow. Only the first notice says it.
    pub prompt: Option<String>,
    /// It runs agents after a plan that Claude wrote. Only the first notice says it.
    pub workflow: bool,
    /// Claude does not wait for it.
    pub background: bool,
    /// `None` while it works.
    pub done: Option<AgentDone>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDone {
    /// `completed`, `failed` or `stopped`.
    pub status: String,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageState {
    Queued,
    /// The model reads the message with its next request.
    Started,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Begin {
        tokens: Tokens,
    },
    Block {
        index: u64,
        kind: Block,
    },
    Text {
        index: u64,
        text: String,
    },
    Thinking {
        index: u64,
        text: String,
    },
    /// A part of a call's arguments as JSON text.
    Input {
        index: u64,
        json: String,
    },
    BlockEnd {
        index: u64,
    },
    /// `reason` is missing in a reply that was cut off.
    Stopped {
        reason: Option<String>,
        tokens: Tokens,
    },
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text,
    Thinking,
    Tool {
        id: String,
        name: String,
    },
    /// A kind without a place in a chat, such as withheld thinking.
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDone {
    pub call: String,
    /// Content blocks in the form of the Messages API.
    pub content: Vec<Value>,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// Requests are refused until `resets_at`.
    pub reached: bool,
    /// The window of the limit, such as `five_hour` or `seven_day`.
    pub window: Option<String>,
    /// Seconds since 1970.
    pub resets_at: Option<i64>,
    /// Used share of the window, between zero and one, when reported.
    pub utilization: Option<f64>,
}

impl std::fmt::Display for Limit {
    fn fmt(&self, text: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let window = match self.window.as_deref() {
            Some("five_hour") => "5-hour ",
            Some(window) if window.starts_with("seven_day") => "7-day ",
            _ => "",
        };
        write!(text, "The {window}usage limit of Claude is reached. ")?;
        let now = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs() as i64;
        let minutes = self.resets_at.map(|at| (at - now + 59) / 60);
        let wait = match minutes.filter(|minutes| *minutes > 0) {
            None => return text.write_str("Send the message again once it resets."),
            Some(minutes) if minutes < 60 => format!("{minutes}m"),
            Some(minutes) if minutes < 1440 => format!("{}h {}m", minutes / 60, minutes % 60),
            Some(minutes) => format!("{}d {}h", minutes / 1440, minutes % 1440 / 60),
        };
        write!(
            text,
            "It resets in {wait}. Send the message again after that."
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub is_error: bool,
    /// Why it ended, such as `completed` or `aborted_streaming`.
    pub reason: Option<String>,
    /// The last reply, or what went wrong.
    pub text: String,
    /// HTTP status of a refused request.
    pub status: Option<u16>,
    pub context_window: Option<u64>,
}

/// The permission mode in which Claude only plans.
pub const PLANNING: &str = "plan";
/// The call that hands a plan over.
const EXIT_PLAN: &str = "ExitPlanMode";
const SHELLS: [&str; 2] = ["Bash", "PowerShell"];
/// The calls that can go on in the background.
const MOVABLE: [&str; 4] = ["Bash", "PowerShell", "Agent", "Task"];

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

impl Tokens {
    fn read(usage: &Value) -> Self {
        let count = |name: &str| usage[name].as_u64().unwrap_or_default();
        Self {
            input: count("input_tokens"),
            output: count("output_tokens"),
            cache_read: count("cache_read_input_tokens"),
            cache_write: count("cache_creation_input_tokens"),
        }
    }
}

/// Reads one message.
pub fn read(message: &Value) -> Received {
    // Claude's own agents report through the call that started them.
    let of_agent = message["parent_tool_use_id"].is_string();
    match message["type"].as_str().unwrap_or_default() {
        "control_response" => answer(&message["response"]),
        "control_request" => ask(message),
        "control_cancel_request" => Received::AskWithdrawn {
            request: text(&message["request_id"]),
        },
        "command_lifecycle" => lifecycle(message),
        "system" if message["subtype"] == "init" => Received::Started {
            session: text(&message["session_id"]),
            model: text(&message["model"]),
        },
        "system" if message["subtype"] == "task_started" => Received::Agent(agent(message, None)),
        "system"
            if message["subtype"] == "task_updated"
                && message["patch"]["is_backgrounded"] == true =>
        {
            Received::Agent(agent(message, None))
        }
        "system" if message["subtype"] == "task_notification" => {
            let done = AgentDone {
                status: text(&message["status"]),
                summary: text(&message["summary"]),
            };
            Received::Agent(agent(message, Some(done)))
        }
        "system" if message["subtype"] == "status" && message["status"] == "compacting" => {
            Received::Compaction(Compaction::Started)
        }
        "system" if message["subtype"] == "status" && message["compact_result"].is_string() => {
            Received::Compaction(match message["compact_result"].as_str() {
                Some("success") => Compaction::Done,
                _ => Compaction::Failed(match message["compact_error"].as_str() {
                    Some(error) if !error.is_empty() => error.to_owned(),
                    _ => "Claude Code could not compact the conversation.".to_owned(),
                }),
            })
        }
        "system" if message["subtype"] == "status" && message["permissionMode"].is_string() => {
            Received::Planning(message["permissionMode"] == PLANNING)
        }
        "system" if message["subtype"] == "api_retry" => Received::Retry(retry(message)),
        "rate_limit_event" => limit(&message["rate_limit_info"]),
        "result" => Received::Ended(ended(message)),
        _ if of_agent => of_agent_line(message),
        "stream_event" => piece(&message["event"]).map_or(Received::Other, Received::Piece),
        "assistant" if message["error"].is_string() => Received::Failed {
            kind: text(&message["error"]),
            text: joined(&list(&message["message"]["content"])),
        },
        // The answer of a command that Claude Code runs without Claude.
        "assistant" if message["message"]["model"] == "<synthetic>" => {
            Received::Output(joined(&list(&message["message"]["content"])))
        }
        "assistant" => Received::Written {
            id: text(&message["uuid"]),
            plan: plan(&message["message"]["content"]),
            reply: text(&message["message"]["id"]),
            calls: calls(&message["message"]["content"]),
        },
        "user" => match output(&message["message"]["content"]) {
            Some(output) => Received::Output(output),
            None => tool_results(&message["message"]["content"]),
        },
        _ => Received::Other,
    }
}

/// Claude calls `ExitPlanMode` without arguments. Claude Code adds the plan from
/// its file, which the streamed pieces of the call lack.
fn plan(content: &Value) -> Option<String> {
    let mut blocks = content.as_array()?.iter();
    let call = blocks.find(|block| block["type"] == "tool_use" && block["name"] == EXIT_PLAN)?;
    call["input"]["plan"]
        .is_string()
        .then(|| call["input"].to_string())
}

/// The command of a call that starts a shell.
pub(super) fn command(call: &Value) -> Option<String> {
    let shell = SHELLS.iter().any(|name| call["name"] == *name);
    let command = call["input"]["command"].as_str().filter(|_| shell)?;
    (!command.trim().is_empty()).then(|| command.to_owned())
}

fn calls(content: &Value) -> Vec<Started> {
    let blocks = content.as_array().into_iter().flatten();
    let calls = blocks.filter(|block| block["type"] == "tool_use");
    calls
        .map(|call| Started {
            call: text(&call["id"]),
            command: command(call),
            movable: MOVABLE.iter().any(|name| call["name"] == *name)
                && call["input"]["run_in_background"] != true,
        })
        .collect()
}

fn answer(response: &Value) -> Received {
    Received::Answer {
        request: text(&response["request_id"]),
        outcome: if response["subtype"] == "success" {
            Ok(response["response"].clone())
        } else {
            Err(text(&response["error"]))
        },
    }
}

fn of_agent_line(message: &Value) -> Received {
    let said = &message["message"];
    let line = match message["type"].as_str() {
        Some("assistant") => AgentLine::Said {
            message: text(&said["id"]),
            blocks: list(&said["content"]),
            tokens: Tokens::read(&said["usage"]),
        },
        Some("user") => match tool_results(&said["content"]) {
            Received::ToolResults(results) => AgentLine::Results(results),
            _ => return Received::Other,
        },
        _ => return Received::Other,
    };
    Received::OfAgent {
        call: text(&message["parent_tool_use_id"]),
        line,
    }
}

fn retry(message: &Value) -> Retry {
    let status = message["error_status"].as_u64();
    let reason = match (message["error"].as_str().unwrap_or_default(), status) {
        _ if message["usage_limit"].is_object() => {
            "The usage limit of Claude is reached.".to_owned()
        }
        ("overloaded", _) => "The Claude API is overloaded.".to_owned(),
        ("rate_limit", _) => "The Claude API got too many requests.".to_owned(),
        // Claude Code says these when it knows no more.
        ("unknown" | "server_error" | "", Some(status)) => {
            format!("The Claude API answered with an error ({status}).")
        }
        (_, None) => "The Claude API did not answer.".to_owned(),
        (error, Some(_)) => format!("Claude API: {}.", error.replace('_', " ")),
    };
    Retry {
        attempt: message["attempt"].as_u64().unwrap_or(1),
        attempts: message["max_retries"].as_u64().unwrap_or_default(),
        wait_ms: message["retry_delay_ms"]
            .as_f64()
            .unwrap_or_default()
            .max(0.0) as u64,
        reason,
    }
}

fn agent(message: &Value, done: Option<AgentDone>) -> AgentNotice {
    AgentNotice {
        id: text(&message["task_id"]),
        call: text(&message["tool_use_id"]),
        title: text(&message["description"]),
        prompt: (message["task_type"] == "local_agent").then(|| text(&message["prompt"])),
        workflow: message["task_type"] == "local_workflow",
        background: message["is_backgrounded"] != false,
        done,
    }
}

fn ask(message: &Value) -> Received {
    let request = &message["request"];
    if request["subtype"] == "mcp_message" {
        return Received::ToolServer {
            request: text(&message["request_id"]),
            message: request["message"].clone(),
        };
    }
    if request["subtype"] != "can_use_tool" {
        return Received::Other;
    }
    Received::Ask(Ask {
        request: text(&message["request_id"]),
        tool: text(&request["tool_name"]),
        call: text(&request["tool_use_id"]),
        input: request["input"].clone(),
        about: request["description"].as_str().map(str::to_owned),
        suggestions: list(&request["permission_suggestions"]),
        standing: request["suppress_always_allow_rule"] != true,
        agent: request["agent_id"].as_str().map(str::to_owned),
    })
}

fn lifecycle(message: &Value) -> Received {
    let state = match message["state"].as_str() {
        Some("queued") => MessageState::Queued,
        Some("started") => MessageState::Started,
        Some("completed") => MessageState::Completed,
        Some("cancelled") => MessageState::Cancelled,
        _ => return Received::Other,
    };
    Received::Message {
        id: text(&message["command_uuid"]),
        state,
    }
}

fn limit(info: &Value) -> Received {
    Received::Limit(Limit {
        // Paid extra usage goes on after the limit.
        reached: info["status"] == "rejected" && info["isUsingOverage"] != true,
        window: info["rateLimitType"].as_str().map(str::to_owned),
        resets_at: info["resetsAt"].as_i64(),
        utilization: info["utilization"].as_f64().filter(|share| (0.0..=1.0).contains(share)),
    })
}

fn piece(event: &Value) -> Option<Piece> {
    let index = event["index"].as_u64().unwrap_or_default();
    Some(match event["type"].as_str()? {
        "message_start" => Piece::Begin {
            tokens: Tokens::read(&event["message"]["usage"]),
        },
        "content_block_start" => {
            let block = &event["content_block"];
            let kind = match block["type"].as_str()? {
                "text" => Block::Text,
                "thinking" => Block::Thinking,
                "tool_use" => Block::Tool {
                    id: text(&block["id"]),
                    name: text(&block["name"]),
                },
                _ => Block::Other,
            };
            Piece::Block { index, kind }
        }
        "content_block_delta" => {
            let delta = &event["delta"];
            match delta["type"].as_str()? {
                "text_delta" => Piece::Text {
                    index,
                    text: text(&delta["text"]),
                },
                "thinking_delta" => Piece::Thinking {
                    index,
                    text: text(&delta["thinking"]),
                },
                "input_json_delta" => Piece::Input {
                    index,
                    json: text(&delta["partial_json"]),
                },
                _ => return None,
            }
        }
        "content_block_stop" => Piece::BlockEnd { index },
        "message_delta" => Piece::Stopped {
            reason: event["delta"]["stop_reason"].as_str().map(str::to_owned),
            tokens: Tokens::read(&event["usage"]),
        },
        "message_stop" => Piece::End,
        _ => return None,
    })
}

/// What a command such as `/compact` printed.
fn output(content: &Value) -> Option<String> {
    let printed = content.as_str()?.strip_prefix("<local-command-stdout>")?;
    let printed = printed.strip_suffix("</local-command-stdout>")?.trim();
    Some(printed.to_owned())
}

fn tool_results(content: &Value) -> Received {
    let results: Vec<_> = list(content)
        .into_iter()
        .filter(|block| block["type"] == "tool_result")
        .map(|block| ToolDone {
            call: text(&block["tool_use_id"]),
            content: match &block["content"] {
                Value::String(text) => vec![json!({ "type": "text", "text": text })],
                content => list(content),
            },
            is_error: block["is_error"] == true,
        })
        .collect();
    if results.is_empty() {
        Received::Other
    } else {
        Received::ToolResults(results)
    }
}

fn joined(blocks: &[Value]) -> String {
    let texts: Vec<_> = blocks
        .iter()
        .filter_map(|block| block["text"].as_str())
        .collect();
    texts.join("\n")
}

fn ended(message: &Value) -> Ended {
    let errors: Vec<_> = list(&message["errors"]).iter().map(text).collect();
    let windows = message["modelUsage"].as_object().into_iter().flatten();
    Ended {
        is_error: message["is_error"] == true,
        reason: message["terminal_reason"].as_str().map(str::to_owned),
        text: message["result"]
            .as_str()
            .map_or_else(|| errors.join("\n"), str::to_owned),
        status: message["api_error_status"]
            .as_u64()
            .and_then(|status| status.try_into().ok()),
        context_window: windows
            .filter_map(|(_, usage)| usage["contextWindow"].as_u64())
            .max(),
    }
}

/// The first message to Claude Code; its answer lists models and the account.
pub fn initialize(request: &str) -> Value {
    control(request, json!({ "subtype": "initialize", "hooks": null }))
}

/// Ends the reply and the calls that run. The program stays for the next message.
pub fn interrupt(request: &str) -> Value {
    control(request, json!({ "subtype": "interrupt" }))
}

/// Takes back a message that Claude has not read yet. Claude Code then ignores
/// any later message with its id.
pub fn cancel_message(request: &str, id: &str) -> Value {
    control(
        request,
        json!({ "subtype": "cancel_async_message", "message_uuid": id }),
    )
}

/// Has a call that runs go on in the background. Claude Code answers `moved:
/// false` while it does not know the call yet.
pub fn to_background(request: &str, call: &str) -> Value {
    control(
        request,
        json!({ "subtype": "background_tasks", "tool_use_id": call }),
    )
}

pub fn set_permission_mode(request: &str, mode: &str) -> Value {
    control(
        request,
        json!({ "subtype": "set_permission_mode", "mode": mode }),
    )
}

/// Ends one command or agent. Claude does not go on working because of it.
pub fn stop_task(request: &str, id: &str) -> Value {
    control(request, json!({ "subtype": "stop_task", "task_id": id }))
}

/// Changes how hard Claude works. Without `ultracode`, a new `effort` turns it off.
pub fn set_effort(request: &str, effort: Option<&str>, ultracode: Option<bool>) -> Value {
    let mut settings = Map::new();
    if let Some(effort) = effort {
        settings.insert("effortLevel".to_owned(), effort.into());
    }
    if let Some(ultracode) = ultracode {
        settings.insert("ultracode".to_owned(), ultracode.into());
    }
    set_settings(request, settings.into())
}

/// Changes the settings that count for this run of Claude Code only. Those that
/// `settings` leaves out stay as they are.
pub fn set_settings(request: &str, settings: Value) -> Value {
    control(
        request,
        json!({ "subtype": "apply_flag_settings", "settings": settings }),
    )
}

pub fn set_model(request: &str, model: &str) -> Value {
    control(request, json!({ "subtype": "set_model", "model": model }))
}

/// Asks how full the context is. For a summary Claude Code uses what it knows;
/// otherwise it has the API count.
pub fn context_usage(request: &str) -> Value {
    control(
        request,
        json!({ "subtype": "get_context_usage", "detail": "summary" }),
    )
}

/// Asks how much of its plan the account has used. Without `skip_behaviors`
/// Claude Code reads all the chats it keeps on this computer for the answer.
pub fn usage(request: &str) -> Value {
    control(
        request,
        json!({ "subtype": "get_usage", "skip_behaviors": true }),
    )
}

/// Names the conversation in Claude Code's lists. `host` tells Claude Code that
/// its program gave the title, and not the person by a command.
pub fn rename(request: &str, title: &str) -> Value {
    control(
        request,
        json!({ "subtype": "rename_session", "title": title, "source": "host" }),
    )
}

fn control(request: &str, body: Value) -> Value {
    json!({ "type": "control_request", "request_id": request, "request": body })
}

/// A message of the person. While Claude Code works, it reads the message with
/// its next request.
pub fn user(id: &str, content: Vec<Value>) -> Value {
    json!({
        "type": "user",
        "session_id": "",
        "parent_tool_use_id": null,
        "uuid": id,
        "priority": "next",
        "message": { "role": "user", "content": content },
    })
}

/// Lets a call run with `input`. `for_session` also takes over the suggested
/// permission changes, which end with this run of Claude Code.
pub fn allow(ask: &Ask, input: Value, for_session: bool) -> Value {
    let mut decision = json!({
        "behavior": "allow",
        "updatedInput": input,
        "toolUseID": ask.call,
        "decisionClassification": "user_temporary",
    });
    if for_session {
        let mut changes = ask.suggestions.clone();
        if changes.is_empty() {
            let rule = json!({ "toolName": ask.tool });
            changes.push(json!({ "type": "addRules", "rules": [rule], "behavior": "allow" }));
        }
        for change in &mut changes {
            change["destination"] = "session".into();
        }
        decision["updatedPermissions"] = changes.into();
        decision["decisionClassification"] = "user_permanent".into();
    }
    decide(&ask.request, decision)
}

/// Refuses a call. Claude reads `message` as its result.
pub fn deny(ask: &Ask, message: &str) -> Value {
    decide(
        &ask.request,
        json!({
            "behavior": "deny",
            "message": message,
            "toolUseID": ask.call,
            "decisionClassification": "user_reject",
        }),
    )
}

/// Answers a [`Received::ToolServer`] message with a JSON-RPC response. A
/// notification has no id and gets an empty result.
pub fn tool_server(request: &str, id: &Value, result: Value) -> Value {
    let mut response = json!({ "jsonrpc": "2.0", "result": result });
    if !id.is_null() {
        response["id"] = id.clone();
    }
    decide(request, json!({ "mcp_response": response }))
}

fn decide(request: &str, decision: Value) -> Value {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request, "response": decision },
    })
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
