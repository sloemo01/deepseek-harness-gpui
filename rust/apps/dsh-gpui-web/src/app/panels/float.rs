//! Tabs taken out of the sidebar, each in a window of its own over the app.
//! They stay when the sidebar is closed.

use gpui::{
    AnyElement, Context, CursorStyle, FocusHandle, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, SharedString, Size, Window, div, prelude::*, px,
};

use dsh_ui_prelude::{ActiveTheme, Localize, icon, panel::PanelState};

use super::{DraggedTab, FlashTarget, Hero, Pane, Panels, Tab, flash_shadows};

const SIZE: (f32, f32) = (380.0, 300.0);
const MIN_SIZE: (f32, f32) = (220.0, 140.0);
/// Where the first window from a menu stands, and the step to each further one.
const ORIGIN: (f32, f32) = (160.0, 120.0);
const STEP: f32 = 24.0;
/// How far above and left of the drop point a dragged-out window stands.
const GRAB: (f32, f32) = (60.0, 14.0);
const CORNER: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Rect {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl Rect {
    pub(super) fn at(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            width: SIZE.0,
            height: SIZE.1,
        }
    }

    pub(super) fn dropped(at: Point<Pixels>) -> Self {
        Self::at(f32::from(at.x) - GRAB.0, f32::from(at.y) - GRAB.1)
    }

    /// Where the window is drawn in a view of this size.
    pub(super) fn inside(self, view: Size<Pixels>) -> Self {
        let (wide, high) = (f32::from(view.width), f32::from(view.height));
        let width = self.width.max(MIN_SIZE.0).min(wide);
        let height = self.height.max(MIN_SIZE.1).min(high);
        Self {
            x: self.x.min(wide - width).max(0.0),
            y: self.y.min(high - height).max(0.0),
            width,
            height,
        }
    }

    /// The window as a drag of `(dx, dy)` leaves it: moved, or with its lower
    /// right corner moved.
    fn dragged(self, resize: bool, dx: f32, dy: f32, view: Size<Pixels>) -> Self {
        if !resize {
            return Self {
                x: self.x + dx,
                y: self.y + dy,
                ..self
            }
            .inside(view);
        }
        let room = (
            f32::from(view.width) - self.x,
            f32::from(view.height) - self.y,
        );
        Self {
            width: (self.width + dx).min(room.0),
            height: (self.height + dy).min(room.1),
            ..self
        }
        .inside(view)
    }
}

pub(super) struct Float {
    pub(super) id: u64,
    pub(super) tab: Tab,
    pub(super) rect: Rect,
    /// `None` only in tests without a window.
    pub(super) focus: Option<FocusHandle>,
}

struct Drag {
    id: u64,
    resize: bool,
    from: Point<Pixels>,
    rect: Rect,
}

/// The floating windows, the one in front last.
#[derive(Default)]
pub(super) struct Floats {
    pub(super) list: Vec<Float>,
    drag: Option<Drag>,
    next: u64,
}

impl Floats {
    pub(super) fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.list.iter().map(|float| &float.tab)
    }

    pub(super) fn add(&mut self, tab: Tab, rect: Rect, focus: Option<FocusHandle>) -> u64 {
        self.next += 1;
        let id = self.next;
        self.list.push(Float {
            id,
            tab,
            rect,
            focus,
        });
        id
    }

    pub(super) fn cascade(&self) -> Rect {
        let step = self.list.len() as f32 * STEP;
        Rect::at(ORIGIN.0 + step, ORIGIN.1 + step)
    }

    pub(super) fn get(&self, id: u64) -> Option<&Float> {
        self.list.iter().find(|float| float.id == id)
    }

    pub(super) fn holding(&self, found: impl Fn(&Tab) -> bool) -> Option<u64> {
        self.list
            .iter()
            .find(|float| found(&float.tab))
            .map(|float| float.id)
    }

    pub(super) fn raise(&mut self, id: u64) -> bool {
        let Some(at) = self.list.iter().position(|float| float.id == id) else {
            return false;
        };
        let float = self.list.remove(at);
        self.list.push(float);
        at + 1 != self.list.len()
    }

    pub(super) fn remove(&mut self, id: u64) -> Option<Float> {
        let at = self.list.iter().position(|float| float.id == id)?;
        self.drag = None;
        Some(self.list.remove(at))
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn end_drag(&mut self) {
        self.drag = None;
    }

    fn begin(&mut self, id: u64, resize: bool, from: Point<Pixels>, view: Size<Pixels>) {
        self.drag = self.get(id).map(|float| Drag {
            id,
            resize,
            from,
            rect: float.rect.inside(view),
        });
    }

    fn drag_to(&mut self, at: Point<Pixels>, view: Size<Pixels>) -> bool {
        let Some(drag) = &self.drag else { return false };
        let (dx, dy) = (f32::from(at.x - drag.from.x), f32::from(at.y - drag.from.y));
        let rect = drag.rect.dragged(drag.resize, dx, dy, view);
        let id = drag.id;
        match self.list.iter_mut().find(|float| float.id == id) {
            // A press that did not move leaves the place as it was.
            Some(float) if (dx, dy) != (0.0, 0.0) && float.rect != rect => {
                float.rect = rect;
                true
            }
            _ => false,
        }
    }
}

impl Panels {
    /// Open `tab` in the selected pane, or bring forward the window that has it.
    pub(super) fn open(&mut self, tab: Tab, replace_start: bool) {
        if let Some(id) = self.floats.holding(|open| *open == tab) {
            self.show_float(id);
        } else {
            self.panes[self.selected].open(tab, replace_start);
        }
    }

    /// Bring a window to the front and light it up.
    pub(super) fn show_float(&mut self, id: u64) {
        self.floats.raise(id);
        self.flash = Some((FlashTarget::Floating(id), crate::platform::date_now()));
    }

    /// The tabs in front of their pane or in a window.
    pub(super) fn front_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.panes
            .iter()
            .filter_map(Pane::active_tab)
            .chain(self.floats.tabs())
    }

    pub(super) fn all_tabs_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.panes
            .iter_mut()
            .flat_map(|pane| &mut pane.tabs)
            .chain(self.floats.list.iter_mut().map(|float| &mut float.tab))
    }
}

impl Hero {
    /// The file menu's "Open in floating panel": previews `path` in a window
    /// over the chat instead of a sidebar tab.
    pub(in crate::app) fn open_floating_panel(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let path = path.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_floating_panel(path, window, cx);
            }) {
                return;
            }
        }
        let path = self.workspace_relative(path);
        let held = self
            .panels
            .floats
            .holding(|tab| matches!(tab, Tab::File { path: open, .. } if *open == path));
        if let Some(id) = held {
            self.panels.show_float(id);
            self.focus_float(id, window, cx);
            self.preview_file(path, window, cx);
            cx.notify();
            return;
        }
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&path)
            .to_owned()
            .into();
        let rect = self.panels.floats.cascade();
        self.add_float(Tab::File { path, name }, rect, window, cx);
    }

    pub(super) fn add_float(
        &mut self,
        tab: Tab,
        rect: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        let id = self.panels.floats.add(tab, rect, Some(focus.clone()));
        focus.focus(window);
        self.load_float(id, window, cx);
        cx.notify();
    }

    fn focus_float(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(float) = self.panels.floats.get(id) else {
            return;
        };
        if let Some(focus) = &float.focus {
            focus.focus(window);
        }
        if let Tab::Terminal(pane) = float.tab.clone() {
            pane.update(cx, |pane, _| pane.request_focus());
        }
    }

    /// Fetch what a window shows and does not have yet.
    pub(super) fn load_float(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panels.floats.get(id).map(|float| float.tab.clone()) else {
            return;
        };
        match &tab {
            Tab::Terminal(pane) => pane.update(cx, |pane, _| pane.request_focus()),
            Tab::File { path, .. } if !self.panels.holds(path, self.file_viewer(path)) => {
                self.preview_file(path.clone(), window, cx);
            }
            Tab::Diff {
                session,
                seq,
                index,
                ..
            } if !self.panels.diffs.iter().any(|diff| diff.belongs_to(&tab)) => {
                self.load_diff(session.clone(), *seq, *index, window, cx);
            }
            _ => {}
        }
    }

    /// Take a tab dragged out of the sidebar into a window at the pointer.
    pub(super) fn float_tab(
        &mut self,
        drag: DraggedTab,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panels.tab_drop_hint = None;
        let Some(tab) = self.panels.panes[drag.pane].tabs.get(drag.index) else {
            return;
        };
        if *tab == Tab::Start {
            return;
        }
        self.panels.selected = drag.pane;
        let tab = self.panels.remove(drag.index);
        // In its window before the pane shows another tab, so that its content stays.
        let focus = cx.focus_handle();
        let id = self
            .panels
            .floats
            .add(tab, Rect::dropped(at), Some(focus.clone()));
        self.after_tab_left(window, cx);
        focus.focus(window);
        self.load_float(id, window, cx);
        cx.notify();
    }

    /// Put a window's tab back into the sidebar.
    pub(super) fn dock_float(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(float) = self.panels.floats.remove(id) else {
            return;
        };
        self.end_flash_of(id);
        self.open_right();
        let replace_start = self.panels.tabs == [Tab::Start];
        let selected = self.panels.selected;
        self.panels.panes[selected].open(float.tab, replace_start);
        self.activate_tab(self.panels.active, window, cx);
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Close a window and its tab, as closing the tab in the sidebar does: a
    /// terminal ends its program.
    pub(super) fn close_float(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(float) = self.panels.floats.remove(id) else {
            return;
        };
        self.end_flash_of(id);
        self.release_tab(float.tab, cx);
        self.panels.prune_previews();
        if self.panels.open {
            self.panel_focus[self.panels.selected].focus(window);
        }
        cx.notify();
    }

    fn end_flash_of(&mut self, id: u64) {
        if matches!(self.panels.flash, Some((FlashTarget::Floating(lit), _)) if lit == id) {
            self.panels.flash = None;
        }
    }

    /// The window that has the keyboard.
    pub(super) fn focused_float(&self, window: &Window, cx: &Context<Self>) -> Option<(u64, Tab)> {
        self.panels
            .floats
            .list
            .iter()
            .find(|float| {
                float
                    .focus
                    .as_ref()
                    .is_some_and(|focus| focus.contains_focused(window, cx))
            })
            .map(|float| (float.id, float.tab.clone()))
    }

    fn press_float(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let raised = self.panels.floats.raise(id);
        let focus = self
            .panels
            .floats
            .get(id)
            .and_then(|float| float.focus.clone());
        // Within the window, the pressed control takes the keyboard itself.
        if let Some(focus) = focus
            && !focus.contains_focused(window, cx)
        {
            focus.focus(window);
        }
        if raised {
            cx.notify();
        }
    }

    /// The floating windows, and while a tab is dragged, the place around the
    /// sidebar where releasing it makes one.
    pub(in crate::app) fn floating_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let accepting = self.panels.open && cx.has_active_drag();
        if self.panels.floats.list.is_empty() && !accepting {
            return None;
        }
        let view = window.viewport_size();
        let outside = accepting.then(|| {
            div()
                .debug_selector(|| "float-drop".into())
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(px(self.dock_width(window)))
                .on_drop(cx.listener(|hero, drag: &DraggedTab, window, cx| {
                    hero.float_tab(*drag, window.mouse_position(), window, cx);
                }))
        });
        let windows: Vec<_> = self
            .panels
            .floats
            .list
            .iter()
            .map(|float| self.float_window(float, view, window, cx))
            .collect();
        // Above the windows, so that a fast pointer does not lose the one it drags.
        let catcher = self.panels.floats.dragging().then(|| {
            let end = |hero: &mut Self, cx: &mut Context<Self>| {
                hero.panels.floats.end_drag();
                cx.notify();
            };
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_move(
                    cx.listener(move |hero, event: &MouseMoveEvent, window, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            end(hero, cx);
                        } else if hero
                            .panels
                            .floats
                            .drag_to(event.position, window.viewport_size())
                        {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |hero, _, _, cx| end(hero, cx)),
                )
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .children(outside)
                .children(windows)
                .children(catcher)
                .into_any_element(),
        )
    }

    fn float_window(
        &self,
        float: &super::float::Float,
        view: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = float.id;
        let rect = float.rect.inside(view);
        let (glyph, name) = self.tab_face(&float.tab, cx);
        let body = match &float.tab {
            // A saved terminal before the Host has listed it.
            Tab::Start => PanelState::Loading {
                message: Some(cx.t("sidebarFiles", "loading")),
                rows: 1,
            }
            .render(None, cx)
            .into_any_element(),
            tab => self.tab_body(Some(tab.clone()), None, Some(id), window, cx),
        };
        // A native page is square and lies above the window, so it keeps clear
        // of the rounded corners.
        let inset = matches!(float.tab, Tab::Browser(_) | Tab::Plugin { .. });
        let theme = cx.theme();
        let p = theme.palette;
        let mut shadows = Vec::new();
        if let Some(opacity) = self.panels.flash_opacity(FlashTarget::Floating(id)) {
            shadows.extend(
                flash_shadows(p.specific_sidebar_right_flash, opacity)
                    .into_iter()
                    .rev(),
            );
        }
        shadows.extend(
            theme
                .elevation_prominent(p.alias_border_l2)
                .into_iter()
                .rev(),
        );
        let button = |name: &'static str, glyph: &'static str| {
            div()
                .id((name, id))
                .debug_selector(move || format!("{name}-{id}"))
                .hit_slop(
                    px(dsh_ui_prelude::touch::pick(0.0, 4.0)),
                    dsh_ui_prelude::touch::slop(16.0),
                )
                .cursor_pointer()
                .child(icon(glyph).size(16.0).color(p.alias_label_secondary))
        };
        let press = move |resize: bool| {
            move |hero: &mut Self,
                  event: &MouseDownEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                hero.panels
                    .floats
                    .begin(id, resize, event.position, window.viewport_size());
                cx.notify();
            }
        };
        let header =
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(40.0))
                .px(px(20.0))
                .text_size(px(13.0))
                .child(
                    div()
                        .debug_selector(move || format!("float-grip-{id}"))
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_grab()
                        .on_mouse_down(MouseButton::Left, cx.listener(press(false)))
                        .child(glyph)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(SharedString::from(name)),
                        ),
                )
                .child(button("float-dock", "panel-left-outline").on_click(
                    cx.listener(move |hero, _, window, cx| hero.dock_float(id, window, cx)),
                ))
                .child(button("float-close", "close-outline").on_click(
                    cx.listener(move |hero, _, window, cx| hero.close_float(id, window, cx)),
                ));
        let corner = div()
            .debug_selector(move || format!("float-corner-{id}"))
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(CORNER))
            .occlude()
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .on_mouse_down(MouseButton::Left, cx.listener(press(true)));
        div()
            .id(("floating-panel", id))
            .debug_selector(move || format!("floating-panel-{id}"))
            .when_some(float.focus.as_ref(), |panel, focus| {
                panel.track_focus(focus)
            })
            .capture_any_mouse_down(
                cx.listener(move |hero, _, window, cx| hero.press_float(id, window, cx)),
            )
            .on_drop(cx.listener(|hero, drag: &DraggedTab, window, cx| {
                hero.float_tab(*drag, window.mouse_position(), window, cx);
            }))
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.width))
            .h(px(rect.height))
            .flex()
            .flex_col()
            .rounded(px(24.0))
            .bg(p.alias_bg_layer_2)
            .border_1()
            .border_color(p.alias_border_l2)
            .shadow(shadows)
            .occlude()
            .overflow_hidden()
            .text_color(p.alias_label_primary)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .when(inset, |body| body.px(px(8.0)).pb(px(10.0)))
                    .child(body),
            )
            .child(corner)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(width: f32, height: f32) -> Size<Pixels> {
        gpui::size(px(width), px(height))
    }

    #[test]
    fn a_window_stays_inside_the_app_also_after_it_gets_smaller() {
        let rect = Rect::at(700.0, 500.0);
        let drawn = rect.inside(view(600.0, 400.0));
        assert_eq!(
            (drawn.x, drawn.y, drawn.width, drawn.height),
            (220.0, 100.0, 380.0, 300.0)
        );
        let small = rect.inside(view(300.0, 200.0));
        assert_eq!(
            (small.x, small.y, small.width, small.height),
            (0.0, 0.0, 300.0, 200.0)
        );
    }

    #[test]
    fn dragging_moves_and_the_corner_resizes_within_bounds() {
        let rect = Rect::at(100.0, 100.0);
        let moved = rect.dragged(false, -500.0, 20.0, view(1000.0, 800.0));
        assert_eq!((moved.x, moved.y), (0.0, 120.0));
        let small = rect.dragged(true, -900.0, -900.0, view(1000.0, 800.0));
        assert_eq!((small.x, small.width, small.height), (100.0, 220.0, 140.0));
        let large = rect.dragged(true, 5000.0, 5000.0, view(1000.0, 800.0));
        assert_eq!((large.x, large.width, large.height), (100.0, 900.0, 700.0));
    }

    #[test]
    fn opening_what_floats_brings_its_window_forward() {
        let mut panels = Panels::default();
        let rect = panels.floats.cascade();
        let files = panels.floats.add(Tab::Files, rect, None);
        let next = panels.floats.cascade();
        assert_eq!((next.x - rect.x, next.y - rect.y), (24.0, 24.0));
        let file = Tab::File {
            path: "a.rs".into(),
            name: "a.rs".into(),
        };
        panels.floats.add(file, next, None);
        assert!(panels.has_file_tab("a.rs") && panels.shows_file("a.rs"));
        assert!(panels.watched_files().contains("a.rs"));
        panels.open(Tab::Files, false);
        assert_eq!(panels.floats.list.last().map(|float| float.id), Some(files));
        assert!(panels.tabs.is_empty());
        assert!(panels.floats.remove(files).is_some());
        panels.open(Tab::Files, false);
        assert!(panels.tabs == [Tab::Files]);
    }
}
