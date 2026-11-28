//! Durable diagnostic tracing for the live model tool-call chain.
//!
//! The legacy-tooling live proof (`nvidia_nim_legacy_write_tool_turn_writes_durable_tool_events`)
//! spans four links that no single durable event stream captures: the tool
//! payload advertised in the model request, the raw model stream events, the
//! dispatch decisions of the canonical tool pipeline, and the mirrored
//! execution inside the JS worker. When `DSH_TOOL_TRACE_LOG` names a file,
//! every link appends one JSON object per line so a failed live run preserves
//! exactly which link broke. The sink is append-only and never redacts or
//! truncates tool arguments; it is a test diagnostic and stays silent unless
//! the environment variable is set.

use std::sync::Mutex;

use dsh_prelude::serde_json::{Value, json};

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Append one trace event when `DSH_TOOL_TRACE_LOG` is set; a no-op otherwise.
pub fn tool_chain_trace(event: &str, facts: Value) {
    let Ok(path) = std::env::var("DSH_TOOL_TRACE_LOG") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let line = json!({
        "event": event,
        "ts": millis,
        "facts": facts,
    });
    let _guard = WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write as _;
        let _ = writeln!(file, "{line}");
    }
}
