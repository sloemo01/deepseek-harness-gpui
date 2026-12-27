//! Moves a turn to another signed-in account when the active one cannot serve
//! it (account-failover.js, plugin-failover-wiring.js). One confirmed quota
//! exhaustion moves at once; a busy model moves after two failures in a row
//! inside five minutes, because a switch discards the prompt cache. A step gets
//! at most three recoveries, one of them on the same account.
use crate::accounts::Accounts;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

const MINUTE: i64 = 60_000;
const PARK: i64 = 10 * MINUTE;
const STREAK: u32 = 2;
const STREAK_WINDOW: i64 = 5 * MINUTE;
const MAX_PARK: i64 = 6 * 60 * MINUTE;
const RESETS: &str = "resets-at:";
/// A spent allowance's reset time, in seconds, as a failure cause.
pub(crate) fn resets(at: i64) -> String {
    format!("{RESETS}{at}")
}
/// What the transcript says while a turn waits for this account's reset. The
/// wait ends ten seconds after the reset itself.
pub fn waiting(delay_ms: u64) -> String {
    let reset = chrono::Utc::now() + chrono::Duration::milliseconds(delay_ms as i64 - 10_000);
    format!(
        "Codex usage limit exhausted. Waiting for quota reset at {}; retrying shortly afterward.",
        reset.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    )
}
/// Recoveries one step may spend.
pub const MAX_RETRIES: u64 = 3;
/// Steps and sessions remembered at once.
const REMEMBERED: usize = 256;

/// How a provider's busy message reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Load {
    /// The model has no capacity right now.
    Busy,
    /// The provider failed the request and invites sending it again.
    Invited,
}
impl Load {
    pub fn read(message: &str) -> Option<Self> {
        if message.contains(
            "An error occurred while processing your request. You can retry your request, or contact us through our help center at help.openai.com if the error persists.",
        ) {
            return Some(Self::Invited);
        }
        let text = message.to_ascii_lowercase();
        [
            "at capacity",
            "over capacity",
            "servers are currently busy",
            "overloaded",
            "currently experiencing high demand",
            "server busy",
            "server_busy",
            "temporarily unavailable",
        ]
        .iter()
        .any(|marker| text.contains(marker))
        .then_some(Self::Busy)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "capacity",
            Self::Invited => "invited-retry",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "capacity" => Some(Self::Busy),
            "invited-retry" => Some(Self::Invited),
            _ => None,
        }
    }
}

/// One failed model request.
#[derive(Clone, Debug)]
pub struct Failed {
    pub code: String,
    pub session: String,
    pub turn: u64,
    pub step: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Not a matter for another account.
    Pass,
    /// The step spent its recoveries; the failure stands.
    Stop,
    Retry { attempt: u64, reason: &'static str },
}

#[derive(Default)]
struct Slot {
    in_place: bool,
    retries: u64,
    abandoned: HashSet<String>,
}
#[derive(Default)]
struct State {
    /// Account and failure cause of each session's last request.
    requests: HashMap<String, (String, Option<String>)>,
    /// When an exhausted account may be tried again.
    parked: HashMap<String, i64>,
    streaks: HashMap<(String, String), (u32, i64)>,
    steps: HashMap<(String, u64, u64), Slot>,
}

#[derive(Default)]
pub(crate) struct Failover {
    state: Mutex<State>,
    /// Simultaneous failures agree on one new account.
    switching: tokio::sync::Mutex<()>,
}

const IN_PLACE: &str = "Codex asked for this request to be retried; retrying on the current account.";
const CAPACITY: &str =
    "Codex model is at capacity on this account; retrying on another signed-in account.";
const QUOTA: &str =
    "Codex usage limit exhausted on this account; retrying on another signed-in account.";

/// The first other account, in list order after the failing one, that is neither
/// parked nor already given up by this step.
fn candidate<'a>(
    accounts: &'a [String],
    failing: &str,
    abandoned: &HashSet<String>,
    parked: &HashMap<String, i64>,
    now: i64,
) -> Option<&'a String> {
    let at = accounts
        .iter()
        .position(|id| id == failing)
        .map_or(0, |index| index + 1);
    accounts[at..].iter().chain(&accounts[..at]).find(|id| {
        *id != failing
            && !abandoned.contains(*id)
            && parked.get(*id).is_none_or(|until| *until <= now)
    })
}

impl Failover {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Remember which account serves this session's request.
    pub fn began(&self, session: &str, account: &str) {
        let mut state = self.state();
        if state.requests.len() >= REMEMBERED && !state.requests.contains_key(session) {
            state.requests.clear();
        }
        state
            .requests
            .insert(session.into(), (account.into(), None));
    }
    pub fn failed(&self, session: &str, cause: Option<&str>) {
        if let Some(request) = self.state().requests.get_mut(session) {
            request.1 = cause.map(str::to_owned);
        }
    }
    pub fn succeeded(&self, session: &str, account: &str) {
        self.state()
            .streaks
            .remove(&(session.into(), account.into()));
    }
    /// Signing in, switching or removing an account by hand starts the
    /// observations over; a running step keeps what it already spent.
    pub fn clear(&self) {
        let mut state = self.state();
        state.parked.clear();
        state.streaks.clear();
    }

    pub async fn recover(&self, failed: &Failed, accounts: &Accounts, now: i64) -> Decision {
        let key = (failed.session.clone(), failed.turn, failed.step);
        let (account, cause) = match self.state().requests.get(&failed.session).cloned() {
            Some(request) => request,
            None => return Decision::Pass,
        };
        let quota = failed.code == "QUOTA";
        let cause = cause.as_deref();
        let load = cause
            .and_then(Load::parse)
            .filter(|_| matches!(failed.code.as_str(), "SERVER" | "RATE_LIMIT" | "CODEX_RESPONSE"));
        // The provider's own estimate, kept between one minute and six hours.
        let park = cause
            .and_then(|cause| cause.strip_prefix(RESETS)?.parse::<i64>().ok())
            .map(|at| at.saturating_mul(1000).saturating_sub(now))
            .filter(|wait| *wait > 0)
            .map_or(PARK, |wait| wait.clamp(MINUTE, MAX_PARK));
        {
            let mut state = self.state();
            let streak = (failed.session.clone(), account.clone());
            if !quota && load.is_none() {
                state.streaks.remove(&streak);
                return Decision::Pass;
            }
            // Budgets of this session's earlier turns are finished.
            state
                .steps
                .retain(|step, _| step.0 != failed.session || step.1 == failed.turn);
            if state.steps.len() >= REMEMBERED && !state.steps.contains_key(&key) {
                return Decision::Stop;
            }
            let slot = state.steps.entry(key.clone()).or_default();
            if slot.retries >= MAX_RETRIES {
                return Decision::Stop;
            }
            slot.abandoned.insert(account.clone());
            if quota {
                let until = now + park;
                let parked = state.parked.entry(account.clone()).or_default();
                *parked = until.max(*parked);
                state.streaks.remove(&streak);
            } else if load == Some(Load::Busy) {
                let seen = state.streaks.get(&streak).copied();
                let count = match seen {
                    Some((count, at)) if now - at <= STREAK_WINDOW => count + 1,
                    _ => 1,
                };
                if count < STREAK {
                    state.streaks.insert(streak, (count, now));
                    return Decision::Pass;
                }
                state.streaks.remove(&streak);
            } else {
                state.streaks.remove(&streak);
            }
        }
        let gate = self.switching.lock().await;
        let moved = self.rotate(&key, &account, accounts, now).await;
        drop(gate);
        let active = accounts.selected_id().await.ok().flatten();
        let mut state = self.state();
        let slot = state.steps.entry(key).or_default();
        if moved {
            slot.retries += 1;
            return Decision::Retry {
                attempt: slot.retries,
                reason: if quota { QUOTA } else { CAPACITY },
            };
        }
        // No account can take the turn. An invited retry still gets its one
        // attempt on the same account.
        if load == Some(Load::Invited) && active.as_deref() == Some(account.as_str()) {
            if slot.in_place {
                return Decision::Stop;
            }
            slot.in_place = true;
            slot.retries += 1;
            return Decision::Retry {
                attempt: slot.retries,
                reason: IN_PLACE,
            };
        }
        if slot.retries > 0 {
            Decision::Stop
        } else {
            Decision::Pass
        }
    }

    /// Whether another account now serves the turn.
    async fn rotate(
        &self,
        key: &(String, u64, u64),
        failing: &str,
        accounts: &Accounts,
        now: i64,
    ) -> bool {
        let (Ok(ids), Ok(Some(active))) = (accounts.slot_ids().await, accounts.selected_id().await)
        else {
            return false;
        };
        let target = {
            let state = self.state();
            let empty = HashSet::new();
            let abandoned = state.steps.get(key).map_or(&empty, |slot| &slot.abandoned);
            if active != failing {
                // Another turn, or the user, already switched.
                return !abandoned.contains(&active)
                    && state.parked.get(&active).is_none_or(|until| *until <= now);
            }
            candidate(&ids, failing, abandoned, &state.parked, now).cloned()
        };
        match target {
            Some(target) => accounts
                .switch(&target, failing)
                .await
                .is_ok_and(|switched| switched),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).into()).collect()
    }

    #[test]
    fn busy_and_invited_messages_are_told_apart() {
        assert_eq!(
            Load::read("Our servers are currently overloaded. Please try again later."),
            Some(Load::Busy)
        );
        assert_eq!(
            Load::read("The selected model is at capacity"),
            Some(Load::Busy)
        );
        assert_eq!(
            Load::read(
                "An error occurred while processing your request. You can retry your request, or contact us through our help center at help.openai.com if the error persists. Please include the request ID abc in your message."
            ),
            Some(Load::Invited)
        );
        assert_eq!(Load::read("Invalid request"), None);
    }

    #[test]
    fn rotation_starts_after_the_failing_account_and_skips_spent_ones() {
        let pool = ids(&["a", "b", "c"]);
        let none = HashSet::new();
        let mut parked = HashMap::new();
        assert_eq!(candidate(&pool, "b", &none, &parked, 0).unwrap(), "c");
        assert_eq!(candidate(&pool, "c", &none, &parked, 0).unwrap(), "a");
        parked.insert("c".to_owned(), 10);
        assert_eq!(candidate(&pool, "b", &none, &parked, 5).unwrap(), "a");
        assert_eq!(candidate(&pool, "b", &none, &parked, 10).unwrap(), "c");
        let given_up = HashSet::from(["a".to_owned()]);
        assert_eq!(candidate(&pool, "b", &given_up, &parked, 5), None);
        assert_eq!(candidate(&ids(&["a"]), "a", &none, &parked, 5), None);
    }
}
