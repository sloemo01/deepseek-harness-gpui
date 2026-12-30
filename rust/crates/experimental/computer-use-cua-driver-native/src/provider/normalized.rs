//! `normalized: true`: positions given as 0 to 999 thousandths of a window,
//! turned into pixels of its latest picture before anything reads them.

use super::*;

const PAIRS: [(&str, &str); 3] = [("x", "y"), ("from_x", "from_y"), ("to_x", "to_y")];

/// Rewrite the positions of a call of `tool`, also of its steps. `picture`
/// gives the size of a window's latest picture.
pub(super) fn to_pixels(
    tool: &str,
    arguments: &mut Value,
    picture: &dyn Fn(i64) -> Option<(f64, f64)>,
) -> Result<(), String> {
    let window = arguments["window_id"].as_i64();
    if tool != STEPS {
        return one(tool, arguments, window, picture);
    }
    let steps = arguments.get_mut("steps").and_then(Value::as_array_mut);
    for (index, step) in steps.into_iter().flatten().enumerate() {
        let tool = step["tool"].as_str().unwrap_or_default().to_owned();
        if let Some(arguments) = step.get_mut("args") {
            one(&tool, arguments, window, picture)
                .map_err(|error| format!("step {}: {error}", index + 1))?;
        }
    }
    Ok(())
}

fn one(
    tool: &str,
    arguments: &mut Value,
    window: Option<i64>,
    picture: &dyn Fn(i64) -> Option<(f64, f64)>,
) -> Result<(), String> {
    // Removed either way: the driver takes no such argument.
    let asked = arguments
        .as_object_mut()
        .and_then(|arguments| arguments.remove("normalized"));
    if asked != Some(Value::Bool(true)) {
        return Ok(());
    }
    let window = arguments["window_id"].as_i64().or(window);
    if tool != GESTURE {
        return place(arguments, window, picture);
    }
    let events = arguments.get_mut("events").and_then(Value::as_array_mut);
    for event in events.into_iter().flatten() {
        // The x and y of `move_by` are a distance.
        if event["do"] != "move_by" {
            let window = event["window_id"].as_i64().or(window);
            place(event, window, picture)?;
        }
    }
    Ok(())
}

fn place(
    fields: &mut Value,
    window: Option<i64>,
    picture: &dyn Fn(i64) -> Option<(f64, f64)>,
) -> Result<(), String> {
    for (x, y) in PAIRS {
        for (key, horizontal) in [(x, true), (y, false)] {
            let Some(share) = fields[key].as_f64() else {
                continue;
            };
            if !(0.0..1000.0).contains(&share) {
                return Err(format!("with normalized, {key} is from 0 to 999"));
            }
            let size = window.and_then(picture).ok_or(
                "with normalized, give window_id and read that window with get_window_state first",
            )?;
            fields[key] = json!(share * if horizontal { size.0 } else { size.1 } / 1000.0);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(tool: &str, mut arguments: Value) -> Result<Value, String> {
        let picture = |window: i64| (window == 7).then_some((800.0, 400.0));
        to_pixels(tool, &mut arguments, &picture).map(|()| arguments)
    }

    #[test]
    fn thousandths_become_pixels_of_the_window_s_picture() {
        let click = run(
            "click",
            json!({ "window_id": 7, "x": 500, "y": 250, "normalized": true }),
        )
        .unwrap();
        assert_eq!(click, json!({ "window_id": 7, "x": 400.0, "y": 100.0 }));
        let drag = run(
            "drag",
            json!({ "window_id": 7, "from_x": 0, "from_y": 0, "to_x": 999, "to_y": 999, "normalized": true }),
        );
        assert_eq!(drag.unwrap()["to_x"], 799.2);
        let pixels = run(
            "click",
            json!({ "window_id": 7, "x": 500, "y": 250, "normalized": false }),
        );
        assert_eq!(
            pixels.unwrap(),
            json!({ "window_id": 7, "x": 500, "y": 250 })
        );
        let gesture = run(
            GESTURE,
            json!({ "window_id": 7, "normalized": true, "events": [
            { "do": "move", "x": 500, "y": 500 }, { "do": "move_by", "x": 500, "y": 0 },
        ] }),
        );
        let events = gesture.unwrap()["events"].clone();
        assert_eq!(
            (&events[0]["x"], &events[1]["x"]),
            (&json!(400.0), &json!(500))
        );
        let steps = run(
            STEPS,
            json!({ "window_id": 7, "steps": [
            { "tool": "click", "args": { "x": 100, "y": 100, "normalized": true } },
        ] }),
        );
        assert_eq!(
            steps.unwrap()["steps"][0]["args"],
            json!({ "x": 80.0, "y": 40.0 })
        );
        assert!(
            run(
                "click",
                json!({ "window_id": 7, "x": 1000, "y": 0, "normalized": true })
            )
            .is_err()
        );
        assert!(
            run(
                "click",
                json!({ "window_id": 8, "x": 1, "y": 1, "normalized": true })
            )
            .is_err()
        );
        assert!(
            run(
                "click",
                json!({ "element_token": "a:1", "normalized": true })
            )
            .is_ok()
        );
    }
}
