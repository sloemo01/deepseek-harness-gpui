//! The viewer sends fractions of the last displayed image. The Windows SDK
//! expects bitmap pixels for the window that supplied that image.
use serde_json::{Value, json};
use std::collections::HashMap;

type Window = (u32, u64);
type Size = [u32; 2];

#[derive(Default)]
pub(super) struct Frames(HashMap<Window, Size>);

fn window(args: &Value) -> Option<Window> {
    let pid = u32::try_from(args["pid"].as_u64()?).ok()?;
    let id = args["window_id"].as_u64()?;
    (pid != 0 && id != 0).then_some((pid, id))
}

impl Frames {
    pub(super) fn record(&mut self, args: &Value, response: &Value) {
        let Some(target) = window(args) else { return };
        self.0.remove(&target);
        let data = &response["structuredContent"];
        if response["isError"] == true || data["screenshot_frame_valid"] != true {
            return;
        }
        let dimension = |key: &str| {
            data[key].as_u64().filter(|&n| (1..=4096).contains(&n)).map(|n| n as u32)
        };
        if let (Some(w), Some(h)) = (dimension("screenshot_width"), dimension("screenshot_height")) {
            if self.0.len() >= 64 {
                self.0.clear();
            }
            self.0.insert(target, [w, h]);
        }
    }

    pub(super) fn arguments(&self, tool: &str, args: &Value) -> Result<Value, String> {
        let target = window(args).ok_or("Live View needs a specific process and window.")?;
        if args["session"] != "dsh-live" || args["delivery_mode"] != "background"
            || args["post_action_wait"] != "none" {
            return Err("Invalid Live View delivery.".into());
        }
        let size = self.0.get(&target).ok_or("The target has no current Live View image.")?;
        let fields: &[&str] = match tool {
            "click" => &["x", "y"],
            "drag" => &["from_x", "from_y", "to_x", "to_y", "duration_ms"],
            "scroll" => &["x", "y", "by", "amount", "direction"],
            "type_text" => &["text"],
            "press_key" => &["key", "modifiers"],
            _ => return Err("This action is unavailable in Windows Live View.".into()),
        };
        let pointer = matches!(tool, "click" | "drag" | "scroll");
        let common = ["session", "delivery_mode", "post_action_wait", "pid", "window_id"];
        if args.as_object().is_none_or(|map| map.keys().any(|key| {
            !common.contains(&key.as_str()) && !fields.contains(&key.as_str())
                && !(pointer && key == "dsh_live_frame")
        })) {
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
                let fraction = args[key].as_f64().filter(|n| (0.0..1.0).contains(n))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_uses_the_displayed_bitmap_and_cannot_change_target() {
        let mut frames = Frames::default();
        let mut input = json!({"session":"dsh-live","delivery_mode":"background",
            "post_action_wait":"none","pid":7,"window_id":70,"dsh_live_frame":[440,220],
            "x":0.25,"y":0.5});
        assert!(frames.arguments("click", &input).is_err());
        frames.record(&input, &json!({"structuredContent":{"screenshot_frame_valid":true,
            "screenshot_width":440, "screenshot_height":220}}));
        let click = frames.arguments("click", &input).unwrap();
        assert_eq!(click["x"], 110);
        assert_eq!(click["y"], 110);
        assert!(click.get("dsh_live_frame").is_none());
        assert_eq!(click["session"], "dsh-web-view");
        assert!(click.get("post_action_wait").is_none());
        for (key, value) in [
            ("window_id", json!(71)), ("pid", json!(8)), ("x", json!(1.0)),
            ("dsh_live_frame", json!([880,440])), ("delivery_mode", json!("foreground")),
            ("scope", json!("desktop")), ("element_token", json!("other")),
        ] {
            let mut changed = input.clone();
            changed[key] = value;
            assert!(frames.arguments("click", &changed).is_err(), "{key}");
        }
        assert!(frames.arguments("launch_app", &input).is_err());
        let mut text = input.clone();
        text.as_object_mut().unwrap().retain(|key, _| !matches!(key.as_str(), "x" | "y" | "dsh_live_frame"));
        text["text"] = json!("hello</tool>");
        let text = frames.arguments("type_text", &text).unwrap();
        assert_eq!(text["literal"], true);
        assert_eq!(text["text"], "hello</tool>");
        frames.record(&input, &json!({"isError":true}));
        assert!(frames.arguments("click", &input).is_err());
    }
}
