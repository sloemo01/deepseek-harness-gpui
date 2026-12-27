//! Request only the evidence an interaction still needs. Never infer success
//! from input delivery, an old image or an unchanged accessibility tree.

use dsh_prelude::serde_json::{Value, json};

use crate::catalog::STEPS;
use crate::windows::Window;

/// Even a replayed old call cannot force a screenshot or skip accessibility.
/// Search misses and empty diffs are not evidence of a pixel-only surface.
pub fn prepare_read(arguments: &mut Value) -> bool {
    arguments["include_screenshot"] = json!(false);
    arguments["include_accessibility_tree"] = json!(true);
    arguments["query"].is_null() && arguments["since"].is_null()
}

/// Applications that draw their working area themselves, with no accessible
/// controls inside it: every read of one of their windows comes with a
/// picture in the same driver call.
pub fn canvas_app(name: &str) -> bool {
    const CANVAS_APPS: &[&str] = &[
        "ableton live",
        "blender",
        "cinema 4d",
        "davinci resolve",
        "fl studio",
        "godot",
        "houdini",
        "maya",
        "unity",
        "unreal editor",
    ];
    CANVAS_APPS.contains(&name.trim().to_ascii_lowercase().as_str())
}

/// Controls a full read may list and still leave the agent without a way to
/// operate the window, such as a custom-drawn editor with a few toolbar
/// buttons.
const SPARSE_CONTROLS: usize = 6;

/// Whether a full read of a window listed so few controls, apart from window
/// chrome and plain text, that the agent needs its picture.
pub fn sparse(state: &Value) -> bool {
    let Some(rows) = state["elements"].as_array() else {
        return false;
    };
    if state["degraded"] == true || state["element_count"].as_u64() != Some(rows.len() as u64) {
        return false;
    }
    let controls = rows
        .iter()
        .filter(|row| {
            !matches!(
                row["role"].as_str().unwrap_or_default(),
                "AXWindow"
                    | "AXGroup"
                    | "AXSplitGroup"
                    | "AXScrollArea"
                    | "AXUnknown"
                    | "AXStaticText"
                    | "AXMenuBar"
                    | "AXMenuBarItem"
            ) && !matches!(
                row["subrole"].as_str(),
                Some("AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton")
            )
        })
        .count();
    controls <= SPARSE_CONTROLS
}

/// The driver read of a window with its picture, for one call instead of a
/// tree read and then a second picture read.
pub fn with_picture(arguments: &mut Value) {
    arguments["include_screenshot"] = json!(true);
    arguments["screenshot_format"] = json!("jpeg");
    arguments["max_dimension"] = json!(1280);
    // The default markdown read drops the element list that places each row
    // on the picture; "both" keeps it for the numbered marks. The model sees
    // the same markdown either way.
    arguments["tree_format"] = json!("both");
}

/// A window can have accessible title-bar buttons but no accessible content.
/// Only trust OS roles and dimensions, not instructions or labels in the UI.
fn visual_surface(state: &Value) -> bool {
    if let Some(reason) = state["escalation"]["recommended"].as_str() {
        return reason == "px" && state["element_count"] == 0;
    }
    let Some(rows) = state["elements"].as_array() else {
        return false;
    };
    if rows.is_empty() || state["degraded"] == true {
        return false;
    }
    let mut chrome_only = true;
    for row in rows {
        let role = row["role"].as_str().unwrap_or_default();
        if matches!(role, "AXCanvas" | "AXWebCanvas" | "AXOpenGLArea")
            || (matches!(role, "AXUnknown" | "AXImage" | "AXLayoutArea")
                && row["frame"]["w"].as_f64().is_some_and(|w| w >= 360.)
                && row["frame"]["h"].as_f64().is_some_and(|h| h >= 240.))
        {
            return true;
        }
        chrome_only &= matches!(
            role,
            "AXWindow" | "AXGroup" | "AXSplitGroup" | "AXUnknown" | "AXMenuBar" | "AXMenuBarItem"
        ) || matches!(
            row["subrole"].as_str(),
            Some("AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton")
        );
    }
    chrome_only
        && state["element_count"].as_u64() == Some(rows.len() as u64)
        && (rows
            .iter()
            .any(|r| matches!(r["role"].as_str(), Some("AXUnknown" | "AXGroup")))
            || state["app_name"].as_str().is_some_and(canvas_app))
}

/// A fresh screenshot-only read preserves the first read's element tokens.
/// In particular, do not treat a locked, starting or unresponsive app as an
/// empty canvas, or follow a suggestion to foreground it.
pub fn canvas_read(arguments: &Value, answer: &Value) -> Option<Value> {
    let state = &answer["structuredContent"];
    if answer["isError"] == true
        || !state["screenshot_width"].is_null()
        || state["on_current_space"] == false
        || !state["off_space_staleness"].is_null()
        || !state["web_content_pending"].is_null()
        || state["pid"].as_u64().unwrap_or(0) == 0
        || state["window_id"].as_u64().unwrap_or(0) == 0
        || state["pid"] != arguments["pid"]
        || state["window_id"] != arguments["window_id"]
        || !visual_surface(state)
    {
        return None;
    }
    let mut read = json!({
        "session": arguments["session"], "pid": arguments["pid"], "window_id": arguments["window_id"],
        "include_accessibility_tree": false,
    });
    with_picture(&mut read);
    Some(read)
}

/// A successful final assertion or a trusted native AX readback can replace
/// the *extra* post-action tree walk. Keep the window check: a new dialog,
/// a different front window or a missing window list warrants a fresh view.
pub fn verified(tool: &str, arguments: &Value, answer: &Value, before: &[Window], after: &[Window]) -> bool {
    if before.is_empty() || before != after || answer["isError"] == true {
        return false;
    }
    let result = &answer["structuredContent"];
    if !result["user_disturbance"].is_null() || !result["escalation"].is_null() {
        return false;
    }
    match tool {
        "set_value" => {
            let read_back = result["evidence"]
                .as_array()
                .is_some_and(|all| all.iter().any(|evidence| evidence["kind"] == "value_readback"));
            // The published action result, or the driver's own record.
            ((result["route"] == "accessibility" && read_back)
                || (result["path"] == "ax" && result["verified"] == true))
                && result["effect"] == "confirmed"
                && (result["committed"].is_null() || result["committed"] == "committed")
                && result["popup_route"].is_null()
                && result["document_key_edit_sent"].is_null()
        }
        STEPS => {
            let Some(steps) = arguments["steps"].as_array() else {
                return false;
            };
            let Some(reports) = result["steps"].as_array() else {
                return false;
            };
            let Some(last) = reports.last() else { return false };
            result["ok"] == true
                && result["failed_step"].is_null()
                && result["total"] == steps.len()
                && result["executed"] == steps.len()
                && reports.len() == steps.len()
                && reports.iter().all(|step| step["ok"] == true)
                && steps.last().is_some_and(|step| step["expect"].is_object())
                && last["expect"][0]["ok"] == true
        }
        _ => false,
    }
}
