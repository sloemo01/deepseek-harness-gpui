//! Unloading idle chats. Every chat a client opens keeps its live agent, and
//! with it the whole event log, in the Host and in the plugin worker's mirror.
//! A chat nobody follows that has stayed settled for the configured wait is
//! unloaded: its agent is disposed and its log writer closed, exactly the
//! state a relaunch leaves it in. The next open or prompt resumes it from
//! disk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a chat stays unfollowed and settled before it is unloaded.
pub(crate) const DEFAULT_IDLE_AFTER: Duration = Duration::from_secs(5 * 60);

/// How often loaded chats are checked.
pub(crate) const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// The wait before an idle chat is unloaded: `DSH_CHAT_UNLOAD_AFTER_SECS`
/// when set, otherwise [`DEFAULT_IDLE_AFTER`]. Zero keeps every chat loaded.
pub(crate) fn idle_after_from_env() -> Option<Duration> {
    let wait = std::env::var("DSH_CHAT_UNLOAD_AFTER_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map_or(DEFAULT_IDLE_AFTER, Duration::from_secs);
    (!wait.is_zero()).then_some(wait)
}

/// Open follow streams per chat, and when each loaded chat was last pinned.
#[derive(Default)]
pub(crate) struct ChatResidency {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    followers: HashMap<String, usize>,
    pinned_at: HashMap<String, Instant>,
}

/// Held for the life of one follow stream; the chat stays loaded meanwhile.
pub(crate) struct Follower {
    residency: Arc<ChatResidency>,
    session_id: String,
}

impl Drop for Follower {
    fn drop(&mut self) {
        let mut state = self
            .residency
            .state
            .lock()
            .expect("chat residency poisoned");
        if let Some(count) = state.followers.get_mut(&self.session_id) {
            *count -= 1;
            if *count == 0 {
                state.followers.remove(&self.session_id);
            }
        }
        // The idle wait starts when the last follower leaves.
        state
            .pinned_at
            .insert(self.session_id.clone(), Instant::now());
    }
}

impl ChatResidency {
    /// Count a follow stream of `session_id` until the returned guard drops.
    pub(crate) fn follow(self: &Arc<Self>, session_id: &str) -> Follower {
        let mut state = self.state.lock().expect("chat residency poisoned");
        *state.followers.entry(session_id.to_owned()).or_default() += 1;
        Follower {
            residency: Arc::clone(self),
            session_id: session_id.to_owned(),
        }
    }

    /// Whether a client follows `session_id` now.
    pub(crate) fn followed(&self, session_id: &str) -> bool {
        self.state
            .lock()
            .expect("chat residency poisoned")
            .followers
            .contains_key(session_id)
    }

    /// Record the sweep's verdict for one loaded chat and say whether it has
    /// stayed unpinned for `idle_after`. A chat first seen now starts its wait.
    pub(crate) fn idle_for(
        &self,
        session_id: &str,
        pinned: bool,
        now: Instant,
        idle_after: Duration,
    ) -> bool {
        let mut state = self.state.lock().expect("chat residency poisoned");
        if pinned || state.followers.contains_key(session_id) {
            state.pinned_at.insert(session_id.to_owned(), now);
            return false;
        }
        let since = *state.pinned_at.entry(session_id.to_owned()).or_insert(now);
        now.duration_since(since) >= idle_after
    }

    /// Forget chats that are no longer loaded.
    pub(crate) fn retain_loaded(&self, loaded: &dyn Fn(&str) -> bool) {
        self.state
            .lock()
            .expect("chat residency poisoned")
            .pinned_at
            .retain(|id, _| loaded(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(600);

    #[test]
    fn a_chat_unloads_only_after_staying_unfollowed_and_unpinned() {
        let residency = Arc::new(ChatResidency::default());
        let start = Instant::now();
        assert!(
            !residency.idle_for("a", false, start, WAIT),
            "the wait starts when first seen"
        );
        assert!(!residency.idle_for("a", false, start + WAIT / 2, WAIT));
        assert!(residency.idle_for("a", false, start + WAIT, WAIT));

        assert!(!residency.idle_for("b", false, start, WAIT));
        assert!(
            !residency.idle_for("b", true, start + WAIT, WAIT),
            "a pin restarts the wait"
        );
        assert!(!residency.idle_for("b", false, start + WAIT + WAIT / 2, WAIT));
        assert!(residency.idle_for("b", false, start + WAIT * 2, WAIT));
    }

    #[test]
    fn a_follower_pins_the_chat_and_its_departure_restarts_the_wait() {
        let residency = Arc::new(ChatResidency::default());
        let start = Instant::now();
        let first = residency.follow("a");
        let second = residency.follow("a");
        assert!(residency.followed("a"));
        assert!(!residency.idle_for("a", false, start + WAIT * 3, WAIT));
        drop(first);
        assert!(residency.followed("a"), "one follower remains");
        drop(second);
        assert!(!residency.followed("a"));
        assert!(
            !residency.idle_for("a", false, Instant::now(), WAIT),
            "the wait restarts on departure"
        );
    }
}
