//! How much of its plan the signed-in account has used, as Claude Code last
//! told it.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use dsh_subagent_subagent_claude_code::chat::usage::Window;
use serde_json::{Value, json};
use tokio::sync::Mutex;

/// Settings asks each time it is opened, and Claude Code starts for the answer.
const KNOWN_FOR: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct PlanUsage(Mutex<Option<Reading>>);

struct Reading {
    asked: Instant,
    /// The same moment as seconds since 1970.
    at: i64,
    /// `None` for an account without limits.
    windows: Option<Vec<Window>>,
}

impl PlanUsage {
    /// The last reading, or a new one from `ask` when it is old or `fresh` is
    /// wanted. A reading that fails leaves the last one, and says so.
    pub async fn read(
        &self,
        fresh: bool,
        ask: impl Future<Output = Result<Option<Vec<Window>>, String>>,
    ) -> Value {
        // Held while Claude Code answers, so that a second window waits for it.
        let mut last = self.0.lock().await;
        let known = last
            .as_ref()
            .is_some_and(|reading| !fresh && reading.asked.elapsed() < KNOWN_FOR);
        let mut failed = false;
        if !known {
            match ask.await {
                Ok(windows) => {
                    *last = Some(Reading {
                        asked: Instant::now(),
                        at: chrono::Utc::now().timestamp(),
                        windows,
                    });
                }
                Err(error) => {
                    tracing::warn!("the usage of the Claude plan is not known: {error}");
                    failed = true;
                }
            }
        }
        let last = last.as_ref();
        json!({
            "at": last.map(|reading| reading.at),
            "windows": last.and_then(|reading| reading.windows.as_ref()),
            "failed": failed,
        })
    }

    /// Another account may be signed in.
    pub async fn forget(&self) {
        *self.0.lock().await = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_subagent_subagent_claude_code::chat::usage::Kind;

    async fn told(used: f64) -> Result<Option<Vec<Window>>, String> {
        Ok(Some(vec![Window {
            kind: Kind::Session,
            model: None,
            used,
            resets_at: None,
        }]))
    }

    async fn unasked() -> Result<Option<Vec<Window>>, String> {
        panic!("Claude Code was asked again")
    }

    #[tokio::test]
    async fn claude_code_is_asked_again_only_for_a_fresh_reading() {
        let usage = PlanUsage::default();
        let first = usage.read(false, told(10.)).await;
        assert_eq!(
            first["windows"],
            json!([{ "kind": "session", "model": null, "used": 10.0, "resetsAt": null }])
        );
        assert_eq!(usage.read(false, unasked()).await, first);
        let second = usage.read(true, told(20.)).await;
        assert_eq!(second["windows"][0]["used"], 20.);
        usage.forget().await;
        let other = usage.read(false, told(30.)).await;
        assert_eq!(other["windows"][0]["used"], 30.);
    }

    #[tokio::test]
    async fn a_failed_reading_leaves_the_last_one() {
        let usage = PlanUsage::default();
        let failing = async || Err("no answer".to_owned());
        let none = usage.read(false, failing()).await;
        assert_eq!(none, json!({ "at": null, "windows": null, "failed": true }));
        let known = usage.read(false, told(10.)).await;
        let after = usage.read(true, failing()).await;
        assert_eq!(after["failed"], true);
        assert_eq!(
            (&after["at"], &after["windows"]),
            (&known["at"], &known["windows"])
        );
    }

    #[tokio::test]
    async fn an_account_without_limits_is_no_failure() {
        let answer = PlanUsage::default().read(false, async { Ok(None) }).await;
        assert_eq!(
            (&answer["windows"], &answer["failed"]),
            (&Value::Null, &json!(false))
        );
        assert!(answer["at"].is_i64());
    }
}
