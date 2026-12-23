//! The plugin page in the browser version: an iframe of the same Host over the
//! window's canvas, with the calls the bridge makes on the Mac app's page view.
//! `plugin_frame.js` does the part that has to happen inside the page.

use std::cell::RefCell;

pub(super) use dsh_client_ui_sidebar_browser::units::u169b::holes::holes;
use gpui::{Bounds, Pixels, Window};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

use super::browser_frames::outline;

/// What the page tells the bridge.
pub(super) enum Event {
    /// The answer to an `evaluate` call: its text, or `None` for anything else.
    Script { id: u64, reply: Option<String> },
}

/// How long the canvas has to be drawn anew after the page moved: Chromium can
/// keep showing the canvas's old tiles beside it.
const SETTLE_MS: f64 = 400.0;

pub(super) struct PageFrame {
    element: web_sys::HtmlIFrameElement,
    carrier: js_sys::Object,
    events: async_channel::Sender<Event>,
    start: RefCell<String>,
    place: String,
    mask: String,
    visible: bool,
    moved: f64,
    input: RefCell<Option<String>>,
    wheel: RefCell<Option<String>>,
    _tell: Closure<dyn FnMut(String)>,
    _reply: Closure<dyn FnMut(f64, JsValue)>,
}

fn document() -> web_sys::Document {
    web_sys::window().and_then(|window| window.document()).expect("a browser window")
}

/// Do `step` right after what the app is at. The browser reports a change of
/// the keyboard at once, and an app at work misses the report: the window would
/// count as left with the keyboard in it, and show no text cursor.
fn after_this(step: impl FnOnce() + 'static) {
    wasm_bindgen_futures::spawn_local(async move { step() });
}

fn set(target: &JsValue, name: &str, value: &JsValue) {
    let _ = js_sys::Reflect::set(target, &name.into(), value);
}

fn take_keyboard_from(element: &web_sys::HtmlIFrameElement) {
    let document = document();
    if document.active_element().as_deref() != Some(element.as_ref()) {
        return;
    }
    if let Ok(Some(keyboard)) = document.query_selector("body > textarea") {
        let _ = keyboard.unchecked_into::<web_sys::HtmlElement>().focus();
    }
}

impl PageFrame {
    /// `events` gets the answers, `messages` what the page says by itself.
    /// `full` is the original's whole page.
    pub(super) fn new(events: async_channel::Sender<Event>, messages: async_channel::Sender<String>, full: bool) -> Self {
        let element: web_sys::HtmlIFrameElement =
            document().create_element("iframe").expect("an iframe").unchecked_into();
        let _ = element.set_attribute("title", "Plugins");
        let _ = element.set_attribute("data-plugin-page", if full { "original" } else { "native" });
        // Under a fully opaque frame Chromium drops canvas tiles it only partly covers.
        for (name, value) in [
            ("position", "fixed"),
            ("border", "0"),
            ("background", "transparent"),
            ("opacity", "0.999"),
            ("visibility", "hidden"),
            ("pointer-events", "none"),
        ] {
            let _ = element.style().set_property(name, value);
        }
        // Both only leave a message, since the page may speak while the bridge is at work.
        let tell = Closure::new(move |message: String| {
            let _ = messages.try_send(message);
        });
        let answers = events.clone();
        let reply = Closure::new(move |id: f64, text: JsValue| {
            let _ = answers.try_send(Event::Script { id: id as u64, reply: text.as_string() });
        });
        let carrier = js_sys::Object::new();
        set(&carrier, "tell", tell.as_ref());
        set(&carrier, "reply", reply.as_ref());
        set(&carrier, "full", &full.into());
        set(&carrier, "input", &js_sys::Array::new());
        set(&element, "dshCarrier", &carrier);
        Self {
            element,
            carrier,
            events,
            start: RefCell::default(),
            place: String::new(),
            mask: String::new(),
            visible: false,
            moved: f64::NEG_INFINITY,
            input: RefCell::new(Some("[]".to_owned())),
            wheel: RefCell::default(),
            _tell: tell,
            _reply: reply,
        }
    }

    /// Run `script` before the page's own ones.
    pub(super) fn at_start(&self, script: &str) {
        let mut start = self.start.borrow_mut();
        start.push_str(script);
        start.push_str(";\n");
        set(&self.carrier, "start", &start.as_str().into());
    }

    /// The Host puts `plugin_frame.js` first into a page with this address.
    pub(super) fn load(&mut self, url: &str) {
        let Ok(mut url) = url::Url::parse(url) else { return };
        url.query_pairs_mut().append_pair("embedded", "1");
        self.element.set_src(url.as_str());
        if let Some(body) = document().body() {
            let _ = body.append_child(&self.element);
        }
    }

    fn call(&self, name: &str, arguments: &js_sys::Array) -> bool {
        js_sys::Reflect::get(&self.carrier, &name.into())
            .ok()
            .and_then(|function| function.dyn_into::<js_sys::Function>().ok())
            .is_some_and(|function| function.apply(&self.carrier, arguments).is_ok())
    }

    /// Run `script` in the page soon; its text comes as [`Event::Script`].
    pub(super) fn evaluate(&self, script: &str, id: u64) {
        if !self.call("run", &js_sys::Array::of2(&(id as f64).into(), &script.into())) {
            let _ = self.events.try_send(Event::Script { id, reply: None });
        }
    }

    /// Show the page at `bounds`.
    pub(super) fn present(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        if f32::from(bounds.size.width) <= 0.0 || f32::from(bounds.size.height) <= 0.0 {
            self.hide();
            return;
        }
        let place = format!("{bounds:?}");
        if !self.visible || self.place != place {
            let style = self.element.style();
            for (name, value) in [
                ("left", bounds.left()),
                ("top", bounds.top()),
                ("width", bounds.size.width),
                ("height", bounds.size.height),
            ] {
                let _ = style.set_property(name, &format!("{}px", f32::from(value)));
            }
            let _ = style.set_property("visibility", "visible");
            self.place = place;
            self.visible = true;
            self.moved = crate::platform::date_now();
        }
        if crate::platform::date_now() - self.moved < SETTLE_MS {
            window.request_animation_frame();
        }
    }

    /// Cut `covers` out of the page shown at `bounds`: what the window draws
    /// there shows and takes the pointer.
    pub(super) fn cut_out(&mut self, bounds: Bounds<Pixels>, covers: &[(Bounds<Pixels>, f32)]) {
        let holes = holes(&bounds, covers);
        let mask = if holes.is_empty() {
            "none".to_owned()
        } else {
            let parts: String = holes.iter().map(|&(hole, radius)| outline(bounds, hole, radius)).collect();
            format!("path(evenodd, \"{}{parts}\")", outline(bounds, bounds, 0.0))
        };
        if self.mask != mask {
            let _ = self.element.style().set_property("clip-path", &mask);
            self.mask = mask;
            self.moved = crate::platform::date_now();
        }
    }

    fn give(&self, name: &str, known: &RefCell<Option<String>>, value: Option<String>) {
        if *known.borrow() == value {
            return;
        }
        let parsed = value.as_deref().and_then(|value| js_sys::JSON::parse(value).ok()).unwrap_or(JsValue::UNDEFINED);
        set(&self.carrier, name, &parsed);
        *known.borrow_mut() = value;
        self.call("changed", &js_sys::Array::new());
    }

    /// Take the pointer only in `areas`, in the page's own pixels.
    pub(super) fn restrict_input(&self, _height: f64, areas: &[(f64, f64, f64, f64)]) {
        self.give("input", &self.input, Some(serde_json::json!(areas).to_string()));
        if areas.is_empty() {
            self.leave_keyboard();
        }
    }

    /// Take the pointer and the wheel everywhere again.
    pub(super) fn accept_input(&self) {
        self.give("input", &self.input, None);
        self.give("wheel", &self.wheel, None);
    }

    /// Leave the wheel to the window in `passed`, except over the areas `kept`,
    /// where the page scrolls across or down.
    pub(super) fn pass_wheel(&self, _height: f64, passed: &[(f64, f64, f64, f64)], kept: &[((f64, f64, f64, f64), bool, bool)]) {
        self.give("wheel", &self.wheel, Some(serde_json::json!({ "passed": passed, "kept": kept }).to_string()));
    }

    /// Whether the tab the page is in can be seen.
    pub(super) fn on_screen(&self) -> bool {
        !document().hidden()
    }

    /// Give the page the keyboard.
    pub(super) fn focus(&self) {
        if self.visible {
            if self.input.borrow().as_deref() == Some("[]") {
                self.give("input", &self.input, None);
            }
            let element = self.element.clone();
            after_this(move || {
                let shown = element.style().get_property_value("visibility").is_ok_and(|value| value == "visible");
                if let Some(window) = element.content_window().filter(|_| shown) {
                    let _ = window.focus();
                }
            });
        }
    }

    /// Give the keyboard back to the window, if the page has it.
    pub(super) fn leave_keyboard(&self) {
        let element = self.element.clone();
        after_this(move || take_keyboard_from(&element));
    }

    pub(super) fn hide(&mut self) {
        if !std::mem::take(&mut self.visible) {
            return;
        }
        self.leave_keyboard();
        let _ = self.element.style().set_property("visibility", "hidden");
        self.give("input", &self.input, Some("[]".to_owned()));
    }
}

impl Drop for PageFrame {
    fn drop(&mut self) {
        self.call("close", &js_sys::Array::new());
        let element = self.element.clone();
        after_this(move || {
            take_keyboard_from(&element);
            element.remove();
        });
    }
}
