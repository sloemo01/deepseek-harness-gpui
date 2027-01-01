//! How much of its plan the signed-in account has used, as Claude Code last
//! told it.

use std::{
    future::Future,
    sync::{Arc, Mutex, MutexGuard, Weak},
    time::{Duration, Instant},
};

use dsh_subagent_subagent_claude_code::chat::{usage::{Kind, Request, Window}, wire::Limit};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;

/// A complete reading (including one that found no plan) is current this long.
const KNOWN_FOR: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct PlanUsage(Mutex<State>);

#[derive(Default)]
struct State {
    generation: u64,
    reading: Option<Reading>,
    full: Option<Instant>,
    last_live_attempt: Option<Instant>,
    in_flight: Option<Weak<ReadingRequest>>,
}

struct ReadingRequest {
    generation: u64,
    /// Whether the completed request actually obtained a reading.
    done: watch::Sender<bool>,
}

struct Reading {
    /// The same moment as seconds since 1970.
    at: i64,
    /// `None` for an account without limits.
    windows: Option<Vec<ObservedWindow>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObservedWindow {
    #[serde(flatten)]
    window: Window,
    observed_at: i64,
}

impl State {
    /// Whether the last complete reading still holds: it is recent, and no limit
    /// has started again since.
    fn current(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        let started_again = |sample: &ObservedWindow| {
            let reset = sample.window.resets_at.as_deref().and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
            reset.is_some_and(|at| (sample.observed_at..=now).contains(&at.timestamp()))
        };
        recent(self.full) && !self.reading.iter().filter_map(|reading| reading.windows.as_ref()).flatten().any(started_again)
    }

    fn answer(&self, failed: bool) -> Value {
        let reading = self.reading.as_ref();
        let mut answer = json!({
            "at": reading.map(|reading| reading.at),
            "windows": reading.and_then(|reading| reading.windows.as_ref()),
            "failed": failed,
        });
        if self.generation != 0 && reading.is_none() {
            // Unlike an empty cache at launch, this invalidates the window's copy.
            answer["cleared"] = json!(true);
        }
        answer
    }
}

fn recent(asked: Option<Instant>) -> bool {
    asked.is_some_and(|at| at.elapsed() < KNOWN_FOR)
}

impl PlanUsage {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn generation(&self) -> u64 {
        self.state().generation
    }

    fn claim(&self, generation: u64, fresh: bool, live: bool) -> Option<Arc<ReadingRequest>> {
        let mut state = self.state();
        if generation != state.generation || state.in_flight.as_ref().and_then(Weak::upgrade).is_some()
            || (!fresh && state.current()) || (live && recent(state.last_live_attempt))
        {
            return None;
        }
        let request = Arc::new(ReadingRequest { generation, done: watch::Sender::new(false) });
        state.in_flight = Some(Arc::downgrade(&request));
        if live {
            state.last_live_attempt = Some(Instant::now());
        }
        Some(request)
    }

    fn finish(&self, request: &Arc<ReadingRequest>, answer: Result<Option<Vec<Window>>, String>, quiet: bool) -> Value {
        let mut state = self.state();
        if state.generation != request.generation {
            return state.answer(false);
        }
        state.in_flight = None;
        let failed = match answer {
            Ok(windows) => {
                state.full = Some(Instant::now());
                let at = chrono::Utc::now().timestamp();
                let windows = windows.map(|windows| windows.into_iter()
                    .map(|window| ObservedWindow { window, observed_at: at }).collect());
                state.reading = Some(Reading { at, windows });
                false
            }
            Err(error) => {
                if !quiet {
                    tracing::warn!("the usage of the Claude plan is not known: {error}");
                }
                true
            }
        };
        request.done.send_replace(!failed);
        state.answer(failed)
    }

    /// The current reading. If one already started, it may finish first; this
    /// never starts a program or asks a running one.
    pub async fn cached(&self) -> Value {
        let waiting = self.state().in_flight.as_ref().and_then(Weak::upgrade).map(|request| request.done.subscribe());
        if let Some(mut waiting) = waiting {
            let _ = waiting.changed().await;
        }
        self.state().answer(false)
    }

    /// The last reading, or a new one from `ask` when it is old or `fresh` is
    /// wanted. A reading that fails leaves the last one, and says so.
    pub async fn read(
        &self,
        fresh: bool,
        ask: impl Future<Output = Result<Option<Vec<Window>>, String>>,
    ) -> Value {
        let generation = self.generation();
        loop {
            if let Some(request) = self.claim(generation, fresh, false) {
                return self.finish(&request, ask.await, false);
            }
            if !fresh {
                return self.cached().await;
            }
            let waiting = {
                let state = self.state();
                if state.generation != generation {
                    return state.answer(false);
                }
                state.in_flight.as_ref().and_then(Weak::upgrade).map(|request| request.done.subscribe())
            };
            if let Some(mut waiting) = waiting
                && waiting.changed().await.is_ok()
                && *waiting.borrow()
            {
                return self.state().answer(false);
            }
            // A failed or cancelled live probe must not consume a manual refresh.
        }
    }

    /// Ask the reporting program only after a reply, and only for its account.
    pub fn after_reply(self: &Arc<Self>, generation: u64, ask: Request) {
        let Some(request) = self.claim(generation, false, true) else { return };
        let usage = self.clone();
        tokio::spawn(async move {
            usage.finish(&request, ask.await, true);
        });
    }

    /// A report for one global window, not a replacement for the full reading.
    pub fn sample(&self, generation: u64, limit: &Limit) {
        let kind = match limit.window.as_deref() {
            Some("five_hour") => Kind::Session,
            Some("seven_day") => Kind::Week,
            _ => return,
        };
        let Some(fraction) = limit.utilization else { return };
        let now = chrono::Utc::now();
        let reset = limit.resets_at.and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        let mut state = self.state();
        if state.generation != generation {
            return;
        }
        let reading = state.reading.get_or_insert(Reading { at: now.timestamp(), windows: None });
        let windows = reading.windows.get_or_insert_with(Vec::new);
        reading.at = now.timestamp();
        if let Some(observed) = windows.iter_mut().find(|sample| sample.window.kind == kind && sample.window.model.is_none()) {
            observed.observed_at = now.timestamp();
            observed.window.used = fraction * 100.0;
            let old_reset = observed.window.resets_at.take().filter(|at| {
                chrono::DateTime::parse_from_rfc3339(at).is_ok_and(|at| at.timestamp() > now.timestamp())
            });
            observed.window.resets_at = reset.or(old_reset);
        } else {
            windows.push(ObservedWindow {
                window: Window { kind, model: None, used: fraction * 100.0, resets_at: reset },
                observed_at: now.timestamp(),
            });
        }
    }

    /// Another account may be signed in.
    pub fn forget(&self) {
        let mut state = self.state();
        if let Some(reading) = state.in_flight.take().and_then(|request| request.upgrade()) {
            reading.done.send_replace(false);
        }
        *state = State { generation: state.generation + 1, ..State::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            json!([{ "kind": "session", "model": null, "used": 10.0, "resetsAt": null, "observedAt": first["at"] }])
        );
        assert_eq!(usage.read(false, unasked()).await, first);
        let second = usage.read(true, told(20.)).await;
        assert_eq!(second["windows"][0]["used"], 20.);
        usage.forget();
        let other = usage.read(false, told(30.)).await;
        assert_eq!(other["windows"][0]["used"], 30.);
    }

    #[tokio::test]
    async fn a_limit_that_has_started_again_is_read_anew() {
        let usage = PlanUsage::default();
        let until = |seconds: i64| {
            let at = chrono::Utc::now() + chrono::Duration::seconds(seconds);
            let resets_at = Some(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
            async move { Ok(Some(vec![Window { kind: Kind::Session, model: None, used: 80., resets_at }])) }
        };
        usage.read(false, until(1)).await;
        assert_eq!(usage.read(false, unasked()).await["windows"][0]["used"], 80.);
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert_eq!(usage.read(false, told(0.)).await["windows"][0]["used"], 0.);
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

    fn limit(window: &str, utilization: Option<f64>) -> Limit {
        Limit { reached: false, window: Some(window.into()), resets_at: None, utilization }
    }

    #[tokio::test]
    async fn samples_replace_only_the_reported_window_and_never_start_a_reading() {
        let usage = PlanUsage::default();
        let generation = usage.generation();
        assert_eq!(usage.cached().await["at"], Value::Null);
        let mut five_hours = limit("five_hour", Some(0.42));
        let reset = chrono::Utc::now().timestamp() + 600;
        five_hours.resets_at = Some(reset);
        usage.sample(generation, &five_hours);
        let first = usage.cached().await;
        assert_eq!(first["windows"][0]["used"], 42.0);
        assert_eq!(chrono::DateTime::parse_from_rfc3339(first["windows"][0]["resetsAt"].as_str().unwrap()).unwrap().timestamp(), reset);
        usage.sample(generation, &limit("five_hour", None));
        usage.sample(generation, &limit("seven_day_opus", Some(0.9)));
        assert_eq!(usage.cached().await, first);
        usage.sample(generation, &limit("seven_day", Some(0.09)));
        let week = usage.cached().await;
        assert_eq!(week["windows"][0], first["windows"][0]);
        assert_eq!(week["windows"][1]["used"], 9.0);
        assert_eq!(week["windows"][1]["observedAt"], week["at"]);
    }

    #[tokio::test]
    async fn a_live_read_is_shared_and_late_account_reports_are_ignored() {
        let usage = Arc::new(PlanUsage::default());
        let old = usage.generation();
        let (started, running) = tokio::sync::oneshot::channel();
        let (finish, report) = tokio::sync::oneshot::channel();
        usage.after_reply(old, Box::pin(async move {
            started.send(()).unwrap();
            report.await.unwrap()
        }));
        running.await.unwrap();
        usage.after_reply(old, Box::pin(unasked()));
        usage.forget();
        usage.sample(old, &limit("five_hour", Some(0.42)));
        assert_eq!(usage.cached().await["cleared"], true);
        finish.send(told(42.0).await).unwrap();
        // The next generation can start and finish independently of the old one.
        usage.after_reply(usage.generation(), Box::pin(told(8.0)));
        assert_eq!(usage.cached().await["windows"][0]["used"], 8.0);
        usage.after_reply(usage.generation(), Box::pin(unasked()));
        assert_eq!(usage.cached().await["windows"][0]["used"], 8.0);
    }

    #[tokio::test]
    async fn a_manual_refresh_retries_after_a_failed_live_probe() {
        let usage = PlanUsage::default();
        let live = usage.claim(usage.generation(), false, true).unwrap();
        let mut refresh = Box::pin(usage.read(true, told(20.)));
        assert!(futures::poll!(refresh.as_mut()).is_pending());
        usage.finish(&live, Err("fixture timed out".into()), true);
        let answer = refresh.await;
        assert_eq!(answer["windows"][0]["used"], 20.);
        assert_eq!(answer["failed"], false);
    }

    #[tokio::test]
    async fn a_manual_refresh_shares_a_success_but_cannot_cross_accounts() {
        let usage = PlanUsage::default();
        let live = usage.claim(usage.generation(), false, true).unwrap();
        let mut refresh = Box::pin(usage.read(true, unasked()));
        assert!(futures::poll!(refresh.as_mut()).is_pending());
        let success = usage.finish(&live, Ok(None), true);
        assert_eq!(refresh.await, success);

        let live = usage.claim(usage.generation(), true, false).unwrap();
        let mut refresh = Box::pin(usage.read(true, unasked()));
        assert!(futures::poll!(refresh.as_mut()).is_pending());
        usage.forget();
        assert_eq!(refresh.await["cleared"], true);
        drop(live);
    }
}
