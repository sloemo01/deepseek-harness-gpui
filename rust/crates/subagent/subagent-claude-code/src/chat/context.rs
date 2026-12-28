//! What fills the context of a conversation, as Claude Code counts it.

use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub used: u64,
    /// The size that `used` is measured against. Choosing a size for the
    /// automatic compaction lowers it.
    pub window: u64,
    pub rows: Vec<Row>,
    /// How many tokens start the automatic compaction, while that is on.
    pub compacts_at: Option<u64>,
    /// The size the person chose for the automatic compaction.
    pub chosen: Option<u64>,
    /// An environment variable sets the size, which no command can change.
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// Empty for a row that this Claude Code names without an id.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub tokens: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Used,
    /// Kept free for the compaction.
    Buffer,
    Free,
    /// Loaded only when Claude needs it, so it does not count.
    Deferred,
}

impl Context {
    /// Reads the answer to [`super::wire::context_usage`].
    pub fn read(answer: &Value) -> Option<Self> {
        let window = answer["rawMaxTokens"].as_u64().filter(|size| *size > 0)?;
        let rows = answer["categories"].as_array()?.iter().filter_map(row);
        let rows: Vec<Row> = rows.collect();
        let total = answer["totalTokens"].as_u64();
        let counted = rows.iter().filter(|row| row.kind == Kind::Used);
        let counted = counted.map(|row| row.tokens).sum();
        // The rows are estimates. Beyond the window only the total is right.
        let used = total.filter(|total| *total > window).unwrap_or(counted);
        let source = answer["autocompactSource"].as_str();
        let compacts = answer["isAutoCompactEnabled"].as_bool() == Some(true);
        Some(Self {
            used,
            window,
            rows,
            compacts_at: answer["autoCompactThreshold"].as_u64().filter(|_| compacts),
            chosen: (source == Some("settings")).then_some(window),
            fixed: source == Some("env"),
        })
    }
}

fn row(entry: &Value) -> Option<Row> {
    let kind = match entry["kind"].as_str()? {
        "used" => Kind::Used,
        "buffer" => Kind::Buffer,
        "free" => Kind::Free,
        "deferred" => Kind::Deferred,
        _ => return None,
    };
    Some(Row {
        id: entry["id"].as_str().unwrap_or_default().to_owned(),
        name: entry["name"].as_str()?.to_owned(),
        kind,
        tokens: entry["tokens"].as_u64()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn answer() -> Value {
        json!({
            "categories": [
                { "id": "system_prompt", "name": "System prompt", "kind": "used", "tokens": 2489 },
                { "id": "system_tools", "name": "System tools", "kind": "used", "tokens": 11534 },
                { "id": "system_tools_deferred", "name": "System tools (deferred)", "kind": "deferred", "tokens": 11337 },
                { "id": "autocompact_buffer", "name": "Autocompact buffer", "kind": "buffer", "tokens": 33000 },
                { "id": "free_space", "name": "Free space", "kind": "free", "tokens": 952977 },
            ],
            "totalTokens": 14023,
            "rawMaxTokens": 1_000_000,
            "isAutoCompactEnabled": true,
            "autoCompactThreshold": 967_000,
            "autocompactSource": "model-default",
        })
    }

    #[test]
    fn only_what_the_model_is_given_counts_as_used() {
        let context = Context::read(&answer()).unwrap();
        assert_eq!((context.used, context.window), (14_023, 1_000_000));
        assert_eq!(context.rows.len(), 5);
        assert_eq!(context.compacts_at, Some(967_000));
        assert_eq!((context.chosen, context.fixed), (None, false));
    }

    #[test]
    fn a_chosen_size_is_told_apart_from_a_fixed_one() {
        let mut answer = answer();
        answer["rawMaxTokens"] = json!(500_000);
        answer["autocompactSource"] = json!("settings");
        let context = Context::read(&answer).unwrap();
        assert_eq!((context.chosen, context.fixed), (Some(500_000), false));
        answer["autocompactSource"] = json!("env");
        let context = Context::read(&answer).unwrap();
        assert_eq!((context.chosen, context.fixed), (None, true));
    }

    #[test]
    fn an_overfull_context_shows_its_whole_size() {
        let mut answer = answer();
        answer["totalTokens"] = json!(1_100_000);
        assert_eq!(Context::read(&answer).unwrap().used, 1_100_000);
    }

    #[test]
    fn a_compaction_that_is_off_has_no_point() {
        let mut answer = answer();
        answer["isAutoCompactEnabled"] = json!(false);
        assert_eq!(Context::read(&answer).unwrap().compacts_at, None);
        assert_eq!(Context::read(&json!({})), None);
    }
}
