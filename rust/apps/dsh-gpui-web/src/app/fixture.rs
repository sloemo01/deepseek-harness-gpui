//! Transcript fixture for visual checks: `/gpui/?fixture=transcript` feeds a
//! canned Session snapshot (inherited-history marker, nested PTC sub-calls,
//! presented files, usage, and a trigger-started turn) and a long-titled
//! sidebar session through the same projection and rendering paths as live
//! Host events.

use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Hero;
use super::sessions::SessionSummary;

const SESSION_ID: &str = "fixture-session";
const LONG_TITLE: &str = "Investigate why the quarterly revenue report pipeline silently drops \
    rows whose currency code is lower case after the nightly import";

/// Whether the page URL asks for the transcript fixture.
pub(super) fn requested() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|search| search == "?fixture=transcript")
}

fn event(seq: i64, time: i64, kind: &str, data: Value) -> Value {
    json!({"type": "event", "seq": seq, "time": time, "event": {
        "type": kind, "seq": seq, "time": time, "data": data}})
}

fn snapshot(now: i64) -> Value {
    let t = |offset: i64| now - 120_000 + offset * 1_000;
    let markdown = format!(
        r#"The report is ready in `report.pdf`.

```javascript
// Sample code
const greet = (name) => `Hello, ${{name}}!`;
console.log(greet("world"));
const long = "{}";
const after = 42;
```

```python
def greet(name):
    return f"Hello, {{name}}!"
print(greet("world"))
```"#,
        "a".repeat(1000)
    );
    let source = json!({"provider": "deepseek", "model": "deepseek-v4-flash"});
    let usage = |input: u64, output: u64, read: u64| {
        json!({"inputTokens": input, "outputTokens": output, "cacheReadTokens": read,
               "cacheWriteTokens": 0, "reasoningTokens": 40,
               "totalTokens": input + output + read})
    };
    let records = vec![
        event(1, t(0), "session/end-seed", json!({"inherited": true})),
        event(2, t(1), "user/message", json!({
            "content": [{"type": "text", "text": "Collect the quarterly files and present the report."}],
            "source": {"kind": "user"}})),
        event(3, t(2), "turn/start", json!({"turn": 1})),
        event(4, t(3), "assistant/message", json!({
            "turn": 1, "step": 1,
            "message": {"source": source, "content": [
                {"type": "reasoning", "text": "List the files, read the notes, then present the report."},
                {"type": "tool-call", "id": "call-run", "name": "run_code",
                 "arguments": "{\"description\":\"Collect quarterly files\"}"}]},
            "usage": usage(1200, 300, 800)})),
        event(5, t(4), "tool/ptc-dispatch-start", json!({
            "parentCallId": "call-run", "subCallId": "sub-1", "name": "read",
            "arguments": {"path": "/work/notes.md"}})),
        event(6, t(5), "tool/ptc-dispatch", json!({
            "parentCallId": "call-run", "subCallId": "sub-1", "name": "read",
            "arguments": {"path": "/work/notes.md"},
            "content": [{"type": "text", "text": "Revenue notes"}], "isError": false})),
        event(7, t(6), "tool/ptc-dispatch", json!({
            "parentCallId": "call-run", "subCallId": "sub-2", "name": "bash",
            "arguments": {"command": "ls /work/missing"},
            "content": [{"type": "text", "text": "No such directory"}], "isError": true})),
        event(8, t(7), "tool/result", json!({"message": {
            "toolCallId": "call-run", "content": [{"type": "text", "text": "done"}]}})),
        event(9, t(8), "deliverables/presented", json!({
            "turn": 1, "callId": "call-present", "files": [
                {"path": "/work/report.pdf", "description": "Quarterly revenue report"},
                {"path": "/work/data.csv"},
                {"path": "/work/src/main.rs", "description": "Entry point (rust)"},
                {"path": "/work/deck.pptx"}, {"path": "/work/logo.png"}]})),
        event(10, t(9), "assistant/message", json!({
            "turn": 1, "step": 2,
            "message": {"source": source, "content": [
                {"type": "text", "text": markdown}]},
            "usage": usage(900, 120, 1100)})),
        event(11, t(10), "turn/end", json!({"turn": 1, "reason": {"kind": "completed"}})),
        event(12, t(20), "turn/start", json!({"turn": 2})),
        event(13, t(21), "user/message", json!({
            "content": [{"type": "text", "text": "Subagent run finished.\n\nResult: 3 files checked."}],
            "source": {"kind": "subagent-settled", "stopReason": "completed"}})),
        event(14, t(22), "assistant/message", json!({
            "turn": 2, "step": 1,
            "message": {"source": source, "content": [
                {"type": "text", "text": "The subagent confirmed all three files."}]},
            "usage": usage(500, 60, 300)})),
        event(15, t(24), "turn/end", json!({"turn": 2, "reason": {"kind": "completed"}})),
    ];
    json!({"type": "snapshot", "cursor": 15, "hasMore": false,
           "records": records, "projections": {}})
}

/// Sidebar row of the fixture session with an over-long title.
pub(super) fn session_summary(cwd: Option<String>) -> SessionSummary {
    serde_json::from_value(json!({
        "sessionId": SESSION_ID,
        "cwd": cwd,
        "updatedAt": crate::platform::date_now() as i64,
        "projections": {"values": {"title": LONG_TITLE}},
    }))
    .expect("fixture session summary")
}

impl Hero {
    /// Install the fixture session, its transcript, and its sidebar row.
    pub(super) fn load_fixture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.workspaces.first().map(|workspace| workspace.path.clone());
        self.sessions.items.push(session_summary(cwd));
        self.turn.session = Some(SESSION_ID.into());
        self.turn.expanded.insert("seq:2:0".to_owned());
        self.turn.expanded.insert("seq:2:0:steps:0".to_owned());
        self.turn.expanded.insert("turn:2".to_owned());
        self.turn.expanded.insert("turn:2:trigger".to_owned());
        self.receive_session(snapshot(crate::platform::date_now() as i64), window, cx);
        self.publish_sessions(window, cx);
    }
}
