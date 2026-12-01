//! Process-local remote pairing requests, ported from the oracle's
//! `packages/client/remote-connection/src/pairing-requests.ts`.
//!
//! An anonymous browser creates a ticket over `/pairing/request`, the owner
//! compares the displayed code in Settings and decides through
//! `remoteConnection/decidePairing`, and the applicant collects the approved
//! cookie over `/pairing/status`. Tickets live only in memory and expire.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rand::RngCore;
use serde_json::{Value, json};

/// Alphabet of the display code: no `0`, `1`, `I`, `O`.
const CODE_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CODE_LENGTH: usize = 8;

/// Oracle `pairing` Config defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingLimits {
    pub request_ttl_ms: u64,
    pub max_requests: usize,
    pub request_interval_ms: u64,
    pub poll_interval_ms: u64,
}

impl Default for PairingLimits {
    fn default() -> Self {
        Self {
            request_ttl_ms: 300_000,
            max_requests: 32,
            request_interval_ms: 1_000,
            poll_interval_ms: 2_000,
        }
    }
}

/// Owner decision after comparing the displayed codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Pending,
    Approved,
    Denied,
    Cancelled,
    Completed(String),
}

#[derive(Debug, Clone)]
struct Record {
    id: String,
    code: String,
    secret: String,
    authority: String,
    source_ip: Option<String>,
    expires_at: u64,
    next_poll_at: u64,
    outcome: Outcome,
}

/// Applicant poll result: a status word, or the retained cookie once approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollResult {
    Status(&'static str),
    Completed { set_cookie: String },
}

struct Inner {
    records: HashMap<String, Record>,
    next_creation_at: u64,
}

/// Bounded request pool shared by the HTTP routes and the Remote namespace.
pub struct PairingRequests {
    limits: PairingLimits,
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    inner: Mutex<Inner>,
}

impl PairingRequests {
    /// Pool using wall-clock milliseconds.
    pub fn new(limits: PairingLimits) -> Arc<Self> {
        Self::with_clock(limits, || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as u64)
        })
    }

    /// Pool using an injected millisecond clock.
    pub fn with_clock(
        limits: PairingLimits,
        clock: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            limits,
            clock: Box::new(clock),
            inner: Mutex::new(Inner {
                records: HashMap::new(),
                next_creation_at: 0,
            }),
        })
    }

    /// Minimum applicant polling and approval-list refresh interval.
    pub fn poll_interval_ms(&self) -> u64 {
        self.limits.poll_interval_ms
    }

    pub fn request_ttl_ms(&self) -> u64 {
        self.limits.request_ttl_ms
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock().expect("pairing pool poisoned");
        let now = (self.clock)();
        inner.records.retain(|_, record| record.expires_at > now);
        inner
    }

    fn public(&self, record: &Record, now: u64) -> Value {
        json!({
            "id": record.id,
            "code": record.code,
            "authority": record.authority,
            "sourceIp": record.source_ip,
            "expiresInMs": record.expires_at.saturating_sub(now) as i64,
        })
    }

    /// Allocate a ticket. Repeating an identity with the same secret and
    /// authority returns the retained ticket unchanged; `None` reports a
    /// credential conflict, the creation rate limit, or a full pool.
    pub fn create(
        &self,
        authority: &str,
        source_ip: Option<String>,
        id: &str,
        secret: &str,
    ) -> Option<Value> {
        let mut inner = self.lock();
        let now = (self.clock)();
        if let Some(existing) = inner.records.get(id) {
            if existing.authority != authority || !matches(secret, &existing.secret) {
                return None;
            }
            return Some(self.ticket(existing, now));
        }
        if now < inner.next_creation_at || inner.records.len() >= self.limits.max_requests {
            return None;
        }
        let code = loop {
            let mut bytes = [0u8; CODE_LENGTH];
            rand::thread_rng().fill_bytes(&mut bytes);
            let code: String = bytes
                .iter()
                .map(|byte| CODE_ALPHABET[(*byte & 31) as usize] as char)
                .collect();
            if !inner.records.values().any(|record| record.code == code) {
                break code;
            }
        };
        let record = Record {
            id: id.to_owned(),
            code,
            secret: secret.to_owned(),
            authority: authority.to_owned(),
            source_ip,
            expires_at: now + self.limits.request_ttl_ms,
            next_poll_at: now + self.limits.poll_interval_ms,
            outcome: Outcome::Pending,
        };
        let ticket = self.ticket(&record, now);
        inner.records.insert(record.id.clone(), record);
        inner.next_creation_at = now + self.limits.request_interval_ms;
        Some(ticket)
    }

    fn ticket(&self, record: &Record, now: u64) -> Value {
        let mut value = self.public(record, now);
        value["secret"] = json!(record.secret);
        value["pollIntervalMs"] = json!(self.limits.poll_interval_ms);
        value
    }

    /// Pending, unexpired requests without their private credentials.
    pub fn list(&self) -> Vec<Value> {
        let inner = self.lock();
        let now = (self.clock)();
        let mut pending: Vec<&Record> = inner
            .records
            .values()
            .filter(|record| record.outcome == Outcome::Pending)
            .collect();
        pending.sort_by_key(|record| record.expires_at);
        pending
            .into_iter()
            .map(|record| self.public(record, now))
            .collect()
    }

    /// Commit the owner's decision; the first decision is retained.
    pub fn decide(&self, id: &str, decision: Decision) -> &'static str {
        let mut inner = self.lock();
        let Some(record) = inner.records.get_mut(id) else {
            return "unavailable";
        };
        if record.outcome == Outcome::Pending {
            record.outcome = match decision {
                Decision::Allow => Outcome::Approved,
                Decision::Deny => Outcome::Denied,
            };
        }
        match record.outcome {
            Outcome::Approved => "approved",
            Outcome::Denied => "denied",
            _ => "unavailable",
        }
    }

    /// Read or cancel one ticket. Only approval mints a cookie, once; a lost
    /// delivery is retried with the same secret and receives the same cookie.
    pub fn poll(
        &self,
        id: &str,
        secret: &str,
        authority: &str,
        cancel: bool,
        issue_cookie: impl FnOnce() -> Option<String>,
    ) -> PollResult {
        let mut inner = self.lock();
        let now = (self.clock)();
        let Some(record) = inner.records.get_mut(id) else {
            return PollResult::Status("expired");
        };
        if record.authority != authority || !matches(secret, &record.secret) {
            return PollResult::Status("expired");
        }
        if cancel && !matches!(record.outcome, Outcome::Completed(_) | Outcome::Denied) {
            record.outcome = Outcome::Cancelled;
        }
        if !cancel && now < record.next_poll_at {
            return PollResult::Status("slow-down");
        }
        record.next_poll_at = now + self.limits.poll_interval_ms;
        if record.outcome == Outcome::Approved {
            let Some(cookie) = issue_cookie() else {
                return PollResult::Status("unavailable");
            };
            record.outcome = Outcome::Completed(cookie);
        }
        match &record.outcome {
            Outcome::Pending => PollResult::Status("pending"),
            Outcome::Approved => PollResult::Status("unavailable"),
            Outcome::Denied => PollResult::Status("denied"),
            Outcome::Cancelled => PollResult::Status("cancelled"),
            Outcome::Completed(cookie) => PollResult::Completed {
                set_cookie: cookie.clone(),
            },
        }
    }

    /// Drop every ticket and retained cookie.
    pub fn clear(&self) {
        self.inner.lock().expect("pairing pool poisoned").records.clear();
    }
}

fn matches(actual: &str, expected: &str) -> bool {
    let (actual, expected) = (actual.as_bytes(), expected.as_bytes());
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const ID: &str = "0b5a9a52-2c50-4b6e-9d3c-5a54d8c1e001";
    const SECRET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

    fn pool() -> (Arc<PairingRequests>, Arc<AtomicU64>) {
        let now = Arc::new(AtomicU64::new(1_000));
        let clock = now.clone();
        let pool = PairingRequests::with_clock(PairingLimits::default(), move || {
            clock.load(Ordering::SeqCst)
        });
        (pool, now)
    }

    #[test]
    fn created_request_is_listed_without_its_secret() {
        let (pool, _) = pool();
        let ticket = pool
            .create("http://a", Some("10.0.0.2".into()), ID, SECRET)
            .expect("ticket");
        assert_eq!(ticket["secret"], SECRET);
        let rows = pool.list();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], ID);
        assert_eq!(rows[0]["sourceIp"], "10.0.0.2");
        assert!(rows[0].get("secret").is_none());
        assert_eq!(rows[0]["code"].as_str().unwrap().len(), 8);
    }

    #[test]
    fn approval_delivers_one_cookie_and_leaves_the_list() {
        let (pool, now) = pool();
        pool.create("http://a", None, ID, SECRET).unwrap();
        assert_eq!(pool.decide(ID, Decision::Allow), "approved");
        assert_eq!(pool.decide(ID, Decision::Deny), "approved");
        assert!(pool.list().is_empty());
        now.fetch_add(2_000, Ordering::SeqCst);
        let first = pool.poll(ID, SECRET, "http://a", false, || Some("c=1".into()));
        assert_eq!(first, PollResult::Completed { set_cookie: "c=1".into() });
        now.fetch_add(2_000, Ordering::SeqCst);
        let again = pool.poll(ID, SECRET, "http://a", false, || Some("c=2".into()));
        assert_eq!(again, PollResult::Completed { set_cookie: "c=1".into() });
    }

    #[test]
    fn denial_and_wrong_secret_never_yield_a_cookie() {
        let (pool, now) = pool();
        pool.create("http://a", None, ID, SECRET).unwrap();
        assert_eq!(pool.decide(ID, Decision::Deny), "denied");
        now.fetch_add(2_000, Ordering::SeqCst);
        assert_eq!(
            pool.poll(ID, "x".repeat(43).as_str(), "http://a", false, || Some("c".into())),
            PollResult::Status("expired")
        );
        assert_eq!(
            pool.poll(ID, SECRET, "http://a", false, || Some("c".into())),
            PollResult::Status("denied")
        );
    }

    #[test]
    fn unknown_or_expired_requests_are_unavailable() {
        let (pool, now) = pool();
        assert_eq!(pool.decide(ID, Decision::Allow), "unavailable");
        pool.create("http://a", None, ID, SECRET).unwrap();
        now.fetch_add(300_001, Ordering::SeqCst);
        assert_eq!(pool.decide(ID, Decision::Allow), "unavailable");
        assert!(pool.list().is_empty());
    }

    #[test]
    fn creation_is_rate_limited_and_bounded() {
        let (pool, now) = pool();
        pool.create("http://a", None, ID, SECRET).unwrap();
        assert!(pool
            .create("http://a", None, "0b5a9a52-2c50-4b6e-9d3c-5a54d8c1e002", SECRET)
            .is_none());
        now.fetch_add(1_000, Ordering::SeqCst);
        assert!(pool
            .create("http://a", None, "0b5a9a52-2c50-4b6e-9d3c-5a54d8c1e002", SECRET)
            .is_some());
        assert!(pool.create("http://b", None, ID, SECRET).is_none());
    }

    #[test]
    fn early_polls_slow_down_and_cancel_withdraws() {
        let (pool, _) = pool();
        pool.create("http://a", None, ID, SECRET).unwrap();
        assert_eq!(
            pool.poll(ID, SECRET, "http://a", false, || None),
            PollResult::Status("slow-down")
        );
        assert_eq!(
            pool.poll(ID, SECRET, "http://a", true, || None),
            PollResult::Status("cancelled")
        );
        assert_eq!(pool.decide(ID, Decision::Allow), "unavailable");
    }
}
