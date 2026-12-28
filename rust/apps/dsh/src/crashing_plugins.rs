//! Plugins whose uncaught errors ended the process all plugins share. One that
//! does so again and again is left out, so that the others keep running. This
//! is kept for one run of the app only; nothing is written to the profile.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use dsh_vendor_loader::units::u101b::activation::LoaderService;
use serde_json::Value;

/// The error that leaves a plugin out, counted within [`WINDOW`].
const TRIES: usize = 3;
const WINDOW: Duration = Duration::from_secs(60 * 60);
/// An error the plugin handled itself ends nothing: a report older than this
/// says nothing about an exit.
const REPORT_AGE: Duration = Duration::from_secs(5);

/// What an exit means for the plugin whose error caused it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Crash {
    /// Started again, as the others are.
    Again { row: String, message: String },
    /// Left out from now on.
    LeftOut { row: String },
}

#[derive(Debug, Default)]
pub struct CrashingPlugins(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    report: Option<(String, String, Instant)>,
    crashes: HashMap<String, Vec<Instant>>,
    /// Row id to the message shown for it.
    left_out: BTreeMap<String, String>,
}

impl CrashingPlugins {
    /// The worker's report of an uncaught error, which comes before its exit.
    pub(crate) fn report(&self, notify: &Value, now: Instant) {
        if notify["event"] != "worker/uncaught" {
            return;
        }
        let fact = &notify["args"][0];
        if let (Some(row), Some(message)) = (fact["row"].as_str(), fact["message"].as_str()) {
            self.0.lock().expect("crashing plugins poisoned").report = Some((row.into(), message.into(), now));
        }
    }

    /// The worker ended; `ran` says whether a row of the profile ran in it.
    /// `None` when no plugin is known to have caused it.
    pub(crate) fn exited(&self, ran: impl Fn(&str) -> bool, now: Instant) -> Option<Crash> {
        let (row, message) = self.blamed(now).filter(|(row, _)| ran(row))?;
        Some(self.crashed(row, message, now))
    }

    /// The row whose error ended the worker just now, with that error.
    pub(crate) fn blamed(&self, now: Instant) -> Option<(String, String)> {
        let report = self.0.lock().expect("crashing plugins poisoned").report.take();
        report.filter(|(_, _, at)| now.duration_since(*at) < REPORT_AGE).map(|(row, message, _)| (row, message))
    }

    pub(crate) fn crashed(&self, row: String, message: String, now: Instant) -> Crash {
        let mut state = self.0.lock().expect("crashing plugins poisoned");
        let crashes = state.crashes.entry(row.clone()).or_default();
        crashes.retain(|at| now.duration_since(*at) < WINDOW);
        crashes.push(now);
        if crashes.len() < TRIES {
            return Crash::Again {
                message: format!("An uncaught error stopped this plugin; it is being started again: {message}"),
                row,
            };
        }
        state.left_out.insert(
            row.clone(),
            format!(
                "An uncaught error in this plugin stopped all plugins {TRIES} times. It stays stopped; the others run. \
                 To try it again, turn it off and on. Last error: {message}"
            ),
        );
        Crash::LeftOut { row }
    }

    /// Keep the left out rows from being mounted. A row the user turned off or
    /// removed starts afresh when it returns.
    pub(crate) fn hold_back(&self, entries: &mut [Value]) {
        fn visit(rows: &mut [Value], on: &mut Vec<String>, left_out: &BTreeMap<String, String>) {
            for row in rows {
                let id = row["id"].as_str().map(str::to_owned);
                if row["group"] == true {
                    if row["disabled"] != true
                        && let Some(children) = row.get_mut("config").and_then(Value::as_array_mut)
                    {
                        visit(children, on, left_out);
                    }
                } else if let Some(id) = id.filter(|_| row["disabled"] != true) {
                    if left_out.contains_key(&id) {
                        row["disabled"] = true.into();
                    }
                    on.push(id);
                }
            }
        }
        let mut state = self.0.lock().expect("crashing plugins poisoned");
        let mut on = Vec::new();
        visit(entries, &mut on, &state.left_out);
        state.left_out.retain(|id, _| on.contains(id));
        state.crashes.retain(|id, _| on.contains(id));
    }

    /// Show the left out rows as failed, not as turned off. Follows every
    /// recomposition, which lists them as disabled.
    pub(crate) fn mark(&self, loader: &LoaderService) {
        for (id, message) in &self.0.lock().expect("crashing plugins poisoned").left_out {
            loader.mark_failure(id, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uncaught(row: &str) -> Value {
        json!({"event": "worker/uncaught", "args": [{"row": row, "message": "boom"}]})
    }

    #[test]
    fn a_plugin_that_ends_the_worker_again_and_again_is_left_out() {
        let plugins = CrashingPlugins::default();
        let ran = |row: &str| ["bad", "good"].contains(&row);
        let start = Instant::now();
        let crash = |row: &str, minutes: u64| {
            let now = start + Duration::from_secs(60 * minutes);
            plugins.report(&uncaught(row), now);
            plugins.exited(ran, now)
        };
        let profile = || vec![json!({"id": "good"}), json!({"id": "all", "group": true, "config": [{"id": "bad"}]})];
        assert!(matches!(crash("bad", 0), Some(Crash::Again { row, .. }) if row == "bad"));
        assert!(matches!(crash("bad", 1), Some(Crash::Again { .. })));
        let mut entries = profile();
        plugins.hold_back(&mut entries);
        assert_eq!(entries, profile(), "still tried");
        assert_eq!(crash("bad", 2), Some(Crash::LeftOut { row: "bad".into() }));
        for _ in 0..2 {
            let mut entries = profile();
            plugins.hold_back(&mut entries);
            assert_eq!(entries[0], json!({"id": "good"}));
            assert_eq!(entries[1]["config"][0]["disabled"], true);
        }
        // Off, then on: tried again.
        plugins.hold_back(&mut [json!({"id": "bad", "disabled": true})]);
        let mut entries = profile();
        plugins.hold_back(&mut entries);
        assert_eq!(entries, profile());
        assert!(matches!(crash("bad", 3), Some(Crash::Again { .. })));
    }

    #[test]
    fn an_exit_nobody_reported_leaves_nobody_out() {
        let plugins = CrashingPlugins::default();
        let ran = |row: &str| row == "one";
        let now = Instant::now();
        assert_eq!(plugins.exited(ran, now), None);
        plugins.report(&uncaught("one"), now);
        assert_eq!(plugins.exited(ran, now + REPORT_AGE), None, "an error it handled long ago");
        plugins.report(&uncaught("preset-row"), now);
        assert_eq!(plugins.exited(ran, now), None, "not a row of the profile");
        for hours in 0..5 {
            let now = now + WINDOW * hours;
            plugins.report(&uncaught("one"), now);
            assert!(matches!(plugins.exited(ran, now), Some(Crash::Again { .. })), "one error an hour");
        }
    }
}
