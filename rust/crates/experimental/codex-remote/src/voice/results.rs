//! What the agent finished for a call, and whether the person has been told. A
//! result stays here for half an hour, so the next call can still mention it.
use super::store::Store;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const KEPT: Duration = Duration::from_secs(30 * 60);
const MOST: usize = 16;
/// How often a result is mentioned before it is left to the screen.
const TRIES: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    Pending,
    /// The voice has it as background.
    Offered,
    Announcing,
    Heard,
    /// It is only to be read in the chat.
    Screen,
}
const NAMES: [(Told, &str); 5] = [
    (Told::Pending, "pending"),
    (Told::Offered, "offered"),
    (Told::Announcing, "announcing"),
    (Told::Heard, "heard"),
    (Told::Screen, "screen-only"),
];
impl Told {
    fn name(self) -> &'static str {
        NAMES.iter().find(|(told, _)| *told == self).map_or("", |(_, name)| name)
    }
    fn parse(name: &str) -> Option<Self> {
        NAMES.iter().find(|(_, held)| *held == name).map(|(told, _)| *told)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub request: String,
    pub message: String,
    pub told: Told,
    pub tries: u64,
    at: u64,
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}
fn entry(value: &Value) -> Option<Entry> {
    let id = |key: &str| value[key].as_str().filter(|id| !id.is_empty() && id.len() <= 128).map(str::to_owned);
    Some(Entry {
        request: id("requestId")?,
        message: id("messageId")?,
        told: Told::parse(value["state"].as_str()?)?,
        tries: value["attempts"].as_u64().filter(|tries| *tries <= TRIES)?,
        at: value["completedAt"].as_u64()?,
    })
}
pub fn valid(value: &Value) -> bool {
    let entries = value["entries"].as_array().filter(|entries| entries.len() <= MOST);
    value["id"] == "voice-results" && entries.is_some_and(|entries| entries.iter().all(|value| entry(value).is_some()))
}

/// The call and the request of it that asked for some work.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origin {
    pub call: u64,
    pub request: Option<String>,
}
#[derive(Default)]
struct Thread {
    entries: Vec<Entry>,
    queued: HashMap<String, Origin>,
    running: Option<(String, Origin)>,
}
#[derive(Default)]
pub struct Results {
    threads: HashMap<String, Thread>,
    pub store: Option<Arc<Store>>,
}
impl Results {
    pub fn new(store: Option<Arc<Store>>) -> Self {
        Self { threads: HashMap::new(), store }
    }
    fn thread(&mut self, id: &str) -> &mut Thread {
        let thread = self.threads.entry(id.into()).or_default();
        let oldest = now().saturating_sub(KEPT.as_millis() as u64);
        thread.entries.retain(|entry| entry.at >= oldest);
        thread
    }
    fn save(&mut self, id: &str) {
        let entries = self.thread(id).entries.iter().map(|entry| {
            json!({
                "requestId": entry.request, "messageId": entry.message, "state": entry.told.name(),
                "attempts": entry.tries, "completedAt": entry.at,
            })
        });
        let value = json!({ "id": "voice-results", "entries": entries.collect::<Vec<_>>() });
        if let Some(store) = &self.store {
            store.save(id, value);
        }
    }
    /// Take in what an earlier run of DSH left.
    pub fn restore(&mut self, id: &str, value: &Value) {
        let thread = self.thread(id);
        for mut entry in value["entries"].as_array().into_iter().flatten().filter_map(entry) {
            if now().saturating_sub(entry.at) > KEPT.as_millis() as u64 || thread.entries.iter().any(|held| held.request == entry.request) {
                continue;
            }
            if entry.told == Told::Announcing {
                entry.told = if entry.tries >= TRIES { Told::Screen } else { Told::Pending };
            }
            thread.entries.push(entry);
        }
        let over = thread.entries.len().saturating_sub(MOST);
        thread.entries.drain(..over);
    }
    /// Work for a call is waiting or running.
    pub fn tracks(&self, id: &str) -> bool {
        self.threads.get(id).is_some_and(|thread| !thread.queued.is_empty() || thread.running.is_some())
    }
    pub fn queue(&mut self, id: &str, work: &str, origin: Origin) {
        self.thread(id).queued.insert(work.into(), origin);
    }
    pub fn unqueue(&mut self, id: &str, work: &str) {
        self.thread(id).queued.remove(work);
    }
    pub fn queued(&self, id: &str, work: &str) -> bool {
        self.threads.get(id).is_some_and(|thread| thread.queued.contains_key(work))
    }
    /// The agent took queued work up.
    pub fn begin(&mut self, id: &str, work: &str) -> Option<Origin> {
        let thread = self.thread(id);
        let origin = thread.queued.remove(work)?;
        thread.running = Some((work.into(), origin.clone()));
        Some(origin)
    }
    pub fn ended(&mut self, id: &str) {
        if let Some(thread) = self.threads.get_mut(id) {
            thread.running = None;
        }
    }
    pub fn running(&self, id: &str) -> Option<(String, Origin)> {
        self.threads.get(id)?.running.clone()
    }
    pub fn complete(&mut self, id: &str, work: &str, message: &str) -> Option<Entry> {
        let thread = self.thread(id);
        if let Some(held) = thread.entries.iter().find(|entry| entry.request == work) {
            return Some(held.clone());
        }
        let value = json!({ "requestId": work, "messageId": message, "state": "pending", "attempts": 0, "completedAt": now() });
        let entry = entry(&value)?;
        thread.entries.push(entry.clone());
        if thread.entries.len() > MOST {
            thread.entries.remove(0);
        }
        self.save(id);
        Some(entry)
    }
    pub fn set(&mut self, id: &str, work: &str, told: Told) {
        if let Some(entry) = self.thread(id).entries.iter_mut().find(|entry| entry.request == work) {
            entry.told = told;
            if told == Told::Announcing {
                entry.tries += 1;
            }
        }
        self.save(id);
    }
    /// Back to the next try, or to the screen after the last.
    pub fn give_up(&mut self, id: &str, work: &str, next: Told) {
        let tries = self.thread(id).entries.iter().find(|entry| entry.request == work).map_or(0, |entry| entry.tries);
        self.set(id, work, if tries >= TRIES { Told::Screen } else { next });
    }
    /// The oldest result the person has not been told of.
    pub fn next(&mut self, id: &str) -> Option<Entry> {
        self.thread(id).entries.iter().find(|entry| matches!(entry.told, Told::Pending | Told::Offered)).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_is_told_at_most_twice() {
        let mut results = Results::default();
        results.queue("t", "r", Origin { call: 1, request: Some("d".into()) });
        assert!(results.tracks("t") && results.queued("t", "r") && !results.tracks("other"));
        assert_eq!(results.begin("t", "r").unwrap().request.as_deref(), Some("d"));
        assert_eq!(results.begin("t", "r"), None);
        assert_eq!(results.complete("t", "r", "m").unwrap().told, Told::Pending);
        results.ended("t");
        assert!(!results.tracks("t"));
        for told in [Told::Offered, Told::Screen] {
            results.set("t", "r", Told::Announcing);
            results.give_up("t", "r", Told::Offered);
            assert_eq!(results.thread("t").entries[0].told, told);
        }
        assert_eq!(results.next("t"), None);
    }
    #[test]
    fn an_earlier_run_s_results_come_back_until_they_are_old() {
        let row = |request: &str, state: &str, tries: u64, at: u64| {
            json!({ "requestId": request, "messageId": "m", "state": state, "attempts": tries, "completedAt": at })
        };
        let rows = [row("old", "pending", 0, 5), row("cut", "announcing", 1, now()), row("twice", "announcing", 2, now())];
        let value = json!({ "id": "voice-results", "entries": rows });
        assert!(valid(&value) && !valid(&json!({ "id": "voice-results", "entries": [{}] })));
        let mut results = Results::default();
        results.restore("t", &value);
        let told: Vec<_> = results.thread("t").entries.iter().map(|entry| (entry.request.clone(), entry.told)).collect();
        assert_eq!(told, [("cut".into(), Told::Pending), ("twice".into(), Told::Screen)]);
    }
}
