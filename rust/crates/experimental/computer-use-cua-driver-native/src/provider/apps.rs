//! The applications each chat worked in, for its Session panel (rc.4
//! `session-apps.ts` and `access.ts`). Kept in memory while the chat's agent
//! lives. Nothing here grants, extends or checks access.
//!
//! `USED` is a leaf lock: nothing else is locked or awaited under it but the
//! phase of an agent.

use super::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// How long an application stays active after its last operation
/// (`SESSION_APP_ACTIVE_MS`).
pub(super) const ACTIVE: Duration = Duration::from_secs(60);

/// What one agent does in an application it may still use.
struct Operator {
    agent: Weak<Agent>,
    /// Its last operation began or ended then.
    last: Instant,
    /// Operations under way.
    going: usize,
}

struct Used {
    provider: Weak<ComputerUse>,
    application: Application,
    /// The last operation, in Unix milliseconds.
    at: u64,
    /// By session. Empty once the use of the application is over.
    operators: HashMap<String, Operator>,
}

#[derive(Default)]
struct Chats {
    /// By session, in the order the applications were first used.
    used: HashMap<String, Vec<Used>>,
    /// The agents whose turns are watched.
    watched: HashMap<String, Weak<Agent>>,
}

static USED: LazyLock<Mutex<Chats>> = LazyLock::new(Mutex::default);
static CHANGED: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));

fn changed() {
    CHANGED.send_replace(());
}

fn unix_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis().try_into().unwrap_or(u64::MAX))
}

/// One operation in an application, from its dispatch until it is dropped.
pub(super) struct Operation {
    session: String,
    root: Option<String>,
    id: String,
}

impl Operation {
    /// The call passed every check and goes to `application` now. `root` is
    /// the chat a subagent works for: its panel shows the application too.
    pub(super) fn begin(
        provider: &Arc<ComputerUse>,
        agent: &Arc<Agent>,
        root: Option<String>,
        application: &Application,
    ) -> Self {
        let session = agent.id().to_string();
        observe(&session, agent);
        let operation = Self {
            root: root.filter(|root| *root != session),
            id: application.id(),
            session,
        };
        let now = Instant::now();
        let mut chats = USED.lock().unwrap();
        for owner in operation.owners() {
            let used = chats.used.entry(owner.to_owned()).or_default();
            let known = used
                .iter()
                .position(|used| used.application.id() == operation.id);
            let known = known.unwrap_or_else(|| {
                used.push(Used {
                    provider: Weak::new(),
                    application: application.clone(),
                    at: 0,
                    operators: HashMap::new(),
                });
                used.len() - 1
            });
            let used = &mut used[known];
            used.provider = Arc::downgrade(provider);
            used.application = application.clone();
            used.at = unix_now();
            let operator = used.operators.entry(operation.session.clone());
            let operator = operator.or_insert_with(|| Operator {
                agent: Arc::downgrade(agent),
                last: now,
                going: 0,
            });
            operator.last = now;
            operator.going += 1;
        }
        drop(chats);
        changed();
        operation
    }

    fn owners(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.session.as_str()).chain(self.root.as_deref())
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        let mut chats = USED.lock().unwrap();
        for owner in self.owners() {
            let used = chats.used.get_mut(owner).into_iter().flatten();
            for used in used.filter(|used| used.application.id() == self.id) {
                // Gone when the access ended meanwhile.
                if let Some(operator) = used.operators.get_mut(&self.session) {
                    operator.going = operator.going.saturating_sub(1);
                    operator.last = Instant::now();
                    used.at = unix_now();
                }
            }
        }
        drop(chats);
        changed();
    }
}

/// Follow the turns and the end of `agent`, once.
fn observe(session: &str, agent: &Arc<Agent>) {
    let this = Arc::downgrade(agent);
    let before = USED
        .lock()
        .unwrap()
        .watched
        .insert(session.to_owned(), this.clone());
    if before.is_some_and(|before| before.ptr_eq(&this)) {
        return;
    }
    let (id, observed) = (session.to_owned(), this.clone());
    agent.observe_status(move |_| {
        let ended = observed
            .upgrade()
            .is_some_and(|agent| agent.active_turn().is_none() && cut_short(&agent));
        if ended {
            leave(&id);
        }
        changed();
    });
    let id = session.to_owned();
    agent.effect(move || async move {
        let mut chats = USED.lock().unwrap();
        // The chat may be open again with a new agent.
        if !chats
            .watched
            .get(&id)
            .is_some_and(|agent| agent.ptr_eq(&this))
        {
            return;
        }
        chats.watched.remove(&id);
        chats.used.remove(&id);
        drop(chats);
        leave(&id);
        changed();
    });
}

/// Whether the last turn was stopped or failed, which ends computer control.
fn cut_short(agent: &Agent) -> bool {
    let end = (0..agent.event_count()).rev().find_map(|index| {
        let event = agent.event_at(index)?;
        matches!(event.kind.as_str(), "turn/start" | "turn/end").then_some(event)
    });
    end.is_some_and(|event| {
        event.kind == "turn/end"
            && matches!(
                event.data["reason"]["kind"].as_str(),
                Some("aborted" | "error")
            )
    })
}

/// `session` works in no application any more.
fn leave(session: &str) {
    for used in USED.lock().unwrap().used.values_mut().flatten() {
        used.operators.remove(session);
    }
}

/// The access to the application `id` ended in every chat of `provider`.
pub(super) fn end(provider: &ComputerUse, id: &str) {
    for used in USED.lock().unwrap().used.values_mut().flatten() {
        if std::ptr::eq(used.provider.as_ptr(), provider) && used.application.id() == id {
            used.operators.clear();
        }
    }
    changed();
}

/// Computer use was switched off: its applications are listed no more.
pub(super) fn forget(provider: &ComputerUse) {
    let mut chats = USED.lock().unwrap();
    chats.used.retain(|_, used| {
        used.retain(|used| !std::ptr::eq(used.provider.as_ptr(), provider));
        !used.is_empty()
    });
    drop(chats);
    changed();
}

/// The application `id` as `session` last used it.
pub(super) fn application(session: &str, id: &str) -> Option<Application> {
    let chats = USED.lock().unwrap();
    let mut used = chats.used.get(session)?.iter();
    used.find(|used| used.application.id() == id)
        .map(|used| used.application.clone())
}

/// The applications of `session`, as `cuaAccess/sessionApps` sends them, and
/// when the next one stops being active by itself.
pub(super) fn list(session: &str, now: Instant) -> (Value, Option<Instant>) {
    let chats = USED.lock().unwrap();
    let mut expires: Option<Instant> = None;
    let apps = chats.used.get(session).into_iter().flatten().map(|used| {
        let mut status = "inactive";
        for operator in used.operators.values() {
            let Some(agent) = operator
                .agent
                .upgrade()
                .filter(|agent| !agent.is_disposed())
            else {
                continue;
            };
            let until = operator.last + ACTIVE;
            if agent.active_turn().is_some() && (operator.going > 0 || now < until) {
                status = "running";
                if operator.going == 0 {
                    expires = Some(expires.map_or(until, |at| at.min(until)));
                }
            } else if status == "inactive" {
                status = "done";
            }
        }
        json!({
            "appId": used.application.id(),
            "appName": used.application.name,
            "lastUsedAt": used.at,
            "status": status,
        })
    });
    (apps.collect(), expires)
}

/// The applications of one chat, for as long as someone looks.
pub struct Follower {
    session: String,
    changes: watch::Receiver<()>,
    told: Option<Value>,
}

/// Follow the applications of `session`. Works before the first one is used,
/// and while computer use is switched off.
#[must_use]
pub fn follow(session: String) -> Follower {
    Follower {
        session,
        changes: CHANGED.subscribe(),
        told: None,
    }
}

impl Follower {
    /// The whole list at once, and then each time it is a different one.
    pub async fn next(&mut self) -> Value {
        loop {
            self.changes.borrow_and_update();
            let (apps, expires) = list(&self.session, Instant::now());
            if self.told.as_ref() != Some(&apps) {
                self.told = Some(apps.clone());
                return apps;
            }
            let expired = async {
                match expires {
                    Some(at) => tokio::time::sleep_until(at.into()).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = self.changes.changed() => {}
                () = expired => {}
            }
        }
    }
}
