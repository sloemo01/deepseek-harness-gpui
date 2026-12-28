use super::*;
use dsh_core::events::validate_event_sequence;
use dsh_core::ids::SessionSeq;
use dsh_session_session_persistence_jsonl::JsonlCompression;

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
