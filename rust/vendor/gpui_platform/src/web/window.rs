use super::{
    atlas::WebAtlas,
    events,
    RendererStats,
    platform::{self as web_platform, LaunchOptionsSnapshot},
};
use crate::gpu_renderer::GpuRenderer;
use crate::{
    AnyWindowHandle, Bounds, Capslock, ClipboardItem, DevicePixels, DispatchEventResult, GpuSpecs,
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, PlatformAtlas,
    PlatformDisplay, PlatformInput, PlatformInputHandler, PlatformWindow, Point, PromptButton,
    PromptLevel, RequestFrameOptions, Scene, ScrollDelta, ScrollWheelEvent, Size, TouchPhase,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowParams,
    point, px, size,
};
use futures::channel::oneshot;
use raw_window_handle as rwh;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Maximum delay between clicks counted as one multi-click, in milliseconds.
const MULTI_CLICK_INTERVAL_MS: f64 = 500.0;
/// Maximum pointer travel between clicks counted as one multi-click.
const MULTI_CLICK_DISTANCE: f32 = 4.0;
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
/// WebGPU. `localStorage["gpui-renderer"]` set to `webgl2` (or `wgpu-gl`)
/// forces WebGL2.
fn selected_gpu_backends() -> ::wgpu::Backends {
    let choice = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("gpui-renderer").ok().flatten());
    match choice.as_deref() {
        Some("webgl2" | "wgpu-gl") => ::wgpu::Backends::GL,
        _ => ::wgpu::Backends::BROWSER_WEBGPU | ::wgpu::Backends::GL,
    }
}

struct WebWindowState {
    canvas: web_sys::HtmlCanvasElement,
    ime: web_sys::HtmlTextAreaElement,
    /// `wgpu`, once the browser hands out its device.
    renderer: Option<GpuRenderer>,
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
    /// Render the next frame even if nothing changed, once.
    force_render: Cell<bool>,
    /// The scale of Safari's pinch gesture so far.
    gesture_scale: Cell<f32>,
}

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

        let inner = Rc::new(WebWindowInner {
            state: RefCell::new(WebWindowState {
                canvas,
                ime,
                renderer: None,
                atlas: Arc::new(WebAtlas::new()),
                display,
                logical_size,
                scale_factor,
                device_size,
                mouse_position: Point::default(),
                modifiers: Modifiers::default(),
                capslock: Capslock::default(),
                pressed_button: None,
                active: false,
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
            force_render: Cell::new(false),
            gesture_scale: Cell::new(1.0),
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
        listen(&canvas, "wheel", false, Self::on_wheel);
        // Safari reports a trackpad pinch as gestures of its own.
        for kind in ["gesturestart", "gesturechange", "gestureend"] {
            listen(&canvas, kind, false, Self::on_gesture);
        }
        listen(&canvas, "contextmenu", false, |_, event| {
            event.unchecked_into::<web_sys::Event>().prevent_default();
        });
        listen(&ime, "keydown", false, Self::on_key_down);
        listen(&ime, "keyup", false, Self::on_key_up);
        listen(&ime, "compositionstart", true, Self::on_composition_start);
        listen(&ime, "compositionupdate", true, Self::on_composition_update);
        listen(&ime, "compositionend", true, Self::on_composition_end);
        listen(&ime, "input", true, Self::on_text_input);
        listen(&ime, "paste", false, Self::on_paste);
        listen(&ime, "focus", true, |inner, _| inner.set_active(true));
        listen(&ime, "blur", true, |inner, _| inner.set_active(false));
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
        let on_frame = Closure::<dyn FnMut(f64)>::new(move |_timestamp: f64| {
            if let Some(inner) = weak.upgrade() {
                inner.on_animation_frame();
            }
        });
        *this.animation_frame.borrow_mut() = Some(on_frame);
        this.request_animation_frame();
        this.focus_ime();
    }

    /// Focuses the IME textarea without holding the state borrow: `focus()`
    /// dispatches the `focus` event synchronously into [`Self::set_active`].
    fn focus_ime(&self) {
        let ime = self.state.borrow().ime.clone();
        ime.focus().ok();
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
        let weak = Rc::downgrade(this);
        wasm_bindgen_futures::spawn_local(async move {
            // A canvas holds one context: WebGPU is requested only where the
            // browser grants an adapter, so the GL fallback can still take it.
            let instance =
                ::wgpu::util::new_instance_with_webgpu_detection(::wgpu::InstanceDescriptor {
                    backends,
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
                    return;
                }
            };
            web_sys::console::log_1(&format!("gpui renderer: wgpu {}", renderer.describe()).into());
            if let Some(inner) = weak.upgrade() {
                inner.state.borrow_mut().renderer = Some(renderer);
                inner.force_render.set(true);
                inner.wake_frames();
            }
        });
    }

    fn on_animation_frame(&self) {
        self.animation_frame_id.set(None);
        let force_render = self.force_render.take();
        with_callback!(self, request_frame, |callback| callback(
            RequestFrameOptions {
                require_presentation: false,
                force_render,
            }
        ));
        if !self.frames_rest.get() {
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

    fn insert_text(&self, text: &str) {
        self.with_input_handler(|handler| handler.replace_text_in_range(None, text));
    }

    fn clear_ime_value(&self) {
        self.state.borrow().ime.set_value("");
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
        let position = point(px(event.offset_x() as f32), px(event.offset_y() as f32));
        self.state.borrow_mut().mouse_position = position;
        position
    }

    fn on_pointer_down(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
        event.prevent_default();
        let position = self.pointer_position(&event);
        let Some(button) = events::mouse_button(event.button()) else {
            return;
        };
        let modifiers = events::mouse_modifiers(&event);
        let now = event.time_stamp();
        let click_count = {
            let mut state = self.state.borrow_mut();
            state.pressed_button = Some(button);
            state.canvas.set_pointer_capture(event.pointer_id()).ok();
            let click = &mut state.click;
            let near = (position.x.0 - click.last_position.x.0).abs() <= MULTI_CLICK_DISTANCE
                && (position.y.0 - click.last_position.y.0).abs() <= MULTI_CLICK_DISTANCE;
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
        };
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
        let pressed_button = events::pressed_button(event.buttons());
        self.state.borrow_mut().pressed_button = pressed_button;
        self.dispatch(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button,
            modifiers: events::mouse_modifiers(&event),
        }));
    }

    fn on_pointer_enter(&self, _event: JsValue) {
        self.state.borrow_mut().hovered = true;
        with_callback!(self, hover_status_change, |callback| callback(true));
    }

    fn on_pointer_leave(&self, event: JsValue) {
        let event = event.unchecked_into::<web_sys::PointerEvent>();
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
        self.0.focus_ime();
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

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.callbacks.borrow_mut().close = Some(callback);
    }

    fn on_appearance_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.callbacks.borrow_mut().appearance_changed = Some(callback);
    }

    fn draw(&self, scene: &Scene) {
        let mut state = self.0.state.borrow_mut();
        let state = &mut *state;
        let device_size = state.device_size;
        // Frames are skipped until the browser hands out the device.
        if let Some(renderer) = &mut state.renderer {
            renderer.draw(scene, &state.atlas, device_size);
            LAST_STATS.set(renderer.stats(&state.atlas));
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
