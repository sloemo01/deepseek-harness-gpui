//! Native sidebar rows, workspace choices, and keyboard traversal.
//!
//! Callers project the visible rows from their session/workspace state and
//! subscribe to `NavigationEvent`. Focus is local to the list.

use std::cell::Cell;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, EventEmitter, FocusHandle, Instant,
    KeyDownEvent, PathBuilder, Render, ScrollHandle, SharedString, Stateful, Transformation,
    Visibility, Window, canvas, div, live, point, prelude::*, px, radians, relative, svg,
};

use dsh_client_ui_core::layout::metrics::motion::ease_in_out;

use crate::components::{marquee_label, scroll_area_rows, tooltip_entrance, truncated};
use crate::hint::{Side, hint};
use crate::icons::{IconWeight, icon_asset_path};
use crate::metrics::{radius, sidebar};
use crate::scrollbar::Scrollbar;
use crate::{ActiveTheme, Elevation, FocusRing, InputModality, icon};

mod glide;
mod reorder;

pub use reorder::DraggedRow;

/// The sidebar in light: close to white, with enough blue to stand out from the
/// white page beside it.
const LIGHT_SIDEBAR: u32 = 0xf7f9fd;

/// The sidebar's own colour, where nothing shows through it.
pub fn sidebar_tint(cx: &App) -> gpui::Rgba {
    sidebar_tint_in(cx.theme().appearance, &cx.theme().palette)
}

/// [`sidebar_tint`] in another look than the one on screen.
pub fn sidebar_tint_in(appearance: crate::Appearance, palette: &crate::Palette) -> gpui::Rgba {
    if appearance.is_dark() { palette.specific_sidebar_fill } else { gpui::rgb(LIGHT_SIDEBAR) }
}

const ROW_GAP: f32 = 2.0;
/// Gap between the tree's scrollbar and the sidebar edge.
const SCROLLBAR_INSET: f32 = 2.0;
pub(crate) const WORKSPACE_CHOICE_HEIGHT: f32 = 34.0;
pub(crate) const VISIBLE_WORKSPACE_CHOICES: usize = 6;
/// How far a nested workspace and its sessions sit in from their parent.
const TREE_INDENT: f32 = 12.0;
const SLOT_WIDTH: f32 = 16.0;
const SLOT_HEIGHT: f32 = 20.0;
/// Width of a row's button under a finger. It is as tall as the row.
const FINGER_BUTTON: f32 = 40.0;
/// Pointer dwell before a row's hover card opens.
/// Oracle `HoverCard openDelayMs={800}` on workspace and session rows.
const HOVER_CARD_DELAY: Duration = Duration::from_millis(800);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NavigationId {
    Workspace(SharedString),
    Session(SharedString),
    Overflow(SharedString),
}

/// Action requested by a row. The caller applies it and publishes a fresh row
/// snapshot, allowing failed or pending backend operations to leave selection intact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationEvent {
    SetExpanded {
        workspace: SharedString,
        expanded: bool,
    },
    /// The row under a workspace's sessions that shows more or fewer of them.
    ToggleOverflow(SharedString),
    SwitchWorkspace(SharedString),
    OpenSession(SharedString),
    ArchivedSessionRequested(SharedString),
    Dismiss,
    /// Row `…` button; `position` is the click point in window coordinates.
    SessionMenu {
        session: SharedString,
        position: gpui::Point<gpui::Pixels>,
    },
    /// Row archive button; on an archived row it requests unarchiving.
    ArchiveSession(SharedString),
    /// Row pin button; `pinned` is the requested state.
    SetPinned {
        session: SharedString,
        pinned: bool,
    },
    /// Workspace group `…` button; `position` is the click point.
    WorkspaceMenu {
        workspace: SharedString,
        position: gpui::Point<gpui::Pixels>,
    },
    /// Workspace group New session button.
    NewSessionIn(SharedString),
    /// Double click on a session's title.
    RenameSession(SharedString),
    /// A session was dragged next to `target`, another session of its group.
    /// `workspace` is `None` in a list without groups.
    MoveSession {
        workspace: Option<SharedString>,
        session: SharedString,
        target: SharedString,
        after: bool,
    },
    /// A workspace was dragged next to `target`, which has the same parent.
    MoveWorkspace {
        workspace: SharedString,
        target: SharedString,
        after: bool,
    },
}

/// Localized labels for the hover actions of session rows, enabled with
/// [`NavigationList::set_row_actions`].
#[derive(Clone, Debug)]
pub struct RowActionLabels {
    /// Keycaps of the New Session shortcut, shown in the workspace button's tooltip.
    pub new_session_keys: fn() -> Vec<String>,
    pub menu: SharedString,
    pub archive: SharedString,
    pub unarchive: SharedString,
    pub pin: SharedString,
    pub unpin: SharedString,
    pub new_session: SharedString,
}

/// Detail lines of a session row's hover card.
#[derive(Clone, Debug, Default)]
pub struct SessionCard {
    pub path: Option<SharedString>,
    pub age: Option<SharedString>,
    pub status: Option<SharedString>,
    /// Colors the dot before `status`.
    pub activity: SessionActivity,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionActivity {
    #[default]
    Idle,
    Running,
    Waiting,
    Unread,
    Failed,
}

/// Passive contributions to the resting strip and the delayed hover card.
/// Row activation and the hover action strip remain owned by navigation.
pub trait SessionDecoration: std::fmt::Debug {
    fn trailing(&self, cx: &App) -> AnyElement;
    fn hover(&self, cx: &App) -> AnyElement;
}

#[derive(Clone, Debug, Default)]
pub struct SessionRow {
    pub decoration: Option<Rc<dyn SessionDecoration>>,
    pub selected: bool,
    pub archived: bool,
    pub pinned: bool,
    pub blank: bool,
    pub activity: SessionActivity,
    /// Localized compact interaction label or relative time.
    pub trailing: Option<SharedString>,
    /// Hover card details; rows without one keep the plain title tooltip.
    pub card: Option<SessionCard>,
    /// In selection mode, whether the row is checked. A checkbox replaces the
    /// activity marker, hover actions, renaming and dragging, and activating
    /// the row still emits its open event for the owner to toggle.
    pub checked: Option<bool>,
}

#[derive(Clone, Debug)]
pub enum NavigationRow {
    WorkspaceGroup {
        id: SharedString,
        title: SharedString,
        depth: usize,
        expanded: bool,
        contains_current: bool,
        /// Hover card details (path, creation time).
        card: Option<SessionCard>,
    },
    WorkspaceChoice {
        id: SharedString,
        title: SharedString,
        /// Optional distinguishing path suffix for duplicate titles.
        detail: Option<SharedString>,
        /// Full folder path for the tooltip.
        path: Option<SharedString>,
        selected: bool,
    },
    Session {
        id: SharedString,
        title: SharedString,
        depth: usize,
        row: SessionRow,
    },
    /// Shows more or fewer sessions of the workspace `id`.
    Overflow {
        id: SharedString,
        title: SharedString,
        depth: usize,
    },
}

impl NavigationRow {
    fn id(&self) -> NavigationId {
        match self {
            Self::WorkspaceGroup { id, .. } | Self::WorkspaceChoice { id, .. } => {
                NavigationId::Workspace(id.clone())
            }
            Self::Session { id, .. } => NavigationId::Session(id.clone()),
            Self::Overflow { id, .. } => NavigationId::Overflow(id.clone()),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Self::WorkspaceGroup { depth, .. }
            | Self::Session { depth, .. }
            | Self::Overflow { depth, .. } => *depth,
            Self::WorkspaceChoice { .. } => 0,
        }
    }

    /// Levels of workspace nesting; sessions line up with their workspace.
    fn indent(&self) -> usize {
        match self {
            Self::Session { depth, .. } => depth.saturating_sub(1),
            _ => self.depth(),
        }
    }

    fn selected(&self) -> bool {
        match self {
            Self::WorkspaceGroup { .. } | Self::Overflow { .. } => false,
            Self::WorkspaceChoice { selected, .. } => *selected,
            Self::Session { row, .. } => row.selected,
        }
    }

    fn activation(&self) -> NavigationEvent {
        match self {
            Self::WorkspaceGroup { id, expanded, .. } => NavigationEvent::SetExpanded {
                workspace: id.clone(),
                expanded: !expanded,
            },
            Self::WorkspaceChoice { id, .. } => NavigationEvent::SwitchWorkspace(id.clone()),
            Self::Session { id, row, .. } if row.archived => {
                NavigationEvent::ArchivedSessionRequested(id.clone())
            }
            Self::Session { id, .. } => NavigationEvent::OpenSession(id.clone()),
            Self::Overflow { id, .. } => NavigationEvent::ToggleOverflow(id.clone()),
        }
    }

    fn tooltip(&self) -> (SharedString, Option<SharedString>) {
        match self {
            Self::WorkspaceGroup { title, .. }
            | Self::Session { title, .. }
            | Self::Overflow { title, .. } => (title.clone(), None),
            Self::WorkspaceChoice { title, path, .. } => (title.clone(), path.clone()),
        }
    }
}

/// The event that opens a row's menu at `position`.
fn menu_event(id: &NavigationId, position: gpui::Point<gpui::Pixels>) -> Option<NavigationEvent> {
    match id.clone() {
        NavigationId::Session(session) => Some(NavigationEvent::SessionMenu { session, position }),
        NavigationId::Workspace(workspace) => {
            Some(NavigationEvent::WorkspaceMenu { workspace, position })
        }
        NavigationId::Overflow(_) => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationMode {
    #[default]
    Tree,
    WorkspacePicker,
}

impl NavigationMode {
    fn row_height(self) -> f32 {
        match self {
            Self::Tree => crate::touch::row(32.0),
            Self::WorkspacePicker => crate::touch::row(WORKSPACE_CHOICE_HEIGHT),
        }
    }
}

/// A sidebar tree or the scrollable choices inside a workspace picker. Row
/// identities must be unique in each list. Tree rows are laid out in preorder,
/// with only expanded groups' children included.
pub struct NavigationList {
    spinner_clock: Option<fn() -> Option<f64>>,
    reduced_motion: fn() -> bool,
    rows: Vec<NavigationRow>,
    mode: NavigationMode,
    handles: HashMap<NavigationId, FocusHandle>,
    scroll: ScrollHandle,
    scrollbar: Scrollbar,
    row_actions: Option<RowActionLabels>,
    /// Row under the pointer; only it renders hover actions.
    hovered: Option<NavigationId>,
    marquee_hover: Option<(NavigationId, Instant)>,
    marquee_hold: Option<(NavigationId, Instant)>,
    /// Row whose hover card is showing beside the list after the dwell delay.
    card_shown: Option<NavigationId>,
    card_timer: Option<gpui::Task<()>>,
    /// Rows without hover cards or tooltips (the oracle session list has none).
    plain_rows: bool,
    reorder: Option<reorder::Reorder>,
    glide: Option<glide::Glide>,
    /// The list was pressed or took a key; rows move only after that.
    armed: bool,
    settle: bool,
}

impl EventEmitter<NavigationEvent> for NavigationList {}

impl NavigationList {
    pub fn new(mode: NavigationMode, rows: Vec<NavigationRow>, cx: &mut Context<Self>) -> Self {
        let mut list = Self {
            spinner_clock: None,
            reduced_motion: || false,
            rows,
            mode,
            handles: HashMap::new(),
            scroll: ScrollHandle::new(),
            scrollbar: Scrollbar::default(),
            row_actions: None,
            hovered: None,
            marquee_hover: None,
            marquee_hold: None,
            card_shown: None,
            card_timer: None,
            plain_rows: false,
            reorder: None,
            glide: None,
            armed: false,
            settle: false,
        };
        list.reconcile_handles(cx);
        list
    }

    /// Drop hover cards and tooltips from rows and their action buttons,
    /// e.g. while a row menu is open (oracle `HoverCard disabled={menuOpen}`).
    pub fn set_spinner_clock(&mut self, clock: fn() -> Option<f64>) {
        self.spinner_clock = Some(clock);
    }

    pub fn set_reduced_motion(&mut self, preference: fn() -> bool) {
        self.reduced_motion = preference;
    }

    /// Keep a row looking hovered while its menu is open.
    pub fn hold_row(&mut self, next: Option<NavigationId>, cx: &mut Context<Self>) {
        if next.as_ref() == self.marquee_hold.as_ref().map(|(id, _)| id) {
            return;
        }
        self.marquee_hold = next.map(|id| {
            let start = self
                .marquee_hover
                .as_ref()
                .filter(|(row, _)| row == &id)
                .map_or_else(Instant::now, |(_, start)| *start);
            (id, start)
        });
        cx.notify();
    }

    /// Whether a row looks hovered without the pointer: its menu is open or it
    /// is being dragged.
    fn held(&self, id: &NavigationId) -> bool {
        self.marquee_hold.as_ref().is_some_and(|(row, _)| row == id)
            || self
                .reorder
                .as_ref()
                .is_some_and(|drag| drag.source() == id)
    }

    pub fn set_plain_rows(&mut self, plain: bool, cx: &mut Context<Self>) {
        if self.plain_rows == plain {
            return;
        }
        self.plain_rows = plain;
        if plain {
            self.card_shown = None;
            self.card_timer = None;
        }
        cx.notify();
    }

    /// Show `…`, archive and pin buttons on hovered session rows. They emit
    /// [`NavigationEvent::SessionMenu`], [`NavigationEvent::ArchiveSession`]
    /// and [`NavigationEvent::SetPinned`].
    pub fn set_row_actions(&mut self, labels: Option<RowActionLabels>, cx: &mut Context<Self>) {
        self.row_actions = labels;
        cx.notify();
    }

    /// Publish the visible order. Preserve focus by identity and return to the
    /// nearest visible ancestor when a focused descendant is folded away.
    pub fn replace_rows(
        &mut self,
        rows: Vec<NavigationRow>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused_index = self
            .rows
            .iter()
            .position(|row| self.handles[&row.id()].is_focused(window));
        let restore = focused_index.and_then(|index| replacement_focus(&self.rows, &rows, index));
        let moving = self.armed
            && self.mode == NavigationMode::Tree
            && self.reorder.is_none()
            && !(self.reduced_motion)();
        if std::mem::take(&mut self.settle) || !moving {
            self.glide = None;
        } else if let Some(glide) = glide::Glide::between(&self.rows, &rows, self.glide.as_ref()) {
            self.glide = Some(glide);
        }
        self.rows = rows;
        self.reconcile_handles(cx);
        if let Some(index) = restore {
            self.focus_row(index, window);
        }
        cx.notify();
    }

    /// Focus the selected row or the first available choice when opening a picker.
    pub fn focus_current(&self, window: &mut Window) -> bool {
        let index = self
            .rows
            .iter()
            .position(NavigationRow::selected)
            .unwrap_or(0);
        self.focus_row(index, window)
    }

    /// Reveal an already-projected row without moving keyboard focus.
    pub fn reveal(&self, id: &NavigationId, window: &mut Window) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.scroll.scroll_to_item(index);
        window.refresh();
        true
    }

    fn index_of(&self, id: &NavigationId) -> Option<usize> {
        self.rows.iter().position(|row| &row.id() == id)
    }

    fn reconcile_handles(&mut self, cx: &mut Context<Self>) {
        let mut previous = std::mem::take(&mut self.handles);
        for row in &self.rows {
            let id = row.id();
            let focus = previous
                .remove(&id)
                .unwrap_or_else(|| cx.focus_handle().tab_stop(true));
            self.handles.insert(id, focus);
        }
    }

    fn focus_row(&self, index: usize, window: &mut Window) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        self.scroll.scroll_to_item(index);
        self.handles[&row.id()].focus(window);
        window.refresh();
        true
    }

    fn on_key(
        &mut self,
        id: &NavigationId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(index) = self.index_of(id) else {
            return;
        };
        match keyboard_command(&self.rows, index, self.mode, &event.keystroke.key) {
            Some(KeyboardCommand::Focus(index)) => {
                InputModality::set(cx, InputModality::Keyboard);
                self.focus_row(index, window);
            }
            Some(KeyboardCommand::Emit(action)) => {
                if !event.is_held {
                    cx.emit(action);
                }
            }
            None => return,
        }
        cx.stop_propagation();
    }
}

impl Render for NavigationList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.glide.as_ref().is_some_and(glide::Glide::finished) {
            self.glide = None;
        }
        let exiting = self.exiting_rows(window, cx);
        // With row actions, cards open beside the list at the row instead of
        // following the pointer.
        let hover_cards = self.row_actions.is_some();
        let finger = crate::touch::is();
        let plain_rows = self.plain_rows || finger;
        let reduced_motion = self.reduced_motion;
        let rows = self.rows.iter().enumerate().map(|(position, row)| {
            let blank_row = matches!(row, NavigationRow::Session { row, .. } if row.blank);
            let id = row.id();
            let focus = self.handles[&id].clone();
            let (title, path) = row.tooltip();
            let card = match row {
                NavigationRow::Session { row, .. } => row.card.clone(),
                NavigationRow::WorkspaceGroup { card, .. } => card.clone(),
                NavigationRow::WorkspaceChoice { .. } | NavigationRow::Overflow { .. } => None,
            };
            let overflow = matches!(row, NavigationRow::Overflow { .. });
            // Sessions outside every workspace have no workspace to act on.
            let ungrouped =
                matches!(row, NavigationRow::WorkspaceGroup { id, .. } if id.is_empty());
            let focused = matches!(row, NavigationRow::Session { .. })
                && InputModality::current(cx) == InputModality::Keyboard
                && focus.is_focused(window);
            let actions = self.row_actions_element(row, focused, cx);
            let hover_id = match row {
                NavigationRow::Session { .. }
                | NavigationRow::WorkspaceGroup { .. }
                | NavigationRow::Overflow { .. }
                    if self.row_actions.is_some() =>
                {
                    Some(row.id())
                }
                _ => None,
            };
            let marquee = self
                .marquee_hold
                .as_ref()
                .into_iter()
                .chain(self.marquee_hover.as_ref())
                .find(|(target, _)| target == &id)
                .map(|(_, started)| (*started, reduced_motion()));
            let element = row_element(
                row,
                self.mode,
                actions,
                self.spinner_clock,
                marquee,
                reduced_motion(),
                cx,
            )
            .track_focus(&focus)
            .when(self.held(&id), |element| {
                element.bg(cx.theme().palette.alias_interactive_bg_hover)
            })
            .when(overflow && self.hovered.as_ref() == Some(&id), |element| {
                element.text_color(cx.theme().palette.alias_label_secondary)
            });
            // Oracle: a top-level workspace section starts 4px below the row
            // above it; the 2px list gap supplies the rest.
            let section_start = self.mode == NavigationMode::Tree
                && position > 0
                && matches!(row, NavigationRow::WorkspaceGroup { depth: 0, .. });
            let element = element.when(section_start, |element| element.mt(px(2.0)));
            let element = match self.mode {
                NavigationMode::Tree => element.focus_ring_inset(cx),
                NavigationMode::WorkspacePicker => {
                    let hover = cx.theme().palette.alias_interactive_bg_hover;
                    element.focus(move |style| style.bg(hover))
                }
            };
            let element = match &self.glide {
                Some(glide) => {
                    let (above, opacity) = glide.frame(&id);
                    element.relative().top(px(-above)).opacity(opacity)
                }
                None => element,
            };
            let click_id = id.clone();
            let dragged = (self.row_actions.is_some() && reorder::movable(row))
                .then(|| (reorder::DraggedRow(id.clone()), row.clone()));
            let renames = matches!(row, NavigationRow::Session { row, .. } if !row.blank && row.checked.is_none());
            let title_left =
                px(sidebar::ROW_PADDING + TREE_INDENT * row.indent() as f32 + SLOT_WIDTH);
            let scroll = self.scroll.clone();
            let drag_scroll = self.scroll.clone();
            let menu_id = hover_id
                .clone()
                .filter(|_| !blank_row && !overflow && !ungrouped);
            let menu_focus = focus.clone();
            element
                .when_some(menu_id, |element, id| {
                    element.on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |_, event: &gpui::MouseDownEvent, window, cx| {
                            menu_focus.focus(window);
                            cx.stop_propagation();
                            // The row stays under the pointer.
                            let position = event.position + gpui::point(px(0.0), px(4.0));
                            if let Some(event) = menu_event(&id, position) {
                                cx.emit(event);
                            }
                        }),
                    )
                })
                // A finger that rests on a row must not open its card.
                .when_some(hover_id.filter(|_| !finger), |element, id| {
                    element.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.hovered = Some(id.clone());
                            if matches!(id, NavigationId::Session(_)) {
                                let start = this
                                    .marquee_hold
                                    .as_ref()
                                    .filter(|(row, _)| row == &id)
                                    .map_or_else(Instant::now, |(_, start)| *start);
                                this.marquee_hover = Some((id.clone(), start));
                            }
                            this.card_shown = None;
                            let target = id.clone();
                            if this.plain_rows {
                                cx.notify();
                                return;
                            }
                            this.card_timer = Some(cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(HOVER_CARD_DELAY).await;
                                let _ = this.update(cx, |this, cx| {
                                    if this.hovered.as_ref() == Some(&target) && this.reorder.is_none() && !this.plain_rows {
                                        this.card_shown = Some(target);
                                        cx.notify();
                                    }
                                });
                            }));
                        } else {
                            // The row the pointer went to may have reported first;
                            // this one's title still has to stop.
                            let moved = this.marquee_hover.take_if(|(target, _)| target == &id).is_some();
                            if this.hovered.as_ref() == Some(&id) {
                                this.hovered = None;
                                this.card_shown = None;
                                this.card_timer = None;
                            } else if !moved {
                                return;
                            }
                        }
                        cx.notify();
                    }))
                })
                .when(
                    !plain_rows
                        && !overflow
                        && !ungrouped
                        && (card.is_none() || !hover_cards)
                        && !(blank_row && hover_cards),
                    |element| {
                        element.tooltip(move |_, cx| match &card {
                            Some(card) => cx
                                .new(|_| SessionHoverCard(title.clone(), card.clone()))
                                .into(),
                            None => cx
                                .new(|_| {
                                    NavigationTooltip(title.clone(), path.clone(), reduced_motion)
                                })
                                .into(),
                        })
                    },
                )
                .when_some(dragged, |element, (value, row)| {
                    element.on_drag(value, move |_, _, _, cx| {
                        let width = drag_scroll
                            .bounds_for_item(position)
                            .map_or(px(0.0), |bounds| bounds.size.width);
                        reorder::RowPreview::new(row.clone(), width, cx)
                    })
                })
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    // GPUI also synthesizes a click on Enter/Space key-up.
                    if event.is_keyboard() {
                        return;
                    }
                    if renames
                        && event.click_count() == 2
                        && event.position().x >= scroll.bounds().left() + title_left
                        && let NavigationId::Session(session) = &click_id
                    {
                        cx.emit(NavigationEvent::RenameSession(session.clone()));
                        return;
                    }
                    if let Some(index) = this.index_of(&click_id) {
                        cx.emit(this.rows[index].activation());
                    }
                }))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if focus.is_focused(window) {
                        this.on_key(&id, event, window, cx);
                    }
                }))
        });
        let scroller = div()
            .id("navigation-scroll")
            .gap(px(if self.mode == NavigationMode::Tree {
                crate::touch::gap(ROW_GAP)
            } else {
                0.0
            }))
            .when(self.mode == NavigationMode::Tree, |list| {
                list.pb(px(16.0)).px(px(sidebar::PAINT_INSET))
            })
            .when(finger || self.mode == NavigationMode::WorkspacePicker, |list| {
                list.on_scroll_wheel(|_, window, _| window.refresh())
            })
            .children(rows);
        let card_overlay = self.card_shown.as_ref().and_then(|shown| {
            if self.plain_rows || self.reorder.is_some() {
                return None;
            }
            let index = self.rows.iter().position(|row| &row.id() == shown)?;
            let section = match &self.rows[index] {
                NavigationRow::Session { row, .. } => row.decoration.as_ref().map(|d| d.hover(cx)),
                _ => None,
            };
            let (title, card) = match &self.rows[index] {
                NavigationRow::Session { title, row, .. } => (title.clone(), row.card.clone()?),
                NavigationRow::WorkspaceGroup { title, card, .. } => (title.clone(), card.clone()?),
                NavigationRow::WorkspaceChoice { .. } | NavigationRow::Overflow { .. } => {
                    return None;
                }
            };
            let row = self.scroll.bounds_for_item(index)?;
            let list = self.scroll.bounds();
            Some(
                gpui::deferred(
                    gpui::anchored()
                        .position(gpui::point(list.right() + px(8.0), row.top()))
                        .snap_to_window_with_margin(px(8.0))
                        .child(hover_card(title, &card, section, cx)),
                )
                .with_priority(1),
            )
        });
        match self.mode {
            // `.listArea`: the bar sits in the sidebar's inline padding, 2px
            // from its edge, so it never covers a row.
            NavigationMode::Tree => {
                let theme = cx.theme();
                let bar = self
                    .scrollbar
                    .in_left_column(
                        &self.scroll,
                        theme.scrollbar_thumb(Elevation::L2, false),
                        theme.scrollbar_thumb(Elevation::L2, true),
                        px(SCROLLBAR_INSET),
                    )
                    .right(px(SCROLLBAR_INSET - sidebar::INLINE_PADDING));
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .map(|list| {
                        let scroller = scroller.flex().flex_col();
                        // Under a finger the whole sidebar scrolls.
                        if crate::touch::is() {
                            return list.flex_none().child(scroller.track_scroll(&self.scroll));
                        }
                        list.flex_1().min_h_0().child(
                            scroller.size_full().overflow_y_scroll().track_local_scroll(&self.scroll),
                        )
                    })
                    .children(exiting)
                    .child(bar)
                    .capture_any_mouse_down(cx.listener(|this, _, _, _| this.armed = true))
                    .capture_key_down(cx.listener(|this, _, _, _| this.armed = true))
                    .children(self.drop_marker(cx))
                    .children(card_overlay)
                    .on_drag_move(cx.listener(
                        |this, event: &gpui::DragMoveEvent<reorder::DraggedRow>, _, cx| {
                            this.drag_row(event, cx);
                        },
                    ))
                    .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.drop_row(cx)))
                    .on_mouse_up_out(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.drop_row(cx)),
                    )
            }
            NavigationMode::WorkspacePicker => {
                scroll_area_rows(scroller, &self.scroll, Elevation::L2, cx)
                    .children(card_overlay)
                    .flex_auto()
                    .h(px(self.rows.len().min(VISIBLE_WORKSPACE_CHOICES) as f32
                        * self.mode.row_height()))
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum KeyboardCommand {
    Focus(usize),
    Emit(NavigationEvent),
}

fn parent_index(rows: &[NavigationRow], index: usize) -> Option<usize> {
    let depth = rows[index].depth();
    rows[..index].iter().rposition(|row| row.depth() < depth)
}

fn replacement_focus(
    previous: &[NavigationRow],
    rows: &[NavigationRow],
    index: usize,
) -> Option<usize> {
    let id = previous[index].id();
    let still_visible = rows.iter().position(|row| row.id() == id);
    if still_visible.is_some() {
        return still_visible;
    }
    let mut parent = parent_index(previous, index);
    while let Some(index) = parent {
        let id = previous[index].id();
        if let Some(visible) = rows.iter().position(|row| row.id() == id) {
            return Some(visible);
        }
        parent = parent_index(previous, index);
    }
    rows.len().checked_sub(1).map(|last| index.min(last))
}

fn keyboard_command(
    rows: &[NavigationRow],
    index: usize,
    mode: NavigationMode,
    key: &str,
) -> Option<KeyboardCommand> {
    use KeyboardCommand::{Emit, Focus};

    let row = rows.get(index)?;
    match key {
        "up" if mode == NavigationMode::WorkspacePicker => {
            Some(Focus(index.checked_sub(1).unwrap_or(rows.len() - 1)))
        }
        "down" if mode == NavigationMode::WorkspacePicker => Some(Focus((index + 1) % rows.len())),
        "up" => index.checked_sub(1).map(Focus),
        "down" if index + 1 < rows.len() => Some(Focus(index + 1)),
        "home" => Some(Focus(0)),
        "end" => Some(Focus(rows.len() - 1)),
        "enter" | "space" => Some(Emit(row.activation())),
        "escape" if mode == NavigationMode::WorkspacePicker => Some(Emit(NavigationEvent::Dismiss)),
        "left" if mode == NavigationMode::Tree => match row {
            NavigationRow::WorkspaceGroup { expanded: true, .. } => Some(Emit(row.activation())),
            _ => parent_index(rows, index).map(Focus),
        },
        "right" if mode == NavigationMode::Tree => match row {
            NavigationRow::WorkspaceGroup {
                expanded: false, ..
            } => Some(Emit(row.activation())),
            NavigationRow::WorkspaceGroup { expanded: true, .. } => rows
                .get(index + 1)
                .filter(|child| child.depth() > row.depth())
                .map(|_| Focus(index + 1)),
            _ => None,
        },
        _ => None,
    }
}

impl NavigationList {
    fn row_actions_element(
        &self,
        row: &NavigationRow,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let labels = self.row_actions.as_ref()?;
        let row_id = row.id();
        if crate::touch::is() {
            return self.finger_actions(row, cx);
        }
        if !focused && self.hovered.as_ref() != Some(&row_id) && !self.held(&row_id) {
            return None;
        }
        let p = cx.theme().palette;
        if let NavigationRow::WorkspaceGroup { id, .. } = row {
            if id.is_empty() {
                return None;
            }
            return Some(self.workspace_actions(id.clone(), labels, cx));
        }
        let NavigationRow::Session { id, row, .. } = row else {
            return None;
        };
        if row.blank || row.checked.is_some() {
            return None;
        }
        let plain = self.plain_rows;
        let button = |key: &str, glyph: &'static str, label: SharedString| {
            div()
                .id(SharedString::from(format!("{key}:{id}")))
                .debug_selector(|| format!("{key}:{id}"))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(px(radius::XS))
                .text_color(p.alias_label_tertiary)
                .hover(move |style| {
                    style
                        .bg(p.alias_interactive_bg_hover)
                        .text_color(p.alias_label_primary)
                })
                .when(!plain && key != "row-menu", |button| {
                    button.relative().child(
                        hint(format!("{key}:{id}"), label, Side::Bottom)
                            .align_end()
                            .delay(500),
                    )
                })
                .child(icon(glyph).size(14.0))
        };
        let menu_id = id.clone();
        let anchor = Rc::new(Cell::new(gpui::Point::default()));
        let archive_id = id.clone();
        let pin_id = id.clone();
        let pinned = row.pinned;
        let archived = row.archived;
        Some(
            div()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .ml(px(-3.0))
                .mr(px(-4.0))
                .flex()
                .child(
                    menu_button(
                        button("row-menu", "ellipsis-outline", labels.menu.clone()),
                        &anchor,
                    )
                    .on_click(cx.listener(
                        move |_, _: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            cx.emit(NavigationEvent::SessionMenu {
                                session: menu_id.clone(),
                                position: anchor.get(),
                            });
                        },
                    )),
                )
                .child(
                    button(
                        "row-archive",
                        if archived {
                            "unarchive-outline"
                        } else {
                            "archive-outline"
                        },
                        if archived {
                            labels.unarchive.clone()
                        } else {
                            labels.archive.clone()
                        },
                    )
                    .on_click(cx.listener(
                        move |_, _: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            cx.emit(NavigationEvent::ArchiveSession(archive_id.clone()));
                        },
                    )),
                )
                .when(!archived, |row| {
                    row.child(
                        button(
                            "row-pin",
                            if pinned { "pin-fill" } else { "pin-outline" },
                            if pinned {
                                labels.unpin.clone()
                            } else {
                                labels.pin.clone()
                            },
                        )
                        .on_click(cx.listener(
                            move |_, _: &gpui::ClickEvent, _, cx| {
                                cx.stop_propagation();
                                cx.emit(NavigationEvent::SetPinned {
                                    session: pin_id.clone(),
                                    pinned: !pinned,
                                });
                            },
                        )),
                    )
                })
                .into_any_element(),
        )
    }
}

impl NavigationList {
    /// The buttons a finger always sees at the end of a row: `…` and, before
    /// it, New session of a workspace. The other actions are in the menu.
    fn finger_actions(&self, row: &NavigationRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        if finger_buttons(row) == 0 {
            return None;
        }
        let p = cx.theme().palette;
        let button = |key: String, glyph: &'static str| {
            div()
                .id(SharedString::from(key.clone()))
                .debug_selector(move || key)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(FINGER_BUTTON))
                .h(px(self.mode.row_height()))
                .rounded(px(sidebar::ROW_RADIUS))
                // The row under the button gets scrolls, but no taps.
                .block_mouse_except_scroll()
                .cursor_pointer()
                .text_color(p.alias_label_tertiary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(icon(glyph).size(16.0))
        };
        let row_id = row.id();
        let (key, new) = match &row_id {
            NavigationId::Session(id) => (format!("row-menu:{id}"), None),
            NavigationId::Workspace(id) => (format!("workspace-menu:{id}"), Some(id.clone())),
            NavigationId::Overflow(_) => return None,
        };
        let anchor = Rc::new(Cell::new(gpui::Point::default()));
        let (tapped, held) = (anchor.clone(), anchor.clone());
        let held_id = row_id.clone();
        let menu = menu_button(button(key, "ellipsis-outline"), &anchor)
            .on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                if let Some(event) = menu_event(&row_id, tapped.get()) {
                    cx.emit(event);
                }
            }))
            // A finger that stays a little longer presses the right button.
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |_, _: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(event) = menu_event(&held_id, held.get()) {
                        cx.emit(event);
                    }
                }),
            );
        Some(
            div()
                .flex()
                .flex_none()
                .children(new.map(|id| {
                    button(format!("workspace-new:{id}"), "new-chat-outline").on_click(cx.listener(
                        move |_, _: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            cx.emit(NavigationEvent::NewSessionIn(id.clone()));
                        },
                    ))
                }))
                .child(menu)
                .into_any_element(),
        )
    }

    fn workspace_actions(
        &self,
        id: SharedString,
        labels: &RowActionLabels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let button = |key: &str, glyph: &'static str, label: SharedString| {
            div()
                .id(SharedString::from(format!("{key}:{id}")))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(px(radius::XS))
                .text_color(p.alias_label_tertiary)
                // The oracle's row icon buttons light the glyph without a fill.
                .hover(move |style| style.text_color(p.alias_label_primary))
                .when(key != "workspace-menu", |button| {
                    button.relative().child(
                        hint(format!("{key}:{id}"), label, Side::Bottom)
                            .keys(if key == "workspace-new" {
                                (labels.new_session_keys)()
                            } else {
                                Vec::new()
                            })
                            .align_end()
                            .delay(500),
                    )
                })
                .child(icon(glyph).size(14.0))
        };
        let menu_id = id.clone();
        let anchor = Rc::new(Cell::new(gpui::Point::default()));
        let new_id = id.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .child(
                menu_button(
                    button("workspace-menu", "ellipsis-outline", labels.menu.clone()),
                    &anchor,
                )
                .on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(NavigationEvent::WorkspaceMenu {
                        workspace: menu_id.clone(),
                        position: anchor.get(),
                    });
                })),
            )
            .child(
                button(
                    "workspace-new",
                    "new-chat-outline",
                    labels.new_session.clone(),
                )
                .on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(NavigationEvent::NewSessionIn(new_id.clone()));
                })),
            )
            .into_any_element()
    }
}

/// How many buttons [`NavigationList::finger_actions`] puts at the end of a row.
fn finger_buttons(row: &NavigationRow) -> usize {
    match row {
        NavigationRow::Session { row, .. } => usize::from(!row.blank && row.checked.is_none()),
        // Sessions outside every workspace have no workspace to act on.
        NavigationRow::WorkspaceGroup { id, .. } if !id.is_empty() => 2,
        _ => 0,
    }
}

/// Keep `anchor` at the point below a row's `…` button where its menu opens.
fn menu_button(
    button: gpui::Stateful<gpui::Div>,
    anchor: &Rc<Cell<gpui::Point<gpui::Pixels>>>,
) -> gpui::Stateful<gpui::Div> {
    let anchor = anchor.clone();
    button.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), _, _| {
                anchor.set(bounds.bottom_left() + gpui::point(px(0.0), px(4.0)));
            },
        )
        .absolute()
        .inset_0(),
    )
}

fn row_element(
    row: &NavigationRow,
    mode: NavigationMode,
    actions: Option<AnyElement>,
    spinner_clock: Option<fn() -> Option<f64>>,
    marquee: Option<(Instant, bool)>,
    reduced_motion: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let id = match row.id() {
        NavigationId::Workspace(id) => SharedString::from(format!("workspace:{id}")),
        NavigationId::Session(id) => SharedString::from(format!("session:{id}")),
        NavigationId::Overflow(id) => SharedString::from(format!("overflow:{id}")),
    };
    let (padding_left, padding_right, text_size) = match mode {
        NavigationMode::Tree => (
            sidebar::ROW_PADDING - sidebar::PAINT_INSET - crate::metrics::focus::RING_WIDTH
                + TREE_INDENT * row.indent() as f32,
            9.0 - sidebar::PAINT_INSET,
            sidebar::FONT_SIZE,
        ),
        NavigationMode::WorkspacePicker => (8.0, 8.0, 13.0),
    };
    let finger = crate::touch::is();
    // A finger's buttons stand after the time and reach the end of the row. A row
    // that leaves the list or is dragged keeps their place.
    let buttons = if finger { finger_buttons(row) } else { 0 };
    let padding_right = if buttons > 0 { 0.0 } else { padding_right };
    let actions = actions.or_else(|| {
        (buttons > 0).then(|| {
            div().flex_none().w(px(FINGER_BUTTON * buttons as f32)).into_any_element()
        })
    });
    let hover_actions = actions.is_some() && !finger;
    let id_of_overflow = id.clone();
    let mut root = div()
        .id(id)
        .flex()
        .flex_none()
        .w_full()
        .h(px(mode.row_height()))
        .items_center()
        .min_w_0()
        .rounded(px(sidebar::ROW_RADIUS))
        .cursor_pointer()
        .pl(px(padding_left))
        .pr(px(padding_right))
        .gap(px(sidebar::LABEL_GAP))
        .text_color(p.alias_label_primary)
        .text_size(px(text_size))
        .line_height(px(20.0))
        .hover(move |style| style.bg(p.alias_interactive_bg_hover));
    if row.selected() && mode == NavigationMode::Tree {
        root = root.bg(p.alias_interactive_bg_hover);
    }

    match row {
        NavigationRow::Overflow { title, depth, .. } => div()
            .id(id_of_overflow)
            .flex()
            .flex_none()
            .w_full()
            .h(px(crate::touch::row(28.0)))
            // Where the list takes the height of its rows, Taffy multiplies a
            // negative margin by the row's height, and the last rows go missing.
            .when(!crate::touch::is(), |row| row.mb(px(-2.0)))
            .items_center()
            .min_w_0()
            .rounded(px(sidebar::ROW_RADIUS))
            .cursor_pointer()
            .pl(px(sidebar::ROW_PADDING
                - sidebar::PAINT_INSET
                - crate::metrics::focus::RING_WIDTH
                + TREE_INDENT * *depth as f32
                + SLOT_WIDTH
                + sidebar::LABEL_GAP))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .child(truncated(title.clone()).flex_1()),
        NavigationRow::WorkspaceGroup {
            title,
            expanded,
            contains_current,
            ..
        } => {
            let glyph = if *expanded {
                "folder-open"
            } else {
                "folder-close"
            };
            let color = if *contains_current {
                p.alias_state_business_primary
            } else {
                p.alias_label_tertiary
            };
            let triangle = svg()
                .path(icon_asset_path("triangle-right-fill", IconWeight::Regular))
                .size(px(SLOT_WIDTH))
                .text_color(p.alias_label_caption);
            let open = *expanded;
            let turned = move |glyph: gpui::Svg, progress: f32| {
                let turn = if open { progress } else { 1.0 - progress };
                glyph.with_transformation(Transformation::rotate(radians(turn * TAU / 4.0)))
            };
            let triangle = if reduced_motion {
                turned(triangle, 1.0).into_any_element()
            } else {
                triangle
                    .with_animation(
                        ("workspace-triangle", usize::from(open)),
                        Animation::new(Duration::from_millis(150)).with_easing(ease_in_out),
                        turned,
                    )
                    .into_any_element()
            };
            let group = "workspace-row";
            root.group(group)
                .child(
                    leading_slot()
                        .relative()
                        .child(
                            div()
                                .when(!finger, |folder| {
                                    folder.group_hover(group, |mut style| {
                                        style.visibility = Some(Visibility::Hidden);
                                        style
                                    })
                                })
                                .child(icon(glyph).color(color)),
                        )
                        .children((!finger).then(|| {
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .invisible()
                                .group_hover(group, |mut style| {
                                    style.visibility = Some(Visibility::Visible);
                                    style
                                })
                                .child(triangle)
                        })),
                )
                .child(truncated(title.clone()).flex_1())
                .children(actions)
        }
        NavigationRow::WorkspaceChoice {
            title,
            detail,
            selected,
            ..
        } => root
            .child(leading_slot().child(icon("folder-close").size(SLOT_WIDTH)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(4.0))
                    .child(truncated(title.clone()))
                    .children(detail.clone().map(|detail| {
                        truncated(detail)
                            .max_w(relative(0.5))
                            .text_color(p.alias_label_tertiary)
                    })),
            )
            .child(leading_slot().children(selected.then(|| icon("check-outline").size(14.0)))),
        NavigationRow::Session { title, row, .. } => root
            .gap(px(0.0))
            .child(
                leading_slot().children(match row.checked {
                    Some(checked) => Some(checkbox(checked, cx)),
                    None => (!row.blank && !row.archived)
                        .then(|| activity_marker(row.activity, spinner_clock, cx))
                        .flatten(),
                }),
            )
            .child(
                marquee_label(title.clone(), marquee)
                    .flex_auto()
                    .ml(px(sidebar::LABEL_GAP))
                    .mr(px(12.0))
                    .text_color(if row.archived {
                        p.alias_label_caption
                    } else {
                        p.alias_label_primary
                    }),
            )
            .when(!row.blank, |root| {
                // The hover actions replace the trailing label and pin marker.
                root.when(!hover_actions, |root| {
                    root.children(row.trailing.clone().map(|label| {
                        truncated(label)
                            .flex_none()
                            .max_w(relative(0.4))
                            .when(!finger, |label| label.mr(px(-1.0)))
                            .text_size(px(10.0))
                            .line_height(px(16.0))
                            .text_color(p.alias_label_tertiary)
                    }))
                    .children(row.decoration.as_ref().map(|decoration| {
                        div().flex_none().ml(px(6.0)).child(decoration.trailing(cx))
                    }))
                    .children((row.pinned && !row.archived).then(|| {
                        leading_slot()
                            .ml(px(6.0))
                            .child(icon("pin-fill").size(14.0).color(p.alias_label_caption))
                    }))
                })
            })
            .children(actions),
    }
}

/// Selection-mode checkbox: a filled check circle, or an empty ring.
pub fn checkbox(checked: bool, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    if checked {
        return icon("check-circle-fill").size(14.0).color(p.alias_label_primary).into_any_element();
    }
    div()
        .size(px(12.0))
        .rounded_full()
        .border_1()
        .border_color(p.alias_label_tertiary)
        .into_any_element()
}

fn leading_slot() -> Div {
    div()
        .flex()
        .flex_none()
        .w(px(SLOT_WIDTH))
        .h(px(SLOT_HEIGHT))
        .items_center()
        .justify_center()
}

fn activity_marker(
    activity: SessionActivity,
    spinner_clock: Option<fn() -> Option<f64>>,
    cx: &App,
) -> Option<AnyElement> {
    let p = cx.theme().palette;
    let color = match activity {
        SessionActivity::Idle => return None,
        SessionActivity::Running => {
            const TURN: Duration = Duration::from_millis(1500);
            let color = p.alias_label_tertiary;
            let Some(spinner_clock) = spinner_clock else {
                let spinner = live("session-running", TURN, move |turn| {
                    svg()
                        .path(icon_asset_path("loading-outline", IconWeight::Regular))
                        .size(px(10.0))
                        .text_color(color)
                        .with_transformation(Transformation::rotate(radians(turn * TAU)))
                });
                return Some(spinner.into_any_element());
            };
            return Some(if spinner_clock().is_some() {
                live("session-running", TURN, move |_| ring_spinner(Some(spinner_clock), color.into()))
                    .into_any_element()
            } else {
                ring_spinner(None, color.into()).into_any_element()
            });
        }
        SessionActivity::Waiting => p.alias_state_warn_primary,
        SessionActivity::Unread => p.alias_state_success_primary,
        SessionActivity::Failed => p.alias_state_error_primary,
    };
    Some(
        div()
            .size(px(6.0))
            .rounded_full()
            .bg(color)
            .into_any_element(),
    )
}

/// Sample a running ring only inside the current paint clip. The live element
/// still follows the frame clock, so a newly visible ring uses the current phase.
fn ring_spinner(clock: Option<fn() -> Option<f64>>, ink: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            if !bounds.intersects(&window.content_mask().bounds) {
                return;
            }
            let ms = clock.and_then(|clock| clock());
            let (rotation, dash, offset) = ms.map_or((0., 18., 3.), |ms| {
                let phase = (ms.rem_euclid(1500.) / 1500.) as f32;
                let progress = dsh_client_ui_core::layout::metrics::motion::cubic_bezier(
                    (0.42, 0., 0.58, 1.),
                    1. - (1. - 2. * phase).abs(),
                );
                (phase * TAU, 12. + 12. * progress, 6. * progress)
            });
            let center = bounds.center();
            let scale = 14. / 24.;
            let radius = 9.5 * scale;
            let on_ring = |angle: f32| {
                center + point(px(angle.cos() * radius), px(angle.sin() * radius))
            };
            let mut track = PathBuilder::stroke(px(2. * scale));
            track.move_to(on_ring(0.));
            for half in 1..=2 {
                track.arc_to(
                    point(px(radius), px(radius)),
                    px(0.),
                    false,
                    true,
                    on_ring(TAU * half as f32 / 2.),
                );
            }
            track.close();
            if let Ok(path) = track.build() {
                window.paint_path(path, ink.opacity(0.25));
            }
            let start = rotation + offset / 9.5;
            let end = start + dash / 9.5;
            let mut arc = PathBuilder::stroke(px(2. * scale));
            arc.move_to(on_ring(start));
            arc.arc_to(
                point(px(radius), px(radius)),
                px(0.),
                false,
                true,
                on_ring(end),
            );
            if let Ok(path) = arc.build() {
                window.paint_path(path, ink);
            }
            for center in [on_ring(start), on_ring(end)] {
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::new(
                            center - point(px(scale), px(scale)),
                            gpui::size(px(2. * scale), px(2. * scale)),
                        ),
                        ink,
                    )
                    .corner_radii(px(scale)),
                );
            }
        },
    )
    .size(px(14.))
    .flex_none()
}

struct NavigationTooltip(SharedString, Option<SharedString>, fn() -> bool);

/// Dark session hover card: title, workspace path, age and run status.
struct SessionHoverCard(SharedString, SessionCard);

impl Render for SessionHoverCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        hover_card(self.0.clone(), &self.1, None, cx)
    }
}

/// Oracle dark hover card: title, then path, age and run status lines.
fn hover_card(title: SharedString, card: &SessionCard, section: Option<AnyElement>, cx: &App) -> Div {
    let theme = cx.theme();
    let p = theme.palette;
    let line = |text: SharedString| {
        div()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .text_color(p.alias_hovercard_label_secondary)
            .child(text)
    };
    let dot = match card.activity {
        SessionActivity::Idle => p.alias_state_idle_primary,
        SessionActivity::Running => p.alias_state_business_primary,
        SessionActivity::Waiting => p.alias_state_warn_primary,
        SessionActivity::Unread => p.alias_state_success_primary,
        SessionActivity::Failed => p.alias_state_error_primary,
    };
    div()
        .flex()
        .flex_col()
        .w(px(244.0))
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(8.0))
        .rounded(px(16.0))
        .cover_platform_views()
        .bg(p.alias_hovercard_bg)
        .shadow(theme.elevation_prominent(p.alias_border_l1))
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(p.alias_hovercard_label_primary)
                .child(title),
        )
        .children(card.path.clone().map(line))
        .children(card.age.clone().map(line))
        .children(section)
        .children(card.status.clone().map(|status| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(12.0))
                .line_height(px(20.0))
                .text_color(p.alias_hovercard_label_tertiary)
                .child(div().size(px(6.0)).rounded_full().bg(dot))
                .child(status)
        }))
}

impl Render for NavigationTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let bubble = div()
            .flex()
            .flex_col()
            .max_w(px(300.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_button_elevated_fill)
            .shadow(theme.elevation_soft(p.alias_border_l2))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_primary)
            .child(self.0.clone())
            .children(
                self.1
                    .clone()
                    .map(|path| div().text_color(p.alias_label_secondary).child(path)),
            );
        tooltip_entrance(bubble, (self.2)())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &'static str, depth: usize, expanded: bool) -> NavigationRow {
        NavigationRow::WorkspaceGroup {
            id: id.into(),
            title: id.into(),
            depth,
            expanded,
            contains_current: false,
            card: None,
        }
    }

    fn session(id: &'static str, depth: usize, archived: bool) -> NavigationRow {
        NavigationRow::Session {
            id: id.into(),
            title: id.into(),
            depth,
            row: SessionRow {
                archived,
                ..SessionRow::default()
            },
        }
    }

    #[test]
    fn tree_keys_use_the_visible_order_and_toggle_groups() {
        let rows = [
            group("outer", 0, true),
            group("inner", 1, false),
            session("other", 0, false),
        ];
        let key = |index, key| keyboard_command(&rows, index, NavigationMode::Tree, key);

        assert_eq!(key(0, "up"), None);
        assert_eq!(key(0, "right"), Some(KeyboardCommand::Focus(1)));
        assert_eq!(key(1, "left"), Some(KeyboardCommand::Focus(0)));
        assert_eq!(key(1, "down"), Some(KeyboardCommand::Focus(2)));
        assert_eq!(key(2, "home"), Some(KeyboardCommand::Focus(0)));
        assert_eq!(key(0, "end"), Some(KeyboardCommand::Focus(2)));
        assert_eq!(
            key(1, "right"),
            Some(KeyboardCommand::Emit(NavigationEvent::SetExpanded {
                workspace: "inner".into(),
                expanded: true,
            }))
        );
        assert_eq!(
            key(0, "left"),
            Some(KeyboardCommand::Emit(NavigationEvent::SetExpanded {
                workspace: "outer".into(),
                expanded: false,
            }))
        );
    }

    #[test]
    fn refresh_keeps_identity_or_returns_focus_to_a_visible_ancestor() {
        let old = [
            group("outer", 0, true),
            group("inner", 1, true),
            session("deep", 2, false),
        ];
        let reordered = [
            session("other", 0, false),
            old[0].clone(),
            old[1].clone(),
            old[2].clone(),
        ];
        assert_eq!(replacement_focus(&old, &reordered, 2), Some(3));
        assert_eq!(replacement_focus(&old, &reordered[..2], 2), Some(1));
        assert_eq!(replacement_focus(&old, &[], 2), None);
    }

    #[test]
    fn keyboard_activation_dispatches_archive_and_picker_intents() {
        let archived = [session("archived", 0, true)];
        assert_eq!(
            keyboard_command(&archived, 0, NavigationMode::Tree, "space"),
            Some(KeyboardCommand::Emit(
                NavigationEvent::ArchivedSessionRequested("archived".into())
            ))
        );
        let choices = ["repo", "other"].map(|id| NavigationRow::WorkspaceChoice {
            id: id.into(),
            title: id.into(),
            detail: None,
            path: None,
            selected: id == "repo",
        });
        let key =
            |index, key| keyboard_command(&choices, index, NavigationMode::WorkspacePicker, key);
        assert_eq!(
            key(0, "enter"),
            Some(KeyboardCommand::Emit(NavigationEvent::SwitchWorkspace(
                "repo".into()
            )))
        );
        assert_eq!(
            key(0, "escape"),
            Some(KeyboardCommand::Emit(NavigationEvent::Dismiss))
        );
        assert_eq!(key(0, "left"), None);
        assert_eq!(key(0, "up"), Some(KeyboardCommand::Focus(1)));
        assert_eq!(key(1, "down"), Some(KeyboardCommand::Focus(0)));
    }

    struct Sidebar(gpui::Entity<NavigationList>);

    impl Render for Sidebar {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().flex_col().w(px(250.0)).h(px(200.0)).child(self.0.clone())
        }
    }

    #[gpui::test]
    fn a_title_stops_when_the_pointer_goes_to_the_row_that_shows_more(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(cx, crate::Appearance::Light, crate::Locale::En));
        let (page, cx) = cx.add_window_view(|_, cx| {
            let rows = vec![
                session("one", 0, false),
                NavigationRow::Overflow { id: "more".into(), title: "Show more".into(), depth: 0 },
            ];
            Sidebar(cx.new(|cx| {
                let mut list = NavigationList::new(NavigationMode::Tree, rows, cx);
                list.set_row_actions(Some(labels()), cx);
                list
            }))
        });
        cx.run_until_parked();
        let at = |cx: &mut gpui::VisualTestContext, y: f32| {
            cx.simulate_mouse_move(gpui::point(px(60.0), px(y)), None, gpui::Modifiers::default());
            cx.run_until_parked();
            page.read_with(cx, |page, cx| {
                let list = page.0.read(cx);
                (list.hovered.clone(), list.marquee_hover.is_some())
            })
        };
        let one = Some(NavigationId::Session("one".into()));
        let more = Some(NavigationId::Overflow("more".into()));
        let find = |cx: &mut gpui::VisualTestContext, row| {
            (0..100).map(|step| step as f32 * 2.0).find(|y| at(cx, *y).0 == row).expect("the row is drawn") + 2.0
        };
        let (title, below) = (find(cx, one.clone()), find(cx, more.clone()));
        assert_eq!(at(cx, title), (one, true));
        assert_eq!(at(cx, below), (more, false));
        assert_eq!(at(cx, 199.0), (None, false));
    }

    /// A sidebar as on a phone: the pages and the list scroll as one.
    struct Phone(gpui::Entity<NavigationList>);

    impl Render for Phone {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let all = div().id("all").flex().flex_col().flex_1().min_h_0().overflow_y_scroll();
            let pages = div().flex_none().h(px(100.0)).debug_selector(|| "pages".into());
            let chats = div().flex().flex_col().flex_none().child(self.0.clone());
            div().flex().flex_col().w(px(250.0)).h(px(300.0)).child(all.child(pages).child(chats))
        }
    }

    #[gpui::test]
    fn a_finger_scrolls_to_the_last_row_of_the_sidebar(cx: &mut gpui::TestAppContext) {
        crate::touch::set(true);
        cx.update(|cx| crate::init(cx, crate::Appearance::Light, crate::Locale::En));
        let (page, cx) = cx.add_window_view(|_, cx| {
            let mut rows = vec![group("one", 0, true)];
            rows.extend(["a", "b", "c", "d", "e"].map(|id| session(id, 1, false)));
            rows.push(NavigationRow::Overflow { id: "one".into(), title: "Show more".into(), depth: 1 });
            rows.extend(["two", "three", "four"].map(|id| group(id, 0, false)));
            Phone(cx.new(|cx| NavigationList::new(NavigationMode::Tree, rows, cx)))
        });
        cx.run_until_parked();
        let hidden = page.read_with(cx, |page, cx| page.0.read(cx).scroll.max_offset().height);
        assert_eq!(hidden, px(0.0), "the list is as tall as its rows");
        let top = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("pages").unwrap().top();
        // Over the list, then over the pages.
        for (y, down) in [(200.0, 40.0), (20.0, 30.0)] {
            let before = top(cx);
            cx.simulate_event(gpui::ScrollWheelEvent {
                position: gpui::point(px(100.0), px(y)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-down))),
                touch_phase: gpui::TouchPhase::Started,
                ..Default::default()
            });
            cx.run_until_parked();
            assert_eq!(top(cx), before - px(down));
        }
    }

    fn labels() -> RowActionLabels {
        RowActionLabels {
            new_session_keys: Vec::new,
            menu: "Menu".into(),
            archive: "Archive".into(),
            unarchive: "Unarchive".into(),
            pin: "Pin".into(),
            unpin: "Unpin".into(),
            new_session: "New".into(),
        }
    }

    #[gpui::test]
    fn a_finger_opens_a_rows_menu_with_its_dots(cx: &mut gpui::TestAppContext) {
        crate::touch::set(true);
        cx.update(|cx| crate::init(cx, crate::Appearance::Light, crate::Locale::En));
        let mut chat = session("a", 1, false);
        if let NavigationRow::Session { title, row, .. } = &mut chat {
            *title = "A title that is much longer than the sidebar has room for".into();
            row.trailing = Some("12 min".into());
            row.card = Some(SessionCard::default());
        }
        let rows = vec![group("one", 0, true), chat, group("two", 0, false)];
        let (page, cx) = cx.add_window_view(|_, cx| {
            Sidebar(cx.new(|cx| {
                let mut list = NavigationList::new(NavigationMode::Tree, rows, cx);
                list.set_row_actions(Some(labels()), cx);
                list
            }))
        });
        cx.run_until_parked();
        let events: Rc<std::cell::RefCell<Vec<NavigationEvent>>> = Rc::default();
        let (list, log) = (page.read_with(cx, |page, _| page.0.clone()), events.clone());
        let _seen = cx.update(|_, cx| {
            cx.subscribe(&list, move |_, event, _| log.borrow_mut().push(event.clone()))
        });
        // What the browser makes of a tap: the pointer comes, is drawn, and presses.
        let tap = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>| {
            cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
            cx.run_until_parked();
            cx.simulate_click(at, gpui::Modifiers::default());
            cx.run_until_parked();
            std::mem::take(&mut *events.borrow_mut())
        };
        let session = SharedString::from("a");
        let dots = cx.debug_bounds("row-menu:a").expect("the dots show without a pointer");
        assert!(dots.size.width >= px(40.0) && dots.size.height == px(36.0), "{dots:?}");
        assert_eq!(dots.right(), px(250.0 - sidebar::PAINT_INSET) - px(crate::metrics::focus::RING_WIDTH));
        for x in [dots.left() + px(2.0), dots.center().x, dots.right() - px(2.0)] {
            assert_eq!(
                tap(cx, gpui::point(x, dots.center().y)),
                [NavigationEvent::SessionMenu {
                    session: session.clone(),
                    position: dots.bottom_left() + gpui::point(px(0.0), px(4.0)),
                }]
            );
        }
        assert_eq!(cx.debug_bounds("row-menu:a"), Some(dots), "nothing moved under the finger");
        let title = gpui::point(dots.left() - px(4.0), dots.center().y);
        assert_eq!(tap(cx, title), [NavigationEvent::OpenSession(session)]);

        let workspace = SharedString::from("two");
        let dots = cx.debug_bounds("workspace-menu:two").unwrap();
        let new = cx.debug_bounds("workspace-new:two").unwrap();
        assert_eq!(new.right(), dots.left());
        let events = tap(cx, dots.center());
        assert!(matches!(&events[..], [NavigationEvent::WorkspaceMenu { workspace: id, .. }] if *id == workspace));
        assert_eq!(tap(cx, new.center()), [NavigationEvent::NewSessionIn(workspace)]);

        // A finger that rests on a row sees no card.
        cx.simulate_mouse_move(title, None, gpui::Modifiers::default());
        cx.executor().advance_clock(HOVER_CARD_DELAY * 2);
        cx.run_until_parked();
        assert_eq!(page.read_with(cx, |page, cx| page.0.read(cx).card_shown.clone()), None);
        crate::touch::set(false);
    }
}
