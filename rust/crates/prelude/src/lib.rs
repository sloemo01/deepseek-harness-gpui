//! Shared dependency prelude for migration crates.
//!
//! The scaffold centralizes common asynchronous, serialization, error, and
//! time dependencies so independently owned migration units do not need to
//! edit shared workspace files while the first Rust implementation is landing.

pub use anyhow;
pub use async_trait::async_trait;
pub use bytes;
pub use chrono;
pub use futures;
pub use serde;
pub use serde_json;
pub use thiserror;
pub use tokio;
pub use tracing;
pub use uuid;
pub use yaml_rust2;

pub mod shared;

/// `json` as text that a Node script reads as one line. Node's `readline` also
/// ends a line at U+2028 and U+2029, which JSON allows inside its strings.
pub fn node_line(json: String) -> String {
    if !json.contains('\u{2028}') && !json.contains('\u{2029}') {
        return json;
    }
    json.replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_node_line_holds_no_separator_and_means_the_same() {
        let value = serde_json::json!({ "a\u{2029}": "one\u{2028}two\u{2029}\\\u{2028}é" });
        let line = super::node_line(value.to_string());
        assert!(!line.contains(['\u{2028}', '\u{2029}']));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&line).unwrap(), value);
    }
}
