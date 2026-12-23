//! Browser iframe frames owned by the DOM platform.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dsh_client_ui_sidebar_browser::units::u169b::{BrowserRenderRequest, WEB_BROWSER_SANDBOX};
use dsh_ui_prelude::hint::bubble_bounds;
use futures::channel::mpsc;
use gpui::{Bounds, HitboxBehavior, IntoElement, Pixels, Styled, div};
use wasm_bindgen::{JsCast, closure::Closure};

/// Corner radius left around a menu or dialog drawn over the page.
const CUTOUT_RADIUS: f32 = 8.0;

/// What an iframe can report without reading cross-origin content.
pub(crate) enum FrameEvent {
    Loaded(u64),
    Failed(u64),
}

/// One iframe document. Dropping it removes the element.
pub(crate) struct Frame {
    element: web_sys::HtmlElement,
    pub(crate) revision: u64,
    placed: RefCell<String>,
    _listeners: Vec<Closure<dyn FnMut()>>,
}

impl Frame {
    /// Add a hidden iframe with `attributes`, the last of which is its address.
    pub(crate) fn mount(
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

    pub(crate) fn open(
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
pub(super) fn clip_path(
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
    let mut path = outline(bounds, visible, 0.0);
    for cover in covers {
        path.push_str(&outline(bounds, cover, CUTOUT_RADIUS));
    }
    format!("path(evenodd, \"{path}\")")
}

/// `area` with rounded corners as an SVG path, in the coordinates of the iframe at `bounds`.
pub(super) fn outline(bounds: Bounds<Pixels>, area: Bounds<Pixels>, radius: f32) -> String {
    let x = f32::from(area.left() - bounds.left());
    let y = f32::from(area.top() - bounds.top());
    let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
    let r = radius.min(w / 2.0).min(h / 2.0);
    let (across, down) = (w - 2.0 * r, h - 2.0 * r);
    format!(
        "M{} {y}h{across}a{r} {r} 0 0 1 {r} {r}v{down}a{r} {r} 0 0 1 -{r} {r}h-{across}a{r} {r} 0 0 1 -{r} -{r}v-{down}a{r} {r} 0 0 1 {r} -{r}z",
        x + r
    )
}

thread_local! {
    /// Live iframes, and whether the frame being painted has placed each.
    static FRAMES: RefCell<Vec<(std::rc::Weak<Frame>, Rc<Cell<bool>>)>> = RefCell::default();
}

pub(crate) fn sweep_frames() -> impl IntoElement {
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
pub(crate) struct Page {
    pub(crate) frame: Rc<Frame>,
    placed: Rc<Cell<bool>>,
}

impl Page {
    pub(crate) fn new(frame: Frame) -> Self {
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
    pub(crate) fn with_content(url: &str, title: &str, content: String) -> Option<Self> {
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
    pub(crate) fn viewport(self) -> impl IntoElement {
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
                // Cutting out all of it leaves a line of the page at half pixels.
                if covers.iter().any(|cover| visible.is_contained_within(cover)) {
                    return;
                }
                self.placed.set(true);
                self.frame.place(bounds, visible, covers);
            },
        )
        .absolute()
        .inset_0()
    }
}

