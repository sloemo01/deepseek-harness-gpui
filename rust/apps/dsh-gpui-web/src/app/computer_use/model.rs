//! Read-only projection of a `cua` call. Only completed method and parameter
//! fields contribute to a row; an unknown method never exposes its arguments.
mod notation;

use super::{copy::text, sensitive};
use dsh_client_ui_tool::units::u127a::ToolArgs;
use notation::Platform;
use serde_json::Value;

pub(super) struct Action {
    pub title: String,
    pub summary: String,
    pub glyph: &'static str,
    pub screenshot: bool,
}

const POINTER: &str = "cursor-outline";
const KEYBOARD: &str = "keyboard-outline";
const WINDOW: &str = "window-outline";
const SCREENSHOT: &str = "screenshot-outline";

/// Columns in the pointer tables are left (the default), right, and middle.
fn kind<'a>(method: &'a str, p: &Value) -> Option<(&'a str, &'static str)> {
    let button = match p["mouseButton"].as_str() {
        Some("right") => 1,
        Some("middle") => 2,
        _ => 0,
    };
    let pointer = match method {
        "click" => {
            let double = p["clickCount"].as_f64() == Some(2.0);
            let hold = p["holdMs"].as_f64().is_some_and(|ms| ms > 0.0);
            let names = match (double, hold) {
                (false, false) => ["click", "rightClick", "middleClick"],
                (true, false) => ["doubleClick", "rightDoubleClick", "middleDoubleClick"],
                (false, true) => ["clickAndHold", "rightClickAndHold", "middleClickAndHold"],
                (true, true) => [
                    "doubleClickAndHold",
                    "rightDoubleClickAndHold",
                    "middleDoubleClickAndHold",
                ],
            };
            names[button]
        }
        "drag" => ["drag", "rightDrag", "middleDrag"][button],
        "toggleMouse" => match p["direction"].as_str()? {
            "down" => ["mouseDown", "rightMouseDown", "middleMouseDown"][button],
            "up" => ["mouseUp", "rightMouseUp", "middleMouseUp"][button],
            _ => return None,
        },
        "invoke" | "performAction" => "performAction",
        "mouseMove" | "scroll" => method,
        "selectText" => match p["selectionType"].as_str() {
            Some("cursor_before") => "placeCursorBefore",
            Some("cursor_after") => "placeCursorAfter",
            _ => "selectText",
        },
        "sendKeyEvent" => {
            return match p["direction"].as_str()? {
                "down" => Some(("keyDown", KEYBOARD)),
                "up" => Some(("keyUp", KEYBOARD)),
                _ => None,
            };
        }
        "setValue" | "typeText" | "paste" | "pressKey" => return Some((method, KEYBOARD)),
        "screenshot" => return Some((method, SCREENSHOT)),
        "findApps" => {
            let all = p
                .get("query")
                .is_some_and(|q| q.is_null() || q.as_str() == Some(""));
            return Some((if all { "findAllApps" } else { method }, WINDOW));
        }
        "getState" => {
            let name = match (p.get("windowId").is_some(), p["showDiff"] == true) {
                (true, false) => "getState",
                (true, true) => "getStateChanges",
                (false, false) => "getAppState",
                (false, true) => "getAppStateChanges",
            };
            return Some((name, WINDOW));
        }
        "getCapabilities" | "listApps" | "getApp" | "launchApp" | "activate" | "show"
        | "listWindows" | "listActions" | "getActionSchema" => return Some((method, WINDOW)),
        _ => return None,
    };
    Some((pointer, POINTER))
}

/// Match the 200 UTF-16 unit budget without splitting a surrogate pair.
fn excerpt(value: &str) -> String {
    let line = value
        .split_once('\n')
        .map_or(value, |(line, _)| line.strip_suffix('\r').unwrap_or(line));
    let mut units = 0;
    let mut kept: String = line
        .chars()
        .take_while(|ch| {
            units += ch.len_utf16();
            units <= 200
        })
        .collect();
    if kept.len() < value.len() {
        kept.push('…');
    }
    kept
}

fn scroll(locale: &str, delta: &Value, positive: &str, negative: &str) -> String {
    let count = delta.as_f64().unwrap_or(0.0);
    if count == 0.0 {
        return String::new();
    }
    let direction = if count > 0.0 { positive } else { negative };
    let number = if count.abs() == 1.0 { "one" } else { "other" };
    text(
        locale,
        &format!("scroll.{direction}.{number}"),
        &[("count", &count.abs().to_string())],
    )
}

fn detail(method: &str, p: &Value, locale: &str, host: Option<&str>, modifiers: &[&str]) -> String {
    let quoted = |s: &str| text(locale, "detail.quoted", &[("text", &excerpt(s))]);
    match method {
        "pressKey" | "sendKeyEvent" => p["key"].as_str().map(|key| {
            Platform::of(modifiers.iter().copied().chain([key]), host).chord(modifiers, key)
        }),
        "scroll" => {
            let y = scroll(locale, &p["deltaLinesY"], "up", "down");
            let x = scroll(locale, &p["deltaLinesX"], "left", "right");
            return if y.is_empty() || x.is_empty() {
                y + &x
            } else {
                text(locale, "detail.pair", &[("first", &y), ("second", &x)])
            };
        }
        "findApps" => p["query"].as_str().filter(|q| !q.is_empty()).map(quoted),
        "setValue" => p.get("value").map(|v| match v {
            Value::String(s) => quoted(s),
            _ => excerpt(&v.to_string()),
        }),
        "typeText" | "paste" | "selectText" => p["text"].as_str().map(quoted),
        "getApp" => p["selector"].as_str().map(excerpt),
        _ => None,
    }
    .unwrap_or_default()
}

pub(super) fn action(args: &ToolArgs, locale: &str, host: Option<&str>) -> Action {
    let method = args
        .complete("method")
        .then(|| args.text("method"))
        .flatten()
        .unwrap_or_default();
    let params = args
        .value("params")
        .filter(Value::is_object)
        .unwrap_or(Value::Null);
    let Some((name, glyph)) = kind(&method, &params) else {
        let hidden = sensitive(&Value::String(method.clone()));
        return Action {
            title: text(locale, "row.title", &[]),
            summary: if hidden { String::new() } else { method },
            glyph: "sparkle",
            screenshot: false,
        };
    };
    let mut title = text(locale, &format!("action.{name}"), &[]);
    let mut summary = String::new();
    if !sensitive(&params) {
        let modifiers: Vec<_> = params["modifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if matches!(method.as_str(), "click" | "drag") {
            title = Platform::of(modifiers.iter().copied(), host).label(&modifiers, title);
        }
        summary = detail(&method, &params, locale, host, &modifiers);
    }
    Action {
        title,
        summary,
        glyph,
        screenshot: name == "screenshot",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(method: &str, params: Value) -> Action {
        let args = ToolArgs::from_text(json!({"method":method,"params":params}).to_string());
        action(&args, "en", None)
    }

    #[test]
    fn button_count_hold_and_direction_are_independent() {
        let a = row(
            "click",
            json!({"mouseButton":"right","clickCount":2,"holdMs":1,
            "modifiers":["command",false,"shift","cmd"]}),
        );
        assert_eq!(a.title, "⇧⌘ Right double-click and hold");
        assert_eq!(a.glyph, POINTER);
        assert!(a.summary.is_empty());
        assert_eq!(
            row("click", json!({"holdMs":0,"clickCount":3})).title,
            "Click"
        );
        assert_eq!(
            row("drag", json!({"mouseButton":"middle","modifiers":["alt"]})).title,
            "Alt+Drag with middle button"
        );
        assert_eq!(
            row(
                "toggleMouse",
                json!({"direction":"up","mouseButton":"right"})
            )
            .title,
            "Release right mouse button"
        );
        assert_eq!(
            row("invoke", json!({"name":"ignore"})).title,
            "Perform action"
        );
    }

    #[test]
    fn state_checks_presence_not_truthiness_and_find_distinguishes_missing() {
        for (params, title) in [
            (json!({}), "Read app content"),
            (json!({"windowId":null}), "Read window content"),
            (json!({"showDiff":true}), "Read app changes"),
            (json!({"windowId":0,"showDiff":true}), "Read window changes"),
        ] {
            let a = row("getState", params);
            assert_eq!(a.title, title);
            assert_eq!(a.glyph, WINDOW);
        }
        for q in [json!(null), json!("")] {
            let a = row("findApps", json!({"query":q}));
            assert_eq!(a.title, "List all apps");
            assert!(a.summary.is_empty());
        }
        assert_eq!(row("findApps", json!({})).title, "Search apps");
        assert_eq!(row("findApps", json!({"query":"Demo"})).summary, "“Demo”");
        assert_eq!(row("getApp", json!({"selector":"Demo"})).summary, "Demo");
        let shot = row("screenshot", Value::Null);
        assert!(shot.screenshot);
        assert_eq!(shot.glyph, SCREENSHOT);
    }

    #[test]
    fn chord_prefers_exclusive_spelling_over_host() {
        let args = ToolArgs::from_text(
            r#"{"method":"pressKey","params":{"key":"backspace","modifiers":["alt","ctrl","shift"]}}"#,
        );
        let a = action(&args, "en", Some("macos"));
        assert_eq!(a.summary, "⌃⌥⇧Delete");
        assert_eq!(a.title, "Press key");
        assert_eq!(a.glyph, KEYBOARD);
        assert_eq!(
            action(&args, "en", None).summary,
            "Ctrl+Alt+Shift+Backspace"
        );
        let args = ToolArgs::from_text(
            r#"{"method":"sendKeyEvent","params":{"direction":"down","key":"command"}}"#,
        );
        let a = action(&args, "en", Some("windows"));
        assert_eq!(a.title, "Hold key down");
        assert_eq!(a.summary, "⌘");
    }

    #[test]
    fn vertical_scroll_precedes_horizontal_with_locale_and_plural() {
        let args = ToolArgs::from_text(
            r#"{"method":"scroll","params":{"deltaLinesY":1,"deltaLinesX":-2}}"#,
        );
        assert_eq!(
            action(&args, "en", None).summary,
            "Up 1 line, Right 2 lines"
        );
        assert_eq!(action(&args, "zh", None).summary, "向上 1 行，向右 2 行");
        assert_eq!(
            row("scroll", json!({"deltaLinesX":1})).summary,
            "Left 1 line"
        );
        assert_eq!(
            row("scroll", json!({"deltaLinesY":-3})).summary,
            "Down 3 lines"
        );
        assert!(row("scroll", json!({"deltaLinesX":"1"})).summary.is_empty());
    }

    #[test]
    fn localized_excerpt_and_json_value() {
        let a = row(
            "selectText",
            json!({"selectionType":"cursor_after","text":"first\r\nnext"}),
        );
        assert_eq!(a.title, "Place cursor after");
        assert_eq!(a.summary, "“first…”");
        assert_eq!(row("setValue", json!({"value":false})).summary, "false");
        assert_eq!(row("setValue", json!({"value":null})).summary, "null");
        assert_eq!(row("setValue", json!({"value":""})).summary, "“”");
        assert_eq!(row("setValue", json!({"value":[1,2]})).summary, "[1,2]");
        assert_eq!(excerpt(&"🦀".repeat(100)), "🦀".repeat(100));
        assert_eq!(
            excerpt(&format!("{}🦀", "a".repeat(199))),
            format!("{}…", "a".repeat(199))
        );
    }

    #[test]
    fn malformed_incomplete_and_unknown_calls_do_not_dump_arguments() {
        for args in [
            ToolArgs::streaming(r#"{"method":"click"#),
            ToolArgs::from_text("{"),
            ToolArgs::from_text(r#"{"method":12}"#),
        ] {
            let a = action(&args, "en", None);
            assert_eq!(a.title, "Computer use");
            assert!(a.summary.is_empty());
            assert_eq!(a.glyph, "sparkle");
        }
        let args = ToolArgs::streaming(r#"{"method":"paste","params":{"text":"partial"#);
        let a = action(&args, "en", None);
        assert_eq!(a.title, "Paste text");
        assert!(a.summary.is_empty());
        assert_eq!(row("click", json!([1, 2])).title, "Click");
        for method in ["doubleClick", "sendKeyEvent", "toggleMouse", "unknown"] {
            let a = row(
                method,
                json!({"direction":"sideways","text":"not displayed"}),
            );
            assert_eq!(a.title, "Computer use");
            assert_eq!(a.summary, method);
            assert!(!a.screenshot);
        }
    }

    #[test]
    fn synthetic_sensitive_fields_do_not_leak_through_labels_or_detail() {
        for method in ["typeText", "setValue", "paste", "pressKey", "selectText"] {
            let a = row(
                method,
                json!({"text":"sample","key":"sample","value":{"password":"sample"}}),
            );
            assert!(a.summary.is_empty());
        }
        let a = row("click", json!({"modifiers":["sample"],"sensitive":true}));
        assert_eq!(a.title, "Click");
        assert!(row("password: synthetic", json!({})).summary.is_empty());
    }
}
