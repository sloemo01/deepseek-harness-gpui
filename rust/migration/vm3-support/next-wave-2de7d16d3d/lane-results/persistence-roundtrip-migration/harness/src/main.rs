use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId, SessionLogOffset, SessionSeq};
use dsh_core::session_header::SessionHeader;
use dsh_session_session_persistence::{
    ParentForkSource, SessionAccess, SessionFormatStatus, SessionPersistence,
    SessionPersistenceCreateOptions, SessionPersistenceError,
};
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_session_session_persistence_jsonl::{JsonlCompression, generation_log_path};
use dsh_session_session_persistence_sqlite::FrameCompression;
use dsh_session_session_persistence_sqlite::units::u027c::lease::NoopSessionLease;
use dsh_session_session_persistence_sqlite::units::u027c::sqlite::{SqliteStore, SqliteStoreOptions};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn event(seq: u64) -> EventEnvelope {
    EventEnvelope {
        kind: "turn/start".into(),
        seq: SessionSeq::try_from(seq).unwrap(),
        time: 100 + seq as i64,
        data: json!({"turn": seq}),
        ignorable: None,
        surface_op: None,
        source_event_seqs: None,
    }
}

fn marker(seq: u64) -> EventEnvelope {
    EventEnvelope {
        kind: "session/end-seed".into(),
        seq: SessionSeq::try_from(seq).unwrap(),
        time: 100 + seq as i64,
        data: json!({"inherited": true}),
        ignorable: None,
        surface_op: None,
        source_event_seqs: None,
    }
}

fn seeded_header(id: &str, parent: &str) -> SessionHeader {
    let mut header = SessionHeader::new(SessionId::from(id), 200);
    header.is_seeded = true;
    header.parent_session = Some(SessionId::from(parent));
    header
}

fn seqs(events: &[EventEnvelope]) -> Vec<u64> {
    events.iter().map(|event| event.seq.get()).collect()
}

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dsh-persistence-probe-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

async fn jsonl_roundtrip_resume_fork(root: &Path) -> Result<Value, String> {
    let service = JsonlSessionPersistence::open_root(root, JsonlCompression::Zstd)
        .map_err(|error| error.to_string())?;
    let parent = SessionHeader::new(SessionId::from("jsonl-parent"), 100);
    let writer = service
        .create(parent.clone(), SessionPersistenceCreateOptions::default())
        .await
        .map_err(|error| error.to_string())?;
    writer.append(&[event(0), event(1)]).await.map_err(|error| error.to_string())?;
    writer.flush().await.map_err(|error| error.to_string())?;
    writer.close().await.map_err(|error| error.to_string())?;

    let resumed = service
        .open(&parent.id, SessionAccess::Write)
        .await
        .map_err(|error| error.to_string())?;
    resumed.append(&[event(2)]).await.map_err(|error| error.to_string())?;
    resumed.close().await.map_err(|error| error.to_string())?;
    let reader = service
        .open(&parent.id, SessionAccess::Read)
        .await
        .map_err(|error| error.to_string())?;
    let parent_read = reader.read(0, None).await.map_err(|error| error.to_string())?;
    reader.close().await.map_err(|error| error.to_string())?;

    let child_header = seeded_header("jsonl-child", "jsonl-parent");
    let fork_events = vec![event(0), event(1), marker(2), event(3)];
    let child = service
        .create(
            child_header.clone(),
            SessionPersistenceCreateOptions {
                inherited_event_count: Some(SessionLogOffset::try_from(2).unwrap()),
                parent_source: Some(ParentForkSource {
                    session_id: parent.id.clone(),
                    end_seq: SessionLogOffset::try_from(2).unwrap(),
                    events: fork_events,
                }),
            },
        )
        .await
        .map_err(|error| error.to_string())?;
    child.flush().await.map_err(|error| error.to_string())?;
    let child_read_create = child.read(0, None).await.map_err(|error| error.to_string())?;
    child.close().await.map_err(|error| error.to_string())?;
    let child_reopened = service
        .open(&child_header.id, SessionAccess::Read)
        .await
        .map_err(|error| error.to_string())?;
    let child_read_reopened = child_reopened.read(0, None).await.map_err(|error| error.to_string())?;
    let child_inherited = child_reopened.inherited_event_count().get();
    child_reopened.close().await.map_err(|error| error.to_string())?;

    Ok(json!({
        "parentSeqsAfterResume": seqs(&parent_read.events),
        "forkSeqsAtCreate": seqs(&child_read_create.events),
        "forkSeqsAfterReopen": seqs(&child_read_reopened.events),
        "forkInheritedEventCount": child_inherited,
        "roundtripOk": seqs(&parent_read.events) == vec![0, 1, 2]
            && seqs(&child_read_reopened.events) == vec![0, 1, 2, 3]
            && child_inherited == 2,
    }))
}

fn sqlite_options(root: &Path) -> SqliteStoreOptions {
    SqliteStoreOptions {
        path: root.join(".segments").join("sessions.sqlite"),
        legacy_root: root.to_path_buf(),
        compression: FrameCompression::Zstd,
        frame_events: 2,
        publish: Arc::new(|_| Box::pin(async { Ok(()) })),
        acquire_creation_lease: Arc::new(|_| {
            Box::pin(async { Ok(Box::new(NoopSessionLease) as Box<dyn dsh_session_session_persistence_sqlite::units::u027c::lease::SessionLease>) })
        }),
        report: Arc::new(|_, _| {}),
    }
}

async fn sqlite_roundtrip_resume_fork(root: &Path) -> Result<Value, String> {
    let service = SqliteStore::new(sqlite_options(root));
    service.start().await.map_err(|error| error.to_string())?;
    let parent = SessionHeader::new(SessionId::from("sqlite-parent"), 100);
    let writer = service
        .create(parent.clone(), SessionPersistenceCreateOptions::default())
        .await
        .map_err(|error| error.to_string())?;
    writer.append(&[event(0), event(1)]).await.map_err(|error| error.to_string())?;
    writer.flush().await.map_err(|error| error.to_string())?;
    writer.close().await.map_err(|error| error.to_string())?;

    let resumed = service
        .open(&parent.id, SessionAccess::Write)
        .await
        .map_err(|error| error.to_string())?;
    resumed.append(&[event(2)]).await.map_err(|error| error.to_string())?;
    resumed.close().await.map_err(|error| error.to_string())?;
    let reader = service
        .open(&parent.id, SessionAccess::Read)
        .await
        .map_err(|error| error.to_string())?;
    let parent_read = reader.read(0, None).await.map_err(|error| error.to_string())?;
    reader.close().await.map_err(|error| error.to_string())?;

    let child_header = seeded_header("sqlite-child", "sqlite-parent");
    let fork_events = vec![event(0), event(1), marker(2), event(3)];
    let child = service
        .create(
            child_header.clone(),
            SessionPersistenceCreateOptions {
                inherited_event_count: Some(SessionLogOffset::try_from(2).unwrap()),
                parent_source: Some(ParentForkSource {
                    session_id: parent.id.clone(),
                    end_seq: SessionLogOffset::try_from(2).unwrap(),
                    events: fork_events,
                }),
            },
        )
        .await
        .map_err(|error| error.to_string())?;
    child.flush().await.map_err(|error| error.to_string())?;
    let child_read_create = child.read(0, None).await.map_err(|error| error.to_string())?;
    child.close().await.map_err(|error| error.to_string())?;
    let child_reopened = service
        .open(&child_header.id, SessionAccess::Read)
        .await
        .map_err(|error| error.to_string())?;
    let child_read_reopened = child_reopened.read(0, None).await.map_err(|error| error.to_string())?;
    let child_inherited = child_reopened.inherited_event_count().get();
    child_reopened.close().await.map_err(|error| error.to_string())?;
    let list_count = service.list().await.map_err(|error| error.to_string())?.len();

    Ok(json!({
        "parentSeqsAfterResume": seqs(&parent_read.events),
        "forkSeqsAtCreate": seqs(&child_read_create.events),
        "forkSeqsAfterReopen": seqs(&child_read_reopened.events),
        "forkInheritedEventCount": child_inherited,
        "listCount": list_count,
        "roundtripOk": seqs(&parent_read.events) == vec![0, 1, 2]
            && seqs(&child_read_reopened.events) == vec![0, 1, 2, 3]
            && child_inherited == 2
            && list_count == 2,
    }))
}

async fn jsonl_historical_generation(root: &Path) -> Result<Value, String> {
    let service = JsonlSessionPersistence::open_root(root, JsonlCompression::None)
        .map_err(|error| error.to_string())?;
    let id = SessionId::from("legacy-v3");
    let path = generation_log_path(root, None, &id, 3, JsonlCompression::None)
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| error.to_string())?;
    std::fs::write(
        &path,
        "{\"version\":3,\"id\":\"legacy-v3\",\"createdAt\":100,\"isSeeded\":false,\"delegationDepth\":0}\n",
    )
    .map_err(|error| error.to_string())?;

    let stat = service.stat(&id).await.map_err(|error| error.to_string())?;
    let list = service.list().await.map_err(|error| error.to_string())?;
    let open_error = match service.open(&id, SessionAccess::Read).await {
        Ok(_) => "unexpectedly opened".to_owned(),
        Err(SessionPersistenceError::FormatUnsupported { message, .. }) => message,
        Err(error) => format!("unexpected error variant: {error}"),
    };
    Ok(json!({
        "statFormatStatus": stat.as_ref().and_then(|snapshot| snapshot.format_status).map(|status| format!("{status:?}")),
        "listFormatStatuses": list.iter().map(|snapshot| snapshot.format_status.map(|status| format!("{status:?}"))).collect::<Vec<_>>(),
        "openError": open_error,
        "migrationRefused": open_error.contains("historical migration requires the Session format catalog integration hook"),
        "headerOnlyMigrationRequired": stat.as_ref().and_then(|snapshot| snapshot.format_status) == Some(SessionFormatStatus::MigrationRequired),
    }))
}

#[tokio::main]
async fn main() {
    let base = temp_root("root");
    let jsonl = jsonl_roundtrip_resume_fork(&base.join("jsonl")).await;
    let sqlite = sqlite_roundtrip_resume_fork(&base.join("sqlite")).await;
    let historical = jsonl_historical_generation(&base.join("historical")).await;
    let output = json!({
        "base": base,
        "jsonl": jsonl,
        "sqlite": sqlite,
        "jsonlHistoricalGeneration": historical,
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
}
