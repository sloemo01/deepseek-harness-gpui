use super::*;

/// A workspace with stored chats, none of them loaded.
pub(super) struct Desk {
    root: PathBuf,
    pub(super) backend: Arc<BrowserBackend>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Desk {
    pub(super) async fn new() -> Self {
        let root = std::env::temp_dir().join(format!("dsh-session-search-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("project")).unwrap();
        let backend = BrowserBackend::open(&root.join("state")).await.unwrap();
        Self { root, backend }
    }

    pub(super) async fn store(&self, id: &str, created_at: u64, origin: Option<CoreOrigin>, events: Vec<(&str, Value)>) {
        let mut header = CoreSessionHeader::new(id.into(), created_at);
        header.cwd = Some(self.root.join("project").display().to_string());
        header.origin = origin;
        header.parent_session = origin.map(|_| "parent".into());
        self.backend.catalog.add_live(workspace_header(&header));
        let handle = self.backend.persistence.create(header, Default::default()).await.unwrap();
        let events: Vec<_> =
            events.into_iter().enumerate().map(|(seq, (kind, data))| event(kind, seq as u64, data).unwrap()).collect();
        handle.append(&events).await.unwrap();
        handle.close().await.unwrap();
    }

    async fn frames(&self, request: Value) -> Vec<Value> {
        let request = serde_json::from_value(request).unwrap();
        let frames: Vec<_> = self.backend.session_search_stream(request).unwrap().collect().await;
        frames.into_iter().map(|frame| frame.unwrap().unwrap()).collect()
    }

    /// The chats found and the last frame.
    async fn search(&self, request: Value) -> (Vec<Value>, Value) {
        let mut frames = self.frames(request).await;
        let done = frames.pop().unwrap();
        assert_eq!(done["type"], "done");
        let items = frames.iter().flat_map(|frame| frame["items"].as_array().unwrap().clone()).collect();
        (items, done)
    }

    fn text_file(&self, id: &str) -> PathBuf {
        self.root.join("state/cache/session-search").join(format!("{id}.text"))
    }
}

fn ids(items: &[Value]) -> Vec<&str> {
    items.iter().map(|item| item["sessionId"].as_str().unwrap()).collect()
}

pub(super) fn title(text: &str) -> (&'static str, Value) {
    ("session/title", json!({ "title": text, "source": { "kind": "user" } }))
}

pub(super) fn prompt(text: &str) -> (&'static str, Value) {
    ("user/message", json!({ "id": "m", "role": "user", "source": { "kind": "user" }, "content": [{ "type": "text", "text": text }] }))
}

pub(super) fn answer(thinking: &str, text: &str) -> (&'static str, Value) {
    let content = json!([{ "type": "reasoning", "text": thinking }, { "type": "text", "text": text }]);
    ("assistant/message", json!({ "turn": 1, "step": 1, "message": { "role": "assistant", "content": content } }))
}

#[tokio::test]
async fn a_paused_search_keeps_its_pending_cache_misses_in_order() {
    let root = tempfile::tempdir().unwrap();
    let texts = ChatTexts::new(root.path());

    let start = || {
        let chats = (0..100)
            .map(|n| (format!("chat-{n}"), Text::Stored { revision: n.to_string() }))
            .collect();
        let ranking = Ranking::new(Query::new("walrus").unwrap(), &Field::DEFAULT, false);
        texts.scan_prepared(chats, ranking)
    };
    let pause = async |passes: &tokio::sync::mpsc::Receiver<Pass>| {
        while passes.len() < QUEUED_PASSES {
            tokio::task::yield_now().await;
        }
        assert_eq!(passes.len(), QUEUED_PASSES);
    };
    tokio::time::timeout(Duration::from_secs(10), async {
        let (mut passes, worker) = start();
        pause(&passes).await;
        assert!(!worker.is_finished(), "the scan waits while there is no room");
        for n in 0..100 {
            let Some(Pass::Missing(chat, revision)) = passes.recv().await else {
                panic!("missing cache pass {n}");
            };
            assert_eq!((chat, revision), (format!("chat-{n}"), n.to_string()));
        }
        assert!(matches!(passes.recv().await, Some(Pass::Found(hits)) if hits.is_empty()));
        assert!(passes.recv().await.is_none());
        worker.await.unwrap();

        let (passes, worker) = start();
        pause(&passes).await;
        drop(passes);
        worker.await.unwrap();
    }).await.unwrap();
}

fn call(command: &str) -> (&'static str, Value) {
    ("tool/call", json!({ "turn": 1, "step": 1, "callId": "c", "name": "shell", "arguments": json!({ "command": command }).to_string() }))
}

#[tokio::test(flavor = "multi_thread")]
async fn thinking_and_tool_calls_are_found_and_marked() {
    let desk = Desk::new().await;
    desk.store("thought", 1, None, vec![title("One"), prompt("go"), answer("the walrus wants fish", "ok")]).await;
    desk.store("called", 2, None, vec![title("Two"), prompt("go"), call("grep -rn walrus src")]).await;
    desk.store("other", 3, None, vec![title("Three"), prompt("nothing here")]).await;

    // The first search reads the logs, the second the prepared texts.
    for _ in 0..2 {
        let (items, done) = desk.search(json!({ "query": "WALRUS" })).await;
        let mut found: Vec<_> = items.iter().map(|item| (item["sessionId"].as_str().unwrap(), item["field"].as_str().unwrap())).collect();
        found.sort_unstable();
        assert_eq!(found, [("called", "tool-call"), ("thought", "thinking")]);
        for item in &items {
            let snippet: Vec<u16> = item["snippet"].as_str().unwrap().encode_utf16().collect();
            let mark = &item["highlights"][0];
            let (start, end) = (mark["start"].as_u64().unwrap() as usize, mark["end"].as_u64().unwrap() as usize);
            assert_eq!(String::from_utf16(&snippet[start..end]).unwrap(), "walrus");
        }
        assert_eq!(done, json!({ "type": "done", "hasMore": false, "available": true, "complete": true }));
        assert!(desk.text_file("other").exists());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_did_not_change_is_not_read_again() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![prompt("a walrus")]).await;
    desk.search(json!({ "query": "walrus" })).await;
    // Only the kept text says "ferret".
    let kept = std::fs::read(desk.text_file("a")).unwrap();
    let at = kept.windows(6).position(|bytes| bytes == b"walrus").expect("its text");
    std::fs::write(desk.text_file("a"), [&kept[..at], b"ferret", &kept[at + 6..]].concat()).unwrap();
    assert_eq!(ids(&desk.search(json!({ "query": "ferret" })).await.0), ["a"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_grew_is_read_again() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![title("One"), prompt("first")]).await;
    assert!(desk.search(json!({ "query": "walrus" })).await.0.is_empty());
    let handle = desk.backend.persistence.open(&"a".into(), dsh_session_session_persistence::SessionAccess::Write).await.unwrap();
    let (kind, data) = prompt("a walrus");
    handle.append(&[event(kind, 2, data).unwrap()]).await.unwrap();
    handle.close().await.unwrap();
    assert_eq!(ids(&desk.search(json!({ "query": "walrus" })).await.0), ["a"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_loaded_chat_is_searched_as_it_grows() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![title("One")]).await;
    for (word, found) in [("walrus", 1), ("penguin", 1), ("ostrich", 0)] {
        if found == 1 {
            let (kind, data) = prompt(&format!("about a {word}"));
            let next = desk.backend.read_session("a").await.unwrap().1.len() as u64;
            desk.backend.append_events("a", vec![event(kind, next, data).unwrap()]).await.unwrap();
        }
        assert_eq!(desk.search(json!({ "query": word })).await.0.len(), found, "{word}");
    }
    assert_eq!(desk.search(json!({ "query": "walrus" })).await.0.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_sidebar_rows_are_listed_and_archived_ones_on_request() {
    let desk = Desk::new().await;
    desk.store("parent", 1, None, vec![prompt("walrus")]).await;
    desk.store("child", 2, Some(CoreOrigin::Subagent), vec![prompt("walrus")]).await;
    desk.store("side", 3, Some(CoreOrigin::Side), vec![prompt("walrus")]).await;
    desk.store("rewound", 4, Some(CoreOrigin::Rewind), vec![prompt("walrus")]).await;
    desk.store("old", 5, None, vec![prompt("walrus")]).await;
    desk.backend.workspace.archive_session("old", Default::default()).await.unwrap();
    let found = async |request: Value| {
        let (items, _) = desk.search(request).await;
        let mut ids: Vec<_> = ids(&items).into_iter().map(str::to_owned).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(found(json!({ "query": "walrus" })).await, ["parent", "rewound"]);
    assert_eq!(found(json!({ "query": "walrus", "archived": "include" })).await, ["old", "parent", "rewound"]);
    assert_eq!(found(json!({ "query": "walrus", "archived": "only" })).await, ["old"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_page_says_that_there_is_more_and_the_next_one_goes_on() {
    let desk = Desk::new().await;
    for at in 0..SESSION_SEARCH_RESULT_LIMIT as u64 + 5 {
        desk.store(&format!("chat-{at}"), at, None, vec![prompt("walrus")]).await;
    }
    let (first, done) = desk.search(json!({ "query": "walrus" })).await;
    assert_eq!((first.len(), &done["hasMore"]), (SESSION_SEARCH_RESULT_LIMIT, &json!(true)));
    let (rest, done) = desk.search(json!({ "query": "walrus", "expanded": true, "seen": ids(&first) })).await;
    assert_eq!((rest.len(), &done["hasMore"]), (5, &json!(false)));
    assert!(ids(&rest).iter().all(|id| !ids(&first).contains(id)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_profile_sets_how_many_chats_an_expanded_search_lists() {
    let desk = Desk::new().await;
    let profile = desk.root.join("state/profile");
    std::fs::create_dir_all(&profile).unwrap();
    let patch = "- id: session-controller\n  name: '@deepseek-ai/dsh-api-session-controller'\n  config:\n    searchExpandedLimit: 3\n";
    std::fs::write(profile.join("cordis.patch.yml"), patch).unwrap();
    for at in 0..5 {
        desk.store(&format!("chat-{at}"), at, None, vec![prompt("walrus")]).await;
    }
    let (first, done) = desk.search(json!({ "query": "walrus", "expanded": true })).await;
    assert_eq!((first.len(), &done["hasMore"]), (3, &json!(true)));
    let next = json!({ "query": "walrus", "expanded": true, "continuation": true, "seen": ids(&first) });
    let (rest, done) = desk.search(next).await;
    assert_eq!((rest.len(), &done["hasMore"]), (2, &json!(false)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_that_could_not_read_a_chat_says_that_it_is_over() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![prompt("walrus")]).await;
    desk.store("b", 2, None, vec![prompt("walrus")]).await;
    // Bytes that are no frame leave the header readable and the log not.
    let project = desk.root.join("project").display().to_string();
    let log = dsh_session_session_persistence_jsonl::log_path(
        &desk.root.join("state/sessions"),
        Some(&project),
        &"b".into(),
        dsh_session_session_persistence_jsonl::JsonlCompression::Zstd,
    )
    .unwrap();
    let mut log = std::fs::OpenOptions::new().append(true).open(log).unwrap();
    std::io::Write::write_all(&mut log, b"not a frame").unwrap();
    let (found, done) = desk.search(json!({ "query": "walrus" })).await;
    assert_eq!(ids(&found), ["a"]);
    assert_eq!((&done["complete"], &done["progress"]), (&json!(false), &json!({ "state": "settled" })));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_chat_leaves_no_text() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![prompt("walrus")]).await;
    desk.search(json!({ "query": "walrus" })).await;
    assert!(desk.text_file("a").exists());
    desk.backend.purge_session_data(&["a".to_owned()]).await;
    assert!(!desk.text_file("a").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_older_call_keeps_its_answer() {
    let desk = Desk::new().await;
    desk.store("a", 1, None, vec![title("One"), prompt("a walrus"), answer("penguin", "ok")]).await;
    let search = |query: &str| desk.backend.session_search(serde_json::from_value(json!({ "query": query })).unwrap());
    assert_eq!(
        search("walrus").await.unwrap(),
        json!({ "items": [{ "sessionId": "a", "snippet": "a walrus" }], "hasMore": false }),
    );
    assert_eq!(search("penguin").await.unwrap()["items"], json!([]));
    for query in ["", "  ", "\0", &"x".repeat(501)] {
        assert_eq!(search(query).await.unwrap_err().code, "gateway/bad-request");
    }
}
