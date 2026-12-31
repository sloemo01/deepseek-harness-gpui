//! What a Live View shows and what a person does in it. The browser page
//! compiles this file too, so both ends of `liveView/follow` have the same
//! types and one wire form.
use super::{Value, json};

#[derive(Clone, PartialEq, Debug)]
pub struct Target {
    pub generation: u64,
    pub pid: i32,
    pub window_id: u32,
    pub app: String,
    pub paused: bool,
    pub busy: bool,
    pub input_failed: bool,
    /// Where the agent last aimed in this window, as fractions of its frame,
    /// with a number that changes on every new aim.
    pub pointer: Option<Pointer>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
    pub seq: u64,
    /// The kind of action that aimed it, when the helper names one.
    pub act: Option<Act>,
}

/// A kind of action; never what was typed or pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Click,
    Drag,
    Scroll,
    Type,
    Key,
    Draw,
}

impl Act {
    pub fn parse(name: &str) -> Option<Self> {
        [Act::Click, Act::Drag, Act::Scroll, Act::Type, Act::Key, Act::Draw].into_iter().find(|act| act.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            Act::Click => "click",
            Act::Drag => "drag",
            Act::Scroll => "scroll",
            Act::Type => "type",
            Act::Key => "key",
            Act::Draw => "draw",
        }
    }
}

/// Window-local fractions of the displayed content, never desktop points.
pub enum Input {
    Click {
        x: f64,
        y: f64,
    },
    Drag {
        from: (f64, f64),
        to: (f64, f64),
        duration_ms: u64,
    },
    Scroll {
        x: f64,
        y: f64,
        delta: i32,
    },
    Text(String),
    Key {
        key: String,
        modifiers: Vec<String>,
    },
    /// A person's raw pointer, trackpad or key event, streamed in order.
    Raw(Raw),
}

/// A pointer button in a streamed event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// A trackpad gesture phase in a streamed scroll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    None,
    MayBegin,
    Began,
    Changed,
    Ended,
    Cancelled,
}

/// One streamed event. Coordinates are window-local fractions of the shown
/// content; modifiers are `command`, `shift`, `option` and `control`.
#[derive(Clone, PartialEq, Debug)]
pub enum Raw {
    /// The pointer moved, with or without a button held.
    Move {
        x: f64,
        y: f64,
        modifiers: Vec<&'static str>,
    },
    Press {
        x: f64,
        y: f64,
        button: Button,
        down: bool,
        modifiers: Vec<&'static str>,
    },
    /// Pixel deltas for a trackpad (`precise`), lines for a wheel.
    Scroll {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        phase: Phase,
        momentum: Phase,
        precise: bool,
        modifiers: Vec<&'static str>,
    },
    Key {
        key: String,
        down: bool,
        repeat: bool,
        modifiers: Vec<&'static str>,
    },
    /// Composed text, such as a typed letter.
    Text(String),
}

impl Raw {
    /// Dropped rather than ending the lane when the queue is full: a later
    /// move or scroll carries the person's intent.
    pub(super) fn droppable(&self) -> bool {
        matches!(
            self,
            Raw::Move { .. }
                | Raw::Scroll {
                    phase: Phase::Changed | Phase::None,
                    momentum: Phase::None,
                    ..
                }
        )
    }

    pub fn json(&self) -> Value {
        let phase = |phase: Phase| match phase {
            Phase::None => "none",
            Phase::MayBegin => "may_begin",
            Phase::Began => "began",
            Phase::Changed => "changed",
            Phase::Ended => "ended",
            Phase::Cancelled => "cancelled",
        };
        let button = |button: Button| match button {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
        };
        match self {
            Raw::Move { x, y, modifiers } => json!({"t":"move","x":x,"y":y,"m":modifiers}),
            Raw::Press {
                x,
                y,
                button: b,
                down,
                modifiers,
            } => {
                json!({"t": if *down { "down" } else { "up" },"x":x,"y":y,"b":button(*b),"m":modifiers})
            }
            Raw::Scroll {
                x,
                y,
                dx,
                dy,
                phase: p,
                momentum,
                precise,
                modifiers,
            } => json!({
                "t":"scroll","x":x,"y":y,"dx":dx,"dy":dy,"phase":phase(*p),"momentum":phase(*momentum),
                "precise":precise,"m":modifiers,
            }),
            Raw::Key {
                key,
                down,
                repeat,
                modifiers,
            } => {
                json!({"t":"key","key":key,"down":down,"repeat":repeat,"m":modifiers})
            }
            Raw::Text(text) => json!({"t":"text","text":text}),
        }
    }
}

/// Longest text and key name one event may carry, in bytes.
const MAX_TEXT: usize = 4096;
const MAX_KEY: usize = 32;
/// Farthest one scroll event goes, in pixels or lines.
const MAX_SCROLL: f64 = 10_000.;

fn fraction(event: &Value, key: &str) -> Result<f64, String> {
    event[key]
        .as_f64()
        .filter(|value| (0.0..1.0).contains(value))
        .ok_or_else(|| format!("{key} must be a fraction"))
}

fn point(value: &Value) -> Result<(f64, f64), String> {
    let inside = |value: &Value| value.as_f64().filter(|value| (0.0..1.0).contains(value));
    match value.as_array().map(Vec::as_slice) {
        Some([x, y]) => inside(x).zip(inside(y)),
        _ => None,
    }
    .ok_or_else(|| "a point must be two fractions".into())
}

fn text(event: &Value) -> Result<String, String> {
    event["text"]
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= MAX_TEXT)
        .map(str::to_owned)
        .ok_or_else(|| "text must be 1 to 4096 bytes".into())
}

fn key(event: &Value) -> Result<String, String> {
    event["key"]
        .as_str()
        .filter(|key| !key.is_empty() && key.len() <= MAX_KEY && !key.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| "key must be 1 to 32 bytes".into())
}

fn flag(event: &Value, key: &str) -> Result<bool, String> {
    event[key].as_bool().ok_or_else(|| format!("{key} must be true or false"))
}

/// The known names in a list of held modifiers; anything else is an error.
fn held(event: &Value, known: &[&'static str]) -> Result<Vec<&'static str>, String> {
    event["m"]
        .as_array()
        .filter(|names| names.len() <= known.len())
        .and_then(|names| {
            names
                .iter()
                .map(|name| known.iter().copied().find(|known| name.as_str() == Some(known)))
                .collect()
        })
        .ok_or_else(|| "unknown modifier".into())
}

fn phase(value: &Value) -> Result<Phase, String> {
    Ok(match value.as_str() {
        Some("none") => Phase::None,
        Some("may_begin") => Phase::MayBegin,
        Some("began") => Phase::Began,
        Some("changed") => Phase::Changed,
        Some("ended") => Phase::Ended,
        Some("cancelled") => Phase::Cancelled,
        _ => return Err("unknown phase".into()),
    })
}

impl Raw {
    /// The event [`Self::json`] wrote.
    ///
    /// # Errors
    /// Anything it would not have written.
    pub fn parse(event: &Value) -> Result<Self, String> {
        let modifiers = || held(event, &["command", "shift", "option", "control"]);
        Ok(match event["t"].as_str() {
            Some("move") => Raw::Move {
                x: fraction(event, "x")?,
                y: fraction(event, "y")?,
                modifiers: modifiers()?,
            },
            Some(press @ ("down" | "up")) => Raw::Press {
                x: fraction(event, "x")?,
                y: fraction(event, "y")?,
                button: match event["b"].as_str() {
                    Some("left") => Button::Left,
                    Some("right") => Button::Right,
                    Some("middle") => Button::Middle,
                    _ => return Err("unknown button".into()),
                },
                down: press == "down",
                modifiers: modifiers()?,
            },
            Some("scroll") => {
                let far = |key: &str| {
                    event[key]
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .map(|value| value.clamp(-MAX_SCROLL, MAX_SCROLL))
                        .ok_or_else(|| format!("{key} must be a number"))
                };
                Raw::Scroll {
                    x: fraction(event, "x")?,
                    y: fraction(event, "y")?,
                    dx: far("dx")?,
                    dy: far("dy")?,
                    phase: phase(&event["phase"])?,
                    momentum: phase(&event["momentum"])?,
                    precise: flag(event, "precise")?,
                    modifiers: modifiers()?,
                }
            }
            Some("key") => Raw::Key {
                key: key(event)?,
                down: flag(event, "down")?,
                repeat: flag(event, "repeat")?,
                modifiers: modifiers()?,
            },
            Some("text") => Raw::Text(text(event)?),
            _ => return Err("unknown event".into()),
        })
    }
}

impl Input {
    /// The wire form a browser sends.
    pub fn json(&self) -> Value {
        match self {
            Input::Click { x, y } => json!({"t":"click","x":x,"y":y}),
            Input::Drag { from, to, duration_ms } => {
                json!({"t":"drag","from":[from.0, from.1],"to":[to.0, to.1],"ms":duration_ms})
            }
            Input::Scroll { x, y, delta } => json!({"t":"lines","x":x,"y":y,"delta":delta}),
            Input::Text(text) => json!({"t":"type","text":text}),
            Input::Key { key, modifiers } => json!({"t":"press","key":key,"m":modifiers}),
            Input::Raw(raw) => json!({"t":"raw","e":raw.json()}),
        }
    }

    /// The input [`Self::json`] wrote.
    ///
    /// # Errors
    /// Anything it would not have written.
    pub fn parse(event: &Value) -> Result<Self, String> {
        Ok(match event["t"].as_str() {
            Some("click") => Input::Click { x: fraction(event, "x")?, y: fraction(event, "y")? },
            Some("drag") => Input::Drag {
                from: point(&event["from"])?,
                to: point(&event["to"])?,
                duration_ms: event["ms"].as_u64().unwrap_or(300).clamp(50, 2500),
            },
            Some("lines") => Input::Scroll {
                x: fraction(event, "x")?,
                y: fraction(event, "y")?,
                delta: event["delta"].as_i64().ok_or("delta must be a number")?.clamp(-50, 50) as i32,
            },
            Some("type") => Input::Text(text(event)?),
            Some("press") => Input::Key {
                key: key(event)?,
                modifiers: held(event, &["cmd", "shift", "option", "ctrl"])?
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            },
            Some("raw") => Input::Raw(Raw::parse(&event["e"])?),
            _ => return Err("unknown input".into()),
        })
    }
}

impl Target {
    /// What a page is told about the window: no process or window number.
    pub fn json(&self) -> Value {
        json!({
            "app": self.app,
            "generation": self.generation,
            "paused": self.paused,
            "busy": self.busy,
            "inputFailed": self.input_failed,
            "pointer": self.pointer.map(|at| json!([at.x, at.y, at.seq, at.act.map(Act::name)])),
        })
    }

    /// The target [`Self::json`] described; `None` when it is no target.
    pub fn parse(target: &Value) -> Option<Self> {
        let at = &target["pointer"];
        Some(Self {
            generation: target["generation"].as_u64()?,
            pid: 0,
            window_id: 0,
            app: target["app"].as_str()?.to_owned(),
            paused: target["paused"].as_bool()?,
            busy: target["busy"].as_bool()?,
            input_failed: target["inputFailed"].as_bool()?,
            pointer: at[0].as_f64().zip(at[1].as_f64()).zip(at[2].as_u64()).map(|((x, y), seq)| Pointer {
                x,
                y,
                seq,
                act: at[3].as_str().and_then(Act::parse),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_a_page_sends_arrives_as_it_was_made() {
        let raws = [
            Raw::Move { x: 0.25, y: 0.5, modifiers: vec!["shift"] },
            Raw::Press { x: 0., y: 0.999, button: Button::Right, down: true, modifiers: vec!["command", "option"] },
            Raw::Press { x: 0.1, y: 0.2, button: Button::Middle, down: false, modifiers: vec![] },
            Raw::Scroll {
                x: 0.5, y: 0.5, dx: -3.5, dy: 12., phase: Phase::Changed, momentum: Phase::None,
                precise: true, modifiers: vec!["control"],
            },
            Raw::Key { key: "return".into(), down: true, repeat: false, modifiers: vec!["command"] },
            Raw::Text("ü".into()),
        ];
        for raw in raws {
            let Ok(Input::Raw(read)) = Input::parse(&Input::Raw(raw.clone()).json()) else { panic!("{raw:?}") };
            assert_eq!(read, raw);
        }
        let whole = [
            Input::Click { x: 0.5, y: 0.25 },
            Input::Drag { from: (0.1, 0.1), to: (0.9, 0.9), duration_ms: 200 },
            Input::Scroll { x: 0.5, y: 0.5, delta: -3 },
            Input::Text("abc".into()),
            Input::Key { key: "a".into(), modifiers: vec!["cmd".into(), "shift".into()] },
        ];
        for input in whole {
            let sent = input.json();
            assert_eq!(Input::parse(&sent).map(|read| read.json()), Ok(sent));
        }
    }

    #[test]
    fn input_a_page_could_not_have_made_is_refused() {
        for bad in [
            json!({"t":"click","x":1.0,"y":0.2}),
            json!({"t":"click","x":-0.1,"y":0.2}),
            json!({"t":"drag","from":[0.1],"to":[0.9,0.9]}),
            json!({"t":"type","text":""}),
            json!({"t":"type","text":"x".repeat(4097)}),
            json!({"t":"press","key":"a","m":["cmd","evil"]}),
            json!({"t":"press","key":"a\n","m":[]}),
            json!({"t":"launch"}),
            json!({"t":"raw","e":{"t":"move","x":0.5,"y":2,"m":[]}}),
            json!({"t":"raw","e":{"t":"move","x":0.5,"y":0.5}}),
            json!({"t":"raw","e":{"t":"down","x":0.5,"y":0.5,"b":"fourth","m":[]}}),
            json!({"t":"raw","e":{"t":"key","key":"a","down":true,"repeat":false,"m":["fn"]}}),
            json!({"t":"raw","e":{"t":"scroll","x":0.5,"y":0.5,"dx":null,"dy":1,"phase":"none","momentum":"none","precise":false,"m":[]}}),
        ] {
            assert!(Input::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_learns_no_process_or_window_number() {
        let target = Target {
            generation: 4, pid: 71, window_id: 88, app: "Notes".into(), paused: true, busy: false,
            input_failed: false, pointer: Some(Pointer { x: 0.5, y: 0.25, seq: 9, act: Some(Act::Key) }),
        };
        let told = target.json();
        assert!(!told.to_string().contains("71") && !told.to_string().contains("88"), "{told}");
        assert_eq!(Target::parse(&told), Some(Target { pid: 0, window_id: 0, ..target }));
        assert_eq!(Target::parse(&Value::Null), None);
    }
}
