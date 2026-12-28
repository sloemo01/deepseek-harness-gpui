//! The searchable text of a chat's events.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::text::clean;

/// UTF-8 bytes kept of one text.
const TEXT_BYTES: usize = 1 << 20;

/// The part of a chat a text belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Field {
    Title,
    Prompt,
    Response,
    Thinking,
    ToolCall,
    /// Accepted in a request and never found: results are not kept.
    ToolResult,
}

impl Field {
    pub const ALL: [Self; 6] = [
        Self::Title,
        Self::Prompt,
        Self::Response,
        Self::Thinking,
        Self::ToolCall,
        Self::ToolResult,
    ];

    /// The fields a search covers when it names none.
    pub const DEFAULT: [Self; 5] = [
        Self::Title,
        Self::Prompt,
        Self::Response,
        Self::Thinking,
        Self::ToolCall,
    ];

    /// How much a match in this field counts.
    pub fn weight(self) -> f64 {
        match self {
            Self::Title => 4.0,
            Self::Prompt => 3.0,
            Self::Response => 2.0,
            Self::ToolCall => 1.5,
            Self::Thinking => 1.0,
            Self::ToolResult => 0.5,
        }
    }
}

/// One searchable text of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passage<'a> {
    pub field: Field,
    pub seq: u64,
    pub time: i64,
    pub text: &'a str,
}

/// All searchable text of a chat, packed into one buffer in log order: field,
/// sequence number, time and length, then the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatText {
    bytes: Vec<u8>,
}

const HEAD: usize = 1 + 8 + 8 + 4;

impl ChatText {
    /// Take a buffer written by [`Self::bytes`]; `None` when it is damaged.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let (_, after) = split(rest)?;
            rest = after;
        }
        Some(Self { bytes })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn passages(&self) -> impl Iterator<Item = Passage<'_>> {
        let mut rest = self.bytes.as_slice();
        std::iter::from_fn(move || {
            let (passage, after) = split(rest)?;
            rest = after;
            Some(passage)
        })
    }

    /// Add the searchable text of one event.
    pub fn add(&mut self, kind: &str, seq: u64, time: i64, data: &Value) {
        let text = |value: Option<&Value>| {
            value
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        match kind {
            "session/title" => self.push(Field::Title, seq, time, &text(data.get("title"))),
            // Text the harness adds for the model is no prompt.
            "user/message"
                if data.pointer("/source/kind").and_then(Value::as_str) == Some("user") =>
            {
                self.push(
                    Field::Prompt,
                    seq,
                    time,
                    &blocks(data.get("content"), "text"),
                );
            }
            "assistant/message" => {
                let content = data.pointer("/message/content");
                self.push(Field::Response, seq, time, &blocks(content, "text"));
                self.push(Field::Thinking, seq, time, &blocks(content, "reasoning"));
            }
            "tool/call" => {
                let call = [text(data.get("name")), text(data.get("arguments"))].join("\n");
                self.push(Field::ToolCall, seq, time, &call);
            }
            _ => {}
        }
    }

    fn push(&mut self, field: Field, seq: u64, time: i64, text: &str) {
        let text = clean(&text[..text.floor_char_boundary(TEXT_BYTES)]);
        if text.is_empty() {
            return;
        }
        self.bytes.push(field as u8);
        self.bytes.extend_from_slice(&seq.to_le_bytes());
        self.bytes.extend_from_slice(&time.to_le_bytes());
        self.bytes
            .extend_from_slice(&(text.len() as u32).to_le_bytes());
        self.bytes.extend_from_slice(text.as_bytes());
    }
}

fn split(bytes: &[u8]) -> Option<(Passage<'_>, &[u8])> {
    let (head, rest) = bytes.split_at_checked(HEAD)?;
    let field = *Field::ALL.get(head[0] as usize)?;
    let seq = u64::from_le_bytes(head[1..9].try_into().ok()?);
    let time = i64::from_le_bytes(head[9..17].try_into().ok()?);
    let length = u32::from_le_bytes(head[17..21].try_into().ok()?);
    let (text, rest) = rest.split_at_checked(length as usize)?;
    Some((
        Passage {
            field,
            seq,
            time,
            text: std::str::from_utf8(text).ok()?,
        },
        rest,
    ))
}

fn blocks(content: Option<&Value>, kind: &str) -> String {
    let texts: Vec<&str> = content
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some(kind))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    texts.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(kind: &str, data: Value) -> Vec<(Field, String)> {
        let mut chat = ChatText::default();
        chat.add(kind, 7, 9, &data);
        chat.passages()
            .map(|passage| (passage.field, passage.text.to_owned()))
            .collect()
    }

    #[test]
    fn each_event_gives_its_own_fields() {
        assert_eq!(
            of("session/title", json!({ "title": " A  title " })),
            [(Field::Title, "A title".into())]
        );
        assert_eq!(
            of(
                "assistant/message",
                json!({ "message": { "content": [
                { "type": "reasoning", "text": "hm" }, { "type": "text", "text": "yes" }, { "type": "text", "text": "and" },
            ] } })
            ),
            [
                (Field::Response, "yes and".into()),
                (Field::Thinking, "hm".into())
            ],
        );
        assert_eq!(
            of(
                "tool/call",
                json!({ "name": "shell", "arguments": "{\"command\":\"ls\"}" })
            ),
            [(Field::ToolCall, "shell {\"command\":\"ls\"}".into())],
        );
        assert_eq!(of("step/start", json!({ "title": "no" })), []);
    }

    #[test]
    fn only_what_the_person_sent_is_a_prompt() {
        let message = |kind: &str| json!({ "source": { "kind": kind }, "content": [{ "type": "text", "text": "hi" }] });
        assert_eq!(
            of("user/message", message("user")),
            [(Field::Prompt, "hi".into())]
        );
        assert_eq!(of("user/message", message("harness")), []);
    }

    #[test]
    fn a_long_text_is_cut_between_characters() {
        let long = "é".repeat(TEXT_BYTES);
        assert_eq!(
            of("session/title", json!({ "title": long }))[0].1.len(),
            TEXT_BYTES
        );
        let odd = format!("a{}", "é".repeat(TEXT_BYTES));
        assert_eq!(
            of("session/title", json!({ "title": odd }))[0].1.len(),
            TEXT_BYTES - 1
        );
    }

    #[test]
    fn the_buffer_survives_a_round_trip_and_damage_is_noticed() {
        let mut chat = ChatText::default();
        chat.add("session/title", 1, -5, &json!({ "title": "über" }));
        chat.add("session/title", 2, 6, &json!({ "title": "zwei" }));
        let read = ChatText::from_bytes(chat.bytes().to_vec()).expect("whole");
        assert_eq!(read, chat);
        assert_eq!(
            read.passages()
                .map(|passage| (passage.seq, passage.time))
                .collect::<Vec<_>>(),
            [(1, -5), (2, 6)]
        );
        let short = chat.bytes()[..chat.bytes().len() - 1].to_vec();
        assert_eq!(ChatText::from_bytes(short), None);
    }
}
