//! Claude Code is a shell script that plays parts of a recording. It waits for a
//! line of input where the recorded Claude Code did. The helper is the real one,
//! with `stand_in_sdk.mjs` in the place of Anthropic's Agent SDK.

use super::super::{agent::AgentChat, wire::AgentLine};
use dsh_core_agent_loop::CancelCause;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::sync::{mpsc, oneshot};

use dsh_core_agent::CancelSource;
use dsh_core_agent_loop::{ModelMessage, RequestHeader, StepPosition};

use super::*;

/// `play FILE FROM TO` writes lines of a recording, `take` waits for one line,
/// and `answer` agrees to the request in the line taken last, or answers it with
/// the given JSON. `knows ID` is done with a message at once, as Claude Code is
/// with one that the conversation has. `again` tells whether this is a later start.
const TOOLS: &str = r#"
play() { sed -n "$2,$3p" "$RECORDINGS/$1.jsonl"; }
take() { read -r line; printf '%s\n' "$line" >> "$HOME/in"; }
answer() {
  id=$(printf '%s' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":%s}}\n' "$id" "${1:-"{}"}"
}
knows() { printf '{"type":"command_lifecycle","command_uuid":"%s","state":"completed"}\n' "$1"; }
wire_id() { printf '%s' "$line" | sed 's/.*"uuid":"\([^"]*\)".*/\1/'; }
lifecycle() { printf '{"type":"command_lifecycle","command_uuid":"%s","state":"%s"}\n' "$1" "$2"; }
again() { [ "$(wc -l < "$HOME/starts")" -gt 1 ]; }
printf '%s\n' "$1" >> "$HOME/starts"
"#;

struct Desk {
    folder: tempfile::TempDir,
    helper: Helper,
    mode: Mutex<String>,
    ultracode: Mutex<Option<bool>>,
    writes: Mutex<Writes>,
    title: Mutex<Option<String>>,
    asks: Mutex<Vec<Ask>>,
    went_on: Mutex<Vec<Option<String>>>,
    stops: Mutex<u32>,
    works: Mutex<Vec<Work>>,
    retries: Mutex<Vec<String>>,
    rests_after: Mutex<Option<Duration>>,
    usage: Mutex<Option<mpsc::UnboundedSender<UsageReport>>>,
}

#[derive(Debug, PartialEq)]
enum UsageReport {
    Sample(u64, wire::Limit),
    Full(u64, Result<Option<Vec<usage::Window>>, String>),
}

impl Desk {
    fn new(script: &str) -> Arc<Self> {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("claude");
        std::fs::write(&program, format!("#!/bin/sh\n{TOOLS}\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Arc::new(Self {
            folder,
            helper: super::super::process::tests::helper(),
            mode: Mutex::new(ASKS.to_owned()),
            ultracode: Mutex::default(),
            writes: Mutex::new(Writes::Anywhere),
            title: Mutex::default(),
            asks: Mutex::default(),
            went_on: Mutex::default(),
            stops: Mutex::default(),
            works: Mutex::default(),
            retries: Mutex::default(),
            rests_after: Mutex::default(),
            usage: Mutex::default(),
        })
    }

    fn lines(&self, file: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.folder.path().join(file)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// The options of each start.
    fn starts(&self) -> Vec<Value> {
        let lines = self.lines("starts").into_iter();
        lines
            .map(|line| dsh_prelude::serde_json::from_str(&line).unwrap())
            .collect()
    }

    /// What Claude Code was sent, without the id of each request.
    fn sent(&self) -> Vec<String> {
        let sent = self.lines("in").into_iter().map(|line| {
            let line: Value = dsh_prelude::serde_json::from_str(&line).unwrap();
            match line["type"].as_str().unwrap() {
                "user" => format!(
                    "say {}",
                    line["message"]["content"][0]["text"].as_str().unwrap()
                ),
                "control_request" => {
                    let request = &line["request"];
                    let of = [
                        &request["mode"],
                        &request["model"],
                        &request["message_uuid"],
                        &request["tool_use_id"],
                        &request["task_id"],
                        &request["title"],
                        &request["settings"]["effortLevel"],
                    ];
                    let limits = match &request["settings"]["sandbox"]["enabled"] {
                        Value::Bool(true) => "limits",
                        _ => "",
                    };
                    let of = of.into_iter().find_map(Value::as_str).unwrap_or(limits);
                    format!("{} {of}", request["subtype"].as_str().unwrap())
                        .trim()
                        .to_owned()
                }
                _ => {
                    let response = &line["response"]["response"];
                    let answer = response["behavior"].as_str();
                    answer.map_or_else(|| response.to_string(), str::to_owned)
                }
            }
        });
        sent.collect()
    }
}

#[async_trait]
impl Host for Desk {
    fn place(&self) -> Result<Place, Failure> {
        let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/chat/recordings");
        Ok(Place {
            helper: self.helper.clone(),
            program: self.folder.path().join("claude"),
            environment: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("HOME".into(), self.folder.path().into()),
                ("RECORDINGS".into(), recordings.into()),
            ],
            folder: self.folder.path().to_owned(),
            title: self.title.lock().unwrap().clone(),
            folders: Vec::new(),
            instructions: None,
        })
    }

    fn permission(&self) -> Permission {
        Permission {
            mode: self.mode.lock().unwrap().clone(),
            writes: *self.writes.lock().unwrap(),
            asks: true,
        }
    }

    fn ultracode(&self) -> Option<bool> {
        *self.ultracode.lock().unwrap()
    }

    async fn content(&self, message: &Message) -> Option<Vec<Value>> {
        let text = message.content.as_str()?;
        (text != "a notice").then(|| vec![json!({ "type": "text", "text": text })])
    }

    async fn decide(&self, ask: &Ask, _: &Cancellation) -> Decision {
        self.asks.lock().unwrap().push(ask.clone());
        if ask.tool == "AskUserQuestion" {
            return std::future::pending().await;
        }
        Decision::Allow {
            input: ask.input.clone(),
            for_session: false,
        }
    }

    async fn tool_server(&self, message: Value) -> Value {
        json!({ "answers": message["method"] })
    }

    fn went_on(&self, finished: Option<&AgentNotice>) {
        let ended = finished.and_then(|work| {
            let kind = work.prompt.as_ref().map_or("command", |_| "agent");
            Some(format!("{kind} {}", work.done.as_ref()?.status))
        });
        self.went_on.lock().unwrap().push(ended);
    }

    fn retries(&self, at: StepPosition, _: &str, retry: &Retry) {
        let Retry {
            attempt,
            attempts,
            reason,
            ..
        } = retry;
        let row = format!("{}.{} {attempt} of {attempts}: {reason}", at.turn, at.step);
        self.retries.lock().unwrap().push(row);
    }

    fn compacts(&self, at: StepPosition, _: &str, state: &Compaction) {
        let row = format!("{}.{} compaction {state:?}", at.turn, at.step);
        self.retries.lock().unwrap().push(row);
    }

    fn retried(&self, _: StepPosition, _: &str, attempt: u64) {
        self.retries
            .lock()
            .unwrap()
            .push(format!("{attempt} started"));
    }

    fn works_on(&self, work: Work) {
        self.works.lock().unwrap().push(work);
    }

    fn stopped(&self) {
        *self.stops.lock().unwrap() += 1;
    }

    fn rests_after(&self) -> Option<Duration> {
        *self.rests_after.lock().unwrap()
    }

    fn usage_generation(&self) -> Option<u64> {
        self.usage.lock().unwrap().as_ref().map(|_| 73)
    }

    fn usage_sample(&self, generation: u64, limit: &wire::Limit) {
        if let Some(report) = self.usage.lock().unwrap().as_ref() {
            let _ = report.send(UsageReport::Sample(generation, limit.clone()));
        }
    }

    fn usage_after_reply(&self, generation: u64, ask: usage::Request) {
        if let Some(report) = self.usage.lock().unwrap().clone() {
            tokio::spawn(async move {
                let _ = report.send(UsageReport::Full(generation, ask.await));
            });
        }
    }
}

/// DSH's log of one chat, and its way through a turn.
struct Turns {
    chat: Chat,
    log: Vec<ModelMessage>,
    route: ModelRoute,
}

impl Turns {
    fn new(desk: &Arc<Desk>) -> Self {
        Self {
            chat: Chat::new("chat-1".to_owned(), desk.clone()),
            log: Vec::new(),
            route: ModelRoute {
                provider: PROGRAM.to_owned(),
                model: "opus".to_owned(),
                reasoning_effort: None,
                max_tokens: None,
            },
        }
    }

    fn add(&mut self, role: MessageRole, id: &str, text: &str, replay_state: Option<ReplayState>) {
        self.log.push(ModelMessage {
            message: Message {
                role,
                content: text.into(),
                id: Some(id.to_owned()),
                source: None,
                name: None,
            },
            replay_state,
            tool_call_id: None,
            is_error: false,
        });
    }

    fn say(&mut self, id: &str, text: &str) {
        self.add(MessageRole::User, id, text, None);
    }

    async fn stream(&self, signal: &Cancellation) -> ModelStream {
        self.stream_of(&self.chat, signal).await
    }

    async fn stream_of(&self, chat: &dyn ModelAdapter, signal: &Cancellation) -> ModelStream {
        let prepared = chat.prepare(&self.route, signal).await.unwrap();
        let request = ModelRequest {
            session_id: "chat-1".into(),
            position: StepPosition { turn: 1, step: 1 },
            header: RequestHeader {
                config: self.route.clone(),
                adapter_defaults: None,
                tools: Vec::new(),
            },
            messages: self.log.clone(),
            tool_history: None,
        };
        prepared.stream(request, signal.clone()).unwrap()
    }

    /// Asks for a reply that Claude Code never begins, and waits for `sent`.
    async fn unanswered(&self, signal: &Cancellation, sent: impl Future<Output = ()>) {
        let mut stream = self.stream(signal).await;
        tokio::select! {
            () = sent => {}
            chunk = stream.next() => panic!("Claude Code said {chunk:?}"),
        }
    }

    /// Reads one reply to its end and writes it into the log.
    async fn reply(&mut self, signal: &Cancellation) -> Result<Said, Failure> {
        let (said, replay_state) = read(self.stream(signal).await).await?;
        let text = said.text.join("\n");
        self.add(MessageRole::Assistant, "reply", &text, replay_state);
        Ok(said)
    }
}

async fn read(mut stream: ModelStream) -> Result<(Said, Option<ReplayState>), Failure> {
    let mut said = Said::default();
    let mut parts = HashMap::<u64, String>::new();
    loop {
        let chunk = tokio::time::timeout(Duration::from_secs(20), stream.next())
            .await
            .expect("Claude Code said nothing");
        match chunk.expect("the reply has no end")? {
            StreamChunk::TextDelta { index, text }
            | StreamChunk::ReasoningDelta { index, text } => {
                parts.entry(index).or_default().push_str(&text);
            }
            StreamChunk::ToolCallDelta {
                index,
                arguments_delta,
                ..
            } => {
                parts.entry(index).or_default().push_str(&arguments_delta);
            }
            StreamChunk::BlockEnd { index, block } => {
                let streamed = parts.remove(&index).unwrap_or_default();
                match block {
                    ContentBlock::Text { text } => {
                        assert_eq!(streamed, text);
                        said.text.push(text);
                    }
                    ContentBlock::Reasoning { text } => {
                        assert_eq!(streamed, text);
                        said.thought = text;
                    }
                    ContentBlock::ToolCall(call) => {
                        assert_eq!(streamed, call.arguments);
                        said.calls.push(call);
                    }
                }
            }
            StreamChunk::Finish {
                reason,
                replay_state,
            } => {
                said.end = Some(reason);
                return Ok((said, replay_state));
            }
            _ => {}
        }
    }
}

#[derive(Debug, Default)]
struct Said {
    thought: String,
    text: Vec<String>,
    calls: Vec<ToolRequest>,
    end: Option<FinishReason>,
}

fn output(outcome: ToolOutcome) -> String {
    match outcome {
        ToolOutcome::Success { output, .. } => output[0]["text"].as_str().unwrap().to_owned(),
        ToolOutcome::Failed(error) => format!("failed: {}", error.message),
        ToolOutcome::Interrupted => "stopped".to_owned(),
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1_000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{what}");
}

/// The id of the message that a recording answers, or a later one.
fn recorded(name: &str, at: usize) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/chat/recordings");
    let text = std::fs::read_to_string(path.join(format!("{name}.jsonl"))).unwrap();
    let lines = text.lines().filter_map(|line| {
        let line: Value = dsh_prelude::serde_json::from_str(line).unwrap();
        (line["state"] == "queued").then(|| line["command_uuid"].as_str().unwrap().to_owned())
    });
    lines.collect::<Vec<_>>()[at].clone()
}

#[tokio::test]
async fn claude_runs_the_calls_and_dsh_answers_its_questions() {
    let desk = Desk::new(
        "take; play two 1 1; take; play two 2 32; take; play two 33 34; take; play two 35 49; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("two", 0), "two files");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.end, Some(FinishReason::ToolCalls));
    assert_eq!(said.text.len(), 1);
    assert!(!said.thought.is_empty());
    let names: Vec<_> = said.calls.iter().map(|call| call.name.as_str()).collect();
    assert_eq!(names, ["write", "bash"]);
    assert!(
        desk.asks.lock().unwrap().is_empty(),
        "the log has the calls first"
    );

    let (first, second) = (&said.calls[0], &said.calls[1]);
    let (first, second) = tokio::join!(
        turns.chat.run(first, &signal),
        turns.chat.run(second, &signal)
    );
    assert!(output(first).contains("updated"));
    assert_eq!(output(second), "done");
    let asked: Vec<_> = desk
        .asks
        .lock()
        .unwrap()
        .iter()
        .map(|ask| (ask.call.clone(), ask.about.clone().unwrap_or_default()))
        .collect();
    let asked: Vec<_> = asked
        .iter()
        .map(|(call, about)| [&**call, &**about])
        .collect();
    assert_eq!(asked, [["toolu_0130", "w.txt"], ["toolu_0131", "Touch"]]);

    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.end, Some(FinishReason::Stop));
    assert_eq!(said.text, ["Finished. The tool said: done"]);
    assert_eq!(
        desk.sent(),
        ["initialize", "say two files", "allow", "allow"]
    );
    assert!(!turns.chat.works());
}

#[tokio::test]
async fn plan_usage_comes_from_the_running_stand_in_after_its_reply() {
    let desk = Desk::new(r#"
take; answer
take; id=$(wire_id)
printf '%s\n' '{"type":"system","subtype":"init","session_id":"665853ab-4111-456a-8494-d2288d80731c","model":"opus"}'
lifecycle "$id" started
printf '%s\n' '{"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"five_hour","utilization":0.42}}'
knows "$id"
printf '%s\n' '{"type":"result","subtype":"success","is_error":false,"result":"Fixture reply"}'
take; answer '{"rate_limits_available":true,"rate_limits":{"seven_day":{"utilization":9}}}'
take
"#);
    let (sender, mut reports) = mpsc::unbounded_channel();
    desk.usage.lock().unwrap().replace(sender);
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    assert!(desk.starts().is_empty(), "opening the chat does not start a program");
    turns.say("message", "say hello");
    turns.reply(&signal).await.unwrap();
    let sample = tokio::time::timeout(Duration::from_secs(10), reports.recv()).await.unwrap();
    assert!(matches!(sample, Some(UsageReport::Sample(73, wire::Limit { utilization: Some(0.42), .. }))));
    let full = tokio::time::timeout(Duration::from_secs(10), reports.recv()).await.unwrap();
    assert_eq!(full, Some(UsageReport::Full(73, Ok(Some(vec![usage::Window {
        kind: usage::Kind::Week, model: None, used: 9.0, resets_at: None,
    }])))));
    assert_eq!(desk.starts().len(), 1);
    assert_eq!(desk.sent(), ["initialize", "say say hello", "get_usage"]);
    turns.chat.close().await;
}

/// The streamed call has no arguments: Claude Code adds the plan itself.
#[tokio::test]
async fn a_call_that_hands_a_plan_over_has_the_plan() {
    let desk = Desk::new("take; play two 1 1; take; play plan 1 26; take; play plan 27 43");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("plan", 0), "plan it");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.end, Some(FinishReason::ToolCalls));
    assert_eq!(said.calls[0].name, "exit_plan_mode");
    let given: Value = dsh_prelude::serde_json::from_str(&said.calls[0].arguments).unwrap();
    assert_eq!(given["plan"], "# The plan\n\n1. Look\n");
}

/// A finished subagent also writes to Claude, but does not agree to its plan.
#[tokio::test]
async fn only_the_person_ends_plan_mode_that_claude_turned_on() {
    let desk = Desk::new(
        "take; play two 1 1; take; play planning 1 53; take; play stop 26 45; take; answer; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("planning", 0), "tidy up");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.calls[0].name, "EnterPlanMode");
    turns.reply(&signal).await.unwrap();

    turns.say(&recorded("stop", 1), "a subagent's answer");
    let source = json!({ "kind": "subagent-settled" });
    turns.log.last_mut().unwrap().message.source = Some(source);
    turns.reply(&signal).await.unwrap();

    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a04", "go ahead");
    let stream = turns.stream(&signal).await;
    let reading = tokio::spawn(stream.collect::<Vec<_>>());
    until("the go-ahead is sent", || desk.sent().len() == 5).await;
    let sent = [
        "say a subagent's answer",
        "set_permission_mode default",
        "say go ahead",
    ];
    assert_eq!(desk.sent()[2..], sent);
    reading.abort();
}

#[tokio::test]
async fn commands_of_claude_code_answer_in_the_chat() {
    let desk =
        Desk::new("take; play two 1 1; take; play commands 1 6; take; play commands 7 17; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("commands", 0), "/cost");
    let said = turns.reply(&signal).await.unwrap();
    assert!(said.text[0].starts_with("Estimated cost:"), "{said:?}");
    turns.say(&recorded("commands", 1), "/compact");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.text, ["Compacted"]);
    assert_eq!(said.end, Some(FinishReason::Stop));
    let rows = desk.retries.lock().unwrap().clone();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].ends_with("compaction Started") && rows[1].ends_with("compaction Done"));
}

#[tokio::test]
async fn a_compaction_that_is_stopped_does_not_stay_open() {
    let desk = Desk::new("take; play two 1 1; take; play commands 7 9; take");
    let (stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("commands", 1), "/compact");
    let compacting = until("it is compacted", || {
        !desk.retries.lock().unwrap().is_empty()
    });
    turns.unanswered(&signal, compacting).await;
    stop.cancel(CancelCause::User);
    let rows = desk.retries.lock().unwrap().clone();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[1].contains("was stopped"), "{rows:?}");
}

#[tokio::test]
async fn a_steered_message_is_sent_at_once_and_only_once() {
    let desk = Desk::new(
        "take; play steer 1 1; take; play steer 2 27; take; take; play steer 28 69; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("steer", 0), "wait a moment");
    let said = turns.reply(&signal).await.unwrap();
    let id = recorded("steer", 1);
    let running = turns.chat.run(&said.calls[0], &signal);
    let steering = async {
        until("the question is answered", || desk.sent().len() == 3).await;
        assert!(!turns.chat.person_waits());
        let mut ahead = Turns::new(&desk);
        ahead.say(&id, "be brief");
        turns.chat.steer(&ahead.log[0].message, || true).await;
        assert!(turns.chat.person_waits());
    };
    let (outcome, ()) = tokio::join!(running, steering);
    assert_eq!(output(outcome), "done");
    turns.say(&id, "be brief");
    let said = turns.reply(&signal).await.unwrap();
    assert!(said.text[0].contains("and you added"));
    assert!(!turns.chat.person_waits(), "Claude has read it");
    until("the way is asked for", || desk.sent().len() == 5).await;
    let moved = desk.sent().pop().unwrap();
    assert!(moved.starts_with("background_tasks"), "{moved}");
    assert_eq!(
        desk.sent()[..4],
        ["initialize", "say wait a moment", "allow", "say be brief"]
    );
}

/// Claude reads a message after the calls it waits for.
#[tokio::test]
async fn a_steered_message_moves_a_running_command_to_the_background() {
    let desk = Desk::new(
        r#"take; play two 1 1; take; play background 1 26; take; play background 27 27
        take; answer '{"backgrounded":false}'; take; answer; play background 28 96; take"#,
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("background", 0), "wait a moment");
    let said = turns.reply(&signal).await.unwrap();
    let id = recorded("background", 1);
    let running = turns.chat.run(&said.calls[0], &signal);
    let steering = async {
        let mut ahead = Turns::new(&desk);
        ahead.say(&id, "be brief");
        turns.chat.steer(&ahead.log[0].message, || true).await;
    };
    let (outcome, ()) = tokio::join!(running, steering);
    assert!(output(outcome).starts_with("Command was manually backgrounded"));
    // Claude Code did not know the call yet when it was asked first.
    let moved = format!("background_tasks {}", said.calls[0].id.as_str());
    let sent = [
        "initialize",
        "say wait a moment",
        "say be brief",
        &moved,
        &moved,
    ];
    assert_eq!(desk.sent(), sent);
    turns.say(&id, "be brief");
    let said = turns.reply(&signal).await.unwrap();
    assert!(said.text[0].contains("and you added"));
    until("the chat hears of the command's end", || {
        !desk.went_on.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        *desk.went_on.lock().unwrap(),
        [Some("command completed".to_owned())]
    );
    let work = desk.works.lock().unwrap().pop().unwrap();
    assert_eq!(work.title, "sleep 8; echo slept");
    assert!(work.agent.is_none());
    assert_eq!(work.ended.await.unwrap().status, "completed");
    assert!(*work.background.borrow());
}

/// Thousands of subagents can report while Claude waits for its calls.
#[tokio::test]
async fn messages_that_wait_together_ask_once_for_the_way() {
    let desk = Desk::new(
        "take; play two 1 1; take; play background 1 26; take; take; take; take; take; take; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("background", 0), "wait a moment");
    let said = turns.reply(&signal).await.unwrap();
    let running = turns.chat.run(&said.calls[0], &signal);
    let steering = async {
        let steer = async |id: &str, text: &str, source: &str| {
            let mut ahead = Turns::new(&desk);
            ahead.say(id, text);
            ahead.log[0].message.source = Some(json!({ "kind": source }));
            turns.chat.steer(&ahead.log[0].message, || true).await;
        };
        let moves = || {
            let sent = desk.sent();
            sent.iter()
                .filter(|line| line.starts_with("background_tasks"))
                .count()
        };
        steer(
            "5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a01",
            "first report",
            "subagent-settled",
        )
        .await;
        steer(
            "5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a02",
            "second report",
            "subagent-settled",
        )
        .await;
        until("the reports are sent", || desk.sent().len() == 4).await;
        assert_eq!(moves(), 0, "a report can wait a moment");
        steer("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a03", "be brief", "user").await;
        steer("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a04", "and quick", "user").await;
        until("the way is asked for", || moves() > 0).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(moves(), 1);
    };
    tokio::select! {
        _ = running => panic!("the command still runs"),
        () = steering => {}
    }
}

#[tokio::test]
async fn a_command_that_claude_waits_for_is_told_while_it_runs() {
    let desk = Desk::new(
        r#"take; play background 1 26; take
        printf '%s\n' '{"type":"system","subtype":"task_notification","task_id":"b5vh0tgzs","tool_use_id":"toolu_0030","status":"completed","summary":"Sleep"}'
        printf '%s\n' '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_0030","content":"done"}]}}'
        take"#,
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("background", 0), "wait a moment");
    let said = turns.reply(&signal).await.unwrap();
    until("the command is told", || {
        !desk.works.lock().unwrap().is_empty()
    })
    .await;
    let work = desk.works.lock().unwrap().pop().unwrap();
    assert_eq!(work.title, "sleep 8; echo slept");
    assert_eq!(work.call, said.calls[0].id.as_str());
    turns.chat.stop_task(&work.id);

    let outcome = turns.chat.run(&said.calls[0], &signal).await;
    assert_eq!(output(outcome), "done");
    assert_eq!(work.ended.await.unwrap().status, "completed");
    assert!(!*work.background.borrow());
    assert!(desk.went_on.lock().unwrap().is_empty());
}

/// The reply to it follows it in the log, although Claude goes on without a stop.
#[tokio::test]
async fn a_message_steered_into_the_last_reply_begins_a_new_step() {
    let desk = Desk::new(
        "take; play steer 1 1; take; play steer 2 4; play steer 32 66; play steer 28 28; play steer 30 69; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("steer", 0), "tell me");
    let mut stream = turns.stream(&signal).await;
    assert!(stream.next().await.unwrap().is_ok());
    let id = recorded("steer", 1);
    let mut ahead = Turns::new(&desk);
    ahead.say(&id, "be brief");
    let link = turns.chat.0.link().unwrap();
    // As if it was sent while the first words came.
    let message = &ahead.log[0].message;
    link.give(&id, &message.content, false, true, || true, desk.content(message))
        .await;
    let mut ends = 0;
    while let Some(chunk) = stream.next().await {
        ends += usize::from(matches!(chunk.unwrap(), StreamChunk::Finish { .. }));
    }
    assert_eq!(ends, 1);
    drop(stream);
    turns.say(&id, "be brief");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.text.len(), 1);
    assert_eq!(said.end, Some(FinishReason::Stop));
}

/// Its picture was still being read when the person took it back.
#[tokio::test]
async fn a_message_taken_back_before_it_was_sent_never_reaches_claude() {
    let desk = Desk::new("take; play steer 1 1; take; play steer 2 10; take; take; read -r unused");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("steer", 0), "tell me");
    let mut stream = turns.stream(&signal).await;
    assert!(stream.next().await.unwrap().is_ok());
    let link = turns.chat.0.link().unwrap();
    let words = |text: &str| Some(vec![json!({ "type": "text", "text": text })]);
    let id = recorded("steer", 1);
    let content = async {
        turns.chat.withdraw(&id);
        words("taken back")
    };
    assert!(link.give(&id, &json!("taken back"), false, true, || true, content).await.is_none());
    // Taken back before the message was taken up at all.
    let content = async { words("taken back early") };
    assert!(link.give(&id, &json!("taken back early"), false, true, || false, content).await.is_none());
    // Changed while the first version was still being read.
    let next = "5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a03";
    let content = async {
        turns.chat.withdraw(next);
        let content = async { words("kept") };
        assert!(link.give(next, &json!("kept"), false, true, || true, content).await.is_some());
        words("the first version")
    };
    assert!(link.give(next, &json!("the first version"), false, true, || true, content).await.is_none());
    let stale = async { panic!("a stale task must not prepare its content") };
    assert!(link.give(next, &json!("old task"), false, true, || false, stale).await.is_none());
    until("the kept one is sent", || desk.sent().len() == 3).await;
    assert_eq!(desk.sent(), ["initialize", "say tell me", "say kept"]);

    let claimed = "410a2793-2977-472c-9d73-79d6c90b2ec4";
    let version = json!("claimed while reading");
    let preparing = async {
        let content = async { words("claimed while reading") };
        let wire = link.give(claimed, &version, true, true, || true, content).await.unwrap();
        assert!(!link.sent_ahead(&wire));
        words("stale preparation")
    };
    assert!(link.give(claimed, &version, false, true, || true, preparing).await.is_none());
    until("the claimed version is sent once", || desk.sent().len() >= 4).await;
    assert_eq!(desk.sent(), ["initialize", "say tell me", "say kept", "say claimed while reading"]);
}

#[tokio::test]
async fn editing_a_sent_message_uses_a_new_wire_id_and_ignores_the_old_cancel() {
    let desk = Desk::new(
        "take; play steer 1 1; take; play steer 2 10;
        take; old=$(wire_id); take; take; second=$(wire_id); lifecycle \"$old\" cancelled;
        take; take; lifecycle \"$second\" cancelled; take; read -r unused",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("steer", 0), "tell me");
    let mut stream = turns.stream(&signal).await;
    assert!(stream.next().await.unwrap().is_ok());
    let link = turns.chat.0.link().unwrap();
    let words = |text: &str| Some(vec![json!({ "type": "text", "text": text })]);
    let id = recorded("steer", 1);
    let old = link.give(&id, &json!("original"), false, true, || true, async { words("original") }).await.unwrap();
    turns.chat.withdraw(&id);
    let newest = link.give(&id, &json!("corrected"), false, true, || true, async { words("corrected") })
        .await.unwrap();
    assert_ne!(newest, old, "a sent version cannot be replaced under its old wire id");
    until("the old cancellation was handled", || !link.sent_ahead(&old)).await;
    let duplicate = async { panic!("the claimed version was already sent") };
    assert_eq!(link.give(&id, &json!("corrected"), true, true, || true, duplicate).await, Some(newest.clone()));
    turns.chat.withdraw(&id);
    let last = link.give(&id, &json!("last edit"), false, true, || true, async { words("last edit") }).await.unwrap();
    assert_ne!(last, newest);
    assert_ne!(last, old);
    let stale = async { panic!("the old edit can no longer send") };
    assert!(link.give(&id, &json!("stale edit"), false, true, || false, stale).await.is_none());
    turns.chat.withdraw(&id);
    until("messages and cancellations are sent in order", || desk.sent().len() >= 8).await;
    assert_eq!(desk.sent(), [
        "initialize", "say tell me", "say original", &format!("cancel_async_message {old}"),
        "say corrected", &format!("cancel_async_message {newest}"), "say last edit",
        &format!("cancel_async_message {last}"),
    ]);
}

#[tokio::test]
async fn editing_after_the_first_version_started_sends_a_separate_message() {
    let desk = Desk::new(
        "take; play steer 1 1; take; play steer 2 10;
        take; old=$(wire_id); lifecycle \"$old\" started; take; lifecycle \"$old\" completed; read -r unused",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("steer", 0), "tell me");
    let mut stream = turns.stream(&signal).await;
    assert!(stream.next().await.unwrap().is_ok());
    let link = turns.chat.0.link().unwrap();
    let words = |text: &str| Some(vec![json!({ "type": "text", "text": text })]);
    let id = recorded("steer", 1);
    let old = link.give(&id, &json!("already read"), false, true, || true, async { words("already read") })
        .await.unwrap();
    until("the first version is being read", || desk.sent().len() >= 3 && !link.person_waits()).await;
    turns.chat.withdraw(&id);
    let edited = link.give(&id, &json!("next message"), false, true, || true, async { words("next message") })
        .await.unwrap();
    assert_ne!(edited, old);
    until("the edited version has reached the helper", || desk.sent().len() >= 4).await;
    assert_eq!(desk.sent(), ["initialize", "say tell me", "say already read", "say next message"]);
}

#[tokio::test]
async fn a_stop_ends_claude_code_and_the_next_message_continues_the_chat() {
    let first = recorded("stop", 0);
    let desk = Desk::new(&format!(
        "take; play stop 1 1; take
        if again; then knows {first}; take; play stop 26 45; take; exit; fi
        play stop 2 17; take; play stop 18 25; take",
    ));
    let mut turns = Turns::new(&desk);
    turns.say(&first, "a long answer");
    let (stop, signal) = CancelSource::new();
    let mut stream = turns.stream(&signal).await;
    while !matches!(
        stream.next().await.unwrap().unwrap(),
        StreamChunk::TextDelta { .. }
    ) {}
    stop.cancel(dsh_core_agent_loop::CancelCause::User);
    drop(stream);
    until("the stop is sent", || desk.sent().len() == 3).await;
    assert!(!turns.chat.works());

    let (_stop, signal) = CancelSource::new();
    turns.say(&recorded("stop", 1), "a short one");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.text.len(), 1);
    assert!(said.text[0].starts_with("You said"), "{:?}", said.text);
    assert_eq!(
        desk.sent(),
        [
            "initialize",
            "say a long answer",
            "interrupt",
            "initialize",
            "say a long answer",
            "say a short one"
        ]
    );
    let started = desk.starts();
    assert_eq!(started.len(), 2);
    assert!(started[1]["resume"].is_string());
}

#[tokio::test]
async fn a_stop_also_ends_what_claude_runs_in_the_background() {
    let desk = Desk::new(
        "take; play agent 1 1; take; play agent 2 39; play agent 42 58
        sleep 600 & echo $! > \"$HOME/command\"; take; take; answer; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("agent", 0), "use an agent");
    let said = turns.reply(&signal).await.unwrap();
    turns.chat.run(&said.calls[0], &signal).await;
    turns.reply(&signal).await.unwrap();
    until("the command runs", || !desk.lines("command").is_empty()).await;
    assert!(turns.chat.works());

    let work = desk.works.lock().unwrap().pop().unwrap();
    assert_eq!(work.title, "Say hi");
    assert!(work.agent.is_some());
    turns.chat.stop_task(&work.id);
    until("the task is to end", || desk.sent().len() == 3).await;
    assert_eq!(desk.sent()[2], format!("stop_task {}", work.id));

    turns.chat.stop();
    assert!(!turns.chat.works());
    let id = desk.lines("command").remove(0);
    until("the command has ended", || {
        let mut look = std::process::Command::new("/bin/kill");
        let look = look.args(["-0", &id]).stderr(std::process::Stdio::null());
        !look.status().unwrap().success()
    })
    .await;
    assert_eq!(desk.sent().last().unwrap(), "interrupt");
    assert!(work.ended.await.is_err());
    assert!(desk.went_on.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_stop_also_ends_an_open_question_and_a_message_that_waits() {
    let desk = Desk::new(
        "take; play ask 1 1; take; again && take
        play ask 2 27; take; take; take; play ask 28 32; take",
    );
    let (stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("ask", 0), "ask me");
    let said = turns.reply(&signal).await.unwrap();
    let mut ahead = Turns::new(&desk);
    ahead.say(&recorded("stop", 0), "one more thing");
    turns.chat.steer(&ahead.log[0].message, || true).await;
    let running = turns.chat.run(&said.calls[0], &signal);
    let stopping = async {
        until("the question is open", || {
            !desk.asks.lock().unwrap().is_empty()
        })
        .await;
        stop.cancel(dsh_core_agent_loop::CancelCause::User);
    };
    let (outcome, ()) = tokio::join!(running, stopping);
    assert_eq!(output(outcome), "stopped");
    until("the host hears of the stop", || {
        *desk.stops.lock().unwrap() == 1
    })
    .await;
    until("the stop is sent", || desk.sent().len() == 5).await;
    let taken_back = format!("cancel_async_message {}", recorded("stop", 0));
    assert_eq!(
        desk.sent()[2..],
        [
            "say one more thing".to_owned(),
            taken_back,
            "interrupt".to_owned()
        ]
    );

    // Claude never read it, so a new Claude Code takes it.
    let (_stop, signal) = CancelSource::new();
    turns.log.push(ahead.log[0].clone());
    let sent = until("it is sent again", || desk.sent().len() >= 7);
    turns.unanswered(&signal, sent).await;
    assert_eq!(desk.sent()[5..7], ["initialize", "say one more thing"]);
}

#[tokio::test]
async fn work_after_an_agent_finished_waits_for_a_turn_of_its_own() {
    let desk =
        Desk::new("take; play agent 1 1; take; play agent 2 58; sleep 0.2; play agent 59 69; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("agent", 0), "use an agent");
    let said = turns.reply(&signal).await.unwrap();
    assert!(output(turns.chat.run(&said.calls[0], &signal).await).starts_with("Async agent"));
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.end, Some(FinishReason::Stop));
    until("the chat hears of it", || {
        !desk.went_on.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        *desk.went_on.lock().unwrap(),
        [Some("agent completed".to_owned())]
    );

    turns.say("notice", "a notice");
    let said = turns.reply(&signal).await.unwrap();
    assert!(said.text[0].starts_with("You said"));
    assert_eq!(
        desk.sent(),
        ["initialize", "say use an agent"],
        "Claude does not get the notice"
    );
}

#[tokio::test]
async fn a_missing_sign_in_is_named_and_the_message_is_sent_again_later() {
    let desk = Desk::new("take; play nologin 1 1; take; play nologin 2 8; take; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("nologin", 0), "hello");
    let failure = turns.reply(&signal).await.unwrap_err();
    assert_eq!(failure.code, "claude-code/not-signed-in");
    let sent = until("it is sent again", || desk.sent().len() == 3);
    turns.unanswered(&signal, sent).await;
    assert_eq!(desk.sent()[1..], ["say hello", "say hello"]);
}

#[test]
fn a_new_size_does_not_ask_an_unanswered_question_again() {
    let mut turns = Turns::new(&Desk::new(""));
    let reply = |message: &str| {
        let saved = Saved {
            chat: "chat-1".into(),
            session: "one".into(),
            message: Some(message.into()),
        };
        Some(saved.write())
    };
    let new = |turns: &Turns| -> Vec<String> {
        let (_, new) = unanswered(&turns.log);
        new.iter()
            .map(|message| message.id.clone().unwrap())
            .collect()
    };
    turns.say("answered", "one");
    turns.add(MessageRole::Assistant, "reply", "One.", reply("a"));
    turns.say("failed", "two");
    assert_eq!(new(&turns), ["failed"]);
    turns.say("size", "/autocompact 500000");
    assert_eq!(new(&turns), ["size"]);
    turns.say("other size", "/autocompact auto");
    assert_eq!(new(&turns), ["other size"]);
    turns.add(MessageRole::Assistant, "reply", "Set to auto", reply("b"));
    turns.say("next", "three");
    assert_eq!(new(&turns), ["failed", "next"]);
    assert_eq!(unanswered(&turns.log).0.unwrap().message.unwrap(), "b");
    turns.add(
        MessageRole::Assistant,
        "reply",
        "Two and three.",
        reply("c"),
    );
    assert!(new(&turns).is_empty());
}

#[tokio::test]
async fn an_overloaded_api_is_shown_attempt_by_attempt() {
    let desk = Desk::new("take; play overloaded 1 1; take; play overloaded 2 11; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("overloaded", 0), "hello");
    let failure = turns.reply(&signal).await.unwrap_err();
    assert_eq!(failure.code, "claude-code/overloaded");
    assert_eq!(failure.provider.status, Some(529));
    let retries = desk.retries.lock().unwrap().clone();
    let expected = [
        "1.1 1 of 10: The Claude API is overloaded.",
        "1 started",
        "1.1 2 of 10: The Claude API is overloaded.",
        "2 started",
    ];
    assert_eq!(retries, expected);
}

#[tokio::test]
async fn a_chat_goes_on_after_claude_code_ended() {
    let desk = Desk::new("take; play stop 1 1; take; play stop 26 45");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    let id = recorded("stop", 1);
    turns.say(&id, "one");
    turns.reply(&signal).await.unwrap();
    until("it ended", || turns.chat.0.link().is_none()).await;
    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a01", "two");
    // The recording answers another message, so this reply only ends with the program.
    let _ = turns.reply(&signal).await;

    // After a restart of DSH only the log knows the conversation.
    let mut later = Turns::new(&desk);
    later.log = turns.log[..2].to_vec();
    later.say(&id, "three");
    let _ = later.reply(&signal).await;
    // A copy of the chat continues a copy of the conversation.
    let mut copy = Turns::new(&desk);
    copy.chat = Chat::new("chat-2".to_owned(), desk.clone());
    copy.log = later.log[..3].to_vec();
    let _ = copy.reply(&signal).await;
    let started = desk.starts();
    assert_eq!(started.len(), 4);
    assert!(started[0]["sessionId"].is_string());
    let session = &started[1]["resume"];
    assert!(session.is_string());
    assert_eq!(started[2]["resume"], *session);
    assert!(started[2]["forkSession"].is_null());
    assert_eq!(started[3]["resume"], *session);
    assert_eq!(started[3]["forkSession"], true);
    assert!(started[3]["resumeSessionAt"].is_string());
}

#[tokio::test]
async fn claude_code_ends_after_a_rest_and_the_next_message_starts_it_again() {
    let desk = Desk::new(
        "again && { take; take; sleep 60; }; take; play stop 1 1; take; play stop 26 45; take",
    );
    *desk.rests_after.lock().unwrap() = Some(Duration::from_millis(200));
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("stop", 1), "one");
    turns.reply(&signal).await.unwrap();
    assert!(turns.chat.0.link().is_some());
    until("it ended", || turns.chat.0.link().is_none()).await;

    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a05", "two");
    let mut stream = turns.stream(&signal).await;
    let going = tokio::time::timeout(Duration::from_millis(600), stream.next()).await;
    assert!(going.is_err(), "a reply that is read is no rest: {going:?}");
    assert!(turns.chat.0.link().is_some());
    let started = desk.starts();
    assert_eq!(started.len(), 2);
    let state = turns.log[1].replay_state.as_ref().unwrap();
    assert_eq!(started[1]["resume"], state.response["session"]);
}

#[tokio::test]
async fn claude_code_does_not_rest_while_it_works_in_the_background() {
    let desk = Desk::new("take; play agent 1 1; take; play agent 2 39; play agent 42 58; take");
    *desk.rests_after.lock().unwrap() = Some(Duration::from_millis(50));
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("agent", 0), "use an agent");
    let said = turns.reply(&signal).await.unwrap();
    turns.chat.run(&said.calls[0], &signal).await;
    turns.reply(&signal).await.unwrap();
    assert!(turns.chat.works());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(turns.chat.works());
    turns.chat.close().await;
    assert!(!turns.chat.works());
}

#[test]
fn a_conversation_belongs_to_the_chat_it_was_started_for() {
    let session = "2946bedc-ba2c-4e0f-8237-a3874cd43790";
    let state = |session: &str| {
        let saved = Saved {
            chat: "chat-1".to_owned(),
            session: session.to_owned(),
            message: None,
        };
        dsh_prelude::serde_json::to_value(saved.write()).unwrap()
    };
    let found = conversation_of("chat-1", &state(session));
    assert_eq!(found.as_deref(), Some(session));
    assert_eq!(conversation_of("a copy", &state(session)), None);
    assert_eq!(conversation_of("chat-1", &state("../other")), None);
    assert_eq!(conversation_of("chat-1", &Value::Null), None);
}

#[tokio::test]
async fn a_message_claude_answered_before_dsh_wrote_it_down_ends_without_words() {
    let desk = Desk::new("take; play stop 1 1; take; play stop 45 45; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("stop", 1), "again");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.end, Some(FinishReason::Stop));
    assert!(said.text.is_empty());
}

#[tokio::test]
async fn a_new_model_or_permission_is_agreed_before_the_next_message() {
    let one = "take; answer; take; play stop 26 45";
    let desk = Desk::new(&format!(
        "{one}; take; answer; take; answer; take; answer; take; play stop 26 45; take"
    ));
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("stop", 1), "one");
    turns.reply(&signal).await.unwrap();
    turns.route.model = "haiku".to_owned();
    turns.route.reasoning_effort = Some("low".to_owned());
    *desk.mode.lock().unwrap() = "acceptEdits".to_owned();
    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a02", "two");
    let mut stream = turns.stream(&signal).await;
    assert!(stream.next().await.unwrap().is_ok());
    drop(stream);
    let changes = [
        "set_model haiku",
        "apply_flag_settings low",
        "set_permission_mode acceptEdits",
        "say two",
    ];
    assert_eq!(desk.sent()[2..6], changes);
    assert_eq!(desk.starts().len(), 1);

    // Full access needs a new start, which keeps the conversation.
    *desk.mode.lock().unwrap() = FULL_ACCESS.to_owned();
    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a03", "three");
    until("the old work ended", || !turns.chat.works()).await;
    let _ = turns.stream(&signal).await.next().await;
    let started = desk.starts();
    assert_eq!(started.len(), 2);
    assert_eq!(started[1]["permissionMode"], FULL_ACCESS);
    assert!(started[1]["resume"].is_string());
}

/// Claude Code turns ultracode off when the effort changes without it.
#[tokio::test]
async fn a_new_effort_keeps_the_choice_of_ultracode() {
    for (before, after, sent) in [
        (
            (None, None),
            (Some("low"), None),
            json!({ "effortLevel": "low" }),
        ),
        (
            (Some("low"), None),
            (Some("low"), Some(true)),
            json!({ "ultracode": true }),
        ),
        (
            (Some("low"), Some(true)),
            (Some("high"), Some(true)),
            json!({ "effortLevel": "high", "ultracode": true }),
        ),
        (
            (Some("high"), Some(true)),
            (Some("high"), Some(false)),
            json!({ "ultracode": false }),
        ),
    ] {
        let one = "take; answer; take; play stop 26 45";
        let desk = Desk::new(&format!("{one}; {one}; take"));
        let (_stop, signal) = CancelSource::new();
        let mut turns = Turns::new(&desk);
        turns.route.reasoning_effort = before.0.map(str::to_owned);
        *desk.ultracode.lock().unwrap() = before.1;
        turns.say(&recorded("stop", 1), "one");
        turns.reply(&signal).await.unwrap();
        assert_eq!(desk.starts()[0]["settings"]["ultracode"], json!(before.1));

        turns.route.reasoning_effort = after.0.map(str::to_owned);
        *desk.ultracode.lock().unwrap() = after.1;
        turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a02", "two");
        let first = turns.stream(&signal).await.next().await;
        assert!(first.unwrap().is_ok());
        let change: Value = dsh_prelude::serde_json::from_str(&desk.lines("in")[2]).unwrap();
        assert_eq!(change["request"]["settings"], sent);
    }
}

#[tokio::test]
async fn the_limits_of_a_permission_hold_from_the_first_message() {
    let desk = Desk::new(
        "take; answer; take; answer; take; play stop 26 45; take; answer; take; answer; take",
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    *desk.writes.lock().unwrap() = Writes::Nowhere;
    turns.say(&recorded("stop", 1), "one");
    turns.reply(&signal).await.unwrap();
    assert_eq!(
        desk.sent(),
        ["initialize", "apply_flag_settings limits", "say one"]
    );

    *desk.mode.lock().unwrap() = "auto".to_owned();
    *desk.writes.lock().unwrap() = Writes::Anywhere;
    turns.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a05", "two");
    let stream = turns.stream(&signal).await;
    let reading = tokio::spawn(stream.collect::<Vec<_>>());
    until("the second message is sent", || desk.sent().len() == 6).await;
    let changes = ["apply_flag_settings", "set_permission_mode auto", "say two"];
    assert_eq!(desk.sent()[3..], changes);
    reading.abort();
}

/// Claude Code asks for a command, but names no call.
#[tokio::test]
async fn a_command_that_wants_to_go_online_gets_an_answer() {
    let ask = json!({
        "type": "control_request", "request_id": "net",
        "request": {
            "subtype": "can_use_tool", "tool_name": "SandboxNetworkAccess",
            "tool_use_id": "of-no-call", "input": { "host": "example.com" },
        },
    });
    let desk = Desk::new(&format!(
        "take; take; printf '%s\\n' '{ask}'; take; play stop 26 45; take"
    ));
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("stop", 1), "one");
    turns.reply(&signal).await.unwrap();
    assert_eq!(desk.asks.lock().unwrap()[0].host(), Some("example.com"));
    assert_eq!(desk.sent()[2], "allow");
}

#[tokio::test]
async fn claude_code_lists_the_conversation_under_the_title_of_dsh() {
    let one = "take; answer; take; play stop 26 45";
    let desk = Desk::new(&format!("{one}; take; take; take"));
    *desk.title.lock().unwrap() = Some("Fix the".to_owned());
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say(&recorded("stop", 1), "one");
    turns.reply(&signal).await.unwrap();
    assert_eq!(desk.starts()[0]["title"], "Fix the");
    turns.chat.rename("Fix the");
    turns.chat.rename("Fix the parser");
    until("it is renamed", || desk.sent().len() == 3).await;
    assert_eq!(desk.sent()[2], "rename_session Fix the parser");

    // A conversation that goes on in a new process is named again.
    let mut later = Turns::new(&desk);
    later.log = turns.log;
    *desk.title.lock().unwrap() = Some("Fix the lexer".to_owned());
    later.say("5b0a1f0e-7c50-4a7e-a7a4-0d5f0f6f6a04", "two");
    let _ = later.stream(&signal).await.next().await;
    let renamed = || {
        desk.sent()
            .contains(&"rename_session Fix the lexer".to_owned())
    };
    until("the title is passed on", renamed).await;
    assert!(desk.starts()[1]["resume"].is_string());
}

#[tokio::test]
async fn claude_reaches_the_tools_of_dsh() {
    let desk = Desk::new("take; play tools 1 4; take; take; take; take; take");
    let (_stop, signal) = CancelSource::new();
    let turns = Turns::new(&desk);
    let mut turns = turns;
    turns.say(&recorded("stop", 1), "start one");
    let stream = turns.stream(&signal).await;
    let reading = tokio::spawn(async move { stream.collect::<Vec<_>>().await.len() });
    until("all are answered", || desk.sent().len() == 5).await;
    let mut answers = desk.sent();
    answers.retain(|line| line.contains("mcp_response"));
    answers.sort();
    let methods = ["initialize", "tools/call", "tools/list"];
    for (answer, method) in answers.iter().zip(methods) {
        assert!(
            answers.iter().any(|answer| answer.contains(method)),
            "{answer}"
        );
    }
    assert_eq!(answers.len(), 3, "a notice gets no answer");
    reading.abort();
}

#[tokio::test]
async fn a_command_of_an_agent_names_the_call_that_started_the_agent() {
    let desk = Desk::new(
        r#"take; play working_agent 1 1; take; play working_agent 2 32
        printf '%s\n' '{"type":"system","subtype":"task_started","task_id":"b1","tool_use_id":"toolu_0700","description":"Run it","is_backgrounded":false,"task_type":"local_bash"}'
        play working_agent 33 53; take"#,
    );
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say("m1", "go");
    let said = turns.reply(&signal).await.unwrap();
    turns.chat.run(&said.calls[0], &signal).await;
    let works = std::mem::take(&mut *desk.works.lock().unwrap());
    let told: Vec<_> = works
        .iter()
        .map(|work| (work.title.as_str(), work.parent.as_deref()))
        .collect();
    let agent = said.calls[0].id.as_str();
    assert_eq!(told, [("Look around", None), ("echo inside", Some(agent))]);
}

#[tokio::test]
async fn an_agent_of_claude_has_a_chat_of_its_own() {
    let desk = Desk::new("take; play working_agent 1 1; take; play working_agent 2 53; take");
    let (_stop, signal) = CancelSource::new();
    let mut turns = Turns::new(&desk);
    turns.say("m1", "go");
    let said = turns.reply(&signal).await.unwrap();
    assert_eq!(said.calls[0].name, "subagent");
    turns.chat.run(&said.calls[0], &signal).await;

    let work = desk.works.lock().unwrap().pop().unwrap();
    assert_eq!((work.title.as_str(), work.parent), ("Look around", None));
    let agent = work.agent.unwrap();
    assert_eq!(agent.prompt, "Please look. [[bash echo inside]]");
    let own = AgentChat::new(agent, work.ended, || panic!(), || panic!());
    let (said, _) = read(turns.stream_of(&own, &signal).await).await.unwrap();
    assert_eq!(said.thought, "I should use a tool.");
    assert_eq!(said.text, ["Let me do that."]);
    assert_eq!(said.end, Some(FinishReason::ToolCalls));
    assert_eq!(output(own.run(&said.calls[0], &signal).await), "inside");
    let (said, _) = read(turns.stream_of(&own, &signal).await).await.unwrap();
    assert_eq!(said.text, ["Finished. The tool said: inside"]);
    assert_eq!(said.end, Some(FinishReason::Stop));
}

/// An agent that said it calls `Bash`, and how to go on with it.
fn agent_at_work() -> (AgentWork, mpsc::UnboundedSender<AgentLine>) {
    let (says, lines) = mpsc::unbounded_channel();
    let call = json!({ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} });
    let line = AgentLine::Said {
        message: "a1".to_owned(),
        blocks: vec![call],
        tokens: Tokens::default(),
    };
    says.send(line).unwrap();
    let prompt = "Look.".to_owned();
    (AgentWork { prompt, lines }, says)
}

#[tokio::test]
async fn stopping_an_agents_chat_stops_the_agent() {
    let (work, _says) = agent_at_work();
    let (_end, ended) = oneshot::channel();
    let stops = Arc::new(AtomicUsize::new(0));
    let count = stops.clone();
    let stop = move || _ = count.fetch_add(1, Ordering::SeqCst);
    let own = AgentChat::new(work, ended, stop, || panic!());
    let turns = Turns::new(&Desk::new(""));
    let (source, signal) = CancelSource::new();
    let (said, _) = read(turns.stream_of(&own, &signal).await).await.unwrap();
    assert_eq!(stops.load(Ordering::SeqCst), 0);
    source.cancel(CancelCause::User);
    let outcome = own.run(&said.calls[0], &signal).await;
    assert!(matches!(outcome, ToolOutcome::Interrupted));
    assert_eq!(stops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_stopped_agent_ends_the_turn_of_its_chat() {
    let (work, says) = agent_at_work();
    let (end, ended) = oneshot::channel();
    let (source, signal) = CancelSource::new();
    let stopped = move || _ = source.cancel(CancelCause::User);
    let own = AgentChat::new(work, ended, || {}, stopped);
    let turns = Turns::new(&Desk::new(""));
    read(turns.stream_of(&own, &signal).await).await.unwrap();
    drop(says);
    // Claude Code ended without a word about the agent.
    drop(end);
    assert!(turns.stream_of(&own, &signal).await.next().await.is_none());
    assert!(signal.cause().is_some());
}
