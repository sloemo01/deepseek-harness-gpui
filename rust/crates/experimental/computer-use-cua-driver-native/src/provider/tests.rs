//! Replay driver replies through the provider without touching a user's desktop.
use super::*;
use dsh_experimental_cua::units::u045b::CuaPermissionStore;

mod ahead;
mod drawing;
mod model;
mod park;
mod places;
mod session_apps;
mod switch_off;

struct NoImages;

#[async_trait]
impl Host for NoImages {
    async fn ask(&self, _: &Arc<Agent>, _: &ToolRunContext, _: Value) -> Result<Value, AskFailure> {
        panic!("unexpected question")
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        panic!("unexpected image persisted")
    }
}

/// Keeps every saved picture, to check what reached the model.
#[derive(Default)]
struct Kept(Mutex<Vec<SaveImageAttachment>>);

#[async_trait]
impl AttachmentStore for Kept {
    fn image_limits(
        &self,
    ) -> &dsh_attachment_attachment::units::u009a::types::ImageAttachmentLimits {
        unimplemented!()
    }

    async fn validate_image(
        &self,
        _: &SaveImageAttachment,
    ) -> Result<(), dsh_attachment_attachment::units::u009a::error::AttachmentError> {
        Ok(())
    }

    async fn save_image(
        &self,
        input: SaveImageAttachment,
    ) -> Result<
        dsh_attachment_attachment::units::u009a::types::ImageAttachmentRef,
        dsh_attachment_attachment::units::u009a::error::AttachmentError,
    > {
        let reference = dsh_attachment_attachment::units::u009a::types::ImageAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new("a1")
                .unwrap(),
            media_type: input.media_type,
            bytes: input.data.len() as u64,
            width: 1,
            height: 1,
            name: None,
            coordinate_space: None,
            original_dimensions: None,
        };
        self.0.lock().unwrap().push(input);
        Ok(reference)
    }

    async fn read_image(
        &self,
        _: &dsh_attachment_attachment::units::u009a::types::ImageAttachmentRef,
    ) -> Result<
        dsh_attachment_attachment::units::u009a::types::StoredImageAttachment,
        dsh_attachment_attachment::units::u009a::error::AttachmentError,
    > {
        unimplemented!()
    }
}

struct Keeping(Arc<Kept>);

#[async_trait]
impl Host for Keeping {
    async fn ask(&self, _: &Arc<Agent>, _: &ToolRunContext, _: Value) -> Result<Value, AskFailure> {
        panic!("unexpected question")
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        self.0.clone()
    }
}

struct Replay {
    provider: ComputerUse,
    calls: Arc<Mutex<Vec<Value>>>,
}

fn window(id: i64) -> Value {
    json!({ "window_id": id, "is_on_screen": true, "bounds": { "width": 500, "height": 400 } })
}

impl Replay {
    fn new(reply: impl Fn(&str, &Value) -> Value + Send + Sync + 'static) -> Self {
        let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let requests = calls.clone();
        helper.respond = Some(Box::new(move |call| {
            if call["method"] == "application" {
                return Ok(json!({ "name": "Test", "pid": 7 }));
            }
            let name = call["tool"].as_str().unwrap();
            let mut answer = reply(name, &call["arguments"]);
            if name == "list_windows" && answer.is_null() {
                answer = json!({ "structuredContent": { "windows": [window(70)] } });
            }
            if answer["content"].is_null() {
                answer["content"] = json!([text(name)]);
            }
            requests.lock().unwrap().push(call);
            Ok(answer)
        }));
        let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
        let provider = ComputerUse::new(helper, access, Arc::new(NoImages));
        // Most cases read text only, as with the `pictures` switch off.
        provider.pictures.store(false, Ordering::Relaxed);
        Self { provider, calls }
    }

    async fn run(&self, name: &str, args: Value) -> Result<Vec<Value>, HarnessError> {
        self.run_in("Test", name, args).await
    }

    async fn run_in(
        &self,
        app: &str,
        name: &str,
        mut args: Value,
    ) -> Result<Vec<Value>, HarnessError> {
        args["session"] = json!("a");
        let app = Application::from_helper(&json!({ "name": app, "pid": 7 }));
        self.provider
            .reach(catalog::tool(name).unwrap(), &app, args, None, None)
            .await
    }

    fn reads(&self) -> Vec<Value> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call["tool"] == "get_window_state")
            .map(|call| call["arguments"].clone())
            .collect()
    }
}

fn value_result() -> Value {
    json!({ "path": "ax", "verified": true, "effect": "confirmed" })
}

fn checked_batch() -> Value {
    json!({ "ok": true, "executed": 1, "total": 1, "failed_step": null,
        "steps": [{ "ok": true, "expect": [{ "ok": true }] }] })
}

fn pixel_step() -> Value {
    json!({ "window_id": 70, "steps": [{ "tool": "click", "args": { "x": 3, "y": 8 },
        "expect": { "text": "Done" } }] })
}

#[tokio::test]
async fn discovery_and_verified_native_value_use_one_tree_and_no_picture() {
    let replay = Replay::new(|name, _| match name {
        "get_window_state" => {
            json!({ "structuredContent": { "snapshot_id": "s1", "element_count": 2 } })
        }
        "set_value" => json!({ "structuredContent": value_result() }),
        _ => Value::Null,
    });
    replay
        .run("get_window_state", json!({ "window_id": 70 }))
        .await
        .unwrap();
    let result = replay
        .run(
            "set_value",
            json!({ "element_token": "s1:1", "value": "75" }),
        )
        .await
        .unwrap();
    assert!(joined(&result).contains("No new snapshot"));
    let reads = replay.reads();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0]["include_screenshot"], false);
    assert_eq!(replay.calls.lock().unwrap().len(), 4); // Read, list, set, list.
}

#[tokio::test]
async fn three_failed_actions_point_to_a_picture() {
    let replay = Replay::new(|name, _| match name {
        "click" => json!({ "isError": true, "structuredContent": { "code": "not_found" } }),
        "get_window_state" => {
            json!({ "structuredContent": { "snapshot_id": "s1", "element_count": 2 } })
        }
        _ => Value::Null,
    });
    let click = || json!({ "window_id": 70, "x": 3, "y": 8 });
    for _ in 0..2 {
        let error = replay.run("click", click()).await.unwrap_err();
        assert!(!error.to_string().contains("picture: true"));
    }
    let error = replay.run("click", click()).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Read it with get_window_state and picture: true")
    );
}

#[tokio::test]
async fn any_window_is_read_with_a_picture_on_request() {
    let rows = (0..20)
        .map(|i| json!({ "role": "AXButton", "title": format!("b{i}") }))
        .collect::<Vec<_>>();
    let replay = Replay::new(move |name, _| match name {
        "get_window_state" => json!({ "structuredContent": {
            "snapshot_id": "s1", "pid": 7, "window_id": 70,
            "element_count": rows.len(), "elements": rows.clone(),
        } }),
        _ => Value::Null,
    });
    let picture = || json!({ "window_id": 70, "picture": true });
    replay
        .run("get_window_state", json!({ "window_id": 70 }))
        .await
        .unwrap();
    for _ in 0..2 {
        let read = replay.run("get_window_state", picture()).await.unwrap();
        assert!(!joined(&read).contains("No picture"));
    }
    let pictures: Vec<_> = replay
        .reads()
        .into_iter()
        .filter(|read| read["include_accessibility_tree"] == true)
        .map(|read| {
            assert!(
                read.get("picture").is_none(),
                "the driver never sees the option"
            );
            read["include_screenshot"] == true
        })
        .collect();
    assert_eq!(pictures, [false, true, true]);
}

/// Window 71 is in front of window 70, and each has as many controls as given.
async fn first_read(app: &str, title: &str, front: u64, next: u64, args: Value) -> (Vec<Value>, String) {
    let title = title.to_owned();
    let replay = Replay::new(move |name, args| match name {
        "list_windows" => {
            let mut rows = [window(71), window(70)];
            (rows[0]["title"], rows[0]["z_index"]) = (json!(title), json!(2));
            (rows[1]["title"], rows[1]["z_index"]) = (json!("Main"), json!(1));
            json!({ "structuredContent": { "windows": rows } })
        }
        "get_window_state" => {
            let count = if args["window_id"] == 71 { front } else { next };
            json!({ "structuredContent": { "snapshot_id": "s1", "element_count": count },
                "content": [text(&format!("rows of {}", args["window_id"]))] })
        }
        _ => Value::Null,
    });
    let answer = replay.run_in(app, "get_window_state", args).await.unwrap();
    (replay.reads().iter().map(|read| read["window_id"].clone()).collect(), joined(&answer))
}

#[tokio::test]
async fn a_tip_over_a_window_gives_way_on_the_first_read_and_a_dialog_does_not() {
    let (read, said) = first_read("Test", "", 0, 36, json!({})).await;
    assert_eq!(read, [71, 70]);
    assert!(said.contains("window_id 70 \"Main\". Other windows: 71."), "{said}");
    assert!(said.contains("rows of 70") && !said.contains("rows of 71"), "{said}");

    // A dialog without a title has buttons, a window with a title is none, a
    // window drawn by its application has no controls, and nor has the next.
    for (app, title, front, next, reads) in [
        ("Test", "", 3, 36, 1),
        ("Test", "Game", 0, 36, 1),
        ("Blender", "", 0, 36, 1),
        ("Test", "", 0, 0, 2),
    ] {
        let (read, said) = first_read(app, title, front, next, json!({})).await;
        assert_eq!(read.len(), reads, "{app} {title} {front} {next}");
        assert!(said.contains("window_id 71") && said.contains("Other windows: 70 \"Main\"."), "{said}");
        assert!(said.contains("rows of 71") && !said.contains("rows of 70"), "{said}");
    }
    let (read, said) = first_read("Test", "", 0, 36, json!({ "window_id": 71 })).await;
    assert!(read == [71] && said.contains("rows of 71"), "the one that was asked for: {said}");
}

/// The same with the helper itself, `DSH_COMPUTER_USE_PROGRAM`, and a process
/// `DSH_TEST_PID` whose window `DSH_TEST_WINDOW` is the one to be read.
#[tokio::test]
#[ignore = "reads the windows of a running program of this Mac"]
async fn the_helper_reads_the_window_behind_a_tip() {
    let number = |name: &str| std::env::var(name).unwrap().parse::<i64>().unwrap();
    let helper = Helper::new(crate::helper::program(), std::env::temp_dir().join("dsh-tip-test"));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(NoImages));
    provider.pictures.store(false, Ordering::Relaxed);
    let app = Application::from_helper(&json!({ "name": "Test", "pid": number("DSH_TEST_PID") }));
    let read = catalog::tool("get_window_state").unwrap();
    let answer = provider.reach(read, &app, json!({ "session": "a" }), None, None).await.unwrap();
    let said = joined(&answer);
    println!("{said}");
    assert!(said.contains(&format!("window_id {}", number("DSH_TEST_WINDOW"))), "{said}");
    provider.helper.stop().await;
}

#[tokio::test]
async fn with_pictures_on_every_full_read_has_a_picture_and_diffs_do_not() {
    let replay = Replay::new(|name, _| match name {
        "get_window_state" => {
            json!({ "structuredContent": { "snapshot_id": "s1", "element_count": 30 } })
        }
        _ => Value::Null,
    });
    replay.provider.pictures.store(true, Ordering::Relaxed);
    replay
        .run("get_window_state", json!({ "window_id": 70 }))
        .await
        .unwrap();
    replay
        .run(
            "get_window_state",
            json!({ "window_id": 70, "since": "latest" }),
        )
        .await
        .unwrap();
    let pictures: Vec<_> = replay
        .reads()
        .into_iter()
        .map(|read| read["include_screenshot"] == true)
        .collect();
    assert_eq!(pictures, [true, false]);
}

#[tokio::test]
async fn a_read_with_its_picture_numbers_the_controls_on_it() {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(200, 100, image::Rgb([240, 240, 240]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let picture = base64::engine::general_purpose::STANDARD.encode(&png);
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    helper.respond = Some(Box::new(move |call| {
        let name = call["tool"].as_str().unwrap();
        seen.lock().unwrap().push(call["arguments"].clone());
        Ok(match name {
            "list_windows" => json!({ "structuredContent": { "windows": [window(70)] },
                "content": [text("windows")] }),
            // Fields as the driver's get_window_state returns them for a read
            // with tree_format "both".
            _ => json!({
                "content": [text("- [3] AXButton \"Save\""),
                    { "type": "image", "mimeType": "image/png", "data": picture }],
                "structuredContent": {
                    "snapshot_id": "s9", "pid": 7, "window_id": 70, "element_count": 1,
                    "tree_format": "both", "screenshot_width": 200, "screenshot_height": 100,
                    "elements": [{ "element_index": 3, "role": "AXButton", "label": "Save",
                        "frame": { "x": 120.0, "y": 40.0, "w": 40.0, "h": 20.0 },
                        "screenshot_frame": { "x": 20, "y": 30, "w": 40, "h": 20 } }],
                },
            }),
        })
    }));
    let kept = Arc::new(Kept::default());
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(kept.clone())));
    provider.pictures.store(true, Ordering::Relaxed);
    let app = Application::from_helper(&json!({ "name": "Test", "pid": 7 }));
    let content = provider
        .reach(
            catalog::tool("get_window_state").unwrap(),
            &app,
            json!({ "window_id": 70, "session": "a" }),
            None,
            None,
        )
        .await
        .unwrap();
    let read = asked
        .lock()
        .unwrap()
        .iter()
        .find(|args| args["include_screenshot"] == true)
        .cloned()
        .unwrap();
    assert_eq!(read["tree_format"], "both");
    assert!(joined(&content).contains("element_token s9:N"));
    let saved = kept.0.lock().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].media_type, ImageMediaType::Jpeg);
    let marked = image::load_from_memory(&saved[0].data).unwrap().to_rgb8();
    // The box's left edge is drawn in the mark colour.
    let edge = marked.get_pixel(20, 45);
    assert!(edge[0] > 150 && edge[1] < 110, "{edge:?}");
}

#[tokio::test]
async fn a_canvas_application_is_read_with_its_picture_in_one_call() {
    let replay = Replay::new(|name, _| match name {
        "get_window_state" => {
            json!({ "structuredContent": { "snapshot_id": "s1", "element_count": 9 } })
        }
        "press_key" => json!({ "structuredContent": { "effect": "unverifiable" } }),
        _ => Value::Null,
    });
    replay
        .run_in("Blender", "get_window_state", json!({ "window_id": 70 }))
        .await
        .unwrap();
    replay
        .run_in(
            "Blender",
            "press_key",
            json!({ "window_id": 70, "key": "tab" }),
        )
        .await
        .unwrap();
    // A narrow read takes a picture only when asked, and Blender may ask.
    replay
        .run_in(
            "Blender",
            "get_window_state",
            json!({ "window_id": 70, "query": "File" }),
        )
        .await
        .unwrap();
    replay
        .run_in(
            "Blender",
            "get_window_state",
            json!({ "window_id": 70, "query": "File", "picture": true }),
        )
        .await
        .unwrap();
    let pictures: Vec<_> = replay
        .reads()
        .iter()
        // The driver includes the tree unless told not to.
        .map(|read| {
            (
                read["include_screenshot"] == true,
                read["include_accessibility_tree"] != false,
            )
        })
        .collect();
    assert_eq!(
        pictures,
        [(true, true), (true, true), (false, true), (true, true)]
    );
    assert!(observation::canvas_app(" blender "));
    assert!(!observation::canvas_app("Test"));
}

#[test]
fn a_window_with_only_menu_bar_chrome_is_a_canvas() {
    let rows = json!([{"role":"AXWindow"}, {"role":"AXButton","subrole":"AXCloseButton"},
        {"role":"AXMenuBar"}, {"role":"AXMenuBarItem"}, {"role":"AXGroup"}]);
    let answer =
        json!({"structuredContent":{"pid":7,"window_id":70,"element_count":5,"elements":rows}});
    let read = json!({"session":"a","pid":7,"window_id":70});
    let picture = observation::canvas_read(&read, &answer).expect("a picture");
    assert_eq!(picture["include_screenshot"], true);
    assert_eq!(picture["include_accessibility_tree"], false);
}

#[tokio::test]
async fn final_check_replaces_a_pixel_refresh_even_for_an_old_client() {
    let replay = Replay::new(|name, args| match name {
        STEPS => {
            assert_eq!(args["delivery_mode"], "background");
            assert_eq!(args["foreground_fallback"], false);
            assert_eq!(args["steps"][0]["expect"]["window_id"], 70);
            json!({ "structuredContent": checked_batch() })
        }
        _ => Value::Null,
    });
    replay.run(STEPS, pixel_step()).await.unwrap();
    assert!(replay.reads().is_empty());
    let mut request = pixel_step();
    request["include_screenshot"] = json!(true);
    replay.run(STEPS, request).await.unwrap();
    assert!(replay.reads().is_empty());
}

#[tokio::test]
async fn a_new_dialog_is_read_even_after_a_verified_write() {
    let listed = AtomicBool::new(false);
    let replay = Replay::new(move |name, _| match name {
        "list_windows" if listed.swap(true, Ordering::Relaxed) => {
            json!({ "structuredContent": { "windows": [window(70), window(71)] } })
        }
        "set_value" => json!({ "structuredContent": value_result() }),
        _ => Value::Null,
    });
    replay
        .run(
            "set_value",
            json!({ "element_token": "s1:1", "value": "75" }),
        )
        .await
        .unwrap();
    assert_eq!(replay.reads()[0]["window_id"], 71);
    assert_eq!(replay.reads()[0]["include_screenshot"], false);
}

#[tokio::test]
async fn unverified_values_and_pixel_actions_still_get_evidence() {
    let replay = Replay::new(|name, args| match name {
        "set_value" => json!({ "structuredContent": { "path": "ax", "verified": false } }),
        "drag" => {
            assert_eq!(args["delivery_mode"], "background");
            json!({})
        }
        _ => Value::Null,
    });
    replay
        .run(
            "set_value",
            json!({ "element_token": "s1:1", "value": "75" }),
        )
        .await
        .unwrap();
    replay
        .run(
            "drag",
            json!({ "window_id": 70, "from_x": 1, "from_y": 1, "to_x": 20, "to_y": 1 }),
        )
        .await
        .unwrap();
    let reads = replay.reads();
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0]["include_screenshot"], false);
    assert_eq!(reads[1]["include_screenshot"], true);
    assert_eq!(reads[1]["since"], "latest");
}

#[tokio::test]
async fn canvas_fallback_is_once_same_window_and_never_for_diffs_or_queries() {
    let replay = Replay::new(|_, _| {
        json!({ "structuredContent": {
        "pid": 7, "window_id": 70, "element_count": 0, "escalation": { "recommended": "px" },
    } })
    });
    for options in [
        json!({}),
        json!({ "since": "latest" }),
        json!({ "query": "OK" }),
        json!({ "include_screenshot": false }),
        json!({ "include_screenshot": true }),
        json!({ "include_accessibility_tree": false }),
    ] {
        let mut request = options;
        request["window_id"] = json!(70);
        replay.run("get_window_state", request).await.unwrap();
    }
    replay.provider.blind.store(true, Ordering::Relaxed);
    replay
        .run("get_window_state", json!({ "window_id": 70 }))
        .await
        .unwrap();
    let reads = replay.reads();
    let pictures: Vec<_> = reads
        .iter()
        .map(|read| read["include_screenshot"].as_bool().unwrap())
        .collect();
    assert_eq!(
        pictures,
        [
            false, true, false, false, false, true, false, true, false, true, false
        ]
    );
    assert_eq!(
        reads[1],
        json!({ "session": "a", "pid": 7, "window_id": 70,
        "include_accessibility_tree": false, "include_screenshot": true, "screenshot_format": "jpeg", "max_dimension": 1280,
        "tree_format": "both" })
    );
}

#[tokio::test]
async fn failure_never_saves_an_unreturnable_image_or_duplicates_recovery() {
    let replay = Replay::new(|name, _| match name {
        STEPS => json!({ "isError": true, "structuredContent": { "observation": { "ok": true } },
            "content": [text("Stopped at step 1"), { "type": "image" }] }),
        "click" => json!({ "isError": true }),
        _ => Value::Null,
    });
    let error = replay.run(STEPS, pixel_step()).await.unwrap_err();
    assert!(error.to_string().contains("Stopped at step 1"));
    assert!(replay.reads().is_empty());
    assert!(
        replay
            .run("click", json!({ "window_id": 70, "x": 1, "y": 2 }))
            .await
            .is_err()
    );
    assert_eq!(replay.reads()[0]["include_screenshot"], false);
}

#[test]
fn ambiguous_effects_and_partial_batches_cannot_skip_verification() {
    let windows = [Window {
        id: 70,
        title: "Editor".into(),
        on_screen: true,
        bounds: None,
    }];
    for (key, value) in [
        ("verified", json!(false)),
        ("effect", json!("unverifiable")),
        ("path", json!("key_events")),
        ("escalation", json!({ "recommended": "px" })),
        ("user_disturbance", json!({})),
        ("committed", json!("not_committed")),
        ("popup_route", json!("type_select")),
    ] {
        let mut report = value_result();
        report[key] = value;
        let answer = json!({ "structuredContent": report });
        assert!(
            !observation::verified("set_value", &json!({}), &answer, &windows, &windows),
            "{key}"
        );
    }
    for (key, value) in [
        ("ok", json!(false)),
        ("executed", json!(0)),
        ("failed_step", json!(0)),
        ("steps", json!([{ "ok": true }])),
    ] {
        let mut report = checked_batch();
        report[key] = value;
        let answer = json!({ "structuredContent": report });
        assert!(
            !observation::verified(STEPS, &pixel_step(), &answer, &windows, &windows),
            "{key}"
        );
    }
}

#[test]
fn canvas_fallback_rejects_stale_or_mismatched_targets_and_honors_size() {
    let args = json!({ "pid": 7, "window_id": 70, "session": "a", "max_dimension": 800 });
    let answer = json!({ "structuredContent": {
        "pid": 7, "window_id": 70, "element_count": 0, "escalation": { "recommended": "px" },
    } });
    assert_eq!(
        observation::canvas_read(&args, &answer).unwrap()["max_dimension"],
        1280
    );
    for (key, value) in [
        ("pid", json!(8)),
        ("window_id", json!(71)),
        ("element_count", json!(1)),
        ("web_content_pending", json!("loading")),
        ("on_current_space", json!(false)),
        ("off_space_staleness", json!("stale")),
        ("escalation", json!({ "recommended": "wait_for_unlock" })),
        ("escalation", json!({ "recommended": "foreground" })),
    ] {
        let mut changed = answer.clone();
        changed["structuredContent"][key] = value;
        assert!(observation::canvas_read(&args, &changed).is_none(), "{key}");
    }
}

#[test]
fn approval_detection_covers_explicit_activation_and_nested_input() {
    assert!(foreground_actions("bring_to_front", &json!({})).is_some());
    assert!(foreground_actions("drag", &json!({ "delivery_mode": "foreground" })).is_some());
    assert!(foreground_actions(STEPS, &pixel_step()).is_none());
    let batch = json!({ "steps": [
        { "tool": "click", "args": { "delivery_mode": "background" } },
        { "tool": "type_text", "args": { "delivery_mode": "foreground", "text": "private" } },
    ] });
    assert_eq!(
        foreground_actions(STEPS, &batch).as_deref(),
        Some("type_text")
    );
}

#[tokio::test]
async fn controls_cannot_be_forced_into_image_capture_and_mixed_canvases_are_visible() {
    let replay = Replay::new(|name, args| match name {
        "get_window_state" => {
            let window = args["window_id"].as_i64().unwrap();
            let row = match window {
                71 => json!({"role":"AXCanvas"}),
                72 => json!({"role":"AXUnknown", "frame":{"w":680,"h":400}}),
                _ => json!({"role":"AXSlider","label":"AXCanvas"}),
            };
            json!({"structuredContent":{"pid":7,"window_id":window,"element_count":2,
                "elements":[{"role":"AXButton"}, row]}})
        }
        _ => Value::Null,
    });
    for id in [70, 71, 72] {
        replay
            .run(
                "get_window_state",
                json!({"window_id":id,"include_accessibility_tree":false,
            "include_screenshot":true}),
            )
            .await
            .unwrap();
    }
    let reads = replay.reads();
    let received: Vec<_> = reads
        .iter()
        .map(|read| {
            (
                read["window_id"].as_i64().unwrap(),
                read["include_screenshot"] == true,
                read["include_accessibility_tree"] == true,
            )
        })
        .collect();
    assert_eq!(
        received,
        [
            (70, false, true),
            (71, false, true),
            (71, true, false),
            (72, false, true),
            (72, true, false)
        ]
    );
}

/// Live View state is process-wide, and one chat's call in flight blocks a
/// takeover in every chat. Tests that drive it run one at a time.
static LIVE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn live_session(id: &str) -> Arc<Agent> {
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_session::units::u023a::LiveSession;
    let header = SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: id.into(),
        created_at: 1_700_000_000_000,
        is_seeded: false,
        cwd: None,
        parent_session: None,
        origin: None,
        delegation_depth: Some(0),
        agent_preset: None,
    };
    Agent::compose(
        LiveSession::new(header, vec![]).unwrap(),
        Default::default(),
    )
    .unwrap()
}

#[tokio::test]
async fn manual_input_is_window_bound_pauses_agent_and_requires_a_new_read_on_resume() {
    let _live = LIVE.lock().await;
    let session = "test-live-handoff";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let dispatched = Arc::new(tokio::sync::Notify::new());
    let send = dispatched.clone();
    let mut replay = Replay::new(|_, _| Value::Null);
    let requests = replay.calls.clone();
    replay.provider.helper.respond = Some(Box::new(move |call| {
        let result = match call["method"].as_str() {
            Some("application") => json!({"name":"Test","pid":7}),
            Some("live") => {
                send.notify_one();
                json!({"isError":false})
            }
            _ => panic!("manual input must not fetch a screenshot"),
        };
        requests.lock().unwrap().push(call);
        Ok(result)
    }));
    let provider = Arc::new(replay.provider);
    provider
        .access
        .admit(session, &app, |_| async {
            Ok(json!({"answers":[{
                "id":"cua-app-access", "selected":["Allow for this session"]
            }]}))
        })
        .await
        .unwrap();
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "get_window_state")
        .await
        .unwrap();
    call.show(&app, 7, 70, true);
    let view = live::target(session).unwrap();
    assert!(view.busy);
    assert!(live::target("other").is_none());
    assert!(!live::take_over(session, &view));
    drop(call);
    assert!(!live::take_over(session, &view)); // not a single frame yet
    live::frame(session, &view, 960, 540);
    assert!(live::take_over(session, &view));
    let target = live::target(session).unwrap();
    assert!(target.paused);
    let mut stale = target.clone();
    stale.generation += 1;
    live::detach(session, &stale); // must not disconnect the active viewer
    assert!(!live::input(
        session,
        &stale,
        live::Input::Text("wrong".into())
    ));
    assert!(live::input(
        session,
        &target,
        live::Input::Click { x: 0.2, y: 0.5 }
    ));
    tokio::time::timeout(Duration::from_secs(1), dispatched.notified())
        .await
        .unwrap();
    {
        let calls = replay.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let args = &calls[1]["arguments"];
        assert_eq!(args["delivery_mode"], "background");
        assert_eq!(args["window_id"], 70);
        assert_eq!(args["pid"], 7);
        assert_eq!(args["dsh_live_frame"], json!([960, 540]));
        // Default switches: a click asks for the accessibility press.
        assert_eq!(args["dsh_live_press"], true);
        assert_eq!(args["post_action_wait"], "none");
        assert_eq!(args["session"], "dsh-live");
    }
    live::detach(session, &target);
    assert!(live::target(session).unwrap().paused);
    assert!(!live::input(
        session,
        &target,
        live::Input::Text("not armed".into())
    ));
    let pending = live::Call::enter(&provider, &agent, "click");
    tokio::pin!(pending);
    tokio::select! {biased; _=&mut pending=>panic!("paused turn dispatched"), ()=tokio::task::yield_now()=>{}}
    assert!(!live::resume(session, &stale));
    assert!(live::resume(session, &target));
    assert!(pending.await.is_err());
    assert!(live::Call::enter(&provider, &agent, "drag").await.is_err());
    let fresh = live::Call::enter(&provider, &agent, "get_window_state")
        .await
        .unwrap();
    fresh.show(&app, 7, 71, true); // another window
    fresh.show(&app, 7, 70, false); // a listing or query
    assert!(live::Call::enter(&provider, &agent, "drag").await.is_err());
    assert_eq!(live::target(session).unwrap().window_id, 70);
    fresh.window_closed(7, 71); // not the window the person used
    assert_eq!(fresh.unread_window(), Some((7, 70)));
    fresh.show(&app, 7, 70, true);
    assert_eq!(fresh.unread_window(), None);
    drop(fresh);
    assert!(live::Call::enter(&provider, &agent, "drag").await.is_ok());
    live::stop(session, &stale);
    assert!(live::target(session).is_some());
    live::stop(session, &target);
    assert!(live::target(session).is_none());
    assert!(live::Call::enter(&provider, &agent, "drag").await.is_err());
    agent.end_driver_turn(1);
    let _signal = agent.begin_driver_turn(2).unwrap();
    let next = live::Call::enter(&provider, &agent, "get_window_state")
        .await
        .unwrap();
    next.show(&app, 7, 70, true);
    assert_ne!(live::target(session).unwrap().generation, target.generation);
    assert!(!live::take_over(session, &target));
    agent.end_driver_turn(2);
    assert!(live::target(session).is_none());
}

#[tokio::test]
async fn a_chat_goes_on_when_the_window_a_person_took_over_is_closed() {
    let _live = LIVE.lock().await;
    let session = "test-live-closed";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let replay = Replay::new(|name, _| match name {
        "list_windows" => json!({ "structuredContent": { "windows": [window(71)] } }),
        "get_window_state" => json!({ "structuredContent": {
            "pid": 7, "window_id": 71, "snapshot_id": "s1", "element_count": 2,
        } }),
        _ => Value::Null,
    });
    let provider = Arc::new(replay.provider);
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "get_window_state").await.unwrap();
    call.show(&app, 7, 70, true);
    drop(call);
    let view = live::target(session).unwrap();
    live::frame(session, &view, 960, 540);
    assert!(live::take_over(session, &view));
    let taken = live::target(session).unwrap();
    live::detach(session, &taken);
    assert!(live::resume(session, &taken));
    assert!(live::Call::enter(&provider, &agent, "click").await.is_err());
    let read = live::Call::enter(&provider, &agent, "get_window_state").await.unwrap();
    provider
        .reach(
            catalog::tool("get_window_state").unwrap(),
            &app,
            json!({ "session": session, "window_id": 71 }),
            Some(&read),
            None,
        )
        .await
        .unwrap();
    drop(read);
    assert!(live::Call::enter(&provider, &agent, "click").await.is_ok());
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn the_agent_pointer_reaches_only_the_viewed_window() {
    let _live = LIVE.lock().await;
    let session = "test-live-pointer";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let provider = Arc::new(Replay::new(|_, _| Value::Null).provider);
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    call.show(&app, 7, 70, true);
    live::frame(session, &live::target(session).unwrap(), 960, 540);
    call.point(&json!({"window_id": 71, "x": 0.5, "y": 0.5}));
    assert_eq!(live::target(session).unwrap().pointer, None);
    call.point(&json!({"window_id": 70, "x": 1.5, "y": 0.5}));
    assert_eq!(live::target(session).unwrap().pointer, None);
    call.point(&Value::Null);
    call.point(&json!({"window_id": 70, "x": 0.25, "y": 0.75}));
    let first = live::target(session).unwrap().pointer.unwrap();
    assert_eq!((first.x, first.y), (0.25, 0.75));
    // An action reports the window it acted in after the pointer.
    call.show(&app, 7, 70, false);
    assert_eq!(live::target(session).unwrap().pointer, Some(first));
    call.point(&json!({"window_id": 70, "x": 0.25, "y": 0.75}));
    assert_ne!(
        live::target(session).unwrap().pointer.unwrap().seq,
        first.seq
    );
    // A new window starts without an aim.
    call.show(&app, 7, 80, true);
    assert_eq!(live::target(session).unwrap().pointer, None);
    drop(call);
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn a_live_view_that_opens_later_starts_with_the_last_aim() {
    let _live = LIVE.lock().await;
    let session = "test-live-aim";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let Replay { provider, calls } = Replay::new(|tool, _| match tool {
        "click" => json!({ "dsh_pointer": { "window_id": 70, "x": 0.25, "y": 0.75, "action": "click" } }),
        _ => Value::Null,
    });
    let provider = Arc::new(provider);
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    // The click names a control and no window, and nobody watches yet.
    let click = json!({ "session": session, "element_token": "s1:1" });
    provider.reach(catalog::tool("click").unwrap(), &app, click, Some(&call), None).await.unwrap();
    let asked = |tool: &str| {
        let calls = calls.lock().unwrap();
        calls.iter().find(|call| call["tool"] == tool).map(|call| call["pointer"].clone())
    };
    assert_eq!(asked("click"), Some(json!(70)));
    assert_eq!(asked("list_windows"), Some(Value::Null));
    let view = live::target(session).unwrap();
    let aim = view.pointer.unwrap();
    assert_eq!((aim.x, aim.y, aim.act), (0.25, 0.75, Some(live::Act::Click)));
    drop(call);
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn a_lasting_foreground_grant_ends_with_takeover_and_its_turn() {
    let _live = LIVE.lock().await;
    let session = "test-live-grants";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let provider = Arc::new(Replay::new(|_, _| Value::Null).provider);
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let now = std::time::Instant::now();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    call.grant(crate::grants::Foreground::Once, &app, 70, now);
    assert!(!call.granted(&app, 70, now));
    call.grant(crate::grants::Foreground::Window, &app, 70, now);
    assert!(call.granted(&app, 70, now));
    assert!(!call.granted(&app, 71, now));
    // A person taking over ends it.
    call.show(&app, 7, 70, true);
    drop(call);
    let view = live::target(session).unwrap();
    live::frame(session, &view, 960, 540);
    assert!(live::take_over(session, &view));
    assert!(live::resume(session, &live::target(session).unwrap()));
    let call = live::Call::enter(&provider, &agent, "get_window_state")
        .await
        .unwrap();
    assert!(!call.granted(&app, 70, now));
    call.grant(crate::grants::Foreground::Application, &app, 70, now);
    assert!(call.granted(&app, 71, now));
    drop(call);
    // So does the turn.
    agent.end_driver_turn(1);
    let _next = agent.begin_driver_turn(2).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    assert!(!call.granted(&app, 71, now));
    drop(call);
    agent.end_driver_turn(2);
}

#[tokio::test]
async fn full_control_covers_every_window_and_later_turns_until_stopped() {
    use crate::grants::Foreground;
    let _live = LIVE.lock().await;
    let session = "test-full-a";
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let mail = Application::from_helper(&json!({"name":"Mail","pid":9}));
    let provider = Arc::new(Replay::new(|_, _| Value::Null).provider);
    let agent = live_session(session);
    let now = std::time::Instant::now();
    let _one = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    call.grant(Foreground::Chat, &app, 70, now);
    assert!(call.granted(&app, 71, now));
    assert!(call.granted(&mail, 90, now));
    drop(call);
    // It lasts into the next turn.
    agent.end_driver_turn(1);
    let _two = agent.begin_driver_turn(2).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    assert!(call.granted(&mail, 90, now));
    // An application the chat never approved runs without asking.
    let unasked = async { Ok::<_, HarnessError>(()) };
    let ran = provider.access.during(session, &mail, unasked).await;
    assert!(ran.is_ok());
    // The composer's Stop ends it.
    live::end_full_control(session);
    assert!(!call.granted(&mail, 90, now));
    let unasked = async { Ok::<_, HarnessError>(()) };
    let ran = provider.access.during(session, &mail, unasked).await;
    assert!(ran.is_err());
    // Stopping also invalidates any question that was already in flight.
    call.grant(Foreground::Chat, &app, 70, now);
    assert!(!call.full());
    drop(call);
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    // So does a person taking over.
    call.grant(Foreground::Chat, &app, 70, now);
    call.show(&app, 7, 70, true);
    drop(call);
    let view = live::target(session).unwrap();
    live::frame(session, &view, 960, 540);
    assert!(live::take_over(session, &view));
    assert!(!live::full_control(session));
    assert!(live::resume(session, &live::target(session).unwrap()));
    let call = live::Call::enter(&provider, &agent, "get_window_state")
        .await
        .unwrap();
    // And revoked access.
    call.grant(Foreground::Chat, &app, 70, now);
    assert!(live::full_control(session));
    drop(call);
    live::revoke(&provider, None);
    assert!(!live::full_control(session));
    agent.end_driver_turn(2);
    // And the emergency stop.
    let _three = agent.begin_driver_turn(3).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    call.grant(Foreground::Chat, &app, 70, now);
    drop(call);
    assert!(live::full_control(session));
    assert_eq!(live::stop_chats(|id| id == session), 1);
    assert!(!live::full_control(session));
}

#[tokio::test]
async fn the_emergency_stop_ends_every_chat_and_its_grants() {
    let _live = LIVE.lock().await;
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let provider = Arc::new(Replay::new(|_, _| Value::Null).provider);
    let now = std::time::Instant::now();
    let (first, second) = (live_session("test-stop-a"), live_session("test-stop-b"));
    let _a = first.begin_driver_turn(1).unwrap();
    let _b = second.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &first, "click").await.unwrap();
    call.grant(crate::grants::Foreground::Window, &app, 70, now);
    call.show(&app, 7, 70, true);
    drop(call);
    let other = live::Call::enter(&provider, &second, "click")
        .await
        .unwrap();
    // Other tests run chats in this process; stop only this test's.
    let ours = |session: &str| session.starts_with("test-stop-");
    assert!(live::foreground_armed());
    assert!(live::granted_in(ours));
    assert_eq!(live::stop_chats(ours), 2);
    assert!(!live::granted_in(ours));
    assert!(live::target("test-stop-a").is_none());
    assert!(!other.granted(&app, 70, now));
    drop(other);
    // Queued calls in the stopped turns are refused.
    assert!(live::Call::enter(&provider, &first, "click").await.is_err());
    assert!(
        live::Call::enter(&provider, &second, "click")
            .await
            .is_err()
    );
    assert_eq!(live::stop_chats(ours), 0);
}

#[tokio::test]
async fn a_canvas_application_gets_background_input_unless_a_call_names_foreground() {
    let (provider, calls, _) = drawn(Arc::new(Mutex::new(100)));
    let blender = Application::from_helper(&json!({ "name": "Blender", "pid": 7 }));
    let key = json!({ "session": "a", "window_id": 70, "key": "g" });
    assert_eq!(foreground_actions("press_key", &key), None);
    provider.reach(catalog::tool("press_key").unwrap(), &blender, key, None, None).await.unwrap();
    let calls = calls.lock().unwrap();
    let sent = calls.iter().find(|call| call["tool"] == "press_key").expect("the key");
    assert_eq!(sent["arguments"]["delivery_mode"], "background");
    let named = json!({ "window_id": 70, "key": "g", "delivery_mode": "foreground" });
    assert_eq!(foreground_actions("press_key", &named).as_deref(), Some("press_key"));
}

#[test]
fn canvas_typing_sends_key_codes() {
    let mut typing = json!({ "text": "2.5" });
    super::with_key_codes("type_text", &mut typing);
    assert_eq!(typing["key_codes"], true);
    let mut key = json!({ "key": "s" });
    super::with_key_codes("press_key", &mut key);
    assert!(key["key_codes"].is_null());
    let mut steps = json!({ "steps": [
        { "tool": "press_key", "args": { "key": "s" } },
        { "tool": "type_text", "args": { "text": "2" } },
    ] });
    super::with_key_codes(super::STEPS, &mut steps);
    assert!(steps["steps"][0]["args"]["key_codes"].is_null());
    assert_eq!(steps["steps"][1]["args"]["key_codes"], true);
}

#[tokio::test]
async fn a_checked_batch_looks_after_each_step_and_stops_where_nothing_changed() {
    use std::sync::atomic::AtomicUsize;
    // The window shows one square for each action that changed it; the
    // second action changes nothing.
    let drawn = Arc::new(AtomicUsize::new(0));
    let ran = Arc::new(AtomicUsize::new(0));
    let picture = |squares: usize| {
        let mut canvas = image::RgbImage::from_pixel(300, 200, image::Rgb([40, 40, 40]));
        for square in 0..squares as u32 {
            for y in 20..60 {
                for x in 20 + square * 60..60 + square * 60 {
                    canvas.put_pixel(x, y, image::Rgb([230, 120, 20]));
                }
            }
        }
        let mut png = Vec::new();
        canvas
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        base64::engine::general_purpose::STANDARD.encode(png)
    };
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let (shown, actions) = (drawn.clone(), ran.clone());
    helper.respond = Some(Box::new(move |call| {
        let name = call["tool"].as_str().unwrap();
        Ok(match name {
            "list_windows" => json!({ "structuredContent": { "windows": [window(70)] },
                "content": [text("windows")] }),
            "run_steps" => {
                if actions.fetch_add(1, Ordering::Relaxed) == 0 {
                    shown.fetch_add(1, Ordering::Relaxed);
                }
                json!({ "structuredContent": checked_batch(), "content": [text("ran")] })
            }
            _ => json!({
                "content": [{ "type": "image", "mimeType": "image/png",
                    "data": picture(shown.load(Ordering::Relaxed)) }],
                "structuredContent": { "pid": 7, "window_id": 70 },
            }),
        })
    }));
    let kept = Arc::new(Kept::default());
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(kept.clone())));
    provider.pictures.store(false, Ordering::Relaxed);
    let app = Application::from_helper(&json!({ "name": "Blender", "pid": 7 }));
    let look = json!({ "changed": true, "timeout_ms": 300 });
    let content = provider
        .reach(
            catalog::tool(super::STEPS).unwrap(),
            &app,
            json!({ "window_id": 70, "session": "a", "steps": [
                { "tool": "press_key", "args": { "key": "a" }, "look": look },
                { "tool": "press_key", "args": { "key": "b" }, "look": look },
                { "tool": "press_key", "args": { "key": "c" }, "look": look },
            ] }),
            None,
            None,
        )
        .await
        .unwrap();
    let said = joined(&content);
    assert!(said.contains("Step 1: the picture changed."), "{said}");
    assert!(
        said.contains("Step 2: its check failed: the picture did not change."),
        "{said}"
    );
    assert_eq!(ran.load(Ordering::Relaxed), 2, "step 3 never ran");
    // The pictures after steps 1 and 2 side by side, then the latest one.
    assert_eq!(kept.0.lock().unwrap().len(), 2);
}

fn gray_png() -> String {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(40, 20, image::Rgb([40, 40, 40]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    base64::engine::general_purpose::STANDARD.encode(png)
}

#[tokio::test]
async fn a_gesture_goes_through_the_input_stream_and_lets_go_at_the_end() {
    let streamed = Arc::new(Mutex::new(Vec::new()));
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let seen = streamed.clone();
    helper.respond = Some(Box::new(move |request| {
        if request["method"] == "stream" {
            seen.lock().unwrap().push(request);
            return Ok(json!({ "buttons": true }));
        }
        Ok(match request["tool"].as_str().unwrap() {
            "list_windows" => json!({ "structuredContent": { "windows": [window(70)] },
                "content": [text("windows")] }),
            _ => json!({
                "content": [{ "type": "image", "mimeType": "image/png", "data": gray_png() }],
                "structuredContent": { "pid": 7, "window_id": 70 },
            }),
        })
    }));
    let kept = Arc::new(Kept::default());
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(kept.clone())));
    provider.pictures.store(false, Ordering::Relaxed);
    let app = Application::from_helper(&json!({ "name": "Blender", "pid": 7 }));
    let gesture = |events: Value| json!({ "window_id": 70, "session": "a", "events": events });
    let held = json!([
        { "do": "down", "x": 100, "y": 50, "button": "middle", "modifiers": ["shift"] },
        { "do": "move", "x": 300, "y": 150 },
        { "do": "up", "button": "middle" },
    ]);
    // Positions are pixels of a picture: without one there is nothing to aim by.
    let unread = provider
        .reach(
            catalog::tool(GESTURE).unwrap(),
            &app,
            gesture(held.clone()),
            None,
            None,
        )
        .await;
    assert!(format!("{:?}", unread.unwrap_err()).contains("get_window_state first"));
    provider.frames.lock().unwrap().insert(
        70,
        Frame {
            picture: (400.0, 200.0),
            bounds: None,
        },
    );
    let content = provider
        .reach(catalog::tool(GESTURE).unwrap(), &app, gesture(held), None, None)
        .await
        .unwrap();
    assert!(joined(&content).contains("Sent the gesture"));
    let streamed = streamed.lock().unwrap();
    assert_eq!(
        (&streamed[0]["pid"], &streamed[0]["agent"]),
        (&json!(7), &json!(true))
    );
    assert_eq!(
        streamed[0]["events"][0],
        json!({ "t": "down", "x": 0.25, "y": 0.25, "b": "middle", "m": ["shift"] })
    );
    // The drag moves in steps, in one request that keeps its own pace, then
    // lets go.
    let (last, sent) = streamed.split_last().unwrap();
    let events: Vec<&Value> = sent
        .iter()
        .flat_map(|batch| batch["events"].as_array().unwrap())
        .collect();
    assert_eq!(
        events.iter().filter(|event| event["t"] == "move").count(),
        16
    );
    assert!(events.iter().filter(|event| event["t"] == "wait").count() >= 16);
    assert_eq!(events.last().unwrap()["t"], "up");
    assert_eq!(sent.len(), 1, "{streamed:?}");
    assert_eq!(last["close"], true);
    assert_eq!(
        kept.0.lock().unwrap().len(),
        1,
        "the window's picture after the gesture"
    );
}

#[tokio::test]
async fn a_drag_into_another_window_uses_the_real_pointer_over_both() {
    let streamed = Arc::new(Mutex::new(Vec::new()));
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let log = streamed.clone();
    let seen = streamed.clone();
    // Mail's window moved 100 points down since it was read; a window 99
    // covers the right half of the screen once `covered` is set.
    let covered = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hidden = covered.clone();
    helper.respond = Some(Box::new(move |request| {
        if request["method"] == "stream" {
            seen.lock().unwrap().push(request);
            return Ok(json!({ "buttons": true }));
        }
        if request["method"] == "window_info" {
            let top: Vec<Value> = request["points"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|point| match point[0].as_f64().unwrap() {
                    x if x < 450.0 => json!(70),
                    _ if hidden.load(Ordering::Relaxed) => json!(99),
                    _ => json!(81),
                })
                .collect();
            return Ok(json!({ "windows": {
                "70": { "pid": 7, "app": "Finder", "bounds": [0.0, 100.0, 400.0, 200.0] },
                "81": { "pid": 8, "app": "Mail", "bounds": [500.0, 100.0, 300.0, 400.0] },
            }, "top": top }));
        }
        Err("no picture".into())
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(Arc::default())));
    // Finder's window at the left, at 2 pixels per point; Mail's at the right.
    let finder = Frame {
        picture: (800.0, 400.0),
        bounds: Some([0.0, 100.0, 400.0, 200.0]),
    };
    let mail = Frame {
        picture: (600.0, 400.0),
        bounds: Some([500.0, 0.0, 300.0, 400.0]),
    };
    provider
        .frames
        .lock()
        .unwrap()
        .extend([(70, finder), (81, mail)]);
    let arguments = json!({ "delivery_mode": "foreground", "events": [
        { "do": "down", "x": 400, "y": 200 },
        { "do": "move", "x": 300, "y": 200, "window_id": 81 },
        { "do": "up" },
    ] });
    provider.gesture("a", 7, 70, &arguments, true, None).await.unwrap();
    let streamed = streamed.lock().unwrap();
    // The region covers both windows where they are now: 800 by 500
    // points from (0, 100).
    assert_eq!(streamed[0]["region"], json!([0.0, 100.0, 800.0, 400.0]));
    assert_eq!(
        (&streamed[0]["foreground"], &streamed[0]["pid"]),
        (&json!(true), &Value::Null)
    );
    // Finder's middle is (200, 200) on screen; Mail's is now (650, 300).
    let events: Vec<Value> = streamed
        .iter()
        .flat_map(|batch| batch["events"].as_array().cloned().unwrap_or_default())
        .collect();
    assert_eq!(
        (&events[0]["x"], &events[0]["y"]),
        (&json!(0.25), &json!(0.25))
    );
    let last = events.last().unwrap();
    assert_eq!(
        (last["x"].as_f64().unwrap(), last["y"].as_f64().unwrap()),
        (650.0 / 800.0, 0.5)
    );
    drop(streamed);
    // In the background the drag starts in Finder's window and leaves it.
    let mut background = arguments.clone();
    background["delivery_mode"] = json!("background");
    provider.gesture("a", 7, 70, &background, true, None).await.unwrap();
    let request = log.lock().unwrap().iter().rev().find(|request| request["events"].is_array()).cloned().unwrap();
    assert_eq!((&request["foreground"], &request["window_id"], &request["into"]), (&json!(false), &json!(70), &json!([81])));
    assert_eq!(request["check"]["aim"][0][0], 81);
    let events = request["events"].as_array().unwrap();
    assert_eq!((&events[0]["x"], &events[0]["y"]), (&json!(0.5), &json!(0.5)));
    assert_eq!(events.last().unwrap()["x"].as_f64(), Some(650.0 / 400.0));
    // A press where another window is on top is refused before anything is sent.
    covered.store(true, Ordering::Relaxed);
    let sent = log.lock().unwrap().len();
    let error = provider.gesture("a", 7, 70, &arguments, true, None).await.unwrap_err();
    assert!(format!("{error:?}").contains("Another window covers window 81"));
    assert_eq!(log.lock().unwrap().len(), sent);
    // A window this chat never read cannot be aimed at.
    let unread = json!({ "events": [{ "do": "move", "x": 1, "y": 1, "window_id": 99 }] });
    let error = provider.gesture("a", 7, 70, &unread, true, None).await.unwrap_err();
    assert!(format!("{error:?}").contains("Read window 99"));
}

#[tokio::test]
async fn a_gesture_dropped_during_a_wait_still_lets_go() {
    let streamed = Arc::new(Mutex::new(Vec::new()));
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let seen = streamed.clone();
    helper.respond = Some(Box::new(move |request| {
        // The helper is still at it when the call is dropped.
        let reply = if request["close"] == true { Ok(json!({})) } else { Err("hang".into()) };
        seen.lock().unwrap().push(request);
        reply
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(Arc::default())));
    provider.frames.lock().unwrap().insert(
        70,
        Frame {
            picture: (400.0, 200.0),
            bounds: None,
        },
    );
    let events = json!([
        { "do": "down", "x": 10, "y": 10 },
        { "do": "wait", "ms": 3000 },
        { "do": "up" },
    ]);
    let arguments = json!({ "events": events });
    let gesture = provider.gesture("a", 7, 70, &arguments, true, None);
    assert!(
        tokio::time::timeout(Duration::from_millis(50), gesture)
            .await
            .is_err()
    );
    let streamed = streamed.lock().unwrap();
    assert_eq!(streamed.len(), 2, "{streamed:?}");
    assert_eq!(streamed[0]["events"][0]["t"], "down");
    assert_eq!(streamed[1]["close"], true);
}

#[tokio::test]
async fn a_canvas_application_takes_one_action_at_a_time() {
    let replay = Replay::new(|_, _| Value::Null);
    let two = json!({ "window_id": 70, "steps": [
        { "tool": "press_key", "args": { "key": "s" } },
        { "tool": "press_key", "args": { "key": "return" } },
    ] });
    let error = replay
        .run_in("Blender", super::STEPS, two)
        .await
        .unwrap_err();
    assert_eq!(error.code.as_deref(), Some(super::ONE_AT_A_TIME));
    assert!(replay.calls.lock().unwrap().is_empty(), "nothing was sent");
    let one = json!({ "window_id": 70, "steps": [
        { "tool": "press_key", "args": { "key": "s" } },
    ] });
    let result = replay.run_in("Blender", super::STEPS, one).await;
    assert!(result.map_err(|error| error.code).err() != Some(Some(super::ONE_AT_A_TIME.into())));
}

#[test]
fn system_keys_name_a_combination_or_one_special_key() {
    let (request, name) = system_request(&json!({ "keys": ["cmd", "space"] })).unwrap();
    assert_eq!(
        request,
        json!({ "method": "system_key", "keys": ["cmd", "space"] })
    );
    assert_eq!(name, "cmd+space");
    let (request, _) = system_request(&json!({ "special": "brightness_up" })).unwrap();
    assert_eq!(
        request,
        json!({ "method": "system_key", "name": "brightness_up" })
    );
    let (request, _) = system_request(&json!({ "gesture": "spotlight" })).unwrap();
    assert_eq!(request["method"], "system_gesture");
    for wrong in [
        json!({}),
        json!({ "keys": [] }),
        json!({ "keys": ["cmd"], "special": "mute" }),
        json!({ "keys": ["a", "b", "c", "d", "e", "f"] }),
    ] {
        assert!(system_request(&wrong).is_err(), "{wrong}");
    }
}

/// The consent check at the actual send must not trust the earlier result of
/// the prompt, even when ordinary application access is still valid.
#[tokio::test]
async fn input_guard_refuses_expired_or_stopped_calls_at_dispatch() {
    let _live = LIVE.lock().await;
    let session = "test-dispatch-guard";
    let replay = Replay::new(|_, _| Value::Null);
    let provider = Arc::new(replay.provider);
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    provider.access.admit(session, &app, |_| async {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Allow for this session"]}]}))
    }).await.unwrap();
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    let now = Instant::now();
    let mut check = InputCheck {
        call: &call, session, app: &app, window: 70, once: Some(now), destinations: &[],
    };
    check.validate(&provider.access, now).unwrap();
    assert!(check.validate(&provider.access, now + crate::grants::ONCE_FOR).is_err());
    // A long drawing keeps its approval until it has ended, and no longer.
    let long = check.while_it_runs(&provider.access, Duration::from_secs(60)).unwrap();
    long.validate(&provider.access, now + Duration::from_secs(60)).unwrap();
    assert!(long.validate(&provider.access, now + Duration::from_secs(100)).is_err());
    check.once = Some(now - crate::grants::ONCE_FOR);
    assert!(check.while_it_runs(&provider.access, Duration::from_secs(60)).is_err());
    let args = json!({"window_id":70,"session":session,"delivery_mode":"foreground"});
    let error = provider.reach(catalog::tool("click").unwrap(), &app, args.clone(),
        Some(&call), Some(&check)).await.unwrap_err();
    assert_eq!(error.code.as_deref(), Some("FOREGROUND_APPROVAL_EXPIRED"));
    assert!(replay.calls.lock().unwrap().iter().all(|v| v["tool"] == "list_windows"));
    check.once = None;
    call.grant_full(now);
    check.validate(&provider.access, now).unwrap();
    live::end_full_control(session);
    let before = replay.calls.lock().unwrap().len();
    assert!(provider.driver_checked("bring_to_front", &args, Some(&check)).await.is_err());
    assert_eq!(replay.calls.lock().unwrap().len(), before);
    assert!(!provider.access.denied(session, &app));
    call.grant_full(now);
    assert!(!call.full(), "an older in-flight approval cannot undo Stop");
    drop(call);
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn cross_window_checks_use_stable_identity_and_pin_process_and_generation() {
    let _live = LIVE.lock().await;
    let mut replay = Replay::new(|_, _| panic!("no input expected"));
    let answer = Arc::new(Mutex::new(json!({"name":"Target", "pid":9,
        "bundleId":"test.synthetic.target", "path":"/mock/target"})));
    let reply = answer.clone();
    replay.provider.helper.respond = Some(Box::new(move |request| {
        assert_eq!(request["method"], "application");
        assert_eq!(request["windowId"], 90);
        Ok(reply.lock().unwrap().clone())
    }));
    let provider = &replay.provider;
    let session = "test-target-guard";
    let target = provider.destination(90).await.unwrap();
    let destinations = [Destination {
        generation: provider.access.generation(session, &target).unwrap(),
        window: 90, app: target.clone(),
    }];
    provider.verify_destinations(session, &destinations).await.unwrap();
    answer.lock().unwrap()["pid"] = json!(10);
    assert!(provider.verify_destinations(session, &destinations).await.is_err());
    answer.lock().unwrap()["pid"] = json!(9);
    provider.access.admit(session, &target, |_| async {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Allow for this session"]}]}))
    }).await.unwrap();
    provider.access.revoke(&target.id()).unwrap();
    assert!(!provider.access.denied(session, &provider.destination(90).await.unwrap()));
    assert!(provider.verify_destinations(session, &destinations).await.is_err());
    *answer.lock().unwrap() = json!({"name":"Target", "pid":9});
    assert!(provider.destination(90).await.is_err());
}

#[test]
fn first_use_only_matches_named_application_selection() {
    let named = json!({"app":"Synthetic"});
    for name in ["launch_app", "list_windows", "get_window_state"] {
        let tool = catalog::tool(name).unwrap();
        assert!(selects_application(tool, &named));
        assert!(!selects_application(tool, &json!({"pid":7,"app":"Synthetic"})));
        assert!(!selects_application(tool, &json!({"app":"  "})));
    }
    for name in ["list_apps", "click", STEPS, GESTURE, SYSTEM_GESTURE] {
        assert!(!selects_application(catalog::tool(name).unwrap(), &named));
    }
}

fn three_keys() -> Value {
    json!({ "window_id": 70, "steps": [
        { "tool": "press_key", "args": { "key": "a" } },
        { "tool": "press_key", "args": { "key": "b" } },
        { "tool": "press_key", "args": { "key": "c" } },
    ] })
}

/// The driver's report of a batch ended after `executed` steps.
fn stopped_batch(executed: u64) -> Value {
    json!({
        "structuredContent": { "ok": false, "stopped": true, "executed": executed, "total": 3,
            "cut_short": null, "failed_step": null, "steps": [] },
        "content": [text(&format!("run_steps: stopped; {executed} of 3 step(s) ran"))],
    })
}

#[tokio::test]
async fn a_message_ends_a_batch_after_its_step_and_stop_reads_nothing_more() {
    use crate::interrupt::Asked;
    for asked in [Asked::AfterStep, Asked::Now] {
        // The person asks while the helper runs the batch.
        let replay = Replay::new(move |name, _| match name {
            STEPS => {
                Interrupt::current().raise(asked);
                stopped_batch(1)
            }
            "get_window_state" => json!({ "structuredContent": { "since_status": "diff" } }),
            _ => Value::Null,
        });
        let interrupt = Interrupt::default();
        let result = interrupt.scope(replay.run(STEPS, three_keys())).await;
        if asked == Asked::AfterStep {
            let said = joined(&result.unwrap());
            assert!(said.contains("1 of 3 step(s) ran"), "{said}");
            assert!(said.contains("the person sent a message"), "{said}");
            assert_eq!(replay.reads().len(), 1, "the model sees where it stopped");
        } else {
            assert!(result.unwrap_err().message.contains("1 of 3 step(s) ran"));
            assert!(replay.reads().is_empty());
        }
    }
}

#[tokio::test]
async fn a_stop_during_the_read_after_an_action_keeps_what_the_action_said() {
    let replay = Replay::new(|name, _| match name {
        STEPS => json!({ "structuredContent": checked_batch(), "content": [text("3 of 3 ran")] }),
        "get_window_state" => {
            Interrupt::current().raise(crate::interrupt::Asked::Now);
            json!({ "isError": true, "content": [text("cancelled")] })
        }
        _ => Value::Null,
    });
    let result = Interrupt::default().scope(replay.run(STEPS, three_keys())).await;
    assert_eq!(result.unwrap_err().message, "3 of 3 ran");
}

#[tokio::test]
async fn a_batch_sent_after_the_person_s_message_runs_nothing() {
    let replay = Replay::new(|_, _| Value::Null);
    let interrupt = Interrupt::default();
    interrupt.raise(crate::interrupt::Asked::AfterStep);
    let result = interrupt.scope(replay.run(STEPS, three_keys())).await;
    assert!(joined(&result.unwrap()).starts_with("None of the steps ran"));
    let calls = replay.calls.lock().unwrap();
    assert!(calls.iter().all(|call| call["tool"] != STEPS), "{calls:?}");
}

#[tokio::test]
async fn only_a_message_for_this_turn_ends_a_batch_and_it_stays_queued() {
    use crate::interrupt::{Asked, until_message};
    use dsh_core_agent::UserMessage;
    let agent = live_session("test-message-waits");
    let _signal = agent.begin_driver_turn(1).unwrap();
    let raised = async |wait: u64| {
        let interrupt = Interrupt::default();
        let call = async {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            Interrupt::current().asked()
        };
        interrupt.scope(until_message(&agent, call)).await
    };
    agent.followup(UserMessage::new_text("later", "user")).unwrap();
    agent.steer(UserMessage::new_text("a job ended", "job")).unwrap();
    assert_eq!(raised(150).await, Asked::Nothing);
    agent.steer(UserMessage::new_text("use the other tab", "user")).unwrap();
    // It was there before the batch began, so not even one step runs.
    assert_eq!(raised(0).await, Asked::AfterStep);
    let waiting = agent.inbox_state().next_step;
    assert_eq!(waiting.len(), 2, "the loop still delivers it");
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn a_checked_batch_ends_between_steps() {
    let ran = Arc::new(Mutex::new(0));
    let count = ran.clone();
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        Ok(match call["tool"].as_str().unwrap() {
            "list_windows" => json!({ "structuredContent": { "windows": [window(70)] },
                "content": [text("windows")] }),
            STEPS => {
                *count.lock().unwrap() += 1;
                Interrupt::current().raise(crate::interrupt::Asked::AfterStep);
                json!({ "structuredContent": checked_batch(), "content": [text("ran")] })
            }
            _ => json!({
                "content": [{ "type": "image", "mimeType": "image/png", "data": gray_png() }],
                "structuredContent": { "pid": 7, "window_id": 70 },
            }),
        })
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(Arc::default())));
    let app = Application::from_helper(&json!({ "name": "Test", "pid": 7 }));
    let mut steps = three_keys();
    steps["session"] = json!("a");
    steps["steps"][2]["look"] = json!({ "changed": true });
    let call = provider.reach(catalog::tool(STEPS).unwrap(), &app, steps, None, None);
    let said = joined(&Interrupt::default().scope(call).await.unwrap());
    assert_eq!(*ran.lock().unwrap(), 1);
    assert!(said.contains("Steps 2 to 3 did not run: the person sent"), "{said}");
}

/// What the real driver publishes for a value it wrote and read back.
fn published_value() -> Value {
    json!({ "effect": "confirmed", "route": "accessibility",
        "delivery": { "mode": "background" }, "evidence": [{ "kind": "value_readback" }] })
}

#[tokio::test]
async fn a_value_the_driver_read_back_needs_no_second_tree() {
    let replay = Replay::new(|name, _| match name {
        "set_value" => json!({ "structuredContent": published_value() }),
        _ => Value::Null,
    });
    let value = json!({ "window_id": 70, "element_token": "s1:1", "value": "75" });
    let result = replay.run("set_value", value).await.unwrap();
    assert_eq!(result[0]["text"], "Confirmed: the control reads back the new value.");
    assert!(replay.reads().is_empty());
}

#[tokio::test]
async fn text_the_driver_selected_is_not_doubted() {
    let replay = Replay::new(|name, _| match name {
        "hotkey" => {
            let mut published = published_value();
            published["evidence"][0]["detail"] = json!("the field reads back all its text as selected");
            json!({ "structuredContent": published })
        }
        _ => Value::Null,
    });
    let result = replay.run("hotkey", json!({ "window_id": 70, "keys": ["cmd", "a"] })).await.unwrap();
    assert_eq!(result[0]["text"], "Confirmed: all text of the field is selected.");
}

#[test]
fn a_number_is_text_where_only_text_is_taken() {
    let mut steps = json!({ "steps": [
        { "tool": "press_key", "args": { "key": 7 } },
        { "tool": "hotkey", "args": { "keys": ["cmd", 1] } },
        { "tool": "type_text", "args": { "text": 774_843 } },
        { "tool": "click", "args": { "x": 4, "y": 5 } },
    ] });
    with_texts(STEPS, &mut steps);
    assert_eq!(steps, json!({ "steps": [
        { "tool": "press_key", "args": { "key": "7" } },
        { "tool": "hotkey", "args": { "keys": ["cmd", "1"] } },
        { "tool": "type_text", "args": { "text": "774843" } },
        { "tool": "click", "args": { "x": 4, "y": 5 } },
    ] }));
    let mut value = json!({ "element_token": "s1:1", "value": 0.5 });
    with_texts("set_value", &mut value);
    assert_eq!(value["value"], "0.5");
}

/// Nor does an option that a drop-down does not have.
#[tokio::test]
async fn a_missing_option_does_not_count_as_input_that_failed() {
    let replay = Replay::new(|name, _| match name {
        "set_value" => json!({ "isError": true, "content": [text("No option")],
            "structuredContent": { "code": NO_SUCH_OPTION } }),
        _ => Value::Null,
    });
    for _ in 0..3 {
        let wrong = json!({ "window_id": 70, "element_token": "s1:1", "value": "Huge" });
        assert!(replay.run("set_value", wrong).await.is_err());
    }
    assert_eq!(replay.provider.failures.lock().unwrap().count("a", 7, 70), 0);
}

/// Opening it again gave no window, as with a browser whose windows were all
/// closed.
#[tokio::test]
async fn a_running_application_without_a_window_says_how_to_open_one() {
    let replay = Replay::new(|name, _| match name {
        "list_windows" => json!({ "structuredContent": { "windows": [] } }),
        "launch_app" => json!({ "structuredContent": { "pid": 7 } }),
        _ => Value::Null,
    });
    let started = Instant::now();
    let error = replay.run("get_window_state", json!({})).await.unwrap_err();
    assert!(error.message.contains("Test is running but has no window open"), "{}", error.message);
    assert!(error.message.contains("launch_app and urls"), "{}", error.message);
    assert!(started.elapsed() < OPENING);
}

/// They would lead to a question for the real pointer.
#[tokio::test]
async fn steps_with_wrong_arguments_do_not_count_as_input_that_failed() {
    let wrong = Arc::new(AtomicBool::new(true));
    let now = wrong.clone();
    let replay = Replay::new(move |name, _| match name {
        STEPS if now.load(Ordering::Relaxed) => json!({ "isError": true,
            "content": [text(&format!("run_steps {NOT_BEGUN}: step 1 of the batch"))],
            "structuredContent": { "ok": false, "code": INVALID_BATCH } }),
        STEPS => json!({ "isError": true, "content": [text("the button is gone")] }),
        _ => Value::Null,
    });
    let steps = json!({ "window_id": 70, "steps": [{ "tool": "press_key", "args": { "key": "a" } }] });
    for expected in [0, 0, 1] {
        wrong.store(expected == 0, Ordering::Relaxed);
        _ = replay.run(STEPS, steps.clone()).await;
        assert_eq!(replay.provider.failures.lock().unwrap().count("a", 7, 70), expected);
    }
}

#[test]
fn a_value_the_application_did_not_keep_is_read_again() {
    let windows = [Window { id: 70, title: "Editor".into(), on_screen: true, bounds: None }];
    for (key, value) in [
        ("route", json!("synthetic_events")),
        ("evidence", json!([{ "kind": "window_change" }])),
        ("evidence", Value::Null),
        ("effect", json!("unverifiable")),
        ("committed", json!("unproven")),
        ("committed", json!("not_committed")),
        ("escalation", json!({ "target": "pixel" })),
    ] {
        let mut report = published_value();
        report[key] = value.clone();
        let answer = json!({ "structuredContent": report });
        assert!(
            !observation::verified("set_value", &json!({}), &answer, &windows, &windows),
            "{key} {value}"
        );
    }
}

/// A gray window picture with one square from `x`.
fn squared_png(x: u32) -> String {
    let mut canvas = image::RgbImage::from_pixel(200, 100, image::Rgb([40, 40, 40]));
    for y in 50..60 {
        for x in x..x + 10 {
            canvas.put_pixel(x, y, image::Rgb([230, 120, 20]));
        }
    }
    let mut png = Vec::new();
    canvas.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(png)
}

/// A provider whose windows show `square`, and what its helper was asked.
fn drawn(square: Arc<Mutex<u32>>) -> (ComputerUse, Arc<Mutex<Vec<Value>>>, Arc<Kept>) {
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    helper.respond = Some(Box::new(move |call| {
        seen.lock().unwrap().push(call.clone());
        if call["method"] == "stream" {
            return Ok(json!({ "buttons": true }));
        }
        let args = &call["arguments"];
        Ok(match call["tool"].as_str().unwrap() {
            "list_windows" => json!({ "structuredContent": { "windows": [window(70)] },
                "content": [text("windows")] }),
            "get_window_state" => {
                let since = args["since"].is_string().then_some("no_change");
                let mut content = vec![text("rows")];
                if args["include_screenshot"] == true {
                    let data = squared_png(*square.lock().unwrap());
                    content.push(json!({ "type": "image", "mimeType": "image/png", "data": data }));
                }
                json!({ "content": content, "structuredContent": {
                    "pid": 7, "window_id": 70, "snapshot_id": "s1", "element_count": 1,
                    "since_status": since, "screenshot_width": 200, "screenshot_height": 100,
                    "elements": [{ "element_index": 1, "role": "AXButton", "label": "Save",
                        "screenshot_frame": { "x": 20, "y": 30, "w": 40, "h": 20 } }],
                } })
            }
            _ => json!({ "content": [text("Sent, effect not verified: input.")],
                "structuredContent": { "effect": "unverifiable" } }),
        })
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let kept = Arc::new(Kept::default());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(kept.clone())));
    provider.pictures.store(false, Ordering::Relaxed);
    (provider, calls, kept)
}

async fn on_test(
    provider: &ComputerUse,
    tool: &str,
    mut args: Value,
) -> Result<Vec<Value>, HarnessError> {
    args["session"] = json!("a");
    args["window_id"] = json!(70);
    let app = Application::from_helper(&json!({ "name": "Test", "pid": 7 }));
    provider.reach(catalog::tool(tool).unwrap(), &app, args, None, None).await
}

#[tokio::test]
async fn a_click_says_what_it_was_on_and_whether_the_screen_changed() {
    let square = Arc::new(Mutex::new(100));
    let (provider, _, _) = drawn(square.clone());
    on_test(&provider, "get_window_state", json!({ "picture": true })).await.unwrap();
    let click = || json!({ "x": 30, "y": 40 });
    let said = joined(&on_test(&provider, "click", click()).await.unwrap());
    assert!(said.starts_with("Nothing changed on screen: "), "{said}");
    assert!(said.contains("(30, 40) was on AXButton \"Save\""), "{said}");
    assert!(!said.contains("not verified"), "{said}");
    *square.lock().unwrap() = 120;
    let said = joined(&on_test(&provider, "click", click()).await.unwrap());
    assert!(said.starts_with("The picture changed"), "{said}");
    assert!(said.contains("x 100 to 130, y 50 to 60"), "{said}");
}

#[tokio::test]
async fn a_chat_gets_a_picture_again_only_when_it_has_not_seen_it() {
    let square = Arc::new(Mutex::new(100));
    let (provider, _, _) = drawn(square.clone());
    let shown = async |chat: &str| {
        let mut observed = Observed::default();
        let content = provider.show(chat, 7, 70, &mut observed).await.unwrap();
        (content.iter().any(|block| block["type"] == "image"), observed.line())
    };
    assert!(shown("a").await.0);
    let (again, said) = shown("a").await;
    assert!(!again && said.starts_with("Nothing changed on screen: "), "{said}");
    // The other chat works in the same window and has no picture of it yet.
    let (first, said) = shown("b").await;
    assert!(first && !said.contains("last picture"), "{said}");
    *square.lock().unwrap() = 120;
    assert!(shown("b").await.0);
    assert!(shown("a").await.0);
    assert!(!shown("b").await.0);
}

/// What each read after the first asked for: a picture, and the tree.
fn reads_after_first(calls: &Mutex<Vec<Value>>) -> Vec<(bool, bool)> {
    let calls = calls.lock().unwrap();
    let reads = calls.iter().filter(|call| call["tool"] == "get_window_state").skip(1);
    reads
        .map(|call| {
            let args = &call["arguments"];
            assert!(args.get("picture").is_none(), "the driver never sees the option");
            (args["include_screenshot"] == true, args["include_accessibility_tree"] != false)
        })
        .collect()
}

/// The rows change after every action in a [`drawn`] window.
fn with_changing_rows(provider: &mut ComputerUse) {
    let respond = provider.helper.respond.take().unwrap();
    provider.helper.respond = Some(Box::new(move |call| {
        let mut answer = respond(call)?;
        if answer["structuredContent"]["since_status"] == "no_change" {
            answer["structuredContent"]["since_status"] = json!("diff");
        }
        Ok(answer)
    }));
}

/// The next call would only look whether it worked.
#[tokio::test]
async fn an_action_without_a_picture_returns_one_when_its_rows_show_no_change() {
    let square = Arc::new(Mutex::new(100));
    let (provider, calls, kept) = drawn(square.clone());
    provider.pictures.store(true, Ordering::Relaxed);
    on_test(&provider, "get_window_state", json!({})).await.unwrap();
    *square.lock().unwrap() = 120;
    let click = || json!({ "x": 1, "y": 1, "picture": false });
    let said = joined(&on_test(&provider, "click", click()).await.unwrap());
    assert!(said.starts_with("The picture changed"), "{said}");
    // The rows once, and then the picture without them.
    assert_eq!(reads_after_first(&calls), [(false, true), (true, false)]);
    assert_eq!(kept.0.lock().unwrap().len(), 2);
    // Without Screen Recording there is nothing to take it with.
    provider.blind.store(true, Ordering::Relaxed);
    on_test(&provider, "click", click()).await.unwrap();
    assert_eq!(kept.0.lock().unwrap().len(), 2);
}

/// A provider whose application "Test" has no window until `shows` is asked
/// for the list so often after it was opened, and its helper's calls.
fn opening(shows: usize, already: bool) -> (ComputerUse, Arc<Mutex<Vec<Value>>>) {
    use std::sync::atomic::AtomicUsize;
    let calls = Arc::new(Mutex::new(Vec::<Value>::new()));
    let (seen, lists) = (calls.clone(), AtomicUsize::new(0));
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        seen.lock().unwrap().push(call.clone());
        if call["method"] == "application" {
            let name = if call["pid"] == 9 { "Other" } else { "Test" };
            return Ok(json!({ "name": name, "pid": call["pid"], "bundleId": format!("test.{name}"), "path": format!("/Applications/{name}.app") }));
        }
        let args = &call["arguments"];
        Ok(match call["tool"].as_str().unwrap() {
            "launch_app" => json!({ "content": [text("opened")],
                "structuredContent": { "pid": if args["urls"][0] == "other" { 9 } else { 7 }, "windows": [] } }),
            "list_windows" => {
                let opened = seen.lock().unwrap().iter().any(|call| call["tool"] == "launch_app");
                let shown = opened && lists.fetch_add(1, Ordering::Relaxed) >= shows;
                let mut listed = window(70);
                listed["title"] = json!(if shown { "New page" } else { "Start" });
                let windows = if shown || already { vec![listed] } else { Vec::new() };
                json!({ "content": [text("windows")], "structuredContent": { "windows": windows } })
            }
            tool => json!({ "content": [text(&format!("{tool} of {}", args["window_id"]))],
                "structuredContent": { "pid": 7, "window_id": args["window_id"], "snapshot_id": "s1", "element_count": 3 } }),
        })
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(NoImages));
    provider.pictures.store(false, Ordering::Relaxed);
    (provider, calls)
}

#[tokio::test]
async fn an_opened_application_answers_with_its_window() {
    let launch = catalog::tool("launch_app").unwrap();
    let app = |pid: Option<i64>| {
        let mut app = Application::from_helper(&json!({ "name": "Test", "bundleId": "test.Test", "path": "/Applications/Test.app" }));
        app.pid = pid;
        app
    };
    // It takes a moment to show one.
    let (provider, _) = opening(2, false);
    let args = json!({ "session": "a", "app": "Test" });
    let said = joined(&provider.reach(launch, &app(None), args, None, None).await.unwrap());
    assert!(said.starts_with("opened\nTest: pid 7, window_id 70"), "{said}");
    assert!(said.contains("get_window_state of 70"), "{said}");
    // A page opens in a window that was there, whose title then changes.
    let (provider, calls) = opening(2, true);
    let args = |url: &str| json!({ "session": "a", "app": "Test", "urls": [url] });
    let said = joined(&provider.reach(launch, &app(Some(7)), args("page"), None, None).await.unwrap());
    assert!(said.contains("New page") && said.contains("get_window_state of 70"), "{said}");
    // What another application opened is not read: the person allowed this one.
    calls.lock().unwrap().clear();
    let said = joined(&provider.reach(launch, &app(Some(7)), args("other"), None, None).await.unwrap());
    assert_eq!(said, "opened");
    assert!(calls.lock().unwrap().iter().all(|call| call["tool"] != "get_window_state"));
}

#[tokio::test]
async fn an_application_that_shows_no_window_still_answers() {
    let (provider, _) = opening(usize::MAX, false);
    let app = Application::from_helper(&json!({ "name": "Test", "bundleId": "test.Test", "path": "/Applications/Test.app" }));
    let args = json!({ "session": "a", "app": "Test" });
    let started = Instant::now();
    let launch = catalog::tool("launch_app").unwrap();
    assert_eq!(joined(&provider.reach(launch, &app, args, None, None).await.unwrap()), "opened");
    assert!(started.elapsed() < OPENING);
}

#[tokio::test]
async fn every_action_returns_a_picture_in_its_one_read_unless_none_is_wanted() {
    let (mut provider, calls, kept) = drawn(Arc::new(Mutex::new(100)));
    with_changing_rows(&mut provider);
    provider.pictures.store(true, Ordering::Relaxed);
    on_test(&provider, "get_window_state", json!({})).await.unwrap();
    on_test(&provider, "press_key", json!({ "key": "a" })).await.unwrap();
    on_test(&provider, "press_key", json!({ "key": "a", "picture": false })).await.unwrap();
    on_test(&provider, "click", json!({ "x": 1, "y": 1, "picture": false })).await.unwrap();
    assert_eq!(reads_after_first(&calls), [(true, true), (false, true), (false, true)]);
    assert_eq!(kept.0.lock().unwrap().len(), 2);
    assert!(calls.lock().unwrap().iter().all(|call| call["arguments"].get("picture").is_none()));
    // Without Screen Recording there is nothing to take it with.
    provider.blind.store(true, Ordering::Relaxed);
    on_test(&provider, "press_key", json!({ "key": "a" })).await.unwrap();
    assert_eq!(reads_after_first(&calls).last(), Some(&(false, true)));
}

#[tokio::test]
async fn a_read_and_a_gesture_honour_no_picture() {
    let (provider, calls, kept) = drawn(Arc::new(Mutex::new(100)));
    provider.pictures.store(true, Ordering::Relaxed);
    on_test(&provider, "get_window_state", json!({})).await.unwrap();
    on_test(&provider, "get_window_state", json!({ "picture": false })).await.unwrap();
    assert_eq!(reads_after_first(&calls), [(false, true)]);
    let events = json!([{ "do": "move", "x": 5, "y": 5 }]);
    let sent = on_test(&provider, GESTURE, json!({ "events": events, "picture": false }));
    let said = joined(&sent.await.unwrap());
    assert!(said.starts_with("Sent. What it did was not observed; get_window_state with picture: true shows the window."), "{said}");
    assert_eq!(reads_after_first(&calls).len(), 1);
    assert_eq!(kept.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_confirmed_value_comes_with_a_picture_and_no_second_tree() {
    let replay = Replay::new(|name, _| match name {
        "set_value" => json!({ "structuredContent": published_value() }),
        _ => Value::Null,
    });
    replay.provider.pictures.store(true, Ordering::Relaxed);
    let value = json!({ "window_id": 70, "element_token": "s1:1", "value": "75" });
    replay.run("set_value", value).await.unwrap();
    let reads = replay.reads();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0]["include_accessibility_tree"], false);
    assert_eq!(reads[0]["include_screenshot"], true);
}

#[tokio::test]
async fn the_driver_s_batching_reminder_reaches_the_model() {
    let replay = Replay::new(|name, _| match name {
        // As `batch_nudge.rs` in the driver writes it, after another hint.
        "press_key" => json!({ "structuredContent": { "effect": "unverifiable",
            "hint": "Check it. Send known next actions in one run_steps call with observe:{}" } }),
        "hotkey" => json!({ "structuredContent": { "effect": "unverifiable", "hint": "Check it." } }),
        _ => Value::Null,
    });
    let said = joined(&replay.run("press_key", json!({ "window_id": 70, "key": "a" })).await.unwrap());
    assert!(said.ends_with("Send the next actions you already know in one run_steps call."), "{said}");
    assert!(!said.contains("observe:"), "run_steps here has no such option");
    let said = joined(&replay.run("hotkey", json!({ "window_id": 70, "keys": ["a"] })).await.unwrap());
    assert!(!said.contains("run_steps"), "{said}");
}

#[tokio::test]
async fn a_stopped_gesture_says_how_far_it_got() {
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(|request| {
        assert_eq!(request["method"], "stream", "nothing is read after a stop");
        Interrupt::current().raise(crate::interrupt::Asked::Now);
        Ok(json!({ "buttons": true, "sent": 3, "stopped": true }))
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Keeping(Arc::default())));
    let frame = Frame { picture: (400.0, 200.0), bounds: None };
    provider.frames.lock().unwrap().insert(70, frame);
    let arguments = json!({ "events": [
        { "do": "down", "x": 10, "y": 10 }, { "do": "move", "x": 90, "y": 10 }, { "do": "up" },
    ] });
    let gesture = provider.gesture("a", 7, 70, &arguments, true, None);
    let error = Interrupt::default().scope(gesture).await.unwrap_err();
    // One press, five small moves, two over the target, one release.
    assert!(error.message.contains("after 3 of its 9 small events"), "{error:?}");
}

/// The approval of a gesture still ends it while the helper paces it.
#[tokio::test]
async fn a_gesture_ends_when_its_approval_is_withdrawn() {
    let _live = LIVE.lock().await;
    let session = "test-gesture-guard";
    let streamed = Arc::new(Mutex::new(Vec::new()));
    let seen = streamed.clone();
    let mut replay = Replay::new(|_, _| Value::Null);
    replay.provider.helper.respond = Some(Box::new(move |request| {
        let reply = if request["close"] == true { Ok(json!({})) } else { Err("hang".into()) };
        seen.lock().unwrap().push(request);
        reply
    }));
    let provider = Arc::new(replay.provider);
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    provider.access.admit(session, &app, |_| async {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Allow for this session"]}]}))
    }).await.unwrap();
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, GESTURE).await.unwrap();
    call.grant_full(Instant::now());
    let check = InputCheck {
        call: &call, session, app: &app, window: 70, once: None, destinations: &[],
    };
    let frame = Frame { picture: (400.0, 200.0), bounds: None };
    provider.frames.lock().unwrap().insert(70, frame);
    let arguments = json!({ "delivery_mode": "foreground", "events": [
        { "do": "down", "x": 10, "y": 10 }, { "do": "wait", "ms": 3000 }, { "do": "up" },
    ] });
    let gesture = provider.gesture(session, 7, 70, &arguments, true, Some(&check));
    let (result, ()) = tokio::join!(gesture, async {
        tokio::time::sleep(Duration::from_millis(80)).await;
        live::end_full_control(session);
    });
    assert_eq!(result.unwrap_err().message, live::interrupted().message);
    assert_eq!(streamed.lock().unwrap().last().unwrap()["close"], true);
    drop(call);
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn a_batch_runs_a_gesture_between_its_other_steps() {
    let (provider, calls, _) = drawn(Arc::new(Mutex::new(100)));
    on_test(&provider, "get_window_state", json!({ "picture": true })).await.unwrap();
    calls.lock().unwrap().clear();
    let line = json!([
        { "do": "down", "x": 10, "y": 10 }, { "do": "move", "x": 60, "y": 10 }, { "do": "up" },
    ]);
    let batch = json!({ "steps": [
        { "tool": "press_key", "args": { "key": "p" } },
        { "tool": "gesture", "args": { "events": line }, "wait_for": { "name": "Pen" },
          "expect": { "text": "1 stroke" } },
        { "tool": "press_key", "args": { "key": "v" } },
    ] });
    let said = joined(&on_test(&provider, STEPS, batch).await.unwrap());
    assert!(said.contains("All 3 steps ran."), "{said}");
    assert!(!said.contains("checks held"), "{said}");
    let sent: Vec<String> = calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|call| {
            let step = &call["arguments"]["steps"][0];
            match (call["method"].as_str(), step["tool"].as_str()) {
                (Some("stream"), _) if call["close"] == true => None,
                (Some("stream"), _) => Some("gesture".into()),
                (_, Some(_)) => step["args"]["key"].as_str().map(str::to_owned),
                _ if step.is_object() => step.as_object().unwrap().keys().next().cloned(),
                _ => None,
            }
        })
        .collect();
    assert_eq!(sent, ["p", "wait_for", "gesture", "expect", "v"]);
}

#[tokio::test]
async fn a_gesture_step_keeps_to_its_window_and_its_picture() {
    let (provider, calls, _) = drawn(Arc::new(Mutex::new(100)));
    let batch = |x: i64, window: Value| {
        let events = json!([{ "do": "move", "x": x, "y": 5, "window_id": window }]);
        json!({ "steps": [{ "tool": "gesture", "args": { "events": events } }] })
    };
    let across = on_test(&provider, STEPS, batch(5, json!(81))).await.unwrap_err();
    assert!(format!("{across:?}").contains("into another window"), "{across:?}");
    // Never read, and then aimed outside of its picture.
    for x in [5, 900] {
        let said = joined(&on_test(&provider, STEPS, batch(x, Value::Null)).await.unwrap());
        assert!(said.contains("Step 1 failed"), "{said}");
        on_test(&provider, "get_window_state", json!({ "picture": true })).await.unwrap();
    }
    assert!(calls.lock().unwrap().iter().all(|call| call["method"] != "stream"));
}

#[test]
fn a_gesture_step_is_never_moved_to_the_real_pointer() {
    let steps = json!({ "steps": [{ "tool": "gesture", "args": { "events": [] } }] });
    assert_eq!(foreground_actions(STEPS, &steps), None);
    let asked = json!({ "steps": [{ "tool": "gesture", "args": { "delivery_mode": "foreground" } }] });
    assert_eq!(foreground_actions(STEPS, &asked).as_deref(), Some(GESTURE));
}

#[tokio::test]
async fn windows_without_an_application_are_those_this_chat_may_use() {
    let mail = || json!({ "name": "Mail", "pid": 8, "bundleId": "com.apple.mail", "path": "/Mail.app" });
    let mut replay = Replay::new(|_, _| Value::Null);
    let (access, _directory) = crate::access::tests::access("in-use");
    replay.provider.access = access;
    replay.provider.helper.respond = Some(Box::new(move |request| {
        if request["method"] == "application" {
            return match request["pid"].as_i64().unwrap() {
                7 => Ok(json!({ "name": "Notes", "pid": 7 })),
                8 => Ok(mail()),
                _ => Err("no such process".into()),
            };
        }
        let asked = request["arguments"].as_object().unwrap();
        assert!(asked.keys().all(|key| key == "session"), "{asked:?}");
        let row = |pid: i64, id: i64, title: &str| {
            let mut row = window(id);
            row["pid"] = json!(pid);
            row["title"] = json!(title);
            row
        };
        Ok(json!({ "content": [], "structuredContent": { "windows": [
            row(7, 70, "Shopping"), row(8, 80, "A private subject"), row(9, 90, "Gone"),
            row(7, 71, "Ideas"),
        ] } }))
    }));
    let provider = &replay.provider;
    let notes = Application::from_helper(&json!({ "name": "Notes", "pid": 7 }));
    let list = async || {
        let content = provider.windows_in_use("in-use", &json!({ "session": "in-use" }), None).await;
        let (content, windows) = content.unwrap();
        (joined(&content), json!(windows))
    };
    let (said, windows) = list().await;
    assert_eq!(windows, json!([]));
    assert!(said.contains("no application with a window yet"), "{said}");
    assert!(said.contains("Notes, Mail"), "{said}");
    provider.access.admit("in-use", &notes, |_| async {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Allow for this session"]}]}))
    }).await.unwrap();
    let (said, windows) = list().await;
    assert_eq!(windows, json!([
        { "app_name": "Notes", "pid": 7, "window_id": 70, "title": "Shopping" },
        { "app_name": "Notes", "pid": 7, "window_id": 71, "title": "Ideas" },
    ]));
    assert!(said.contains("Notes: pid 7. Windows: 70 \"Shopping\", 71 \"Ideas\"."), "{said}");
    // What a window shows can be named instead of its application. A title
    // the chat may not read is not told apart.
    let titled = async |name: &str| {
        let arguments = json!({ "session": "in-use", "app": name });
        joined(&provider.windows_in_use("in-use", &arguments, Some(name)).await.unwrap().0)
    };
    // Arguments of the call that asked are none of the list's.
    let read = json!({ "session": "in-use", "max_elements": 8, "picture": false });
    provider.windows_in_use("in-use", &read, None).await.unwrap();
    let found = titled("shopping").await;
    assert!(found.starts_with("No application is called shopping. These windows have that in their title:"), "{found}");
    assert!(found.contains("Notes: pid 7. Windows: 70 \"Shopping\"."), "{found}");
    let hidden = titled("private subject").await;
    assert!(hidden.contains("no window this chat may read has that in its title"), "{hidden}");
    assert!(hidden.contains(": Mail."), "{hidden}");
    assert!(said.contains(": Mail."), "{said}");
    assert!(!said.contains("private"), "{said}");
    // An application the person refused is not offered again.
    _ = provider.access.admit("in-use", &Application::from_helper(&mail()), |_| async {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Always deny"]}]}))
    }).await;
    let (said, _) = list().await;
    assert!(!said.contains("Mail"), "{said}");
}

#[tokio::test]
async fn the_application_is_looked_up_again_only_after_a_wait() {
    let mut replay = Replay::new(|_, _| Value::Null);
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    replay.provider.helper.respond = Some(Box::new(move |request| {
        assert_eq!(request["method"], "application");
        *count.lock().unwrap() += 1;
        Ok(json!({ "name": "Another", "pid": 7 }))
    }));
    let app = Application::from_helper(&json!({ "name": "Test", "pid": 7 }));
    let click = catalog::tool("click").unwrap();
    let still = async |looked_up: Instant| {
        let found = replay.provider.still(click, &json!({ "pid": 7 }), &app, looked_up).await;
        (found.unwrap().name, *asked.lock().unwrap())
    };
    assert_eq!(still(Instant::now()).await, ("Test".into(), 0));
    let before = Instant::now().checked_sub(super::FRESH).unwrap();
    assert_eq!(still(before).await, ("Another".into(), 1));
}

/// A helper whose window 70 is 1600 by 800 points at (100, 50), last shown
/// half as large, with a prompt over part of it.
fn behind_a_prompt(refusal: &'static str) -> Replay {
    let mut replay = Replay::new(|_, _| Value::Null);
    let calls = replay.calls.clone();
    replay.provider.helper.respond = Some(Box::new(move |request| {
        calls.lock().unwrap().push(request.clone());
        match (request["method"].as_str().unwrap(), request["tool"].as_str()) {
            ("window_info", _) => Ok(json!({
                "windows": { "70": { "pid": 7, "bounds": [100.0, 50.0, 1600.0, 800.0] } },
                "prompts": [[700.0, 250.0, 400.0, 200.0], [5000.0, 0.0, 300.0, 200.0]],
            })),
            ("stream", _) if request["close"] == true => Ok(json!({})),
            ("stream", _) => Err(refusal.into()),
            (_, Some("list_windows")) => {
                Ok(json!({ "structuredContent": { "windows": [window(70)] }, "content": [] }))
            }
            _ => Ok(json!({ "isError": true, "content": [text(refusal)] })),
        }
    }));
    let frame = Frame { picture: (800.0, 400.0), bounds: Some([100.0, 50.0, 1600.0, 800.0]) };
    replay.provider.frames.lock().unwrap().insert(70, frame);
    replay
}

#[tokio::test]
async fn a_refusal_for_a_prompt_says_where_it_is_in_the_picture() {
    const SAID: &str = "x 300 to 500, y 100 to 200 of window 70's picture, which does not show it";
    let replay = behind_a_prompt("Another window, a system security or consent prompt (a), is in front there");
    let place = json!({ "window_id": 70, "x": 400, "y": 150 });
    let steps = json!({ "window_id": 70, "steps": [{ "tool": "click", "args": { "x": 400, "y": 150 } }] });
    let events = json!([{ "do": "down", "x": 400, "y": 150 }, { "do": "up" }]);
    let gesture = json!({ "window_id": 70, "delivery_mode": "foreground", "events": events });
    for (tool, arguments) in [("click", place.clone()), (STEPS, steps), (GESTURE, gesture)] {
        let error = replay.run(tool, arguments).await.unwrap_err();
        assert!(error.message.contains(SAID), "{tool}: {}", error.message);
    }
    // Any other failure asks for nothing more.
    let replay = behind_a_prompt("the window is gone");
    let error = replay.run("click", place).await.unwrap_err();
    assert!(!error.message.contains("does not show it"), "{}", error.message);
    assert!(replay.calls.lock().unwrap().iter().all(|call| call["method"] != "window_info"));
}

#[tokio::test]
async fn a_background_drag_from_the_edge_of_a_window_is_not_sent() {
    let replay = behind_a_prompt("sent");
    let drag = |x: i64, y: i64| json!({ "window_id": 70, "from_x": x, "from_y": y, "to_x": 90, "to_y": 90 });
    let events = json!([{ "do": "down", "x": 1, "y": 90 }, { "do": "move", "x": 90, "y": 90 }, { "do": "up" }]);
    let gesture = json!({ "window_id": 70, "events": events });
    let step = json!({ "window_id": 70, "steps": [{ "tool": "drag", "args": drag(799, 90) }] });
    for (tool, arguments) in [
        ("drag", drag(1, 90)), ("drag", drag(90, 399)), (GESTURE, gesture.clone()), (STEPS, step),
    ] {
        let error = replay.run(tool, arguments).await.unwrap_err();
        assert!(error.message.contains("resize it. Start at least 3 pixels"), "{tool}: {}", error.message);
    }
    let acted = |call: &Value| call["method"] == "stream" || call["tool"] == "drag" || call["tool"] == STEPS;
    assert!(!replay.calls.lock().unwrap().iter().any(acted));
    // Inside the edge it is a drag; with the real pointer a resize was meant.
    let mut meant = gesture;
    meant["delivery_mode"] = json!("foreground");
    for (tool, arguments) in [("drag", drag(4, 90)), (GESTURE, meant)] {
        let error = replay.run(tool, arguments).await.unwrap_err();
        assert!(!error.message.contains("resize"), "{tool}: {}", error.message);
    }
    assert_eq!(replay.calls.lock().unwrap().iter().filter(|call| acted(call) && call["close"] != true).count(), 2);
}

#[tokio::test]
async fn an_action_that_moved_or_resized_its_window_says_so_first() {
    let listed = std::sync::atomic::AtomicBool::new(false);
    let replay = Replay::new(move |name, _| match name {
        "list_windows" => {
            let width = if listed.swap(true, Ordering::Relaxed) { 640 } else { 800 };
            let mut row = window(70);
            row["bounds"] = json!({ "x": 0, "y": 0, "width": width, "height": 600 });
            json!({ "structuredContent": { "windows": [row] } })
        }
        _ => Value::Null,
    });
    let said = replay.run("click", json!({ "window_id": 70, "x": 9, "y": 9 })).await.unwrap();
    let first = said[0]["text"].as_str().unwrap();
    assert!(first.contains("Window 70 was resized, from 800 by 600 points to 640 by 600"), "{first}");
}

#[tokio::test]
async fn a_gesture_after_which_its_window_is_smaller_says_so_first() {
    let mut replay = Replay::new(|_, _| Value::Null);
    replay.provider.helper.respond = Some(Box::new(|request| {
        Ok(match request["method"].as_str().unwrap() {
            "window_info" => json!({ "windows": { "70": { "pid": 7, "bounds": [0.0, 0.0, 640.0, 600.0] } } }),
            _ => json!({ "content": [text("read")] }),
        })
    }));
    let frame = Frame { picture: (800.0, 600.0), bounds: Some([0.0, 0.0, 800.0, 600.0]) };
    replay.provider.frames.lock().unwrap().insert(70, frame);
    let events = json!([{ "do": "down", "x": 90, "y": 90 }, { "do": "up" }]);
    let said = replay.run(GESTURE, json!({ "window_id": 70, "events": events })).await.unwrap();
    let first = said[0]["text"].as_str().unwrap();
    assert!(first.contains("Window 70 was resized, from 800 by 600 points to 640 by 600"), "{first}");
}

#[tokio::test]
async fn an_element_or_a_window_that_was_read_names_its_process() {
    let replay = Replay::new(|name, _| match name {
        "get_window_state" => json!({ "structuredContent": { "snapshot_id": "s1", "element_count": 2 } }),
        _ => Value::Null,
    });
    replay.run("get_window_state", json!({ "window_id": 70 })).await.unwrap();
    let named = |tool: &str, mut arguments: Value| {
        let tool = catalog::tool(tool).unwrap();
        replay.provider.name_process(tool, "a", &mut arguments).map(|()| arguments)
    };
    for tool in ["click", "scroll", "type_text", "press_key", "hotkey", "set_value"] {
        let arguments = named(tool, json!({ "element_token": "s1:4" })).unwrap();
        assert_eq!((&arguments["pid"], &arguments["window_id"]), (&json!(7), &json!(70)), "{tool}");
    }
    assert_eq!(named("click", json!({ "window_id": 70, "x": 1, "y": 1 })).unwrap()["pid"], 7);
    // The steps of a batch may go on in a window that one of them opens.
    let batch = json!({ "steps": [{ "expect": {} }, { "tool": "click", "args": { "element_token": "s1:4" } }] });
    let batch = named(STEPS, batch).unwrap();
    assert_eq!((&batch["pid"], &batch["window_id"]), (&json!(7), &Value::Null));
    let error = named("click", json!({ "element_token": "s8:4" })).unwrap_err();
    assert!(error.message.contains("s8:4 is not from a window this chat has read"), "{}", error.message);
    // A process the model named stays.
    assert_eq!(named("click", json!({ "pid": 9, "element_token": "s1:4" })).unwrap()["pid"], 9);
}

/// Pictures a test makes: what the source was asked, and a hand on it.
mod eyes {
    use super::super::web::{Ask, Pictures, Seen, Stream};
    use super::*;
    use tokio::sync::mpsc;

    pub(super) static OPEN: Mutex<Vec<(Ask, mpsc::UnboundedSender<Seen>)>> = Mutex::new(Vec::new());
    pub(super) static WANTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    pub(super) static RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    pub(super) static MOVED: AtomicBool = AtomicBool::new(false);

    struct Eye;

    impl Stream for Eye {
        fn want(&mut self) {
            WANTED.fetch_add(1, Ordering::SeqCst);
        }
        fn tune(&mut self, _: u32, _: u32) {}
        fn check(&self) -> bool {
            !MOVED.load(Ordering::SeqCst)
        }
    }

    impl Drop for Eye {
        fn drop(&mut self) {
            RUNNING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn open(ask: Ask, seen: mpsc::UnboundedSender<Seen>) -> Box<dyn Stream> {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        OPEN.lock().unwrap().push((ask, seen));
        Box::new(Eye)
    }

    pub(super) fn pictures() -> Pictures {
        OPEN.lock().unwrap().clear();
        WANTED.store(0, Ordering::SeqCst);
        MOVED.store(false, Ordering::SeqCst);
        Pictures { open, locked: || false }
    }

    pub(super) fn see(data: &str) {
        let picture = Seen::Picture { width: 960, height: 540, data: data.into() };
        assert!(OPEN.lock().unwrap().last().unwrap().1.send(picture).is_ok());
    }
}

/// A page following a chat whose agent works in window 70.
struct Page {
    up: tokio::sync::mpsc::Sender<Value>,
    down: tokio::sync::mpsc::Receiver<Value>,
    generation: u64,
    n: u64,
}

impl Page {
    async fn open(provider: &Arc<ComputerUse>, session: &str, pictures: Option<super::web::Pictures>) -> Self {
        let (up, uplink) = tokio::sync::mpsc::channel(64);
        let mut down = provider.follow_with(session.into(), uplink, pictures);
        let first = heard(&mut down).await;
        let generation = first["target"]["generation"].as_u64().unwrap_or(0);
        Self { up, down, generation, n: 0 }
    }

    async fn say(&self, command: Value) {
        self.up.send(command).await.unwrap();
    }

    async fn act(&mut self, action: &str) -> Value {
        self.n += 1;
        let n = self.n;
        self.say(json!({"do":{"n":n,"generation":self.generation,"action":action,"size":[960,540]}})).await;
        loop {
            let told = heard(&mut self.down).await;
            if told["seen"] == n {
                return told;
            }
        }
    }

    async fn watch(&mut self) {
        self.say(json!({"watch":{"id":1,"generation":self.generation,"edge":1400,"rate":60}})).await;
    }

    async fn input(&self, input: live::Input) {
        self.say(json!({"input":{"generation":self.generation,"event":input.json()}})).await;
    }
}

async fn heard(down: &mut tokio::sync::mpsc::Receiver<Value>) -> Value {
    tokio::time::timeout(Duration::from_secs(20), down.recv()).await.expect("nothing was said").expect("the channel closed")
}

/// A provider whose helper records streamed input and takes `shot` pictures.
fn followed(shot: impl Fn(usize) -> Value + Send + Sync + 'static) -> (Arc<ComputerUse>, Arc<Mutex<Vec<Value>>>) {
    let mut replay = Replay::new(|_, _| Value::Null);
    let requests = replay.calls.clone();
    let shots = std::sync::atomic::AtomicUsize::new(0);
    replay.provider.helper.respond = Some(Box::new(move |call| {
        let answer = match call["method"].as_str() {
            Some("application") => json!({"name":"Test","pid":7}),
            Some("stream") => json!({"buttons":true}),
            _ => shot(shots.fetch_add(1, Ordering::SeqCst)),
        };
        requests.lock().unwrap().push(call);
        Ok(answer)
    }));
    (Arc::new(replay.provider), replay.calls)
}

async fn working(provider: &Arc<ComputerUse>, session: &str) -> Arc<Agent> {
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    provider
        .access
        .admit(session, &app, |_| async {
            Ok(json!({"answers":[{"id":"cua-app-access", "selected":["Allow for this session"]}]}))
        })
        .await
        .unwrap();
    let agent = live_session(session);
    std::mem::forget(agent.begin_driver_turn(1).unwrap());
    let call = live::Call::enter(provider, &agent, "get_window_state").await.unwrap();
    call.show(&app, 7, 70, true);
    agent
}

fn typed(calls: &Mutex<Vec<Value>>) -> String {
    let calls = calls.lock().unwrap();
    let events = calls.iter().filter_map(|call| call["events"].as_array()).flatten();
    events.filter_map(|event| event["text"].as_str()).collect()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn a_page_hears_of_a_window_only_while_the_agent_works_in_one() {
    let _live = LIVE.lock().await;
    let session = "test-web-rule";
    let (provider, calls) = followed(|_| panic!("a page that only follows takes no picture"));
    let agent = live_session(session);
    std::mem::forget(agent.begin_driver_turn(1).unwrap());
    // A plain turn: running, and no computer use.
    let (_up, uplink) = tokio::sync::mpsc::channel(8);
    let mut down = provider.follow_with(session.into(), uplink, None);
    assert!(heard(&mut down).await["target"].is_null());
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(down.try_recv().is_err(), "nothing changed, so nothing is said");
    let app = Application::from_helper(&json!({"name":"Test","pid":7}));
    let call = live::Call::enter(&provider, &agent, "get_window_state").await.unwrap();
    call.show(&app, 7, 70, true);
    let told = heard(&mut down).await;
    assert_eq!((&told["target"]["app"], &told["target"]["busy"]), (&json!("Test"), &json!(true)));
    drop(call);
    assert_eq!(heard(&mut down).await["target"]["busy"], false);
    agent.end_driver_turn(1);
    assert!(heard(&mut down).await["target"].is_null());
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_page_drives_the_window_in_order_and_only_after_its_own_takeover() {
    let _live = LIVE.lock().await;
    let session = "test-web-drive";
    let (provider, calls) = followed(|_| panic!("the window has streamed pictures"));
    let _agent = working(&provider, session).await;
    let mut page = Page::open(&provider, session, Some(eyes::pictures())).await;
    let other = Page::open(&provider, session, Some(eyes::pictures())).await;
    page.watch().await;
    until("the capture opens", || eyes::RUNNING.load(Ordering::SeqCst) == 1).await;
    assert_eq!(eyes::OPEN.lock().unwrap()[0].0, super::web::Ask { pid: 7, window_id: 70, edge: 1400, rate: 60 });
    // No takeover before a picture of this window was sent.
    assert_eq!(page.act("take_over").await["target"]["paused"], false);
    eyes::see("one");
    assert_eq!(heard(&mut page.down).await["picture"], json!({"watch":1,"width":960,"height":540,"data":"one"}));
    page.act("frame").await;
    page.input(live::Input::Raw(live::Raw::Text("early".into()))).await;
    assert_eq!(page.act("take_over").await["target"]["paused"], true);
    // Another page of the owner did not take over, so its input is dropped.
    other.input(live::Input::Raw(live::Raw::Text("other".into()))).await;
    let word: String = ('a'..='z').cycle().take(200).collect();
    for letter in word.chars() {
        page.input(live::Input::Raw(live::Raw::Text(letter.into()))).await;
    }
    until("all letters arrive", || typed(&calls).len() >= word.len()).await;
    assert_eq!(typed(&calls), word);
    // A window that moved or changed is never sent input meant for the old one.
    eyes::MOVED.store(true, Ordering::SeqCst);
    page.input(live::Input::Raw(live::Raw::Text("late".into()))).await;
    let ended = loop {
        let said = heard(&mut page.down).await;
        if !said["ended"].is_null() {
            break said;
        }
    };
    assert_eq!(ended, json!({"ended":{"watch":1,"reason":"target"}}));
    assert_eq!(eyes::RUNNING.load(Ordering::SeqCst), 0);
    assert_eq!(page.act("resume").await["target"]["paused"], false);
    assert_eq!(typed(&calls), word);
}

#[tokio::test]
async fn pictures_wait_for_a_page_that_is_slow_and_end_with_it() {
    let _live = LIVE.lock().await;
    let session = "test-web-credit";
    let (provider, _) = followed(|_| panic!("the window has streamed pictures"));
    let agent = working(&provider, session).await;
    let mut page = Page::open(&provider, session, Some(eyes::pictures())).await;
    let wanted = || eyes::WANTED.load(Ordering::SeqCst);
    assert_eq!(eyes::RUNNING.load(Ordering::SeqCst), 0, "following alone captures nothing");
    page.watch().await;
    until("the first is wanted", || wanted() == 1).await;
    eyes::see("one");
    heard(&mut page.down).await;
    until("a second is wanted", || wanted() == 2).await;
    eyes::see("two");
    heard(&mut page.down).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(wanted(), 2, "two are on their way");
    page.say(json!({"taken":{"id":1}})).await;
    until("one was taken", || wanted() == 3).await;
    page.say(json!({"unwatch":{"id":1}})).await;
    until("closing ends the capture", || eyes::RUNNING.load(Ordering::SeqCst) == 0).await;
    page.watch().await;
    until("it opens again", || eyes::RUNNING.load(Ordering::SeqCst) == 1).await;
    agent.end_driver_turn(1);
    until("the end of the turn ends it", || eyes::RUNNING.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn the_helper_shows_a_window_the_stream_cannot_and_sends_only_changes() {
    let _live = LIVE.lock().await;
    let session = "test-web-stills";
    // Pictures 0 to 3 are the same, then one changed.
    let (provider, calls) = followed(|shot| {
        json!({
            "content": [{"type":"image","data": if shot < 4 { "same" } else { "changed" }}],
            "structuredContent": {"screenshot_width":960,"screenshot_height":540},
        })
    });
    let _agent = working(&provider, session).await;
    let mut page = Page::open(&provider, session, Some(eyes::pictures())).await;
    page.watch().await;
    until("the stream opens", || eyes::RUNNING.load(Ordering::SeqCst) == 1).await;
    assert!(eyes::OPEN.lock().unwrap()[0].1.send(super::web::Seen::Ended("permission")).is_ok());
    assert_eq!(heard(&mut page.down).await["picture"]["data"], "same");
    assert_eq!(eyes::RUNNING.load(Ordering::SeqCst), 0);
    assert_eq!(heard(&mut page.down).await["picture"]["data"], "changed");
    let asked = calls.lock().unwrap()[0]["arguments"].clone();
    assert_eq!((&asked["session"], &asked["include_accessibility_tree"]), (&json!("dsh-web-view"), &json!(false)));
    // The page took none of the two, so the helper is left alone.
    let taken = calls.lock().unwrap().len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(calls.lock().unwrap().len(), taken);
}

#[tokio::test]
async fn a_failed_view_says_why() {
    let _live = LIVE.lock().await;
    let session = "test-web-fails";
    let (provider, _) = followed(|_| json!({"isError": true}));
    let _agent = working(&provider, session).await;
    let mut page = Page::open(&provider, session, Some(eyes::pictures())).await;
    for (stream, page_hears) in [("permission", "permission"), ("hidden", "hidden")] {
        page.watch().await;
        until("the stream opens", || !eyes::OPEN.lock().unwrap().is_empty()).await;
        assert!(eyes::OPEN.lock().unwrap().last().unwrap().1.send(super::web::Seen::Ended(stream)).is_ok());
        assert_eq!(heard(&mut page.down).await["ended"]["reason"], page_hears);
        eyes::OPEN.lock().unwrap().clear();
    }
}

#[tokio::test]
async fn a_page_hears_that_the_mac_is_locked() {
    let _live = LIVE.lock().await;
    let session = "test-web-locked";
    let (provider, _) = followed(|_| json!({"isError": true}));
    let _agent = working(&provider, session).await;
    let pictures = super::web::Pictures { locked: || true, ..eyes::pictures() };
    let mut page = Page::open(&provider, session, Some(pictures)).await;
    page.watch().await;
    until("the stream opens", || !eyes::OPEN.lock().unwrap().is_empty()).await;
    assert!(eyes::OPEN.lock().unwrap().last().unwrap().1.send(super::web::Seen::Ended("hidden")).is_ok());
    assert_eq!(heard(&mut page.down).await["ended"]["reason"], "locked");
    eyes::OPEN.lock().unwrap().clear();
}

#[tokio::test]
async fn a_page_that_goes_away_gives_the_window_back_and_a_bad_message_ends_it() {
    let _live = LIVE.lock().await;
    let session = "test-web-gone";
    let (provider, calls) = followed(|_| panic!("the window has streamed pictures"));
    let _agent = working(&provider, session).await;
    let mut page = Page::open(&provider, session, Some(eyes::pictures())).await;
    page.watch().await;
    until("the capture opens", || eyes::RUNNING.load(Ordering::SeqCst) == 1).await;
    eyes::see("one");
    assert_eq!(heard(&mut page.down).await["picture"]["data"], "one");
    page.act("frame").await;
    assert_eq!(page.act("take_over").await["target"]["paused"], true);
    page.say(json!({"input":{"generation":page.generation,"event":{"t":"launch"}}})).await;
    while tokio::time::timeout(Duration::from_secs(1), page.down.recv()).await.expect("the channel stays open").is_some() {}
    assert_eq!(eyes::RUNNING.load(Ordering::SeqCst), 0);
    assert!(live::target(session).unwrap().paused);
    until("the agent goes on", || !live::target(session).unwrap().paused).await;
    assert!(!calls.lock().unwrap().iter().any(|call| call["method"] == "live"));
}
