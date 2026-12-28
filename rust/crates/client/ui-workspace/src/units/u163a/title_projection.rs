//! Session-title projection composition consumed by the workspace backend adapter.
//!
//! These units are the exact projection half of the oracle's
//! `packages/session/session-title/src/index.ts`: the client-visible `title`
//! value and the host-only `titleInput` aggregate. The session-title crate owns
//! generation and durable acceptance; this module only adapts its event fold
//! onto the central projection registry so list rows can receive the committed
//! title through the normal baseline/list/control-stream channels.

use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_projection::units::u038a::{
    ProjectionDefinition, ProjectionEvent, ProjectionWire,
};
use dsh_session_session_title::units::u037c::normalize_session_title;

fn text_content(content: Option<&Value>) -> String {
    content
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn eligible_user_message(event: &ProjectionEvent) -> Option<Value> {
    if event.kind != "user/message" {
        return None;
    }
    if event
        .data
        .get("source")
        .and_then(|source| source.get("kind"))
        .and_then(Value::as_str)
        != Some("user")
    {
        return None;
    }
    let text = text_content(event.data.get("content"));
    if normalize_session_title(&text, usize::MAX).is_empty() {
        return None;
    }
    Some(json!({ "seq": event.seq, "text": text }))
}

/// The client-visible `title` projection: latest `session/title` text wins,
/// with `null` before the first accepted title. Wire summaries include it so
/// cold list rows surface titles without opening history.
pub fn title_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: "title".to_owned(),
        init: Box::new(|_, _| Value::Null),
        apply: Box::new(|state, event| {
            if event.kind != "session/title" {
                return state.clone();
            }
            event
                .data
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.is_empty())
                .map(|title| Value::String(title.to_owned()))
                .unwrap_or_else(|| state.clone())
        }),
        wire: Some(ProjectionWire {
            view: Box::new(|state| state.clone()),
            summary: true,
        }),
        state_version: 1,
    }
}

/// The host-only `titleInput` projection (`stateVersion` 3): first eligible
/// human message, total eligible count, and newest eligible seq. Generation
/// scans the full log for provider input; this aggregate is the O(1) scheduling
/// input exactly as in the oracle.
pub fn title_input_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: "titleInput".to_owned(),
        init: Box::new(|_, _| json!({ "first": null, "count": 0, "lastSeq": null })),
        apply: Box::new(|state, event| {
            let Some(message) = eligible_user_message(event) else {
                return state.clone();
            };
            let count = state.get("count").and_then(Value::as_u64).unwrap_or(0) + 1;
            let first = state
                .get("first")
                .cloned()
                .filter(|first| !first.is_null())
                .unwrap_or_else(|| message.clone());
            json!({
                "first": first,
                "count": count,
                "lastSeq": message.get("seq").cloned().unwrap_or(Value::Null),
            })
        }),
        wire: None,
        state_version: 3,
    }
}

/// Registerable projection units in oracle registration order.
pub fn session_title_projection_definitions() -> [ProjectionDefinition; 2] {
    [
        title_projection_definition(),
        title_input_projection_definition(),
    ]
}

/// Resolve the durable title projected with a controller row. The controller
/// normally hoists the same value into `row.title`; reading the projection
/// value here as a fallback keeps workspace presentation bound to the generic
/// `title` key even when a list hint reaches this adapter before the hoisted
/// row has been rebuilt.
pub fn projected_or_row_title(
    row_title: Option<&String>,
    projection_values: Option<&std::collections::BTreeMap<String, Value>>,
) -> Option<String> {
    row_title
        .filter(|title| !title.is_empty())
        .cloned()
        .or_else(|| {
            projection_values
                .and_then(|values| values.get("title"))
                .and_then(Value::as_str)
                .filter(|title| !title.is_empty())
                .map(str::to_owned)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_session_session_projection::units::u038a::ProjectionEvent;
    use std::collections::BTreeMap;

    fn event(kind: &str, seq: u64, data: Value) -> ProjectionEvent {
        ProjectionEvent {
            kind: kind.to_owned(),
            seq,
            time: 0,
            data: data.into(),
            surface_op: None,
        }
    }

    #[test]
    fn title_projection_is_latest_wins_and_client_visible() {
        let unit = title_projection_definition();
        assert_eq!(unit.key, "title");
        assert_eq!(unit.state_version, 1);
        assert!(unit.wire.as_ref().is_some_and(|wire| wire.summary));
        let mut state = (unit.init)(&Value::Null, 0);
        assert_eq!(state, Value::Null);
        state = (unit.apply)(
            &state,
            &event(
                "session/title",
                4,
                json!({"title":"Science Fiction Deep Sea Story","messageSeqs":[2],"source":{"kind":"provider","provider":"session-title-first-prompt-llm"}}),
            ),
        );
        assert_eq!(state, json!("Science Fiction Deep Sea Story"));
        state = (unit.apply)(
            &state,
            &event(
                "session/title",
                7,
                json!({"title":"Renamed","messageSeqs":[],"source":{"kind":"user"}}),
            ),
        );
        assert_eq!(state, json!("Renamed"));
        state = (unit.apply)(&state, &event("user/message", 8, json!({})));
        assert_eq!(state, json!("Renamed"));
    }

    #[test]
    fn title_input_counts_only_nonempty_human_text() {
        let unit = title_input_projection_definition();
        assert_eq!(unit.key, "titleInput");
        assert_eq!(unit.state_version, 3);
        assert!(unit.wire.is_none());
        let mut state = (unit.init)(&Value::Null, 0);
        state = (unit.apply)(
            &state,
            &event(
                "user/message",
                2,
                json!({"source":{"kind":"user"},"content":[{"type":"text","text":"write a deep sea story"},{"type":"image"},{"type":"text","text":"with a submarine"}]}),
            ),
        );
        assert_eq!(
            state,
            json!({"first":{"seq":2,"text":"write a deep sea story\nwith a submarine"},"count":1,"lastSeq":2})
        );
        state = (unit.apply)(
            &state,
            &event(
                "user/message",
                3,
                json!({"source":{"kind":"workflow"},"content":[{"type":"text","text":"not human"}]}),
            ),
        );
        assert_eq!(state["count"], json!(1));
        state = (unit.apply)(
            &state,
            &event(
                "user/message",
                4,
                json!({"source":{"kind":"user"},"content":[{"type":"text","text":"   \n\t  "}]}),
            ),
        );
        assert_eq!(state["count"], json!(1));
        state = (unit.apply)(
            &state,
            &event(
                "user/message",
                5,
                json!({"source":{"kind":"user"},"content":[{"type":"text","text":"second"}]}),
            ),
        );
        assert_eq!(state["count"], json!(2));
        assert_eq!(state["first"]["seq"], json!(2));
        assert_eq!(state["lastSeq"], json!(5));
    }

    #[test]
    fn row_title_wins_then_projection_title_then_absent() {
        let mut values = BTreeMap::new();
        values.insert("title".to_owned(), json!("Generated title"));
        assert_eq!(
            projected_or_row_title(Some(&"Durable title".to_owned()), Some(&values)),
            Some("Durable title".to_owned())
        );
        assert_eq!(
            projected_or_row_title(None, Some(&values)),
            Some("Generated title".to_owned())
        );
        assert_eq!(projected_or_row_title(None, None), None);
    }
}
