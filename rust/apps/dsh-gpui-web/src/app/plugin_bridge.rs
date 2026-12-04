//! Third-party plugin surfaces: the plugin client runtime page
//! (`plugin-runtime.html`, built from `apps/web/src/gpui-bridge.ts`) runs the
//! browser halves of installed plugins in a same-origin iframe, and this module
//! lays that iframe over the rectangle GPUI reserves for one surface.
//!
//! The runtime document exposes `window.__dshPluginBridge` with `ready`,
//! `sections()`, `show({kind, id})`, and `clear()`. One surface shows at a
//! time; every frame that does not paint the viewport hides the iframe.

use std::cell::{Cell, RefCell};

use gpui::{Bounds, IntoElement, Pixels, Styled};
use wasm_bindgen::{JsCast, JsValue};

/// Runtime page path, relative to the GPUI document.
const RUNTIME_PAGE: &str = "plugin-runtime.html";

/// Settings section ids the GPUI client draws natively.
const NATIVE_SECTIONS: [&str; 5] = ["general", "models", "agent-presets", "remote-connection", "plugins"];

/// One plugin-registered settings section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PluginSection {
    pub id: String,
    pub label: String,
}

struct Runtime {
    element: web_sys::HtmlIFrameElement,
    placed: RefCell<String>,
    shown: RefCell<Option<String>>,
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static PAINTED: Cell<bool> = const { Cell::new(false) };
}

/// Mount the hidden runtime iframe once.
pub(super) fn ensure_mounted() {
    RUNTIME.with_borrow_mut(|runtime| {
        if runtime.is_some() {
            return;
        }
        *runtime = mount();
    });
}

fn mount() -> Option<Runtime> {
    let document = web_sys::window()?.document()?;
    let element = document
        .create_element("iframe")
        .ok()?
        .dyn_into::<web_sys::HtmlIFrameElement>()
        .ok()?;
    element.set_attribute("title", "Plugins").ok()?;
    element.set_attribute("data-plugin-runtime", "iframe").ok()?;
    let style = element.style();
    for (name, value) in [("position", "fixed"), ("border", "0"), ("visibility", "hidden"), ("left", "0"), ("top", "0"), ("width", "1px"), ("height", "1px")] {
        style.set_property(name, value).ok()?;
    }
    element.set_src(RUNTIME_PAGE);
    document.body()?.append_child(&element).ok()?;
    Some(Runtime { element, placed: RefCell::default(), shown: RefCell::default() })
}

/// The runtime's bridge object once its document has evaluated.
fn bridge(runtime: &Runtime) -> Option<JsValue> {
    let window = runtime.element.content_window()?;
    let bridge = js_sys::Reflect::get(&window, &JsValue::from_str("__dshPluginBridge")).ok()?;
    (!bridge.is_undefined()).then_some(bridge)
}

fn call(bridge: &JsValue, method: &str, argument: Option<&JsValue>) -> Option<JsValue> {
    let function = js_sys::Reflect::get(bridge, &JsValue::from_str(method))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    match argument {
        Some(argument) => function.call1(bridge, argument).ok(),
        None => function.call0(bridge).ok(),
    }
}

fn text(value: &JsValue, field: &str) -> Option<String> {
    js_sys::Reflect::get(value, &JsValue::from_str(field)).ok()?.as_string()
}

/// Plugin settings sections the GPUI client does not draw natively; empty
/// until the runtime has booted.
pub(super) fn sections() -> Vec<PluginSection> {
    RUNTIME.with_borrow(|runtime| {
        let Some(bridge) = runtime.as_ref().and_then(bridge) else {
            return Vec::new();
        };
        let Some(rows) = call(&bridge, "sections", None) else {
            return Vec::new();
        };
        js_sys::Array::from(&rows)
            .iter()
            .filter_map(|row| {
                let id = text(&row, "id")?;
                let label = text(&row, "label").unwrap_or_else(|| id.clone());
                (!NATIVE_SECTIONS.contains(&id.as_str())).then_some(PluginSection { id, label })
            })
            .collect()
    })
}

/// Whether the runtime document exists but has not listed sections yet.
pub(super) fn booting() -> bool {
    RUNTIME.with_borrow(|runtime| runtime.as_ref().is_some_and(|runtime| bridge(runtime).is_none()))
}

fn show(runtime: &Runtime, id: &str) {
    if runtime.shown.borrow().as_deref() == Some(id) {
        return;
    }
    let Some(bridge) = bridge(runtime) else { return };
    let content = js_sys::Object::new();
    js_sys::Reflect::set(&content, &JsValue::from_str("kind"), &JsValue::from_str("settings.section")).ok();
    js_sys::Reflect::set(&content, &JsValue::from_str("id"), &JsValue::from_str(id)).ok();
    call(&bridge, "show", Some(&content));
    *runtime.shown.borrow_mut() = Some(id.to_owned());
}

fn place(runtime: &Runtime, bounds: Bounds<Pixels>) {
    let key = format!("{bounds:?}");
    if *runtime.placed.borrow() == key {
        return;
    }
    let style = runtime.element.style();
    for (name, value) in [
        ("left", f32::from(bounds.left())),
        ("top", f32::from(bounds.top())),
        ("width", f32::from(bounds.size.width)),
        ("height", f32::from(bounds.size.height)),
    ] {
        style.set_property(name, &format!("{value}px")).ok();
    }
    style.set_property("visibility", "visible").ok();
    *runtime.placed.borrow_mut() = key;
    recomposite(&runtime.element);
}

/// Chromium can keep presenting stale canvas tiles beside a frame that was
/// just moved over the canvas, so the dialog chrome around it reads blank
/// until something repaints. Touch a paint-only property once the move has
/// been composited so the page recomposites.
fn recomposite(element: &web_sys::HtmlIFrameElement) {
    let Some(window) = web_sys::window() else { return };
    let element = element.clone();
    let nudge = wasm_bindgen::closure::Closure::once_into_js(move || {
        let style = element.style();
        let next = if style.get_property_value("border-radius").ok().as_deref() == Some("0.01px") {
            "0px"
        } else {
            "0.01px"
        };
        style.set_property("border-radius", next).ok();
    });
    window
        .set_timeout_with_callback_and_timeout_and_arguments_0(nudge.unchecked_ref(), 100)
        .ok();
}

fn hide(runtime: &Runtime) {
    if !std::mem::take(&mut *runtime.placed.borrow_mut()).is_empty() {
        runtime.element.style().set_property("visibility", "hidden").ok();
    }
    if runtime.shown.borrow_mut().take().is_some() {
        if let Some(bridge) = bridge(runtime) {
            call(&bridge, "clear", None);
        }
    }
}

/// The area the plugin surface `id` covers; shows it there while painted.
pub(super) fn viewport(id: String) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, (), _, _| {
            RUNTIME.with_borrow(|runtime| {
                if let Some(runtime) = runtime {
                    show(runtime, &id);
                    place(runtime, bounds);
                    PAINTED.set(true);
                }
            });
        },
    )
    .size_full()
}

/// Hides the surface when no viewport painted it this frame. Must be painted
/// after every viewport.
pub(super) fn sweep() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |_, (), _, _| {
            if !PAINTED.replace(false) {
                RUNTIME.with_borrow(|runtime| {
                    if let Some(runtime) = runtime {
                        hide(runtime);
                    }
                });
            }
        },
    )
    .absolute()
    .size_0()
}

/// Whether the caller should repaint next frame: the runtime is still booting,
/// or the selected surface `id` has not been shown yet.
pub(super) fn pending(id: Option<&str>) -> bool {
    RUNTIME.with_borrow(|runtime| {
        let Some(runtime) = runtime else { return false };
        bridge(runtime).is_none() || id.is_some_and(|id| runtime.shown.borrow().as_deref() != Some(id))
    })
}
