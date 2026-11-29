use std::time::{Duration, Instant};

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use dsh_ui_prelude::{
    ActiveTheme, Locale,
    components::truncated,
    gpui::{
        AnyElement, App, Bounds, Context, Display, Element, ElementId, EventEmitter, FocusHandle,
        GlobalElementId, InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton,
        MouseDownEvent, Pixels, Point, Position, Render, Style, Window, deferred, div, point,
        prelude::*, px,
    },
    icon,
};

use super::{Action, Execution, Icon, MenuShortcut, Occurrence, Read, Settled, geometry};

type Content<T> = Rc<dyn Fn(&T, &App) -> Option<AnyElement>>;
type Glyph = Rc<dyn Fn(&Icon, &App) -> Option<AnyElement>>;
type Shortcut = Rc<dyn Fn(&str) -> Option<MenuShortcut>>;

#[derive(Clone)]
pub struct Renderers<T> {
    pub content: Content<T>,
    pub icon: Glyph,
    pub shortcut: Shortcut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Path {
    provider: String,
    ids: Vec<String>,
}

type SharedPortalRect = Rc<RefCell<Option<geometry::Rect>>>;
type SharedSubmenuLayout = Rc<Cell<geometry::SubmenuLayout>>;

/// Fixed-position portal that evaluates the contextual menu's browser
/// anchor-position fallback order after measuring its natural card size.
struct ContextualPortal {
    child: AnyElement,
    anchor: Point<Pixels>,
    placed: SharedPortalRect,
}

/// Fixed-position child menu portal. It reuses the parent's measured placement
/// and its own measured natural size to choose the oracle's side-or-page layout.
struct SubmenuPortal {
    child: AnyElement,
    fallback_anchor: Point<Pixels>,
    parent: SharedPortalRect,
    measured: SharedPortalRect,
    row_offset: f32,
    layout: SharedSubmenuLayout,
}

struct ContextualPortalLayout {
    child: LayoutId,
}

impl Element for ContextualPortal {
    type RequestLayoutState = ContextualPortalLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        let layout = window.request_layout(style, [child], cx);
        (layout, ContextualPortalLayout { child })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let child_bounds = window.layout_bounds(layout.child);
        let width = f32::from(child_bounds.size.width);
        let height = f32::from(child_bounds.size.height);
        let viewport = window.viewport_size();
        let placed = geometry::place_contextual_portal(
            geometry::Rect::point(f32::from(self.anchor.x), f32::from(self.anchor.y)),
            width,
            height,
            geometry::Viewport {
                width: f32::from(viewport.width),
                height: f32::from(viewport.height),
            },
        );
        *self.placed.borrow_mut() = Some(geometry::Rect::new(
            placed.left,
            placed.top,
            placed.left + width,
            placed.top + height,
        ));
        let desired = point(px(placed.left), px(placed.top));
        let offset = desired - bounds.origin;
        let offset = point(offset.x.round(), offset.y.round());
        window.with_element_offset(offset, |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

impl IntoElement for ContextualPortal {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SubmenuPortal {
    type RequestLayoutState = ContextualPortalLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        let layout = window.request_layout(style, [child], cx);
        (layout, ContextualPortalLayout { child })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let child_bounds = window.layout_bounds(layout.child);
        let width = f32::from(child_bounds.size.width);
        let height = f32::from(child_bounds.size.height);
        let viewport = window.viewport_size();
        let parent = self.parent.borrow().unwrap_or_else(|| {
            let x = f32::from(self.fallback_anchor.x);
            let y = f32::from(self.fallback_anchor.y);
            geometry::Rect::new(x, y, x + geometry::MIN_WIDTH, y + geometry::ROW_HEIGHT)
        });
        let placed = geometry::place_submenu(
            parent,
            self.row_offset,
            width,
            height,
            geometry::Viewport {
                width: f32::from(viewport.width),
                height: f32::from(viewport.height),
            },
        );
        self.layout.set(placed.layout);
        *self.measured.borrow_mut() = Some(geometry::Rect::new(
            placed.left,
            placed.top,
            placed.left + width,
            placed.top + height,
        ));
        let desired = point(px(placed.left), px(placed.top));
        let offset = desired - bounds.origin;
        let offset = point(offset.x.round(), offset.y.round());
        window.with_element_offset(offset, |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

impl IntoElement for SubmenuPortal {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

fn copy(locale: Locale) -> (&'static str, &'static str) {
    match locale {
        Locale::Zh => ("返回", "操作失败，请重试"),
        Locale::En => ("Back", "Could not complete the action. Try again."),
        Locale::Ja => ("戻る", "操作に失敗しました。再試行してください。"),
        Locale::Es => (
            "Atrás",
            "No se pudo completar la acción. Inténtelo de nuevo.",
        ),
        Locale::Fr => ("Retour", "Impossible de terminer l’action. Réessayez."),
        Locale::De => (
            "Zurück",
            "Die Aktion konnte nicht abgeschlossen werden. Versuchen Sie es erneut.",
        ),
        Locale::Ru => ("Назад", "Не удалось выполнить действие. Повторите попытку."),
        Locale::Pt => (
            "Voltar",
            "Não foi possível concluir a ação. Tente novamente.",
        ),
    }
}

/// Retained dismissal phase (`exiting` in the primitive menu surface).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuExit {
    Dismiss,
    Replace,
}

/// The menu was dismissed without selecting a data action.
pub struct MenuClosed;

pub struct Menu<T, A> {
    occurrence: Option<Occurrence<T, A>>,
    anchor: Point<Pixels>,
    focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    submenu: Option<Path>,
    submenu_keyboard: bool,
    highlight: Option<Path>,
    portal_geometry: SharedPortalRect,
    submenu_geometry: SharedPortalRect,
    submenu_layout: SharedSubmenuLayout,
    locale: Locale,
    renderers: Renderers<T>,
    shown_at: Option<Instant>,
    exiting: Option<(MenuExit, Instant)>,
    reduced_motion: bool,
}

impl<T: 'static, A: 'static> EventEmitter<Execution<A>> for Menu<T, A> {}
impl<T: 'static, A: 'static> EventEmitter<MenuClosed> for Menu<T, A> {}

impl<T: 'static, A: 'static> Menu<T, A> {
    pub fn new(locale: Locale, renderers: Renderers<T>, cx: &mut Context<Self>) -> Self {
        Self {
            occurrence: None,
            anchor: Point::default(),
            focus: cx.focus_handle(),
            return_focus: None,
            submenu: None,
            submenu_keyboard: false,
            highlight: None,
            portal_geometry: Rc::new(RefCell::new(None)),
            submenu_geometry: Rc::new(RefCell::new(None)),
            submenu_layout: Rc::new(Cell::new(geometry::SubmenuLayout::SideRight)),
            locale,
            renderers,
            shown_at: None,
            exiting: None,
            reduced_motion: false,
        }
    }

    pub fn show(
        &mut self,
        occurrence: Occurrence<T, A>,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.occurrence.is_none() && self.return_focus.is_none() {
            self.return_focus = window.focused(cx);
        }
        self.occurrence = Some(occurrence);
        self.anchor = anchor;
        self.submenu = None;
        self.submenu_keyboard = false;
        self.highlight = None;
        *self.portal_geometry.borrow_mut() = None;
        *self.submenu_geometry.borrow_mut() = None;
        self.submenu_layout.set(geometry::SubmenuLayout::SideRight);
        self.highlight = self
            .rows()
            .into_iter()
            .find(|(_, action)| !action.view.disabled)
            .map(|(path, _)| path);
        self.shown_at = Some(Instant::now());
        self.exiting = None;
        window.focus(&self.focus);
        cx.notify();
    }

    pub fn prepare(
        &mut self,
        provider: &str,
        asynchronous: bool,
        cx: &mut Context<Self>,
    ) -> Option<Read> {
        let read = self.occurrence.as_mut()?.prepare(provider, asynchronous)?;
        cx.notify();
        Some(read)
    }

    pub fn settle(
        &mut self,
        read: Read,
        actions: Option<Vec<Action<A>>>,
        cx: &mut Context<Self>,
    ) -> Settled {
        let Some(occurrence) = &mut self.occurrence else {
            return Settled::Stale;
        };
        let result = occurrence.settle(read, actions);
        if result == Settled::Published && self.highlight.is_none() && self.submenu.is_none() {
            self.highlight = self
                .rows()
                .into_iter()
                .find(|(_, action)| !action.view.disabled)
                .map(|(path, _)| path);
        }
        if result != Settled::Stale {
            cx.notify();
        }
        result
    }

    fn dismiss_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was_open = self.occurrence.take().is_some();
        self.submenu = None;
        self.submenu_keyboard = false;
        *self.submenu_geometry.borrow_mut() = None;
        self.highlight = None;
        self.shown_at = None;
        self.exiting = None;
        if let Some(focus) = self.return_focus.take() {
            window.focus(&focus);
        }
        cx.notify();
        was_open
    }

    /// Close without selection and report that owner-controlled state must close too.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismiss_view(window, cx) {
            cx.emit(MenuClosed);
        }
    }

    /// Preserve focus captured when asynchronous preparation began.
    pub fn set_return_focus(&mut self, focus: Option<FocusHandle>) {
        self.return_focus = focus;
    }

    /// Update locale copy and owner-provided row/content renderers.
    pub fn configure(&mut self, locale: Locale, renderers: Renderers<T>, cx: &mut Context<Self>) {
        self.locale = locale;
        self.renderers = renderers;
        cx.notify();
    }

    /// Replace rows in the embedded occurrence after a reactive resolution update.
    pub fn replace_embedded_actions(&mut self, actions: Vec<Action<A>>, cx: &mut Context<Self>) {
        if let Some(occurrence) = &mut self.occurrence {
            occurrence.replace_embedded_actions(actions);
            cx.notify();
        }
    }

    /// Retain this occurrence in its short dismissal/replacement phase.
    pub fn set_exiting(&mut self, exit: Option<MenuExit>, cx: &mut Context<Self>) {
        let current = self.exiting.map(|(phase, _)| phase);
        if current == exit {
            return;
        }
        self.exiting = exit.map(|phase| (phase, Instant::now()));
        cx.notify();
    }

    /// Match reduced-motion platform behavior for menu surface fades.
    pub fn set_reduced_motion(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced_motion = reduced;
        cx.notify();
    }

    fn rows(&self) -> Vec<(Path, &Action<A>)> {
        let Some(occurrence) = &self.occurrence else {
            return Vec::new();
        };
        let mut rows: Vec<_> = occurrence
            .actions()
            .flat_map(|(provider, actions)| {
                actions.iter().map(move |action| {
                    (
                        Path {
                            provider: provider.to_owned(),
                            ids: vec![action.view.id.clone()],
                        },
                        action,
                    )
                })
            })
            .collect();
        rows.sort_by_key(|(_, action)| action.view.after_content);
        rows
    }

    fn submenu_rows(&self) -> Vec<(Path, &Action<A>)> {
        let Some(path) = &self.submenu else {
            return Vec::new();
        };
        let Some(children) = self
            .action(path)
            .filter(|action| !action.view.disabled)
            .and_then(|action| action.children.as_deref())
        else {
            return Vec::new();
        };
        children
            .iter()
            .map(|action| {
                let mut path = path.clone();
                path.ids.push(action.view.id.clone());
                (path, action)
            })
            .collect()
    }

    fn keyboard_rows(&self) -> Vec<(Path, &Action<A>)> {
        if self.submenu_keyboard && self.submenu.is_some() {
            self.submenu_rows()
        } else {
            self.rows()
        }
    }

    fn row_offset(&self, parent: &Path) -> f32 {
        let mut offset = geometry::CARD_PADDING;
        for (path, action) in self.rows() {
            if path == *parent {
                return offset;
            }
            if action.view.separator_before {
                offset += geometry::SEPARATOR_MARGIN_Y * 2.0 + geometry::SEPARATOR_HEIGHT;
            }
            offset += geometry::ROW_HEIGHT;
        }
        geometry::CARD_PADDING
    }

    fn action(&self, path: &Path) -> Option<&Action<A>> {
        let (_, mut actions) = self
            .occurrence
            .as_ref()?
            .actions()
            .find(|(provider, _)| *provider == path.provider)?;
        let (leaf, parents) = path.ids.split_last()?;
        for id in parents {
            actions = actions
                .iter()
                .find(|action| action.view.id == *id && !action.view.disabled)?
                .children
                .as_deref()?;
        }
        actions.iter().find(|action| action.view.id == *leaf)
    }

    fn invoke(
        &mut self,
        path: Path,
        submenu_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(action) = self.action(&path).filter(|action| !action.view.disabled) else {
            return;
        };
        if action.children.is_some() {
            self.submenu = Some(path);
            self.submenu_keyboard = true;
            self.highlight = self
                .submenu_rows()
                .into_iter()
                .find(|(_, action)| !action.view.disabled)
                .map(|(path, _)| path);
            cx.notify();
        } else if !submenu_only {
            let ids: Vec<_> = path.ids.iter().map(String::as_str).collect();
            if let Some(mut execution) = self
                .occurrence
                .as_mut()
                .and_then(|occurrence| occurrence.select(&path.provider, &ids))
            {
                self.dismiss_view(window, cx);
                if execution.failure_label.is_none() {
                    execution.failure_label = Some(copy(self.locale).1.into());
                }
                cx.emit(execution);
            }
        }
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.submenu.take() else {
            return;
        };
        self.submenu_keyboard = false;
        *self.submenu_geometry.borrow_mut() = None;
        self.highlight = Some(path);
        cx.notify();
    }

    fn preview_submenu(&mut self, path: Path, cx: &mut Context<Self>) {
        if self.submenu.as_ref() == Some(&path) {
            return;
        }
        self.submenu = Some(path);
        self.submenu_keyboard = false;
        cx.notify();
    }

    fn collapse_submenu(&mut self, cx: &mut Context<Self>) {
        if self.submenu.take().is_some() {
            self.submenu_keyboard = false;
            *self.submenu_geometry.borrow_mut() = None;
            cx.notify();
        }
    }

    fn submenu_visible(&self) -> bool {
        self.submenu.is_some()
            && (self.submenu_layout.get() != geometry::SubmenuLayout::Page || self.submenu_keyboard)
    }

    fn focus_highlighted_submenu(&mut self, cx: &mut Context<Self>) {
        if self.submenu_keyboard {
            return;
        }
        let has_children = self
            .highlight
            .as_ref()
            .and_then(|path| self.action(path))
            .is_some_and(|action| !action.view.disabled && action.children.is_some());
        if has_children {
            if let Some(path) = self.highlight.clone() {
                self.preview_submenu(path, cx);
            }
        } else {
            self.collapse_submenu(cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.control
            || event.keystroke.modifiers.alt
            || event.keystroke.modifiers.platform
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.submenu_visible() {
                    self.back(cx);
                } else {
                    self.close(window, cx);
                }
            }
            "tab" if event.keystroke.modifiers.shift => self.close(window, cx),
            "tab" => {
                if let Some(path) = self.highlight.clone() {
                    self.invoke(path, false, window, cx);
                } else {
                    self.highlight = self
                        .keyboard_rows()
                        .into_iter()
                        .find(|(_, action)| !action.view.disabled)
                        .map(|(path, _)| path);
                    cx.notify();
                }
            }
            "left" if self.submenu_visible() => self.back(cx),
            "up" | "down" | "home" | "end" => {
                let rows: Vec<_> = self
                    .keyboard_rows()
                    .into_iter()
                    .filter(|(_, action)| !action.view.disabled)
                    .map(|(path, _)| path)
                    .collect();
                if rows.is_empty() {
                    return;
                }
                let current = rows
                    .iter()
                    .position(|path| Some(path) == self.highlight.as_ref());
                let len = rows.len();
                let next = match event.keystroke.key.as_str() {
                    "home" => 0,
                    "end" => len - 1,
                    "up" => current.map_or(len - 1, |index| (index + len - 1) % len),
                    _ => current.map_or(0, |index| (index + 1) % len),
                };
                self.highlight = Some(rows[next].clone());
                self.focus_highlighted_submenu(cx);
                cx.notify();
            }
            "enter" | "space" | "right" if !event.is_held => {
                if let Some(path) = self.highlight.clone() {
                    self.invoke(path, event.keystroke.key == "right", window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

fn cubic_progress(progress: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let sample = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let t = (low + high) / 2.0;
        if sample(t, x1, x2) < progress {
            low = t;
        } else {
            high = t;
        }
    }
    sample((low + high) / 2.0, y1, y2)
}

impl<T: 'static, A: 'static> Render for Menu<T, A> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(occurrence) = &self.occurrence else {
            return div();
        };
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l1);
        let rows = self.rows();
        let nested = self
            .submenu
            .as_ref()
            .and_then(|path| self.action(path))
            .is_some_and(|action| !action.view.disabled && action.children.is_some());
        let content = (self.renderers.content)(occurrence.target(), cx);
        let footer = rows
            .iter()
            .position(|(_, action)| action.view.after_content)
            .unwrap_or(rows.len());
        let submenu_rows = self.submenu_rows();
        let mut submenu_reserve_icon = vec![false; submenu_rows.len()];
        let mut submenu_group_start = 0usize;
        for index in 0..=submenu_rows.len() {
            let boundary =
                index == submenu_rows.len() || submenu_rows[index].1.view.separator_before;
            if boundary {
                if submenu_rows[submenu_group_start..index]
                    .iter()
                    .any(|(_, action)| action.view.icon.is_some())
                {
                    submenu_reserve_icon[submenu_group_start..index].fill(true);
                }
                submenu_group_start = index;
            }
        }
        let mut reserve_icon = vec![false; rows.len()];
        let mut group_start = 0usize;
        for index in 0..=rows.len() {
            let boundary = index == rows.len() || rows[index].1.view.separator_before;
            if boundary {
                if rows[group_start..index]
                    .iter()
                    .any(|(_, action)| action.view.icon.is_some())
                {
                    reserve_icon[group_start..index].fill(true);
                }
                group_start = index;
            }
        }
        let render_row = |(prefix, index, (path, action), reserve_icon, in_submenu): (
            &'static str,
            usize,
            &(Path, &Action<A>),
            bool,
            bool,
        )| {
            let view = &action.view;
            let click = path.clone();
            let row = div()
                .id((prefix, index))
                .flex()
                .items_center()
                .gap(px(geometry::ITEM_GAP))
                .min_h(px(geometry::ROW_HEIGHT))
                .px(px(geometry::ITEM_PADDING_X))
                .rounded(px(geometry::ROW_RADIUS))
                .text_size(px(geometry::FONT_SIZE))
                .line_height(px(geometry::LINE_HEIGHT))
                .text_color(if view.danger {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_primary
                })
                .when(view.icon.is_some() || reserve_icon, |row| {
                    row.child(
                        div()
                            .w(px(geometry::ICON_SIZE))
                            .h(px(geometry::ICON_SIZE))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(if view.danger {
                                p.alias_state_error_primary
                            } else {
                                p.alias_menu_icon
                            })
                            .children(
                                view.icon
                                    .as_ref()
                                    .and_then(|icon| (self.renderers.icon)(icon, cx)),
                            ),
                    )
                })
                .child(truncated(view.label.clone()).flex_1())
                .children(
                    view.command_id
                        .as_deref()
                        .and_then(|id| (self.renderers.shortcut)(id))
                        .map(|shortcut| {
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(geometry::SHORTCUT_GAP))
                                .whitespace_nowrap()
                                .text_size(px(geometry::SHORTCUT_FONT_SIZE))
                                .line_height(px(geometry::SHORTCUT_LINE_HEIGHT))
                                .text_color(p.alias_label_caption)
                                .children(
                                    shortcut
                                        .keys
                                        .iter()
                                        .map(|key| div().flex_none().child(key.clone())),
                                )
                        }),
                )
                .when(action.children.is_some(), |row| {
                    row.child(icon("chevron-right-outline").size(geometry::ICON_SIZE))
                });
            let hover_path = path.clone();
            let has_children = action.children.is_some();
            let row = if view.disabled {
                row.opacity(0.4).cursor_not_allowed()
            } else {
                row.cursor_pointer()
                    .when(Some(path) == self.highlight.as_ref(), |row| {
                        row.bg(p.alias_interactive_bg_hover)
                    })
                    .hover(move |style| {
                        style.bg(if view.danger {
                            p.alias_interactive_bg_hover_danger
                        } else {
                            p.alias_interactive_bg_hover
                        })
                    })
                    .active(move |style| style.bg(p.alias_interactive_bg_active))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if !*over {
                            return;
                        }
                        if has_children && !in_submenu {
                            this.preview_submenu(hover_path.clone(), cx);
                        } else if !in_submenu {
                            this.collapse_submenu(cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.invoke(click.clone(), false, window, cx)
                    }))
            };
            div()
                .when(view.separator_before, |row| {
                    row.child(
                        div()
                            .mx(px(geometry::SEPARATOR_MARGIN_X))
                            .my(px(geometry::SEPARATOR_MARGIN_Y))
                            .h(px(geometry::SEPARATOR_HEIGHT))
                            .bg(p.alias_border_l2),
                    )
                })
                .child(row)
        };
        if rows.is_empty() && content.is_none() {
            return div();
        }
        let opacity = if self.reduced_motion {
            if self.exiting.is_some() { 0.0 } else { 1.0 }
        } else if let Some((exit, started)) = self.exiting {
            let duration = Duration::from_millis(match exit {
                MenuExit::Dismiss => super::store::MENU_TRANSITION_DISMISS_MS,
                MenuExit::Replace => super::store::MENU_TRANSITION_REPLACE_MS,
            });
            let elapsed = started.elapsed();
            if elapsed >= duration {
                0.0
            } else {
                window.request_animation_frame();
                1.0 - cubic_progress(
                    elapsed.as_secs_f32() / duration.as_secs_f32(),
                    0.42,
                    0.0,
                    1.0,
                    1.0,
                )
            }
        } else if let Some(started) = self.shown_at {
            let duration = Duration::from_millis(super::store::MENU_TRANSITION_ENTER_MS);
            let elapsed = started.elapsed();
            if elapsed >= duration {
                1.0
            } else {
                window.request_animation_frame();
                cubic_progress(
                    elapsed.as_secs_f32() / duration.as_secs_f32(),
                    0.0,
                    0.0,
                    0.58,
                    1.0,
                )
            }
        } else {
            1.0
        };
        let viewport = window.viewport_size();
        let viewport_width = f32::from(viewport.width);
        let viewport_height = f32::from(viewport.height);
        let (min_width, max_width) = geometry::width_bounds(viewport_width);
        let panel = div()
            .id("context-menu")
            .track_focus(&self.focus)
            .min_w(px(min_width))
            .max_w(px(max_width))
            .max_h(px(geometry::context_max_height(viewport_height)))
            .flex_col()
            .p(px(geometry::CARD_PADDING))
            .rounded(px(geometry::SURFACE_RADIUS))
            .bg(p.specific_menu)
            .shadow(shadow.clone())
            .opacity(
                if self.submenu_layout.get() == geometry::SubmenuLayout::Page
                    && self.submenu_keyboard
                {
                    0.0
                } else {
                    opacity
                },
            )
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                let inside_submenu = this.submenu_geometry.borrow().is_some_and(|rect| {
                    let x = f32::from(event.position.x);
                    let y = f32::from(event.position.y);
                    x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
                });
                if event.button != MouseButton::Right && !inside_submenu {
                    this.close(window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close(window, cx);
                }),
            )
            .child(
                div()
                    .id("context-menu-scroll")
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows.iter().enumerate().take(footer).map(|entry| {
                        render_row((
                            "context-action",
                            entry.0,
                            entry.1,
                            reserve_icon[entry.0],
                            false,
                        ))
                    }))
                    .children(content),
            )
            .when(footer < rows.len(), |panel| {
                let first_footer_is_separator = rows
                    .get(footer)
                    .is_some_and(|(_, action)| action.view.separator_before);
                panel.child(
                    div()
                        .flex_none()
                        .flex_col()
                        .when(!first_footer_is_separator, |footer_rows| {
                            footer_rows
                                .mt(px(geometry::SEPARATOR_MARGIN_Y))
                                .pt(px(geometry::SEPARATOR_MARGIN_Y))
                                .border_t(px(geometry::SEPARATOR_HEIGHT))
                                .border_color(p.alias_border_l2)
                        })
                        .children(rows.iter().enumerate().skip(footer).map(|entry| {
                            render_row((
                                "context-action",
                                entry.0,
                                entry.1,
                                reserve_icon[entry.0],
                                false,
                            ))
                        })),
                )
            });
        let parent_portal = deferred(ContextualPortal {
            child: panel.into_any_element(),
            anchor: self.anchor,
            placed: self.portal_geometry.clone(),
        });
        let mut root = div().child(parent_portal);
        if nested && !submenu_rows.is_empty() && self.submenu_visible() {
            let row_offset = self
                .submenu
                .as_ref()
                .map(|path| self.row_offset(path))
                .unwrap_or(geometry::CARD_PADDING);
            let mut child = div()
                .id("context-submenu")
                .min_w(px(geometry::SUBMENU_MIN_WIDTH
                    .min(viewport_width - 24.0)
                    .max(0.0)))
                .max_w(px(geometry::MAX_WIDTH.min(viewport_width - 24.0).max(0.0)))
                .max_h(px(geometry::context_max_height(viewport_height)))
                .flex_col()
                .p(px(geometry::CARD_PADDING))
                .rounded(px(geometry::SURFACE_RADIUS))
                .bg(p.specific_menu)
                .shadow(shadow)
                .opacity(opacity);
            if self.submenu_layout.get() == geometry::SubmenuLayout::Page {
                child = child
                    .child(
                        div()
                            .id("context-menu-back")
                            .flex()
                            .gap(px(geometry::ITEM_GAP))
                            .items_center()
                            .min_h(px(geometry::ROW_HEIGHT))
                            .px(px(geometry::ITEM_PADDING_X))
                            .rounded(px(geometry::ROW_RADIUS))
                            .text_size(px(geometry::FONT_SIZE))
                            .line_height(px(geometry::LINE_HEIGHT))
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .active(move |style| style.bg(p.alias_interactive_bg_active))
                            .child(icon("chevron-left-outline").size(geometry::ICON_SIZE))
                            .child(copy(self.locale).0)
                            .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                    )
                    .child(
                        div()
                            .mx(px(geometry::SEPARATOR_MARGIN_X))
                            .my(px(geometry::SEPARATOR_MARGIN_Y))
                            .h(px(geometry::SEPARATOR_HEIGHT))
                            .bg(p.alias_border_l2),
                    );
            }
            child = child.child(
                div()
                    .id("context-submenu-scroll")
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(submenu_rows.iter().enumerate().map(|entry| {
                        render_row((
                            "context-submenu-action",
                            entry.0,
                            entry.1,
                            submenu_reserve_icon[entry.0],
                            true,
                        ))
                    })),
            );
            root = root.child(deferred(SubmenuPortal {
                child: child.into_any_element(),
                fallback_anchor: self.anchor,
                parent: self.portal_geometry.clone(),
                measured: self.submenu_geometry.clone(),
                row_offset,
                layout: self.submenu_layout.clone(),
            }));
        }
        root
    }
}
