//! One sidebar Browser tab: the address toolbar drawn by GPUI and a sandboxed
//! iframe laid over the canvas for the page. Port of the oracle `BrowserBody`
//! and `IframePresentation`.
//!
//! The iframe is a DOM element above the whole canvas. Every frame the pane
//! places it over its viewport and clips away whatever GPUI draws in front.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::text_input::{
    TextInput, TextInputEvent, text_input_mouse_handlers,
};
use dsh_client_ui_sidebar_browser::units::u169b::{
    BrowserAddressState, BrowserController, BrowserFrameState, BrowserRenderRequest, SharedBrowserStore,
    WEB_BROWSER_SANDBOX, locales,
};
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Localize,
    hint::{Side, bubble_bounds, hint},
    icon,
    metrics::radius,
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, HitboxBehavior, IntoElement, ParentElement, Pixels,
    Render, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use wasm_bindgen::{JsCast, closure::Closure};
#[cfg(target_os = "macos")]
use dsh_client_ui_sidebar_browser::units::u169b::webkit;

const NAMESPACE: &str = "sidebarBrowser";
/// Corner radius left around a menu or dialog drawn over the page.
const CUTOUT_RADIUS: f32 = 8.0;

/// What an iframe can report without reading cross-origin content.
enum FrameEvent {
    Loaded(u64),
    Failed(u64),
}

/// One iframe document. Dropping it removes the element.
struct Frame {
    element: web_sys::HtmlElement,
    revision: u64,
    placed: RefCell<String>,
    _listeners: Vec<Closure<dyn FnMut()>>,
}

impl Frame {
    /// Add a hidden iframe with `attributes`, the last of which is its address.
    fn mount(
        attributes: &[(&str, &str)],
        revision: u64,
        listeners: Vec<(&str, Closure<dyn FnMut()>)>,
    ) -> Option<Self> {
        let document = web_sys::window()?.document()?;
        let element = document
            .create_element("iframe")
            .ok()?
            .dyn_into::<web_sys::HtmlElement>()
            .ok()?;
        for (name, listener) in &listeners {
            element
                .add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())
                .ok()?;
        }
        for (name, value) in attributes {
            element.set_attribute(name, value).ok()?;
        }
        let style = element.style();
        for (name, value) in [
            ("position", "fixed"),
            ("border", "0"),
            ("visibility", "hidden"),
        ] {
            style.set_property(name, value).ok()?;
        }
        document.body()?.append_child(&element).ok()?;
        Some(Self {
            element,
            revision,
            placed: RefCell::default(),
            _listeners: listeners
                .into_iter()
                .map(|(_, listener)| listener)
                .collect(),
        })
    }

    fn open(
        request: &BrowserRenderRequest,
        events: &mpsc::UnboundedSender<FrameEvent>,
    ) -> Option<Self> {
        let revision = request.revision;
        let report = |event: fn(u64) -> FrameEvent| {
            let events = events.clone();
            Closure::<dyn FnMut()>::new(move || {
                let _ = events.unbounded_send(event(revision));
            })
        };
        let mut attributes = vec![
            ("title", request.target.title.as_str()),
            ("referrerpolicy", "no-referrer"),
            ("data-sidebar-browser-frame", "iframe"),
        ];
        if request.sandboxed {
            attributes.push(("sandbox", WEB_BROWSER_SANDBOX));
        }
        attributes.push(("src", &request.target.url));
        Self::mount(
            &attributes,
            revision,
            vec![
                ("load", report(FrameEvent::Loaded)),
                ("error", report(FrameEvent::Failed)),
            ],
        )
    }

    /// Show the page in `bounds`, limited to `visible` minus `covers`.
    fn place(&self, bounds: Bounds<Pixels>, visible: Bounds<Pixels>, covers: Vec<Bounds<Pixels>>) {
        let clip = clip_path(bounds, visible, covers);
        let key = format!("{bounds:?} {clip}");
        if *self.placed.borrow() == key {
            return;
        }
        let style = self.element.style();
        for (name, value) in [
            ("left", f32::from(bounds.left())),
            ("top", f32::from(bounds.top())),
            ("width", f32::from(bounds.size.width)),
            ("height", f32::from(bounds.size.height)),
        ] {
            style.set_property(name, &format!("{value}px")).ok();
        }
        style.set_property("clip-path", &clip).ok();
        style.set_property("visibility", "visible").ok();
        *self.placed.borrow_mut() = key;
    }

    fn hide(&self) {
        if !std::mem::take(&mut *self.placed.borrow_mut()).is_empty() {
            self.element
                .style()
                .set_property("visibility", "hidden")
                .ok();
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        self.element.remove();
    }
}

/// `clip-path` value, in the iframe's own coordinates, that keeps `visible` and
/// cuts each cover out of it.
fn clip_path(
    bounds: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    mut covers: Vec<Bounds<Pixels>>,
) -> String {
    // Holes that overlap would cancel out under the even-odd rule.
    let mut ix = 0;
    while ix < covers.len() {
        match (ix + 1..covers.len()).find(|other| covers[ix].intersects(&covers[*other])) {
            Some(other) => {
                covers[ix] = covers[ix].union(&covers[other]);
                covers.swap_remove(other);
                ix = 0;
            }
            None => ix += 1,
        }
    }
    let rect = |area: Bounds<Pixels>, radius: f32| {
        let x = f32::from(area.left() - bounds.left());
        let y = f32::from(area.top() - bounds.top());
        let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
        let r = radius.min(w / 2.0).min(h / 2.0);
        let (across, down) = (w - 2.0 * r, h - 2.0 * r);
        format!(
            "M{} {y}h{across}a{r} {r} 0 0 1 {r} {r}v{down}a{r} {r} 0 0 1 -{r} {r}h-{across}a{r} {r} 0 0 1 -{r} -{r}v-{down}a{r} {r} 0 0 1 {r} -{r}z",
            x + r
        )
    };
    let mut path = rect(visible, 0.0);
    for cover in covers {
        path.push_str(&rect(cover, CUTOUT_RADIUS));
    }
    format!("path(evenodd, \"{path}\")")
}

thread_local! {
    /// Live iframes, and whether the frame being painted has placed each.
    static FRAMES: RefCell<Vec<(std::rc::Weak<Frame>, Rc<Cell<bool>>)>> = RefCell::default();
}

/// Hides the pages whose tab the frame did not paint. Must be painted after
/// every browser pane.
pub(super) fn sweep() -> impl IntoElement {
    let frames = sweep_frames();
    #[cfg(target_os = "macos")]
    return div().child(frames).child(sweep_native());
    #[cfg(not(target_os = "macos"))]
    frames
}

fn sweep_frames() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {
            FRAMES.with_borrow_mut(|frames| {
                frames.retain(|(frame, placed)| {
                    placed.set(false);
                    frame.strong_count() > 0
                });
            });
        },
        |_, (), _, _| {
            FRAMES.with_borrow(|frames| {
                for (frame, placed) in frames {
                    if let Some(frame) = frame.upgrade().filter(|_| !placed.get()) {
                        frame.hide();
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// An iframe and whether the frame being painted has placed it.
#[derive(Clone)]
pub(super) struct Page {
    frame: Rc<Frame>,
    placed: Rc<Cell<bool>>,
}

impl Page {
    fn new(frame: Frame) -> Self {
        let page = Self {
            frame: Rc::new(frame),
            placed: Rc::default(),
        };
        FRAMES.with_borrow_mut(|frames| {
            frames.push((Rc::downgrade(&page.frame), page.placed.clone()));
        });
        page
    }

    /// A sandboxed frame that receives `content` by message once it has loaded.
    /// Only the frame's first document gets it.
    pub(super) fn with_content(url: &str, title: &str, content: String) -> Option<Self> {
        let target: Rc<RefCell<Option<web_sys::HtmlIFrameElement>>> = Rc::default();
        let receiver = target.clone();
        let mut content = Some(content);
        let loaded = Closure::<dyn FnMut()>::new(move || {
            let window = receiver
                .borrow()
                .as_ref()
                .and_then(web_sys::HtmlIFrameElement::content_window);
            // The sandbox has an opaque origin, which only "*" addresses.
            if let (Some(window), Some(content)) = (window, content.take())
                && let Err(error) = window.post_message(&content.into(), "*")
            {
                log::warn!("{error:?}");
            }
        });
        let frame = Frame::mount(
            &[
                ("title", title),
                ("referrerpolicy", "no-referrer"),
                ("sandbox", "allow-scripts"),
                ("src", url),
            ],
            0,
            vec![("load", loaded)],
        )?;
        *target.borrow_mut() = frame.element.clone().dyn_into().ok();
        Some(Self::new(frame))
    }

    /// The area the iframe covers.
    pub(super) fn viewport(self) -> impl IntoElement {
        gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                // Drop targets and the dragged tab cover the pane without
                // blocking the mouse.
                if visible.is_empty() || cx.has_active_drag() {
                    return;
                }
                let mut covers = window.occlusions_above(&hitbox);
                covers.extend(
                    bubble_bounds().filter(|bubble| !bubble.intersect(&visible).is_empty()),
                );
                self.placed.set(true);
                self.frame.place(bounds, visible, covers);
            },
        )
        .absolute()
        .inset_0()
    }
}

/// The macOS page: a WKWebView over the pane, with what it reports.
#[cfg(target_os = "macos")]
struct NativeTab {
    page: Rc<RefCell<webkit::WebKit>>,
    state: BrowserFrameState,
    placed: Rc<Cell<bool>>,
    annotate: Annotating,
    /// The page's bounds as last painted.
    page_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The annotate toolbar's bounds this frame, cut out of the page.
    pill: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The toolbar rect last given to the annotator, relative to the page.
    blocked: Rc<RefCell<Option<Bounds<Pixels>>>>,
    /// Where the user dragged the toolbar from its bottom-center seat.
    offset: gpui::Point<Pixels>,
    /// While dragging: the pointer and the offset at the press.
    drag: Option<(gpui::Point<Pixels>, gpui::Point<Pixels>)>,
    /// The marks were just copied; the copy button shows a check.
    copied: bool,
}

/// The page annotator's state as its last reply reported it.
#[cfg(target_os = "macos")]
#[derive(Default)]
struct Annotating {
    active: bool,
    paused: bool,
    /// The annotator takes the pointer; off, the page works as usual.
    picking: bool,
    count: usize,
    /// The last start failed: the page refused the script.
    unavailable: bool,
}

/// Page annotations, as Markdown, for the composer.
pub(super) struct AnnotationsReady(pub(super) String);

impl gpui::EventEmitter<AnnotationsReady> for BrowserPane {}

#[cfg(target_os = "macos")]
thread_local! {
    /// Live web views, and whether the frame being painted has placed each.
    static NATIVE_PAGES: RefCell<Vec<(std::rc::Weak<RefCell<webkit::WebKit>>, Rc<Cell<bool>>)>> =
        RefCell::default();
}

#[cfg(target_os = "macos")]
impl NativeTab {
    /// A web view that blocks the app's own Host, or `None` before the
    /// transport is connected.
    fn new(cx: &mut Context<BrowserPane>) -> Option<Self> {
        let host = url::Url::parse(crate::transport::host_origin()?).ok()?;
        let (sender, receiver) = async_channel::unbounded();
        let page = Rc::new(RefCell::new(webkit::WebKit::new(host, "browser", sender, cx)));
        let placed = Rc::new(Cell::new(false));
        NATIVE_PAGES.with_borrow_mut(|pages| pages.push((Rc::downgrade(&page), placed.clone())));
        cx.spawn(async move |pane, cx| {
            while let Ok(event) = receiver.recv().await {
                let handled = pane.update(cx, |pane: &mut BrowserPane, cx| {
                    pane.native_event(event, cx);
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
        Some(Self {
            page,
            state: dsh_client_ui_sidebar_browser::units::u169b::frame::empty_browser_frame(),
            placed,
            annotate: Annotating::default(),
            page_bounds: Rc::default(),
            pill: Rc::default(),
            blocked: Rc::default(),
            offset: gpui::Point::default(),
            drag: None,
            copied: false,
        })
    }

    /// The area the web view covers. A native view is above everything GPUI
    /// draws, so menus and tooltips over it are cut out of the page.
    fn viewport(&self) -> impl IntoElement + use<> {
        let page = self.page.clone();
        let target = self.state.target.clone();
        let placed = self.placed.clone();
        let page_bounds = self.page_bounds.clone();
        let pill = self.pill.clone();
        let blocked = self.blocked.clone();
        gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() || cx.has_active_drag() {
                    return;
                }
                page_bounds.set(Some(bounds));
                let mut covers: Vec<(Bounds<Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .chain(bubble_bounds())
                    .chain(window.tooltip_bounds())
                    .map(|cover| (cover, 0.0))
                    .collect();
                // The annotate toolbar floats over the page: a rounded hole,
                // and a rect the annotator leaves to the app.
                let bar = pill.take();
                covers.extend(bar.map(|bar| (bar, radius::LG)));
                let relative = bar.map(|bar| Bounds::new(bar.origin - bounds.origin, bar.size));
                if *blocked.borrow() != relative {
                    *blocked.borrow_mut() = relative;
                    let rect = relative.map_or_else(
                        || "null".to_owned(),
                        |rect| {
                            serde_json::json!({
                                "x": f32::from(rect.left()),
                                "y": f32::from(rect.top()),
                                "w": f32::from(rect.size.width),
                                "h": f32::from(rect.size.height),
                            })
                            .to_string()
                        },
                    );
                    page.borrow().annotate(webkit::Annotate::Block, &rect);
                }
                placed.set(true);
                let mut page = page.borrow_mut();
                if page.ensure()
                    && let Some(target) = &target
                {
                    page.load(&target.url);
                }
                page.present(visible, window);
                page.cut_out(visible, &covers);
                // The page's bottom corners on the dock's rounded frame follow
                // its radius, less the frame's hairline.
                let (left, right) = super::panels::dock_pill().map_or((false, false), |pill| {
                    let near = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() < 2.0;
                    let bottom = near(visible.bottom(), pill.bottom());
                    (bottom && near(visible.left(), pill.left()), bottom && near(visible.right(), pill.right()))
                });
                page.round_bottom(super::shell::PILL_RADIUS - 0.5, left, right);
            },
        )
        .absolute()
        .inset_0()
    }
}

/// Hides the native pages whose tab the frame did not paint.
#[cfg(target_os = "macos")]
fn sweep_native() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {
            NATIVE_PAGES.with_borrow_mut(|pages| {
                pages.retain(|(page, placed)| {
                    placed.set(false);
                    page.strong_count() > 0
                });
            });
        },
        |_, (), _, _| {
            NATIVE_PAGES.with_borrow(|pages| {
                for (page, placed) in pages {
                    if let Some(page) = page.upgrade().filter(|_| !placed.get()) {
                        page.borrow_mut().free();
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// A Browser tab of the right sidebar.
pub(super) struct BrowserPane {
    controller: BrowserController,
    address: Entity<TextInput>,
    address_revision: u64,
    page: Option<Page>,
    events: mpsc::UnboundedSender<FrameEvent>,
    #[cfg(target_os = "macos")]
    native: Option<NativeTab>,
    _address_events: Subscription,
}

impl BrowserPane {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let origin = web_sys::window()
            .and_then(|window| window.location().origin().ok())
            .unwrap_or_default();
        let placeholder = cx.t(NAMESPACE, "address.placeholder").to_string();
        let address = cx.new(|cx| {
            let mut input = TextInput::new("", 12.0, window, cx);
            input.configure(placeholder, false, cx);
            input
        });
        let address_events = cx.subscribe(&address, |pane: &mut Self, _, event, cx| match event {
            TextInputEvent::Enter => pane.submit(cx),
            // The Go button and the focus ring follow the field's focus.
            TextInputEvent::Focus | TextInputEvent::Blur => cx.notify(),
            TextInputEvent::Changed => {}
        });
        let (events, mut reports) = mpsc::unbounded();
        cx.spawn(async move |pane, cx| {
            while let Some(event) = reports.next().await {
                let handled = pane.update(cx, |pane: &mut Self, cx| {
                    match event {
                        FrameEvent::Loaded(revision) => pane.controller.handle_loaded(revision),
                        FrameEvent::Failed(revision) => {
                            pane.controller.handle_load_failed(revision, None, None);
                        }
                    }
                    cx.notify();
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
        let store = SharedBrowserStore::default();
        Self {
            controller: BrowserController::new("browser", origin, None, store),
            address,
            address_revision: 0,
            page: None,
            events,
            #[cfg(target_os = "macos")]
            native: NativeTab::new(cx),
            _address_events: address_events,
        }
    }

    /// What the toolbar and body show: the web view's own report natively,
    /// else the requested frame.
    fn frame_state(&self) -> BrowserFrameState {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            return native.state.clone();
        }
        self.controller.state().frame
    }

    #[cfg(target_os = "macos")]
    fn native_event(&mut self, event: webkit::Event, cx: &mut Context<Self>) {
        let Some(native) = &mut self.native else {
            return;
        };
        match event {
            webkit::Event::PolicyInstalled(installed) => {
                native.page.borrow_mut().install_policy(installed);
                if !installed {
                    native.state.error = Some(Default::default());
                    native.state.loading = false;
                }
            }
            // A page that opens a window keeps this tab and goes there.
            webkit::Event::Popup(url) => {
                native.page.borrow_mut().load(&url);
            }
            webkit::Event::Script { .. } => {}
            // `block` answers nothing worth reading.
            webkit::Event::Annotate { command: webkit::Annotate::Block, .. } => {}
            webkit::Event::Annotate { command: webkit::Annotate::Copy, reply } => {
                if let Some(markdown) = reply.filter(|markdown| !markdown.is_empty()) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(markdown));
                    native.copied = true;
                    cx.spawn(async move |pane, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(1500))
                            .await;
                        let _ = pane.update(cx, |pane: &mut BrowserPane, cx| {
                            if let Some(native) = pane.native.as_mut() {
                                native.copied = false;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
            }
            webkit::Event::Annotate { command, reply } => {
                if command == webkit::Annotate::Collect {
                    let markdown = reply.unwrap_or_default();
                    if !markdown.is_empty() {
                        cx.emit(AnnotationsReady(markdown));
                        let page = native.page.borrow();
                        page.annotate(webkit::Annotate::Clear, "{}");
                        page.annotate(webkit::Annotate::Stop, "{}");
                    }
                } else {
                    let status = reply
                        .and_then(|reply| serde_json::from_str::<serde_json::Value>(&reply).ok());
                    let was_active = native.annotate.active;
                    native.annotate = match status {
                        Some(status) => Annotating {
                            active: status["active"].as_bool().unwrap_or(false),
                            paused: status["paused"].as_bool().unwrap_or(false),
                            picking: status["picking"].as_bool().unwrap_or(true),
                            count: status["count"].as_u64().unwrap_or(0) as usize,
                            unavailable: false,
                        },
                        // No annotator: the page refused it or a navigation removed it.
                        None => Annotating {
                            unavailable: command == webkit::Annotate::Start,
                            ..Annotating::default()
                        },
                    };
                    if native.annotate.active && !was_active {
                        self.poll_annotations(cx);
                    }
                }
            }
            webkit::Event::Changed { loading, error } => {
                let mut state = native.page.borrow().state(loading, error);
                if state.target.is_none() {
                    state.target = native.state.target.clone();
                }
                let moved = state.target.as_ref().map(|target| &target.url)
                    != native.state.target.as_ref().map(|target| &target.url);
                if let Some(target) = state.target.clone() {
                    if moved {
                        self.address
                            .update(cx, |address, cx| address.set_value(&target.url, cx));
                    }
                    if !state.loading && state.error.is_none() {
                        self.controller.observe_native_target(target);
                    }
                }
                native.state = state;
            }
        }
        cx.notify();
    }

    /// Host name of the requested page, once there is one.
    pub(super) fn title(&self) -> Option<SharedString> {
        let target = self.frame_state().target?;
        Some(target.title.into())
    }

    /// The requested page's address, once there is one.
    pub(super) fn url(&self) -> Option<String> {
        Some(self.frame_state().target?.url)
    }

    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.page.borrow().reload();
            return;
        }
        self.navigate(BrowserController::reload, cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.page.borrow().back();
            return;
        }
        self.navigate(BrowserController::go_back, cx);
    }

    fn forward(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.page.borrow().forward();
            return;
        }
        self.navigate(BrowserController::go_forward, cx);
    }

    /// Go to `url`.
    pub(super) fn load(&mut self, url: &str, cx: &mut Context<Self>) {
        self.navigate(|controller| controller.load_url(url), cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let value = self.address.read(cx).value().to_owned();
        self.navigate(|controller| controller.load_url(&value), cx);
    }

    /// Run a command, then render the document and address it asked for.
    fn navigate(&mut self, command: impl FnOnce(&mut BrowserController), cx: &mut Context<Self>) {
        command(&mut self.controller);
        #[cfg(target_os = "macos")]
        if let Some(native) = &mut self.native {
            if let Some(request) = self.controller.frame().pending_requests().last() {
                let url = request.target.url.clone();
                let mut page = native.page.borrow_mut();
                match page.parse_address(&url) {
                    Ok(target) if page.load(&target.url) => {
                        native.state.target = Some(target);
                        native.state.loading = true;
                        native.state.error = None;
                    }
                    _ => {
                        native.state.loading = false;
                        native.state.error = Some(Default::default());
                    }
                }
            }
        } else if let Some(request) = self.controller.frame().pending_requests().last()
            && self
                .page
                .as_ref()
                .is_none_or(|page| page.frame.revision != request.revision)
        {
            self.page = Frame::open(request, &self.events).map(Page::new);
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(request) = self.controller.frame().pending_requests().last()
            && self
                .page
                .as_ref()
                .is_none_or(|page| page.frame.revision != request.revision)
        {
            self.page = Frame::open(request, &self.events).map(Page::new);
        }
        let state = self.controller.state();
        if self.address_revision != state.address_revision {
            self.address_revision = state.address_revision;
            let url = state
                .frame
                .target
                .map_or_else(String::new, |target| target.url);
            self.address
                .update(cx, |address, cx| address.set_value(&url, cx));
        }
        cx.notify();
    }

    /// Start or stop the page annotator.
    #[cfg(target_os = "macos")]
    fn toggle_annotate(&mut self, cx: &mut Context<Self>) {
        let Some(native) = &self.native else {
            return;
        };
        let command = if native.annotate.active {
            webkit::Annotate::Stop
        } else {
            webkit::Annotate::Start
        };
        let labels = serde_json::json!({
            "placeholder": cx.t(NAMESPACE, "annotate.note").to_string(),
            "save": cx.t(NAMESPACE, "annotate.save").to_string(),
            "remove": cx.t(NAMESPACE, "annotate.remove").to_string(),
        })
        .to_string();
        native.page.borrow().annotate(command, &labels);
    }

    #[cfg(target_os = "macos")]
    fn annotate(&self, command: webkit::Annotate) {
        if let Some(native) = &self.native {
            native.page.borrow().annotate(command, "{}");
        }
    }

    /// While the annotator runs, ask it for its mark count; the page cannot
    /// report to the app.
    #[cfg(target_os = "macos")]
    fn poll_annotations(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |pane, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(700))
                    .await;
                let running = pane.update(cx, |pane, _| {
                    let active = pane
                        .native
                        .as_ref()
                        .is_some_and(|native| native.annotate.active);
                    if active {
                        pane.annotate(webkit::Annotate::Status);
                    }
                    active
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// The notice under the toolbar when the page refused the annotator.
    #[cfg(target_os = "macos")]
    fn annotate_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let native = self.native.as_ref().filter(|native| native.annotate.unavailable)?;
        let _ = native;
        let p = cx.theme().palette;
        Some(
            div()
                .flex_none()
                .px(px(12.0))
                .py(px(6.0))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(p.alias_label_secondary)
                .bg(p.alias_state_warn_tertiary)
                .child(cx.t(NAMESPACE, "annotate.unavailable"))
                .into_any_element(),
        )
    }

    /// The annotate toolbar: a pill floating over the bottom of the page
    /// while the annotator runs, which the grip drags anywhere on the page.
    #[cfg(target_os = "macos")]
    fn annotate_toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use super::floating_toolbar::{TOOLBAR_HEIGHT, grip, toolbar_count, toolbar_divider, toolbar_pill, toolbar_tool};
        let native = self.native.as_ref().filter(|native| native.annotate.active)?;
        let page = native.page_bounds.get()?;
        let p = cx.theme().palette;
        let accent = p.alias_brand_primary_new_colorprimary_new_color;
        let Annotating { paused, picking, count, .. } = native.annotate;
        let copied = native.copied;
        let dragging = native.drag.is_some();
        // A narrow page keeps the tools and drops the words.
        let compact = f32::from(page.size.width) < 560.0;
        let pill = native.pill.clone();
        let pane = cx.weak_entity();
        let label = |key: &str| cx.t(NAMESPACE, key);
        let bar = toolbar_pill("annotate-toolbar", cx)
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("annotate-grip")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(16.0))
                    .h(px(32.0))
                    .cursor(if dragging { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand })
                    .child(grip(p.alias_label_tertiary))
                    .child(hint("annotate-grip", label("annotate.move"), Side::Top))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|pane, event: &gpui::MouseDownEvent, _, cx| {
                            if let Some(native) = pane.native.as_mut() {
                                native.drag = Some((event.position, native.offset));
                                cx.notify();
                            }
                        }),
                    ),
            )
            .when(!compact, |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.0))
                        .pl(px(2.0))
                        .pr(px(8.0))
                        .child(div().flex_none().size(px(6.0)).rounded_full().bg(accent))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(label("annotate.title")),
                        ),
                )
                .child(toolbar_divider(cx))
            })
            .child(
                toolbar_tool(
                    "annotate-pick",
                    "inspect-outline",
                    label(if picking { "annotate.stopPick" } else { "annotate.pick" }),
                    picking,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |pane, _, _, _| {
                    pane.annotate(webkit::Annotate::Pick(!picking));
                })),
            )
            .child(
                toolbar_tool(
                    "annotate-pause",
                    if paused { "play-outline" } else { "pause-outline" },
                    label(if paused { "annotate.resume" } else { "annotate.pause" }),
                    paused,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |pane, _, _, _| {
                    pane.annotate(webkit::Annotate::Pause(!paused));
                })),
            )
            .child(
                div()
                    .id("annotate-count")
                    .relative()
                    .child(toolbar_count(count, cx))
                    .child(hint(
                        "annotate-count",
                        if count == 0 {
                            label("annotate.hint")
                        } else {
                            cx.t_with(NAMESPACE, "annotate.count", &[("count", &count.to_string())])
                        },
                        Side::Top,
                    )),
            )
            .child(
                toolbar_tool("annotate-clear", "trash-outline", label("annotate.clear"), false, count > 0, cx)
                    .when(count > 0, |tool| {
                        tool.on_click(cx.listener(|pane, _, _, _| pane.annotate(webkit::Annotate::Clear)))
                    }),
            )
            .child(
                toolbar_tool(
                    "annotate-copy",
                    if copied { "check-outline" } else { "copy-outline" },
                    label(if copied { "annotate.copied" } else { "annotate.copy" }),
                    false,
                    count > 0,
                    cx,
                )
                .when(count > 0, |tool| {
                    tool.on_click(cx.listener(|pane, _, _, _| pane.annotate(webkit::Annotate::Copy)))
                }),
            )
            .child(toolbar_divider(cx))
            .map(|bar| {
                if compact {
                    bar.child(
                        toolbar_tool("annotate-send", "send-outline", label("annotate.send"), count > 0, count > 0, cx)
                            .when(count > 0, |tool| {
                                tool.on_click(cx.listener(|pane, _, _, _| pane.annotate(webkit::Annotate::Collect)))
                            }),
                    )
                } else {
                    bar.child(
                        super::cards::button(
                            "annotate-send",
                            label("annotate.send"),
                            super::cards::ButtonVariant::Primary,
                            count == 0,
                            cx,
                        )
                        .h(px(32.0))
                        .px(px(12.0))
                        .text_size(px(13.0))
                        .when(count > 0, |button| {
                            button.on_click(cx.listener(|pane, _, _, _| pane.annotate(webkit::Annotate::Collect)))
                        }),
                    )
                }
            })
            .child(
                toolbar_tool("annotate-done", "close-outline", label("annotate.done"), false, true, cx)
                    .ml(px(2.0))
                    .on_click(cx.listener(|pane, _, _, _| pane.annotate(webkit::Annotate::Stop))),
            )
            .child(
                // Publishes the pill for the page's cut-out, and while
                // dragging follows the pointer anywhere in the window.
                gpui::canvas(
                    move |bounds, _, _| pill.set(Some(bounds)),
                    move |_, (), window, _| {
                        if !dragging {
                            return;
                        }
                        let moved = pane.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                            let _ = moved.update(cx, |pane, cx| {
                                if let Some(native) = pane.native.as_mut()
                                    && let Some((start, origin)) = native.drag
                                {
                                    native.offset = origin + (event.position - start);
                                    cx.notify();
                                }
                            });
                        });
                        let released = pane.clone();
                        window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                            let _ = released.update(cx, |pane, cx| {
                                if let Some(native) = pane.native.as_mut() {
                                    native.drag = None;
                                    cx.notify();
                                }
                            });
                        });
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            );
        // Kept inside the page: the whole pill never leaves it. The pill's
        // width comes from its published bounds (one frame old); before the
        // first frame fall back to a wide estimate so it starts centered.
        let pill_width = native
            .pill
            .get()
            .map(|bounds| f32::from(bounds.size.width))
            .unwrap_or(420.0);
        let half = ((f32::from(page.size.width) - pill_width) / 2.0 - 8.0).max(0.0);
        let x = f32::from(native.offset.x).clamp(-half, half);
        let bottom = (16.0 - f32::from(native.offset.y))
            .clamp(8.0, (f32::from(page.size.height) - TOOLBAR_HEIGHT - 8.0).max(8.0));
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(bottom))
                .flex()
                .justify_center()
                .child(div().relative().left(px(x)).child(bar))
                .into_any_element(),
        )
    }

    /// Put the keyboard in the address field.
    pub(super) fn focus_address(&self, window: &mut Window, cx: &App) {
        window.focus(&self.address.read(cx).focus);
    }

    fn tool(
        id: &'static str,
        glyph: &'static str,
        size: f32,
        label: SharedString,
        enabled: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        div()
            .id(id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(radius::SM))
            .text_color(if enabled {
                p.alias_label_secondary
            } else {
                // The oracle's disabled token is undefined, so it inherits.
                p.alias_label_primary
            })
            .when(enabled, |tool| {
                tool.cursor_pointer().hover(move |style| {
                    style
                        .text_color(p.alias_label_primary)
                        .bg(p.alias_interactive_bg_hover)
                })
            })
            .child(icon(glyph).size(size))
            .child(hint(id, label, Side::Bottom).delay(500))
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let state = self.frame_state();
        let unknown = state.address == BrowserAddressState::Unknown;
        let focused = self.address.read(cx).focus.is_focused(window);
        let external = state.target.as_ref().filter(|_| !unknown);
        let external = external.map(|target| target.url.clone());
        let loaded = state.target.is_some();
        let (text, fill) = if unknown && !focused {
            (p.alias_label_tertiary, p.alias_bg_layer_2)
        } else {
            (p.alias_label_primary, p.alias_bg_layer_1)
        };
        let field = text_input_mouse_handlers(div(), self.address.clone())
            .relative()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h(px(28.0))
            .pl(px(9.0))
            .pr(px(34.0))
            .overflow_hidden()
            .rounded(px(radius::SM))
            .bg(fill)
            .text_color(text)
            .cursor_text()
            .map(|field| {
                if focused {
                    field
                        .border_1()
                        .border_color(p.alias_state_business_primary)
                } else {
                    field
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l2)
                }
            })
            .child(self.address.clone())
            .when(unknown && !focused, |field| {
                field.child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .right(px(8.0))
                        .pl(px(8.0))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .bg(p.alias_bg_layer_2)
                        .child(cx.t(NAMESPACE, "address.changed")),
                )
            });
        let go = Self::tool(
            "browser-go",
            "link-outline",
            16.0,
            cx.t(NAMESPACE, "go"),
            true,
            cx,
        )
        .absolute()
        .top_0()
        .right_0()
        // Keep the field focused so the button survives its own press.
        .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(cx.listener(|pane, _, _, cx| pane.submit(cx)));
        let reload = cx.t(NAMESPACE, "reload");
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(40.0))
            .pl(px(10.0))
            .pr(px(8.0))
            .border_b(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .child(
                Self::tool(
                    "browser-back",
                    "chevron-left-outline",
                    14.0,
                    cx.t(NAMESPACE, "back"),
                    state.can_go_back,
                    cx,
                )
                .on_click(cx.listener(|pane, _, _, cx| pane.back(cx))),
            )
            .child(
                Self::tool(
                    "browser-forward",
                    "chevron-right-outline",
                    14.0,
                    cx.t(NAMESPACE, "forward"),
                    state.can_go_forward,
                    cx,
                )
                .on_click(cx.listener(|pane, _, _, cx| pane.forward(cx))),
            )
            .child(
                Self::tool(
                    "browser-reload",
                    "refresh-outline",
                    16.0,
                    reload,
                    loaded,
                    cx,
                )
                .when(loaded, |tool| {
                    tool.on_click(cx.listener(|pane, _, _, cx| pane.reload(cx)))
                }),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .mx(px(6.0))
                    .child(field)
                    .when(focused, |field| field.child(go)),
            )
            .map(|bar| {
                #[cfg(target_os = "macos")]
                let bar = bar.when(self.native.is_some(), |bar| {
                    let active = self
                        .native
                        .as_ref()
                        .is_some_and(|native| native.annotate.active);
                    let accent = p.alias_brand_primary_new_colorprimary_new_color;
                    bar.child(
                        Self::tool(
                            "browser-annotate",
                            "list-pen-outline",
                            15.0,
                            cx.t(NAMESPACE, "annotate"),
                            loaded,
                            cx,
                        )
                        .when(active, |tool| {
                            tool.text_color(accent).bg(gpui::Hsla::from(accent).alpha(0.12))
                        })
                        .when(loaded, |tool| {
                            tool.on_click(cx.listener(|pane, _, _, cx| pane.toggle_annotate(cx)))
                        }),
                    )
                });
                bar
            })
            .child(
                Self::tool(
                    "browser-external",
                    "right-up-outline",
                    14.0,
                    cx.t(NAMESPACE, "external"),
                    external.is_some(),
                    cx,
                )
                .on_click(move |_, _, _| {
                    if let Some(url) = &external {
                        crate::platform::open_url(url);
                    }
                }),
            )
            .children(state.sandbox_enabled.map(|on| {
                let (glyph, label) = if on {
                    ("sandbox-on", "sandbox.disable")
                } else {
                    ("sandbox-off", "sandbox.enable")
                };
                let label = cx.t(NAMESPACE, label);
                Self::tool("browser-sandbox", glyph, 15.0, label, true, cx)
                    .when(!on, |tool| {
                        tool.text_color(p.alias_state_error_primary)
                            .bg(gpui::Hsla::from(p.alias_state_error_primary).opacity(0.1))
                    })
                    .on_click(cx.listener(move |pane, _, _, cx| {
                        pane.navigate(|controller| controller.set_sandbox(!on), cx);
                    }))
            }))
            .into_any_element()
    }
}

impl Render for BrowserPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let state = self.controller.state();
        let frame = self.frame_state();
        let locale = cx.global::<Catalog>().locale();
        let failure = frame
            .error
            .as_ref()
            .map(|error| match (error.code, &error.description) {
                (Some(code), Some(description)) => locales::copy(
                    locale,
                    "load.failed.detail",
                    &[("code", &code.to_string()), ("description", description)],
                )
                .into(),
                _ => cx.t(NAMESPACE, "load.failed"),
            })
            .into_iter()
            .chain(
                state
                    .address_failure
                    .map(|reason| cx.t(NAMESPACE, reason.locale_key())),
            );
        let notice = |text: SharedString| {
            div()
                .flex_none()
                .px(px(12.0))
                .py(px(6.0))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .child(text)
        };
        let error = p.alias_state_error_primary;
        let placeholder = if frame.target.is_none() {
            Some("start")
        } else if frame.loading && frame.error.is_none() {
            Some("loading")
        } else {
            None
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h_0()
            .bg(p.alias_bg_base)
            .text_color(p.alias_label_primary)
            .child(self.toolbar(window, cx))
            .map(|body| {
                #[cfg(target_os = "macos")]
                let body = body.children(self.annotate_notice(cx));
                body
            })
            .when(frame.sandbox_enabled == Some(false), |body| {
                body.child(
                    notice(cx.t(NAMESPACE, "sandbox.warning"))
                        .text_color(p.alias_label_secondary)
                        .bg(p.alias_state_warn_tertiary),
                )
            })
            .children(failure.map(|text| {
                notice(text)
                    .text_color(error)
                    .bg(gpui::Hsla::from(error).opacity(0.08))
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(placeholder.map(|key| {
                        let start = key == "start";
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .when(start, |page| page.pt(gpui::relative(0.28)))
                            .when(!start, |page| page.justify_center())
                            .gap(px(12.0))
                            .p(px(24.0))
                            .text_center()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .when(start, |page| {
                                page.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(48.0))
                                        .rounded(px(radius::LG))
                                        .border(dsh_ui_prelude::components::hairline())
                                        .border_color(p.alias_border_l2)
                                        .bg(p.alias_bg_layer_1)
                                        .child(
                                            icon("globe-outline")
                                                .size(22.0)
                                                .color(p.alias_label_secondary),
                                        ),
                                )
                            })
                            .child(cx.t(NAMESPACE, key))
                    }))
                    .children(self.page.clone().map(Page::viewport))
                    .map(|body| {
                        #[cfg(target_os = "macos")]
                        let body = body.children(
                            self.native
                                .as_ref()
                                .filter(|native| native.state.target.is_some())
                                .map(NativeTab::viewport),
                        );
                        #[cfg(target_os = "macos")]
                        let body = body.children(self.annotate_toolbar(cx));
                        body
                    }),
            )
            .when(frame.address == BrowserAddressState::Unknown, |body| {
                body.child(
                    div()
                        .flex_none()
                        .px(px(10.0))
                        .py(px(4.0))
                        .border_t(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l3)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(p.alias_label_tertiary)
                        .child(dsh_ui_prelude::components::truncated(
                            cx.t(NAMESPACE, "address.unknown"),
                        )),
                )
            })
    }
}
