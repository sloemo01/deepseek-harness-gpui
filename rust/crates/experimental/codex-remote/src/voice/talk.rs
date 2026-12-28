//! What is said on a live call, and the messages that carry it. Text goes to
//! the voice service in pieces it accepts, each with the place it belongs: read
//! out, kept as background, or left out.
use crate::rpc::clip;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// The most one message to the voice service may hold, in bytes.
pub const PIECE: usize = 500;
/// The most of a spoken request that reaches the agent, in UTF-16 units.
pub const REQUEST: usize = 4 * 1024;
pub const NOTE: &str = "Part of the voice call that was not handed over as a request:\n";
/// The source a call's note has in the conversation.
pub const NOTE_SOURCE: &str = "codex-subscription-voice";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    /// The voice reads it out.
    Speakable,
    /// The voice knows it, and may use it when asked.
    Commentary,
}
impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Speakable => "speakable",
            Self::Commentary => "commentary",
        }
    }
}

/// One thing that was said, and by whom.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The call it was said in, for calls whose words are kept.
    pub call: String,
    pub user: bool,
    pub text: String,
}
impl Line {
    pub fn role(&self) -> &'static str {
        role(self.user)
    }
}
pub fn role(user: bool) -> &'static str {
    if user { "user" } else { "assistant" }
}

pub fn bounded(text: &str) -> String {
    let kept = clip(text, REQUEST);
    if kept.len() == text.len() { text.to_owned() } else { format!("{}…", clip(text, REQUEST - 1)) }
}

fn dialogue(lines: &[Line]) -> String {
    let said = lines.iter().map(|line| {
        let words: Vec<&str> = line.text.split_whitespace().collect();
        format!("{}: {}", if line.user { "You" } else { "Voice" }, words.join(" "))
    });
    said.collect::<Vec<_>>().join("\n")
}
/// What a finished call leaves as a message: the dialogue, and a request to
/// wrap it up.
pub fn record(lines: &[Line]) -> String {
    format!(
        "{}\n\nThe voice call has ended. Summarise it in a sentence or two, and carry on with anything that was left unfinished.",
        dialogue(lines)
    )
}
/// The same dialogue as background for the next message.
pub fn note(lines: &[Line]) -> String {
    format!("{NOTE}{}", dialogue(lines))
}
pub fn recent(lines: &[Line]) -> String {
    note(&lines[lines.len().saturating_sub(6)..])
}

/// The openings that say where an agent's message belongs. A phone can name
/// its own.
#[derive(Clone)]
pub struct Openings(Vec<(Option<Channel>, Vec<String>)>);
impl Default for Openings {
    fn default() -> Self {
        Self::named(&json!({
            "final": ["[FINAL]", "[COMPLETE]"], "commentary": ["[COMMENTARY]", "[STATUS]"], "analysis": ["[ANALYSIS]"],
        }))
    }
}
impl Openings {
    pub fn read(value: &Value) -> Self {
        if value.is_object() { Self::named(value) } else { Self::default() }
    }
    fn named(value: &Value) -> Self {
        let list = value.as_object().into_iter().flatten().filter_map(|(name, list)| {
            let channel = match name.as_str() {
                "final" => Some(Channel::Speakable),
                "analysis" => None,
                _ => Some(Channel::Commentary),
            };
            let words = list.as_array()?.iter().filter_map(Value::as_str).filter(|word| !word.is_empty());
            Some((channel, words.map(str::to_owned).collect()))
        });
        Self(list.collect())
    }
    /// `None` is a message the voice is not given at all.
    pub fn channel(&self, text: &str) -> Option<Channel> {
        let held = self.0.iter().find(|(_, words)| words.iter().any(|word| text.starts_with(word.as_str())));
        held.map_or(Some(Channel::Speakable), |(channel, _)| *channel)
    }
}

/// `text` in pieces of at most `limit` bytes, cut between characters.
pub fn pieces(text: &str, limit: usize) -> Vec<&str> {
    let (mut found, mut from) = (vec![], 0);
    for (at, c) in text.char_indices() {
        if at + c.len_utf8() - from > limit && at > from {
            found.push(&text[from..at]);
            from = at;
        }
    }
    if from < text.len() {
        found.push(&text[from..]);
    }
    found
}
pub fn first(text: &str, limit: usize) -> &str {
    pieces(text, limit).first().copied().unwrap_or("")
}

/// Words as an echo of them would be heard: without spaces, marks and case.
pub fn heard_as(text: &str) -> String {
    let mark = |c: char| c.is_whitespace() || (!c.is_alphanumeric() && !is_symbol(c));
    text.chars().map(narrow).filter(|c| !mark(*c)).flat_map(char::to_lowercase).collect()
}
/// A full-width letter, digit or mark as the plain one.
fn narrow(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        c => c,
    }
}
fn is_symbol(c: char) -> bool {
    // Marks on letters, and the signs that are not punctuation.
    matches!(c, '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~' | '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

fn rule(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}
/// The voice said it would go and do something: a promise only the agent keeps.
pub fn promises_action(text: &str) -> bool {
    static RULE: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?i)(?-u:\b)let me(?-u:\b)|(?-u:\b)i'?ll (check|look|search|find|run|open|try|do)|(?-u:\b)one moment(?-u:\b)",
            r"|(?-u:\b)checking(?-u:\b)|(?-u:\b)looking (it )?up(?-u:\b)|(?-u:\b)searching(?-u:\b)",
            r"|(我|让我|帮你|马上|这就|稍等|等我).{0,4}(查|看|搜|找|问|试|开|跑|运行|执行|处理|改|画)",
            r"|調べ|確認|検索|探し|見てみ|やってみ",
        ))
    });
    RULE.is_match(text)
}
/// Short words that could be a goodbye. They only decide that the agent is
/// asked; it judges whether the person means to end the call.
pub fn goodbye(text: &str) -> bool {
    static RULE: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?i)拜拜|再见|再會|(?:^|[^a-z])bye(?:[^a-z]|$)|goodbye|hang up|end (the )?call|挂断|結束通話|结束通话|结束语音",
            r"|さようなら|バイバイ|またね|じゃあね|안녕히|잘 가|adiós|au revoir|tschüss|tchau|до свидания",
        ))
    });
    let said = text.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let said = said.trim();
    !said.is_empty() && clip(said, 30).len() == said.len() && RULE.is_match(said)
}

fn content(text: &str) -> Value {
    json!([{ "type": "input_text", "text": text }])
}
/// Text for the call, or for the request of it that `request` names.
pub fn append(request: Option<&str>, text: &str, channel: Option<&str>) -> Value {
    let mut message = match request {
        Some(id) => json!({ "type": "delegation.context.append", "delegation_item_id": id, "content": content(text) }),
        None => json!({ "type": "session.context.append", "content": content(text) }),
    };
    if let Some(channel) = channel {
        message["channel"] = json!(channel);
    }
    message
}
pub fn close() -> Value {
    json!({ "type": "session.close" })
}

/// What the voice service reports, as far as DSH acts on it.
#[derive(Debug, PartialEq)]
pub enum Heard {
    Delta { user: bool, text: String },
    Done { user: bool, text: String },
    /// The voice hands a request to the agent.
    Request { id: String, text: String },
    Error(String),
}
pub fn read(value: &Value) -> Option<Heard> {
    let delta = |user| Some(Heard::Delta { user, text: value["item"]["text"].as_str()?.into() });
    match value["type"].as_str()? {
        "input_transcript.added" => delta(true),
        "output_transcript.added" => delta(false),
        "turn.done" => {
            let user = match value["turn"]["role"].as_str()? {
                "user" => true,
                "assistant" => false,
                _ => return None,
            };
            Some(Heard::Done { user, text: value["turn"]["transcript"].as_str()?.into() })
        }
        "delegation.created" => {
            let item = &value["item"];
            if item["type"] != "delegation" || item["target"] != "client" {
                return None;
            }
            let parts = item["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "input_text");
            Some(Heard::Request {
                id: item["id"].as_str()?.into(),
                text: parts.filter_map(|part| part["text"].as_str()).collect(),
            })
        }
        "error" => {
            let text = value["error"]["message"].as_str().or(value["message"].as_str());
            Some(Heard::Error(clip(text.unwrap_or("The voice service reported an error"), 300).into()))
        }
        _ => None,
    }
}

/// What the voice is told when a call starts on this computer.
pub fn instructions(language: &str) -> String {
    let spoken = match language {
        "zh" => "Chinese (Mandarin)",
        "en" => "English",
        "ja" => "Japanese",
        "ko" => "Korean",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "pt" => "Portuguese",
        "ru" => "Russian",
        _ => "",
    };
    let last = match spoken {
        "" => "Answer in the language the user speaks.".to_owned(),
        spoken => format!("Speak and answer in {spoken} unless the user clearly speaks another language."),
    };
    [
        "You are the voice of DeepSeek Harness (DSH), a coding agent that works on the user's computer.",
        "Talk like a calm, brief colleague: short sentences, no lists, no markup.",
        "You cannot read files, run commands, search or change anything yourself. Hand every request that needs the computer, files, code, the web or any tool to the agent by delegating it, and say in a few words what you are handing over.",
        "Keep listening and talking while the agent works. Answer progress questions briefly from its latest status, without making up details or starting the same task again. New delegated requests join the DSH task queue and run in order after any earlier work. Let the user finish speaking before reading out a result.",
        "Interruption policy: If the user cuts in with a new thought, yield, listen, and respond to what they just said. Allow brief acknowledgments without restarting your reply.",
        "DSH posts background results in the written chat. Use those results as context when the user asks what happened or continues the task. Answer from the latest result if available. Let the current conversation continue when a result arrives.",
        "Answer greetings, small talk, and questions that need no tools yourself. When the caller clearly wants to end the call, acknowledge briefly in their language. The host handles hang-up from the caller’s speech, including while work continues. Do not delegate a hang-up as a work request. Stopping speech, pausing work, and mentioning a farewell are different from hanging up.",
        "Summarize results in your own words when relevant to the conversation. Leave code, links, and full details in the written chat.",
        "Previous chat context is for reference only: do not read it aloud or repeat earlier actions. For a [QUESTION], ask the free-text question and wait. For [SCREEN_CHOICE], briefly ask the user to use the choices in the chat. Do not interpret spoken numbers as a selection or ask the same question aloud.",
        &last,
    ]
    .join(" ")
}

/// What the person typed, without the reminders DSH adds to it.
fn visible(content: &Value) -> String {
    static RULE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?s)<system-reminder>.*?</system-reminder>"));
    let parts = content.as_array().into_iter().flatten().filter(|part| part["type"] == "text");
    let text = parts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n");
    let text = if text.is_empty() { content.as_str().unwrap_or("").to_owned() } else { text };
    RULE.replace_all(&text, "").trim().to_owned()
}
/// The last words of this chat for a call that starts in it, newest first.
/// `saving` are notes of earlier calls that may not be in `messages` yet, and
/// `waiting` the messages the agent has not taken in.
pub fn background(messages: &[Value], waiting: &[Value], saving: &[String]) -> String {
    const MOST: usize = 8;
    let mut found: Vec<String> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut add = |found: &mut Vec<String>, text: &str| {
        let lines: Vec<&str> = text[NOTE.len()..].trim().split('\n').collect();
        let last = lines[lines.len().saturating_sub(6)..].iter().rev().map(|line| {
            let said = ["You: ", "Voice: "].into_iter().find_map(|who| Some((who, line.strip_prefix(who)?)));
            said.map_or_else(|| (*line).to_owned(), |(who, said)| format!("{who}{}", tail(said, 350)))
        });
        let text = format!("{NOTE}{}", last.collect::<Vec<_>>().join("\n"));
        let text = first(&text, 1050).to_owned();
        if !text.is_empty() && !notes.contains(&text) {
            notes.push(text.clone());
            found.push(text);
        }
    };
    let ours = |message: &Value| message["source"]["kind"] == NOTE_SOURCE;
    for text in saving.iter().rev() {
        add(&mut found, text);
    }
    for message in waiting.iter().rev().filter(|message| ours(message)) {
        let text = visible(&message["content"]);
        if found.len() < MOST && text.starts_with(NOTE) {
            add(&mut found, &text);
        }
    }
    for message in messages.iter().rev() {
        if found.len() >= MOST {
            break;
        }
        let (user, source) = (message["role"] == "user", &message["source"]["kind"]);
        if !(message["role"] == "assistant" || user && (source.is_null() || source == "user") || ours(message)) {
            continue;
        }
        let text = visible(&message["content"]);
        if text.starts_with(NOTE) {
            add(&mut found, &text);
        } else if !text.is_empty() {
            found.push(format!("{}: {}", if user { "User" } else { "Assistant" }, first(&text, 420)));
        }
    }
    if found.is_empty() {
        return String::new();
    }
    let text = found.join("\n");
    format!(
        "Recent context from this chat only, newest first. Use it only as background. Do not read it aloud or repeat old requests.\n{}",
        first(&text, 3000)
    )
}
/// The last `units` UTF-16 units of `text`.
fn tail(text: &str, units: usize) -> &str {
    let over = text.encode_utf16().count().saturating_sub(units);
    let mut passed = 0;
    let at = text.char_indices().find(|(_, c)| {
        let start = passed;
        passed += c.len_utf16();
        start >= over
    });
    at.map_or("", |(at, _)| &text[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(user: bool, text: &str) -> Line {
        Line { call: String::new(), user, text: text.into() }
    }

    #[test]
    fn an_opening_says_where_a_message_belongs() {
        let openings = Openings::default();
        assert_eq!(openings.channel("[STATUS] x"), Some(Channel::Commentary));
        assert_eq!(openings.channel("[COMPLETE] x"), Some(Channel::Speakable));
        assert_eq!(openings.channel("plain answer"), Some(Channel::Speakable));
        assert_eq!(openings.channel("[ANALYSIS] hidden"), None);
        let own = Openings::read(&json!({ "analysis": ["~"], "other": ["", ">"] }));
        assert_eq!((own.channel("~x"), own.channel(">x")), (None, Some(Channel::Commentary)));
        assert_eq!(own.channel("[STATUS] x"), Some(Channel::Speakable));
    }
    #[test]
    fn long_text_is_cut_between_characters() {
        let text = "字".repeat(400);
        let cut = pieces(&text, PIECE);
        assert!(cut.len() > 1 && cut.iter().all(|piece| piece.len() <= PIECE));
        assert_eq!(cut.concat(), text);
        assert!(pieces("", PIECE).is_empty());
        assert_eq!(bounded(&"a".repeat(5000)).encode_utf16().count(), REQUEST);
        assert_eq!((tail("a😀b", 2), tail("ab", 9)), ("b", "ab"));
    }
    #[test]
    fn a_finished_call_is_written_down_line_by_line() {
        let lines = [line(true, "hi\n there"), line(false, "hello")];
        assert!(record(&lines).starts_with("You: hi there\nVoice: hello\n\nThe voice call has ended."));
        assert_eq!(note(&lines), format!("{NOTE}You: hi there\nVoice: hello"));
    }
    #[test]
    fn the_service_s_messages_are_read() {
        assert_eq!(read(&json!({ "type": "error", "error": { "message": "boom" } })), Some(Heard::Error("boom".into())));
        let server = json!({ "type": "delegation.created", "item": { "id": "x", "type": "delegation", "target": "server" } });
        assert_eq!(read(&server), None);
        let said = json!({ "type": "turn.done", "turn": { "role": "user", "transcript": "hey" } });
        assert_eq!(read(&said), Some(Heard::Done { user: true, text: "hey".into() }));
        assert_eq!(read(&json!("not a message")), None);
    }
    #[test]
    fn promises_and_goodbyes_are_recognised() {
        for text in ["深圳今天的天气，我看一下。", "ちょっと調べますね", "Sure, let me check that", "好，我查一下"] {
            assert!(promises_action(text), "{text}");
        }
        for text in ["嗯，是啊。", "はい、聞こえてます。", "I do, quite a lot."] {
            assert!(!promises_action(text), "{text}");
        }
        assert!(goodbye("哦,知道了,拜拜") && goodbye("OK, bye!") && goodbye("bye"));
        assert!(!goodbye("check the build") && !goodbye("a bytecode byes"));
        assert!(!goodbye("Tell me about the goodbye song in my repo and what it does in this file please"));
    }
    #[test]
    fn an_echo_is_recognised_without_marks() {
        assert_eq!(heard_as("東京都です。"), heard_as("東京都 です"));
        assert_eq!(heard_as("えー、じゃあ今日はこの辺でね"), "えーじゃあ今日はこの辺でね");
        assert_eq!(heard_as("Ｗhich City？"), "whichcity");
    }
    #[test]
    fn a_call_starts_with_this_chat_s_last_words() {
        let typed = |text: &str| json!({ "role": "user", "content": [{ "type": "text", "text": text }], "source": { "kind": "user" } });
        let messages = [
            typed("The colour is blue. <system-reminder>secret</system-reminder>"),
            json!({ "role": "user", "content": [{ "type": "text", "text": "injected" }], "source": { "kind": "runtime" } }),
            json!({ "role": "tool", "content": [{ "type": "text", "text": "tool output" }] }),
            json!({ "role": "assistant", "content": [{ "type": "text", "text": "Noted." }] }),
        ];
        let saving = [note(&[line(true, "first"), line(false, "second")])];
        let text = background(&messages, &[], &saving);
        let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("{part} in {text}"));
        assert!(at("Voice: second") < at("You: first") && at("You: first") < at("Assistant: Noted."));
        assert!(at("Assistant: Noted.") < at("User: The colour is blue."));
        assert!(!text.contains("secret") && !text.contains("tool output") && !text.contains("injected"));
        assert_eq!(background(&[], &[], &[]), "");
    }
}
