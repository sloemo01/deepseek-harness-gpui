use super::{
    atlas::WebAtlas,
    events,
    RendererStats,
    platform::{self as web_platform, LaunchOptionsSnapshot},
};
use crate::field::{self, Mirror, Moved};
use crate::field_menu::{self, FieldMenu, FieldWish};
use crate::touch::{self, Keyboard, Touch, Wish};
use crate::gpu_renderer::GpuRenderer;
use crate::{
    AnyWindowHandle, Bounds, Capslock, ClipboardItem, DevicePixels, DispatchEventResult, GpuSpecs,
    KeyDownEvent, KeyUpEvent, Keystroke, LayOut, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, PlatformAtlas,
    PlatformDisplay, PlatformInput, PlatformInputHandler, PlatformWindow, Point, PromptButton,
    PromptLevel, RequestFrameOptions, Scene, ScrollDelta, ScrollWheelEvent, ShownField, Size, TouchPhase,
    UnderFinger,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowParams,
    point, px, size,
};
use futures::channel::oneshot;
use raw_window_handle as rwh;
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::{Rc, Weak},
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Maximum delay between clicks counted as one multi-click, in milliseconds.
const MULTI_CLICK_INTERVAL_MS: f64 = 500.0;
/// Maximum pointer travel between clicks counted as one multi-click.
const MULTI_CLICK_DISTANCE: f32 = 4.0;
/// Two taps of a finger land further apart than two clicks.
const TAP_REPEAT_DISTANCE: f32 = 24.0;
/// Pixels per page for `WheelEvent.DOM_DELTA_PAGE`, expressed in lines.
const LINES_PER_PAGE: f32 = 20.0;

thread_local! {
    static LAST_STATS: Cell<RendererStats> = Cell::new(RendererStats::default());
}

/// Renderer and atlas counters from the most recently drawn frame.
pub fn last_renderer_stats() -> RendererStats {
    LAST_STATS.get()
}

#[derive(Default)]
struct Callbacks {
    request_frame: Option<Box<dyn FnMut(RequestFrameOptions)>>,
    input: Option<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active_status_change: Option<Box<dyn FnMut(bool)>>,
    hover_status_change: Option<Box<dyn FnMut(bool)>>,
    resize: Option<Box<dyn FnMut(Size<Pixels>, f32)>>,
    moved: Option<Box<dyn FnMut()>>,
    should_close: Option<Box<dyn FnMut() -> bool>>,
    close: Option<Box<dyn FnOnce()>>,
    appearance_changed: Option<Box<dyn FnMut()>>,
    hit_test_window_control: Option<Box<dyn FnMut() -> Option<WindowControlArea>>>,
    hit_test_finger: Option<Box<dyn FnMut(Point<Pixels>) -> UnderFinger>>,
}

/// Takes a callback out of its slot, runs it without holding the borrow, and
/// restores it unless it was replaced meanwhile.
macro_rules! with_callback {
    ($inner:expr, $slot:ident, |$callback:ident| $body:expr) => {{
        let taken = $inner.callbacks.borrow_mut().$slot.take();
        taken.map(|mut $callback| {
            let result = $body;
            let mut callbacks = $inner.callbacks.borrow_mut();
            if callbacks.$slot.is_none() {
                callbacks.$slot = Some($callback);
            }
            result
        })
    }};
}

#[derive(Default)]
struct ClickState {
    last_time: f64,
    last_position: Point<Pixels>,
    last_button: Option<MouseButton>,
    count: usize,
}

struct Listener {
    target: web_sys::EventTarget,
    kind: &'static str,
    closure: Closure<dyn FnMut(JsValue)>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.target
            .remove_event_listener_with_callback(self.kind, self.closure.as_ref().unchecked_ref())
            .ok();
    }
}

/// The backends `wgpu` may use: WebGPU, or WebGL2 where the browser has no
/// WebGPU, as on every page that came over plain HTTP from another computer.
/// `localStorage["gpui-renderer"]` set to `webgl2` (or `wgpu-gl`) forces
/// WebGL2, and so does an address that ends in `#webgl`.
fn selected_gpu_backends() -> ::wgpu::Backends {
    let choice = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("gpui-renderer").ok().flatten());
    match choice.as_deref() {
        Some("webgl2" | "wgpu-gl") => ::wgpu::Backends::GL,
        _ if webgpu_given_up() => ::wgpu::Backends::GL,
        _ => ::wgpu::Backends::BROWSER_WEBGPU | ::wgpu::Backends::GL,
    }
}

/// Set for the rest of the tab's life once WebGPU failed in WebKit.
const WEBGPU_GIVEN_UP: &str = "gpui-webgpu-given-up";
/// Set once the device was lost after the start.
const WEBGPU_LOST: &str = "gpui-webgpu-lost";
/// An error this soon after the start can leave the page blank.
const STARTING_MS: f64 = 5000.0;

thread_local! {
    /// When WebGPU started, on the clock of `performance.now()`.
    static WEBGPU_STARTED: Cell<f64> = const { Cell::new(0.0) };
}

fn in_webkit() -> bool {
    web_sys::window()
        .and_then(|window| window.navigator().user_agent().ok())
        .is_some_and(|agent| touch::is_webkit(&agent))
}

/// Whether WebKit draws this page with WebGPU. `None` in another browser, and
/// where WebKit offers a page no WebGPU.
pub fn webgpu_in_use() -> Option<bool> {
    let navigator = web_sys::window()?.navigator();
    if !in_webkit() {
        return None;
    }
    if WEBGPU_STARTED.get() > 0.0 {
        return Some(true);
    }
    let offered = js_sys::Reflect::get(&navigator, &"gpu".into())
        .is_ok_and(|gpu| !gpu.is_undefined() && !gpu.is_null());
    offered.then_some(false)
}

/// Load the page again and draw it with WebGPU, or with WebGL2 from now on.
pub fn draw_with_webgpu(webgpu: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = match webgpu {
            true => storage.remove_item("gpui-renderer"),
            false => storage.set_item("gpui-renderer", "webgl2"),
        };
    }
    if let Some(storage) = session_storage() {
        let _ = storage.remove_item(WEBGPU_GIVEN_UP);
        let _ = storage.remove_item(WEBGPU_LOST);
    }
    let location = window.location();
    let _ = location.set_hash("");
    let _ = location.reload();
}

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn webgpu_given_up() -> bool {
    let asked = web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .is_some_and(|hash| hash == "#webgl");
    asked
        || session_storage()
            .is_some_and(|storage| storage.get_item(WEBGPU_GIVEN_UP).ok().flatten().is_some())
}

/// Load the page again with WebGL2: a canvas that had a WebGPU context takes no
/// other. `false` if that is in use already, or if the browser cannot remember
/// it, which would reload forever.
fn reload_with_webgl() -> bool {
    !webgpu_given_up()
        && session_storage().is_some_and(|storage| storage.set_item(WEBGPU_GIVEN_UP, "1").is_ok())
        && web_sys::window().is_some_and(|window| window.location().reload().is_ok())
}

/// WebKit's WebGPU device reported an error that nothing handled.
fn webgpu_failed(lost: bool, message: String) {
    web_sys::console::error_1(&format!("gpui renderer: WebGPU: {message}").into());
    let starting = page_time() - WEBGPU_STARTED.get() < STARTING_MS;
    if starting && reload_with_webgl() {
        return;
    }
    if !lost {
        return;
    }
    // Nothing draws without the device. A second loss in the same tab gives
    // WebGPU up, so the page does not keep reloading.
    let again = session_storage().is_none_or(|storage| {
        storage.get_item(WEBGPU_LOST).ok().flatten().is_some()
            || storage.set_item(WEBGPU_LOST, "1").is_err()
    });
    if !(again && reload_with_webgl())
        && let Some(window) = web_sys::window()
    {
        window.location().reload().ok();
    }
}

fn page_time() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |clock| clock.now())
}

/// Whether nothing at all was drawn on `canvas` in the current task. No theme
/// is black in every pixel.
fn is_blank(canvas: &web_sys::HtmlCanvasElement) -> bool {
    const SIDE: u32 = 16;
    let read = || {
        let small = document().create_element("canvas").ok()?;
        let small = small.dyn_into::<web_sys::HtmlCanvasElement>().ok()?;
        small.set_width(SIDE);
        small.set_height(SIDE);
        let context = small.get_context("2d").ok()??;
        let context = context.dyn_into::<web_sys::CanvasRenderingContext2d>().ok()?;
        let side = f64::from(SIDE);
        context
            .draw_image_with_html_canvas_element_and_dw_and_dh(canvas, 0.0, 0.0, side, side)
            .ok()?;
        Some(context.get_image_data(0.0, 0.0, side, side).ok()?.data().0)
    };
    read().is_some_and(|pixels| pixels.chunks_exact(4).all(|pixel| pixel[..3] == [0, 0, 0]))
}

struct WebWindowState {
    canvas: web_sys::HtmlCanvasElement,
    ime: web_sys::HtmlTextAreaElement,
    /// `wgpu`, once the browser hands out its device.
    renderer: Option<GpuRenderer>,
    /// The canvas shows a picture.
    drawn: bool,
    atlas: Arc<WebAtlas>,
    display: Rc<dyn PlatformDisplay>,
    logical_size: Size<Pixels>,
    scale_factor: f32,
    device_size: Size<DevicePixels>,
    mouse_position: Point<Pixels>,
    modifiers: Modifiers,
    capslock: Capslock,
    pressed_button: Option<MouseButton>,
    active: bool,
    hovered: bool,
    composing: bool,
    pending_paste: Option<Keystroke>,
    click: ClickState,
    input_handler: Option<PlatformInputHandler>,
    title: String,
}

pub(crate) struct WebWindowInner {
    state: RefCell<WebWindowState>,
    callbacks: RefCell<Callbacks>,
    listeners: RefCell<Vec<Listener>>,
    resize_observer: RefCell<Option<(web_sys::ResizeObserver, Closure<dyn FnMut(JsValue)>)>>,
    animation_frame: RefCell<Option<Closure<dyn FnMut(f64)>>>,
    /// The frame the browser was asked for and has not given yet.
    animation_frame_id: Cell<Option<i32>>,
    frames_rest: Cell<bool>,
    /// WebKit draws with WebGPU, and its first picture is still to be checked.
    unchecked_webgpu: Cell<bool>,
    /// Render the next frame even if nothing changed, once.
    force_render: Cell<bool>,
    /// The scale of Safari's pinch gesture so far.
    gesture_scale: Cell<f32>,
    touch: RefCell<Touch>,
    /// A phone or tablet: the keyboard is on the screen, so the textarea is
    /// focused only for typing, and the window is active without it.
    touch_device: bool,
    /// What the app asked of the keyboard while the current tap was handled.
    keyboard_wish: Cell<Wish>,
    /// The textarea holds what the focused field shows. Only for WebKit: other
    /// touch keyboards compose words anew that a field already holds.
    mirrors: bool,
    page_field: RefCell<PageField>,
    /// A frame was drawn since the textarea was last compared with it.
    field_due: Cell<bool>,
    /// The caret may have gone out of view: the keyboard opened, or text came in.
    caret_due: Cell<bool>,
    /// The selection that the open menu is at.
    menu_at: Cell<Bounds<Pixels>>,
}

/// What the textarea holds, and where it is.
#[derive(Default)]
struct PageField {
    mirror: Option<Mirror>,
    /// Left, top, width, height, line height and letter spacing.
    place: [f32; 6],
    /// The browser changed the text by itself.
    dirty: bool,
    /// gpui's text changed since; what the browser says of the selection is old.
    stale: bool,
    /// When the keyboard last moved the caret.
    moved_at: f64,
}

fn menu_over(shown: &ShownField) -> FieldMenu {
    let mirror = Mirror::of(shown);
    FieldMenu {
        at: shown.selection_bounds,
        selected: !shown.selection.is_empty(),
        empty: mirror.value.is_empty(),
        secret: mirror.is_secret(),
    }
}

/// How far the page is zoomed in by a pinch, which shows only part of its width.
/// `scale` is no measure of it: Safari counts its own page zoom in, and that
/// makes the page itself narrower.
fn pinched(viewport: &web_sys::VisualViewport) -> f64 {
    let page = document().document_element().map_or(0, |root| root.client_width());
    f64::from(page) / viewport.width().max(1.0)
}

/// A browser's own bars take less of the page than any keyboard.
const LEAST_KEYBOARD: f64 = 120.0;

/// A gpui window backed by one `<canvas>`.
pub(crate) struct WebWindow(Rc<WebWindowInner>);

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("the web backend requires a DOM document")
}

fn device_pixel_ratio() -> f32 {
    web_sys::window().map_or(1.0, |window| window.device_pixel_ratio() as f32)
}

fn set_style(element: &web_sys::HtmlElement, properties: &[(&str, &str)]) {
    // Set CSSOM properties individually so strict Host style-src rules apply.
    let style = element.style();
    for &(name, value) in properties {
        style
            .set_property(name, value)
            .expect("invalid GPUI style property");
    }
}

fn find_or_create_canvas(options: &LaunchOptionsSnapshot) -> web_sys::HtmlCanvasElement {
    let document = document();
    if let Some(element) = options
        .canvas_id
        .as_deref()
        .and_then(|id| document.get_element_by_id(id))
    {
        return element
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("the configured gpui canvas id names a non-canvas element");
    }
    let canvas = document
        .create_element("canvas")
        .expect("createElement(canvas) failed")
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .expect("createElement(canvas) returned a non-canvas");
    set_style(
        &canvas,
        &[
            ("position", "fixed"),
            ("inset", "0"),
            ("width", "100vw"),
            ("height", "100vh"),
            ("height", "100dvh"),
            ("display", "block"),
            ("outline", "none"),
            ("touch-action", "none"),
        ],
    );
    if let Some(id) = &options.canvas_id {
        canvas.set_id(id);
    }
    document
        .body()
        .expect("the web backend requires a <body>")
        .append_child(&canvas)
        .expect("appending the gpui canvas failed");
    canvas
}

/// How wide the browser draws `text` in the textarea, without letter spacing.
fn natural_width(text: &str) -> f32 {
    thread_local! {
        static MEASURE: Option<web_sys::CanvasRenderingContext2d> = {
            let canvas = document().create_element("canvas").ok();
            let canvas = canvas.map(|canvas| canvas.unchecked_into::<web_sys::HtmlCanvasElement>());
            let context = canvas.and_then(|canvas| canvas.get_context("2d").ok().flatten());
            let context = context.map(|context| context.unchecked_into::<web_sys::CanvasRenderingContext2d>());
            if let Some(context) = &context {
                context.set_font(&format!("{}px {IME_FAMILY}", field::FONT_SIZE));
            }
            context
        };
    }
    MEASURE.with(|context| {
        let measured = context.as_ref().and_then(|context| context.measure_text(text).ok());
        measured.map_or(0.0, |measured| measured.width() as f32)
    })
}

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |clock| clock.now())
}

const IME_FAMILY: &str = "system-ui, sans-serif";

fn create_ime_textarea() -> web_sys::HtmlTextAreaElement {
    let document = document();
    let textarea = document
        .create_element("textarea")
        .expect("createElement(textarea) failed")
        .dyn_into::<web_sys::HtmlTextAreaElement>()
        .expect("createElement(textarea) returned a non-textarea");
    set_style(
        &textarea,
        &[
            ("position", "fixed"),
            ("left", "0"),
            ("top", "0"),
            ("width", "1px"),
            ("height", "1px"),
            // iOS zooms the page into a focused field with smaller text.
            ("font-size", &format!("{}px", field::FONT_SIZE)),
            ("font-family", IME_FAMILY),
            ("padding", "0"),
            ("border", "0"),
            ("margin", "0"),
            ("opacity", "0"),
            ("resize", "none"),
            ("overflow", "hidden"),
            ("white-space", "pre"),
            ("pointer-events", "none"),
            ("caret-color", "transparent"),
            ("outline", "none"),
            ("z-index", "-1"),
        ],
    );
    for (name, value) in [
        ("autocomplete", "off"),
        ("autocorrect", "off"),
        ("autocapitalize", "off"),
        ("spellcheck", "false"),
        ("aria-hidden", "true"),
        ("tabindex", "-1"),
    ] {
        textarea.set_attribute(name, value).ok();
    }
    document
        .body()
        .expect("the web backend requires a <body>")
        .append_child(&textarea)
        .expect("appending the IME textarea failed");
    textarea
}

fn to_point((x, y): touch::At) -> Point<Pixels> {
    point(px(x), px(y))
}

fn to_phase(phase: touch::Phase) -> TouchPhase {
    match phase {
        touch::Phase::Started => TouchPhase::Started,
        touch::Phase::Moved => TouchPhase::Moved,
        touch::Phase::Ended => TouchPhase::Ended,
    }
}

fn to_moved(scrolled: gpui::Scrolled) -> touch::Moved {
    match scrolled {
        gpui::Scrolled::Nothing => touch::Moved::Nothing,
        gpui::Scrolled::Within(place) => {
            touch::Moved::Within([place.origin.x.0, place.origin.y.0, place.size.width.0, place.size.height.0])
        }
        gpui::Scrolled::Unknown => touch::Moved::Unknown,
    }
}

fn at(position: Point<Pixels>) -> touch::At {
    (position.x.0, position.y.0)
}

fn css_size(canvas: &web_sys::HtmlCanvasElement) -> Size<Pixels> {
    size(
        px(canvas.client_width().max(1) as f32),
        px(canvas.client_height().max(1) as f32),
    )
}

impl WebWindow {
    pub(crate) fn new(
        _handle: AnyWindowHandle,
        _params: WindowParams,
        display: Rc<dyn PlatformDisplay>,
        options: LaunchOptionsSnapshot,
    ) -> anyhow::Result<Self> {
        let canvas = find_or_create_canvas(&options);
        let ime = create_ime_textarea();
        let scale_factor = device_pixel_ratio();
        let logical_size = css_size(&canvas);
        let device_size = size(
            DevicePixels((logical_size.width.0 * scale_factor).round() as i32),
            DevicePixels((logical_size.height.0 * scale_factor).round() as i32),
        );
        canvas.set_width(device_size.width.0 as u32);
        canvas.set_height(device_size.height.0 as u32);
        web_platform::set_current_canvas(Some(canvas.clone()));

        let touch_device = web_sys::window()
            .and_then(|window| window.match_media("(pointer: coarse)").ok().flatten())
            .is_some_and(|query| query.matches());
        let inner = Rc::new(WebWindowInner {
            state: RefCell::new(WebWindowState {
                canvas,
                ime,
                renderer: None,
                drawn: false,
                atlas: Arc::new(WebAtlas::new()),
                display,
                logical_size,
                scale_factor,
                device_size,
                mouse_position: Point::default(),
                modifiers: Modifiers::default(),
                capslock: Capslock::default(),
                pressed_button: None,
                active: touch_device,
                hovered: false,
                composing: false,
                pending_paste: None,
                click: ClickState::default(),
                input_handler: None,
                title: String::new(),
            }),
            callbacks: RefCell::new(Callbacks::default()),
            listeners: RefCell::new(Vec::new()),
            resize_observer: RefCell::new(None),
            animation_frame: RefCell::new(None),
            animation_frame_id: Cell::new(None),
            frames_rest: Cell::new(false),
            unchecked_webgpu: Cell::new(false),
            force_render: Cell::new(false),
            gesture_scale: Cell::new(1.0),
            touch: RefCell::default(),
            touch_device,
            keyboard_wish: Cell::default(),
            mirrors: touch_device && in_webkit(),
            page_field: RefCell::default(),
            field_due: Cell::default(),
            caret_due: Cell::default(),
            menu_at: Cell::default(),
        });
        WebWindowInner::install(&inner);
        WebWindowInner::start_gpu_renderer(&inner, selected_gpu_backends());
        Ok(Self(inner))
    }
}

/// Whether a mouse wheel turned, rather than fingers moving over a trackpad.
/// Browsers don't say; the old `wheelDeltaY` is exactly three times the pixels
/// of a finger scroll and a multiple of 120 for a wheel.
fn turned_wheel(event: &web_sys::WheelEvent) -> bool {
    if event.delta_mode() != web_sys::WheelEvent::DOM_DELTA_PIXEL {
        return true;
    }
    let old = |key: &str| {
        js_sys::Reflect::get(event, &key.into()).ok().and_then(|value| value.as_f64())
    };
    match (old("wheelDeltaX"), old("wheelDeltaY")) {
        (Some(x), Some(y)) => x != -3.0 * event.delta_x() || y != -3.0 * event.delta_y(),
        _ => false,
    }
}

impl WebWindowInner {
    fn install(this: &Rc<Self>) {
        let (canvas, ime) = {
            let state = this.state.borrow();
            (
                state.canvas.clone().unchecked_into::<web_sys::EventTarget>(),
                state.ime.clone().unchecked_into::<web_sys::EventTarget>(),
            )
        };
        let mut listeners = Vec::new();
        let mut listen = |target: &web_sys::EventTarget,
                          kind: &'static str,
                          passive: bool,
                          handler: fn(&WebWindowInner, JsValue)| {
            let weak: Weak<WebWindowInner> = Rc::downgrade(this);
            let closure = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
                if let Some(inner) = weak.upgrade() {
                    handler(&inner, event);
                }
            });
            let options = web_sys::AddEventListenerOptions::new();
            options.set_passive(passive);
            target
                .add_event_listener_with_callback_and_add_event_listener_options(
                    kind,
                    closure.as_ref().unchecked_ref(),
                    &options,
                )
                .expect("addEventListener failed");
            listeners.push(Listener {
                target: target.clone(),
                kind,
                closure,
            });
        };
        listen(&canvas, "pointerdown", false, Self::on_pointer_down);
        listen(&canvas, "pointerup", false, Self::on_pointer_up);
        listen(&canvas, "pointermove", true, Self::on_pointer_move);
        listen(&canvas, "pointerenter", true, Self::on_pointer_enter);
        listen(&canvas, "pointerleave", true, Self::on_pointer_leave);
        listen(&canvas, "pointercancel", true, Self::on_pointer_cancel);
        // No click or mouse events after a touch: they would move the focus.
        listen(&canvas, "touchend", false, |_, event| {
            event.unchecked_into::<web_sys::Event>().prevent_default();
        });
        listen(&canvas, "wheel", false, Self::on_wheel);
        // Safari reports a trackpad pinch as gestures of its own.
        for kind in ["gesturestart", "gesturechange", "gestureend"] {
            listen(&canvas, kind, false, Self::on_gesture);
        }
        listen(&canvas, "contextmenu", false, |_, event| {
            event.unchecked_into::<web_sys::Event>().prevent_default();
        });
        if this.mirrors {
            // While it holds text, the textarea lies over the field it is for.
            // A finger there is one on the canvas, and the browser's own way to
            // select in a field stays off.
            listen(&ime, "pointerdown", false, Self::on_pointer_down);
            listen(&ime, "pointerup", false, Self::on_pointer_up);
            listen(&ime, "pointermove", true, Self::on_pointer_move);
            listen(&ime, "pointerenter", true, Self::on_pointer_enter);
            listen(&ime, "pointerleave", true, Self::on_pointer_leave);
            listen(&ime, "pointercancel", true, Self::on_pointer_cancel);
            listen(&ime, "wheel", false, Self::on_wheel);
            for kind in ["touchstart", "touchend", "contextmenu"] {
                listen(&ime, kind, false, |_, event| {
                    event.unchecked_into::<web_sys::Event>().prevent_default();
                });
            }
            listen(&ime, "beforeinput", false, Self::on_before_input);
            listen(&document().unchecked_into(), "selectionchange", true, |inner, _| {
                inner.on_selection_change();
            });
        }
        listen(&ime, "keydown", false, Self::on_key_down);
        listen(&ime, "keyup", false, Self::on_key_up);
        listen(&ime, "compositionstart", true, Self::on_composition_start);
        listen(&ime, "compositionupdate", true, Self::on_composition_update);
        listen(&ime, "compositionend", true, Self::on_composition_end);
        listen(&ime, "input", true, Self::on_text_input);
        listen(&ime, "paste", false, Self::on_paste);
        listen(&ime, "focus", true, |inner, _| inner.set_active(true));
        listen(&ime, "blur", true, |inner, _| {
            inner.put_field_away();
            field_menu::close();
            if !inner.touch_device {
                inner.set_active(false);
            }
        });
        if this.touch_device {
            // Coming back to the page must not bring the keyboard with it.
            listen(&document().unchecked_into(), "visibilitychange", true, |inner, _| {
                if document().visibility_state() == web_sys::VisibilityState::Hidden {
                    inner.blur_ime();
                }
            });
            if let Some(viewport) = web_sys::window().and_then(|window| window.visual_viewport()) {
                let viewport: web_sys::EventTarget = viewport.unchecked_into();
                for kind in ["resize", "scroll"] {
                    listen(&viewport, kind, true, |inner, _| inner.fit_visual_viewport());
                }
            }
        }
        if let Some(query) = web_platform::dark_mode_query() {
            listen(
                &query.unchecked_into::<web_sys::EventTarget>(),
                "change",
                true,
                |inner, _| {
                    with_callback!(inner, appearance_changed, |callback| callback());
                },
            );
        }
        *this.listeners.borrow_mut() = listeners;

        let weak = Rc::downgrade(this);
        let on_resize = Closure::<dyn FnMut(JsValue)>::new(move |_entries: JsValue| {
            if let Some(inner) = weak.upgrade() {
                inner.on_resize();
            }
        });
        let observer = web_sys::ResizeObserver::new(on_resize.as_ref().unchecked_ref())
            .expect("ResizeObserver is unavailable");
        observer.observe(&this.state.borrow().canvas);
        *this.resize_observer.borrow_mut() = Some((observer, on_resize));

        let weak = Rc::downgrade(this);
        let on_frame = Closure::<dyn FnMut(f64)>::new(move |timestamp: f64| {
            if let Some(inner) = weak.upgrade() {
                inner.on_animation_frame(timestamp);
            }
        });
        *this.animation_frame.borrow_mut() = Some(on_frame);
        this.request_animation_frame();
        if this.touch_device {
            this.fit_visual_viewport();
        } else {
            this.focus_ime();
        }
    }

    /// Keep the canvas above the on-screen keyboard, which covers the page
    /// without resizing it, and undo the panning iOS does to show the field.
    fn fit_visual_viewport(&self) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(viewport) = window.visual_viewport() else {
            return;
        };
        // A pinch-zoomed page is left alone.
        if pinched(&viewport) > 1.01 {
            return;
        }
        if window.scroll_y().is_ok_and(|y| y != 0.0) {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
        let canvas = self.state.borrow().canvas.clone();
        set_style(
            &canvas,
            &[
                ("top", &format!("{}px", viewport.offset_top())),
                ("bottom", "auto"),
                ("height", &format!("{}px", viewport.height())),
            ],
        );
    }

    /// Focuses the IME textarea without holding the state borrow: `focus()`
    /// dispatches the `focus` event synchronously into [`Self::set_active`].
    fn focus_ime(&self) {
        self.caret_due.set(true);
        let ime = self.state.borrow().ime.clone();
        ime.focus().ok();
    }

    fn blur_ime(&self) {
        let ime = self.state.borrow().ime.clone();
        ime.blur().ok();
    }

    fn ime_focused(&self) -> bool {
        let ime = self.state.borrow().ime.clone();
        document()
            .active_element()
            .is_some_and(|element| AsRef::<JsValue>::as_ref(&element) == AsRef::<JsValue>::as_ref(&ime))
    }

    fn wake_frames(&self) {
        self.frames_rest.set(false);
        self.request_animation_frame();
    }

    fn request_animation_frame(&self) {
        if self.animation_frame_id.get().is_some() {
            return;
        }
        let frame = self.animation_frame.borrow();
        let Some(callback) = frame.as_ref() else {
            return;
        };
        let id = web_sys::window()
            .and_then(|window| {
                window
                    .request_animation_frame(callback.as_ref().unchecked_ref())
                    .ok()
            });
        self.animation_frame_id.set(id);
    }

    /// Create the `wgpu` device, which the browser hands out asynchronously,
    /// and render once it is ready.
    fn start_gpu_renderer(this: &Rc<Self>, backends: ::wgpu::Backends) {
        let (canvas, size) = {
            let state = this.state.borrow();
            (state.canvas.clone(), state.device_size)
        };
        let in_webkit = in_webkit();
        let weak = Rc::downgrade(this);
        wasm_bindgen_futures::spawn_local(async move {
            // A canvas holds one context: WebGPU is requested only where the
            // browser grants an adapter, so the GL fallback can still take it.
            let instance =
                ::wgpu::util::new_instance_with_webgpu_detection(::wgpu::InstanceDescriptor {
                    backends,
                    // Asking WebGL whether a frame is done waits for all of the
                    // frame's calls in Safari's GPU process, longer than the rest
                    // of the drawing takes. Nothing here needs the answer.
                    backend_options: ::wgpu::BackendOptions {
                        gl: ::wgpu::GlBackendOptions {
                            fence_behavior: ::wgpu::GlFenceBehavior::AutoFinish,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    ..::wgpu::InstanceDescriptor::new_without_display_handle()
                })
                .await;
            let result = match instance.create_surface(::wgpu::SurfaceTarget::Canvas(canvas)) {
                Ok(surface) => {
                    GpuRenderer::new(&instance, surface, size).await
                }
                Err(error) => Err(error.into()),
            };
            let renderer = match result {
                Ok(renderer) => renderer,
                Err(error) => {
                    web_sys::console::error_1(&format!("gpui renderer: wgpu failed: {error:#}").into());
                    if in_webkit && reload_with_webgl() {
                        return;
                    }
                    if let Some(inner) = weak.upgrade() {
                        inner.tell_page("gpui-failed");
                    }
                    return;
                }
            };
            web_sys::console::log_1(&format!("gpui renderer: wgpu {}", renderer.describe()).into());
            if let Some(inner) = weak.upgrade() {
                if in_webkit && renderer.watch(webgpu_failed) {
                    WEBGPU_STARTED.set(page_time());
                    inner.unchecked_webgpu.set(true);
                }
                inner.state.borrow_mut().renderer = Some(renderer);
                inner.force_render.set(true);
                inner.wake_frames();
            }
        });
    }

    fn on_animation_frame(&self, now: f64) {
        self.animation_frame_id.set(None);
        let actions = self.touch.borrow_mut().frame(now);
        self.perform(actions, now);
        let force_render = self.force_render.take();
        let clock = web_sys::window().and_then(|window| window.performance());
        let tick = clock.and_then(|clock| {
            let ago = std::time::Duration::try_from_secs_f64((clock.now() - now) / 1000.0).ok()?;
            gpui::Instant::now().checked_sub(ago)
        });
        gpui::in_frame(tick, || {
            with_callback!(self, request_frame, |callback| callback(
                RequestFrameOptions {
                    force_render,
                    ..Default::default()
                }
            ))
        });
        self.show_caret();
        self.sync_field(now);
        if !self.frames_rest.get() || self.touch.borrow().wants_frames() {
            self.request_animation_frame();
        }
    }

    fn on_resize(&self) {
        let (logical_size, scale_factor) = {
            let mut state = self.state.borrow_mut();
            let logical_size = css_size(&state.canvas);
            let scale_factor = device_pixel_ratio();
            if logical_size == state.logical_size && scale_factor == state.scale_factor {
                return;
            }
            let device_size = size(
                DevicePixels((logical_size.width.0 * scale_factor).round() as i32),
                DevicePixels((logical_size.height.0 * scale_factor).round() as i32),
            );
            if logical_size.height < state.logical_size.height {
                self.caret_due.set(true);
            }
            state.canvas.set_width(device_size.width.0 as u32);
            state.canvas.set_height(device_size.height.0 as u32);
            state.logical_size = logical_size;
            state.scale_factor = scale_factor;
            state.device_size = device_size;
            (logical_size, scale_factor)
        };
        with_callback!(self, resize, |callback| callback(logical_size, scale_factor));
    }

    fn set_active(&self, active: bool) {
        self.state.borrow_mut().active = active;
        with_callback!(self, active_status_change, |callback| callback(active));
    }

    /// Dispatches `input`; returns whether gpui handled it.
    fn dispatch(&self, input: PlatformInput) -> bool {
        with_callback!(self, input, |callback| !callback(input).propagate).unwrap_or(false)
    }

    fn with_input_handler(&self, f: impl FnOnce(&mut PlatformInputHandler)) {
        let handler = self.state.borrow_mut().input_handler.take();
        if let Some(mut handler) = handler {
            f(&mut handler);
            let mut state = self.state.borrow_mut();
            if state.input_handler.is_none() {
                state.input_handler = Some(handler);
            }
        }
    }

    /// gpui's text is about to change; the textarea follows after the next frame.
    fn text_changes(&self) {
        field_menu::close();
        self.caret_due.set(true);
        if self.page_field.borrow().mirror.is_some() {
            self.page_field.borrow_mut().stale = true;
            self.field_due.set(true);
            self.request_animation_frame();
        }
    }

    fn insert_text(&self, text: &str) {
        self.text_changes();
        self.with_input_handler(|handler| handler.replace_text_in_range(None, text));
    }

    /// The browser wrote into the textarea what gpui has taken by now.
    fn clear_ime_value(&self) {
        let mut field = self.page_field.borrow_mut();
        if field.mirror.is_some() {
            field.dirty = true;
            field.stale = true;
            self.field_due.set(true);
        } else {
            self.state.borrow().ime.set_value("");
        }
    }

    /// Whether the on-screen keyboard covers part of the page.
    fn keyboard_open(&self) -> bool {
        let page = document().document_element().map_or(0, |root| root.client_height());
        web_sys::window()
            .and_then(|window| window.visual_viewport())
            .is_some_and(|viewport| viewport.height() * pinched(&viewport) < f64::from(page) - LEAST_KEYBOARD)
    }

    /// Scroll the focused field's caret above the keyboard, as a browser does with
    /// its own fields.
    fn show_caret(&self) {
        if self.touch_device && self.caret_due.get() && self.ime_focused() && self.keyboard_open() {
            self.caret_due.set(false);
            self.with_input_handler(PlatformInputHandler::reveal_caret);
        }
    }

    /// Give the textarea what the focused field shows, at the same place. The
    /// textarea gets there only once the keyboard is open: iOS moves the page to
    /// show a field that the opening keyboard would cover.
    fn sync_field(&self, now: f64) {
        if !self.mirrors || !self.field_due.get() || self.state.borrow().composing {
            return;
        }
        self.field_due.set(false);
        if !self.ime_focused() || !self.keyboard_open() {
            return;
        }
        let (mut element, mut shown) = (None, None);
        self.with_input_handler(|handler| {
            element = handler.element_bounds();
            shown = handler.shown_field();
        });
        let Some(element) = element else {
            self.put_field_away();
            field_menu::close();
            return;
        };
        if field_menu::is_open()
            && let Some(shown) = &shown
        {
            let menu = menu_over(shown);
            if self.menu_at.replace(menu.at) != menu.at {
                field_menu::open(menu);
            }
        }
        let (mirror, place) = match &shown {
            Some(shown) => {
                let spacing = field::letter_spacing(&shown.rows, natural_width);
                let height = shown.row_height.0 * shown.rows.len() as f32;
                let place =
                    [shown.origin.x.0, shown.origin.y.0, shown.width.0, height, shown.row_height.0, spacing];
                (Mirror::of(shown), place)
            }
            None => {
                let page = self.state.borrow().logical_size;
                let line = field::FONT_SIZE * 1.25;
                let top = (element.center().y.0 - line / 2.0).clamp(0.0, (page.height.0 - line).max(0.0));
                (Mirror::filler(), [0.0, top, page.width.0, line, line, 0.0])
            }
        };
        let (write, select, move_there) = {
            let mut field = self.page_field.borrow_mut();
            let known = field.mirror.as_ref();
            let rests = now - field.moved_at > field::FILLER_REST_MS;
            if mirror.is_filler() && known.is_some_and(Mirror::is_filler) && !field.dirty && !rests {
                field.stale = false;
                return;
            }
            let write = field.dirty || known.is_none_or(|known| known.value != mirror.value);
            let select = write || known.is_none_or(|known| known.selection != mirror.selection);
            let move_there = known.is_none() || field.place != place;
            *field = PageField { mirror: Some(mirror.clone()), place, moved_at: field.moved_at, ..Default::default() };
            (write, select, move_there)
        };
        let ime = self.state.borrow().ime.clone();
        if move_there {
            let above = web_sys::window()
                .and_then(|window| window.visual_viewport())
                .map_or(0.0, |viewport| viewport.offset_top() as f32);
            let [left, top, width, height, line, spacing] = place;
            set_style(
                &ime,
                &[
                    ("left", &format!("{left}px")),
                    ("top", &format!("{}px", top + above)),
                    ("width", &format!("{width}px")),
                    ("height", &format!("{height}px")),
                    ("line-height", &format!("{line}px")),
                    ("letter-spacing", &format!("{spacing}px")),
                    ("pointer-events", "auto"),
                    ("z-index", "1"),
                ],
            );
        }
        if write {
            ime.set_value(&mirror.value);
        }
        if select {
            let Range { start, end } = mirror.selection;
            ime.set_selection_range(start as u32, end as u32).ok();
        }
    }

    /// An empty textarea in the corner of the page, where iOS sees no need to
    /// move the page when the keyboard opens.
    fn put_field_away(&self) {
        if self.page_field.take().mirror.is_none() {
            return;
        }
        let ime = self.state.borrow().ime.clone();
        ime.set_value("");
        set_style(
            &ime,
            &[
                ("left", "0"),
                ("top", "0"),
                ("width", "1px"),
                ("height", "1px"),
                ("pointer-events", "none"),
                ("z-index", "-1"),
            ],
        );
    }

    /// The keyboard moved the caret: the space bar held down does.
    fn on_selection_change(&self) {
        if self.state.borrow().composing || !self.ime_focused() {
            return;
        }
        let ime = self.state.borrow().ime.clone();
        let (Ok(Some(start)), Ok(Some(end))) = (ime.selection_start(), ime.selection_end()) else {
            return;
        };
        let moved = {
            let mut field = self.page_field.borrow_mut();
            if field.dirty || field.stale {
                return;
            }
            let moved = field.mirror.as_mut().and_then(|mirror| mirror.moved(start as usize..end as usize));
            if moved.is_some() {
                field.moved_at = now_ms();
            }
            moved
        };
        let Some(moved) = moved else {
            return;
        };
        field_menu::close();
        match moved {
            Moved::To(range) => self.with_input_handler(|handler| {
                handler.select_range(range);
            }),
            Moved::By(steps) => {
                let key = if steps < 0 { "left" } else { "right" };
                for _ in 0..steps.unsigned_abs() {
                    self.press(key, Modifiers::default());
                }
            }
        }
    }

    /// A deletion the keyboard asks the textarea for. gpui does it as the key it
    /// stands for, so that a field's own rules for the key apply.
    fn on_before_input(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::InputEvent>();
        if self.state.borrow().composing || event.is_composing() {
            return;
        }
        // Dictation and text replacement select what they replace right before.
        self.on_selection_change();
        let Some((key, word)) = field::deletion(&event.input_type()) else {
            return;
        };
        event.prevent_default();
        // The filler's caret goes back to the middle only once the key is let go.
        self.page_field.borrow_mut().moved_at = now_ms();
        let modifiers = match word {
            true if crate::is_macos() => Modifiers { alt: true, ..Default::default() },
            true => Modifiers { control: true, ..Default::default() },
            false => Modifiers::default(),
        };
        self.press(key, modifiers);
    }

    fn press(&self, key: &str, modifiers: Modifiers) {
        let keystroke = Keystroke { modifiers, key: key.into(), key_char: None };
        self.dispatch_key_down(keystroke.clone(), false);
        // No key of the keyboard is behind it that would report its release.
        self.dispatch(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
    }

    /// The selection of the focused text field, and what a menu over it needs to
    /// know. `None` for a field that does not tell its text.
    fn field_menu(&self) -> Option<(Range<usize>, FieldMenu)> {
        let mut shown = None;
        self.with_input_handler(|handler| shown = handler.shown_field());
        let shown = shown?;
        Some((shown.selection.clone(), menu_over(&shown)))
    }

    fn open_field_menu(&self) {
        if let Some((_, menu)) = self.field_menu() {
            self.menu_at.set(menu.at);
            field_menu::open(menu);
        }
    }

    fn update_modifiers(&self, modifiers: Modifiers, capslock: Capslock) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.modifiers != modifiers || state.capslock != capslock;
            state.modifiers = modifiers;
            state.capslock = capslock;
            changed
        };
        if changed {
            self.dispatch(PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                modifiers,
                capslock,
            }));
        }
    }

    fn pointer_position(&self, event: &web_sys::MouseEvent) -> Point<Pixels> {
        let over_field = event.current_target().is_some_and(|target| {
            AsRef::<JsValue>::as_ref(&target) == AsRef::<JsValue>::as_ref(&self.state.borrow().ime)
        });
        let position = if over_field {
            let above = web_sys::window()
                .and_then(|window| window.visual_viewport())
                .map_or(0.0, |viewport| viewport.offset_top() as f32);
            point(px(event.client_x() as f32), px(event.client_y() as f32 - above))
        } else {
            point(px(event.offset_x() as f32), px(event.offset_y() as f32))
        };
        self.state.borrow_mut().mouse_position = position;
        position
    }

    fn on_pointer_down(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        event.prevent_default();
        let position = self.pointer_position(&event);
        if event.pointer_type() == "touch" {
            let now = event.time_stamp();
            let actions = self.touch.borrow_mut().down(event.pointer_id(), at(position), now);
            let under = self.under(at(position));
            self.touch.borrow_mut().rests_on(under);
            self.perform(actions, now);
            self.wake_frames();
            return;
        }
        let Some(button) = events::mouse_button(event.button()) else {
            return;
        };
        let modifiers = events::mouse_modifiers(&event);
        let now = event.time_stamp();
        {
            let mut state = self.state.borrow_mut();
            state.pressed_button = Some(button);
            state.canvas.set_pointer_capture(event.pointer_id()).ok();
        }
        let click_count = self.count_click(button, position, now, MULTI_CLICK_DISTANCE);
        self.focus_ime();
        self.dispatch(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        }));
    }

    fn on_pointer_up(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        let position = self.pointer_position(&event);
        if event.pointer_type() == "touch" {
            let now = event.time_stamp();
            let actions = self.touch.borrow_mut().up(event.pointer_id(), at(position), now);
            self.perform(actions, now);
            return;
        }
        let Some(button) = events::mouse_button(event.button()) else {
            return;
        };
        let click_count = {
            let mut state = self.state.borrow_mut();
            state.pressed_button = None;
            state.canvas.release_pointer_capture(event.pointer_id()).ok();
            state.click.count
        };
        self.dispatch(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers: events::mouse_modifiers(&event),
            click_count,
        }));
    }

    fn on_pointer_move(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        let position = self.pointer_position(&event);
        if event.pointer_type() == "touch" {
            let now = event.time_stamp();
            let actions = self.touch.borrow_mut().moved(event.pointer_id(), at(position), now);
            self.perform(actions, now);
            return;
        }
        let pressed_button = events::pressed_button(event.buttons());
        self.state.borrow_mut().pressed_button = pressed_button;
        self.dispatch(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button,
            modifiers: events::mouse_modifiers(&event),
        }));
    }

    fn on_pointer_enter(&self, event: JsValue) {
        if event.unchecked_into::<web_sys::PointerEvent>().pointer_type() == "touch" {
            return;
        }
        self.state.borrow_mut().hovered = true;
        with_callback!(self, hover_status_change, |callback| callback(true));
    }

    fn on_pointer_leave(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        if event.pointer_type() == "touch" {
            return;
        }
        let position = self.pointer_position(&event);
        let pressed_button = {
            let mut state = self.state.borrow_mut();
            state.hovered = false;
            state.pressed_button
        };
        self.dispatch(PlatformInput::MouseExited(MouseExitEvent {
            position,
            pressed_button,
            modifiers: events::mouse_modifiers(&event),
        }));
        with_callback!(self, hover_status_change, |callback| callback(false));
    }

    fn on_pointer_cancel(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        if event.pointer_type() != "touch" {
            return;
        }
        let position = self.pointer_position(&event);
        let actions = self.touch.borrow_mut().cancel(event.pointer_id(), at(position));
        self.perform(actions, event.time_stamp());
    }

    /// The count of this click in a run of clicks in one place.
    fn count_click(&self, button: MouseButton, position: Point<Pixels>, now: f64, within: f32) -> usize {
        let mut state = self.state.borrow_mut();
        let click = &mut state.click;
        let near = (position.x.0 - click.last_position.x.0).abs() <= within
            && (position.y.0 - click.last_position.y.0).abs() <= within;
        if click.last_button == Some(button)
            && now - click.last_time <= MULTI_CLICK_INTERVAL_MS
            && near
        {
            click.count += 1;
        } else {
            click.count = 1;
        }
        click.last_time = now;
        click.last_position = position;
        click.last_button = Some(button);
        click.count
    }

    /// Give gpui what a finger did, as the mouse events it knows.
    fn perform(&self, actions: Vec<touch::Action>, now: f64) {
        use touch::Action;
        for action in actions {
            match action {
                Action::Press(finger) => self.move_to(finger, None),
                Action::Unpress => self.clear_hover(),
                Action::Tap(finger) => self.tap(finger, now),
                Action::Hold(finger) => {
                    self.close_keyboard_away_from(finger);
                    self.move_to(finger, None);
                    let on_control = self.under(finger) == UnderFinger::Control;
                    self.button(true, MouseButton::Right, finger, 1);
                    let in_field = touch::keyboard_after_tap(finger, self.field(), on_control, Wish::None)
                        == Keyboard::Open;
                    self.lay_out(LayOut::Changed);
                    self.button(false, MouseButton::Right, finger, 1);
                    self.clear_hover();
                    // The canvas gives the browser no field to show its own
                    // menu on.
                    if self.touch_device && in_field {
                        self.tap(finger, now);
                        if self.mirrors {
                            self.open_field_menu();
                        }
                    }
                }
                Action::Select(finger) => {
                    self.close_keyboard_away_from(finger);
                    self.move_to(finger, None);
                    self.button(true, MouseButton::Right, finger, 1);
                }
                Action::Scroll { at: finger, delta, phase } => {
                    if phase == touch::Phase::Started {
                        self.close_keyboard_away_from(finger);
                        field_menu::close();
                    }
                    let event = PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: to_point(finger),
                        delta: ScrollDelta::Pixels(to_point(delta)),
                        modifiers: Modifiers::default(),
                        touch_phase: to_phase(phase),
                        wheel: false,
                        finger: true,
                    });
                    let scrolled = with_callback!(self, input, |callback| callback(event).scrolled);
                    // What passes under the finger's start must not light up.
                    // The hover status stays as it is until the scroll ends:
                    // each change of it redraws the whole window.
                    if phase == touch::Phase::Ended {
                        self.clear_hover();
                    } else {
                        self.move_away();
                    }
                    if delta != (0.0, 0.0) {
                        let moved = to_moved(scrolled.unwrap_or_default());
                        let ended = self.touch.borrow_mut().scrolled(moved);
                        self.perform(ended, now);
                    }
                }
                Action::DragStart { from, to } => {
                    self.move_to(from, None);
                    self.button(true, MouseButton::Left, from, 1);
                    self.lay_out(LayOut::Changed);
                    self.move_to(to, Some(MouseButton::Left));
                }
                Action::Drag(finger) => self.move_to(finger, Some(MouseButton::Left)),
                Action::Pinch { at: middle, factor, phase } => {
                    self.dispatch(PlatformInput::Pinch(PinchEvent {
                        position: to_point(middle),
                        delta: factor - 1.0,
                        modifiers: Modifiers::default(),
                        phase: to_phase(phase),
                    }));
                    if phase == touch::Phase::Ended {
                        self.clear_hover();
                    } else {
                        self.move_away();
                    }
                }
                Action::DragEnd(finger) => {
                    self.button(false, MouseButton::Left, finger, 1);
                    self.clear_hover();
                }
            }
        }
        if self.touch.borrow().wants_frames() {
            self.request_animation_frame();
        }
    }

    /// A click where the finger lifted, on what the page shows, then the
    /// keyboard for it. All of it runs inside the browser's event, the only time
    /// iOS opens a keyboard. The next frame shows what came of it.
    fn tap(&self, finger: touch::At, now: f64) {
        self.keyboard_wish.set(Wish::None);
        let menu_was_open = field_menu::is_open();
        let typed_in = (self.mirrors && self.ime_focused()).then(|| self.field_menu()).flatten();
        self.move_to(finger, None);
        let on_control = self.under(finger) == UnderFinger::Control;
        let count = self.count_click(MouseButton::Left, to_point(finger), now, TAP_REPEAT_DISTANCE);
        self.button(true, MouseButton::Left, finger, count);
        self.lay_out(LayOut::Changed);
        self.button(false, MouseButton::Left, finger, count);
        // For the field the click may have opened.
        self.lay_out(LayOut::Focused);
        let mut in_field = false;
        if self.touch_device {
            match touch::keyboard_after_tap(finger, self.field(), on_control, self.keyboard_wish.get()) {
                Keyboard::Open => {
                    in_field = !on_control;
                    self.focus_ime();
                }
                Keyboard::Close => self.blur_ime(),
                Keyboard::Leave => {}
            }
        } else {
            self.focus_ime();
        }
        self.clear_hover();
        match field_menu::take_wish() {
            Some(FieldWish::Paste) => super::clipboard::offer_paste(),
            Some(FieldWish::Again) => self.open_field_menu(),
            // As in any iOS field: a tap on the caret, or one that selects.
            None if in_field && !menu_was_open => {
                if let (Some((before, _)), Some((now, menu))) = (typed_in, self.field_menu())
                    && (menu.selected || now == before)
                {
                    self.menu_at.set(menu.at);
                    field_menu::open(menu);
                }
            }
            None => {}
        }
    }

    /// A menu or a scroll away from the field being typed in closes the keyboard.
    fn close_keyboard_away_from(&self, finger: touch::At) {
        if !self.touch_device || !self.ime_focused() {
            return;
        }
        let handler = self.state.borrow_mut().input_handler.take();
        let bounds = handler.as_ref().and_then(|handler| handler.element_bounds());
        self.state.borrow_mut().input_handler = handler;
        if !bounds.is_some_and(|bounds| bounds.contains(&to_point(finger))) {
            self.blur_ime();
        }
    }

    /// The focused text field, as left, top, width and height.
    fn field(&self) -> Option<Option<[f32; 4]>> {
        let handler = self.state.borrow_mut().input_handler.take();
        let field = handler.as_ref().map(|handler| {
            handler.element_bounds().map(|bounds| {
                [bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0]
            })
        });
        self.state.borrow_mut().input_handler = handler;
        field
    }

    fn move_to(&self, finger: touch::At, pressed_button: Option<MouseButton>) {
        let position = to_point(finger);
        let entered = {
            let mut state = self.state.borrow_mut();
            state.mouse_position = position;
            state.pressed_button = pressed_button;
            !std::mem::replace(&mut state.hovered, true)
        };
        if entered {
            with_callback!(self, hover_status_change, |callback| callback(true));
        }
        self.dispatch(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button,
            modifiers: Modifiers::default(),
        }));
    }

    /// What the frame on screen has at a place.
    fn under(&self, finger: touch::At) -> UnderFinger {
        with_callback!(self, hit_test_finger, |callback| callback(to_point(finger))).unwrap_or_default()
    }

    fn button(&self, down: bool, button: MouseButton, finger: touch::At, click_count: usize) {
        let position = to_point(finger);
        {
            let mut state = self.state.borrow_mut();
            state.mouse_position = position;
            state.pressed_button = down.then_some(button);
        }
        let modifiers = Modifiers::default();
        self.dispatch(if down {
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position,
                modifiers,
                click_count,
                first_mouse: false,
            })
        } else {
            PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count })
        });
    }

    /// No pointer stays behind a lifted finger: nothing highlighted, no tooltip.
    fn clear_hover(&self) {
        self.move_away();
        if std::mem::replace(&mut self.state.borrow_mut().hovered, false) {
            with_callback!(self, hover_status_change, |callback| callback(false));
        }
    }

    /// Takes the pointer off everything drawn, without a change of the window's
    /// hover status.
    fn move_away(&self) {
        let position = to_point((-1.0, -1.0));
        {
            let mut state = self.state.borrow_mut();
            state.mouse_position = position;
            state.pressed_button = None;
        }
        self.dispatch(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }));
    }

    /// Send the event `name` to the canvas, for the page around it.
    fn tell_page(&self, name: &str) {
        let canvas = self.state.borrow().canvas.clone();
        if let Ok(event) = web_sys::Event::new(name) {
            let _ = canvas.dispatch_event(&event);
        }
    }

    /// So that the next event finds what the last one changed.
    fn lay_out(&self, when: LayOut) {
        with_callback!(self, request_frame, |callback| callback(RequestFrameOptions {
            lay_out: Some(when),
            ..Default::default()
        }));
        self.wake_frames();
    }

    fn on_wheel(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::WheelEvent>();
        event.prevent_default();
        let position = self.pointer_position(&event);
        if event.ctrl_key() {
            // Browsers report a trackpad pinch as a wheel with Control held,
            // a hundred pixels for each factor of e.
            self.dispatch(PlatformInput::Pinch(PinchEvent {
                position,
                delta: (-event.delta_y() as f32 / 100.0).clamp(-1.0, 1.0).exp_m1(),
                modifiers: Modifiers::default(),
                phase: TouchPhase::Moved,
            }));
            return;
        }
        let (dx, dy) = (-event.delta_x() as f32, -event.delta_y() as f32);
        let delta = match event.delta_mode() {
            web_sys::WheelEvent::DOM_DELTA_LINE => ScrollDelta::Lines(point(dx, dy)),
            web_sys::WheelEvent::DOM_DELTA_PAGE => {
                ScrollDelta::Lines(point(dx * LINES_PER_PAGE, dy * LINES_PER_PAGE))
            }
            _ => ScrollDelta::Pixels(point(px(dx), px(dy))),
        };
        self.dispatch(PlatformInput::ScrollWheel(ScrollWheelEvent {
            position,
            delta,
            modifiers: events::mouse_modifiers(&event),
            touch_phase: TouchPhase::Moved,
            wheel: turned_wheel(&event),
            finger: false,
        }));
    }

    fn on_gesture(&self, event: JsValue) {
        let number = |key: &str| {
            js_sys::Reflect::get(&event, &key.into())
                .ok()
                .and_then(|value| value.as_f64())
                .unwrap_or_default() as f32
        };
        let (scale, x, y) = (number("scale"), number("clientX"), number("clientY"));
        let event = event.unchecked_into::<web_sys::Event>();
        event.prevent_default();
        // Fingers on the screen come as pointers too.
        if self.touch.borrow().is_down() {
            return;
        }
        let before = match event.type_().as_str() {
            "gesturestart" => 1.0,
            _ => self.gesture_scale.get(),
        };
        self.gesture_scale.set(scale.max(f32::EPSILON));
        let bounds = self.state.borrow().canvas.get_bounding_client_rect();
        self.dispatch(PlatformInput::Pinch(PinchEvent {
            position: point(px(x - bounds.left() as f32), px(y - bounds.top() as f32)),
            delta: scale / before - 1.0,
            modifiers: Modifiers::default(),
            phase: TouchPhase::Moved,
        }));
    }

    fn dispatch_key_down(&self, keystroke: Keystroke, is_held: bool) {
        self.text_changes();
        let handled = self.dispatch(PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held,
        }));
        if !handled
            && keystroke.modifiers.is_subset_of(&Modifiers::shift())
            && let Some(key_char) = &keystroke.key_char
        {
            self.insert_text(key_char);
        }
    }

    fn on_key_down(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::KeyboardEvent>();
        // Composition keystrokes belong to the IME; its text arrives through
        // composition events.
        if event.is_composing() || event.key_code() == 229 {
            return;
        }
        self.update_modifiers(events::keyboard_modifiers(&event), events::capslock(&event));
        if events::is_modifier_key(&event.key()) {
            return;
        }
        let Some(keystroke) = events::keystroke(&event) else {
            return;
        };
        let modifiers = keystroke.modifiers;
        // The browser says in `beforeinput` whether a letter or a word goes, and
        // repeats a held key only if it may do so.
        if keystroke.key == "backspace" && modifiers == Modifiers::default() && self.browser_deletes() {
            return;
        }
        // Control+V pastes only where Control is the platform's own modifier; on
        // macOS it types a control character and no `paste` event follows.
        let pastes = if crate::is_macos() {
            modifiers.platform
        } else {
            modifiers.control
        };
        if keystroke.key == "v" && pastes && !modifiers.alt {
            // Leave the default action so the browser fires `paste` with the
            // clipboard contents; the keystroke is dispatched from there.
            self.state.borrow_mut().pending_paste = Some(keystroke);
            return;
        }
        event.prevent_default();
        self.dispatch_key_down(keystroke, event.repeat());
    }

    /// Whether the browser finds something in the textarea to delete, once a
    /// caret that the space bar moved to the start of the filler has room again.
    fn browser_deletes(&self) -> bool {
        let mut field = self.page_field.borrow_mut();
        let Some(mirror) = field.mirror.as_mut() else {
            return false;
        };
        let middle = mirror.make_room();
        let deletes = mirror.deletes();
        drop(field);
        if let Some(middle) = middle {
            let ime = self.state.borrow().ime.clone();
            ime.set_selection_range(middle, middle).ok();
        }
        deletes
    }

    fn on_key_up(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::KeyboardEvent>();
        self.update_modifiers(events::keyboard_modifiers(&event), events::capslock(&event));
        if event.is_composing() {
            return;
        }
        if let Some(keystroke) = events::keystroke(&event) {
            self.dispatch(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
        }
    }

    fn on_paste(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::ClipboardEvent>();
        event.prevent_default();
        let text = event
            .clipboard_data()
            .and_then(|data| data.get_data("text/plain").ok())
            .unwrap_or_default();
        web_platform::set_clipboard_item(Some(ClipboardItem::new_string(text.clone())));
        let pending = self.state.borrow_mut().pending_paste.take();
        match pending {
            Some(keystroke) => {
                let handled = self.dispatch(PlatformInput::KeyDown(KeyDownEvent {
                    keystroke,
                    is_held: false,
                }));
                if !handled {
                    self.insert_text(&text);
                }
            }
            None => self.insert_text(&text),
        }
        self.clear_ime_value();
    }

    fn on_composition_start(&self, _event: JsValue) {
        self.state.borrow_mut().composing = true;
    }

    fn on_composition_update(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::CompositionEvent>();
        let text = event.data().unwrap_or_default();
        self.with_input_handler(|handler| {
            handler.replace_and_mark_text_in_range(None, &text, None);
        });
    }

    fn on_composition_end(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::CompositionEvent>();
        let text = event.data().unwrap_or_default();
        self.state.borrow_mut().composing = false;
        self.insert_text(&text);
        self.clear_ime_value();
    }

    fn on_text_input(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::InputEvent>();
        if self.state.borrow().composing || event.is_composing() {
            return;
        }
        // Text the keydown path did not consume: dead-key sequences,
        // on-screen keyboards, and emoji pickers.
        let input_type = event.input_type();
        if matches!(input_type.as_str(), "insertText" | "insertReplacementText")
            && let Some(text) = event.data()
        {
            self.insert_text(&text);
        }
        self.clear_ime_value();
    }
}

impl Drop for WebWindowInner {
    fn drop(&mut self) {
        if let Some(id) = self.animation_frame_id.take()
            && let Some(window) = web_sys::window()
        {
            window.cancel_animation_frame(id).ok();
        }
        if let Some((observer, _)) = self.resize_observer.borrow_mut().take() {
            observer.disconnect();
        }
        let state = self.state.borrow();
        state.ime.remove();
        web_platform::set_current_canvas(None);
    }
}

impl rwh::HasWindowHandle for WebWindow {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        let raw = rwh::RawWindowHandle::Web(rwh::WebWindowHandle::new(1));
        // SAFETY: a web handle carries only an id and borrows nothing.
        Ok(unsafe { rwh::WindowHandle::borrow_raw(raw) })
    }
}

impl rwh::HasDisplayHandle for WebWindow {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Ok(rwh::DisplayHandle::web())
    }
}

impl PlatformWindow for WebWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds {
            origin: Point::default(),
            size: self.0.state.borrow().logical_size,
        }
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.state.borrow().logical_size
    }

    fn resize(&mut self, _size: Size<Pixels>) {
        // The page layout owns the canvas size.
    }

    fn scale_factor(&self) -> f32 {
        self.0.state.borrow().scale_factor
    }

    fn appearance(&self) -> WindowAppearance {
        web_platform::current_appearance()
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.0.state.borrow().display.clone())
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.0.state.borrow().mouse_position
    }

    fn modifiers(&self) -> Modifiers {
        self.0.state.borrow().modifiers
    }

    fn capslock(&self) -> Capslock {
        self.0.state.borrow().capslock
    }

    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        self.0.state.borrow_mut().input_handler = Some(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        // At the start of each draw.
        self.0.field_due.set(true);
        self.0.state.borrow_mut().input_handler.take()
    }

    fn prompt(
        &self,
        _level: PromptLevel,
        _msg: &str,
        _detail: Option<&str>,
        _answers: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        // `None` selects gpui's in-window prompt renderer.
        None
    }

    fn activate(&self) {
        // Only a tap opens a touch keyboard.
        if !self.0.touch_device {
            self.0.focus_ime();
        }
    }

    fn soft_keyboard(&self, open: bool) {
        if open {
            self.0.keyboard_wish.set(Wish::Open);
        } else if self.0.keyboard_wish.get() != Wish::Open {
            self.0.keyboard_wish.set(Wish::Keep);
        }
    }

    fn is_active(&self) -> bool {
        self.0.state.borrow().active
    }

    fn is_hovered(&self) -> bool {
        self.0.state.borrow().hovered
    }

    fn set_title(&mut self, title: &str) {
        self.0.state.borrow_mut().title = title.to_owned();
        document().set_title(title);
    }

    fn get_title(&self) -> String {
        self.0.state.borrow().title.clone()
    }

    fn set_background_appearance(&self, _background_appearance: WindowBackgroundAppearance) {}

    fn minimize(&self) {}

    fn zoom(&self) {}

    fn toggle_fullscreen(&self) {
        let document = document();
        if document.fullscreen_element().is_some() {
            document.exit_fullscreen();
        } else {
            self.0.state.borrow().canvas.request_fullscreen().ok();
        }
    }

    fn is_fullscreen(&self) -> bool {
        document().fullscreen_element().is_some()
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.0.callbacks.borrow_mut().request_frame = Some(callback);
    }

    fn rest_frames(&self) {
        self.0.frames_rest.set(true);
    }

    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        let window = Rc::downgrade(&self.0);
        Some(Rc::new(move || {
            if let Some(window) = window.upgrade() {
                window.wake_frames();
            }
        }))
    }

    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        self.0.callbacks.borrow_mut().input = Some(callback);
    }

    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.callbacks.borrow_mut().active_status_change = Some(callback);
    }

    fn on_hover_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.callbacks.borrow_mut().hover_status_change = Some(callback);
    }

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.0.callbacks.borrow_mut().resize = Some(callback);
    }

    fn on_moved(&self, callback: Box<dyn FnMut()>) {
        self.0.callbacks.borrow_mut().moved = Some(callback);
    }

    fn on_should_close(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.callbacks.borrow_mut().should_close = Some(callback);
    }

    fn on_hit_test_window_control(&self, callback: Box<dyn FnMut() -> Option<WindowControlArea>>) {
        self.0.callbacks.borrow_mut().hit_test_window_control = Some(callback);
    }

    fn on_hit_test_finger(&self, callback: Box<dyn FnMut(Point<Pixels>) -> UnderFinger>) {
        self.0.callbacks.borrow_mut().hit_test_finger = Some(callback);
    }

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.callbacks.borrow_mut().close = Some(callback);
    }

    fn on_appearance_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.callbacks.borrow_mut().appearance_changed = Some(callback);
    }

    fn draw(&self, scene: &Scene) {
        let (typing, first) = {
            let mut state = self.0.state.borrow_mut();
            let state = &mut *state;
            let device_size = state.device_size;
            let mut first = false;
            // Frames are skipped until the browser hands out the device.
            if let Some(renderer) = &mut state.renderer {
                renderer.draw(scene, &state.atlas, device_size);
                LAST_STATS.set(renderer.stats(&state.atlas));
                first = !std::mem::replace(&mut state.drawn, true);
            }
            (state.input_handler.is_some(), first)
        };
        if first {
            if self.0.unchecked_webgpu.take() && is_blank(&self.0.state.borrow().canvas) {
                web_sys::console::error_1(&"gpui renderer: WebGPU drew nothing".into());
                if reload_with_webgl() {
                    return;
                }
            }
            self.0.tell_page("gpui-drawn");
        }
        // The field went away, as with a dialog that closed.
        if self.0.touch_device && !typing && self.0.ime_focused() {
            self.0.blur_ime();
        }
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.state.borrow().atlas.clone()
    }

    fn draws_scene_effects(&self) -> bool {
        true
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }

    fn update_ime_position(&self, bounds: Bounds<Pixels>) {
        // iOS pans the page to a textarea under its keyboard; it stays at the top.
        if self.0.touch_device {
            return;
        }
        let state = self.0.state.borrow();
        let style = state.ime.style();
        style
            .set_property("left", &format!("{}px", bounds.origin.x.0))
            .ok();
        style
            .set_property("top", &format!("{}px", bounds.origin.y.0))
            .ok();
        style
            .set_property("height", &format!("{}px", bounds.size.height.0.max(1.0)))
            .ok();
    }
}
