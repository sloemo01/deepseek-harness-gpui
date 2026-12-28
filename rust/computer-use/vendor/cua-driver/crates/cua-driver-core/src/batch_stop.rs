// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! Ending a running `run_steps` batch early while still reporting it.
//!
//! Dropping the call ends it too, but takes the report of the steps that ran
//! with it. A host that wants that report runs the call in [`Stop::scope`] and
//! asks through its [`Stop`].

use std::future::Future;
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Asked {
    #[default]
    Nothing,
    AfterStep,
    Now,
}

/// Longest sleep of [`Stop::wait_blocking`] between two looks.
const LOOK: Duration = Duration::from_millis(10);

/// One call's request to end early. Clones share it.
#[derive(Clone)]
pub struct Stop(watch::Sender<Asked>);

impl Default for Stop {
    fn default() -> Self {
        Self(watch::Sender::new(Asked::Nothing))
    }
}

tokio::task_local! {
    static CURRENT: Stop;
}

impl Stop {
    /// The stop of the call this task runs, or one nobody can ask.
    pub fn current() -> Self {
        CURRENT.try_with(Clone::clone).unwrap_or_default()
    }

    pub fn scope<F: Future>(&self, call: F) -> impl Future<Output = F::Output> {
        CURRENT.scope(self.clone(), call)
    }

    fn ask(&self, asked: Asked) {
        self.0.send_if_modified(|now| {
            let more = asked > *now;
            if more {
                *now = asked;
            }
            more
        });
    }

    /// Let the step in progress finish and start no other.
    pub fn after_step(&self) {
        self.ask(Asked::AfterStep);
    }

    /// End the step in progress too.
    pub fn now(&self) {
        self.ask(Asked::Now);
    }

    /// Whether no other step may start.
    pub fn asked(&self) -> bool {
        *self.0.borrow() != Asked::Nothing
    }

    /// Whether the step in progress must end.
    pub fn asked_now(&self) -> bool {
        *self.0.borrow() == Asked::Now
    }

    /// Resolves when the step in progress must end.
    pub async fn until_now(&self) {
        let mut asked = self.0.subscribe();
        // `self` keeps the channel open, so this only ends with the request.
        _ = asked.wait_for(|asked| *asked == Asked::Now).await;
    }

    /// Block this thread for `wait`, or until the step in progress must end.
    /// False when it must.
    pub fn wait_blocking(&self, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        loop {
            if self.asked_now() {
                return false;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(LOOK));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_request_reaches_the_running_call_and_never_gets_weaker() {
        let stop = Stop::default();
        stop.scope(async {
            assert!(!Stop::current().asked());
            stop.after_step();
            assert!(Stop::current().asked() && !Stop::current().asked_now());
            stop.now();
            stop.after_step();
            assert!(Stop::current().asked_now());
            Stop::current().until_now().await;
        })
        .await;
        assert!(!Stop::current().asked(), "outside the call nobody asked");
    }

    #[test]
    fn a_blocking_wait_ends_with_the_request() {
        let stop = Stop::default();
        assert!(stop.wait_blocking(Duration::from_millis(12)));
        let other = stop.clone();
        let started = Instant::now();
        let asking = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            other.now();
        });
        assert!(!stop.wait_blocking(Duration::from_secs(30)));
        assert!(started.elapsed() < Duration::from_secs(10));
        asking.join().unwrap();
    }
}
