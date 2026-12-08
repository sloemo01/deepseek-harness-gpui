//! Third-party plugin surfaces: the plugin client runtime page
//! (`plugin-runtime.html`, built from `apps/web/src/gpui-bridge.ts`) runs the
//! browser halves of installed plugins in a same-origin iframe, and this module
//! lays that iframe over the rectangle GPUI reserves for one surface.
//!
//! The runtime document exposes `window.__dshPluginBridge` with `ready`,
//! `sections()`, `show({kind, id})`, and `clear()`. One surface shows at a
//! time; every frame that does not paint the viewport hides the iframe.

use std::cell::{Cell, RefCell};

use gpui::{Bounds, IntoElement, ParentElement, Pixels, Styled, div};

use crate::app::plugin_bridge::{CallbackHandler, ComposerStyle, PluginSection, SlotEntry, issued_callbacks};
use wasm_bindgen::{JsCast, JsValue};

/// Runtime page path, relative to the GPUI document.
const RUNTIME_PAGE: &str = "plugin-runtime.html";

/// Settings section ids the GPUI client draws natively.
const NATIVE_SECTIONS: [&str; 5] = ["general", "models", "agent-presets", "remote-connection", "plugins"];

struct Runtime {
    element: web_sys::HtmlIFrameElement,
    placed: RefCell<String>,
    shown: RefCell<Option<String>>,
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static PAINTED: Cell<bool> = const { Cell::new(false) };
    /// When a frame last moved; GPUI keeps presenting fresh canvas frames for
    /// a moment after, because the compositor can otherwise show the canvas
    /// layer beside the moved frame with a discarded drawing buffer.
    static LAST_PLACED: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    /// A modal dialog covers the window this frame; surfaces under it hide,
    /// since frames always stack above the canvas.
    static MODAL: Cell<bool> = const { Cell::new(false) };
    static SURFACES: RefCell<std::collections::HashMap<String, Surface>> = RefCell::default();
}

/// Mark that a modal dialog covers the window in the frame being rendered.
pub(crate) fn set_modal(modal: bool) {
    MODAL.set(modal);
}

/// Surface frame page path, relative to the GPUI document.
const SURFACE_PAGE: &str = "plugin-surface.html";

/// One GPUI-owned frame the runtime portals plugin content into.
struct Surface {
    element: web_sys::HtmlIFrameElement,
    placed: RefCell<String>,
    attached: RefCell<Option<String>>,
    painted: Cell<bool>,
    measured: Cell<(f32, f32)>,
}

/// A `'static` copy of `id`, leaked once per distinct value; plugin ids and
/// element ids derived from them form a small, bounded set.
pub(crate) fn intern(id: &str) -> &'static str {
    thread_local! {
        static INTERNED: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    INTERNED.with_borrow_mut(|interned| {
        interned.iter().copied().find(|known| *known == id).unwrap_or_else(|| {
            let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
            interned.push(leaked);
            leaked
        })
    })
}

/// Browser startup keeps the existing eager probe; native defers it.
pub(crate) fn probe_after_input() {}

pub(crate) fn content_settled() {}

/// Browser GPUI development already composes the runtime document itself;
/// the native shared-carrier overlay has no separate view to place here.
pub(crate) fn shared_overlay() -> impl IntoElement {
    div().size_0()
}

/// Mount the hidden runtime iframe once.
/// The browser build always draws its own shell.
pub(crate) fn sync_fullscreen(_fullscreen: bool) {}

pub(crate) fn full_client_active() -> bool {
    false
}

pub(crate) fn ensure_mounted() {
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
    for (name, value) in [("position", "fixed"), ("border", "0"), ("visibility", "hidden"), ("opacity", "0.999"), ("left", "0"), ("top", "0"), ("width", "1px"), ("height", "1px")] {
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
pub(crate) fn sections() -> Vec<PluginSection> {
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
pub(crate) fn booting() -> bool {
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
    place_frame(&runtime.element, &runtime.placed, bounds);
}

fn place_frame(element: &web_sys::HtmlIFrameElement, placed: &RefCell<String>, bounds: Bounds<Pixels>) {
    let key = format!("{bounds:?}");
    if *placed.borrow() == key {
        return;
    }
    let style = element.style();
    for (name, value) in [
        ("left", f32::from(bounds.left())),
        ("top", f32::from(bounds.top())),
        ("width", f32::from(bounds.size.width)),
        ("height", f32::from(bounds.size.height)),
    ] {
        style.set_property(name, &format!("{value}px")).ok();
    }
    style.set_property("visibility", "visible").ok();
    *placed.borrow_mut() = key;
    recomposite(element);
    LAST_PLACED.set(crate::platform::date_now());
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
pub(crate) fn viewport(id: String) -> impl IntoElement {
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
/// Unhosted plugin entries for diagnostic snapshots; the Web build reports none.
pub(crate) fn unhosted_report() -> serde_json::Value {
    serde_json::Value::Array(Vec::new())
}

/// Plugin surfaces for diagnostic snapshots; the Web build reports none.
pub(crate) fn surfaces_report() -> serde_json::Value {
    serde_json::Value::Array(Vec::new())
}

pub(crate) fn sweep() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |_, (), window, _| {
            ensure_mounted();
            MODAL.set(false);
            // Plugin launchers and seats appear once the runtime lists them.
            if booting() || crate::platform::date_now() - LAST_PLACED.get() < 400.0 {
                window.request_animation_frame();
            }
            if !PAINTED.replace(false) {
                RUNTIME.with_borrow(|runtime| {
                    if let Some(runtime) = runtime {
                        hide(runtime);
                    }
                });
            }
            SURFACES.with_borrow(|surfaces| {
                for surface in surfaces.values() {
                    if !surface.painted.replace(false)
                        && !std::mem::take(&mut *surface.placed.borrow_mut()).is_empty()
                    {
                        surface.element.style().set_property("visibility", "hidden").ok();
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Whether the caller should repaint next frame: the runtime is still booting,
/// or the selected surface `id` has not been shown yet.
pub(crate) fn pending(id: Option<&str>) -> bool {
    RUNTIME.with_borrow(|runtime| {
        let Some(runtime) = runtime else { return false };
        bridge(runtime).is_none() || id.is_some_and(|id| runtime.shown.borrow().as_deref() != Some(id))
    })
}

fn runtime_bridge() -> Option<JsValue> {
    RUNTIME.with_borrow(|runtime| runtime.as_ref().and_then(bridge))
}

/// Third-party registrations of the slots GPUI hosts; empty until the runtime
/// has booted.
pub(crate) fn catalog() -> Vec<SlotEntry> {
    thread_local! {
        static CACHE: RefCell<(f64, Vec<SlotEntry>)> = const { RefCell::new((f64::NEG_INFINITY, Vec::new())) };
    }
    // Seats ask several times per frame; registrations change rarely.
    let now = crate::platform::date_now();
    CACHE.with_borrow_mut(|(read_at, entries)| {
        if now - *read_at > 250.0 {
            *entries = read_catalog();
            *read_at = now;
        }
        entries.clone()
    })
}

fn read_catalog() -> Vec<SlotEntry> {
    ensure_mounted();
    let Some(rows) = runtime_bridge().and_then(|bridge| call(&bridge, "catalog", None)) else {
        return Vec::new();
    };
    js_sys::Array::from(&rows)
        .iter()
        .filter_map(|row| {
            Some(SlotEntry {
                slot: text(&row, "slot")?,
                key: text(&row, "key"),
                id: text(&row, "id"),
                label: text(&row, "label"),
            })
        })
        .collect()
}

/// Whether some third-party plugin registered into `slot`.
pub(crate) fn has_slot(slot: &str) -> bool {
    catalog().iter().any(|entry| entry.slot == slot)
}

/// Painted rectangles of surface `id`, in frame coordinates.
fn measured_rects(id: &str) -> Vec<(f64, f64, f64, f64)> {
    let Some(size) = runtime_bridge().and_then(|bridge| call(&bridge, "measure", Some(&JsValue::from_str(id)))) else {
        return Vec::new();
    };
    let Ok(rects) = js_sys::Reflect::get(&size, &JsValue::from_str("rects")) else { return Vec::new() };
    js_sys::Array::from(&rects)
        .iter()
        .filter_map(|rect| {
            let field = |name: &str| js_sys::Reflect::get(&rect, &JsValue::from_str(name)).ok()?.as_f64();
            Some((field("x")?, field("y")?, field("width")?, field("height")?))
        })
        .collect()
}

/// Composer layout surface `id` measures, when it hosts a composer seat.
pub(crate) fn composer_style(id: &str) -> Option<ComposerStyle> {
    let size = runtime_bridge().and_then(|bridge| call(&bridge, "measure", Some(&JsValue::from_str(id))))?;
    let json = js_sys::JSON::stringify(&size).ok()?.as_string()?;
    ComposerStyle::from_json(&serde_json::from_str(&json).ok()?)
}

/// Content size of surface `id` in CSS pixels, once attached.
pub(crate) fn measure(id: &str) -> Option<(f32, f32)> {
    let size = runtime_bridge().and_then(|bridge| call(&bridge, "measure", Some(&JsValue::from_str(id))))?;
    let field = |name: &str| js_sys::Reflect::get(&size, &JsValue::from_str(name)).ok()?.as_f64();
    Some((field("width")? as f32, field("height")? as f32))
}

/// Scope session-scoped plugin entries render in.
pub(crate) fn set_session(session: Option<&str>) {
    if let Some(bridge) = runtime_bridge() {
        let session = session.map_or(JsValue::UNDEFINED, JsValue::from_str);
        call(&bridge, "setSession", Some(&session));
    }
}

fn mount_surface(id: &str) -> Option<Surface> {
    let document = web_sys::window()?.document()?;
    let element = document.create_element("iframe").ok()?.dyn_into::<web_sys::HtmlIFrameElement>().ok()?;
    element.set_attribute("title", "Plugin").ok()?;
    element.set_attribute("data-plugin-surface", id).ok()?;
    let style = element.style();
    // A fully opaque frame lets Chromium's compositor cull canvas tiles it
    // only partly covers, which blanks GPUI chrome beside the frame.
    for (name, value) in [("position", "fixed"), ("border", "0"), ("visibility", "hidden"), ("background", "transparent"), ("opacity", "0.999")] {
        style.set_property(name, value).ok()?;
    }
    element.set_attribute("allowtransparency", "true").ok()?;
    element.set_src(SURFACE_PAGE);
    document.body()?.append_child(&element).ok()?;
    Some(Surface { element, placed: RefCell::default(), attached: RefCell::default(), painted: Cell::new(false), measured: Cell::new((0.0, 0.0)) })
}

/// [`surface`] whose owner callbacks reach `handler`; `content` issues them as
/// `{ "$callback": name }` markers in its `owner`. Painting it takes the
/// runtime's queued calls and runs each, after the frame, through the handler
/// of the surface that issued its name.
pub(crate) fn surface_with_callbacks(id: String, content: String, handler: CallbackHandler) -> impl IntoElement {
    thread_local! {
        static HANDLERS: RefCell<std::collections::HashMap<String, (String, CallbackHandler)>> = RefCell::default();
    }
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id.clone(), (content.clone(), handler)));
    div().size_full().child(surface(id, content)).child(gpui::canvas(
        |_, _, _| {},
        |_, (), _, cx| {
            let Some(calls) = runtime_bridge().and_then(|bridge| call(&bridge, "takeCallbacks", None)) else { return };
            for row in js_sys::Array::from(&calls).iter() {
                let (Some(surface), Some(name)) = (text(&row, "surface"), text(&row, "name")) else { continue };
                let Some((content, handler)) = HANDLERS.with_borrow(|handlers| handlers.get(&surface).cloned()) else { continue };
                if !issued_callbacks(&content).contains(&name) {
                    continue;
                }
                let args = js_sys::Reflect::get(&row, &JsValue::from_str("args"))
                    .ok()
                    .and_then(|args| js_sys::JSON::stringify(&args).ok())
                    .and_then(|json| json.as_string())
                    .and_then(|json| serde_json::from_str::<Vec<serde_json::Value>>(&json).ok())
                    .unwrap_or_default();
                cx.defer(move |cx| handler(&name, &args, cx));
            }
        },
    ).absolute().size_0())
}

/// The area surface `id` covers, showing `content` (the JSON of a runtime
/// `SurfaceContent`) there while painted.
pub(crate) fn surface(id: String, content: String) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            ensure_mounted();
            if MODAL.get() {
                return;
            }
            SURFACES.with_borrow_mut(|surfaces| {
                if !surfaces.contains_key(&id) {
                    let Some(surface) = mount_surface(&id) else { return };
                    surfaces.insert(id.clone(), surface);
                }
                let surface = &surfaces[&id];
                if surface.attached.borrow().as_deref() != Some(content.as_str()) {
                    let parsed = js_sys::JSON::parse(&content).unwrap_or(JsValue::NULL);
                    let attached = runtime_bridge()
                        .and_then(|bridge| {
                            let args = js_sys::Array::of2(&JsValue::from_str(&id), &parsed);
                            let function = js_sys::Reflect::get(&bridge, &JsValue::from_str("attach")).ok()?;
                            function.dyn_into::<js_sys::Function>().ok()?.apply(&bridge, &args).ok()
                        })
                        .is_some_and(|value| value.is_truthy());
                    if attached {
                        *surface.attached.borrow_mut() = Some(content.clone());
                    } else {
                        window.request_animation_frame();
                    }
                }
                // A size change re-lays out seats sized from `measure`.
                if let Some(size) = measure(&id) {
                    if surface.measured.replace(size) != size {
                        window.request_animation_frame();
                    }
                }
                place_frame(&surface.element, &surface.placed, bounds);
                surface.painted.set(true);
            });
        },
    )
    .size_full()
}

/// A window-sized surface for overlay slots: the frame covers the window but
/// only the rectangles its content paints are visible and take input.
pub(crate) fn overlay(id: &'static str, slot: &'static str) -> impl IntoElement {
    let content = serde_json::json!({ "kind": "slot", "slot": slot }).to_string();
    div()
        .absolute()
        .inset_0()
        .child(surface(id.to_owned(), content))
        .child(
            gpui::canvas(
                |_, _, _| {},
                move |_, (), _, _| {
                    let rects = measured_rects(id);
                    let clip = if rects.is_empty() {
                        "inset(100%)".to_owned()
                    } else {
                        let path: String = rects
                            .iter()
                            .map(|(x, y, w, h)| format!("M{x} {y}h{w}v{h}h{}z", -w))
                            .collect();
                        format!("path('{path}')")
                    };
                    // An overlay with nothing to show leaves the window's compositing alone.
                    let visibility = if rects.is_empty() { "hidden" } else { "visible" };
                    SURFACES.with_borrow(|surfaces| {
                        if let Some(surface) = surfaces.get(id) {
                            let style = surface.element.style();
                            style.set_property("clip-path", &clip).ok();
                            style.set_property("visibility", visibility).ok();
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        )
}
