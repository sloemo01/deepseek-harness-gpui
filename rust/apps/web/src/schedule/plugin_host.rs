//! The plugin host's `@deepseek-ai/dsh-schedule` row: whether it owns the
//! stored tasks, and waking it when one of them is due.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JsHostServiceHandler, worker_idle_signals};
use dsh_schedule_schedule::units::u024b::{decode_schedule_task, next_delivery_at};
use dsh_vendor_loader::units::u101b::activation::{ActivationKind, ActivationRecord};
use dsh_vendor_loader::units::u101b::{LIVE_LOADER_SERVICE_KEY, LiveLoader};

const PACKAGE: &str = "@deepseek-ai/dsh-schedule";
/// The row's default `newSessionIntervalSeconds`.
const NEW_SESSION_INTERVAL_MS: i64 = 60_000;
/// Longest single wait of a [`TaskAlarm`]: a timer stands still while the
/// computer sleeps, so the clock is read again after this.
const ALARM_STEP: Duration = Duration::from_secs(60);

/// Tells which of the two schedulers owns the stored tasks. The plugin host's
/// row and this Host's service each keep a copy of all of them, so only one may
/// deliver and write. The row has them from when it first runs until the app
/// ends, even if it stops before: this Host's copy is out of date by then.
#[derive(Clone)]
pub struct ScheduleRow(Arc<RowState>);

struct RowState {
    runs: Box<dyn Fn() -> bool + Send + Sync>,
    ran: AtomicBool,
    /// The home below which the row stores the tasks; `None` for this Host's.
    home: Option<PathBuf>,
}

impl ScheduleRow {
    pub fn new(runs: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self::stored_in(None, runs)
    }

    fn stored_in(home: Option<PathBuf>, runs: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(RowState {
            runs: Box::new(runs),
            ran: AtomicBool::new(false),
            home,
        }))
    }

    /// The row of a booted profile, which may also start or stop later. The
    /// plugin host stores its tasks below `home`, the `DSH_HOME` it runs with.
    pub fn of_profile(services: &WeakServices, home: Option<PathBuf>) -> Option<Self> {
        let live = services.get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY)?;
        let services = services.clone();
        let row = Self::stored_in(home, move || {
            services
                .get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY)
                .is_some_and(|live| live.rows().activations().iter().any(is_schedule_row))
        });
        let started = row.clone();
        live.on_reconciled(move |_| {
            started.owns_tasks();
        });
        Some(row)
    }

    /// Whether the row runs now.
    fn runs(&self) -> bool {
        (self.0.runs)()
    }

    /// Whether the stored tasks are the row's for the rest of this run.
    pub fn owns_tasks(&self) -> bool {
        self.0.ran.load(Ordering::SeqCst)
            || (self.runs() && {
                self.0.ran.store(true, Ordering::SeqCst);
                true
            })
    }
}

fn is_schedule_row(row: &ActivationRecord) -> bool {
    row.name == PACKAGE && matches!(row.kind, ActivationKind::Legacy { .. })
}

/// Starts a plugin worker that stopped while the app was idle when the next
/// task is due. The row's own timer ends with the worker.
pub(crate) struct TaskAlarm {
    file: PathBuf,
    row: ScheduleRow,
    wake: fn(),
    waiting: Mutex<Option<tokio::task::AbortHandle>>,
}

impl TaskAlarm {
    pub(crate) fn new(state_root: &Path, row: ScheduleRow) -> Self {
        let file = super::tasks_file(row.0.home.as_deref().unwrap_or(state_root));
        Self::waking(file, row, worker_idle_signals::prewarm)
    }

    fn waking(file: PathBuf, row: ScheduleRow, wake: fn()) -> Self {
        Self {
            file,
            row,
            wake,
            waiting: Mutex::new(None),
        }
    }
}

#[async_trait]
impl JsHostServiceHandler for TaskAlarm {
    async fn call(&self, _service: &str, _params: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn worker_suspended(&self) {
        let mut waiting = self.waiting.lock().expect("task alarm poisoned");
        if let Some(previous) = waiting.take() {
            previous.abort();
        }
        if !self.row.runs() {
            return;
        }
        let (file, wake) = (self.file.clone(), self.wake);
        let alarm = tokio::spawn(async move {
            let Some(due) = next_due(file, now_ms()).await else {
                return;
            };
            while let Ok(left) = u64::try_from(due - now_ms())
                && left > 0
            {
                tokio::time::sleep(Duration::from_millis(left).min(ALARM_STEP)).await;
            }
            wake();
        });
        *waiting = Some(alarm.abort_handle());
    }
}

/// When the first stored task after `now` is due. One due before was the
/// running row's to deliver, and starting the worker again would not help it.
async fn next_due(file: PathBuf, now: i64) -> Option<i64> {
    let stored = tokio::fs::read(file).await.ok()?;
    let stored: Value = serde_json::from_slice(&stored).ok()?;
    stored
        .pointer("/tables/tasks")?
        .as_object()?
        .values()
        .filter_map(due_at)
        .filter(|due| *due > now)
        .min()
}

fn due_at(task: &Value) -> Option<i64> {
    let mut task = task.clone();
    // Version 3 says in `destination` where a new chat starts. The time does not depend on it.
    if let Some(create) = task.pointer_mut("/target/create").and_then(Value::as_object_mut) {
        create.remove("destination");
    }
    next_delivery_at(&decode_schedule_task(&task).ok()?, NEW_SESSION_INTERVAL_MS)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
#[path = "plugin_host_tests.rs"]
mod tests;
