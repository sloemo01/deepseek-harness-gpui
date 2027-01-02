//! The `draw` tool: many strokes in one call, each a smooth curve with the
//! pressure, tilt and pace of a hand, in the picture's pixels or in the
//! units of a canvas. It goes through the helper's input stream, as
//! `gesture` does, in several requests that end between two strokes.

pub mod canvas;
pub mod closeup;
mod hand;
mod path;

use std::time::Duration;

use dsh_prelude::serde_json::{Value, json};

use self::canvas::Canvas;
use self::hand::{STEP, Speed};
pub use self::path::Point;
use crate::gestures;

/// The longest one call may draw.
const LONGEST: Duration = Duration::from_secs(120);
/// The longest one request of the helper's stream, and its most parts.
const LONGEST_REQUEST: Duration = Duration::from_secs(40);
const MOST_PARTS: usize = 7500;
/// Most items of one call.
const MOST_STROKES: usize = 400;
/// Between two strokes, and how long a dab rests.
const LIFTED: Duration = Duration::from_millis(16);
const DAB: Duration = Duration::from_millis(24);
/// How long a click holds, and what an application gets to act on a click
/// or a key before the stroke.
const CLICK: Duration = Duration::from_millis(40);
const SETTLE: Duration = Duration::from_millis(60);
const KEY_GAP: Duration = Duration::from_millis(12);
/// The longest `wait` of one item.
const LONGEST_WAIT: u64 = 3000;
/// Fewest corners of a closed shape, and the most.
const CORNERS: std::ops::RangeInclusive<usize> = 3..=200;
/// How near to each other two clicks can be taken for a double click, in
/// pixels of the picture.
const DOUBLE: f64 = 8.0;

/// One stroke as it was sent, in pixels of the picture.
#[derive(Debug, PartialEq)]
pub struct Mark {
    /// The item it belongs to, counted from 1.
    pub item: usize,
    pub points: Vec<Point>,
}

/// What `draw` sends.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Requests of the stream. The first of a drawing holds one stroke when
    /// more follow, so that its mark can be looked at before the rest is sent.
    pub requests: Vec<Vec<Value>>,
    pub marks: Vec<Mark>,
    /// How many parts, without the waits, are sent once each mark has ended.
    pub ends: Vec<usize>,
    /// Each item, counted from 0, and how many parts are sent before it.
    pub starts: Vec<(usize, usize)>,
    pub takes: Duration,
}

/// Plan the agent's `strokes` in a window whose picture is `size` wide and
/// high, with positions in the units of `canvas`, or in pixels of the
/// picture without one. The first `done` strokes were drawn before.
///
/// # Errors
/// An item that cannot be read or leaves the picture, named by its number,
/// or strokes that take too long.
pub fn plan(
    strokes: &Value,
    done: usize,
    size: (f64, f64),
    canvas: Option<&Canvas>,
) -> Result<Plan, String> {
    let items = strokes
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or("strokes must list 1 or more strokes")?;
    if items.len() > MOST_STROKES {
        return Err(format!(
            "one call takes at most {MOST_STROKES} strokes; send the rest in another"
        ));
    }
    let mut plan = Plan::default();
    let mut request = Request::default();
    let mut sent = 0;
    // Where the item before ended with a click.
    let mut clicked = None;
    for (index, item) in items.iter().enumerate().skip(done) {
        let mut part = Request {
            item: index + 1,
            ..Request::default()
        };
        plan.starts.push((index, sent));
        let marks = stroke(item, size, canvas, &mut clicked, &mut part)
            .map_err(|error| format!("stroke {}: {error}", index + 1))?;
        let first = done == 0 && plan.marks.is_empty() && plan.requests.is_empty();
        plan.marks.extend(marks.into_iter().map(|points| Mark {
            item: index + 1,
            points,
        }));
        plan.ends.extend(part.ends.iter().map(|end| sent + end));
        sent += part.sent;
        let full = request.parts.len() + part.parts.len() > MOST_PARTS
            || request.takes + part.takes > LONGEST_REQUEST;
        if full && !request.parts.is_empty() {
            plan.close(&mut request);
        }
        if part.parts.len() > MOST_PARTS || part.takes > LONGEST_REQUEST {
            return Err(format!("stroke {}: it is too long; split it", index + 1));
        }
        request.takes += part.takes;
        request.parts.append(&mut part.parts);
        if first && !plan.marks.is_empty() && index + 1 < items.len() {
            plan.close(&mut request);
        }
    }
    if !request.parts.is_empty() {
        plan.close(&mut request);
    }
    if plan.takes > LONGEST {
        return Err(format!(
            "these strokes take {} seconds; one call may take {}. Send the rest in another call, or use speed fast.",
            plan.takes.as_secs(),
            LONGEST.as_secs()
        ));
    }
    Ok(plan)
}

impl Plan {
    fn close(&mut self, request: &mut Request) {
        let request = std::mem::take(request);
        self.takes += request.takes;
        self.requests.push(request.parts);
    }
}

#[derive(Default)]
struct Request {
    /// The item that is planned, counted from 1.
    item: usize,
    parts: Vec<Value>,
    /// The parts that are not waits, and how many there were at the end of
    /// each stroke.
    sent: usize,
    ends: Vec<usize>,
    takes: Duration,
}

impl Request {
    /// An event of a click or key.
    fn send(&mut self, mut event: Value) {
        event["n"] = json!(self.item);
        self.sent += 1;
        self.parts.push(event);
    }

    /// An event of a stroke, which the helper may correct.
    fn draw(&mut self, mut event: Value) {
        event["line"] = json!(true);
        self.send(event);
    }

    fn wait(&mut self, time: Duration) {
        self.takes += time;
        self.parts
            .push(json!({ "t": "wait", "ms": time.as_millis() as u64 }));
    }
}

/// How the pen or mouse is held during one item.
struct Hold {
    pressure: Vec<f64>,
    tilt: Option<Point>,
    rotation: Option<f64>,
    eraser: bool,
    modifiers: Vec<&'static str>,
}

impl Hold {
    fn read(item: &Value) -> Result<Self, String> {
        let within = |value: &Value, name: &str, least: f64, most: f64| {
            let number = value
                .as_f64()
                .filter(|number| (least..=most).contains(number));
            number.ok_or_else(|| format!("{name} must be from {least} to {most}"))
        };
        let pressure = match &item["pressure"] {
            Value::Null => Vec::new(),
            Value::Array(values) if values.is_empty() => {
                return Err("pressure is an empty list".into());
            }
            Value::Array(values) => values
                .iter()
                .map(|value| within(value, "pressure", 0.0, 1.0))
                .collect::<Result<_, _>>()?,
            value => vec![within(value, "pressure", 0.0, 1.0)?],
        };
        let tilt = match &item["tilt"] {
            Value::Null => None,
            value => {
                let (x, y) = pair(value).ok_or("tilt is [x, y]")?;
                Some((
                    within(&json!(x), "tilt", -1.0, 1.0)?,
                    within(&json!(y), "tilt", -1.0, 1.0)?,
                ))
            }
        };
        let rotation = match &item["rotation"] {
            Value::Null => None,
            value => Some(within(value, "rotation", 0.0, 360.0)?),
        };
        Ok(Self {
            pressure,
            tilt,
            rotation,
            eraser: item["eraser"] == true,
            modifiers: gestures::modifiers(&item["modifiers"])?,
        })
    }

    /// Whether any of it needs a pen; a mouse has none of these.
    fn is_pen(&self) -> bool {
        !self.pressure.is_empty() || self.tilt.is_some() || self.rotation.is_some() || self.eraser
    }

    fn event(&self, kind: &str, at: Point, size: (f64, f64), pressure: f64) -> Value {
        let mut event =
            json!({ "t": kind, "x": at.0 / size.0, "y": at.1 / size.1, "m": self.modifiers });
        if kind != "move" {
            event["b"] = json!("left");
        }
        if self.is_pen() {
            event["p"] = json!(pressure);
            if let Some((x, y)) = self.tilt {
                event["lean"] = json!([x, y]);
            }
            if let Some(turn) = self.rotation {
                event["turn"] = json!(turn);
            }
            if self.eraser {
                event["eraser"] = json!(true);
            }
        }
        event
    }
}

/// Add one item: its click, keys and wait, then its strokes. `clicked` is
/// where the item before it clicked last. Returns the points of each stroke.
fn stroke(
    item: &Value,
    size: (f64, f64),
    canvas: Option<&Canvas>,
    clicked: &mut Option<Point>,
    out: &mut Request,
) -> Result<Vec<Vec<Point>>, String> {
    let given = ["path", "points", "box", "corners"]
        .iter()
        .filter(|key| !item[**key].is_null());
    if given.count() > 1 {
        return Err("give one of path, points, box or corners, not both".into());
    }
    let corners = corners(item, canvas)?;
    let lines = lines(item, canvas)?;
    let before_it = clicked.take();
    let hold = Hold::read(item)?;
    let inside = |at: Point| {
        gestures::inside(size, at.0, at.1).map(|_| ()).map_err(|_| match canvas {
            None => format!("({:.0}, {:.0}) is outside the window's picture, {:.0} by {:.0}", at.0, at.1, size.0, size.1),
            Some(canvas) => {
                let (x, y) = canvas.from_picture(at);
                format!("({x:.0}, {y:.0}) on the canvas is not in view: it lies outside the window. Zoom out or scroll there first")
            }
        })
    };
    let before = out.parts.len();
    if !item["click"].is_null() {
        let at = pair(&item["click"]).ok_or("click is [x, y] in pixels of the picture")?;
        gestures::inside(size, at.0, at.1)
            .map_err(|_| "click must be inside the window's last picture")?;
        let event = |kind: &str| {
            let mut event = json!({ "t": kind, "x": at.0 / size.0, "y": at.1 / size.1, "m": [] });
            if kind != "move" {
                event["b"] = json!("left");
            }
            event
        };
        out.send(event("move"));
        out.wait(STEP);
        out.send(event("down"));
        out.wait(CLICK);
        out.send(event("up"));
        out.wait(SETTLE);
    }
    if let Some(keys) = item["keys"].as_array().filter(|keys| !keys.is_empty()) {
        for key in keys {
            let (key, modifiers) =
                chord(key.as_str().ok_or("keys lists names such as b or cmd+z")?)?;
            for down in [true, false] {
                out.send(json!({ "t": "key", "key": key, "down": down, "repeat": false, "m": modifiers }));
                out.wait(KEY_GAP);
            }
        }
        out.wait(SETTLE);
    }
    if !item["wait"].is_null() {
        let wait = item["wait"].as_u64().filter(|wait| *wait <= LONGEST_WAIT);
        out.wait(Duration::from_millis(
            wait.ok_or("wait is at most 3000 ms")?,
        ));
    }
    if lines.is_empty() && corners.is_empty() && out.parts.len() == before {
        return Err(
            "needs path or points, a box or corners, or something to click or press".into(),
        );
    }
    if !corners.is_empty() {
        // Beginning where the shape before was closed would be a double click.
        let far = |at: &Point| before_it.is_none_or(|before| path::distance(before, *at) > DOUBLE);
        let first = corners.iter().position(far).unwrap_or(0);
        let mut round = corners;
        round.rotate_left(first);
        round.push(round[0]);
        for at in &round {
            inside(*at)?;
            for (kind, wait) in [("move", STEP), ("down", CLICK), ("up", SETTLE)] {
                out.draw(hold.event(kind, *at, size, 0.5));
                out.wait(wait);
            }
        }
        out.ends.push(out.sent);
        *clicked = round.last().copied();
        return Ok(vec![path::straight(&round)]);
    }
    let speed = match item["speed"].as_str() {
        None | Some("normal") => Speed::Normal,
        Some("slow") => Speed::Slow,
        Some("fast") => Speed::Fast,
        Some(other) => return Err(format!("unknown speed {other:?}; use slow, normal or fast")),
    };
    let mut marks = Vec::with_capacity(lines.len());
    for line in lines {
        let samples = hand::trace(&line, speed);
        for sample in &samples {
            inside(sample.at)?;
        }
        let long: f64 = line
            .windows(2)
            .map(|pair| path::distance(pair[0], pair[1]))
            .sum();
        let (first, last) = (samples[0], samples[samples.len() - 1]);
        let dab = samples.len() == 1;
        let press =
            |along: f64| hand::pressure(&hold.pressure, if dab { 0.5 } else { along }, long);
        out.draw(hold.event("move", first.at, size, 0.0));
        out.wait(STEP);
        out.draw(hold.event("down", first.at, size, press(0.0)));
        for sample in &samples[1..] {
            out.wait(STEP);
            out.draw(hold.event("move", sample.at, size, press(sample.along)));
        }
        out.wait(if dab { DAB } else { STEP });
        out.draw(hold.event("up", last.at, size, press(1.0)));
        out.ends.push(out.sent);
        out.wait(LIFTED);
        marks.push(samples.into_iter().map(|sample| sample.at).collect());
    }
    Ok(marks)
}

/// The corners of one item in pixels of the picture; none when it has no
/// `corners`.
fn corners(item: &Value, canvas: Option<&Canvas>) -> Result<Vec<Point>, String> {
    if item["corners"].is_null() {
        return Ok(Vec::new());
    }
    let corners: Option<Vec<Point>> = item["corners"]
        .as_array()
        .and_then(|corners| corners.iter().map(pair).collect());
    let mut corners = corners.ok_or("corners lists [x, y] pairs")?;
    // The first corner is clicked again without being named twice.
    if corners.len() > 1 && corners.first() == corners.last() {
        corners.pop();
    }
    if !CORNERS.contains(&corners.len()) {
        return Err(format!(
            "corners takes {} to {} of them",
            CORNERS.start(),
            CORNERS.end()
        ));
    }
    Ok(corners
        .into_iter()
        .map(|at| canvas.map_or(at, |canvas| canvas.in_picture(at)))
        .collect())
}

/// The lines of one item in pixels of the picture; none for an item that
/// only clicks or presses keys.
fn lines(item: &Value, canvas: Option<&Canvas>) -> Result<Vec<Vec<Point>>, String> {
    let unit = canvas.map_or(1.0, Canvas::unit);
    let lines = match (&item["path"], &item["points"]) {
        (Value::Null, Value::Null) if !item["box"].is_null() => {
            let [x, y, w, h] =
                closeup::area(&item["box"]).map_err(|_| "box is [x, y, width, height]")?;
            vec![vec![(x, y), (x + w, y + h)]]
        }
        (Value::Null, Value::Null) => return Ok(Vec::new()),
        (Value::String(data), Value::Null) => path::svg(data, unit)?,
        (Value::Null, Value::Array(points)) if !points.is_empty() => {
            let points: Option<Vec<Point>> = points.iter().map(pair).collect();
            vec![path::through(
                &points.ok_or("points lists [x, y] pairs")?,
                unit,
            )]
        }
        (Value::Null, _) => return Err("points lists [x, y] pairs".into()),
        (_, Value::Null) => return Err("path is SVG path data".into()),
        _ => return Err("path is SVG path data, and points lists [x, y] pairs".into()),
    };
    let Some(canvas) = canvas else {
        return Ok(lines);
    };
    Ok(lines
        .into_iter()
        .map(|line| line.into_iter().map(|at| canvas.in_picture(at)).collect())
        .collect())
}

pub(crate) fn pair(value: &Value) -> Option<Point> {
    let pair = value.as_array().filter(|pair| pair.len() == 2)?;
    Some((pair[0].as_f64()?, pair[1].as_f64()?))
}

/// A key and its modifiers from `cmd+shift+z`. A plus sign can be the key.
fn chord(name: &str) -> Result<(String, Vec<&'static str>), String> {
    let name = name.trim();
    let (held, key) = match name.strip_suffix('+') {
        Some(held) => (held.trim_end_matches('+'), "+"),
        None => name.rsplit_once('+').unwrap_or(("", name)),
    };
    if key.is_empty() {
        return Err("keys has an empty name".into());
    }
    let held: Vec<&str> = held
        .split('+')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    let mut held = gestures::modifiers(&json!(held))?;
    let key = key.trim();
    let Some(base) = unshifted(key) else {
        return Ok((key.to_owned(), held));
    };
    if !held.contains(&"shift") {
        held.push("shift");
    }
    Ok((base.to_owned(), held))
}

/// The key of a US keyboard that types `symbol` with Shift.
fn unshifted(symbol: &str) -> Option<&'static str> {
    const SHIFTED: [(&str, &str); 21] = [
        ("~", "`"),
        ("!", "1"),
        ("@", "2"),
        ("#", "3"),
        ("$", "4"),
        ("%", "5"),
        ("^", "6"),
        ("&", "7"),
        ("*", "8"),
        ("(", "9"),
        (")", "0"),
        ("_", "-"),
        ("+", "="),
        ("{", "["),
        ("}", "]"),
        ("|", "\\"),
        (":", ";"),
        ("\"", "'"),
        ("<", ","),
        (">", "."),
        ("?", "/"),
    ];
    let symbol = if symbol.eq_ignore_ascii_case("plus") {
        "+"
    } else {
        symbol
    };
    SHIFTED
        .iter()
        .find(|(shifted, _)| *shifted == symbol)
        .map(|(_, base)| *base)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (800.0, 600.0);

    fn kinds(parts: &[Value]) -> String {
        let mut kinds: Vec<&str> = parts
            .iter()
            .filter_map(|part| part["t"].as_str())
            .filter(|kind| *kind != "wait")
            .collect();
        kinds.dedup();
        kinds.join(" ")
    }

    #[test]
    fn a_path_becomes_close_points_with_the_pressure_of_a_hand() {
        let strokes = json!([{ "path": "M100 100 C200 50 300 150 400 100", "pressure": [0.2, 1, 0.1], "tilt": [0.5, -0.25], "rotation": 30 }]);
        let plan = plan(&strokes, 0, SIZE, None).unwrap();
        assert_eq!(plan.requests.len(), 1);
        let parts = &plan.requests[0];
        assert_eq!(kinds(parts), "move down move up");
        let presses: Vec<f64> = parts
            .iter()
            .skip(1)
            .filter_map(|part| part["p"].as_f64())
            .collect();
        assert_eq!((presses[0], presses[presses.len() - 1]), (0.2, 0.1));
        assert!(
            presses.iter().any(|press| *press > 0.98) && presses.len() > 30,
            "{presses:?}"
        );
        let down = parts.iter().find(|part| part["t"] == "down").unwrap();
        assert_eq!(down["lean"], json!([0.5, -0.25]));
        assert_eq!(
            (&down["turn"], &down["x"], &down["b"]),
            (&json!(30.0), &json!(0.125), &json!("left"))
        );
        let waits: u64 = parts.iter().filter_map(|part| part["ms"].as_u64()).sum();
        assert_eq!(u128::from(waits), plan.takes.as_millis());
        assert!(
            parts
                .iter()
                .filter(|part| part["t"] == "wait")
                .all(|part| part["ms"].as_u64().unwrap() <= 16)
        );
    }

    #[test]
    fn a_stroke_without_pressure_is_a_mouse_and_a_point_is_a_dab() {
        let drawn = plan(
            &json!([{ "points": [[10, 10]] }, { "path": "M20 20 L90 20 M20 40 L90 40" }]),
            0,
            SIZE,
            None,
        )
        .unwrap();
        assert!(
            drawn
                .requests
                .iter()
                .flatten()
                .all(|part| part["p"].is_null())
        );
        assert_eq!(kinds(&drawn.requests[0]), "move down up");
        assert_eq!(
            kinds(&drawn.requests[1]),
            "move down move up move down move up"
        );
        assert_eq!(
            drawn.marks.iter().map(|mark| mark.item).collect::<Vec<_>>(),
            [1, 2, 2]
        );
        let dab = plan(
            &json!([{ "points": [[10, 10]], "pressure": 0.6 }]),
            0,
            SIZE,
            None,
        )
        .unwrap();
        assert_eq!(
            dab.requests[0]
                .iter()
                .find(|part| part["t"] == "down")
                .unwrap()["p"],
            0.6
        );
    }

    #[test]
    fn positions_on_a_canvas_are_its_own_units() {
        let canvas = Canvas::read(
            &json!({ "x": 100, "y": 50, "w": 400, "h": 300, "width": 1600, "height": 1200 }),
        )
        .unwrap();
        let drawn = plan(
            &json!([{ "path": "M0 0 L1600 1200" }]),
            0,
            SIZE,
            Some(&canvas),
        )
        .unwrap();
        let points = &drawn.marks[0].points;
        assert_eq!(
            (points[0], points[points.len() - 1]),
            ((100.0, 50.0), (500.0, 350.0))
        );
        // The pace is that of the picture, not of the units.
        let same = plan(&json!([{ "path": "M100 50 L500 350" }]), 0, SIZE, None).unwrap();
        assert_eq!(same.takes, drawn.takes);
        let error = plan(&json!([{ "path": "M0 0 L4000 0" }]), 0, SIZE, Some(&canvas)).unwrap_err();
        assert!(
            error.starts_with("stroke 1: (") && error.contains("not in view"),
            "{error}"
        );
    }

    #[test]
    fn keys_and_a_click_come_before_their_stroke() {
        let strokes = json!([
            { "click": [700, 90], "keys": ["b", "]", "cmd+shift+z", "cmd++"], "wait": 200, "path": "M10 10 L60 10" },
            { "keys": ["["] },
        ]);
        let drawn = plan(&strokes, 0, SIZE, None).unwrap();
        assert_eq!(
            kinds(&drawn.requests[0]),
            "move down up key move down move up"
        );
        let keys: Vec<(&str, usize)> = drawn.requests[0]
            .iter()
            .filter(|part| part["t"] == "key" && part["down"] == true)
            .map(|part| {
                (
                    part["key"].as_str().unwrap(),
                    part["m"].as_array().unwrap().len(),
                )
            })
            .collect();
        assert_eq!(keys, [("b", 0), ("]", 0), ("z", 2), ("=", 2)]);
        assert!(drawn.requests[0].contains(&json!({ "t": "wait", "ms": 200 })));
        assert_eq!(kinds(&drawn.requests[1]), "key");
    }

    #[test]
    fn many_strokes_are_split_between_strokes_after_the_first() {
        let line = json!({ "path": "M10 10 L700 10", "speed": "slow" });
        let drawn = plan(&json!(vec![line.clone(); 60]), 0, SIZE, None).unwrap();
        assert!(drawn.requests.len() > 2, "{}", drawn.requests.len());
        assert_eq!(kinds(&drawn.requests[0]), "move down move up");
        for request in &drawn.requests {
            assert!(request.len() <= MOST_PARTS);
            let count = |kind: &str| request.iter().filter(|part| part["t"] == kind).count();
            assert_eq!(count("down"), count("up"));
        }
        let error = plan(&json!(vec![line; 100]), 0, SIZE, None).unwrap_err();
        assert!(error.contains("Send the rest in another call"), "{error}");
    }

    #[test]
    fn the_rest_of_a_drawing_is_planned_with_the_same_numbers() {
        let strokes = json!([
            { "points": [[10, 10], [60, 10]] },
            { "click": [700, 90], "keys": ["b"], "points": [[10, 30], [60, 30]] },
            { "path": "M10 50 L60 50 M10 70 L60 70" },
        ]);
        let all = plan(&strokes, 0, SIZE, None).unwrap();
        let events: Vec<&Value> = all
            .requests
            .iter()
            .flatten()
            .filter(|part| part["t"] != "wait")
            .collect();
        assert_eq!(
            all.starts.iter().map(|start| start.0).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        for (item, sent) in &all.starts {
            assert_eq!(events[*sent]["n"], json!(item + 1));
            assert!(
                events[..*sent]
                    .iter()
                    .all(|event| event["n"] != json!(item + 1))
            );
        }
        // A click and a key are not part of a stroke.
        let lines = events
            .iter()
            .filter(|event| event["n"] == 2)
            .map(|event| event["line"] == true);
        assert_eq!(
            lines.clone().take(6).collect::<Vec<_>>(),
            [false, false, false, false, false, true]
        );
        assert!(lines.skip(5).all(|line| line));
        let shifted = Canvas::read(&json!({ "x": 5, "y": 7, "w": 800, "h": 600 })).unwrap();
        let rest = plan(&strokes, 2, SIZE, Some(&shifted)).unwrap();
        assert_eq!(
            rest.marks
                .iter()
                .map(|mark| (mark.item, mark.points[0]))
                .collect::<Vec<_>>(),
            [(3, (15.0, 57.0)), (3, (15.0, 77.0))]
        );
        assert_eq!((rest.starts, rest.requests.len()), (vec![(2, 0)], 1));
        assert_eq!(
            (
                all.requests.len(),
                plan(&strokes, 1, SIZE, None).unwrap().requests.len()
            ),
            (2, 1)
        );
    }

    fn pressed(parts: &[Value]) -> Vec<Point> {
        let round = |side: f64| (side * 10.0).round() / 10.0;
        let downs = parts.iter().filter(|part| part["t"] == "down");
        downs
            .map(|part| {
                (
                    round(part["x"].as_f64().unwrap() * SIZE.0),
                    round(part["y"].as_f64().unwrap() * SIZE.1),
                )
            })
            .collect()
    }

    #[test]
    fn corners_are_clicked_one_after_another_and_close_the_shape() {
        let strokes = json!([
            { "corners": [[100, 100], [200, 100], [150, 180]] },
            { "corners": [[100, 100], [150, 180], [40, 180], [100, 100]] },
        ]);
        let drawn = plan(&strokes, 0, SIZE, None).unwrap();
        let (a, b, c, d) = (
            (100.0, 100.0),
            (200.0, 100.0),
            (150.0, 180.0),
            (40.0, 180.0),
        );
        assert_eq!(pressed(&drawn.requests[0]), [a, b, c, a]);
        // The next shape does not begin where this one was closed.
        assert_eq!(pressed(&drawn.requests[1]), [c, d, a, c]);
        assert_eq!((drawn.marks.len(), drawn.ends.len()), (2, 2));
        let along = &drawn.marks[0].points;
        assert_eq!((along[0], along[along.len() - 1]), (a, a));
        assert!(
            along
                .iter()
                .any(|at| (at.0 - 175.0).abs() < 4.0 && (at.1 - 140.0).abs() < 4.0),
            "{along:?}"
        );
    }

    #[test]
    fn a_box_is_dragged_from_corner_to_corner() {
        let canvas = Canvas::read(
            &json!({ "x": 100, "y": 50, "w": 400, "h": 300, "width": 800, "height": 600 }),
        )
        .unwrap();
        let drawn = plan(
            &json!([{ "box": [200, 100, 300, 200] }]),
            0,
            SIZE,
            Some(&canvas),
        )
        .unwrap();
        let points = &drawn.marks[0].points;
        assert_eq!(
            (points[0], points[points.len() - 1]),
            ((200.0, 100.0), (350.0, 200.0))
        );
        assert_eq!(kinds(&drawn.requests[0]), "move down move up");
    }

    #[test]
    fn a_mistake_is_named_with_its_stroke() {
        let good = json!({ "path": "M10 10 L60 10" });
        for (wrong, says) in [
            (json!({}), "needs path or points"),
            (json!({ "path": "M1 1", "points": [[1, 1]] }), "not both"),
            (json!({ "path": "oops" }), "path"),
            (json!({ "points": [[1]] }), "pairs"),
            (
                json!({ "corners": [[1, 1], [9, 9]] }),
                "corners takes 3 to 200",
            ),
            (json!({ "corners": [[1, 1], [9, 9], 4] }), "pairs"),
            (
                json!({ "corners": [[10, 10], [900, 1], [10, 90]] }),
                "outside the window's picture",
            ),
            (json!({ "box": [1, 1, 5] }), "box is"),
            (json!({ "box": [1, 1, 5, 5], "path": "M1 1" }), "not both"),
            (json!({ "path": "M900 1" }), "outside the window's picture"),
            (
                json!({ "path": "M1 1", "pressure": 2 }),
                "pressure must be from 0 to 1",
            ),
            (json!({ "path": "M1 1", "pressure": [] }), "empty"),
            (json!({ "path": "M1 1", "tilt": [2, 0] }), "tilt must be"),
            (json!({ "path": "M1 1", "speed": "warp" }), "unknown speed"),
            (
                json!({ "path": "M1 1", "keys": ["hyper+x"] }),
                "unknown modifier",
            ),
            (json!({ "wait": 9000 }), "3000"),
        ] {
            let error = plan(&json!([good, wrong]), 0, SIZE, None).unwrap_err();
            assert!(
                error.starts_with("stroke 2: ") && error.contains(says),
                "{wrong}: {error}"
            );
        }
        assert!(plan(&json!([]), 0, SIZE, None).is_err());
    }
}
