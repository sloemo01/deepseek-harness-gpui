// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! `run_steps` v2 against a fake two-screen app: steps that name their
//! target, waits, checks and the end-of-batch summary.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::{
    protocol::{Content, ToolResult},
    tool::{Tool, ToolDef, ToolRegistry},
};

/// What the fake app shows.
#[derive(Default)]
struct Ui {
    screen: u8,
    email: String,
    dialog_open: bool,
    /// A transient popup (no useful controls) stacked on top.
    bubble_open: bool,
    /// Reads left before the "Finish" button appears on screen 2.
    finish_delay_reads: u32,
    /// Clicks on an "OK" button, which the first screen shows once there are any.
    presses: u32,
    snapshot: u32,
    /// Element labels of the latest read, by element index.
    last_labels: Vec<(String, String)>,
    calls: Vec<(String, Value)>,
}

impl Ui {
    fn elements(&mut self, window_id: u64) -> Vec<(&'static str, String, Option<String>)> {
        if window_id == 9 {
            return vec![("AXButton", "Done".into(), None)];
        }
        if window_id == 8 {
            return vec![
                ("AXButton", "Discard".into(), None),
                ("AXButton", "Keep".into(), None),
            ];
        }
        match self.screen {
            0 => vec![
                ("AXTextField", "Email".into(), Some(self.email.clone())),
                ("AXButton", "Next".into(), None),
                ("AXButton", "OK".into(), None),
                ("AXButton", "OK".into(), None),
            ],
            _ => {
                let mut rows = vec![("AXButton", "Back".into(), None)];
                if self.finish_delay_reads == 0 {
                    rows.push(("AXButton", "Finish".into(), None));
                } else {
                    self.finish_delay_reads -= 1;
                }
                rows
            }
        }
    }
}

struct Fake {
    def: ToolDef,
    ui: Arc<Mutex<Ui>>,
}

#[async_trait]
impl Tool for Fake {
    fn def(&self) -> &ToolDef {
        &self.def
    }

    async fn invoke(&self, args: Value) -> ToolResult {
        let mut ui = self.ui.lock().unwrap();
        let name = self.def.name.clone();
        ui.calls.push((name.clone(), args.clone()));
        match name.as_str() {
            "list_windows" => {
                let mut windows = vec![json!({
                    "pid": 42, "window_id": 7, "app_name": "Demo", "title": "Main",
                    "z_index": 1, "is_on_screen": true,
                    "bounds": {"x": 0.0, "y": 0.0, "width": 800.0, "height": 600.0}
                })];
                if ui.dialog_open {
                    windows.push(json!({
                        "pid": 42, "window_id": 8, "app_name": "Demo", "title": "Unsaved changes",
                        "z_index": 2, "is_on_screen": true,
                        "bounds": {"x": 100.0, "y": 100.0, "width": 300.0, "height": 200.0}
                    }));
                }
                if ui.bubble_open {
                    windows.push(json!({
                        "pid": 42, "window_id": 9, "app_name": "Demo", "title": "Bookmark added",
                        "z_index": 3, "is_on_screen": true,
                        "bounds": {"x": 500.0, "y": 0.0, "width": 200.0, "height": 100.0}
                    }));
                }
                ToolResult::text("windows").with_structured(json!({ "windows": windows }))
            }
            "list_apps" => ToolResult::text("apps").with_structured(json!({
                "apps": [{"pid": 42, "name": "Demo", "bundle_id": "com.example.demo", "running": true, "active": false}]
            })),
            "get_window_state" => {
                let window_id = args["window_id"].as_u64().unwrap_or(7);
                ui.snapshot += 1;
                let snapshot = ui.snapshot;
                let rows = ui.elements(window_id);
                let mut markdown = String::from("- [0] AXWindow \"Demo\"\n");
                let mut elements = Vec::new();
                ui.last_labels.clear();
                for (offset, (role, label, value)) in rows.iter().enumerate() {
                    let index = offset + 1;
                    markdown.push_str(&format!("  - [{index}] {role} \"{label}\"\n"));
                    let mut element = json!({
                        "element_index": index,
                        "element_token": format!("s{snapshot:08x}:{index}"),
                        "role": role,
                        "depth": 1,
                        "label": label,
                        "frame": {"x": 0, "y": 0, "w": 10, "h": 10},
                    });
                    if let Some(value) = value.as_ref().filter(|value| !value.is_empty()) {
                        element["value"] = json!(value);
                    }
                    elements.push(element);
                    ui.last_labels
                        .push((format!("s{snapshot:08x}:{index}"), label.clone()));
                }
                if ui.screen == 0 && window_id == 7 && ui.presses > 0 {
                    markdown.push_str(&format!("  - AXStaticText \"Total: {}\"\n", ui.presses));
                }
                if ui.screen == 1 && window_id == 7 {
                    markdown.push_str("  - AXStaticText \"Step 2 of 2\"\n");
                }
                ToolResult::text(markdown.clone()).with_structured(json!({
                    "pid": 42,
                    "window_id": window_id,
                    "snapshot_id": format!("s{snapshot:08x}"),
                    "elements": elements,
                    "tree_markdown": markdown,
                }))
            }
            "click" | "set_value" => {
                let token = args["element_token"].as_str().unwrap_or_default();
                let label = ui
                    .last_labels
                    .iter()
                    .find(|(candidate, _)| candidate == token)
                    .map(|(_, label)| label.clone());
                let Some(label) = label else {
                    return ToolResult::error(format!("{name}: stale or unknown element_token {token}"));
                };
                match (name.as_str(), label.as_str()) {
                    ("set_value", "Email") => {
                        ui.email = args["value"].as_str().unwrap_or_default().to_owned()
                    }
                    ("click", "OK") => ui.presses += 1,
                    ("click", "Next") => ui.screen = 1,
                    ("click", "Back") => ui.dialog_open = true,
                    ("click", "Keep") | ("click", "Discard") => ui.dialog_open = false,
                    _ => {}
                }
                ToolResult::text(format!("{name} {label} done"))
            }
            other => ToolResult::text(format!("{other} done")),
        }
    }
}

struct Harness {
    registry: Arc<ToolRegistry>,
    ui: Arc<Mutex<Ui>>,
}

impl Harness {
    fn new() -> Self {
        let ui = Arc::new(Mutex::new(Ui::default()));
        let mut registry = ToolRegistry::new();
        for name in super::BATCHABLE_TOOLS.iter().copied().chain([
            "get_window_state",
            "list_windows",
            "list_apps",
        ]) {
            registry.register(Box::new(Fake {
                def: ToolDef {
                    name: name.into(),
                    description: "fake".into(),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "pid": {"type": "integer"},
                            "window_id": {"type": "integer"},
                            "element_token": {"type": "string"},
                            "value": {"type": "string"},
                            "key": {"type": "string"},
                            "x": {"type": "number"},
                            "y": {"type": "number"}
                        }
                    }),
                    read_only: matches!(name, "get_window_state" | "list_windows" | "list_apps"),
                    destructive: false,
                    idempotent: false,
                    open_world: false,
                },
                ui: ui.clone(),
            }));
        }
        registry.register_session_tools();
        let registry = Arc::new(registry);
        registry.init_self_weak();
        Self { registry, ui }
    }

    async fn run(&self, args: Value) -> ToolResult {
        self.registry.invoke(super::RUN_STEPS_TOOL, args).await
    }

    fn calls(&self, tool: &str) -> Vec<Value> {
        self.ui
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|(name, _)| name == tool)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

fn text(result: &ToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn one_batch_crosses_screens_by_name() {
    let harness = Harness::new();
    let result = harness
        .run(json!({
            "steps": [
                {"set_value": {"app": "Demo", "role": "textfield", "name": "email", "value": "ada@example.com"},
                 "expect": {"role": "textfield", "name": "Email", "value": "ada@example.com"}},
                {"click": {"role": "button", "name": "Next"}, "expect": {"text": "Step 2"}},
                {"tool": "click", "args": {"role": "button", "name": "Back"},
                 "expect": {"app": "Demo", "window": "Unsaved", "role": "button", "name": "Keep"}},
                {"click": {"role": "button", "name": "Keep"},
                 "expect": {"name": "Keep", "gone": true}}
            ],
            "observe": true
        }))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!(structured["executed"], 4);
    // The Keep button lives in the dialog window that opened on top: the
    // app-level target found it there without a window id.
    assert_eq!(structured["steps"][3]["target"]["window"]["window_id"], 8);
    assert!(
        text(&result).contains("on [2] AXButton \"Keep\""),
        "{}",
        text(&result)
    );

    let clicks = harness.calls("click");
    assert_eq!(clicks.len(), 3);
    assert_eq!(clicks[0]["pid"], 42);
    assert_eq!(clicks[0]["window_id"], 7);
    assert!(
        clicks[0].get("role").is_none(),
        "selector keys never reach the tool"
    );
    assert!(clicks[0]["element_token"].as_str().unwrap().ends_with(":2"));
    assert_eq!(harness.ui.lock().unwrap().email, "ada@example.com");

    // Lookup reads ask for full_output, which `since` never remembers; the
    // end observation is the one diff read, of the last window used.
    let reads = harness.calls("get_window_state");
    let observed = reads.last().unwrap();
    assert_eq!(observed["since"], "latest");
    // Lookup reads are full_output, which `since` never remembers; the only
    // other reads are one plain baseline per window the batch looked in.
    let baselines: Vec<u64> = reads[..reads.len() - 1]
        .iter()
        .filter(|read| read["full_output"] != true)
        .map(|read| read["window_id"].as_u64().unwrap())
        .collect();
    assert_eq!(baselines, [7, 8], "{reads:?}");
}

#[tokio::test]
async fn several_matches_fail_with_the_candidates_and_nth_picks_one() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "OK"}},
            {"click": {"role": "button", "name": "Next"}}
        ]}))
        .await;
    assert_eq!(result.is_error, Some(true));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!(structured["failed_step"], 0);
    assert_eq!(structured["steps"][0]["phase"], "find");
    assert_eq!(structured["steps"][0]["code"], "ambiguous");
    let message = text(&result);
    assert!(message.contains("2 elements match"), "{message}");
    assert!(message.contains("nth 1: [4] AXButton \"OK\""), "{message}");
    assert!(harness.calls("click").is_empty(), "nothing clicked");

    let result = harness
        .run(json!({"steps": [{"click": {"app": "Demo", "role": "button", "name": "OK", "nth": 1}}]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert!(harness.calls("click")[0]["element_token"]
        .as_str()
        .unwrap()
        .ends_with(":4"));
}

#[tokio::test]
async fn a_missing_target_waits_then_names_the_nearest_elements() {
    let harness = Harness::new();
    let started = std::time::Instant::now();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "com.example.demo", "role": "button", "name": "Submit"}, "timeout_ms": 600}
        ]}))
        .await;
    let elapsed = started.elapsed();
    assert_eq!(result.is_error, Some(true));
    let message = text(&result);
    assert!(
        message.contains("1. click ERROR (find): no button \"Submit\""),
        "{message}"
    );
    assert!(
        message.contains("nearest: [2] AXButton \"Next\""),
        "{message}"
    );
    assert!(message.contains("waited"), "{message}");
    assert!(elapsed >= Duration::from_millis(500), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(2_000), "{elapsed:?}");
}

#[tokio::test]
async fn a_named_target_that_appears_late_is_waited_for() {
    let harness = Harness::new();
    harness.ui.lock().unwrap().screen = 1;
    harness.ui.lock().unwrap().finish_delay_reads = 2;
    let result = harness
        .run(json!({"steps": [
            {"wait_for": {"app": "Demo", "text": "Step 2"}},
            {"click": {"role": "button", "name": "Finish"}}
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(harness.calls("click").len(), 1);
}

#[tokio::test]
async fn short_wait_rechecks_a_transition_but_zero_timeout_reads_once() {
    for timeout in [0, 90] {
        let harness = Harness::new();
        {
            let mut ui = harness.ui.lock().unwrap();
            ui.screen = 1;
            ui.finish_delay_reads = 1;
        }
        let result = harness
            .run(json!({"steps": [
                {"wait_for": {"app": "Demo", "name": "Finish", "timeout_ms": timeout}}
            ]}))
            .await;
        let report = result.structured_content.unwrap();
        if timeout == 0 {
            assert_eq!(report["steps"][0]["code"], "not_found");
            assert_eq!(harness.calls("get_window_state").len(), 1);
        } else {
            assert_eq!(report["steps"][0]["wait_for"]["ok"], true);
            assert_eq!(harness.calls("get_window_state").len(), 2);
        }
    }
}

#[tokio::test]
async fn a_target_that_appears_just_after_the_first_read_is_found_within_a_short_timeout() {
    let harness = Harness::new();
    harness.ui.lock().unwrap().screen = 1;
    harness.ui.lock().unwrap().finish_delay_reads = 1;
    let started = std::time::Instant::now();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "Finish"}, "timeout_ms": 50}
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(harness.calls("click").len(), 1);
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_missing_target_is_read_a_bounded_number_of_times() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "Submit"}, "timeout_ms": 1_000}
        ]}))
        .await;
    assert_eq!(result.is_error, Some(true));
    let reads = harness.calls("get_window_state").len();
    // Three early retries on top of the 100 ms cadence (about ten reads).
    assert!(reads <= 14, "{reads} reads");
}

#[tokio::test]
async fn a_failed_expect_stops_the_batch_and_says_what_was_found() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"set_value": {"app": "Demo", "role": "textfield", "name": "Email", "value": "bob"},
             "expect": {"name": "Email", "value": "ada", "timeout_ms": 300}},
            {"click": {"role": "button", "name": "Next"}}
        ], "observe": true}))
        .await;
    assert_eq!(result.is_error, Some(true));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!(structured["failed_step"], 0);
    assert_eq!(structured["steps"][0]["phase"], "expect");
    assert_eq!(structured["steps"][0]["code"], "unexpected_state");
    let message = text(&result);
    assert!(message.contains("value=\"bob\""), "{message}");
    assert!(harness.calls("click").is_empty(), "later steps never run");
    // The failed batch is still observed, in the window it was working in.
    assert_eq!(structured["observation"]["ok"], true);
    assert_eq!(
        harness.calls("get_window_state").last().unwrap()["window_id"],
        7
    );
}

#[tokio::test]
async fn a_check_only_step_and_gone_on_a_closed_window() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"expect": {"app": "Demo", "window": "Unsaved", "name": "Keep", "gone": true, "timeout_ms": 0}}
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert!(harness.calls("click").is_empty());
}

#[tokio::test]
async fn bad_v2_steps_are_rejected_before_anything_runs() {
    let harness = Harness::new();
    for (step, needle) in [
        (json!({"click": {"pid": 1}, "args": {}}), "drop `args`"),
        (json!({"click": {}, "press_key": {}}), "one action per step"),
        (
            json!({"drag": {"app": "Demo", "name": "x"}}),
            "drag takes coordinates",
        ),
        (
            json!({"click": {"app": "Demo", "name": "x", "element_token": "s1:1"}}),
            "not both",
        ),
        (json!({"click": {"name": "Next"}}), "no window"),
        (
            json!({"wait_for": {"app": "Demo"}}),
            "needs `role`, `name` or `text`",
        ),
        (json!({"expect": []}), "1 to 4 checks"),
        (json!({}), "empty step"),
        (
            json!({"click": {"app": "Demo", "name": "x"}, "timeout_ms": 99999}),
            "timeout_ms",
        ),
        (json!({"wait": {"app": "Demo"}}), "cannot run in a batch"),
    ] {
        let result = harness
            .run(json!({"steps": [{"press_key": {"key": "a"}}, step.clone()]}))
            .await;
        assert_eq!(result.is_error, Some(true), "{step}");
        let message = text(&result);
        assert!(message.contains("step 2"), "{step}: {message}");
        assert!(message.contains(needle), "{step}: {message}");
    }
    assert!(harness.calls("press_key").is_empty());
    assert!(harness.calls("list_windows").is_empty());
}

#[tokio::test]
async fn later_steps_inherit_the_window() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "textfield", "name": "Email"}},
            {"press_key": {"key": "tab"}}
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let pressed = &harness.calls("press_key")[0];
    assert_eq!(pressed["pid"], 42);
    assert_eq!(pressed["window_id"], 7);
}

#[tokio::test]
async fn a_popup_on_top_does_not_hide_the_main_window() {
    let harness = Harness::new();
    harness.ui.lock().unwrap().bubble_open = true;
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "Next"}, "expect": {"text": "Step 2"}}
        ], "observe": true}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!(structured["steps"][0]["target"]["window"]["window_id"], 7);
    // The observation follows the window the batch acted in, not the popup.
    assert_eq!(
        harness.calls("get_window_state").last().unwrap()["window_id"],
        7
    );

    // A miss names the window with the most elements, and says how many
    // windows were searched.
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "Publish"}, "timeout_ms": 0}
        ]}))
        .await;
    let message = text(&result);
    assert!(message.contains("searched 2 windows"), "{message}");
    assert!(message.contains("window 7"), "{message}");
}

#[tokio::test]
async fn a_check_only_step_names_the_window_to_observe() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [{"expect": {"app": "Demo", "text": "Email", "timeout_ms": 0}}], "observe": true}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(
        result.structured_content.unwrap()["observation"]["ok"],
        true
    );
    assert_eq!(
        harness.calls("get_window_state").last().unwrap()["window_id"],
        7
    );
}

#[tokio::test]
async fn the_end_observation_diffs_against_the_batch_start() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"set_value": {"app": "Demo", "role": "textfield", "name": "Email", "value": "a@b.c"}}
        ], "observe": true}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let reads = harness.calls("get_window_state");
    // First a plain read with the observation's budget (remembered by
    // `since`), then the full lookup read, then the end diff.
    assert_eq!(reads[0]["max_elements"], 250);
    assert!(reads[0].get("full_output").is_none());
    assert_eq!(reads[1]["full_output"], true);
    let last = reads.last().unwrap();
    assert_eq!(last["since"], "latest");
    assert_eq!(last["max_elements"], 250);
    assert_eq!(reads.len(), 3, "one baseline per window, not per poll");

    // Without observe there is no baseline read.
    let before = harness.calls("get_window_state").len();
    harness
        .run(json!({"steps": [{"click": {"app": "Demo", "role": "button", "name": "Next"}}]}))
        .await;
    assert_eq!(harness.calls("get_window_state").len(), before + 1);
}

#[tokio::test]
async fn a_trailing_get_window_state_in_shorthand_is_the_observation() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"steps": [
            {"click": {"app": "Demo", "role": "button", "name": "Next"}},
            {"get_window_state": {}}
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["total"], 1, "the read is not a step");
    assert_eq!(structured["observation"]["ok"], true);
    assert_eq!(
        harness.calls("get_window_state").last().unwrap()["window_id"],
        7
    );
}

#[tokio::test]
async fn a_stop_between_steps_reports_what_ran_and_sends_nothing_more() {
    let harness = Harness::new();
    let stop = crate::batch_stop::Stop::default();
    let steps = json!({"delay_ms": 60, "steps": [
        {"press_key": {"pid": 42, "window_id": 7, "key": "a"}},
        {"press_key": {"pid": 42, "window_id": 7, "key": "b"}},
        {"press_key": {"pid": 42, "window_id": 7, "key": "c"}}
    ]});
    let asking = stop.clone();
    let (result, ()) = tokio::join!(stop.scope(harness.run(steps)), async {
        while harness.calls("press_key").is_empty() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        asking.after_step();
    });
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!(structured["stopped"], true);
    assert_eq!(structured["ok"], false);
    assert_eq!(structured["executed"], 1);
    assert_eq!(structured["cut_short"], Value::Null);
    assert_eq!(harness.calls("press_key").len(), 1);
    assert!(text(&result).starts_with("run_steps: stopped; 1 of 3 step(s) ran, 2 not run"));
}

#[tokio::test]
async fn a_stop_inside_a_step_ends_it_and_names_it() {
    let harness = Harness::new();
    let stop = crate::batch_stop::Stop::default();
    let steps = json!({"steps": [
        {"press_key": {"pid": 42, "window_id": 7, "key": "a"}},
        {"expect": {"pid": 42, "window_id": 7, "text": "never shown", "timeout_ms": 10000}},
        {"press_key": {"pid": 42, "window_id": 7, "key": "c"}}
    ]});
    let asking = stop.clone();
    let started = std::time::Instant::now();
    let (result, ()) = tokio::join!(stop.scope(harness.run(steps)), async {
        while harness.calls("get_window_state").is_empty() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        asking.now();
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    let structured = result.structured_content.clone().unwrap();
    assert_eq!((&structured["executed"], &structured["cut_short"]), (&json!(1), &json!(1)));
    assert_eq!(harness.calls("press_key").len(), 1);
    assert!(text(&result).contains("2. expect was stopped partway"), "{}", text(&result));
}

#[tokio::test]
async fn a_step_with_if_runs_only_when_the_window_shows_it() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"app": "Demo", "steps": [
            {"click": {"role": "button", "name": "Back"}, "if": {"text": "Step 2"}},
            {"click": {"role": "button", "name": "Next"}, "if": {"text": "Step 2", "gone": true}},
            {"click": {"role": "button", "name": "Back"}, "if": {"text": "Step 2"}},
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(harness.calls("click").len(), 2);
    let steps = result.structured_content.clone().unwrap()["steps"].clone();
    assert_eq!((&steps[0]["skipped"], &steps[0]["ok"]), (&json!(true), &json!(true)));
    assert!(steps[1]["skipped"].is_null() && steps[2]["skipped"].is_null());
    assert!(text(&result).contains("1. click ok: skipped"), "{}", text(&result));
}

#[tokio::test]
async fn a_step_repeats_until_its_check_holds_or_as_often_as_it_says() {
    let harness = Harness::new();
    harness.ui.lock().unwrap().screen = 1;
    let run = |steps: Value| harness.run(json!({"pid": 42, "window_id": 7, "steps": steps}));
    let result = run(json!([{"press_key": {"key": "down"}, "times": 3}])).await;
    assert_eq!(harness.calls("press_key").len(), 3);
    assert_eq!(result.structured_content.unwrap()["steps"][0]["times"], 3);

    // It ends as soon as the check holds, before the next key.
    let shown = json!({"app": "Demo", "role": "button", "name": "Keep"});
    let back = json!([{"click": {"role": "button", "name": "Back"}, "until": shown, "times": 9}]);
    let result = run(back.clone()).await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(harness.calls("click").len(), 1);
    // Already so: nothing is sent.
    let result = run(back).await;
    assert_eq!(result.structured_content.unwrap()["steps"][0]["times"], 0);
    assert_eq!(harness.calls("click").len(), 1);

    let never = json!([
        {"press_key": {"key": "up"}, "until": {"text": "Step 9", "timeout_ms": 0}, "times": 2},
        {"press_key": {"key": "return"}},
    ]);
    let result = run(never).await;
    assert_eq!(result.is_error, Some(true));
    let report = result.structured_content.unwrap();
    assert_eq!((&report["steps"][0]["phase"], &report["steps"][0]["times"]), (&json!("until"), &json!(2)));
    assert_eq!(harness.calls("press_key").len(), 5, "the step after it did not run");
}

#[tokio::test]
async fn a_step_with_each_acts_on_every_element_like_its_target() {
    let harness = Harness::new();
    let run = |steps: Value| harness.run(json!({"app": "Demo", "steps": steps}));
    let result = run(json!([{"click": {"role": "button", "name": "OK"}, "each": true}])).await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let clicks = harness.calls("click");
    let rows: Vec<_> = clicks.iter().map(|call| call["element_token"].as_str().unwrap().split(':').nth(1).unwrap().to_owned()).collect();
    assert_eq!(rows, ["3", "4"]);
    assert!(text(&result).contains("1. click ok on 2 of 2"), "{}", text(&result));

    // Only those in that state, and none is no failure.
    let result = run(json!([
        {"click": {"role": "button", "name": "OK"}, "each": {"enabled": false}},
        {"click": {"role": "button", "name": "Next"}},
    ])).await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    assert_eq!(harness.calls("click").len(), 3);

    for (step, said) in [
        (json!({"click": {"role": "button", "name": "Gone", "timeout_ms": 0}, "each": true}), "no button"),
        (json!({"press_key": {"key": "a"}, "each": true}), "role or name"),
        (json!({"click": {"role": "button"}, "each": true, "times": 2}), "neither"),
        (json!({"click": {"role": "button"}, "each": {"color": "red"}}), "unknown field"),
    ] {
        let result = run(json!([step])).await;
        assert!(result.is_error == Some(true) && text(&result).contains(said), "{said}: {}", text(&result));
    }
    assert_eq!(harness.calls("click").len(), 3);
}

#[tokio::test]
async fn what_a_repeated_step_expects_is_checked_when_all_its_runs_are_done() {
    let harness = Harness::new();
    let run = |steps: Value| harness.run(json!({"app": "Demo", "steps": steps}));
    let ok = |nth: u32| json!({"role": "button", "name": "OK", "nth": nth});
    let total = |total: u32| json!([{"text": format!("Total: {total}"), "timeout_ms": 0}]);
    for (step, times, clicks) in [
        (json!({"click": ok(0), "times": 2, "expect": total(2)}), 2, 2),
        (json!({"click": ok(0), "until": {"text": "Total: 5"}, "expect": total(5)}), 3, 5),
        (json!({"click": ok(0), "until": {"text": "Total: 5"}, "expect": total(5)}), 0, 5),
        (json!({"click": {"role": "button", "name": "OK"}, "each": true, "expect": total(7)}), 2, 7),
    ] {
        let result = run(json!([step])).await;
        assert_ne!(result.is_error, Some(true), "{step}: {}", text(&result));
        assert!(text(&result).contains("; 1 check(s) held"), "{step}: {}", text(&result));
        let report = result.structured_content.unwrap()["steps"][0].clone();
        assert_eq!((&report["times"], &report["expect"][0]["ok"]), (&json!(times), &json!(true)), "{step}");
        assert_eq!(harness.calls("click").len(), clicks, "{step}");
    }

    // A total that is not there: every run was done, and the next step is not.
    let result = run(json!([
        {"click": ok(0), "times": 2, "expect": [{"text": "Total: 9"}, {"text": "Total: 8", "timeout_ms": 0}]},
        {"press_key": {"key": "return"}},
    ])).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text(&result).contains("after 2 time(s): expect 2 of 2: "), "{}", text(&result));
    let report = result.structured_content.unwrap()["steps"][0].clone();
    assert_eq!((&report["phase"], &report["times"], &report["expect"][0]["ok"]), (&json!("expect"), &json!(2), &json!(true)));
    assert_eq!((harness.calls("click").len(), harness.calls("press_key").len()), (9, 0));
}

#[tokio::test]
async fn a_read_step_brings_the_rows_back_from_the_middle() {
    let harness = Harness::new();
    let result = harness
        .run(json!({"app": "Demo", "steps": [
            {"read": "Email"},
            {"click": {"role": "button", "name": "Next"}, "expect": {"text": "Step 2"}, "read": true},
            {"click": {"role": "button", "name": "Back"}},
        ]}))
        .await;
    assert_ne!(result.is_error, Some(true), "{}", text(&result));
    let said = text(&result);
    let (first, second) = said.split_once("Step 2 read:").expect("both reads");
    assert!(first.contains("Step 1 read \"Email\":") && first.contains("AXTextField \"Email\""), "{said}");
    assert!(second.contains("Step 2 of 2") && !second.contains("Email"), "{said}");
    assert_eq!(harness.calls("get_window_state")[0]["query"], "Email");
}

#[tokio::test]
async fn repeats_without_an_action_and_wrong_fields_are_refused_before_anything_runs() {
    let harness = Harness::new();
    for (step, said) in [
        (json!({"expect": {"text": "a"}, "times": 2}), "give the step a tool"),
        (json!({"press_key": {"key": "a"}, "times": 51}), "1 to 50"),
        (json!({"press_key": {"key": "a"}, "if": {"wat": 1}}), "if: unknown field"),
        (json!({"press_key": {"key": "a"}, "read": 5}), "`read` must be"),
    ] {
        let result = harness.run(json!({"app": "Demo", "steps": [step]})).await;
        assert!(result.is_error == Some(true) && text(&result).contains(said), "{}", text(&result));
    }
    assert!(harness.calls("press_key").is_empty());
}
