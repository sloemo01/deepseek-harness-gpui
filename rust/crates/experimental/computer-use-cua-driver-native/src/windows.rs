//! An application's windows as the driver lists them, and what the model last
//! read of each.

use std::collections::VecDeque;

use dsh_prelude::serde_json::{Value, json};

use crate::access::Application;

/// Smaller windows hold no controls: macOS keeps some for its own use.
const SMALLEST: f64 = 60.0;

/// Menus and everything else from this level up belong to another window,
/// whose rows list them.
const MENUS: i64 = 20;

/// The driver's `kind` for Control Center's panel, which is on the menus'
/// level and yet a window of its own.
pub const CONTROL_CENTER_PANEL: &str = "control_center";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: i64,
    pub title: String,
    pub on_screen: bool,
    /// x, y, width and height in whole points, when the driver gave them.
    pub bounds: Option<[i64; 4]>,
}

/// What to say when window `id` is not where, or not as large as, it was.
/// A difference of a point or two is rounding.
pub fn reframed(id: i64, was: [i64; 4], now: [i64; 4]) -> Option<String> {
    let differs = |sides: std::ops::Range<usize>| sides.into_iter().any(|side| (was[side] - now[side]).abs() > 2);
    let [x, y, width, height] = now;
    if differs(2..4) {
        return Some(format!(
            "Window {id} was resized, from {} by {} points to {width} by {height}: read it again before using a position.",
            was[2], was[3]
        ));
    }
    differs(0..2).then(|| format!("Window {id} was moved, from ({}, {}) to ({x}, {y}).", was[0], was[1]))
}

/// The driver's `kind` for Finder's desktop and for the Dock. Neither counts
/// as a window of its application unless it is the one that is asked for.
pub const DESKTOP: &str = "desktop";
pub const DOCK: &str = "dock";

/// The windows of a `list_windows` answer, the one in front first.
pub fn listed(answer: &Value) -> Vec<Window> {
    listed_with(answer, None)
}

/// [`listed`], and window `named` also when it is the desktop or the Dock.
pub fn listed_with(answer: &Value, named: Option<i64>) -> Vec<Window> {
    let mut windows: Vec<&Value> = answer["structuredContent"]["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|window| {
            let side = |key: &str| window["bounds"][key].as_f64().unwrap_or_default();
            let place = window["kind"] == DESKTOP || window["kind"] == DOCK;
            let ordinary = window["layer"].as_i64().unwrap_or_default() < MENUS || window["kind"] == CONTROL_CENTER_PANEL;
            window["window_id"].is_i64()
                && (if place { window["window_id"].as_i64() == named } else { ordinary })
                && side("width") >= SMALLEST
                && side("height") >= SMALLEST
        })
        .collect();
    windows.sort_by_key(|window| {
        std::cmp::Reverse((
            window["is_on_screen"] == true,
            window["z_index"].as_i64(),
            window["layer"] == 0,
        ))
    });
    windows
        .into_iter()
        .map(|window| Window {
            id: window["window_id"].as_i64().unwrap_or_default(),
            title: window["title"].as_str().unwrap_or_default().to_owned(),
            on_screen: window["is_on_screen"] == true,
            bounds: (|| {
                let side = |key: &str| Some(window["bounds"][key].as_f64()?.round() as i64);
                Some([side("x")?, side("y")?, side("width")?, side("height")?])
            })(),
        })
        .collect()
}

/// Whether the window in front, which `answer` read, may be a tip over the next
/// one: it has no title and nothing in it can be pressed.
pub fn behind_a_tip(windows: &[Window], answer: &Value) -> bool {
    matches!(windows, [front, next, ..] if front.title.is_empty() && next.on_screen)
        && answer["structuredContent"]["element_count"] == 0
}

/// An application with these windows, in the driver's fields. Plugins that watch
/// computer use learn from them which application a later call means.
pub fn described<'a>(application: &Application, pid: Option<i64>, windows: impl IntoIterator<Item = &'a Window>) -> Value {
    let of = |name: &str| {
        let mut row = json!({ name: application.name });
        let known = [("pid", json!(pid)), ("bundle_id", json!(application.bundle_id)), ("launch_path", json!(application.path))];
        for (key, value) in known.into_iter().filter(|(_, value)| !value.is_null()) {
            row[key] = value;
        }
        row
    };
    let mut described = of("name");
    described["windows"] = windows
        .into_iter()
        .map(|window| {
            let mut row = of("app_name");
            row["window_id"] = json!(window.id);
            row["title"] = json!(window.title);
            row
        })
        .collect();
    described
}

/// The running applications of a `list_apps` answer, in the same fields. Titles
/// of windows are left out: the person has allowed none of these yet.
pub fn running(answer: &Value) -> Value {
    let running = answer["structuredContent"]["apps"].as_array().into_iter().flatten().filter_map(|row| {
        let pid = row["pid"].as_i64().filter(|pid| *pid > 0)?;
        let text = |key: &str| row[key].as_str().map(str::to_owned);
        let application = Application {
            name: text("name").unwrap_or_default(),
            bundle_id: text("bundle_id"),
            path: text("launch_path"),
            pid: Some(pid),
        };
        let mut row = described(&application, Some(pid), []);
        row.as_object_mut()?.remove("windows");
        Some(row)
    });
    json!({ "apps": running.collect::<Vec<_>>() })
}

/// Windows as text for the model.
pub fn named<'a>(windows: impl IntoIterator<Item = &'a Window>) -> String {
    let names: Vec<String> = windows
        .into_iter()
        .map(|window| match window.title.as_str() {
            "" => window.id.to_string(),
            title => format!("{} \"{title}\"", window.id),
        })
        .collect();
    names.join(", ")
}

struct View {
    session: String,
    pid: i64,
    snapshot: String,
    window: i64,
    /// The limit, when the read named one.
    max_elements: Option<i64>,
    /// What the read looked for. `None` for a read of all rows.
    query: Option<String>,
}

/// The latest reads. The driver returns what changed only against a read with
/// the same limit, and an element token names its read instead of its window.
#[derive(Default)]
pub struct Views(VecDeque<View>);

impl Views {
    const KEPT: usize = 64;
    /// The driver's default limit.
    const ROWS: i64 = 250;

    /// Note a `get_window_state` call that was answered.
    pub fn note(&mut self, arguments: &Value, answer: &Value) {
        // A screenshot-only read can echo the current snapshot ID. It does
        // not replace a narrow tree with the driver's default 250-row view.
        if arguments["include_accessibility_tree"] == false || answer["isError"] == true {
            return;
        }
        let snapshot = answer["structuredContent"]["snapshot_id"].as_str();
        let (Some(snapshot), Some(window)) = (snapshot, arguments["window_id"].as_i64()) else { return };
        let Some(session) = arguments["session"].as_str() else { return };
        let Some(pid) = arguments["pid"].as_i64() else { return };
        if self.0.len() == Self::KEPT {
            self.0.pop_front();
        }
        self.0.push_back(View {
            session: session.to_owned(),
            pid,
            snapshot: snapshot.to_owned(),
            window,
            max_elements: arguments["max_elements"].as_i64(),
            query: arguments["query"].as_str().map(str::to_owned),
        });
    }

    fn matching(&self, session: &str, pid: i64) -> impl Iterator<Item = &View> {
        self.0.iter().rev().filter(move |view| view.pid == pid && view.session == session)
    }

    /// The process and window that element token `token`, or else `window`,
    /// belongs to in the current chat.
    pub fn owner(&self, session: &str, token: Option<&str>, window: Option<i64>) -> Option<(i64, i64)> {
        let snapshot = token.map(|token| token.split_once(':').map_or(token, |(snapshot, _)| snapshot));
        let mut views = self.0.iter().rev().filter(|view| view.session == session);
        views
            .find(|view| match snapshot {
                Some(snapshot) => view.snapshot == snapshot,
                None => Some(view.window) == window,
            })
            .map(|view| (view.pid, view.window))
    }

    /// The window of an element token in the current chat and process.
    pub fn window(&self, session: &str, pid: i64, token: &str) -> Option<i64> {
        let (snapshot, _) = token.split_once(':')?;
        self.matching(session, pid).find(|view| view.snapshot == snapshot).map(|view| view.window)
    }

    /// The arguments that read what changed in `window` since the model last
    /// read it, or all of it.
    pub fn again(&self, session: &str, pid: i64, window: i64) -> Value {
        let last = self.matching(session, pid).find(|view| view.window == window && view.query.is_none());
        let rows = last.and_then(|view| view.max_elements).unwrap_or(Self::ROWS);
        json!({ "session": session, "pid": pid, "window_id": window, "since": "latest", "max_elements": rows })
    }

    /// The arguments that repeat the last read of `window`, with the same
    /// query and limit. `None` when it was not read yet.
    pub fn same(&self, session: &str, pid: i64, window: i64) -> Option<Value> {
        let last = self.matching(session, pid).find(|view| view.window == window)?;
        let mut read = json!({ "session": session, "pid": pid, "window_id": window, "since": "latest" });
        if let Some(query) = &last.query {
            read["query"] = json!(query);
        }
        if let Some(rows) = last.max_elements {
            read["max_elements"] = json!(rows);
        }
        Some(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: i64, on_screen: bool, z: Value, layer: i64, height: f64) -> Value {
        json!({
            "window_id": id, "title": "T", "is_on_screen": on_screen, "z_index": z, "layer": layer,
            "bounds": { "x": 0.0, "y": 0.0, "width": 400.0, "height": height },
        })
    }

    #[test]
    fn the_window_in_front_comes_first() {
        let answer = json!({ "structuredContent": { "windows": [
            window(1, false, Value::Null, 3, 300.0),
            window(2, false, Value::Null, 0, 300.0),
            window(3, true, json!(1), 0, 300.0),
            window(4, true, json!(5), 8, 300.0),
            window(5, true, json!(9), 101, 300.0),
            window(6, true, json!(8), 0, 24.0),
        ] } });
        let ids: Vec<i64> = listed(&answer).iter().map(|window| window.id).collect();
        assert_eq!(ids, [4, 3, 2, 1]);
        assert_eq!(named(&listed(&answer)[..2]), "4 \"T\", 3 \"T\"");
        assert_eq!(listed(&Value::Null), []);
    }

    #[test]
    fn control_centers_panel_is_a_window_although_it_is_on_the_level_of_menus() {
        let mut panel = window(1, true, json!(9), 101, 900.0);
        panel["kind"] = json!(CONTROL_CENTER_PANEL);
        let answer = json!({ "structuredContent": { "windows": [panel, window(2, true, json!(8), 101, 900.0)] } });
        assert_eq!(listed(&answer).iter().map(|window| window.id).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn a_resized_or_moved_window_is_named() {
        let said = |now| reframed(4, [10, 20, 800, 600], now);
        assert_eq!(said([11, 20, 800, 601]), None);
        assert!(said([10, 20, 640, 600]).unwrap().starts_with("Window 4 was resized, from 800 by 600 points to 640 by 600"));
        assert_eq!(said([90, 20, 800, 600]).unwrap(), "Window 4 was moved, from (10, 20) to (90, 20).");
    }

    #[test]
    fn a_later_read_uses_the_limit_of_the_last_full_one() {
        let mut views = Views::default();
        let mut read = |mut arguments: Value, snapshot: &str| {
            arguments["session"] = json!("a");
            arguments["pid"] = json!(7);
            views.note(&arguments, &json!({ "structuredContent": { "snapshot_id": snapshot } }));
        };
        read(json!({ "window_id": 1, "max_elements": 400 }), "s1");
        read(json!({ "window_id": 1, "max_elements": 50, "query": "save" }), "s2");
        read(json!({ "window_id": 2 }), "s3");
        for _ in 0..100 {
            read(json!({ "window_id": 1, "include_accessibility_tree": false }), "s2");
        }
        assert_eq!(views.window("a", 7, "s2:4"), Some(1));
        assert_eq!(views.window("a", 7, "s3:1"), Some(2));
        assert_eq!(views.window("a", 7, "s9:1"), None);
        assert_eq!(views.window("b", 7, "s2:4"), None);
        assert_eq!(views.window("a", 8, "s2:4"), None);
        assert_eq!(views.owner("a", Some("s3:1"), None), Some((7, 2)));
        assert_eq!(views.owner("a", None, Some(1)), Some((7, 1)));
        assert_eq!(views.owner("a", Some("s9:1"), Some(1)), None);
        assert_eq!(views.owner("b", Some("s3:1"), Some(2)), None);
        assert_eq!(views.again("a", 7, 1)["max_elements"], 400);
        assert_eq!(views.again("b", 7, 1)["max_elements"], 250);
        assert_eq!(views.again("a", 8, 1)["max_elements"], 250);
        assert_eq!(views.again("a", 7, 2)["max_elements"], 250);
        assert_eq!(views.again("a", 7, 3), json!({
            "session": "a", "pid": 7, "window_id": 3, "since": "latest", "max_elements": 250,
        }));
        let same = views.same("a", 7, 1).unwrap();
        assert_eq!((&same["query"], &same["max_elements"]), (&json!("save"), &json!(50)));
        assert_eq!(views.same("a", 7, 2), Some(json!({ "session": "a", "pid": 7, "window_id": 2, "since": "latest" })));
        assert_eq!(views.same("a", 7, 3), None);
    }
}
