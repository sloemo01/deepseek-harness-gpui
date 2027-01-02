//! The `gesture` tool: what a person does with a mouse, a trackpad and a
//! keyboard, one event at a time. It goes through the helper's input
//! stream, the one Live View uses for the person's own input, so a button
//! or key can stay held across moves and waits, and a trackpad swipe, pinch
//! or rotation arrives with its phases. A drag moves in steps, as a hand
//! does, and pauses before it lets go, so a drop target sees it arrive. The
//! whole plan is one request, and the helper keeps its pace.

use std::time::Duration;

use dsh_prelude::serde_json::{Map, Value, json};

/// Events between two waits of one plan.
pub const BATCH: usize = 128;
/// The longest single wait, and all waits of one call together.
const LONGEST_WAIT: Duration = Duration::from_millis(3000);
const ALL_WAITS: Duration = Duration::from_millis(10_000);
/// The longest one gesture may take, and the most events and waits together
/// the helper takes in one request.
const LONGEST: Duration = Duration::from_secs(60);
const MOST_PARTS: usize = 8000;
/// The longest single move with a button held, in pixels of the picture. An
/// application draws a straight line between two moves it sees.
const HELD_MOVE: f64 = 16.0;
/// A swipe is sent as this many moves between its start and its end.
const SWIPE_STEPS: usize = 8;
/// Pixels one swipe may move the content at most.
const LONGEST_SWIPE: f64 = 2000.0;
/// A relative move is sent in steps of at most this many pixels, this far
/// apart, and one event moves at most `LONGEST_MOVE_BY` along each axis.
const BY_STEP: i64 = 100;
const BY_PACE: Duration = Duration::from_millis(8);
const LONGEST_MOVE_BY: i64 = 100_000;
/// The largest change in scale of one pinch, and the largest rotation.
const LARGEST_PINCH: f64 = 4.0;
const LARGEST_ROTATION: f64 = 360.0;
/// A drag's pacing, as a hand moves: a hold after the press, a pause
/// between steps, and moves over the target and a pause before the button
/// is let go, so a drop target sees the drag start and arrive.
const DRAG_HOLD: Duration = Duration::from_millis(40);
const DRAG_STEP: Duration = Duration::from_millis(16);
const HOVER_MOVES: usize = 2;
const DROP_PAUSE: Duration = Duration::from_millis(120);

/// After each key event, as the driver paces its own keys.
const KEY_GAP: Duration = Duration::from_millis(8);

/// What the stream sends, in order: events, and waits between them.
#[derive(Debug, PartialEq)]
pub enum Piece {
    Events(Vec<Value>),
    Wait(Duration),
}

/// The pieces for the agent's `events` in one window, with positions given
/// in pixels of its picture `size` wide and high.
///
/// # Errors
/// An event that cannot be read, a position outside the picture, an event
/// that names another window or waits too long, named by its number, or a
/// gesture that would take too long.
#[cfg(test)]
pub fn plan(events: &Value, size: (f64, f64)) -> Result<Vec<Piece>, String> {
    plan_in(events, size, &mut |window, x, y| match window {
        None => inside(size, x, y),
        Some(_) => Err("names another window".into()),
    })
}

/// A position in pixels of a picture `size` wide and high, as fractions of
/// it.
///
/// # Errors
/// The position is outside the picture.
pub fn inside(size: (f64, f64), x: f64, y: f64) -> Result<(f64, f64), String> {
    if (0.0..size.0).contains(&x) && (0.0..size.1).contains(&y) {
        Ok((x / size.0, y / size.1))
    } else {
        Err("x and y must be inside the window's last picture".into())
    }
}

/// [`plan`] where `place` turns an event's position, in pixels of the
/// picture of the window it names (`None`: the call's window), into the
/// fractions the stream takes, of an area `size` wide and high.
///
/// # Errors
/// As [`plan`], with `place`'s own errors.
pub fn plan_in(
    events: &Value,
    size: (f64, f64),
    place: &mut dyn FnMut(Option<i64>, f64, f64) -> Result<(f64, f64), String>,
) -> Result<Vec<Piece>, String> {
    let events = events
        .as_array()
        .filter(|events| !events.is_empty())
        .ok_or("events must list 1 or more events")?;
    let mut pieces = Vec::new();
    let mut batch = Vec::new();
    let mut at: Option<(f64, f64)> = None;
    let mut waited = Duration::ZERO;
    // Whether a button is down, and whether it moved since.
    let (mut held, mut dragged) = (false, false);
    // The pen's pressure while it presses, and how it is held.
    let mut pen: Option<f64> = None;
    let mut hold = Map::new();
    for (index, event) in events.iter().enumerate() {
        let number = index + 1;
        let fail = |message: &str| format!("event {number}: {message}");
        let kind = event["do"].as_str().ok_or_else(|| fail("needs do"))?;
        let modifiers = modifiers(&event["modifiers"]).map_err(|message| fail(&message))?;
        let window = event["window_id"].as_i64();
        // Where the pointer was before this event.
        let from = at;
        let mut position = || -> Result<(f64, f64), String> {
            match (event["x"].as_f64(), event["y"].as_f64()) {
                (Some(x), Some(y)) => {
                    let point = place(window, x, y).map_err(|message| fail(&message))?;
                    at = Some(point);
                    Ok(point)
                }
                (None, None) => {
                    at.ok_or_else(|| fail("needs x and y: no earlier event gave a position"))
                }
                _ => Err(fail("needs both x and y")),
            }
        };
        match kind {
            "move" | "down" | "up" => {
                let (x, y) = position()?;
                let pressure = match &event["pressure"] {
                    Value::Null => None,
                    value => Some(
                        value
                            .as_f64()
                            .filter(|p| (0.0..=1.0).contains(p))
                            .ok_or_else(|| fail("pressure must be from 0 to 1"))?,
                    ),
                };
                if !held {
                    hold = Map::new();
                }
                let given = pen_hold(event).map_err(|message| fail(&message))?;
                // What says how a pen is held is of a pen, which presses fully
                // unless the event says otherwise.
                let full = (!given.is_empty()).then_some(if kind == "up" { 0.0 } else { 1.0 });
                hold.extend(given);
                // A pen stroke keeps its last pressure until the pen lifts.
                let pressure = pressure.or(if held { pen } else { None }).or(full);
                let pressed = |out: &mut Value, pressure: f64| {
                    out["p"] = json!(pressure);
                    for (key, value) in &hold {
                        out[key.as_str()] = value.clone();
                    }
                };
                let mut flush = |batch: &mut Vec<Value>, wait: Duration| {
                    if !batch.is_empty() {
                        pieces.push(Piece::Events(std::mem::take(batch)));
                    }
                    pieces.push(Piece::Wait(wait));
                };
                if kind == "move"
                    && held
                    && let Some((from_x, from_y)) = from
                {
                    // A held button moves in steps, so the application sees
                    // a drag rather than a jump.
                    let far = ((x - from_x) * size.0).hypot((y - from_y) * size.1);
                    let moves = (far / HELD_MOVE).ceil().max(1.0) as usize;
                    let mut pace = |batch: &mut Vec<Value>| {
                        flush(batch, if dragged { DRAG_STEP } else { DRAG_HOLD });
                        dragged = true;
                    };
                    for step in 1..moves {
                        pace(&mut batch);
                        let share = step as f64 / moves as f64;
                        let mut out = json!({
                            "t": "move", "x": from_x + (x - from_x) * share,
                            "y": from_y + (y - from_y) * share, "m": modifiers,
                        });
                        if let Some(to) = pressure {
                            let from = pen.unwrap_or(to);
                            pressed(&mut out, from + (to - from) * share);
                        }
                        batch.push(out);
                    }
                    pace(&mut batch);
                }
                if kind == "up" && dragged {
                    for _ in 0..HOVER_MOVES {
                        flush(&mut batch, DRAG_STEP);
                        let mut out = json!({ "t": "move", "x": x, "y": y, "m": modifiers });
                        if let Some(pressure) = pressure {
                            pressed(&mut out, pressure);
                        }
                        batch.push(out);
                    }
                    flush(&mut batch, DROP_PAUSE);
                }
                let mut out = json!({ "t": kind, "x": x, "y": y, "m": modifiers });
                if let Some(pressure) = pressure {
                    pressed(&mut out, pressure);
                }
                if kind != "move" {
                    out["b"] = json!(button(&event["button"]).map_err(|message| fail(&message))?);
                    (held, dragged) = (kind == "down", false);
                }
                pen = if held { pressure } else { None };
                batch.push(out);
            }
            "move_by" => {
                if window.is_some() {
                    return Err(fail("move_by takes no window_id: it is relative to where the pointer is"));
                }
                let whole = |key: &str| {
                    event[key]
                        .as_i64()
                        .filter(|value| value.abs() <= LONGEST_MOVE_BY)
                        .ok_or_else(|| fail("move_by needs x and y in whole pixels, at most 100000 each"))
                };
                let (x, y) = (whole("x")?, whole("y")?);
                let steps = ((x.abs().max(y.abs()) + BY_STEP - 1) / BY_STEP).max(1);
                for step in 1..=steps {
                    // The steps add up to exactly x and y.
                    let part = |total: i64| total * step / steps - total * (step - 1) / steps;
                    batch.push(json!({ "t": "by", "dx": part(x), "dy": part(y), "m": modifiers }));
                    pieces.push(Piece::Events(std::mem::take(&mut batch)));
                    pieces.push(Piece::Wait(BY_PACE));
                }
            }
            "pinch" | "rotate" => {
                let (x, y) = position()?;
                let (key, largest) = match kind {
                    "pinch" => ("amount", LARGEST_PINCH),
                    _ => ("degrees", LARGEST_ROTATION),
                };
                let total = event[key]
                    .as_f64()
                    .filter(|total| *total != 0.0)
                    .ok_or_else(|| fail(&format!("{kind} needs {key}")))?;
                if total.abs() > largest {
                    return Err(fail(&format!("{key} is at most {largest}")));
                }
                let kind = if kind == "pinch" { "magnify" } else { "rotate" };
                let step = |value: f64, phase: &str| json!({ "t": kind, "x": x, "y": y, key: value, "phase": phase, "m": modifiers });
                batch.push(step(0.0, "began"));
                for _ in 0..SWIPE_STEPS {
                    batch.push(step(total / SWIPE_STEPS as f64, "changed"));
                }
                batch.push(step(0.0, "ended"));
            }
            "scroll" => {
                let (x, y) = position()?;
                let delta = |key: &str| -> Result<f64, String> {
                    let value = event[key].as_f64().unwrap_or(0.0);
                    if value.abs() > LONGEST_SWIPE {
                        return Err(fail(&format!("{key} is at most {LONGEST_SWIPE} pixels")));
                    }
                    Ok(value)
                };
                let (dx, dy) = (delta("dx")?, delta("dy")?);
                if dx == 0.0 && dy == 0.0 {
                    return Err(fail("scroll needs dx or dy"));
                }
                let step = |dx: f64, dy: f64, phase: &str| {
                    json!({
                        "t": "scroll", "x": x, "y": y, "dx": dx, "dy": dy, "phase": phase,
                        "momentum": "none", "precise": true, "m": modifiers,
                    })
                };
                batch.push(step(0.0, 0.0, "began"));
                let parts = SWIPE_STEPS as f64;
                for _ in 0..SWIPE_STEPS {
                    batch.push(step(dx / parts, dy / parts, "changed"));
                }
                batch.push(step(0.0, 0.0, "ended"));
            }
            "key_down" | "key_up" => {
                let key = event["key"]
                    .as_str()
                    .filter(|key| !key.is_empty())
                    .ok_or_else(|| fail("needs key"))?;
                batch.push(json!({
                    "t": "key", "key": key, "down": kind == "key_down", "repeat": false, "m": modifiers,
                }));
                // An application that reads the keyboard between events
                // misses a key that is down and up at once.
                pieces.push(Piece::Events(std::mem::take(&mut batch)));
                pieces.push(Piece::Wait(KEY_GAP));
            }
            "wait" => {
                let wait = Duration::from_millis(
                    event["ms"].as_u64().ok_or_else(|| fail("wait needs ms"))?,
                );
                if wait > LONGEST_WAIT {
                    return Err(fail("a wait is at most 3000 ms"));
                }
                waited += wait;
                if waited > ALL_WAITS {
                    return Err(fail("the waits of one call are at most 10000 ms together"));
                }
                if !batch.is_empty() {
                    pieces.push(Piece::Events(std::mem::take(&mut batch)));
                }
                pieces.push(Piece::Wait(wait));
            }
            other => return Err(fail(&format!("unknown do {other:?}"))),
        }
        if batch.len() + SWIPE_STEPS + 2 > BATCH {
            pieces.push(Piece::Events(std::mem::take(&mut batch)));
        }
    }
    if !batch.is_empty() {
        pieces.push(Piece::Events(batch));
    }
    let (mut parts, mut takes) = (0, Duration::ZERO);
    for piece in &pieces {
        match piece {
            Piece::Events(events) => parts += events.len(),
            Piece::Wait(wait) => (parts, takes) = (parts + 1, takes + *wait),
        }
    }
    if takes > LONGEST || parts > MOST_PARTS {
        return Err(format!(
            "this gesture would take {} seconds; one may take 60. Send the rest in a second gesture, which presses again.",
            takes.as_secs()
        ));
    }
    Ok(pieces)
}

/// The pieces as the events of one request of the helper's stream.
pub fn paced(pieces: Vec<Piece>) -> Vec<Value> {
    let parts = pieces.into_iter().flat_map(|piece| match piece {
        Piece::Events(events) => events,
        Piece::Wait(wait) => vec![json!({ "t": "wait", "ms": wait.as_millis() as u64 })],
    });
    parts.collect()
}

fn plain_modifier(name: &Value, allow_fn: bool) -> Result<&'static str, String> {
    let plain = match name.as_str().map(str::to_ascii_lowercase).as_deref() {
        Some("cmd" | "command") => "cmd",
        Some("shift") => "shift",
        Some("option" | "alt" | "opt") => "option",
        Some("ctrl" | "control") => "ctrl",
        Some("fn") if allow_fn => "fn",
        _ => {
            let extra = if allow_fn { " or fn" } else { "" };
            return Err(format!("unknown modifier {name}; use cmd, shift, option, ctrl{extra}"));
        }
    };
    Ok(plain)
}

pub(crate) fn modifiers(value: &Value) -> Result<Vec<&'static str>, String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|name| {
            Ok(match plain_modifier(name, true)? {
                "cmd" => "command",
                "ctrl" => "control",
                "fn" => "function",
                other => other,
            })
        })
        .collect()
}

/// Validate modifier aliases before delivery and use the driver's spellings
/// for click, drag, and press_key. Gesture events are translated by `plan_in`.
pub fn action_modifiers(tool: &str, arguments: &mut Map<String, Value>) -> Result<(), String> {
    let field = match tool {
        "click" | "drag" => "modifier",
        "press_key" => "modifiers",
        "gesture" => {
            if let Some(events) = arguments.get("events").and_then(Value::as_array) {
                for (index, event) in events.iter().enumerate() {
                    modifiers(&event["modifiers"])
                        .map_err(|error| format!("event {}: {error}", index + 1))?;
                }
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if let Some(value) = arguments.get_mut(field) {
        let names = value.as_array_mut()
            .ok_or_else(|| format!("{field} must be an array of strings"))?;
        for name in names {
            *name = Value::from(plain_modifier(name, tool == "press_key")?);
        }
    }
    Ok(())
}

/// Where the left button goes down before a move, in the call's window.
pub fn drags_from(events: &Value) -> Vec<(f64, f64)> {
    let (mut at, mut pressed, mut starts) = (None, None, Vec::new());
    for event in events.as_array().into_iter().flatten() {
        // The x and y of `move_by` are a distance.
        let position = (event["do"] != "move_by").then_some(event);
        if let (Some(x), Some(y)) = (position.and_then(|e| e["x"].as_f64()), position.and_then(|e| e["y"].as_f64())) {
            at = event["window_id"].is_null().then_some((x, y));
        }
        match event["do"].as_str() {
            Some("down") if event["button"].as_str().is_none_or(|button| button == "left") => pressed = at,
            Some("move" | "move_by") => starts.extend(pressed.take()),
            Some("up") => pressed = None,
            _ => {}
        }
    }
    starts
}

/// The windows the events name, each once, in order.
pub fn windows(events: &Value) -> Vec<i64> {
    let mut windows = Vec::new();
    for id in events
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|event| event["window_id"].as_i64())
    {
        if !windows.contains(&id) {
            windows.push(id);
        }
    }
    windows
}

/// How an event says the pen is held, as the stream takes it.
fn pen_hold(event: &Value) -> Result<Map<String, Value>, String> {
    let mut hold = Map::new();
    if let Some(tilt) = event["tilt"].as_array() {
        let within = |value: &Value| value.as_f64().is_some_and(|part| part.abs() <= 1.0);
        if tilt.len() != 2 || !tilt.iter().all(within) {
            return Err("tilt is [x, y], each from -1 to 1".into());
        }
        hold.insert("lean".into(), event["tilt"].clone());
    }
    if let Some(turn) = event["rotation"].as_f64() {
        if !(0.0..=360.0).contains(&turn) {
            return Err("rotation must be from 0 to 360".into());
        }
        hold.insert("turn".into(), json!(turn));
    }
    if event["eraser"] == true {
        hold.insert("eraser".into(), json!(true));
    }
    Ok(hold)
}

fn button(value: &Value) -> Result<&'static str, String> {
    match value.as_str() {
        None | Some("left") => Ok("left"),
        Some("right") => Ok("right"),
        Some("middle") => Ok("middle"),
        Some("back") => Ok("back"),
        Some("forward") => Ok("forward"),
        Some(other) => Err(format!("unknown button {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (400.0, 200.0);

    #[test]
    fn a_pen_is_held_the_same_way_until_it_lifts() {
        let events = json!([
            { "do": "down", "x": 10, "y": 10, "tilt": [0.5, -0.2], "eraser": true },
            { "do": "move", "x": 50, "y": 10, "rotation": 90, "pressure": 0.4 },
            { "do": "up" },
            { "do": "down", "x": 10, "y": 50, "button": "back" },
        ]);
        let sent = paced(plan(&events, SIZE).unwrap());
        let sent: Vec<_> = sent.iter().filter(|event| event["t"] != "wait").collect();
        let (first, last) = (sent[0], sent[sent.len() - 2]);
        assert_eq!((&first["p"], &first["lean"], &first["turn"]), (&json!(1.0), &json!([0.5, -0.2]), &Value::Null));
        assert_eq!((&last["t"], &last["lean"], &last["turn"]), (&json!("up"), &json!([0.5, -0.2]), &json!(90.0)));
        assert!(sent[..sent.len() - 1].iter().all(|event| event["eraser"] == true));
        // The next press is a mouse's again.
        let after = sent[sent.len() - 1];
        assert_eq!((&after["p"], &after["eraser"], &after["b"]), (&Value::Null, &Value::Null, &json!("back")));
        for wrong in [json!({ "tilt": [2, 0] }), json!({ "rotation": 400 })] {
            let mut event = wrong;
            (event["do"], event["x"], event["y"]) = (json!("down"), json!(1), json!(1));
            assert!(plan(&json!([event]), SIZE).is_err());
        }
    }

    #[test]
    fn a_key_stays_down_for_a_moment() {
        let events = json!([{ "do": "key_down", "key": "o" }, { "do": "key_up", "key": "o" }]);
        let sent = paced(plan(&events, SIZE).unwrap());
        let kinds: Vec<_> = sent.iter().map(|event| (&event["t"], &event["down"])).collect();
        let (key, wait) = (json!("key"), json!("wait"));
        assert_eq!(
            kinds,
            [
                (&key, &json!(true)),
                (&wait, &Value::Null),
                (&key, &json!(false)),
                (&wait, &Value::Null)
            ]
        );
    }

    #[test]
    fn modifier_aliases_reach_the_gesture_stream() {
        let pieces = plan(
            &json!([
                { "do": "move", "x": 5, "y": 5, "modifiers": ["Alt"] },
                { "do": "key_down", "key": "KP_5", "modifiers": ["Command", "Fn", "Control", "OPT"] },
            ]),
            SIZE,
        )
        .unwrap();
        let (events, _) = flat(&pieces);
        assert_eq!(events[0]["m"], json!(["option"]));
        assert_eq!(events[1]["key"], "KP_5");
        assert_eq!(events[1]["m"], json!(["command", "function", "control", "option"]));
    }

    #[test]
    fn action_modifiers_keep_driver_spellings_and_refuse_unknown_names() {
        let normalize = |tool, args: &mut Value| action_modifiers(tool, args.as_object_mut().unwrap());
        let mut press = json!({ "key": "a", "modifiers": ["Command", "Fn"] });
        normalize("press_key", &mut press).unwrap();
        assert_eq!(press, json!({ "key": "a", "modifiers": ["cmd", "fn"] }));
        let mut click = json!({ "modifier": ["Control", "Alt"] });
        normalize("click", &mut click).unwrap();
        assert_eq!(click["modifier"], json!(["ctrl", "option"]));
        for invalid in [json!(["Hyper"]), json!(["fn"]), json!("alt"), json!([2])] {
            assert!(normalize("drag", &mut json!({ "modifier": invalid })).is_err());
        }
    }

    #[test]
    fn a_relative_move_is_paced_in_small_steps_and_names_no_position() {
        let events = json!([
            { "do": "move_by", "x": 300, "y": -40 },
            { "do": "move_by", "x": -1, "y": 0 },
        ]);
        let pieces = plan(&events, SIZE).unwrap();
        let (sent, waited) = flat(&pieces);
        let sum = |key: &str, events: &[Value]| events.iter().map(|event| event[key].as_i64().unwrap()).sum::<i64>();
        assert_eq!(sent.len(), 4);
        assert_eq!((sum("dx", &sent[..3]), sum("dy", &sent[..3])), (300, -40));
        assert!(sent.iter().all(|event| event["t"] == "by" && event.get("x").is_none()));
        assert!(sent.iter().all(|event| event["dx"].as_i64().unwrap().abs() <= 100));
        assert_eq!(waited, BY_PACE * 4);
        // A distance is no position: a later event still needs one.
        let error = plan(&json!([{ "do": "move_by", "x": 5, "y": 5 }, { "do": "down" }]), SIZE).unwrap_err();
        assert!(error.contains("needs x and y"), "{error}");
        for refused in [
            json!({ "do": "move_by", "x": 0.5, "y": 1 }),
            json!({ "do": "move_by", "x": 5 }),
            json!({ "do": "move_by", "x": 100_001, "y": 0 }),
            json!({ "do": "move_by", "x": 1, "y": 1, "window_id": 7 }),
        ] {
            assert!(plan(&json!([refused]), SIZE).is_err(), "{refused}");
        }
        assert_eq!(drags_from(&json!([{ "do": "down", "x": 2, "y": 9 }, { "do": "move_by", "x": 5, "y": 5 }])), [(2.0, 9.0)]);
    }

    #[test]
    fn a_drag_starts_where_the_button_went_down() {
        let starts = |events: Value| drags_from(&events);
        assert_eq!(
            starts(json!([
                { "do": "move", "x": 2, "y": 9 }, { "do": "down" },
                { "do": "move", "x": 50, "y": 9 }, { "do": "move", "x": 60, "y": 9 }, { "do": "up" },
            ])),
            [(2.0, 9.0)]
        );
        // A press without a move, and another button, drag nothing.
        assert_eq!(starts(json!([{ "do": "down", "x": 2, "y": 9 }, { "do": "up" }, { "do": "move", "x": 5, "y": 5 }])), []);
        assert_eq!(starts(json!([{ "do": "down", "x": 2, "y": 9, "button": "middle" }, { "do": "move", "x": 5, "y": 5 }])), []);
    }

    #[test]
    fn a_held_drag_keeps_its_position_and_splits_at_waits() {
        let pieces = plan(
            &json!([
                { "do": "move", "x": 100, "y": 50 },
                { "do": "down", "button": "middle", "modifiers": ["shift"] },
                { "do": "wait", "ms": 200 },
                { "do": "move", "x": 300, "y": 150 },
                { "do": "up", "button": "middle" },
            ]),
            SIZE,
        )
        .unwrap();
        let Piece::Events(first) = &pieces[0] else {
            panic!("{pieces:?}")
        };
        assert_eq!(
            first[0],
            json!({ "t": "move", "x": 0.25, "y": 0.25, "m": [] })
        );
        assert_eq!(
            first[1],
            json!({ "t": "down", "x": 0.25, "y": 0.25, "b": "middle", "m": ["shift"] })
        );
        assert_eq!(pieces[1], Piece::Wait(Duration::from_millis(200)));
        let (events, _) = flat(&pieces);
        let up = events.last().unwrap();
        assert_eq!(
            (&up["t"], &up["x"], &up["b"]),
            (&json!("up"), &json!(0.75), &json!("middle"))
        );
    }

    #[test]
    fn a_pen_stroke_carries_pressure_that_changes_smoothly_until_it_lifts() {
        let pieces = plan(
            &json!([
                { "do": "down", "x": 100, "y": 100, "pressure": 0.2 },
                { "do": "move", "x": 300, "y": 100, "pressure": 1.0 },
                { "do": "move", "x": 300, "y": 150 },
                { "do": "up" },
                { "do": "move", "x": 0, "y": 0 },
            ]),
            SIZE,
        )
        .unwrap();
        let (events, _) = flat(&pieces);
        let pressures: Vec<Option<f64>> = events.iter().map(|event| event["p"].as_f64()).collect();
        assert_eq!(pressures[0], Some(0.2));
        let steps = (200.0 / HELD_MOVE).ceil() as usize;
        let rising = &pressures[1..steps];
        assert!(
            rising.windows(2).all(|pair| pair[0] < pair[1]),
            "{rising:?}"
        );
        assert_eq!(pressures[steps], Some(1.0));
        // The second move gives none and keeps 1.0; the up and the hover after it.
        let up = events.iter().position(|event| event["t"] == "up").unwrap();
        assert!(pressures[steps..=up].iter().all(|p| *p == Some(1.0)));
        assert_eq!(pressures.last().unwrap(), &None);
    }

    #[test]
    fn pressure_outside_zero_to_one_is_refused() {
        let error = plan(
            &json!([{ "do": "down", "x": 1, "y": 1, "pressure": 1.5 }]),
            SIZE,
        )
        .unwrap_err();
        assert!(error.contains("pressure"), "{error}");
    }

    /// The events in order, and all waits together.
    fn flat(pieces: &[Piece]) -> (Vec<Value>, Duration) {
        let mut events = Vec::new();
        let mut waited = Duration::ZERO;
        for piece in pieces {
            match piece {
                Piece::Events(batch) => events.extend(batch.iter().cloned()),
                Piece::Wait(wait) => waited += *wait,
            }
        }
        (events, waited)
    }

    #[test]
    fn a_swipe_has_its_phases_and_moves_the_whole_distance() {
        let pieces = plan(
            &json!([{ "do": "scroll", "x": 200, "y": 100, "dy": 80, "modifiers": ["ctrl"] }]),
            SIZE,
        )
        .unwrap();
        let Piece::Events(events) = &pieces[0] else {
            panic!("{pieces:?}")
        };
        assert_eq!(events.len(), SWIPE_STEPS + 2);
        assert_eq!(events[0]["phase"], "began");
        assert_eq!(events[SWIPE_STEPS + 1]["phase"], "ended");
        let moved: f64 = events
            .iter()
            .map(|event| event["dy"].as_f64().unwrap())
            .sum();
        assert!((moved - 80.0).abs() < 1e-9);
        assert_eq!(events[1]["m"], json!(["control"]));
        assert_eq!(events[1]["precise"], true);
    }

    #[test]
    fn held_keys_and_long_lists_fit_the_stream() {
        let mut events = vec![json!({ "do": "key_down", "key": "shift" })];
        for _ in 0..20 {
            events.push(json!({ "do": "scroll", "x": 10, "y": 10, "dx": 5 }));
        }
        events.push(json!({ "do": "key_up", "key": "shift" }));
        let pieces = plan(&Value::Array(events), SIZE).unwrap();
        let mut count = 0;
        for piece in &pieces {
            match piece {
                Piece::Events(batch) => {
                    assert!(batch.len() <= BATCH);
                    count += batch.len();
                }
                // Only a key event is followed by a wait here.
                wait => assert_eq!(*wait, Piece::Wait(KEY_GAP)),
            }
        }
        assert_eq!(count, 2 + 20 * (SWIPE_STEPS + 2));
    }

    #[test]
    fn a_pinch_and_a_rotation_have_their_phases_and_whole_amount() {
        let pieces = plan(
            &json!([
                { "do": "pinch", "x": 200, "y": 100, "amount": 0.8 },
                { "do": "rotate", "degrees": -40 },
            ]),
            SIZE,
        )
        .unwrap();
        let [Piece::Events(events)] = &pieces[..] else {
            panic!("{pieces:?}")
        };
        assert_eq!(events.len(), 2 * (SWIPE_STEPS + 2));
        assert_eq!(
            events[0],
            json!({ "t": "magnify", "x": 0.5, "y": 0.5, "amount": 0.0, "phase": "began", "m": [] })
        );
        let total = |kind: &str, field: &str| -> f64 {
            events
                .iter()
                .filter(|event| event["t"] == kind)
                .map(|event| event[field].as_f64().unwrap())
                .sum()
        };
        assert!((total("magnify", "amount") - 0.8).abs() < 1e-9);
        assert!((total("rotate", "degrees") + 40.0).abs() < 1e-9);
        assert_eq!(events.last().unwrap()["phase"], "ended");
    }

    #[test]
    fn a_drag_moves_in_steps_and_pauses_before_it_lets_go() {
        let pieces = plan(
            &json!([
                { "do": "down", "x": 0, "y": 0 },
                { "do": "move", "x": 128, "y": 0 },
                { "do": "up" },
            ]),
            SIZE,
        )
        .unwrap();
        let (events, waited) = flat(&pieces);
        let kinds: Vec<_> = events
            .iter()
            .map(|event| event["t"].as_str().unwrap())
            .collect();
        assert_eq!(kinds.len(), 1 + 8 + HOVER_MOVES + 1);
        assert_eq!((kinds[0], kinds[kinds.len() - 1]), ("down", "up"));
        assert!(kinds[1..kinds.len() - 1].iter().all(|kind| *kind == "move"));
        assert_eq!(events[4]["x"], 0.16);
        // Held, paced, hovered over the target, then let go after a pause.
        let steps = (7 + HOVER_MOVES) as u32;
        assert_eq!(waited, DRAG_HOLD + DRAG_STEP * steps + DROP_PAUSE);
        assert_eq!(pieces[1], Piece::Wait(DRAG_HOLD));
        assert_eq!(pieces[pieces.len() - 2], Piece::Wait(DROP_PAUSE));
        // A click does not pause.
        let click = plan(
            &json!([{ "do": "down", "x": 5, "y": 5 }, { "do": "up" }]),
            SIZE,
        )
        .unwrap();
        assert_eq!(click.len(), 1);
    }

    #[test]
    fn a_held_move_is_paced_by_its_distance_and_never_jumps() {
        // A curve of 40 points, then a line across the picture.
        let mut events = vec![json!({ "do": "down", "x": 0, "y": 100 })];
        for n in 1..=40 {
            events.push(json!({ "do": "move", "x": n * 9, "y": 100 + n % 2 }));
        }
        events.push(json!({ "do": "move", "x": 0, "y": 0 }));
        events.push(json!({ "do": "up" }));
        let (sent, waited) = flat(&plan(&Value::Array(events), SIZE).unwrap());
        let across = (360.0_f64.hypot(100.0) / HELD_MOVE).ceil() as usize;
        let moves = 40 + across;
        assert_eq!(sent.len(), 1 + moves + HOVER_MOVES + 1);
        let steps = (moves - 1 + HOVER_MOVES) as u32;
        assert_eq!(waited, DRAG_HOLD + DRAG_STEP * steps + DROP_PAUSE);
        for pair in sent.windows(2) {
            let side = |event: &Value, key: &str| event[key].as_f64().unwrap();
            let far = ((side(&pair[1], "x") - side(&pair[0], "x")) * SIZE.0)
                .hypot((side(&pair[1], "y") - side(&pair[0], "y")) * SIZE.1);
            assert!(far <= HELD_MOVE + 1e-6, "{far}");
        }
    }

    #[test]
    fn a_long_drawing_keeps_its_button_down_in_one_gesture() {
        let mut events = vec![json!({ "do": "down", "x": 10, "y": 10 })];
        events.extend((0..300).map(|n| json!({ "do": "move", "x": 10 + n, "y": 10 + n / 3 })));
        events.push(json!({ "do": "up" }));
        let (sent, _) = flat(&plan(&Value::Array(events), SIZE).unwrap());
        let held = |kind: &str| sent.iter().filter(|event| event["t"] == kind).count();
        assert_eq!((held("down"), held("up"), held("move")), (1, 1, 300 + HOVER_MOVES));
    }

    #[test]
    fn a_plan_is_one_request_in_the_order_of_its_pieces() {
        let pieces = plan(
            &json!([
                { "do": "down", "x": 4, "y": 4 },
                { "do": "wait", "ms": 500 },
                { "do": "up" },
            ]),
            SIZE,
        );
        let sent = paced(pieces.unwrap());
        let kinds: Vec<_> = sent.iter().map(|event| event["t"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["down", "wait", "up"]);
        assert_eq!(sent[1]["ms"], 500);
    }

    #[test]
    fn a_gesture_that_would_take_minutes_is_refused_before_it_starts() {
        let mut events = vec![json!({ "do": "down", "x": 0, "y": 0 })];
        for n in 0..60 {
            events.push(json!({ "do": "move", "x": if n % 2 == 0 { 9999 } else { 0 }, "y": 0 }));
        }
        let error = plan(&Value::Array(events), (10_000.0, 100.0)).unwrap_err();
        assert!(error.contains("one may take 60"), "{error}");
    }

    #[test]
    fn a_position_in_another_window_is_placed_by_the_caller() {
        let mut seen = Vec::new();
        let pieces = plan_in(
            &json!([{ "do": "move", "x": 10, "y": 20, "window_id": 81 }]),
            SIZE,
            &mut |window, x, y| {
                seen.push((window, x, y));
                Ok((0.75, 0.5))
            },
        )
        .unwrap();
        assert_eq!(seen, [(Some(81), 10.0, 20.0)]);
        assert_eq!(
            pieces,
            [Piece::Events(vec![
                json!({ "t": "move", "x": 0.75, "y": 0.5, "m": [] })
            ])]
        );
        assert!(
            plan(
                &json!([{ "do": "move", "x": 1, "y": 1, "window_id": 81 }]),
                SIZE
            )
            .unwrap_err()
            .contains("another window")
        );
    }

    #[test]
    fn mistakes_are_named_by_their_event() {
        let error = |events: Value| plan(&events, SIZE).unwrap_err();
        assert!(error(json!([])).contains("1 or more"));
        assert!(error(json!([{ "do": "down" }])).starts_with("event 1: needs x and y"));
        assert!(error(json!([{ "do": "move", "x": 500, "y": 5 }])).contains("inside"));
        assert!(error(json!([{ "do": "move", "x": 5 }])).contains("both x and y"));
        assert!(error(json!([{ "do": "wait", "ms": 4000 }])).contains("3000"));
        assert!(error(json!([{ "do": "tap" }])).contains("unknown do"));
        assert!(error(json!([{ "do": "scroll", "x": 1, "y": 1 }])).contains("dx or dy"));
        assert!(
            error(json!([{ "do": "key_down", "key": "a", "modifiers": ["hyper"] }]))
                .contains("unknown modifier")
        );
        let waits: Vec<Value> = (0..4)
            .map(|_| json!({ "do": "wait", "ms": 3000 }))
            .collect();
        assert!(error(Value::Array(waits)).starts_with("event 4:"));
    }
}
