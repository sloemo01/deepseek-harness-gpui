use super::*;
use dsh_core::events::validate_event_sequence;
use dsh_core::ids::SessionSeq;
use dsh_session_session_persistence_jsonl::{
    JsonlCompression, encode_event_lines,
    units::u020b::{compress_zstd_frame, scan_zstd_frames},
};

fn event(seq: usize, kind: &str, surface: bool, sources: Option<Vec<usize>>) -> EventEnvelope {
    EventEnvelope {
        kind: kind.into(),
        seq: SessionSeq::try_from(seq as u64).unwrap(),
        time: seq as i64,
        data: json!({ "turn": 1, "text": format!("event {seq}") }).into(),
        ignorable: None,
        surface_op: surface.then(|| json!("append")),
        source_event_seqs: sources.map(|sources| json!(sources)),
    }
}

/// A chat of `turns` turns with three steps each. Every fifth turn starts with
/// a message that cites `back` events before it, as a summary does.
fn chat(turns: usize, back: usize) -> Vec<EventEnvelope> {
    let mut events = Vec::new();
    let mut add = |kind: &str, surface: bool, back: usize| {
        let seq = events.len();
        let sources = (back > 0 && seq > 0).then(|| (seq.saturating_sub(back)..seq).collect());
        events.push(event(seq, kind, surface, sources));
    };
    for turn in 0..turns {
        add("turn/start", false, 0);
        add("user/message", true, if turn % 5 == 4 { back } else { 0 });
        for _ in 0..3 {
            add("step/start", false, 0);
            add("assistant/message", true, 0);
            add("tool/result", true, 0);
            add("step/end", false, 0);
        }
        add("turn/end", false, 0);
    }
    events
}

async fn stored(
    events: &[EventEnvelope],
    configure: impl FnOnce(&mut CoreSessionHeader),
) -> JsonlSessionPersistence {
    let root =
        std::env::temp_dir().join(format!("dsh-newest-page-{}", uuid::Uuid::new_v4().simple()));
    let store = JsonlSessionPersistence::open_root(&root, JsonlCompression::Zstd).unwrap();
    let mut header = CoreSessionHeader::new(CoreSessionId::from("chat"), 1);
    header.cwd = Some("/tmp".into());
    configure(&mut header);
    let handle = store.create(header, Default::default()).await.unwrap();
    for part in events.chunks(4) {
        handle.append(part).await.unwrap();
    }
    handle.close().await.unwrap();
    store
}

fn request(value: Value) -> SessionPageRequest {
    let mut request = json!({ "address": { "kind": "session", "sessionId": "chat" } });
    request
        .as_object_mut()
        .unwrap()
        .extend(value.as_object().unwrap().clone());
    serde_json::from_value(request).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_from_the_end_of_a_log_is_that_of_the_whole_log() {
    let mut from_the_end = 0;
    for (turns, back) in [(1, 0), (6, 3), (40, 30), (200, 0), (200, 700), (200, 9_000)] {
        let events = chat(turns, back);
        validate_event_sequence(&events, SessionSeq::try_from(0).unwrap()).unwrap();
        let store = stored(&events, |_| {}).await;
        for options in [
            json!({}),
            json!({ "maxMessages": 1 }),
            json!({ "maxMessages": 500, "turnWindow": { "minMessages": 50, "minTurns": 2 } }),
            json!({ "maxMessages": 60, "turnWindow": { "minMessages": 5, "minTurns": 90 } }),
            json!({ "maxMessages": 100_000 }),
        ] {
            let request = request(options.clone());
            let page = newest_stored_page(&store, &request).expect("a whole log");
            let expected = history_page(&request, &events).unwrap();
            let name = format!("{turns} turns, {back} back, {options}");
            assert_eq!(encode(&page).unwrap(), encode(&expected).unwrap(), "{name}");
            from_the_end += usize::from(page.has_more);
        }
    }
    assert!(
        from_the_end > 12,
        "{from_the_end} pages did not need the start"
    );
}

#[tokio::test]
async fn a_page_cut_inside_one_long_turn_carries_its_real_start_and_accounting_prefix() {
    let mut events = vec![event(0, "turn/start", false, None)];
    for step in 1..=100 {
        for kind in ["step/start", "assistant/message", "tool/result", "step/end"] {
            let mut row = event(events.len(), kind, matches!(kind, "assistant/message" | "tool/result"), None);
            row.data = match kind {
                "assistant/message" => json!({
                    "turn": 1, "step": step, "message": {"content": "not in the prefix"},
                    "usage": {"inputTokens": 10, "outputTokens": 2, "totalTokens": 12}
                }),
                _ => json!({"turn": 1, "step": step}),
            }.into();
            events.push(row);
        }
    }
    events.push(event(events.len(), "turn/end", false, None));
    let store = stored(&events, |_| {}).await;
    let tail = request(json!({"maxMessages": 2}));
    let fast = encode(newest_stored_page(&store, &tail).expect("a cold tail page")).unwrap();
    assert_eq!(fast, encode(history_page(&tail, &events).unwrap()).unwrap());
    let opening = &fast["openingTurn"];
    assert_eq!((opening["turn"].as_u64(), opening["startSeq"].as_u64()), (Some(1), Some(0)));
    assert_eq!(opening["startedAt"], 0);
    assert_eq!(opening["usagePrefix"][0]["type"], "turn/start");
    assert_eq!(opening["usagePrefix"].as_array().unwrap().len(), 296);
    assert!(!opening.to_string().contains("not in the prefix"));
    assert_eq!(fast["records"].as_array().unwrap().len(), 8);

    let earlier = request(json!({"beforeSeq": 394, "maxMessages": 2, "knownTurnStart": 0}));
    let page = encode(stored_history_window(&store, &earlier).expect("the older page")).unwrap();
    assert_eq!(page, encode(history_page(&earlier, &events).unwrap()).unwrap());
    assert!(page.get("openingTurn").is_none(), "the client can reuse its earlier accounting baseline");

    let whole = request(json!({"maxMessages": 500}));
    let full = encode(history_page(&whole, &events).unwrap()).unwrap();
    assert!(full.get("openingTurn").is_none(), "old readers get the original fields at a turn boundary");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_newest_page_of_a_top_level_chat_comes_from_the_end() {
    let events = chat(20, 0);
    let store = stored(&events, |_| {}).await;
    for options in [json!({ "throughSeq": 40 }), json!({ "beforeSeq": 40 })] {
        assert!(newest_stored_page(&store, &request(options)).is_none());
    }
    let mut other = request(json!({}));
    other.address =
        serde_json::from_value(json!({ "kind": "session", "sessionId": "none" })).unwrap();
    assert!(newest_stored_page(&store, &other).is_none());

    let without_folder = stored(&events, |header| header.cwd = None).await;
    assert!(newest_stored_page(&without_folder, &request(json!({}))).is_none());
    let subagent = stored(&events, |header| {
        header.origin = Some(CoreOrigin::Subagent);
        header.parent_session = Some(CoreSessionId::from("parent"));
        header.delegation_depth = Some(1);
    })
    .await;
    assert!(newest_stored_page(&subagent, &request(json!({}))).is_none());
}

async fn check_old_damage(unknown_event: bool) {
    let root = tempfile::tempdir().unwrap();
    let backend = BrowserBackend::open(root.path()).await.unwrap();
    let id = CoreSessionId::from("chat");
    let mut header = CoreSessionHeader::new(id.clone(), 1);
    header.cwd = Some(root.path().display().to_string());
    let events = chat(32, 0);
    let handle = backend.persistence.create(header.clone(), Default::default()).await.unwrap();
    for group in events.chunks(4) {
        handle.append(group).await.unwrap();
    }
    handle.close().await.unwrap();
    let path = backend.persistence.locate(&header).unwrap().path;
    let mut bytes = std::fs::read(&path).unwrap();
    let scan = scan_zstd_frames(&bytes, None).unwrap();
    assert!(scan.frames.len() > 65);
    let damaged = if unknown_event {
        let mut first = events[..4].to_vec();
        first[0].kind = "future-required/event".into();
        format!("{}\n", encode_event_lines(&first).unwrap())
    } else {
        "this is not a JSON record\n".into()
    };
    let first = &scan.frames[1];
    bytes.splice(first.start..first.end, compress_zstd_frame(damaged.as_bytes()).unwrap());
    std::fs::write(&path, &bytes).unwrap();

    let newest = backend.session_events(request(json!({
        "maxMessages": 500, "turnWindow": { "minMessages": 50, "minTurns": 2 }
    }))).await.expect("the latest page does not decode the first frame");
    assert_eq!(newest["cursor"], events.len() - 1);
    assert_eq!(newest["hasMore"], true);
    let first = newest["records"][0]["event"]["seq"].as_u64().unwrap();
    assert!(first > 4);

    let full = backend.read_session("chat").await.unwrap_err();
    let follow = |activate| serde_json::from_value(json!({
        "address": {"kind": "session", "sessionId": "chat"}, "activate": activate
    })).unwrap();
    let passive = backend.session_follow_stream(follow(false)).await.err().expect("follow reads the entire log");
    let active = backend.session_follow_stream(follow(true)).await.err().expect("the chat cannot be activated");
    let older = backend.session_events(request(json!({"beforeSeq": first, "maxMessages": 500}))).await.unwrap_err();
    let prompt = serde_json::from_value(json!({
        "sessionId": "chat", "requestId": "fixture-send", "mode": "queue",
        "content": [{"type": "text", "text": "do not write this"}]
    })).unwrap();
    let error = backend.session_prompt(prompt, None).await.unwrap_err();
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "no path changes the damaged log");
    assert!(backend.runtime.materialized_session(&id).is_none());

    let expected = if unknown_event { "not marked ignorable" } else { "unparsable committed event" };
    assert!(full.message.contains(expected), "{}", full.message);
    assert_eq!(passive.message, full.message);
    assert!(active.message.contains(&full.message), "{}", active.message);
    assert!(error.message.contains(&full.message), "the prompt reports the cause: {}", error.message);
    assert_eq!(older.message, full.message, "an older page reports the damage, not a missing chat");
    assert_eq!(older.code, full.code);
    assert_eq!(full.code, "session/read-failed");
}

#[tokio::test]
async fn damaged_history_keeps_the_newest_page_but_refuses_a_bad_line_on_full_reads() {
    check_old_damage(false).await;
}

#[tokio::test]
async fn damaged_history_keeps_the_newest_page_but_refuses_an_unknown_required_event() {
    check_old_damage(true).await;
}

#[tokio::test]
async fn an_older_page_and_a_single_result_do_not_decode_unrelated_frames() {
    let root = tempfile::tempdir().unwrap();
    let backend = BrowserBackend::open(root.path()).await.unwrap();
    let id = CoreSessionId::from("chat");
    let mut header = CoreSessionHeader::new(id.clone(), 1);
    header.cwd = Some(root.path().display().to_string());
    let events = chat(100, 0);
    let handle = backend.persistence.create(header.clone(), Default::default()).await.unwrap();
    for group in events.chunks(4) {
        handle.append(group).await.unwrap();
    }
    handle.close().await.unwrap();
    let path = backend.persistence.locate(&header).unwrap().path;
    let mut bytes = std::fs::read(&path).unwrap();
    let scan = scan_zstd_frames(&bytes, None).unwrap();
    let old = scan.frames[1];
    bytes.splice(old.start..old.end, compress_zstd_frame(b"not a committed event\n").unwrap());
    std::fs::write(&path, &bytes).unwrap();

    let seq = 803;
    assert_eq!(events[seq].kind, "tool/result");
    let value = backend.session_events(request(json!({"atSeq": seq}))).await.unwrap();
    assert_eq!(value["cursor"], seq);
    assert_eq!(value["records"].as_array().unwrap().len(), 1);
    assert_eq!(value["records"][0]["event"], encode(wire_event(&events[seq])).unwrap());

    let older = request(json!({"beforeSeq": 907, "maxMessages": 8}));
    assert_eq!(backend.session_events(older.clone()).await.unwrap(), encode(history_page(&older, &events).unwrap()).unwrap());
    assert_eq!(backend.read_session("chat").await.unwrap_err().code, "session/read-failed");
    assert!(backend.runtime.materialized_session(&id).is_none(), "the bounded reads did not activate the chat");
}
