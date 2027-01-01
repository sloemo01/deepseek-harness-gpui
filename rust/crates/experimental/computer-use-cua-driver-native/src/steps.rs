//! Builds the driver's `run_steps` call.
//!
//! The driver lets each step, check and element token name an application of
//! its own. DSH asks the user about one application per call, so a step that
//! names another one is refused, and DSH writes the allowed process into every
//! step and check.

use dsh_core_tools::units::u022b::{HarnessError, tool_args_error};
use dsh_prelude::serde_json::{Map, Value, json};

use crate::catalog::{self, ELEMENT_KEYS, GESTURE, STEP_TOOLS};
use crate::gestures;
use crate::windows::Window;

/// The process and windows the steps of one call reach.
pub struct Place<'a> {
    pub pid: i64,
    /// The window the model named for the call; all steps stay in it.
    pub window: Option<i64>,
    /// The application's windows. Points are in the first one, which is in
    /// front, when the model named no window.
    pub windows: &'a [Window],
}

/// Whether the arguments of an action point at pixels.
pub fn by_pixel(arguments: &Value) -> bool {
    ["x", "from_x"].iter().any(|key| arguments[key].is_number())
}

/// The driver's steps for the model's `steps`.
///
/// Other spellings with one clear meaning are accepted, because every refused
/// batch costs the model a round: a shortcut as `key: "cmd+l"`, a wait longer
/// than the driver allows, and a key press without a key around a check.
///
/// # Errors
/// A step has no action and no check, or a field that a step does not take.
pub fn confined(steps: &Value, place: &Place<'_>) -> Result<Value, HarnessError> {
    let steps = steps.as_array().map(Vec::as_slice).unwrap_or_default();
    let mut violations = Vec::new();
    let confined = steps
        .iter()
        .enumerate()
        .map(|(index, step)| step_of(step, place).unwrap_or_else(|violation| {
            violations.push(format!("step {}: {violation}", index + 1));
            Value::Null
        }))
        .collect();
    if violations.is_empty() { Ok(Value::Array(confined)) } else { Err(tool_args_error(&violations)) }
}

fn step_of(step: &Value, place: &Place<'_>) -> Result<Value, String> {
    let fields = step.as_object().ok_or("must be an object")?;
    only(fields, STEP_KEYS)?;
    let mut out = Map::new();
    let read = match &step["read"] {
        Value::Null | Value::Bool(false) => None,
        Value::Bool(true) => Some(""),
        Value::String(rows) => Some(rows.trim()),
        _ => return Err("read must be text the rows contain".into()),
    };
    let checked = !step["wait_for"].is_null() || !step["expect"].is_null() || read.is_some();
    let only_waits = checked
        && step["tool"] == "press_key"
        && step["args"].as_object().is_none_or(Map::is_empty);
    match step["tool"].as_str().filter(|_| !only_waits) {
        Some(name) => {
            let tool = catalog::tool(name).filter(|_| STEP_TOOLS.contains(&name)).ok_or_else(|| {
                format!("{name} cannot be a step; use {}", STEP_TOOLS.join(", "))
            })?;
            let mut arguments = match &step["args"] {
                Value::Null => Map::new(),
                Value::Object(arguments) => arguments.clone(),
                _ => return Err("args must be an object".into()),
            };
            if name == "hotkey" && !arguments.contains_key("keys") {
                let keys = arguments.get("key").and_then(Value::as_str).map(|keys| {
                    keys.split('+').map(str::trim).map(String::from).collect::<Vec<_>>()
                });
                if let Some(keys) = keys.filter(|keys| keys.iter().all(|key| !key.is_empty())) {
                    arguments.remove("key");
                    arguments.insert("keys".into(), json!(keys));
                }
            }
            // The call returns the picture, not one of its steps.
            arguments.remove("picture");
            let parameters = (tool.parameters)();
            let allowed: Vec<&str> = parameters
                .as_object()
                .into_iter()
                .flat_map(Map::keys)
                .map(String::as_str)
                .filter(|key| !matches!(*key, "pid" | "window_id" | "picture"))
                .chain(ELEMENT_KEYS.iter().copied())
                // DSH sets this for canvas applications; see the provider.
                .chain(["key_codes"].into_iter().filter(|_| name == "type_text"))
                .collect();
            // Models repeat the process and window of the call in a step.
            if let Some(pid) = arguments.remove("pid").filter(|pid| pid.as_i64() != Some(place.pid)) {
                return Err(format!("pid {pid} is not the application of this call"));
            }
            let own = arguments.remove("window_id").map(|id| {
                if place.window.is_some() && place.window != id.as_i64() {
                    return Err(format!("window_id {id} is not the window of this call"));
                }
                let known = place.windows.iter().find(|window| Some(window.id) == id.as_i64());
                known.map(|window| window.id).ok_or_else(|| format!("window_id {id} is not a window of the application"))
            });
            only(&arguments, &allowed)?;
            gestures::action_modifiers(name, &mut arguments)?;
            if name == GESTURE && ["if", "until", "times", "each", "read"].iter().any(|key| !step[*key].is_null()) {
                return Err("a gesture step takes no if, until, times, each or read: put them in a step beside it".into());
            }
            if name == GESTURE {
                let events = arguments.get("events").unwrap_or(&Value::Null);
                if place.window.is_none() {
                    return Err("a gesture step needs the call's window_id".into());
                }
                if gestures::windows(events).iter().any(|id| Some(*id) != place.window) {
                    return Err("a gesture into another window cannot be a step; send it on its own".into());
                }
            }
            if let Some(mode) = arguments.get("delivery_mode")
                && !matches!(mode.as_str(), Some("background" | "foreground"))
            {
                return Err("delivery_mode must be background or foreground".into());
            }
            let window = match own.transpose()?.or(place.window) {
                None if by_pixel(&step["args"]) || name == "invoke_menu" => place.windows.first().map(|window| window.id),
                window => window,
            };
            confine(&mut arguments, place.pid, window);
            out.insert("tool".into(), json!(name));
            out.insert("args".into(), Value::Object(arguments));
        }
        None if only_waits => {}
        None if !step["args"].is_null() => return Err("args without tool".into()),
        None if !checked => return Err("needs a tool, wait_for, expect or read".into()),
        None if !step["until"].is_null() || !step["times"].is_null() || !step["each"].is_null() => {
            return Err("until, times and each repeat an action: give the step a tool".into());
        }
        None => {}
    }
    match &step["times"] {
        Value::Null => {}
        times if times.as_u64().is_some_and(|times| (1..=MAX_TIMES).contains(&times)) => {
            out.insert("times".into(), times.clone());
        }
        _ => return Err(format!("times must be 1 to {MAX_TIMES}")),
    }
    match &step["each"] {
        Value::Null | Value::Bool(false) => {}
        each if each == true || each.is_object() => {
            let named = |key: &str| !step["args"][key].is_null();
            if !(named("role") || named("name")) || named("nth") || named("element_token") {
                return Err("each needs role or name in args, without nth or element_token".into());
            }
            if !step["until"].is_null() || !step["times"].is_null() {
                return Err("each takes neither until nor times".into());
            }
            let state = each.as_object().filter(|state| !state.is_empty());
            if let Some(state) = state {
                only(state, STATE_KEYS).map_err(|violation| format!("each: {violation}"))?;
            }
            out.insert("each".into(), state.map_or(json!(true), |state| json!(state)));
        }
        _ => return Err("each must be an object".into()),
    }
    if let Some(rows) = read {
        out.insert("read".into(), if rows.is_empty() { json!(true) } else { json!(rows) });
    }
    for key in ["if", "wait_for", "until", "expect"] {
        if step[key].is_null() {
            continue;
        }
        let mut check = step[key].as_object().cloned().ok_or_else(|| format!("{key} must be an object"))?;
        only(&check, CHECK_KEYS).map_err(|violation| format!("{key}: {violation}"))?;
        if let Some(timeout) = check.get("timeout_ms").and_then(Value::as_i64) {
            check.insert("timeout_ms".into(), json!(timeout.min(MAX_WAIT_MS)));
        }
        confine(&mut check, place.pid, place.window);
        out.insert(key.into(), Value::Object(check));
    }
    Ok(Value::Object(out))
}

const STEP_KEYS: &[&str] = &["tool", "args", "if", "wait_for", "until", "times", "each", "expect", "read"];

/// The driver's limit for how often one step runs.
const MAX_TIMES: u64 = 50;

/// The driver's limit for one check.
const MAX_WAIT_MS: i64 = 10_000;

/// What `each` can ask of an element.
const STATE_KEYS: &[&str] = &["value", "value_contains", "enabled", "selected"];

const CHECK_KEYS: &[&str] = &[
    "role", "name", "text", "gone", "value", "value_contains", "enabled", "selected", "timeout_ms",
];

fn only(fields: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    match fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(format!("unknown field {key}; use {}", allowed.join(", "))),
        None => Ok(()),
    }
}

/// The driver looks elements, tokens and points up in this process only.
fn confine(fields: &mut Map<String, Value>, pid: i64, window: Option<i64>) {
    fields.insert("pid".into(), json!(pid));
    if let Some(window) = window {
        fields.insert("window_id".into(), json!(window));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place<'static> = Place {
        pid: 7,
        window: None,
        windows: &[
            Window { id: 70, title: String::new(), on_screen: true, bounds: None },
            Window { id: 71, title: String::new(), on_screen: true, bounds: None },
        ],
    };

    fn refused(step: Value) -> String {
        confined(&json!([step]), &PLACE).unwrap_err().to_string()
    }

    #[test]
    fn every_step_and_check_is_confined_to_the_process() {
        let steps = json!([
            { "tool": "click", "args": { "element_token": "s1:2" }, "expect": { "text": "Saved" } },
            { "tool": "click", "args": { "x": 1, "y": 2 } },
            { "tool": "press_key", "args": { "key": "return", "pid": 7, "window_id": 71 } },
            { "tool": "set_value", "args": { "role": "textfield", "name": "Title", "value": "a" } },
            { "wait_for": { "role": "button", "name": "Done", "gone": true } },
        ]);
        let steps = confined(&steps, &PLACE).unwrap();
        assert_eq!(steps[0]["args"], json!({ "element_token": "s1:2", "pid": 7 }));
        assert_eq!(steps[0]["expect"], json!({ "text": "Saved", "pid": 7 }));
        assert_eq!(steps[1]["args"], json!({ "x": 1, "y": 2, "pid": 7, "window_id": 70 }));
        assert_eq!(steps[2]["args"], json!({ "key": "return", "pid": 7, "window_id": 71 }));
        for step in steps.as_array().unwrap() {
            for part in ["args", "wait_for", "expect"] {
                assert!(step[part].is_null() || step[part]["pid"] == 7, "{step}");
            }
        }
        let steps = json!([{ "tool": "hotkey", "args": { "keys": ["cmd", "s"] }, "wait_for": { "text": "a" } }]);
        let steps = confined(&steps, &Place { window: Some(71), ..PLACE }).unwrap();
        assert_eq!((&steps[0]["args"]["window_id"], &steps[0]["wait_for"]["window_id"]), (&json!(71), &json!(71)));
    }

    #[test]
    fn a_named_window_and_delivery_default_cannot_be_overridden_by_ambiguous_arguments() {
        let place = Place { window: Some(70), ..PLACE };
        let steps = json!([{ "tool": "click", "args": { "window_id": 71, "x": 1, "y": 2 } }]);
        assert!(confined(&steps, &place).is_err());
        for mode in [Value::Null, json!(true), json!("Foreground")] {
            assert!(refused(json!({ "tool": "click", "args": { "delivery_mode": mode } })).contains("delivery_mode"));
        }
    }

    #[test]
    fn other_spellings_of_a_clear_step_are_accepted() {
        let steps = json!([
            { "tool": "hotkey", "args": { "key": "cmd+l" } },
            { "tool": "press_key", "args": {}, "expect": { "text": "Home", "timeout_ms": 10000 } },
            { "tool": "press_key", "args": { "key": "shift" }, "expect": { "text": "a", "timeout_ms": 15000 } },
        ]);
        assert_eq!(
            confined(&steps, &PLACE).unwrap(),
            json!([
                { "tool": "hotkey", "args": { "keys": ["cmd", "l"], "pid": 7 } },
                { "expect": { "text": "Home", "timeout_ms": 10000, "pid": 7 } },
                {
                    "tool": "press_key", "args": { "key": "shift", "pid": 7 },
                    "expect": { "text": "a", "timeout_ms": 10000, "pid": 7 },
                },
            ])
        );
        assert!(refused(json!({ "tool": "hotkey", "args": { "key": "cmd+" } })).contains("unknown field key"));
        assert!(refused(json!({ "tool": "press_key", "args": { "app": "a" }, "expect": { "text": "a" } })).contains("app"));
    }

    #[test]
    fn batched_modifier_aliases_keep_the_requested_delivery_mode() {
        let steps = json!([
            { "tool": "press_key", "args": { "key": "a", "modifiers": ["Command"], "delivery_mode": "foreground" } },
            { "tool": "click", "args": { "modifier": ["ALT", "Control"], "delivery_mode": "background" } },
            { "tool": "hotkey", "args": { "keys": ["Control", "KP_5"] } },
        ]);
        let steps = confined(&steps, &Place { window: Some(70), ..PLACE }).unwrap();
        assert_eq!(steps[0]["args"]["modifiers"], json!(["cmd"]));
        assert_eq!(steps[0]["args"]["delivery_mode"], "foreground");
        assert_eq!(steps[1]["args"]["modifier"], json!(["option", "ctrl"]));
        assert_eq!(steps[1]["args"]["delivery_mode"], "background");
        assert_eq!(steps[2]["args"]["keys"], json!(["Control", "KP_5"]));
        assert!(refused(json!({ "tool": "press_key", "args": { "key": "a", "modifiers": ["Hyper"] } }))
            .contains("unknown modifier"));
    }

    #[test]
    fn typing_steps_keep_the_key_codes_dsh_sets_for_canvas_applications() {
        let steps = json!([{ "tool": "type_text", "args": { "text": "2.5", "key_codes": true } }]);
        assert_eq!(
            confined(&steps, &PLACE).unwrap()[0]["args"]["key_codes"],
            true
        );
        assert!(
            refused(json!({ "tool": "press_key", "args": { "key": "a", "key_codes": true } }))
                .contains("key_codes")
        );
    }

    #[test]
    fn what_decides_a_step_stays_in_the_process() {
        let steps = json!([
            { "tool": "click", "args": { "role": "button", "name": "Accept" }, "if": { "text": "Cookies" } },
            { "tool": "scroll", "args": { "direction": "down" }, "until": { "text": "Totals" }, "times": 9 },
            { "tool": "invoke_menu", "args": { "path": ["File", "Export"] }, "read": "Format" },
            { "read": "" },
        ]);
        let steps = confined(&steps, &PLACE).unwrap();
        assert_eq!(steps[0]["if"], json!({ "text": "Cookies", "pid": 7 }));
        assert_eq!((&steps[1]["until"]["pid"], &steps[1]["times"]), (&json!(7), &json!(9)));
        assert_eq!(steps[2]["args"], json!({ "path": ["File", "Export"], "pid": 7, "window_id": 70 }));
        assert_eq!((&steps[2]["read"], &steps[3]), (&json!("Format"), &json!({ "read": true })));
        for key in ["if", "until"] {
            assert!(refused(json!({ "tool": "click", key: { "text": "a", "app": "Mail" } })).contains("app"), "{key}");
        }
        assert!(refused(json!({ "expect": { "text": "a" }, "times": 2 })).contains("give the step a tool"));
        assert!(refused(json!({ "tool": "click", "times": 51 })).contains("1 to 50"));
        let unticked = json!({ "tool": "click", "args": { "role": "checkbox" }, "each": { "selected": false } });
        let all = json!({ "tool": "click", "args": { "role": "checkbox" }, "each": {} });
        let steps = confined(&json!([unticked, all]), &PLACE).unwrap();
        assert_eq!((&steps[0]["each"], &steps[1]["each"]), (&json!({ "selected": false }), &json!(true)));
        assert!(refused(json!({ "tool": "click", "args": { "x": 1, "y": 2 }, "each": {} })).contains("role or name"));
        assert!(refused(json!({ "tool": "click", "args": { "role": "a" }, "each": { "color": 1 } })).contains("unknown field color"));
        assert!(refused(json!({ "tool": "click", "args": { "role": "a" }, "each": {}, "times": 2 })).contains("neither"));
        assert!(refused(json!({ "tool": GESTURE, "args": { "events": [] }, "times": 2 })).contains("beside it"));
    }

    #[test]
    fn a_step_cannot_name_an_application() {
        for key in ["app", "window", "pid", "window_id", "target", "session", "label", "_session_id", "observe"] {
            assert!(refused(json!({ "tool": "click", "args": { key: 1 } })).contains(key), "{key}");
            assert!(refused(json!({ "expect": { "text": "a", key: 1 } })).contains(key), "{key}");
            assert!(refused(json!({ "wait_for": { "text": "a", key: 1 } })).contains(key), "{key}");
            assert!(refused(json!({ "tool": "click", key: 1 })).contains(key), "{key}");
        }
        for tool in ["get_window_state", "zoom", "list_windows", "launch_app", "press", "screenshot", "run_steps"] {
            assert!(refused(json!({ "tool": tool })).contains("cannot be a step"), "{tool}");
        }
        assert!(refused(json!({ "click": { "pid": 9 } })).contains("unknown field click"));
        assert!(refused(json!({ "expect": [{ "text": "a", "pid": 9 }] })).contains("must be an object"));
        assert!(refused(json!({})).contains("needs a tool"));
    }
}
