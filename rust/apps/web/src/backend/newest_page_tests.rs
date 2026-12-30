use super::*;
use std::time::Instant;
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

#[tokio::test]
async fn a_turn_aligned_page_reads_its_claimed_message_from_an_older_frame() {
    let root = tempfile::tempdir().unwrap();
    let store = JsonlSessionPersistence::open_root(root.path(), JsonlCompression::Zstd).unwrap();
    let mut header = CoreSessionHeader::new(CoreSessionId::from("chat"), 1);
    header.cwd = Some(root.path().display().to_string());
    let handle = store.create(header, Default::default()).await.unwrap();
    let mut events = vec![event(0, "turn/start", false, None)];
    let mut add = |kind: &str, data: Value| {
        let mut row = event(events.len(), kind, kind == "user/message", None);
        row.data = data.into();
        events.push(row);
    };
    add("agent/inbox/spliced", json!({
        "target": "next-turn", "start": 0, "removedCount": 0,
        "inserted": [{"id": "waiting", "source": {"kind": "user", "rpcId": "send"},
            "content": [{"type": "text", "text": "queued before the cut"}]}],
    }));
    for step in 1..=44 {
        add("step/start", json!({"turn": 1, "step": step}));
        add("step/end", json!({"turn": 1, "step": step}));
    }
    add("turn/end", json!({"turn": 1, "reason": {"kind": "completed"}}));
    add("turn/start", json!({"turn": 2}));
    add("agent/inbox/spliced", json!({"target": "next-turn", "start": 0, "removedCount": 1, "inserted": []}));
    add("turn/end", json!({"turn": 2, "reason": {"kind": "aborted"}}));
    add("turn/start", json!({"turn": 3}));
    add("user/message", json!({"id": "new", "role": "user", "source": {"kind": "user"},
        "content": [{"type": "text", "text": "a later prompt"}]}));
    add("turn/end", json!({"turn": 3, "reason": {"kind": "completed"}}));
    let start_seq = events.len() - 6;
    // Each append is one frame; the insertion is before the newest 64 frames.
    for event in &events {
        handle.append(std::slice::from_ref(event)).await.unwrap();
    }
    handle.close().await.unwrap();

    let mut options = json!({"maxMessages": 10, "turnWindow": {"minMessages": 1, "minTurns": 2}});
    let newest_request = request(options.clone());
    validate_history_page_request(&newest_request).unwrap();
    let newest = encode(newest_stored_page(&store, &newest_request).expect("a cold newest page")).unwrap();
    let warm = encode(history_page(&newest_request, &events).unwrap()).unwrap();
    assert_eq!(newest, warm);
    assert_eq!(newest["records"][0]["event"]["seq"], start_seq);
    let opening = &newest["openingTurn"];
    assert_eq!(opening["inboxOnly"], true);
    assert_eq!(opening["startSeq"], start_seq);
    let queued = opening["inboxPrefix"].as_array().unwrap().iter()
        .find(|event| event["seq"] == 1).expect("the earlier insertion");
    assert_eq!(queued["data"]["inserted"][0]["content"][0]["text"], "queued before the cut");

    options["throughSeq"] = (events.len() - 1).into();
    let older_request = request(options);
    validate_history_page_request(&older_request).unwrap();
    let older = encode(stored_history_window(&store, &older_request).expect("a cold older page")).unwrap();
    assert_eq!(older, newest);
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

async fn large_open_fixture(root: &Path) -> (Arc<BrowserBackend>, CoreSessionId, usize, u64) {
    let backend = BrowserBackend::open(root).await.unwrap();
    let id = CoreSessionId::from("chat");
    let mut header = CoreSessionHeader::new(id.clone(), 1);
    header.cwd = Some(root.display().to_string());
    let handle = backend.persistence.create(header.clone(), Default::default()).await.unwrap();
    let make = |seq, kind, surface, data: Value| {
        let mut row = event(seq, kind, surface, None);
        row.data = data.into();
        row
    };
    let mut seq = 2;
    let mut logical = 0;
    let lines: Vec<_> = (1..=256).map(|number| {
        json!({"number":number, "text":format!("{number}: {}", "Synthetic file bytes abcdefghijklmnopqrstuvwxyz. ".repeat(2))})
    }).collect();
    let text = lines.iter().filter_map(|row| row["text"].as_str()).collect::<Vec<_>>().join("\n");
    let start = [
        make(0, "turn/start", false, json!({"turn":1})),
        make(1, "user/message", true, json!({"turn":1,"id":"prompt","source":{"kind":"user"},
            "role":"user","content":[{"type":"text","text":"Read the fixtures."}]})),
    ];
    handle.append(&start).await.unwrap();
    for step in 1..=980 {
        let call_id = format!("call-{step}");
        let rows = [
            make(seq, "step/start", false, json!({"turn":1,"step":step})),
            make(seq + 1, "assistant/message", true, json!({"turn":1,"step":step,"stream":[],"message":{
                "role":"assistant","id":format!("reply-{step}"),"source":{"kind":"model","provider":"fixture","model":"fixture"},
                "content":[{"type":"tool-call","id":call_id,"name":"read","arguments":r#"{"file_path":"fixture.txt"}"#}]}})),
            make(seq + 2, "tool/result", true, json!({"turn":1,"step":step,"name":"read","message":{
                "role":"tool","id":format!("result-{step}"),"toolCallId":call_id,"source":{"kind":"tool","callId":call_id},
                "content":[{"type":"text","text":text}]},
                "meta":{"path":"/fixture.txt","offset":1,"totalLines":256,"lines":lines}})),
            make(seq + 3, "step/end", false, json!({"turn":1,"step":step})),
        ];
        logical += encode_event_lines(&rows).unwrap().len();
        handle.append(&rows).await.unwrap();
        seq += 4;
    }
    handle.append(&[make(seq, "turn/end", false, json!({"turn":1,"reason":{"kind":"completed"}}))]).await.unwrap();
    handle.close().await.unwrap();
    let path = backend.persistence.locate(&header).unwrap().path;
    (backend, id, logical, std::fs::metadata(path).unwrap().len())
}

fn window_request() -> Value {
    json!({"maxMessages":500,"turnWindow":{"minMessages":50,"minTurns":2}})
}

const OPENING_BYTES: usize = 4 << 20;

fn budgeted_window(bytes: usize) -> Value {
    let mut options = window_request();
    options["maxBytes"] = bytes.into();
    options
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_chat_opens_with_the_same_byte_budget_for_page_and_follow() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, logical, _) = large_open_fixture(root.path()).await;
    assert!(logical >= 50 << 20);
    let page = backend.session_events(request(budgeted_window(OPENING_BYTES))).await.unwrap();
    let records = page["records"].as_array().unwrap();
    let bytes = serde_json::to_vec(records).unwrap().len();
    assert!(bytes <= OPENING_BYTES, "the initial record list used {bytes} bytes");
    assert_eq!(page["hasMore"], true);
    assert_eq!(page["openingTurn"]["startSeq"], 0);
    let messages = |records: &[Value]| records.iter().filter(|entry| {
        entry["event"]["type"] == "assistant/message" || entry["event"]["type"] == "user/message"
    }).count();
    assert!(messages(records) >= 50);
    let floor = backend.session_events(request(budgeted_window(2048))).await.unwrap();
    assert_eq!(messages(floor["records"].as_array().unwrap()), 50, "even one oversized message cannot erase the newest 50");
    let mut follow = budgeted_window(OPENING_BYTES);
    follow["address"] = json!({"kind":"session","sessionId":id.as_str()});
    let mut carrier = backend.session_follow_stream(serde_json::from_value(follow).unwrap()).await.unwrap();
    let snapshot = carrier.next().await.unwrap().unwrap().unwrap();
    assert_eq!(snapshot["cursor"], page["cursor"]);
    assert_eq!(snapshot["records"], page["records"]);
    assert_eq!(snapshot["openingTurn"], page["openingTurn"]);
}

#[tokio::test]
async fn an_optional_byte_budget_keeps_the_small_legacy_page() {
    let events = chat(28, 4);
    let store = stored(&events, |_| {}).await;
    let prior = newest_stored_page(&store, &request(window_request())).unwrap();
    let budgeted = newest_stored_page(&store, &request(budgeted_window(OPENING_BYTES))).unwrap();
    assert_eq!(budgeted, prior);
}

#[tokio::test]
async fn two_readers_see_the_same_clipped_claude_trace_and_timeline_after_reconnect() {
    async fn frame(stream: &mut BoxStream<'static, Result<Option<Value>, RemoteFailure>>) -> Value {
        tokio::time::timeout(Duration::from_secs(20), stream.next()).await.unwrap().unwrap().unwrap().unwrap()
    }

    let (backend, id, root) = super::tests::backend_with_session().await;
    backend.projections.register(dsh_session_session_projection::integration::timeline_definition()).unwrap();
    let core_id = CoreSessionId::from(id.as_str());
    let session = backend.runtime.materialized_session(&core_id).unwrap();
    let append = |kind: &str, data: Value, surface: bool| session.append(SessionEventInput {
        kind: kind.into(), data, time: None, surface_op: surface.then(|| json!("append")),
        source_event_seqs: None, ignorable: None,
    }).unwrap();
    let plan = |call: &str, title: &str| append("plugin:timeline/tree", json!({
        "version": 1, "sessionId": id, "callId": call,
        "tree": {"id": "plan", "title": title, "description": "", "tasks": [], "createdAt": 1},
    }), false);
    let seeded = plan("original", "Original plan");
    append("turn/start", json!({"turn": 1}), false);
    let prompt = append("user/message", json!({"id":"prompt", "role":"user", "source":{"kind":"user"},
        "content":[{"type":"text", "text":"Read a synthetic fixture"}]}), true);
    append("step/start", json!({"turn": 1, "step": 1}), false);
    let address = json!({"kind": "session", "sessionId": id});
    let follow = || serde_json::from_value(json!({
        "address": address, "activate": false, "assistantStream": true, "maxMessages": 1,
    })).unwrap();
    let mut first = backend.session_follow_stream(follow()).await.unwrap();
    let mut second = backend.session_follow_stream(follow()).await.unwrap();
    let opening = frame(&mut first).await;
    assert_eq!(frame(&mut second).await, opening);
    assert_eq!(opening["hasMore"], true);
    assert_eq!(opening["records"][0]["event"]["seq"], prompt.seq.get());
    assert_eq!(opening["projections"]["values"]["timeline"]["trees"][0]["title"], "Original plan");

    // Claude's program writes its retry to the same commit stream as ordinary turns.
    let retry = append("llm/retry", json!({"retryId":"fixture-retry", "turn":1, "step":1,
        "provider":"claude-code", "mode":"normal", "policyKey":"claude-code", "retry":1,
        "maxRetries":3, "delayMs":1000, "failure":{"code":"claude-code/api", "message":"fixture busy"},
    }), false);
    let first_retry = frame(&mut first).await;
    assert_eq!(first_retry["event"]["seq"], retry.seq.get());
    assert_eq!(frame(&mut second).await, first_retry);
    drop(second);

    let updated = plan("revised", "Changed on the first reader");
    let answer = append("assistant/message", json!({"turn":1, "step":1, "stream":[], "message":{
        "id":"answer", "role":"assistant", "source":{"kind":"model", "provider":"claude-code", "model":"fixture"},
        "content":[{"type":"text", "text":"Synthetic reply."}],
    }}), true);
    append("step/end", json!({"turn": 1, "step": 1}), false);
    let ended = append("turn/end", json!({"turn":1, "reason":{"kind":"completed"}}), false);
    assert_eq!(frame(&mut first).await["event"]["seq"], updated.seq.get());
    let first_answer = frame(&mut first).await;
    assert_eq!(first_answer["event"]["seq"], answer.seq.get());

    let mut rejoined = backend.session_follow_stream(follow()).await.unwrap();
    let recovered = frame(&mut rejoined).await;
    assert_eq!(recovered["cursor"], ended.seq.get());
    assert_eq!(recovered["records"][0]["event"], first_answer["event"]);
    assert_eq!(recovered["projections"]["values"]["timeline"]["trees"][0]["title"], "Changed on the first reader");
    let older = backend.session_events(request(json!({"address": address, "beforeSeq": answer.seq.get()}))).await.unwrap();
    let records = older["records"].as_array().unwrap();
    assert!(records.iter().any(|record| record["event"]["seq"] == seeded.seq.get()));
    assert!(records.iter().any(|record| record["event"] == first_retry["event"]));
    drop(rejoined);
    drop(first);
    drop(backend);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opt-in timing on a synthetic log"]
async fn measure_synthetic_history_open() {
    let root = tempfile::tempdir().unwrap();
    let (backend, id, logical, stored) = large_open_fixture(root.path()).await;
    let elapsed = |start: Instant| start.elapsed().as_secs_f64() * 1_000.0;
    let follow = || serde_json::from_value::<SessionFollowRequest>(json!({
        "address":{"kind":"session","sessionId":id.as_str()}, "compactDurableStreams":true,
        "assistantStream":true,"maxMessages":500,"maxBytes":OPENING_BYTES,"turnWindow":{"minMessages":50,"minTurns":2}
    })).unwrap();
    let start = Instant::now();
    let page = backend.session_events(request(budgeted_window(OPENING_BYTES))).await.unwrap();
    let page_ms = elapsed(start);
    let start = Instant::now();
    let page_bytes = serde_json::to_vec(&page).unwrap().len();
    let encode_ms = elapsed(start);
    let cursor = page["cursor"].as_i64().unwrap();
    drop(page);
    let snapshot = |backend: Arc<BrowserBackend>, follow| async move {
        let mut stream = backend.session_follow_stream(follow).await.unwrap();
        stream.next().await.unwrap().unwrap().unwrap()
    };
    let start = Instant::now();
    let passive = snapshot(backend.clone(), follow()).await;
    let passive_ms = elapsed(start);
    let follow_bytes = serde_json::to_vec(&passive).unwrap().len();
    let passive_count = passive["records"].as_array().unwrap().len();
    assert_eq!(passive["cursor"], cursor);
    drop(passive);
    // Activation after the read may share the storage decoder's recent memo.
    let start = Instant::now();
    backend.agent_host.resolve_agent(id.as_str()).await.unwrap();
    let activate_ms = elapsed(start);
    let start = Instant::now();
    let active = snapshot(backend.clone(), follow()).await;
    let active_ms = elapsed(start);
    let active_cursor = active["cursor"].as_i64().unwrap();
    assert!(active_cursor >= cursor);
    drop(active);
    let mut resumed = follow();
    resumed.after_seq = Some(cursor);
    let start = Instant::now();
    let resumed = snapshot(backend, resumed).await;
    let resume_ms = elapsed(start);
    let resume_count = resumed["records"].as_array().unwrap().len();
    let resume_bytes = serde_json::to_vec(&resumed["records"]).unwrap().len();
    assert_eq!(resumed["resumedAfterSeq"], cursor);
    assert_eq!(resume_count as i64, active_cursor - cursor);
    eprintln!("synthetic open: {logical} logical / {stored} stored bytes; newest {page_bytes} bytes in {page_ms:.1} ms, encode {encode_ms:.1} ms; cold follow {follow_bytes} bytes ({passive_count} records) in {passive_ms:.1} ms; activate after read {activate_ms:.1} ms; live follow {active_ms:.1} ms; resumed follow {resume_bytes} record bytes ({resume_count} records) in {resume_ms:.1} ms");
}
