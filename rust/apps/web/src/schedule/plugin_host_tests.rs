use std::sync::atomic::AtomicUsize;

use super::*;
use dsh_cordis::js_bridge::{EvalScope, JsBridge, NodeJsBridge};
use dsh_vendor_loader::units::u101b::{LegacyModule, LegacyResolver, Registry, activate};
use serde_json::json;

fn row(status: &str, scheduled_at: i64) -> Value {
    json!({
        "record": {
            "id": "one", "kind": "at", "title": "Task", "prompt": "Prompt",
            "scheduledAt": instant(scheduled_at),
        },
        "involvedSessionIds": ["session-a"],
        "status": status,
        "target": { "kind": "session", "sessionId": "session-a" },
        "deliveryHistory": {
            "records": [], "earlierRecordsUnavailable": false, "earlierRecordsPruned": false,
        },
    })
}

fn instant(epoch: i64) -> String {
    chrono::DateTime::from_timestamp_millis(epoch)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

fn store(rows: &[Value]) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("schedule.json");
    let tasks: serde_json::Map<_, _> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let mut row = row.clone();
            row["record"]["id"] = json!(format!("task-{index}"));
            (format!("task-{index}"), row)
        })
        .collect();
    let unit = json!({ "unit": { "name": "schedule", "version": 2 }, "global": null, "tables": { "tasks": tasks } });
    std::fs::write(&file, unit.to_string()).unwrap();
    (folder, file)
}

#[tokio::test]
async fn the_next_due_task_is_the_first_active_one_after_now() {
    let now = 1_800_000_000_000;
    let (_folder, file) = store(&[
        row("active", now - 5),
        row("paused", now + 10),
        row("ended", now + 20),
        row("active", now + 90),
        row("active", now + 40),
    ]);
    assert_eq!(next_due(file.clone(), now).await, Some(now + 40));
    assert_eq!(next_due(file, now + 90).await, None);
    assert_eq!(next_due("/nowhere/schedule.json".into(), now).await, None);
}

#[tokio::test]
async fn a_task_of_every_stored_version_has_its_time_read() {
    let now = 1_800_000_000_000;
    let destinations = [
        json!({ "destination": { "kind": "workspace", "workspaceId": "w" }, "agentPreset": "coder" }),
        json!({ "destination": { "kind": "directory", "cwd": "/project" } }),
        json!({ "destination": { "kind": "default" } }),
        // As versions 1 and 2 wrote it.
        json!({ "cwd": "/project" }),
    ];
    for create in destinations {
        for kind in ["new", "new_once"] {
            let mut task = row("active", now + 40);
            task["target"] = json!({ "kind": kind, "create": create });
            let (_folder, file) = store(&[task]);
            assert_eq!(next_due(file, now).await, Some(now + 40), "{kind} {create}");
        }
    }
    // Version 1 bound a task to its chat beside the record.
    let first = json!({ "record": row("active", now + 40)["record"], "sessionId": "session-a" });
    let (_folder, file) = store(&[first]);
    assert_eq!(next_due(file, now).await, Some(now + 40));
}

/// Without this a task due while the app is idle waits until the app is used
/// again: the worker stops with the row's timer.
#[tokio::test]
async fn a_worker_that_sleeps_is_woken_when_a_task_is_due() {
    static WOKEN: AtomicUsize = AtomicUsize::new(0);
    let wake = || {
        WOKEN.fetch_add(1, Ordering::SeqCst);
    };
    let (_folder, file) = store(&[row("active", now_ms() + 300)]);
    let alarm = TaskAlarm::waking(file.clone(), ScheduleRow::new(|| true), wake);
    // Asleep twice before the task is due: one alarm, not two.
    alarm.worker_suspended();
    alarm.worker_suspended();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(WOKEN.load(Ordering::SeqCst), 0, "not before it is due");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(WOKEN.load(Ordering::SeqCst), 1);
    // The task is past due now, and the worker is left alone.
    alarm.worker_suspended();
    let off = TaskAlarm::waking(
        store(&[row("active", now_ms() + 50)]).1,
        ScheduleRow::new(|| false),
        wake,
    );
    off.worker_suspended();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(WOKEN.load(Ordering::SeqCst), 1);
}

#[test]
fn a_row_that_ran_once_keeps_the_tasks() {
    let running = Arc::new(AtomicBool::new(false));
    let seen = running.clone();
    let row = ScheduleRow::new(move || seen.load(Ordering::SeqCst));
    assert!(!row.owns_tasks());
    running.store(true, Ordering::SeqCst);
    assert!(row.owns_tasks());
    running.store(false, Ordering::SeqCst);
    assert!(row.owns_tasks() && !row.runs());
}

/// Finds every package below one folder.
struct Folder(String);

impl LegacyResolver for Folder {
    fn resolve(&self, _: &str, name: &str) -> dsh_prelude::anyhow::Result<Option<LegacyModule>> {
        Ok(Some(LegacyModule {
            specifier: name.to_owned(),
            base_url: Some(self.0.clone()),
        }))
    }
}

/// The row as the profile's loader reports it: switched on while the app runs,
/// it takes the tasks over at once and keeps them when it is switched off.
#[tokio::test]
async fn a_row_switched_on_later_takes_the_tasks_over() {
    let folder = tempfile::tempdir().unwrap();
    let package = folder.path().join("node_modules/@deepseek-ai/dsh-schedule");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("package.json"),
        r#"{"name":"@deepseek-ai/dsh-schedule","version":"0.0.0","type":"module","main":"index.js"}"#,
    )
    .unwrap();
    std::fs::write(package.join("index.js"), "export function apply() {}\n").unwrap();
    let bridge: Arc<dyn JsBridge> = Arc::new(NodeJsBridge::default());
    let mut registry = Registry::default();
    registry.set_legacy_resolver(Arc::new(Folder(
        folder.path().to_string_lossy().into_owned(),
    )));
    let booted = activate(vec![], &registry, bridge.clone(), EvalScope::default(), &[])
        .await
        .unwrap();
    let home = folder.path().join("home");
    let row = ScheduleRow::of_profile(&booted.runtime.weak_services(), Some(home.clone()))
        .expect("the loader is known");
    assert!(!row.owns_tasks());

    let entry = json!({ "id": "schedule", "name": PACKAGE });
    let change = booted.live.reconcile(vec![entry]).await.unwrap();
    assert_eq!(change.added, ["schedule"], "{:?}", change.warnings);
    assert!(
        row.0.ran.load(Ordering::SeqCst),
        "known without anyone asking"
    );
    booted.live.reconcile(vec![]).await.unwrap();
    assert!(row.owns_tasks() && !row.runs());
    // The row's tasks are in its own home, not below this Host's state.
    let alarm = TaskAlarm::new(folder.path(), row);
    assert_eq!(alarm.file, home.join("storages/schedule.json"));
    let alarm = TaskAlarm::new(folder.path(), ScheduleRow::new(|| true));
    assert_eq!(alarm.file, folder.path().join("storages/schedule.json"));
    booted.runtime.shutdown().await;
    bridge.shutdown().await.unwrap();
}
