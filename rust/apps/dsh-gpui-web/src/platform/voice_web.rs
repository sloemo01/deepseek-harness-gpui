//! The voice call of the browser client: the host's script, run in this page.
use super::browser_frames::clip_path;
use dsh_ui_prelude::hint::bubble_bounds;
use futures::channel::mpsc;
use gpui::{App, IntoElement, Styled};
use js_sys::{Array, Function, Reflect};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

const SCRIPT: &str = "/gpui/voice.js";
/// Marks the script's element.
const SCRIPT_ID: &str = "dsh-voice-script";

struct Inner {
    /// Holds the orb.
    seat: web_sys::HtmlElement,
    shown: RefCell<String>,
    placed: Cell<bool>,
    listener: Closure<dyn FnMut(JsValue)>,
    /// Listens until the script has loaded.
    loaded: RefCell<Option<(web_sys::Element, Closure<dyn FnMut()>)>>,
}

/// Dropping the last one ends what the script runs.
#[derive(Clone)]
pub(crate) struct VoicePage(Rc<Inner>);

/// Call `name` of the script's object; nothing while it has not loaded.
fn call(name: &str, arguments: &[&JsValue]) -> Option<()> {
    let voice = Reflect::get(web_sys::window()?.as_ref(), &"dshVoice".into()).ok()?;
    let method = Reflect::get(&voice, &name.into()).ok()?.dyn_into::<Function>().ok()?;
    let arguments: Array = arguments.iter().copied().collect();
    method.apply(&voice, &arguments).ok().map(drop)
}

/// The element that loads the script, one for the whole page: a second one would
/// run beside what [`VoicePage::prime`] started in the first.
fn script(document: &web_sys::Document) -> Option<web_sys::Element> {
    if let Some(script) = document.get_element_by_id(SCRIPT_ID) {
        return Some(script);
    }
    let script = document.create_element("script").ok()?;
    script.set_id(SCRIPT_ID);
    script.set_attribute("src", SCRIPT).ok()?;
    // The next call tries again.
    let failed = script.clone();
    let failed = Closure::once_into_js(move || failed.remove());
    script.add_event_listener_with_callback("error", failed.unchecked_ref()).ok()?;
    document.body()?.append_child(&script).ok()?;
    Some(script)
}

impl VoicePage {
    /// Load the script, so that the first tap finds it.
    pub(crate) fn preload() {
        if super::secure_page()
            && let Some(document) = web_sys::window().and_then(|window| window.document())
        {
            let _ = script(&document);
        }
    }

    /// Ask for the microphone of a call that starts, or let go of it. To be
    /// called while the tap is handled: Safari on a phone gives it only then.
    pub(crate) fn prime(on: bool) {
        call("prime", &[&on.into()]);
    }

    /// Let the next sample play, which arrives after the tap that asked for it.
    pub(crate) fn unlock() {
        call("unlock", &[]);
    }

    /// The script, and the events it reports. `None` when it cannot be loaded.
    pub(crate) fn open(_: &mut App) -> Option<(Self, mpsc::UnboundedReceiver<String>)> {
        let document = web_sys::window()?.document()?;
        let seat = document.create_element("div").ok()?.dyn_into::<web_sys::HtmlElement>().ok()?;
        let style = seat.style();
        for (name, value) in [("position", "fixed"), ("pointer-events", "none"), ("visibility", "hidden")] {
            style.set_property(name, value).ok()?;
        }
        let body = document.body()?;
        body.append_child(&seat).ok()?;
        let (out, receiver) = mpsc::unbounded();
        let listener = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
            if let Some(event) = event.as_string() {
                let _ = out.unbounded_send(event);
            }
        });
        let inner = Rc::new(Inner {
            seat,
            shown: RefCell::default(),
            placed: Cell::default(),
            listener,
            loaded: RefCell::default(),
        });
        let attach = {
            let inner = Rc::downgrade(&inner);
            move || {
                inner.upgrade().and_then(|inner| call("attach", &[&inner.seat, inner.listener.as_ref()]))
            }
        };
        if attach().is_none() {
            let script = script(&document)?;
            let loaded = Closure::<dyn FnMut()>::new(move || {
                let _ = attach();
            });
            script.add_event_listener_with_callback("load", loaded.as_ref().unchecked_ref()).ok()?;
            *inner.loaded.borrow_mut() = Some((script, loaded));
        }
        Some((Self(inner), receiver))
    }

    pub(crate) fn send(&self, command: &str) {
        call("send", &[&command.into()]);
    }

    /// Where the orb shows, under menus and tooltips.
    pub(crate) fn orb(&self) -> impl IntoElement + use<> {
        let inner = self.0.clone();
        gpui::canvas(
            |bounds, window, _| window.insert_native_hitbox(bounds),
            move |bounds, hitbox, window, _| {
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() {
                    return;
                }
                let mut covers = window.occlusions_above(&hitbox);
                covers.extend(bubble_bounds().filter(|bubble| !bubble.intersect(&visible).is_empty()));
                inner.placed.set(true);
                let clip = clip_path(bounds, visible, covers);
                let key = format!("{bounds:?} {clip}");
                if *inner.shown.borrow() == key {
                    return;
                }
                let style = inner.seat.style();
                for (name, value) in [
                    ("left", bounds.left()),
                    ("top", bounds.top()),
                    ("width", bounds.size.width),
                    ("height", bounds.size.height),
                ] {
                    style.set_property(name, &format!("{}px", f32::from(value))).ok();
                }
                style.set_property("clip-path", &clip).ok();
                style.set_property("visibility", "visible").ok();
                *inner.shown.borrow_mut() = key;
            },
        )
        .absolute()
        .inset_0()
    }

    /// Drawn after the orb's place in every frame: hides an orb without one.
    pub(crate) fn keep(&self) -> impl IntoElement + use<> {
        let inner = self.0.clone();
        gpui::canvas(
            |_, _, _| (),
            move |_, (), _, _| {
                if !inner.placed.replace(false) && !std::mem::take(&mut *inner.shown.borrow_mut()).is_empty() {
                    inner.seat.style().set_property("visibility", "hidden").ok();
                }
            },
        )
        .absolute()
        .size_0()
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some((script, loaded)) = self.loaded.take() {
            let _ = script.remove_event_listener_with_callback("load", loaded.as_ref().unchecked_ref());
        }
        call("send", &[&r#"{"op":"stop"}"#.into()]);
        call("send", &[&r#"{"op":"hush"}"#.into()]);
        call("attach", &[&JsValue::UNDEFINED, &JsValue::UNDEFINED]);
        self.seat.remove();
    }
}
