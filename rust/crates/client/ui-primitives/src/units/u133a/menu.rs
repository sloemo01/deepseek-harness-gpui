//! Menu data contract, keyboard walk, and native GPUI presentation.
//!
//! Cross-lane facade note: the TypeScript file delegates row internals,
//! submenu placement, pointer grace, composition guards, modal layers, and the
//! search input to units `u130b`, `u131a`, `u131b`, and `u146c`. Those owners
//! are placeholders at this base. This module therefore exposes the narrow
//! [`SubmenuBridge`] and [`MenuKeyboardModel`] seams and implements the row/card
//! rendering needed by this unit locally; integration should replace the facade
//! with the completed cross-lane services without changing `MenuEntry` or the
//! public keyboard semantics.

use std::{collections::HashSet, rc::Rc};

use dsh_ui_prelude::{
    ActiveTheme, div,
    gpui::{
        AnyElement, App, ClickEvent, Component, ElementId, IntoElement, MouseButton, RenderOnce,
        Window, prelude::*,
    },
    metrics::radius,
    px,
};

use crate::units::u129a::styles::menu as geometry;
use crate::units::u131a::{MenuPhase, menu_surface_motion_element};
use crate::units::u131b::PrimitiveHostFacts;
use crate::units::u133b::icons::{IconCheckOutlineRegular, IconChevronRightOutlineRegular};

/// Effective key binding supplied by a command owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuShortcut {
    pub keys: Vec<String>,
    pub aria: Option<String>,
}

/// Selectable row (optionally with a nested submenu).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub disabled: bool,
    pub shortcut: Option<MenuShortcut>,
    /// Leading product glyph (`icons/index.tsx` name in native form).
    pub icon: Option<&'static str>,
    pub danger: bool,
    pub submenu: Vec<MenuEntry>,
    /// Whether this row identifies the currently displayed page or view.
    pub current: bool,
    /// Explanation that keeps a disabled row hoverable/focusable in the web arm.
    pub disabled_reason: Option<String>,
}

impl MenuItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }
}

/// Hairline between item groups (not selectable).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuSeparator {
    pub id: String,
}

/// Non-interactive heading row above a group of items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuLabel {
    pub id: String,
    pub text: String,
}

/// One primary-menu entry: a row, a separator, or a heading label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator(MenuSeparator),
    Label(MenuLabel),
}

impl MenuEntry {
    pub fn item(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Item(MenuItem::new(id, label))
    }

    pub fn separator(id: impl Into<String>) -> Self {
        Self::Separator(MenuSeparator { id: id.into() })
    }

    pub fn label(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self::Label(MenuLabel {
            id: id.into(),
            text: text.into(),
        })
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Item(item) => &item.id,
            Self::Separator(separator) => &separator.id,
            Self::Label(label) => &label.id,
        }
    }

    pub fn selectable(&self) -> bool {
        matches!(self, Self::Item(item) if !item.disabled)
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(value: MenuItem) -> Self {
        Self::Item(value)
    }
}

/// How a selected row is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSelection {
    #[default]
    Check,
    Fill,
}

/// Anchor side and horizontal alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSide {
    #[default]
    Bottom,
    Top,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuAlign {
    #[default]
    Start,
    End,
}

/// Controlled menu search field contract.
#[derive(Clone)]
pub struct MenuSearch {
    pub label: String,
    pub clear_label: Option<String>,
    pub value: String,
    pub on_change: Rc<dyn Fn(String, &mut Window, &mut App) + 'static>,
    pub empty_message: Option<String>,
    pub skip_auto_focus_on_touch: bool,
}

/// Narrow seam for the cross-lane submenu controller (`useMenuSubmenu.ts`).
/// The completed owner can adapt its state machine behind this interface; this
/// unit's keyboard logic only needs these four facts/operations.
pub trait SubmenuBridge {
    fn contains_focus(&self) -> bool;
    fn active_list_len(&self, fallback: usize) -> usize;
    fn return_to_parent(&mut self) -> bool;
    fn collapse_from_parent(&mut self);
}

/// A zero-state bridge for menus without a mounted child panel.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSubmenu;

impl SubmenuBridge for NoSubmenu {
    fn contains_focus(&self) -> bool {
        false
    }

    fn active_list_len(&self, fallback: usize) -> usize {
        fallback
    }

    fn return_to_parent(&mut self) -> bool {
        false
    }

    fn collapse_from_parent(&mut self) {}
}

/// Keyboard walk state mirrored from `Menu.tsx`: `walk_index` is the resume
/// point, not a visual selection, and Home/End/vertical arrows use the exact
/// wrapping arithmetic of the browser document listener.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuKeyboardModel {
    pub walk_index: Option<usize>,
    pub selecting_with_tab: bool,
}

/// Which part of the search accessory currently has focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSearchFocus {
    #[default]
    NotSearch,
    Input,
    ClearButton,
}

impl MenuKeyboardModel {
    /// Resolve ArrowDown/ArrowUp/Home/End. `focused` is the row index when the
    /// focused element is a menu row; `from_search` suppresses Home/End interception.
    /// This compatibility form treats every search-area focus as the input.
    pub fn step(
        &mut self,
        key: &str,
        button_count: usize,
        focused: Option<usize>,
        from_search: bool,
    ) -> Option<usize> {
        self.step_with_search_focus(
            key,
            button_count,
            focused,
            if from_search {
                MenuSearchFocus::Input
            } else {
                MenuSearchFocus::NotSearch
            },
        )
    }

    /// Exact search-input/search-clear split from the document listener. Only
    /// the input keeps native Home/End caret behavior; the clear button joins
    /// the menu walk for those keys just like a row or trigger.
    pub fn step_with_search_focus(
        &mut self,
        key: &str,
        button_count: usize,
        focused: Option<usize>,
        search_focus: MenuSearchFocus,
    ) -> Option<usize> {
        if button_count == 0 {
            return None;
        }
        if search_focus == MenuSearchFocus::Input && matches!(key, "home" | "end") {
            return None;
        }
        let from = focused.or(if search_focus == MenuSearchFocus::NotSearch {
            self.walk_index
        } else {
            None
        });
        let next = match key {
            "home" => 0,
            "end" => button_count - 1,
            "arrowdown" => match from {
                None => 0,
                Some(index) => (index + 1) % button_count,
            },
            "arrowup" => match from {
                None => button_count - 1,
                Some(index) => (index + button_count - 1) % button_count,
            },
            _ => return None,
        };
        self.walk_index = Some(next);
        Some(next)
    }

    /// Tab settles a row; Shift+Tab leaves the menu. The return value is the
    /// browser-equivalent action consumed by the owner.
    pub fn tab(&mut self, shift: bool, focused_enabled_row: Option<bool>) -> MenuTabAction {
        if shift {
            return MenuTabAction::CloseAndRefocus;
        }
        match focused_enabled_row {
            Some(true) => {
                self.selecting_with_tab = true;
                MenuTabAction::ActivateFocused
            }
            Some(false) => MenuTabAction::CloseAndRefocus,
            None => MenuTabAction::FocusFirstRow,
        }
    }

    pub fn finish_tab_selection(&mut self) {
        self.selecting_with_tab = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTabAction {
    None,
    ActivateFocused,
    CloseAndRefocus,
    FocusFirstRow,
}

/// Unmodified, non-repeated Escape presses are the only menu-close keystrokes.
/// GPUI does not expose the browser composition guard on its key event, so the
/// caller still owns that host fact.
pub fn menu_escape_closes(
    key: &str,
    shift: bool,
    ctrl: bool,
    alt: bool,
    platform: bool,
    repeat: bool,
) -> bool {
    key == "escape" && !shift && !ctrl && !alt && !platform && !repeat
}

/// Mark rows that reserve an icon column, split into separator-delimited groups.
/// Only contextual menus align icons this way (`menuIconColumns` in `MenuRow.tsx`).
pub fn menu_icon_columns(entries: &[MenuEntry], contextual: bool) -> HashSet<String> {
    let mut aligned = HashSet::new();
    if !contextual {
        return aligned;
    }
    let mut group: Vec<&MenuEntry> = Vec::new();
    let mut finish = |group: &mut Vec<&MenuEntry>| {
        if group
            .iter()
            .any(|entry| matches!(entry, MenuEntry::Item(item) if item.icon.is_some()))
        {
            aligned.extend(group.iter().map(|entry| entry.id().to_owned()));
        }
        group.clear();
    };
    for entry in entries {
        if matches!(entry, MenuEntry::Separator(_)) {
            finish(&mut group);
        } else {
            group.push(entry);
        }
    }
    finish(&mut group);
    aligned
}

fn shortcut_text(shortcut: &MenuShortcut) -> String {
    shortcut.keys.join(" ")
}

fn decoration(entry: &MenuEntry, compact: bool, dense: bool, cx: &App) -> Option<AnyElement> {
    let p = cx.theme().palette;
    match entry {
        MenuEntry::Separator(_) => Some(
            div()
                .h(px(geometry::SEPARATOR_HEIGHT))
                .mx(px(if compact {
                    6.0
                } else {
                    geometry::SEPARATOR_MARGIN_X
                }))
                .my(px(if compact {
                    2.0
                } else {
                    geometry::SEPARATOR_MARGIN_Y
                }))
                .bg(p.alias_border_l2)
                .into_any_element(),
        ),
        MenuEntry::Label(label) => Some(
            div()
                .px(px(if compact {
                    6.0
                } else {
                    geometry::ITEM_PADDING_X
                }))
                .py(px(if compact || dense {
                    3.0
                } else {
                    geometry::ITEM_PADDING_Y
                }))
                .text_size(px(if compact {
                    geometry::COMPACT_LABEL_FONT_SIZE
                } else {
                    geometry::LABEL_FONT_SIZE
                }))
                .line_height(px(if compact {
                    geometry::COMPACT_LABEL_LINE_HEIGHT
                } else {
                    geometry::LABEL_LINE_HEIGHT
                }))
                .text_color(p.alias_label_tertiary)
                .child(label.text.clone())
                .into_any_element(),
        ),
        MenuEntry::Item(_) => None,
    }
}

fn row_element(
    item: &MenuItem,
    reserve_icon: bool,
    selected: bool,
    selection: MenuSelection,
    compact: bool,
    dense: bool,
    on_select: Option<Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let density = if compact {
        geometry::Density::Compact
    } else if dense {
        geometry::Density::Dense
    } else {
        geometry::Density::Regular
    };
    let has_submenu = !item.submenu.is_empty();
    let text_color = if item.danger {
        p.alias_state_error_primary
    } else if item.disabled {
        p.alias_label_tertiary
    } else {
        p.alias_label_primary
    };
    let hover_fill = if item.danger {
        p.alias_interactive_bg_hover_danger
    } else {
        p.alias_interactive_bg_hover
    };
    let selected_fill = selection == MenuSelection::Fill && selected;
    let mut row = div()
        .id(ElementId::Name(format!("menu-item-{}", item.id).into()))
        .flex()
        .items_center()
        .gap(px(if compact { 5.0 } else { geometry::ITEM_GAP }))
        .w_full()
        .min_h(px(density.row_height()))
        .px(px(if compact {
            6.0
        } else {
            geometry::ITEM_PADDING_X
        }))
        .rounded(px(if compact { radius::SM } else { radius::MD }))
        .text_size(px(if compact {
            geometry::COMPACT_FONT_SIZE
        } else {
            geometry::FONT_SIZE
        }))
        .line_height(px(if compact {
            geometry::COMPACT_LINE_HEIGHT
        } else {
            geometry::LINE_HEIGHT
        }))
        .text_color(text_color)
        .when(selected_fill, |row| row.bg(p.alias_interactive_bg_hover));
    if item.disabled {
        row = row.opacity(0.4).cursor_not_allowed();
        if item.disabled_reason.is_some() {
            row = row.focusable().tab_index(0);
        }
    } else {
        row = row
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .hover(move |style| style.bg(hover_fill))
            .focus(move |style| style.bg(hover_fill));
    }
    if item.icon.is_some() || reserve_icon {
        row = row.child(
            div()
                .flex_none()
                .size(px(density.icon_size()))
                .flex()
                .items_center()
                .justify_center()
                .children(item.icon.map(|glyph| {
                    dsh_ui_prelude::icon(glyph)
                        .size(density.icon_size())
                        .color(if item.danger {
                            text_color
                        } else {
                            p.alias_menu_icon
                        })
                        .into_any_element()
                })),
        );
    }
    row = row.child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(item.label.clone()),
    );
    if let Some(shortcut) = &item.shortcut {
        row = row.child(
            div()
                .flex_none()
                .text_size(px(geometry::SHORTCUT_FONT_SIZE))
                .line_height(px(geometry::SHORTCUT_LINE_HEIGHT))
                .text_color(p.alias_label_caption)
                .child(shortcut_text(shortcut)),
        );
    }
    if selected && selection == MenuSelection::Check {
        row = row.child(IconCheckOutlineRegular(density.icon_size()));
    }
    if has_submenu {
        row = row.child(IconChevronRightOutlineRegular(density.icon_size()));
    }
    if !item.disabled
        && let Some(callback) = on_select.as_ref()
    {
        let key_id = item.id.clone();
        let key_callback = callback.clone();
        row = row.on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key_callback(&key_id, window, cx);
            }
        });
    }
    let id = item.id.clone();
    let activate = on_select.map(|callback| {
        let id = id.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            callback(&id, window, cx);
        }
    });
    if let Some(activate) = activate.filter(|_| !item.disabled) {
        row = row.on_click(activate);
    }
    row.into_any_element()
}

fn entries_elements(
    entries: &[MenuEntry],
    selected_ids: &HashSet<String>,
    selection: MenuSelection,
    compact: bool,
    dense: bool,
    contextual: bool,
    on_select: &Option<Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>>,
    cx: &App,
) -> Vec<AnyElement> {
    let columns = menu_icon_columns(entries, contextual);
    entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) => Some(row_element(
                item,
                columns.contains(entry.id()),
                selected_ids.contains(&item.id),
                selection,
                compact,
                dense,
                on_select.clone(),
                cx,
            )),
            _ => decoration(entry, compact, dense, cx),
        })
        .collect()
}

/// Enabled selectable row ids in visual order — the native equivalent of the
/// browser `button:not(:disabled)` list used by the keyboard walk.
pub fn enabled_menu_item_ids(entries: &[MenuEntry]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            // Explained disabled rows use aria-disabled in the browser rather than
            // the native disabled attribute, so they remain in the keyboard walk.
            MenuEntry::Item(item) if !item.disabled || item.disabled_reason.is_some() => {
                Some(item.id.clone())
            }
            _ => None,
        })
        .collect()
}

/// Props for one component-rendered menu row (`MenuItemButtonProps`).
pub struct MenuItemButton {
    pub label: String,
    pub shortcut: Option<MenuShortcut>,
    pub icon: Option<&'static str>,
    pub current: bool,
    pub disabled: bool,
    pub disabled_reason: Option<String>,
    pub danger: bool,
    pub separator_before: bool,
    pub on_select: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
}

impl MenuItemButton {
    pub fn new(
        label: impl Into<String>,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            shortcut: None,
            icon: None,
            current: false,
            disabled: false,
            disabled_reason: None,
            danger: false,
            separator_before: false,
            on_select: Rc::new(on_select),
        }
    }

    pub fn shortcut(mut self, shortcut: MenuShortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn icon(mut self, glyph: &'static str) -> Self {
        self.icon = Some(glyph);
        self
    }

    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    pub fn disabled(mut self, disabled: bool, reason: Option<String>) -> Self {
        self.disabled = disabled;
        self.disabled_reason = reason;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn separator_before(mut self, separator_before: bool) -> Self {
        self.separator_before = separator_before;
        self
    }
}

impl RenderOnce for MenuItemButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.theme().palette;
        let action = self.on_select.clone();
        let item = MenuItem {
            id: format!(
                "component-row-{:x}",
                Rc::as_ptr(&self.on_select) as *const () as usize
            ),
            label: self.label,
            disabled: self.disabled,
            shortcut: self.shortcut,
            icon: self.icon,
            danger: self.danger,
            submenu: Vec::new(),
            current: self.current,
            disabled_reason: self.disabled_reason,
        };
        let row = row_element(
            &item,
            false,
            false,
            MenuSelection::Check,
            false,
            false,
            Some(Rc::new(move |_, window, cx| action(window, cx))),
            cx,
        );
        if self.separator_before {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(geometry::SEPARATOR_HEIGHT))
                        .mx(px(geometry::SEPARATOR_MARGIN_X))
                        .my(px(geometry::SEPARATOR_MARGIN_Y))
                        .bg(p.alias_border_l2),
                )
                .child(row)
        } else {
            div().flex().flex_col().child(row)
        }
    }
}

impl IntoElement for MenuItemButton {
    type Element = Component<MenuItemButton>;

    fn into_element(self) -> Self::Element {
        Component::new(self)
    }
}

type SelectCallback = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;
type CloseCallback = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Anchored dropdown menu. Open state remains owner-controlled exactly as in
/// the React primitive; native portal anchoring is represented by GPUI's
/// absolutely positioned/deferred surface at integration sites.
pub struct Menu {
    open: bool,
    anchor: AnyElement,
    items: Vec<MenuEntry>,
    footer: Vec<MenuEntry>,
    children: Vec<AnyElement>,
    selected_ids: HashSet<String>,
    on_select: Option<SelectCallback>,
    on_close: Option<CloseCallback>,
    align: MenuAlign,
    side: MenuSide,
    portal: bool,
    compact: bool,
    dense: bool,
    contextual: bool,
    selection: MenuSelection,
    search: Option<MenuSearch>,
    max_visible_rows: Option<f32>,
    min_width: f32,
    phase: MenuPhase,
    /// Caller-owned stable identity for the card's animation state. GPUI keys
    /// element animation state by `ElementId`, so two simultaneously retained
    /// menus sharing one id would collide — the browser has no equivalent
    /// because CSS animations are per-element. Callers that can show more than
    /// one menu in the same window (nested context submenus, a retained
    /// dismissing menu beside its replacement) must supply a distinct id.
    surface_id: Option<ElementId>,
    host: PrimitiveHostFacts,
}

impl Menu {
    pub fn new(
        open: bool,
        anchor: AnyElement,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            open,
            anchor,
            items: Vec::new(),
            footer: Vec::new(),
            children: Vec::new(),
            selected_ids: HashSet::new(),
            on_select: None,
            on_close: Some(Rc::new(on_close)),
            align: MenuAlign::Start,
            side: MenuSide::Bottom,
            portal: false,
            compact: false,
            dense: false,
            contextual: false,
            selection: MenuSelection::Check,
            search: None,
            max_visible_rows: None,
            min_width: geometry::MIN_WIDTH,
            phase: MenuPhase::Enter,
            surface_id: None,
            host: PrimitiveHostFacts::default(),
        }
    }

    pub fn items(mut self, items: impl Into<Vec<MenuEntry>>) -> Self {
        self.items = items.into();
        self
    }

    pub fn footer(mut self, entries: impl Into<Vec<MenuEntry>>) -> Self {
        self.footer = entries.into();
        self
    }

    pub fn children(mut self, children: impl Into<Vec<AnyElement>>) -> Self {
        self.children = children.into();
        self
    }

    pub fn on_select(mut self, callback: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(callback));
        self
    }

    pub fn selected_id(mut self, id: Option<&str>) -> Self {
        if let Some(id) = id {
            self.selected_ids.insert(id.into());
        }
        self
    }

    pub fn selected_ids(mut self, ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.selected_ids.extend(ids.into_iter().map(Into::into));
        self
    }

    pub fn align(mut self, align: MenuAlign) -> Self {
        self.align = align;
        self
    }

    pub fn side(mut self, side: MenuSide) -> Self {
        self.side = side;
        self
    }

    pub fn portal(mut self, portal: bool) -> Self {
        self.portal = portal;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn dense(mut self, dense: bool) -> Self {
        self.dense = dense;
        self
    }

    pub fn contextual(mut self, contextual: bool) -> Self {
        self.contextual = contextual;
        self
    }

    pub fn selection(mut self, selection: MenuSelection) -> Self {
        self.selection = selection;
        self
    }

    pub fn search(mut self, search: Option<MenuSearch>) -> Self {
        self.search = search;
        self
    }

    pub fn max_visible_rows(mut self, rows: Option<f32>) -> Self {
        self.max_visible_rows = rows;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Lifecycle phase owned by the caller (`enter` while open, `dismiss` or
    /// `replace` for the retained context-menu fade). Non-contextual menus
    /// suppress it exactly like the oracle's `phase={contextual ? ... : undefined}`.
    pub fn phase(mut self, phase: MenuPhase) -> Self {
        self.phase = phase;
        self
    }

    /// Supply the stable animation-state identity described on the field.
    /// The same logical menu must keep one id across renders (a fresh id
    /// restarts the enter fade), while distinct simultaneous menus must not
    /// share one.
    pub fn surface_id(mut self, id: impl Into<ElementId>) -> Self {
        self.surface_id = Some(id.into());
        self
    }

    /// Supply host-resolved platform facts. Reduced motion is the only fact the
    /// card itself consumes; pointer and frame facts remain available to the
    /// integration owner rather than being guessed here.
    pub fn host_facts(mut self, host: PrimitiveHostFacts) -> Self {
        self.host = host;
        self
    }

    pub fn reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.host.reduced_motion = reduced_motion;
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.theme().palette;
        let anchor = self.anchor;
        if !self.open {
            return div().id("menu-root").flex().child(anchor);
        }
        let density = if self.compact {
            geometry::Density::Compact
        } else if self.dense {
            geometry::Density::Dense
        } else {
            geometry::Density::Regular
        };
        let mut rows = entries_elements(
            &self.items,
            &self.selected_ids,
            self.selection,
            self.compact,
            self.dense,
            self.contextual,
            &self.on_select,
            cx,
        );
        rows.extend(self.children);
        let footer_rows = entries_elements(
            &self.footer,
            &self.selected_ids,
            self.selection,
            self.compact,
            self.dense,
            self.contextual,
            &self.on_select,
            cx,
        );
        let visible_rows = self.max_visible_rows.unwrap_or(f32::INFINITY);
        let max_height = if visible_rows.is_finite() {
            visible_rows * density.row_height()
        } else {
            f32::INFINITY
        };
        let desired_min_width = self.min_width.max(if self.compact {
            geometry::COMPACT_MIN_WIDTH
        } else if self.search.is_some() {
            geometry::SEARCH_MIN_WIDTH
        } else {
            geometry::MIN_WIDTH
        });
        let (min_width, max_width) =
            geometry::width_bounds(f32::from(window.viewport_size().width), desired_min_width);
        let scrollable_max_height = geometry::scrollable_max_height(
            f32::from(window.viewport_size().height),
            self.host.menu_overlay_top(),
        )
        .max(0.0);
        let mut body = div()
            .flex()
            .flex_col()
            .flex_none()
            .min_w(px(min_width))
            .max_w(px(max_width))
            .max_h(px(scrollable_max_height))
            .p(px(geometry::CARD_PADDING))
            .rounded(px(if self.compact { radius::MD } else { radius::LG }))
            .bg(p.menu_surface_fill)
            .text_color(p.alias_label_primary)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1));
        if let Some(search) = &self.search {
            let value = search.value.clone();
            body = body.child(
                div()
                    .flex_none()
                    .mx(px(geometry::ITEM_PADDING_X))
                    .mb(px(4.))
                    .px(px(8.))
                    .h(px(30.))
                    .rounded(px(radius::SM))
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .text_color(if value.is_empty() {
                        p.alias_label_tertiary
                    } else {
                        p.alias_label_primary
                    })
                    .child(if value.is_empty() {
                        search.label.clone()
                    } else {
                        value
                    }),
            );
            if self.items.is_empty() {
                if let Some(empty) = &search.empty_message {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .min_h(px(density.row_height()))
                            .px(px(geometry::ITEM_PADDING_X))
                            .py(px(6.))
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(p.alias_label_secondary)
                            .child(empty.clone()),
                    );
                }
            }
        }
        let mut viewport = div()
            .id("menu-items-viewport")
            .flex()
            .flex_col()
            .min_h_0()
            .children(rows);
        if max_height.is_finite() {
            viewport = viewport.max_h(px(max_height));
        }
        body = body.child(viewport.overflow_y_scroll());
        if !footer_rows.is_empty() {
            let contextual_leading_separator =
                self.contextual && matches!(self.footer.first(), Some(MenuEntry::Separator(_)));
            let mut footer = div().flex_none().children(footer_rows);
            if !contextual_leading_separator {
                footer = footer
                    .mt(px(3.0))
                    .pt(px(3.0))
                    .border_t(px(geometry::FOOTER_BORDER_WIDTH))
                    .border_color(p.alias_border_l2);
            }
            body = body.child(footer);
        }
        let effective_phase = if self.contextual {
            match self.phase {
                MenuPhase::Open => MenuPhase::Enter,
                phase => phase,
            }
        } else {
            MenuPhase::Open
        };
        let surface_id: ElementId = match self.surface_id {
            Some(id) => id,
            None => ElementId::Name("menu-card".into()),
        };
        let body = menu_surface_motion_element(
            body,
            surface_id,
            effective_phase,
            self.host.reduced_motion,
        );
        let close = self.on_close.clone();
        let mut popup = div()
            .id("menu-popup")
            .absolute()
            .when(self.side == MenuSide::Bottom, |e| {
                e.top_full().mt(px(geometry::ANCHOR_GAP))
            })
            .when(self.side == MenuSide::Top, |e| {
                e.bottom_full().mb(px(geometry::ANCHOR_GAP))
            })
            .when(self.side == MenuSide::Right, |e| {
                e.left_full().ml(px(geometry::ANCHOR_GAP))
            })
            .when(self.align == MenuAlign::End, |e| e.right_0())
            .when(
                self.align == MenuAlign::Start && self.side != MenuSide::Right,
                |e| e.left_0(),
            )
            .child(body);
        if self.contextual {
            if let Some(close) = close {
                popup = popup.on_mouse_down(MouseButton::Right, move |_, window, cx| {
                    close(window, cx);
                });
            }
        }
        let close_on_key = self.on_close.clone();
        div()
            .id("menu-root")
            .relative()
            .flex()
            .on_key_down(move |event, window, cx| {
                let modifiers = event.keystroke.modifiers;
                if event.keystroke.key == "escape"
                    && !event.is_held
                    && !modifiers.shift
                    && !modifiers.control
                    && !modifiers.alt
                    && !modifiers.platform
                {
                    if let Some(close) = &close_on_key {
                        window.prevent_default();
                        cx.stop_propagation();
                        close(window, cx);
                    }
                }
            })
            .child(anchor)
            .child(popup)
    }
}

impl IntoElement for Menu {
    type Element = Component<Menu>;

    fn into_element(self) -> Self::Element {
        Component::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_columns_reset_at_separators_and_only_contextual() {
        let entries = vec![
            MenuEntry::item("a", "A"),
            MenuEntry::separator("s"),
            MenuEntry::Item(MenuItem {
                icon: Some("copy-outline"),
                ..MenuItem::new("b", "B")
            }),
            MenuEntry::item("c", "C"),
        ];
        assert!(menu_icon_columns(&entries, false).is_empty());
        let aligned = menu_icon_columns(&entries, true);
        assert!(!aligned.contains("a"));
        assert!(aligned.contains("b"));
        assert!(aligned.contains("c"));
    }

    #[test]
    fn arrow_walk_matches_browser_wrapping_and_resume_rules() {
        let mut keys = MenuKeyboardModel::default();
        assert_eq!(keys.step("arrowdown", 3, None, false), Some(0));
        assert_eq!(keys.step("arrowdown", 3, None, false), Some(1));
        assert_eq!(keys.step("arrowup", 3, Some(1), false), Some(0));
        assert_eq!(keys.step("arrowup", 3, Some(0), false), Some(2));
        assert_eq!(keys.step("home", 3, Some(2), false), Some(0));
        assert_eq!(keys.step("end", 3, Some(0), false), Some(2));
        assert_eq!(keys.step("home", 3, None, true), None);
    }

    #[test]
    fn tab_settles_or_leaves_like_the_composer_contract() {
        let mut keys = MenuKeyboardModel::default();
        assert_eq!(keys.tab(true, Some(true)), MenuTabAction::CloseAndRefocus);
        assert_eq!(keys.tab(false, Some(true)), MenuTabAction::ActivateFocused);
        assert!(keys.selecting_with_tab);
        keys.finish_tab_selection();
        assert_eq!(keys.tab(false, Some(false)), MenuTabAction::CloseAndRefocus);
        assert_eq!(keys.tab(false, None), MenuTabAction::FocusFirstRow);
    }

    #[test]
    fn explained_disabled_rows_join_the_walk_and_clear_button_home_end_is_menu_owned() {
        let entries = vec![
            MenuEntry::Item(MenuItem {
                disabled: true,
                disabled_reason: Some("Unavailable".into()),
                ..MenuItem::new("explained", "Explained")
            }),
            MenuEntry::Item(MenuItem {
                disabled: true,
                ..MenuItem::new("plain-disabled", "Plain")
            }),
            MenuEntry::item("enabled", "Enabled"),
        ];
        assert_eq!(enabled_menu_item_ids(&entries), ["explained", "enabled"]);

        let mut keys = MenuKeyboardModel::default();
        assert_eq!(
            keys.step_with_search_focus("home", 2, None, MenuSearchFocus::Input),
            None
        );
        assert_eq!(
            keys.step_with_search_focus("home", 2, None, MenuSearchFocus::ClearButton),
            Some(0)
        );
    }

    #[test]
    fn escape_rejects_modifiers_and_repeats_like_the_browser_listener() {
        assert!(menu_escape_closes(
            "escape", false, false, false, false, false
        ));
        assert!(!menu_escape_closes(
            "escape", true, false, false, false, false
        ));
        assert!(!menu_escape_closes(
            "escape", false, true, false, false, false
        ));
        assert!(!menu_escape_closes(
            "escape", false, false, true, false, false
        ));
        assert!(!menu_escape_closes(
            "escape", false, false, false, true, false
        ));
        assert!(!menu_escape_closes(
            "escape", false, false, false, false, true
        ));
    }
}
