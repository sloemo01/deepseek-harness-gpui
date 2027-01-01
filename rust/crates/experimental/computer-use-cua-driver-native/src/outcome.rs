//! The first line of an action's result: what DSH saw happen, and what the
//! last picture showed where the action pointed.
//!
//! It claims only what was observed. Input that was delivered is not a
//! success, and an unchanged control list alone is not "nothing changed":
//! an application can draw what it does not list.

use std::collections::{HashMap, VecDeque};

use dsh_prelude::serde_json::Value;

use crate::catalog::STEPS;
use crate::looks;
use crate::provider::FEW_MARKS;
use crate::text_marks::Found;

/// Windows whose last picture is kept. One takes a few hundred kilobytes.
const KEPT: usize = 8;

/// A control where the last picture of a window shows it.
#[derive(Clone, Debug, PartialEq)]
struct Control {
    role: String,
    label: String,
    /// x, y, width and height in pixels of the picture.
    frame: [f64; 4],
}

/// What the agent last saw of one window.
#[derive(Default)]
struct Shown {
    picture: Vec<u8>,
    size: (f64, f64),
    controls: Vec<Control>,
    /// The last full read listed enough controls to work with.
    listed: bool,
    /// How many pictures of it the agent was shown.
    reads: u64,
    /// The text on the last one.
    words: Vec<Found>,
}

/// A chat and a window: two chats can work in one window, and neither has
/// seen the other's pictures.
type Seen = (String, i64);

/// The last picture each chat was shown of a window, and the controls on it.
#[derive(Default)]
pub struct Pictures {
    shown: HashMap<Seen, Shown>,
    /// The one seen longest ago first.
    order: VecDeque<Seen>,
}

impl Pictures {
    fn of(&self, session: &str, window: i64) -> Option<&Shown> {
        self.shown.get(&(session.to_owned(), window))
    }

    /// Note the picture of a `get_window_state` answer.
    pub fn note(&mut self, session: &str, window: i64, picture: &[u8], state: &Value) {
        let seen = (session.to_owned(), window);
        self.order.retain(|known| *known != seen);
        self.order.push_back(seen.clone());
        if self.order.len() > KEPT
            && let Some(oldest) = self.order.pop_front()
        {
            self.shown.remove(&oldest);
        }
        let shown = self.shown.entry(seen).or_default();
        shown.reads += 1;
        let same = shown.picture == picture;
        picture.clone_into(&mut shown.picture);
        let side = |key: &str| state[key].as_f64();
        if let (Some(width), Some(height)) = (side("screenshot_width"), side("screenshot_height")) {
            shown.size = (width, height);
        }
        let Some(rows) = state["elements"].as_array() else {
            // A picture without its controls: the known ones may have moved.
            if !same {
                shown.controls.clear();
            }
            return;
        };
        let controls = rows.iter().filter_map(control);
        match state["since_status"].as_str() {
            Some("no_change") => {}
            // A removed row is only counted, so the others cannot be trusted
            // to be complete.
            Some("diff") if state["diff_counts"]["removed"] == 0 => {
                for control in controls {
                    shown.controls.retain(|known| {
                        (&known.role, &known.label) != (&control.role, &control.label)
                    });
                    shown.controls.push(control);
                }
            }
            _ => {
                shown.controls = controls.collect();
                let framed = rows.iter().filter(|row| row["screenshot_frame"].is_object());
                shown.listed = framed.count() >= FEW_MARKS;
            }
        }
    }

    /// Whether `window` may draw text that its controls do not list. True
    /// until a full read says otherwise.
    pub fn draws(&self, session: &str, window: i64) -> bool {
        self.of(session, window).is_none_or(|shown| !shown.listed)
    }

    pub fn last(&self, session: &str, window: i64) -> Option<Vec<u8>> {
        Some(self.of(session, window)?.picture.clone()).filter(|picture| !picture.is_empty())
    }

    /// Note the text on the last picture of `window`. Returns the text noted
    /// before.
    pub fn words(&mut self, session: &str, window: i64, words: &[Found]) -> Vec<Found> {
        let shown = self.shown.get_mut(&(session.to_owned(), window));
        shown.map_or_else(Vec::new, |shown| std::mem::replace(&mut shown.words, words.to_vec()))
    }

    /// How many pictures of `window` the agent was shown.
    pub fn reads(&self, session: &str, window: i64) -> u64 {
        self.of(session, window).map_or(0, |shown| shown.reads)
    }

    /// What the last picture of `window` shows at a point the agent chose.
    fn under(&self, session: &str, window: i64, x: f64, y: f64) -> Option<String> {
        let shown = self.of(session, window)?;
        let (width, height) = shown.size;
        if width > 0.0 && height > 0.0 && !((0.0..width).contains(&x) && (0.0..height).contains(&y)) {
            return Some(format!(
                "({x:.0}, {y:.0}) is outside the window's last picture, {width:.0} by {height:.0}."
            ));
        }
        if shown.controls.is_empty() {
            return None;
        }
        let area = |control: &&Control| control.frame[2] * control.frame[3];
        let hit = shown
            .controls
            .iter()
            .filter(|control| {
                let [left, top, w, h] = control.frame;
                (left..left + w).contains(&x) && (top..top + h).contains(&y)
            })
            .min_by(|a, b| area(a).total_cmp(&area(b)));
        Some(match hit {
            Some(control) if control.label.is_empty() => {
                format!("({x:.0}, {y:.0}) was on an unnamed {} in the last picture.", control.role)
            }
            Some(control) => format!(
                "({x:.0}, {y:.0}) was on {} \"{}\" in the last picture.",
                control.role, control.label
            ),
            None => format!("({x:.0}, {y:.0}) was on no listed control in the last picture."),
        })
    }

    /// What the points of an action, or of a batch's steps, were on.
    pub fn aimed(&self, session: &str, tool: &str, arguments: &Value, window: Option<i64>) -> Vec<String> {
        let point = |arguments: &Value| {
            let window = arguments["window_id"].as_i64().or(window)?;
            self.under(session, window, arguments["x"].as_f64()?, arguments["y"].as_f64()?)
        };
        if tool != STEPS {
            return point(arguments).into_iter().collect();
        }
        let steps = arguments["steps"].as_array().into_iter().flatten();
        steps
            .enumerate()
            .filter_map(|(index, step)| Some(format!("Step {}: {}", index + 1, point(&step["args"])?)))
            .collect()
    }
}

/// A row that holds something: a window or an unnamed group is what is left
/// where no control is.
fn control(row: &Value) -> Option<Control> {
    let role = row["role"].as_str()?;
    let label = row["label"].as_str().unwrap_or_default().trim();
    let container = matches!(
        role,
        "AXWindow" | "AXGroup" | "AXSplitGroup" | "AXScrollArea" | "AXUnknown" | "AXWebArea"
    );
    if role == "AXWindow" || (container && label.is_empty()) {
        return None;
    }
    let frame = &row["screenshot_frame"];
    let side = |key: &str| frame[key].as_f64();
    Some(Control {
        role: role.to_owned(),
        label: label.chars().take(60).collect(),
        frame: [side("x")?, side("y")?, side("w")?, side("h")?],
    })
}

/// The driver's word for a window whose rows are mostly others than before.
const MOSTLY_NEW: &str = "too_much_changed";

/// What DSH observed after an action.
#[derive(Default)]
pub struct Observed<'a> {
    /// The driver's own result of the action.
    pub result: Option<&'a Value>,
    /// Names of windows that opened.
    pub opened: Option<String>,
    /// Whether windows of the application are gone.
    pub closed: bool,
    /// That the window itself was moved or resized.
    pub reframed: Option<String>,
    /// The read after the action.
    pub state: Option<&'a Value>,
    /// The window's picture against the one before.
    pub picture: Option<looks::Difference>,
    /// The action was in the desktop or the Dock, which have no picture and
    /// show little of what they open.
    pub place: bool,
}

impl Observed<'_> {
    /// Whether both the controls and the picture stayed as they were, as far
    /// as they were compared.
    pub fn unchanged(&self) -> bool {
        self.opened.is_none()
            && !self.closed
            && self.reframed.is_none()
            && match (self.rows(), &self.picture) {
                (Some(true), _) | (_, Some(looks::Difference::At(_))) => false,
                (rows, picture) => rows.is_some() || picture.is_some(),
            }
    }

    /// Whether listed controls changed, when they were compared.
    fn rows(&self) -> Option<bool> {
        match self.state?["since_status"].as_str()? {
            "diff" | MOSTLY_NEW => Some(true),
            "no_change" => Some(false),
            _ => None,
        }
    }

    /// What the driver itself checked, in words.
    pub fn confirmed(&self) -> Option<&'static str> {
        let result = self.result?;
        if result["ok"] == true {
            let checked = result["steps"]
                .as_array()
                .and_then(|steps| steps.last())
                .is_some_and(|step| step["expect"][0]["ok"] == true);
            return checked.then_some("Confirmed: the last step's check held.");
        }
        if result["committed"] == "not_committed" {
            return Some("The value was written, but the application did not keep it.");
        }
        if result["effect"] != "confirmed" {
            return None;
        }
        if result["committed"] == "unproven" {
            return Some(
                "The field reads back the new value; whether the application took it is not known.",
            );
        }
        let evidence = || result["evidence"].as_array().into_iter().flatten();
        let by = |kind: &str| evidence().any(|evidence| evidence["kind"] == kind);
        Some(if evidence().any(|evidence| evidence["detail"] == SELECTED) {
            "Confirmed: all text of the field is selected."
        } else if by("value_readback") {
            "Confirmed: the control reads back the new value."
        } else if by("window_change") {
            "Confirmed: a window changed."
        } else {
            "Confirmed by the driver."
        })
    }

    pub fn line(&self) -> String {
        let mut said: Vec<String> = self.confirmed().map(str::to_owned).into_iter().collect();
        if let Some(opened) = &self.opened {
            said.push(format!("New window: window_id {opened}."));
        }
        if self.closed {
            said.push("A window closed.".into());
        }
        said.extend(self.reframed.clone());
        if self.rows() == Some(true) {
            let counts = &self.state.expect("rows were read")["diff_counts"];
            let named: Vec<String> = ["added", "changed", "removed"]
                .iter()
                .filter_map(|key| {
                    let count = counts[key].as_u64().filter(|count| *count > 0)?;
                    Some(format!("{count} {key}"))
                })
                .collect();
            said.push(if self.state.is_some_and(|state| state["since_status"] == MOSTLY_NEW) {
                "Changed: most rows of the window.".into()
            } else if named.is_empty() {
                "Changed: the window's rows.".into()
            } else {
                format!("Changed: rows {}.", named.join(", "))
            });
        }
        if let Some(looks::Difference::At([x, y, w, h])) = self.picture {
            said.push(format!(
                "The picture changed from the one before, within x {x} to {}, y {y} to {}.",
                x + w,
                y + h
            ));
        }
        if said.is_empty() {
            said.push(
                match (self.rows(), &self.picture) {
                    _ if self.place => "Sent. What it opened does not show here; list_windows names the windows.",
                    (_, Some(looks::Difference::None)) => "Nothing changed on screen: the window looks as in the last picture.",
                    (Some(false), _) => {
                        "No listed control changed; the picture was not compared."
                    }
                    _ => "Sent. What it did was not observed; get_window_state with picture: true shows the window.",
                }
                .into(),
            );
        }
        said.join(" ")
    }
}

/// The driver's text without its own guess at the effect, which the first
/// line replaces.
pub fn without_guess(text: &str) -> String {
    let text = match text.strip_prefix("Sent, effect not verified:") {
        Some(rest) => format!("Sent:{rest}"),
        None => text.to_owned(),
    };
    text.replace(DOUBT, "")
}

/// What the driver adds to every key for a background Chromium window.
const DOUBT: &str = " Chromium and Electron apps often drop background key events, so this one may not have arrived. If the window shows no change, retry with delivery_mode:\"foreground\" and window_id.";

/// What the driver says of a Command-A it did through accessibility.
const SELECTED: &str = "the field reads back all its text as selected";

/// What to do about keys that changed nothing DSH can see.
pub const NO_KEY_SEEN: &str = "If a key should have changed something, click where it belongs first, then send it again.";

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn row(role: &str, label: &str, frame: [i64; 4]) -> Value {
        let [x, y, w, h] = frame;
        json!({ "role": role, "label": label,
            "screenshot_frame": { "x": x, "y": y, "w": w, "h": h } })
    }

    /// The sentences are the vendored driver's own.
    #[test]
    fn the_doubt_about_a_key_is_replaced_by_what_was_observed() {
        let tools = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../computer-use/vendor/cua-driver/crates/platform-macos/src/tools/mod.rs"
        );
        let source = std::fs::read_to_string(tools).unwrap().replace("\\\"", "\"");
        let words = |text: &str| text.replace('\\', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words(&source).contains(&words(DOUBT)), "{DOUBT}");
        assert!(source.contains(SELECTED), "{SELECTED}");
        let said = without_guess(&format!("Pressed b on pid 7.{DOUBT} Read the window."));
        assert_eq!(said, "Pressed b on pid 7. Read the window.");
    }

    #[test]
    fn a_point_is_named_by_the_smallest_control_the_agent_saw_there() {
        let mut pictures = Pictures::default();
        let state = json!({ "screenshot_width": 400, "screenshot_height": 200, "elements": [
            row("AXWindow", "Editor", [0, 0, 400, 200]),
            row("AXToolbar", "Tools", [0, 0, 400, 40]),
            row("AXButton", "Save", [10, 10, 40, 20]),
        ] });
        pictures.note("a", 70, b"p", &state);
        let at = |pictures: &Pictures, x: i64, y: i64| {
            pictures.aimed("a", "click", &json!({ "window_id": 70, "x": x, "y": y }), None).join("")
        };
        assert!(at(&pictures, 20, 20).contains("AXButton \"Save\""));
        assert!(at(&pictures, 100, 20).contains("AXToolbar \"Tools\""));
        assert!(at(&pictures, 100, 100).contains("no listed control"));
        assert!(at(&pictures, 500, 20).contains("outside the window's last picture"));
        // A window the agent never saw a picture of.
        assert!(pictures.aimed("a", "click", &json!({ "window_id": 71, "x": 1, "y": 1 }), None).is_empty());
        // A control moved, and nothing went away.
        let moved = json!({ "since_status": "diff", "diff_counts": { "removed": 0 },
            "screenshot_width": 400, "screenshot_height": 200,
            "elements": [row("AXButton", "Save", [200, 100, 40, 20])] });
        pictures.note("a", 70, b"p", &moved);
        assert!(at(&pictures, 210, 110).contains("Save"));
        assert!(at(&pictures, 20, 20).contains("Tools"));
        let steps = json!({ "steps": [
            { "tool": "press_key", "args": { "key": "a" } },
            { "tool": "click", "args": { "x": 210, "y": 110 } },
        ] });
        let said = pictures.aimed("a", STEPS, &steps, Some(70));
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("Step 2: "), "{said:?}");
        // Something went away, and only its number is known: name nothing.
        let mut gone = moved.clone();
        gone["diff_counts"]["removed"] = json!(1);
        gone["elements"] = json!([]);
        pictures.note("a", 70, b"p", &gone);
        assert_eq!(at(&pictures, 210, 110), "");
        // Nor after a new picture that came without its controls.
        pictures.note("a", 70, b"p", &state);
        pictures.note("a", 70, b"p", &Value::Null);
        assert!(at(&pictures, 20, 20).contains("Save"));
        pictures.note("a", 70, b"q", &Value::Null);
        assert_eq!(at(&pictures, 20, 20), "");
    }

    #[test]
    fn only_the_last_windows_are_kept() {
        let mut pictures = Pictures::default();
        for window in 0..20 {
            pictures.note("a", window, b"p", &json!({}));
        }
        assert_eq!(pictures.shown.len(), KEPT);
        assert!(pictures.last("a", 19).is_some() && pictures.last("a", 3).is_none());
    }

    #[test]
    fn the_first_line_claims_only_what_was_seen() {
        use looks::Difference;
        let line = |result: Value, since: Option<&str>, picture: Option<Difference>| {
            let state = json!({ "since_status": since,
                "diff_counts": { "added": 2, "changed": 1, "removed": 0 } });
            let observed = Observed {
                result: Some(&result),
                state: Some(&state),
                picture,
                ..Observed::default()
            };
            (observed.line(), observed.unchanged())
        };
        let sent = || json!({ "effect": "unverifiable" });
        assert_eq!(
            line(sent(), Some("no_change"), Some(Difference::None)),
            ("Nothing changed on screen: the window looks as in the last picture.".into(), true)
        );
        // The controls alone do not say that nothing changed on screen.
        let (said, unchanged) = line(sent(), Some("no_change"), None);
        assert!(!said.contains("on screen") && unchanged, "{said}");
        let (said, unchanged) = line(sent(), Some("no_change"), Some(Difference::At([4, 5, 10, 20])));
        assert!(said.contains("x 4 to 14, y 5 to 25") && !unchanged, "{said}");
        let (said, unchanged) = line(sent(), Some("diff"), None);
        assert_eq!((said.as_str(), unchanged), ("Changed: rows 2 added, 1 changed.", false));
        let (said, unchanged) = line(sent(), Some("too_much_changed"), None);
        assert_eq!((said.as_str(), unchanged), ("Changed: most rows of the window.", false));
        let (said, unchanged) = line(sent(), Some("no_baseline"), None);
        assert_eq!((said.as_str(), unchanged), ("Sent. What it did was not observed; get_window_state with picture: true shows the window.", false));

        let confirmed = |committed: Value| {
            json!({ "effect": "confirmed", "committed": committed,
                "evidence": [{ "kind": "value_readback" }] })
        };
        assert!(line(confirmed(Value::Null), None, None).0.starts_with("Confirmed: the control"));
        for doubt in ["unproven", "not_committed"] {
            let (said, _) = line(confirmed(json!(doubt)), None, None);
            assert!(!said.contains("Confirmed"), "{said}");
        }
        let batch = |expect: Value| json!({ "ok": true, "steps": [{ "ok": true, "expect": expect }] });
        assert!(line(batch(json!([{ "ok": true }])), None, None).0.starts_with("Confirmed"));
        assert!(!line(batch(Value::Null), None, None).0.contains("Confirmed"));
    }
}
