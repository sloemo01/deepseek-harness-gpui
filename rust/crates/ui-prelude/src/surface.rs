//! Motion of surfaces that come and go over the page: menus, popovers,
//! dialogs and their masks.
//!
//! A surface springs in when its element first appears. When the element is no
//! longer drawn, its last frame springs back the same way, so owners simply stop
//! rendering a surface to close it. The closing picture takes no input. Opening
//! a surface again on its way out turns it around where it is.

use std::{cell::RefCell, collections::HashMap};

use dsh_client_ui_core::spring::Spring;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, PaintMotion, PaintRecording, Pixels, Point, SharedString, Window, WindowId, point, px,
};

/// Where a surface comes from and goes back to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    /// The pointer, which is on the control that opens the surface. A surface
    /// opened from the keyboard grows from its center.
    Pointer,
    /// Its own center, as dialogs do.
    Center,
    /// Nowhere: it only fades, as masks do.
    Fade,
    /// A place this far from its own.
    Offset(f32, f32),
}

const MENU_SCALE: f32 = 0.84;
const DIALOG_SCALE: f32 = 0.94;
/// Seconds and bounce of the spring in, and of the one out. Dialogs and masks
/// change the whole window and take their time; a menu answers a press.
const IN: (f32, f32) = (0.36, 0.14);
const OUT: (f32, f32) = (0.26, 0.0);
const MENU_IN: (f32, f32) = (0.28, 0.1);
const MENU_OUT: (f32, f32) = (0.18, 0.0);

struct Motion {
    from: From,
    origin: Point<Pixels>,
    spring: Spring,
    /// Painted in this frame.
    present: bool,
    /// Place in the painting order of the last frame that had it.
    order: usize,
    picture: Option<PaintRecording>,
}

type Key = (WindowId, SharedString);

thread_local! {
    static MOTIONS: RefCell<HashMap<Key, Motion>> = RefCell::default();
    static ORDER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static REDUCED: std::cell::Cell<fn() -> bool> = const { std::cell::Cell::new(|| false) };
}

/// Show and hide surfaces at once while `preference` holds.
pub fn set_reduced_motion(preference: fn() -> bool) {
    REDUCED.set(preference);
}

/// Whether motion is reduced.
pub fn reduced_motion() -> bool {
    REDUCED.get()()
}

/// Draw `child` as the surface `key`, which no other surface on screen has.
/// `child` is the surface itself, not a seat around it: its bounds are what the
/// motion starts from.
pub fn surface(key: impl Into<SharedString>, from: From, child: impl IntoElement) -> Surface {
    Surface { key: key.into(), from, child: child.into_any_element() }
}

/// Element of [`surface`].
pub struct Surface {
    key: SharedString,
    from: From,
    child: AnyElement,
}

impl IntoElement for Surface {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl From {
    fn timing(self, shown: bool) -> (f32, f32) {
        match (self, shown) {
            (From::Pointer | From::Offset(..), true) => MENU_IN,
            (From::Pointer | From::Offset(..), false) => MENU_OUT,
            (From::Center | From::Fade, true) => IN,
            (From::Center | From::Fade, false) => OUT,
        }
    }
}

impl Motion {
    fn new(from: From, bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Self {
        let pointer = from == From::Pointer
            && crate::InputModality::current(cx) != crate::InputModality::Keyboard;
        let origin = if pointer {
            let pointer = window.mouse_position();
            point(
                pointer.x.clamp(bounds.left(), bounds.right().max(bounds.left())),
                pointer.y.clamp(bounds.top(), bounds.bottom().max(bounds.top())),
            )
        } else {
            bounds.center()
        };
        let (seconds, bounce) = from.timing(true);
        Self { from, origin, spring: Spring::from_duration(0.0, seconds, bounce), present: true, order: 0, picture: None }
    }

    fn look(&self) -> PaintMotion {
        let t = self.spring.value();
        let grown = |from: f32| from + (1.0 - from) * t;
        // Text is readable well before the surface has its full size.
        let seen = (t * 1.5).clamp(0.0, 1.0);
        let opacity = seen * seen * (3.0 - 2.0 * seen);
        let (scale, shift) = match self.from {
            From::Pointer => (grown(MENU_SCALE), Point::default()),
            From::Center => (grown(DIALOG_SCALE), Point::default()),
            From::Fade => (1.0, Point::default()),
            From::Offset(x, y) => (1.0, point(px(x * (1.0 - t)), px(y * (1.0 - t)))),
        };
        PaintMotion { origin: self.origin, scale, shift, opacity }
    }

    /// Move towards `shown` and say how to paint, and whether it still moves.
    fn advance(&mut self, shown: bool) -> (PaintMotion, bool) {
        let target = if shown { 1.0 } else { 0.0 };
        let moving = if reduced_motion() {
            self.spring.snap(target);
            false
        } else {
            if self.spring.target() != target || self.spring.value() == 1.0 - target {
                let (seconds, bounce) = self.from.timing(shown);
                self.spring.retime(seconds, bounce);
            }
            self.spring.set_target(target);
            self.spring.tick()
        };
        (self.look(), moving)
    }
}

/// The scale the surface `key` had in the last frame, once nothing shows through it.
pub fn opaque(key: impl Into<SharedString>, window: &Window) -> Option<f32> {
    if reduced_motion() {
        return Some(1.0);
    }
    let key = (window.window_handle().window_id(), key.into());
    let look = MOTIONS.with_borrow(|motions| motions.get(&key).map(Motion::look))?;
    (look.opacity >= 1.0).then_some(look.scale)
}

/// Paint the surfaces that the frame no longer has.
fn finish(window: &mut Window, _: &mut App) {
    let id = window.window_handle().window_id();
    let mut gone: Vec<(Key, Motion)> = MOTIONS.with_borrow_mut(|motions| {
        let mut keys: Vec<Key> = Vec::new();
        for (key, motion) in motions.iter_mut().filter(|((window, _), _)| *window == id) {
            if !std::mem::replace(&mut motion.present, false) {
                keys.push(key.clone());
            }
        }
        keys.into_iter().filter_map(|key| motions.remove_entry(&key)).collect()
    });
    gone.sort_by_key(|(_, motion)| motion.order);
    let mut moves = false;
    for (key, mut motion) in gone {
        let (paint, moving) = motion.advance(false);
        let Some(picture) = motion.picture.take().filter(|_| moving) else { continue };
        window.with_paint_motion(paint, |window| window.paint_recording(&picture));
        motion.picture = Some(picture);
        moves = true;
        MOTIONS.with_borrow_mut(|motions| motions.insert(key, motion));
    }
    if moves {
        window.request_motion_frame();
    }
}

impl Element for Surface {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.set_paint_finisher(finish);
        // `finish` takes a surface that a frame does not paint for closed.
        window.needs_every_frame();
        let key = (window.window_handle().window_id(), self.key.clone());
        let mut motion = MOTIONS
            .with_borrow_mut(|motions| motions.remove(&key))
            .unwrap_or_else(|| Motion::new(self.from, bounds, window, cx));
        let (paint, moving) = motion.advance(true);
        motion.order = ORDER.replace(ORDER.get().wrapping_add(1));
        let child = &mut self.child;
        let ((), picture) = window
            .with_paint_motion(paint, |window| window.record_paint(|window| child.paint(window, cx)));
        motion.present = true;
        motion.picture = Some(picture);
        MOTIONS.with_borrow_mut(|motions| motions.insert(key, motion));
        if moving {
            window.request_motion_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    use gpui::{Context, Render, TestAppContext, div, prelude::*};

    struct Page {
        open: bool,
        clicks: Rc<std::cell::Cell<usize>>,
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            div().size_full().when(self.open, |page| {
                page.child(gpui::deferred(surface(
                    "mask",
                    From::Fade,
                    div().child(surface("menu", From::Pointer, div()
                        .id("menu")
                        .debug_selector(|| "menu".into())
                        .size(px(100.0))
                        .bg(gpui::rgb(0xffffff))
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                    )),
                )))
            })
        }
    }
    fn value() -> Option<f32> {
        MOTIONS.with_borrow(|motions| {
            motions
                .iter()
                .find(|((_, key), _)| key.as_ref() == "menu")
                .map(|(_, motion)| motion.spring.value())
        })
    }
    fn painted() -> Vec<bool> {
        MOTIONS.with_borrow(|motions| {
            let mut motions: Vec<_> = motions.values().collect();
            motions.sort_by_key(|motion| motion.order);
            motions.iter().map(|motion| !motion.picture.as_ref().unwrap().is_empty()).collect()
        })
    }

    #[gpui::test]
    fn a_surface_turns_around_and_leaves_nothing_behind(cx: &mut TestAppContext) {
        let clicks = Rc::new(std::cell::Cell::new(0));
        let (page, cx) = cx.add_window_view(|_, _| Page { open: false, clicks: clicks.clone() });
        let set = |cx: &mut gpui::VisualTestContext, open: bool| {
            page.update(cx, |page, cx| {
                page.open = open;
                cx.notify();
            });
            cx.run_until_parked();
        };
        let frame = |cx: &mut gpui::VisualTestContext| {
            std::thread::sleep(std::time::Duration::from_millis(16));
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        };
        assert_eq!(value(), None);
        set(cx, true);
        for _ in 0..4 {
            frame(cx);
        }
        let opening = value().expect("the surface is moving");
        assert!(opening > 0.05 && opening < 0.99, "{opening}");

        assert_eq!(painted(), [false, true], "the menu is only in its own picture");
        set(cx, false);
        frame(cx);
        frame(cx);
        let closing = value().expect("its picture stays");
        assert!(closing < 1.0, "{closing}");
        cx.simulate_click(point(px(50.0), px(50.0)), gpui::Modifiers::none());
        assert_eq!(clicks.get(), 0, "a closing surface takes no input");

        set(cx, true);
        frame(cx);
        assert!(value().unwrap() > 0.0, "it turns around where it is");
        for _ in 0..60 {
            frame(cx);
        }
        assert_eq!(value(), Some(1.0));
        cx.simulate_click(point(px(50.0), px(50.0)), gpui::Modifiers::none());
        assert_eq!(clicks.get(), 1);

        set(cx, false);
        for _ in 0..60 {
            frame(cx);
        }
        assert_eq!(value(), None);
    }
}
