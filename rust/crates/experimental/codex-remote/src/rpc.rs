//! What can go wrong in a phone request, and what is written down about one.
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL: i64 = -32603;
pub const REFUSED: i64 = -32600;
pub const CANCELLED: i64 = -32800;

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// An answer meant for the phone as it is.
    Rpc { code: i64, message: String },
    /// A failure of DSH itself, whose text may name local files.
    Host { code: String, message: String },
}
impl Fault {
    pub fn rpc(code: i64, message: impl Into<String>) -> Self {
        Self::Rpc { code, message: message.into() }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::rpc(INVALID_PARAMS, message)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::rpc(INTERNAL, message)
    }
    pub fn cancelled() -> Self {
        Self::rpc(CANCELLED, "Request cancelled")
    }
    pub fn host(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Host { code: code.into(), message: message.into() }
    }
    pub fn no_thread(id: &str) -> Self {
        Self::invalid(format!("Thread not found: {}", clip(id, 80)))
    }
    pub fn message(&self) -> &str {
        match self {
            Self::Rpc { message, .. } | Self::Host { message, .. } => message,
        }
    }
    pub fn code(&self) -> Value {
        match self {
            Self::Rpc { code, .. } => json!(code),
            Self::Host { code, .. } => json!(code),
        }
    }
    /// The error object the phone receives. A DSH failure keeps its code and,
    /// where its text names no path or token, the text.
    pub fn answer(&self) -> Value {
        match self {
            Self::Rpc { code, message } => json!({ "code": code, "message": message }),
            Self::Host { code, message } => match domain(code, message) {
                Some(message) => json!({ "code": INVALID_PARAMS, "message": message }),
                None => json!({ "code": INTERNAL, "message": "Request failed" }),
            },
        }
    }
}

fn domain(code: &str, message: &str) -> Option<String> {
    let (area, name) = code.split_once('/')?;
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !matches!(area, "session" | "model" | "provider") || name.is_empty() || !name.chars().all(plain) {
        return None;
    }
    let text = message.split(['\r', '\n', '\t']).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let text = text.trim();
    Some(if text.is_empty() || private(text) { code.into() } else { format!("{code}: {}", clip(text, 220)) })
}

fn private(text: &str) -> bool {
    let drive = text.as_bytes().windows(3).any(|part| part[0].is_ascii_alphabetic() && &part[1..] == b":\\");
    let folder = ["/Users/", "/home/", "/etc/", "/var/", "/tmp/", "/proc/"].iter().any(|path| text.contains(path));
    let bearer = text
        .match_indices("Bearer")
        .any(|(at, word)| {
            let rest = &text[at + word.len()..];
            rest.starts_with(char::is_whitespace) && !rest.trim_start().is_empty()
        });
    let token = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .any(|word| {
            word.find("eyJ").is_some_and(|at| {
                let mut parts = word[at + 3..].split('.');
                parts.next().is_some_and(|head| !head.is_empty()) && parts.next().is_some_and(|body| !body.is_empty())
            })
        });
    drive || folder || bearer || token
}

/// The first `units` UTF-16 units of `text`, the way the phone protocol counts.
pub fn clip(text: &str, units: usize) -> &str {
    let mut left = units;
    for (at, c) in text.char_indices() {
        let Some(rest) = left.checked_sub(c.len_utf16()) else { return &text[..at] };
        left = rest;
    }
    text
}

pub fn digest(value: impl AsRef<[u8]>) -> String {
    Sha256::digest(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

const IDS: &[&str] = &["requestId", "clientId", "threadId", "turnId", "itemId", "attachmentId"];
const FIELDS: &[&str] = &[
    "method", "status", "type", "code", "ms", "bytes", "items", "turns", "images", "segments", "sequence", "chunks",
    "hasClientId", "matched", "pending", "event", "error", "direction", "cursorDirection", "requestedView", "cursorView",
    "cursorThreadMatches", "cursorTurnScoped", "requestedTurnScoped", "cursorTurnMatches",
];

/// The part of `details` that may be written down: ids only as a short hash,
/// and never a request body, a result, a URL or a picture.
fn safe(details: Value) -> Value {
    let Value::Object(details) = details else { return json!({}) };
    let mut fields = Map::new();
    for (name, value) in details {
        if IDS.contains(&name.as_str()) {
            let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            if !value.is_null() {
                fields.insert(name, json!(digest(text)[..12]));
            }
        } else if FIELDS.contains(&name.as_str()) && (value.is_string() || value.is_number() || value.is_boolean()) {
            fields.insert(name, value);
        }
    }
    Value::Object(fields)
}
pub fn log(event: &str, details: Value) {
    tracing::debug!(target: "codex_remote", "{event} {}", safe(details));
}
pub fn warn(event: &str, details: Value) {
    tracing::warn!(target: "codex_remote", "{event} {}", safe(details));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dsh_failure_reaches_the_phone_without_paths_or_tokens() {
        let answer = |code: &str, message: &str| Fault::host(code, message).answer();
        assert_eq!(
            answer("session/model-unavailable", "Model\n gone"),
            json!({"code": -32602, "message": "session/model-unavailable: Model  gone"})
        );
        for text in ["", "open /Users/me/x", "C:\\x", "Bearer abc", "eyJabc.def"] {
            assert_eq!(answer("session/internal", text)["message"], "session/internal", "{text}");
        }
        assert_eq!(answer("ENOENT", "x"), json!({"code": -32603, "message": "Request failed"}));
        assert_eq!(answer("session/Bad", "x")["message"], "Request failed");
        assert_eq!(Fault::no_thread("t").answer(), json!({"code": -32602, "message": "Thread not found: t"}));
    }
    #[test]
    fn logged_details_hold_no_ids_and_no_content() {
        let value = safe(json!({"threadId": "t", "method": "x", "text": "private", "items": [1], "ms": 3, "clientId": null}));
        assert_eq!(value, json!({"threadId": digest("t")[..12], "method": "x", "ms": 3}));
    }
    #[test]
    fn clipping_counts_utf16_units() {
        assert_eq!(clip("a😀b", 2), "a");
        assert_eq!(clip("a😀b", 3), "a😀");
        assert_eq!(clip("ab", 9), "ab");
    }
}
