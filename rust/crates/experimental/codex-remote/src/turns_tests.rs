use super::*;

const URL: &str = "https://test.blob.core.windows.net/image.png?sig=first";
fn asset(url: &str) -> Asset {
    Asset { file: "file-one".into(), url: url.into() }
}
fn pictures(published: Option<&str>) -> Pictures {
    let id = || "image".to_owned();
    Pictures {
        urls: [(id(), "data:image/png;base64,cG5n".into())].into(),
        assets: published.map(|url| (id(), asset(url))).into_iter().collect(),
    }
}
fn user() -> Value {
    json!({"role": "user", "id": "user", "content": [{"type": "text", "text": "draw"}]})
}
fn call(id: &str, name: &str, args: Value) -> Value {
    json!({"role": "assistant", "id": format!("assistant-{id}"), "content": [{"type": "tool-call", "id": id, "name": name, "arguments": args.to_string()}]})
}
fn result(id: &str, state: Value, picture: bool) -> Value {
    let mut content = vec![json!({"type": "text", "text": state.to_string()})];
    if picture {
        content.push(json!({"type": "image", "attachment": {"attachmentId": "image"}}));
    }
    json!({"role": "tool", "toolCallId": id, "content": content})
}
fn answer(text: &str) -> Value {
    json!({"role": "assistant", "id": "answer", "content": [{"type": "text", "text": text}]})
}
fn turn(messages: &[Value], pictures: &Pictures) -> Turn {
    let mut turns = project(messages, Some(0.0), pictures, None, false);
    assert_eq!(turns.len(), 1);
    turns.remove(0)
}
fn last(turn: &Turn) -> &str {
    turn.items.last().unwrap().value["text"].as_str().unwrap()
}
fn generated(text: &str) -> Vec<Value> {
    vec![user(), call("gen", "codex_image_generate", json!({})), result("gen", json!({}), true), answer(text)]
}

#[test]
fn a_made_picture_is_added_once_to_the_last_answer() {
    let mut turn = turn(&generated("done"), &pictures(Some(URL)));
    assert_eq!((&turn.items[1].value["result"], &turn.items[1].value["fileId"]), (&json!("cG5n"), &json!("file-one")));
    let text = format!("done\n\n![Image]({URL})");
    assert_eq!((last(&turn), &turn.items[2].value["id"]), (text.as_str(), &json!("answer:0")));
    turn.link_pictures();
    assert_eq!(last(&turn), text);
    let renewed = URL.replace("first", "renewed");
    finish_tool(&mut turn.items[1], &generated("done")[2], &pictures(Some(&renewed)));
    turn.link_pictures();
    assert_eq!(last(&turn), format!("done\n\n![Image]({renewed})"));
}

#[test]
fn a_finished_sketch_shows_only_its_own_revision() {
    let state = json!({"documentId": "document", "revision": 27});
    let messages = |state: Value, preview: Value| {
        vec![
            user(),
            call("preview", "codex_sketch", preview),
            result("preview", json!({"documentId": "document", "revision": 27}), true),
            call("finish", "codex_sketch", json!({"action": "finish"})),
            result("finish", state, false),
            call("present", "present", json!({"files": [{"path": "C:\\work\\whale.png"}]})),
            answer("![preview](whale.png)"),
        ]
    };
    let full = json!({"action": "preview"});
    let shown = |messages: Vec<Value>| last(&turn(&messages, &pictures(Some(URL)))).to_owned();
    assert_eq!(shown(messages(state.clone(), full.clone())), format!("![preview]({URL})"));
    for other in [json!({"documentId": "other", "revision": 27}), json!({"documentId": "document", "revision": 28})] {
        assert_eq!(shown(messages(other, full.clone())), "![preview](whale.png)");
    }
    assert_eq!(shown(messages(state, json!({"action": "preview", "box": [0, 0, 64, 64]}))), "![preview](whale.png)");
}

#[test]
fn other_pictures_in_an_answer_are_left_alone() {
    let text = "![reference](other.png)";
    let plain = turn(&generated(text), &pictures(None));
    assert_eq!((&plain.items[1].value["result"], plain.items[1].value.get("fileId")), (&json!("cG5n"), None));
    assert_eq!(last(&plain), text);
    let mut messages = generated(text);
    messages.insert(3, call("present", "present", json!({"files": [{"path": "other.png"}]})));
    assert!(last(&turn(&messages, &pictures(Some(URL)))).starts_with(text));
    let mut failed = generated(text);
    failed[2]["isError"] = json!(true);
    assert_eq!(last(&turn(&failed, &pictures(Some(URL)))), text);
}

#[test]
fn tools_use_the_phones_own_views() {
    let item = |name: &str, args: Value| tool_item(&json!({"id": "c", "name": name, "arguments": args.to_string()}), Some("/w"));
    let bash = item("bash", json!({"command": "ls"}));
    assert_eq!((&bash["type"], &bash["cwd"]), (&json!("commandExecution"), &json!("/w")));
    let edit = item("edit", json!({"file_path": "/a", "old_string": "x\ny", "new_string": "z"}));
    assert_eq!(edit["changes"][0]["diff"], "@@\n-x\n-y\n+z");
    assert_eq!(item("write", json!({"file_path": "/a", "content": "n"}))["changes"][0]["kind"]["type"], "add");
    assert_eq!(item("web_search", json!({"queries": ["a", "", "b"]}))["query"], "a · b");
    assert_eq!(item("web_fetch", json!({"url": "u"}))["action"]["type"], "openPage");
    assert_eq!(item("chatgpt_connectors_call", json!({"name": "t"}))["arguments"], json!({}));
    assert_eq!(item("web_search", json!({"queries": []}))["type"], "dynamicToolCall");
    let odd = tool_item(&json!({"id": "c", "name": "x", "arguments": "{bad"}), None);
    assert_eq!(odd["arguments"], json!({"raw": "{bad"}));
    let mut failed = Item::new(item("chatgpt_connectors_call", json!({"name": "t"})));
    finish_tool(&mut failed, &json!({"isError": true, "content": []}), &Pictures::default());
    assert_eq!(failed.value["error"]["message"], "The connector tool failed");
}

#[test]
fn only_what_a_person_wrote_starts_a_turn() {
    let message = |id: &str, text: &str, source: Value| json!({"role": "user", "id": id, "source": source, "content": [{"type": "text", "text": text}]});
    let picture = json!({"role": "user", "id": "p", "content": [{"type": "image", "attachment": {"attachmentId": "gone"}}]});
    let messages = [
        message("a", "hi <system-reminder>x</system-reminder>", json!({"kind": "user"})),
        message("b", "runtime context", json!({"kind": "context"})),
        answer("hello"),
        picture,
        message("c", "more", Value::Null),
    ];
    let names = |index| project(&messages, None, &Pictures::default(), None, index).iter().map(|turn| turn.id.clone()).collect::<Vec<_>>();
    assert_eq!((names(false), names(true)), (vec!["a".to_owned(), "c".into()], vec!["a".to_owned(), "p".into(), "c".into()]));
    let turns = project(&messages, None, &Pictures::default(), None, false);
    assert_eq!(turns[0].items[0].value["content"][0]["text"], "hi");
    assert_eq!(recent(&messages, 2)[0]["id"], "p");
    assert_eq!(recent(&messages, 9).len(), 5);
}

#[test]
fn inline_pictures_and_offset_pages() {
    assert_eq!(data_image("data:image/PNG;base64,cG\n5n"), Some(("image/png".into(), b"png".to_vec())));
    for bad in ["data:text/plain;base64,cG5n", "https://x/y.png", "data:image/png;base64,", "data:image/a b;base64,cG5n"] {
        assert_eq!(data_image(bad), None, "{bad}");
    }
    let list = || (0..5).map(|n| json!(n)).collect::<Vec<_>>();
    let first = page(list(), &json!({"limit": 2}));
    assert_eq!((&first["data"], &first["nextCursor"]), (&json!([0, 1]), &json!("2")));
    let rest = page(list(), &json!({"cursor": "2"}));
    assert_eq!((&rest["data"], &rest["nextCursor"]), (&json!([2, 3, 4]), &Value::Null));
}
