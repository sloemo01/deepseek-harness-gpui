//! The viewer sends fractions of the last displayed image. The Windows SDK
//! expects bitmap pixels for the window that supplied that image.
use base64::{Engine, engine::general_purpose::STANDARD};
use cua_driver_sdk::CuaDriver;
use platform_windows::{input, win32::edit};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

type Window = (u32, u64);
type Size = [u32; 2];

#[derive(Default)]
pub(super) struct Frames {
    sizes: HashMap<Window, Size>,
    // The last successful manual click, never an agent-selected field.
    clicked: Option<(Window, [f64; 2])>,
    replacement: Option<Replacement>,
    pulse: Option<(Window, [f64; 2], Instant)>,
}

// Some browser controls acknowledge Select() but leave the caret in place.
// Honor Ctrl+A only on the same field, and only while its value still matches.
struct Replacement {
    field: Value,
    value: String,
    observed: String,
    selected: bool,
}

impl Replacement {
    fn selected(field: &Value) -> Self {
        Self {
            field: json!([field["frame"], field["label"], field["automation_id"]]),
            value: field["value"].as_str().unwrap_or_default().to_owned(),
            observed: field["value"].as_str().unwrap_or_default().to_owned(),
            selected: true,
        }
    }

    fn insert(&mut self, field: &Value, text: &str) -> Result<(), String> {
        let current = Self::selected(field);
        // An occluded browser may keep returning the last published UIA
        // value until it repaints. Accept that value or our last write,
        // but stop on a different value or a different field.
        let delayed = !self.selected
            && self.value.starts_with(&current.value)
            && (!self.value.starts_with(&self.observed)
                || current.value.len() >= self.observed.len());
        if self.field != current.field || (self.observed != current.value && !delayed) {
            return Err("The field changed. Click it again before typing.".into());
        }
        self.observed = current.value;
        if self.selected {
            self.value.clear();
            self.selected = false;
        }
        self.value.push_str(text);
        Ok(())
    }
}

fn window(args: &Value) -> Option<Window> {
    let pid = u32::try_from(args["pid"].as_u64()?).ok()?;
    let id = args["window_id"].as_u64()?;
    (pid != 0 && id != 0).then_some((pid, id))
}

impl Frames {
    pub(super) fn clear_click(&mut self) {
        self.clicked = None;
        self.replacement = None;
        self.pulse = None;
    }

    /// Mark only the transient preview, never the agent's screenshot.
    pub(super) fn mark_click(&mut self, args: &Value, response: &mut Value) {
        let Some((target, point, at)) = self.pulse else {
            return;
        };
        if at.elapsed() >= Duration::from_millis(650) {
            self.pulse = None;
            return;
        }
        if window(args) != Some(target) {
            return;
        }
        let Some(&[width, height]) = self.sizes.get(&target) else {
            return;
        };
        let Some(image) = response["content"]
            .as_array_mut()
            .and_then(|blocks| blocks.iter_mut().find(|block| block["type"] == "image"))
        else {
            return;
        };
        let Some(data) = image["data"].as_str() else {
            return;
        };
        let Ok(png) = STANDARD.decode(data) else {
            return;
        };
        let x = point[0] * f64::from(width);
        let y = point[1] * f64::from(height);
        if let Ok(marked) = cua_driver_core::image_utils::crosshair_png_bytes(&png, x, y) {
            image["data"] = json!(STANDARD.encode(marked));
        }
    }

    pub(super) fn record(&mut self, args: &Value, response: &Value) {
        let Some(target) = window(args) else { return };
        let previous = self.sizes.remove(&target);
        let data = &response["structuredContent"];
        let dimension = |key: &str| {
            data[key]
                .as_u64()
                .filter(|&n| (1..=4096).contains(&n))
                .map(|n| n as u32)
        };
        let size = dimension("screenshot_width")
            .zip(dimension("screenshot_height"))
            .map(|(w, h)| [w, h])
            .filter(|_| response["isError"] != true && data["screenshot_frame_valid"] == true);
        if (size.is_none() || previous != size) && self.clicked.is_some_and(|(id, _)| id == target)
        {
            self.clear_click();
        }
        if let Some(size) = size {
            if self.sizes.len() >= 64 {
                self.sizes.clear();
                self.clear_click();
            }
            self.sizes.insert(target, size);
        }
    }

    pub(super) async fn deliver(
        &mut self,
        driver: &CuaDriver,
        tool: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let mut input = self.arguments(tool, args)?;
        let target = window(args).ok_or("Invalid target.")?;
        let mut replacement = self.replacement.take();
        let mut action = tool;
        let point = self
            .clicked
            .take()
            .filter(|(id, _)| *id == target)
            .map(|(_, point)| point);
        let select_all =
            tool == "press_key" && input["key"] == "a" && input["modifiers"] == json!(["ctrl"]);
        if select_all
            && point.is_some()
            && let Some(hwnd) =
                input::wait_for_focused_descendant(target.1, Duration::from_millis(25))
            && let Some(edit) = edit::edit_for_window(hwnd as isize)
        {
            if let Some(reason) = input::post_message_blocked_by_uipi(hwnd) {
                return Err(reason);
            }
            edit::select_all(edit).map_err(|error| error.to_string())?;
            self.clicked = point.map(|p| (target, p));
            return Ok(json!({"isError":false,"structuredContent":{"route":"accessibility"}}));
        }
        if (tool == "type_text" || select_all)
            && let Some(point) = point
            && (input::is_chromium_target_window(target.1)
                || input::delivery::is_wpf_target_window(target.1))
        {
            let query = json!({
                "session":"dsh-live-field", "pid":target.0, "window_id":target.1,
                "include_screenshot":false, "include_accessibility_tree":true,
                "tree_format":"elements", "max_elements":1000
            });
            let state = run(driver, "get_window_state", &query).await?;
            let field = field_at(&state, point).ok_or("This field cannot accept background typing. Click an editable application control in Live View.")?;
            input["session"] = query["session"].clone();
            input["element_token"] = field["element_token"].clone();
            input["dsh_live_field"] = json!(true);
            if input::is_chromium_target_window(target.1) {
                if select_all || (replacement.is_none() && field["value"].is_null()) {
                    replacement = Some(Replacement::selected(field));
                }
                if !select_all && let Some(edit) = &mut replacement {
                    edit.insert(field, input["text"].as_str().ok_or("Missing text.")?)?;
                    action = "set_value";
                    input = json!({
                        "pid":target.0, "window_id":target.1, "delivery_mode":"background",
                        "session":query["session"], "element_token":field["element_token"],
                        "value":edit.value
                    });
                }
            }
        }
        let result = run(driver, action, &input).await?;
        if result["isError"] != true {
            if tool == "click" {
                let point = [
                    args["x"].as_f64().ok_or("Missing click X coordinate.")?,
                    args["y"].as_f64().ok_or("Missing click Y coordinate.")?,
                ];
                self.clicked = Some((target, point));
                self.pulse = Some((target, point, Instant::now()));
            } else if tool == "type_text" || select_all {
                self.clicked = point.map(|p| (target, p));
                self.replacement = replacement;
            }
        }
        Ok(result)
    }

    fn arguments(&self, tool: &str, args: &Value) -> Result<Value, String> {
        let target = window(args).ok_or("Live View needs a specific process and window.")?;
        if args["session"] != "dsh-live"
            || args["delivery_mode"] != "background"
            || args["post_action_wait"] != "none"
        {
            return Err("Invalid Live View delivery.".into());
        }
        let size = self
            .sizes
            .get(&target)
            .ok_or("The target has no current Live View image.")?;
        let fields: &[&str] = match tool {
            "click" => &["x", "y"],
            "drag" => &["from_x", "from_y", "to_x", "to_y", "duration_ms"],
            "scroll" => &["x", "y", "by", "amount", "direction"],
            "type_text" => &["text"],
            "press_key" => &["key", "modifiers"],
            _ => return Err("This action is unavailable in Windows Live View.".into()),
        };
        let pointer = matches!(tool, "click" | "drag" | "scroll");
        let common = [
            "session",
            "delivery_mode",
            "post_action_wait",
            "pid",
            "window_id",
        ];
        if args.as_object().is_none_or(|map| {
            map.keys().any(|key| {
                !common.contains(&key.as_str())
                    && !fields.contains(&key.as_str())
                    && !(pointer && key == "dsh_live_frame")
            })
        }) {
            return Err("Unexpected Live View arguments.".into());
        }
        if pointer && args["dsh_live_frame"] != json!(size) {
            return Err("The Live View image changed. Wait for the new frame.".into());
        }
        // Use the preview session for the SDK's screenshot scale. Windows
        // input schemas do not accept the shared post-action wait option.
        let mut input = json!({
            "pid": target.0, "window_id": target.1, "delivery_mode": "background",
            "session": "dsh-web-view",
        });
        // Manual typing is literal, including text that resembles a tool tag.
        if tool == "type_text" {
            input["literal"] = json!(true);
        }
        for &key in fields {
            if matches!(key, "x" | "y" | "from_x" | "from_y" | "to_x" | "to_y") {
                let fraction = args[key]
                    .as_f64()
                    .filter(|n| (0.0..1.0).contains(n))
                    .ok_or("Live View point outside the image.")?;
                let edge = size[usize::from(key.ends_with('y'))];
                input[key] = json!((fraction * f64::from(edge)).floor() as u32);
            } else {
                input[key] = args[key].clone();
            }
        }
        Ok(input)
    }
}

async fn run(driver: &CuaDriver, tool: &str, input: &Value) -> Result<Value, String> {
    let result = driver
        .call_tool(tool.to_owned(), input.to_string())
        .await
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&result.raw_json).map_err(|error| error.to_string())
}

// Only an unambiguous, non-password edit under the person's click qualifies.
// The SDK reports control bounds in screen coordinates, even when occluded.
fn field_at(state: &Value, point: [f64; 2]) -> Option<&Value> {
    let data = &state["structuredContent"];
    if state["isError"] == true {
        return None;
    }
    let bounds = &data["window_bounds"];
    let x = bounds["x"].as_f64()? + point[0] * bounds["width"].as_f64()?;
    let y = bounds["y"].as_f64()? + point[1] * bounds["height"].as_f64()?;
    let mut fields = data["elements"].as_array()?.iter().filter_map(|element| {
        if element["role"] != "Edit"
            || element["is_password"] != false
            || element["enabled"] != true
            || !element["actions"]
                .as_array()?
                .iter()
                .any(|action| action == "set_value")
        {
            return None;
        }
        let rect = &element["frame"];
        let left = rect["x"].as_f64()?;
        let top = rect["y"].as_f64()?;
        if x < left
            || x >= left + rect["w"].as_f64()?
            || y < top
            || y >= top + rect["h"].as_f64()?
        {
            return None;
        }
        element["element_token"].as_str()?;
        Some(element)
    });
    let field = fields.next()?;
    fields.next().is_none().then_some(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_marker_is_temporary_and_only_on_its_own_preview() {
        let mut frames = Frames::default();
        let args = json!({"pid":7,"window_id":70});
        let png =
            cua_driver_core::image_utils::encode_rgba_to_png(&[255; 64 * 64 * 4], 64, 64).unwrap();
        let original = json!({
            "structuredContent":{"screenshot_frame_valid":true,"screenshot_width":64,"screenshot_height":64},
            "content":[{"type":"image","data":STANDARD.encode(png)}]
        });
        frames.record(&args, &original);
        frames.pulse = Some(((7, 70), [0.5, 0.5], Instant::now()));
        let mut preview = original.clone();
        frames.mark_click(&json!({"pid":7,"window_id":71}), &mut preview);
        assert_eq!(preview, original);
        frames.mark_click(&args, &mut preview);
        assert_ne!(preview["content"], original["content"]);
        assert_eq!(preview["structuredContent"], original["structuredContent"]);
        frames.pulse = Some(((7, 70), [0.5, 0.5], Instant::now() - Duration::from_secs(1)));
        let mut next = original.clone();
        frames.mark_click(&args, &mut next);
        assert_eq!(next, original);
        assert!(frames.pulse.is_none());
    }

    #[test]
    fn a_field_must_be_unique_and_under_the_click() {
        let mut state = json!({"structuredContent":{
            "window_bounds":{"x":-200,"y":80,"width":800,"height":400},
            "elements":[{"role":"Edit","is_password":false,"enabled":true,
                "frame":{"x":-100,"y":120,"w":300,"h":30},
                "element_token":"s00000001:1","actions":["set_value"]}]
        }});
        let point = [0.25, 0.125];
        assert_eq!(
            field_at(&state, point).unwrap()["element_token"],
            "s00000001:1"
        );
        assert_eq!(field_at(&state, [0.5, 0.125]), None);
        let mut protected = state.clone();
        protected["structuredContent"]["elements"][0]["is_password"] = json!(true);
        assert_eq!(field_at(&protected, point), None);
        let elements = state["structuredContent"]["elements"]
            .as_array_mut()
            .unwrap();
        elements.push(elements[0].clone());
        assert_eq!(field_at(&state, point), None);
    }

    #[test]
    fn replacement_is_bound_to_the_original_field_and_its_current_value() {
        let mut field = json!({"label":"Note","frame":{"x":80},"value":"old"});
        let mut replacement = Replacement::selected(&field);
        replacement.insert(&field, "A").unwrap();
        assert_eq!(replacement.value, "A");
        field["value"] = json!("A");
        replacement.insert(&field, "B").unwrap();
        assert_eq!(replacement.value, "AB");
        field["value"] = json!("different");
        assert!(replacement.insert(&field, "C").is_err());
        field["value"] = json!("AB");
        field["frame"]["x"] = json!(100);
        assert!(replacement.insert(&field, "C").is_err());
    }

    #[test]
    fn a_delayed_accessibility_update_does_not_drop_the_next_character() {
        let field = json!({"label":"Note","frame":{"x":80},"value":"old"});
        let mut replacement = Replacement::selected(&field);
        replacement.insert(&field, "A").unwrap();
        replacement.insert(&field, "B").unwrap();
        assert_eq!(replacement.value, "AB");
        let mut lagging = field.clone();
        lagging["value"] = json!("A");
        replacement.insert(&lagging, "C").unwrap();
        assert_eq!(replacement.value, "ABC");
    }

    #[test]
    fn a_click_uses_the_displayed_bitmap_and_cannot_change_target() {
        let mut frames = Frames::default();
        let mut input = json!({"session":"dsh-live","delivery_mode":"background",
            "post_action_wait":"none","pid":7,"window_id":70,"dsh_live_frame":[440,220],
            "x":0.25,"y":0.5});
        assert!(frames.arguments("click", &input).is_err());
        frames.record(
            &input,
            &json!({"structuredContent":{"screenshot_frame_valid":true,
            "screenshot_width":440, "screenshot_height":220}}),
        );
        let click = frames.arguments("click", &input).unwrap();
        assert_eq!(click["x"], 110);
        assert_eq!(click["y"], 110);
        assert!(click.get("dsh_live_frame").is_none());
        assert_eq!(click["session"], "dsh-web-view");
        assert!(click.get("post_action_wait").is_none());
        for (key, value) in [
            ("window_id", json!(71)),
            ("pid", json!(8)),
            ("x", json!(1.0)),
            ("dsh_live_frame", json!([880, 440])),
            ("delivery_mode", json!("foreground")),
            ("scope", json!("desktop")),
            ("element_token", json!("other")),
        ] {
            let mut changed = input.clone();
            changed[key] = value;
            assert!(frames.arguments("click", &changed).is_err(), "{key}");
        }
        assert!(frames.arguments("launch_app", &input).is_err());
        let mut text = input.clone();
        text.as_object_mut()
            .unwrap()
            .retain(|key, _| !matches!(key.as_str(), "x" | "y" | "dsh_live_frame"));
        text["text"] = json!("hello</tool>");
        let text = frames.arguments("type_text", &text).unwrap();
        assert_eq!(text["literal"], true);
        assert_eq!(text["text"], "hello</tool>");
        frames.record(&input, &json!({"isError":true}));
        assert!(frames.arguments("click", &input).is_err());
    }
}
