//! Time-limited foreground control, held only in memory for one agent turn.
//!
//! A grant lets foreground calls run without asking again: for one window of
//! one process, or for every window of one application process. It is never
//! written to the permission store. It ends at its expiry, and with the turn
//! that holds it, which also ends on Stop, takeover and revoked access.
use std::time::{Duration, Instant};

/// How long an approval of one call may wait before that call runs.
pub const ONCE_FOR: Duration = Duration::from_secs(30);
/// How long a window or application grant lasts.
pub const LASTING_FOR: Duration = Duration::from_secs(10 * 60);
/// How long full control of a chat lasts without a foreground call.
pub const FULL_IDLE: Duration = Duration::from_secs(60 * 60);

/// The person's answer to a foreground question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreground {
    /// This call only.
    Once,
    /// Foreground calls in this window.
    Window,
    /// Foreground calls in any window of this application process.
    Application,
    /// Full control of the chat: foreground calls in any window, and access
    /// to any application the person has not denied, across turns, until the
    /// person stops it or it goes unused for [`FULL_IDLE`]. Kept by the
    /// provider, not in [`Grants`].
    Chat,
}

#[derive(Debug)]
struct Grant {
    app: String,
    pid: i64,
    /// `None` for an application grant.
    window: Option<i64>,
    until: Instant,
}

#[derive(Debug, Default)]
pub struct Grants(Vec<Grant>);

impl Grants {
    /// Keep a lasting answer. `Once` keeps nothing.
    pub fn give(&mut self, answer: Foreground, app: &str, pid: i64, window: i64, now: Instant) {
        let window = match answer {
            Foreground::Once | Foreground::Chat => return,
            Foreground::Window => Some(window),
            Foreground::Application => None,
        };
        self.0
            .retain(|g| !(g.app == app && g.pid == pid && g.window == window));
        self.0.push(Grant {
            app: app.to_owned(),
            pid,
            window,
            until: now + LASTING_FOR,
        });
    }

    /// Whether a live grant covers a foreground call in `window` of `pid`.
    /// A new process of the same application is not covered.
    pub fn covers(&mut self, app: &str, pid: i64, window: i64, now: Instant) -> bool {
        self.0.retain(|g| now < g.until);
        self.0
            .iter()
            .any(|g| g.app == app && g.pid == pid && g.window.is_none_or(|w| w == window))
    }

    /// End every grant for an application.
    pub fn end_app(&mut self, app: &str) {
        self.0.retain(|g| g.app != app);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The latest expiry, for showing how long control lasts.
    pub fn until(&self) -> Option<Instant> {
        self.0.iter().map(|g| g.until).max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_covers_only_its_window_or_application_process_until_it_expires() {
        let now = Instant::now();
        let mut grants = Grants::default();
        grants.give(Foreground::Once, "notes", 7, 70, now);
        assert!(!grants.covers("notes", 7, 70, now));

        grants.give(Foreground::Window, "notes", 7, 70, now);
        assert!(grants.covers("notes", 7, 70, now));
        assert!(!grants.covers("notes", 7, 71, now)); // a sibling window
        assert!(!grants.covers("notes", 8, 70, now)); // a restarted process
        assert!(!grants.covers("mail", 7, 70, now));
        assert!(!grants.covers("notes", 7, 70, now + LASTING_FOR));
        assert_eq!(grants.until(), None);

        grants.give(Foreground::Application, "notes", 7, 70, now);
        assert!(grants.covers("notes", 7, 71, now));
        assert!(!grants.covers("notes", 8, 71, now));
        grants.end_app("notes");
        assert!(!grants.covers("notes", 7, 71, now));

        grants.give(Foreground::Window, "mail", 9, 90, now);
        grants.clear();
        assert!(!grants.covers("mail", 9, 90, now));
    }
}
