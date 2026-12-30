use super::*;
use crate::session_state::BackendStateRuntime;
use dsh_api_session_controller::units::u002::history;
use dsh_api_session_controller::units::u002::lifecycle::CancellationToken;
use dsh_api_session_controller::units::u002::live::core_event_to_wire;
use dsh_api_session_controller::units::u002::state::SessionStateRuntime as _;
use dsh_api_session_controller::units::u002::wire::SessionWaitOutput;
use dsh_core::ids::SessionSeq;
use dsh_prelude::serde_json::json;
use dsh_prelude::tokio;
use dsh_session_session_persistence::SessionPersistence;
use std::sync::atomic::Ordering;

fn row(seq: usize, kind: &str, surface: bool, data: Value) -> EventEnvelope {
    EventEnvelope {
        kind: kind.into(),
        seq: SessionSeq::try_from(seq as u64).unwrap(),
        time: seq as i64,
        data: data.into(),
        ignorable: None,
        surface_op: surface.then(|| json!("append")),
        source_event_seqs: None,
    }
}

/// A stored chat that is not open, with one presented file and `answers` answers.
async fn stored(root: &std::path::Path, answers: usize) -> (Arc<BrowserBackend>, String, usize) {
    let backend = BrowserBackend::open(root).await.unwrap();
    let id = format!("slim-{}", uuid::Uuid::new_v4().simple());
    let mut header = CoreSessionHeader::new(CoreSessionId::from(id.as_str()), 1);
    header.cwd = Some(root.display().to_string());
    std::fs::write(root.join("made.txt"), "made").unwrap();
    let mut rows = vec![
        row(0, "turn/start", false, json!({"turn":1})),
        row(
            1,
            "user/message",
            true,
            json!({"turn":1,"id":"prompt","source":{"kind":"user"},
            "role":"user","content":[{"type":"text","text":"Make a file."}]}),
        ),
        row(
            2,
            "deliverables/presented",
            false,
            json!({"files":[{"path":"made.txt"}]}),
        ),
    ];
    for step in 1..=answers {
        let seq = rows.len();
        rows.push(row(seq, "step/start", false, json!({"turn":1,"step":step})));
        rows.push(row(
            seq + 1,
            "assistant/message",
            true,
            json!({"turn":1,"step":step,"stream":[],"message":{
            "role":"assistant","id":format!("reply-{step}"),
            "source":{"kind":"model","provider":"fixture","model":"fixture"},
            "content":[{"type":"text","text":format!("answer {step}")}]}}),
        ));
        rows.push(row(
            seq + 2,
            "step/end",
            false,
            json!({"turn":1,"step":step}),
        ));
    }
    rows.push(row(
        rows.len(),
        "turn/end",
        false,
        json!({"turn":1,"reason":{"kind":"completed"}}),
    ));
    let handle = backend
        .persistence
        .create(header, Default::default())
        .await
        .unwrap();
    handle.append(&rows).await.unwrap();
    handle.close().await.unwrap();
    (backend, id, rows.len())
}

/// What the callers that need one small fact are told.
async fn facts(
    backend: &BrowserBackend,
    id: &str,
) -> (
    std::path::PathBuf,
    usize,
    Option<String>,
    i64,
    SessionWaitOutput,
) {
    backend.require_session(id).await.unwrap();
    let presented = backend.presented_file_path(id, 2, 0).await.unwrap();
    let count = backend
        .with_session(id, |_, events| events.len())
        .await
        .unwrap();
    let cwd = backend.session_header(id).await.unwrap().cwd;
    let runtime = BackendStateRuntime::new(backend, backend.state_invalidation_hub().subscribe());
    let cancel = CancellationToken::new();
    let cursor = runtime.read_state(id, &cancel).await.unwrap().cursor;
    let output = runtime
        .assistant_output(id, 3, cursor, 2, &cancel)
        .await
        .unwrap();
    (presented, count, cwd, cursor, output)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_chat_answers_like_a_closed_one_without_a_copy_of_its_log() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, count) = stored(root.path(), 6).await;
    let closed = facts(&backend, &id).await;
    assert_eq!(closed.1, count);
    assert_eq!(closed.3, count as i64 - 1);
    assert_eq!(closed.4.records.len(), 2);
    assert!(closed.4.truncated);

    backend
        .runtime
        .resume_session(&CoreSessionId::from(id.as_str()))
        .await
        .unwrap();
    let count = backend
        .runtime
        .materialized_session(&CoreSessionId::from(id.as_str()))
        .unwrap()
        .len();
    let before = backend.whole_session_reads.load(Ordering::Relaxed);
    let open = facts(&backend, &id).await;
    backend.read_projections(&id).await.unwrap();
    backend
        .refresh_terminal_working_directory(&id)
        .await
        .unwrap();
    assert_eq!(
        backend.whole_session_reads.load(Ordering::Relaxed),
        before,
        "no full backend read for live facts"
    );
    assert_eq!(
        (&open.0, &open.2, &open.4),
        (&closed.0, &closed.2, &closed.4)
    );
    assert_eq!(open.1, count);
    assert_eq!(open.3, count as i64 - 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pieces_of_a_long_open_chat_are_its_whole_log() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, _) = stored(root.path(), 900).await;
    assert!(backend.open_pieces(&id).is_none(), "a closed chat has none");
    backend
        .runtime
        .resume_session(&CoreSessionId::from(id.as_str()))
        .await
        .unwrap();
    let open = backend
        .runtime
        .materialized_session(&CoreSessionId::from(id.as_str()))
        .unwrap();
    let pieces = backend.open_pieces(&id).unwrap();
    let prefix = open.events();
    open.append(dsh_core_session::units::u023a::SessionEventInput {
        kind: "session/title".into(),
        data: json!({"title": "new title", "source": {"kind": "user"}}),
        time: None,
        surface_op: None,
        source_event_seqs: None,
        ignorable: None,
    })
    .unwrap();
    let pieces: Vec<_> = pieces.collect();
    assert!(pieces.len() > 1 && pieces.iter().all(|piece| piece.len() <= PIECE));
    assert_eq!(
        pieces.concat(),
        prefix,
        "a read does not pick up a later append between pieces"
    );
    assert_eq!(open.len(), prefix.len() + 1);
}

#[tokio::test]
async fn a_missing_chat_is_answered_as_before() {
    let root = tempfile::tempdir().unwrap();
    let backend = BrowserBackend::open(root.path()).await.unwrap();
    let full = backend.read_session("absent").await.unwrap_err();
    let small = backend.with_session("absent", |_, _| ()).await.unwrap_err();
    assert_eq!(small, full);
    assert_eq!(backend.session_header("absent").await.unwrap_err(), full);
    assert_eq!(backend.require_session("absent").await.unwrap_err(), full);
    assert_eq!(full.code, "session/not-found");
}

#[tokio::test]
async fn metadata_reads_do_not_mistake_a_broken_closed_log_for_a_valid_chat() {
    use dsh_session_session_persistence_jsonl::units::u020b::{
        compress_zstd_frame, scan_zstd_frames,
    };

    let root = tempfile::tempdir().unwrap();
    let (backend, id, _) = stored(root.path(), 1).await;
    let header = backend.session_header(&id).await.unwrap();
    let path = SessionPersistence::locate(&backend.persistence, &header).unwrap().path;
    let mut bytes = std::fs::read(&path).unwrap();
    let data_frame = scan_zstd_frames(&bytes, None).unwrap().frames[1];
    bytes.splice(
        data_frame.start..data_frame.end,
        compress_zstd_frame(b"unparsable event\n").unwrap(),
    );
    std::fs::write(path, bytes).unwrap();

    let full = backend.read_session(&id).await.unwrap_err();
    assert_eq!(full.code, "session/read-failed");
    assert_eq!(backend.session_header(&id).await.unwrap_err(), full);
    assert_eq!(backend.require_session(&id).await.unwrap_err(), full);
    assert_eq!(
        backend.presented_file_path(&id, 2, 0).await.unwrap_err(),
        full
    );
    assert!(backend.runtime.materialized_session(&header.id).is_none());
}

#[tokio::test]
async fn trash_keeps_passive_file_reads_and_refuses_prompting() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, _) = stored(root.path(), 1).await;
    let before = backend.presented_file_path(&id, 2, 0).await.unwrap();
    backend.trash.insert(std::slice::from_ref(&id), 1).unwrap();
    assert_eq!(
        backend.presented_file_path(&id, 2, 0).await.unwrap(),
        before
    );
    let prompt = serde_json::from_value(json!({
        "sessionId": id, "requestId": "fixture-send", "mode": "queue",
        "content": [{ "type": "text", "text": "do not write this" }],
    }))
    .unwrap();
    assert_eq!(
        backend.session_prompt(prompt, None).await.unwrap_err().code,
        "session/trashed"
    );
}

#[tokio::test]
async fn export_keeps_the_full_ordered_log_after_opening_the_chat() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, count) = stored(root.path(), 900).await;
    let closed = backend.session_export_log(&id).await.unwrap();
    assert_eq!(closed["events"].as_array().unwrap().len(), count);
    let open = backend
        .runtime
        .resume_session(&CoreSessionId::from(id.as_str()))
        .await
        .unwrap();
    let (header, events) = (open.header(), open.events());
    let expected = json!({"header": header, "events": events});
    let before = backend.whole_session_reads.load(Ordering::Relaxed);
    let export = backend.session_export_log(&id).await.unwrap();
    assert_eq!(
        serde_json::to_string(&export).unwrap(),
        serde_json::to_string(&expected).unwrap()
    );
    assert_eq!(backend.whole_session_reads.load(Ordering::Relaxed), before);
}

#[test]
fn bounded_wait_output_matches_full_wire_history_at_each_cursor() {
    let events = [
        row(0, "assistant/message", true, json!({"text": "earliest"})),
        row(
            1,
            "assistant/message",
            false,
            json!({"text": "not appended"}),
        ),
        row(2, "tool/result", true, json!({"text": "not an answer"})),
        row(3, "assistant/message", true, json!({"text": "latest"})),
    ];
    let wire: Vec<_> = events.iter().map(core_event_to_wire).collect();
    for after in [i64::MIN, -1, 0, 1, 3, i64::MAX] {
        for through in [i64::MIN, -1, 0, 1, 2, 3] {
            for max in [0, 1, 2, 3] {
                let (records, truncated) = history::assistant_output(&wire, after, through, max);
                let got =
                    crate::session_state::bounded_assistant_output(&events, after, through, max)
                        .unwrap();
                assert_eq!(got, SessionWaitOutput { records, truncated });
            }
        }
    }
    let error = crate::session_state::bounded_assistant_output(&events, -1, 4, 1).unwrap_err();
    assert_eq!(
        error.message,
        "Session history no longer covers the wait cursor"
    );
}
