//! Live View in DSH in a browser: which chats the page follows, and the
//! pop-out as a panel inside the page, since a page has no window of its own
//! to open over the Mac's.
use super::place::{Drag, inside};
use super::popout::{self, PopOut};
use super::{Hero, Label, Layout, live};
use dsh_ui_prelude::{ActiveTheme, metrics::radius};
use futures::StreamExt as _;
use gpui::{
    AnyElement, App, Context, CursorStyle, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, WeakEntity,
    Window, div, prelude::*, px,
};

/// Width of the panel's edges that resize it.
const EDGE: f32 = 6.;

fn start(edges: Option<(i8, i8)>, panel: WeakEntity<PopOut>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        let page = window.viewport_size();
        cx.stop_propagation();
        let _ = panel.update(cx, |panel, _| {
            panel.place.drag = Some(Drag { edges, from: event.position, bounds: panel.place.on(page) });
        });
    }
}

/// The band behind the panel's toolbar that moves it, as a title bar does.
pub(super) fn drag_band(height: f32, cx: &mut Context<PopOut>) -> AnyElement {
    let band = div().absolute().top_0().left_0().right_0().h(px(height));
    band.on_mouse_down(MouseButton::Left, start(None, cx.weak_entity())).into_any_element()
}

/// The panel's edges and corners, and the pointer while one is dragged.
pub(super) fn handles(cx: &mut Context<PopOut>) -> Vec<AnyElement> {
    let mut handles: Vec<AnyElement> = [
        ((0, -1), CursorStyle::ResizeUpDown),
        ((0, 1), CursorStyle::ResizeUpDown),
        ((-1, 0), CursorStyle::ResizeLeftRight),
        ((1, 0), CursorStyle::ResizeLeftRight),
        ((-1, -1), CursorStyle::ResizeUpLeftDownRight),
        ((1, 1), CursorStyle::ResizeUpLeftDownRight),
        ((1, -1), CursorStyle::ResizeUpRightDownLeft),
        ((-1, 1), CursorStyle::ResizeUpRightDownLeft),
    ]
    .into_iter()
    .map(|((x, y), cursor)| {
        // Corners are drawn last and are twice as wide.
        let thick = if x != 0 && y != 0 { 2. * EDGE } else { EDGE };
        div()
            .absolute()
            .when(x == 0, |edge| edge.left_0().right_0())
            .when(x < 0, |edge| edge.left_0().w(px(thick)))
            .when(x > 0, |edge| edge.right_0().w(px(thick)))
            .when(y == 0, |edge| edge.top_0().bottom_0())
            .when(y < 0, |edge| edge.top_0().h(px(thick)))
            .when(y > 0, |edge| edge.bottom_0().h(px(thick)))
            .cursor(cursor)
            .occlude()
            .on_mouse_down(MouseButton::Left, start(Some((x, y)), cx.weak_entity()))
            .into_any_element()
    })
    .collect();
    // Always listening: a quick click is over before the next frame.
    let owner = cx.weak_entity();
    handles.push(
        gpui::canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moved = owner.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    let (page, held) = (window.viewport_size(), event.pressed_button == Some(MouseButton::Left));
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |panel, cx| {
                            if panel.place.moved(event.position, held, page) {
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    let _ = owner.update(cx, |panel, _| panel.place.drag = None);
                });
            },
        )
        .into_any_element(),
    );
    handles
}

impl Hero {
    /// A page never shrinks to the small chat of the Mac window.
    pub(super) fn compact_shrunk(&self) -> bool {
        false
    }

    /// Follow the chats whose Live View may show: the open one while its turn
    /// runs, and the one in the panel. Called before every root render.
    pub(in crate::app) fn follow_live_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.embedded() {
            return;
        }
        if self.live_changes.is_none() {
            let (sender, mut changes) = futures::channel::mpsc::unbounded::<()>();
            live::on_change(move || {
                let _ = sender.unbounded_send(());
            });
            self.live_changes = Some(cx.spawn(async move |hero, cx| {
                while changes.next().await.is_some() && hero.update(cx, |_, cx| cx.notify()).is_ok() {}
            }));
        }
        let mut sessions: Vec<String> = self.turn.session.clone().filter(|_| self.turn_running()).into_iter().collect();
        if let Some(view) = self.live_view.as_ref().filter(|view| view.popout.is_some())
            && !sessions.contains(&view.session)
        {
            sessions.push(view.session.clone());
        }
        live::follow(&sessions);
        // The page showed the takeover at once; the Mac may still say no.
        if self.live_view.as_ref().is_some_and(|view| live::refused(&view.session)) {
            self.show_warning_toast(Label::Refused.text(cx).into(), window, cx);
        }
    }

    /// Move the open screen into or out of the panel. The page keeps its one
    /// stream of pictures.
    pub(super) fn move_live_window(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((session, screen, was)) =
            self.live_view.as_ref().map(|view| (view.session.clone(), view.screen.clone(), view.layout))
        else {
            return false;
        };
        screen.update(cx, |screen, cx| screen.let_go(window, cx));
        if was == Layout::Docked && self.panels.drop_live_tabs() {
            self.sync_right_width(window);
        }
        let popout = (layout == Layout::Window).then(|| popout::open(session, screen, window, cx));
        if let Some(view) = &mut self.live_view {
            view.popout = popout;
        }
        true
    }

    /// The panel over the page, while Live View is popped out.
    pub(in crate::app) fn live_panel(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let panel = self.live_view.as_ref()?.popout.clone()?;
        let theme = cx.theme();
        let at = panel.read(cx).place.on(window.viewport_size());
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .left(at.origin.x)
                    .top(at.origin.y)
                    .w(at.size.width)
                    .h(at.size.height)
                    .occlude()
                    .rounded(px(radius::LG))
                    .bg(theme.palette.alias_bg_base)
                    .shadow(theme.elevation_panel(theme.palette.alias_border_l1))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
