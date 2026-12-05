//! Oracle-exact trigger-menu projection and native GPUI presentation.
//!
//! The projection keeps the browser MenuView's semantic decisions testable
//! without a renderer: empty ready groups vanish, pending groups keep stale
//! rows, only empty pending groups skeleton, contiguous sections head rows,
//! localized labels carry their command-name alias, and source breadcrumbs
//! stay outside the scrollable option list.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::gpui::AnimationExt;
use dsh_ui_prelude::gpui::{
    Animation, AnyElement, App, Bounds, FontWeight, HitboxBehavior, Hsla, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, SharedString, Window,
    canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, relative, size,
};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::theme::Appearance;
use dsh_ui_prelude::{ActiveTheme, Localize, icon};

use super::{InputTriggerCrumb, MenuGroupStatus, MenuState, PickAction};

/// Design maximum of the browser menu.
pub const MENU_MAX_HEIGHT: f32 = 400.0;
/// Conversation-header clearing margin used by the browser menu.
pub const MENU_TOP_MARGIN: f32 = 84.0;

/// Clamp a bottom-anchored overlay exactly as `useAnchoredMaxHeight` does:
/// its bottom edge is fixed, so only the space above it can constrain height.
pub fn anchored_max_height(anchor_bottom: f32, cap: f32, margin: f32) -> f32 {
    cap.min((anchor_bottom - margin).max(0.0))
}

/// DOM-compatible option id used by the browser combobox contract.
pub fn option_id(source: &str, index: usize) -> String {
    format!("dsh-slash-option-{source}-{index}")
}

/// Localized copy of one menu render.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuCopy {
    pub loading: String,
    pub drill_aria: String,
    pub drill_hint: String,
    pub drill_key: String,
    pub crumbs_aria: String,
    pub suggestions_aria: String,
}

impl TriggerMenuCopy {
    /// Resolve the slash.menu namespace through the installed GPUI catalog;
    /// unknown source names intentionally remain verbatim, as in the oracle.
    pub fn new(cx: &App) -> Self {
        Self {
            loading: cx.t("slash.menu", "loading").to_string(),
            drill_aria: cx.t("slash.menu", "drill.aria").to_string(),
            drill_hint: cx.t("slash.menu", "drill.hint").to_string(),
            drill_key: cx.t("slash.menu", "drill.key").to_string(),
            crumbs_aria: cx.t("slash.menu", "crumbs.aria").to_string(),
            suggestions_aria: cx.t("slash.menu", "suggestions.aria").to_string(),
        }
    }
}

/// One crumb in a source header.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuCrumbView {
    pub source: String,
    pub index: usize,
    pub label: String,
    pub current: bool,
}

/// One source breadcrumb header. It is pinned outside the scrollable listbox.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuCrumbsView {
    pub source: String,
    pub aria_label: String,
    pub crumbs: Vec<TriggerMenuCrumbView>,
}

/// One rendered candidate row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuRowView {
    pub source: String,
    pub index: usize,
    pub id: String,
    pub label: String,
    pub alias: Option<String>,
    pub description: Option<String>,
    pub icon: Option<super::InputTriggerCandidateIcon>,
    pub drill: bool,
    pub active: bool,
    /// Section heading when this row starts a contiguous section run.
    pub section_start: Option<String>,
}

/// Visible state of one source group.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuGroupView {
    pub source: String,
    pub title: Option<String>,
    pub skeleton: bool,
    pub rows: Vec<TriggerMenuRowView>,
}

/// Complete semantic menu projection; `open == false` renders nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerMenuViewModel {
    pub open: bool,
    pub active_descendant: Option<String>,
    pub groups: Vec<TriggerMenuGroupView>,
    pub headers: Vec<TriggerMenuCrumbsView>,
    pub suggestions_aria: String,
}

impl TriggerMenuViewModel {
    /// Index of the highlighted option among the scroll viewport's children.
    pub fn active_scroll_item(&self) -> Option<usize> {
        self.viewport_items()
            .position(|item| matches!(item, ViewportItem::Row(row) if row.active))
    }

    fn viewport_items(&self) -> impl Iterator<Item = ViewportItem<'_>> {
        self.groups.iter().flat_map(|group| {
            group
                .title
                .as_deref()
                .map(ViewportItem::Group)
                .into_iter()
                .chain(
                    group
                        .skeleton
                        .then_some([0.32, 0.48])
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .map(|(index, width)| ViewportItem::Skeleton(&group.source, index, width)),
                )
                .chain(group.rows.iter().flat_map(|row| {
                    row.section_start
                        .as_deref()
                        .map(|label| ViewportItem::Section(label, row.index > 0))
                        .into_iter()
                        .chain(std::iter::once(ViewportItem::Row(row)))
                }))
        })
    }
}

enum ViewportItem<'a> {
    Group(&'a str),
    Section(&'a str, bool),
    Skeleton(&'a str, usize, f32),
    Row(&'a TriggerMenuRowView),
}

fn skeleton_opacity(progress: f32) -> f32 {
    dsh_ui_prelude::metrics::states::skeleton_opacity(progress)
}

/// Project the reducer and header stores through the same rules as MenuView.
/// `group_title` is the localization lookup for a source name; returning the
/// source itself preserves the oracle's unknown-key fallback.
pub fn project_trigger_menu(
    state: &MenuState,
    headers: &BTreeMap<String, Vec<InputTriggerCrumb>>,
    copy: &TriggerMenuCopy,
    mut group_title: impl FnMut(&str) -> String,
) -> TriggerMenuViewModel {
    if !state.open {
        return TriggerMenuViewModel {
            open: false,
            active_descendant: None,
            groups: Vec::new(),
            headers: Vec::new(),
            suggestions_aria: copy.suggestions_aria.clone(),
        };
    }
    let active_descendant = state
        .highlight
        .as_ref()
        .map(|highlight| option_id(&highlight.source, highlight.index));
    let headers = state
        .groups
        .iter()
        .filter_map(|group| {
            let trail = headers.get(&group.source)?;
            Some(TriggerMenuCrumbsView {
                source: group.source.clone(),
                aria_label: copy.crumbs_aria.clone(),
                crumbs: trail
                    .iter()
                    .enumerate()
                    .map(|(index, crumb)| TriggerMenuCrumbView {
                        source: group.source.clone(),
                        index,
                        label: crumb.label.clone(),
                        current: crumb.current,
                    })
                    .collect(),
            })
        })
        .collect();
    let groups = state
        .groups
        .iter()
        .filter(|group| !(group.status == MenuGroupStatus::Ready && group.items.is_empty()))
        .map(|group| {
            let sectioned = group.items.iter().any(|item| item.section.is_some());
            let title = (!sectioned && group.show_group_title).then(|| group_title(&group.source));
            let skeleton = group.status == MenuGroupStatus::Pending && group.items.is_empty();
            let mut rows = Vec::new();
            if !skeleton {
                for (index, item) in group.items.iter().enumerate() {
                    let active = state.highlight.as_ref().is_some_and(|highlight| {
                        highlight.source == group.source && highlight.index == index
                    });
                    let section_start = item.section.as_ref().filter(|section| {
                        index == 0
                            || group
                                .items
                                .get(index - 1)
                                .and_then(|previous| previous.section.as_ref())
                                != Some(*section)
                    });
                    rows.push(TriggerMenuRowView {
                        source: group.source.clone(),
                        index,
                        id: option_id(&group.source, index),
                        label: item.display_label().to_string(),
                        alias: item.needs_alias().then(|| item.name.clone()),
                        description: item.description.clone(),
                        icon: item.icon,
                        drill: item.drill,
                        active,
                        section_start: section_start.cloned(),
                    });
                }
            }
            TriggerMenuGroupView {
                source: group.source.clone(),
                title,
                skeleton,
                rows,
            }
        })
        .collect();
    TriggerMenuViewModel {
        open: true,
        active_descendant,
        groups,
        headers,
        suggestions_aria: copy.suggestions_aria.clone(),
    }
}

/// Pick/hover callbacks supplied by the composer-owned controller adapter.
#[derive(Clone)]
pub struct TriggerMenuActions {
    pub pick: Rc<dyn Fn(String, usize, PickAction, &mut Window, &mut App)>,
    pub crumb: Rc<dyn Fn(String, usize, &mut Window, &mut App)>,
    pub hover: Rc<dyn Fn(String, usize, &mut Window, &mut App)>,
}

impl TriggerMenuActions {
    pub fn new(
        pick: impl Fn(String, usize, PickAction, &mut Window, &mut App) + 'static,
        crumb: impl Fn(String, usize, &mut Window, &mut App) + 'static,
        hover: impl Fn(String, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            pick: Rc::new(pick),
            crumb: Rc::new(crumb),
            hover: Rc::new(hover),
        }
    }
}

fn glyph_name(icon: super::InputTriggerCandidateIcon) -> &'static str {
    match icon {
        super::InputTriggerCandidateIcon::File => "browse-outline",
        super::InputTriggerCandidateIcon::Folder => "folder-close",
        super::InputTriggerCandidateIcon::Session => "chat-lines-outline",
        super::InputTriggerCandidateIcon::Glyph(name) => name,
    }
}

fn overflow_hint_bounds(
    bounds: Bounds<Pixels>,
    remaining_scroll: Pixels,
) -> Option<Bounds<Pixels>> {
    if remaining_scroll <= px(1.0) || bounds.size.width <= px(18.0) {
        return None;
    }
    let bottom = bounds.bottom() - px(4.0);
    let top = (bottom - px(16.0)).max(bounds.top() + px(4.0));
    (bottom > top).then(|| Bounds {
        origin: point(bounds.left() + px(4.0), top),
        size: size(bounds.size.width - px(18.0), bottom - top),
    })
}

#[derive(Clone, Default)]
pub struct TriggerMenuScroll {
    handle: ScrollHandle,
    drag_offset: Rc<Cell<Option<Pixels>>>,
    active_descendant: Rc<RefCell<Option<String>>>,
}

impl TriggerMenuScroll {
    pub fn reveal_active(&self, model: &TriggerMenuViewModel) {
        let mut previous = self.active_descendant.borrow_mut();
        if *previous != model.active_descendant {
            previous.clone_from(&model.active_descendant);
            if let Some(index) = model.active_scroll_item() {
                self.handle.scroll_to_item(index);
            }
        }
    }
}

fn scrollbar_thumb(
    viewport: Bounds<Pixels>,
    max: Pixels,
    offset: Pixels,
) -> Option<(Bounds<Pixels>, Pixels, Pixels)> {
    let track_top = viewport.top() + px(12.0);
    let track_height = viewport.size.height - px(24.0);
    if max <= px(1.0) || track_height <= px(8.0) {
        return None;
    }
    let height = (track_height * (viewport.size.height / (viewport.size.height + max)))
        .clamp(px(8.0), track_height);
    let travel = track_height - height;
    let top = track_top + travel * (-offset / max).clamp(0.0, 1.0);
    Some((
        Bounds {
            origin: point(viewport.right() - px(6.0), top),
            size: size(px(6.0), height),
        },
        track_top,
        travel,
    ))
}

/// Render the semantic menu projection with the oracle's native measurements.
/// The caller owns anchoring; the returned element is the edge-to-edge menu
/// surface normally installed in the composer overlay seat.
pub fn render_trigger_menu(
    model: &TriggerMenuViewModel,
    copy: &TriggerMenuCopy,
    actions: TriggerMenuActions,
    max_height: f32,
    scroll: TriggerMenuScroll,
    cx: &App,
) -> Option<AnyElement> {
    if !model.open {
        return None;
    }
    let theme = cx.theme();
    let p = theme.palette;
    let mut surface = div()
        .flex()
        .flex_col()
        .w_full()
        .max_h(px(max_height))
        .overflow_hidden()
        .p(px(4.0))
        .rounded(px(radius::LG))
        .backdrop_filter(px(40.0), 1.5)
        .bg(if cfg!(target_arch = "wasm32") {
            p.menu_surface_fill
        } else {
            p.alias_bg_base
        })
        .shadow(theme.elevation_prominent(match theme.appearance {
            Appearance::Light => p.alias_border_l1,
            Appearance::Dark => p.alias_border_l3,
        }));

    #[cfg(not(target_arch = "wasm32"))]
    {
        surface = surface.child(
            div()
                .absolute()
                .size_full()
                .top_0()
                .left_0()
                .rounded(px(radius::LG))
                .bg(p.specific_menu),
        );
    }
    for header in &model.headers {
        let mut trail = div()
            .flex_none()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(2.0))
            .px(px(3.0))
            .pt(px(3.0))
            .pb(px(5.0))
            .mb(px(2.0))
            .border_b(px(0.5))
            .border_color(p.alias_border_l1);
        for crumb in &header.crumbs {
            if crumb.index > 0 {
                trail = trail.child(
                    div()
                        .flex_none()
                        .text_color(p.alias_menu_icon)
                        .child(icon("chevron-right-outline").size(10.0)),
                );
            }
            let on_crumb = actions.crumb.clone();
            let source = crumb.source.clone();
            let index = crumb.index;
            let current = crumb.current;
            trail = trail.child(
                div()
                    .id(SharedString::from(format!(
                        "trigger-crumb-{}-{index}",
                        crumb.source
                    )))
                    .flex_none()
                    .max_w(relative(0.4))
                    .truncate()
                    .whitespace_nowrap()
                    .px(px(5.0))
                    .py(px(2.0))
                    .rounded(px(radius::SM))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(if current {
                        p.alias_label_primary
                    } else {
                        p.alias_label_tertiary
                    })
                    .when(!current, |element| {
                        dsh_ui_prelude::hover_fade::fade_bg_detached(
                            element,
                            format!("trigger-crumb-fade-{}-{index}", crumb.source),
                            dsh_ui_prelude::gpui::transparent_black(),
                            p.alias_interactive_bg_hover.into(),
                            100,
                        )
                        .cursor_pointer()
                        .hover(move |style| style.text_color(p.alias_label_primary))
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        if !current {
                            on_crumb(source.clone(), index, window, cx);
                        }
                    })
                    .child(crumb.label.clone()),
            );
        }
        surface = surface.child(trail);
    }

    let mut viewport = div()
        .id("trigger-menu-listbox")
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll.handle);

    for item in model.viewport_items() {
        let row = match item {
            ViewportItem::Group(title) => {
                viewport = viewport.child(
                    div()
                        .px(px(8.0))
                        .py(px(6.0))
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(p.alias_label_tertiary)
                        .child(title.to_owned()),
                );
                continue;
            }
            ViewportItem::Skeleton(source, index, width) => {
                let bar = div()
                    .h(px(18.0))
                    .w(relative(width))
                    .rounded(px(radius::XS))
                    .bg(p.alias_bg_skeleton)
                    .with_animation(
                        (
                            SharedString::from(format!("trigger-skeleton-{source}")),
                            index,
                        ),
                        Animation::new(Duration::from_secs(2)).repeat(),
                        |bar, progress| bar.opacity(skeleton_opacity(progress)),
                    );
                viewport = viewport.child(div().min_h(px(34.0)).px(px(8.0)).py(px(6.0)).child(bar));
                continue;
            }
            ViewportItem::Section(section, spaced) => {
                viewport = viewport.child(
                    div()
                        .flex_none()
                        .min_h(px(30.0))
                        .px(px(8.0))
                        .pt(px(5.0))
                        .pb(px(2.0))
                        .when(spaced, |heading| heading.mt(px(3.0)))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_tertiary)
                        .child(section.to_owned()),
                );
                continue;
            }
            ViewportItem::Row(row) => row,
        };
        let active = row.active;
        let pick = actions.pick.clone();
        let hover = actions.hover.clone();
        let drill_pick = actions.pick.clone();
        let source = row.source.clone();
        let hover_source = row.source.clone();
        let drill_source = row.source.clone();
        let index = row.index;
        let mut element = div()
            .id(SharedString::from(row.id.clone()))
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(34.0))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .when(active, |element| element.bg(p.alias_interactive_bg_hover))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                pick(source.clone(), index, PickAction::Pick, window, cx);
            })
            .on_mouse_move(move |_, window, cx| {
                if !active {
                    hover(hover_source.clone(), index, window, cx);
                }
            });

        if let Some(row_icon) = row.icon {
            element = element.child(
                div()
                    .flex_none()
                    .size(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.alias_menu_icon)
                    .child(icon(glyph_name(row_icon)).size(14.0)),
            );
        }
        element = element.child(
            div()
                .flex_none()
                .max_w(relative(0.4))
                .truncate()
                .whitespace_nowrap()
                .child(row.label.clone()),
        );
        if let Some(alias) = &row.alias {
            element = element.child(
                div()
                    .flex_none()
                    .max_w(relative(0.2))
                    .truncate()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(alias.clone()),
            );
        }
        if let Some(description) = &row.description {
            // Right-aligned like the oracle, but an overflowing description
            // keeps its start and ellipsizes its end.
            element = element.child(
                div().flex_1().min_w_0().flex().justify_end().child(
                    div()
                        .min_w_0()
                        .truncate()
                        .whitespace_nowrap()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(description.clone()),
                ),
            );
        }
        if row.drill {
            let mut trailing = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(3.0))
                .ml_auto();
            if active {
                trailing = trailing
                    .child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(16.0))
                            .whitespace_nowrap()
                            .text_color(p.alias_label_caption)
                            .child(copy.drill_hint.clone()),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .rounded(px(radius::XS))
                            .bg(p.alias_interactive_bg_hover)
                            .text_size(px(10.0))
                            .line_height(px(16.0))
                            .text_color(p.alias_label_caption)
                            .child(copy.drill_key.clone()),
                    );
            }
            trailing = trailing.child(
                div()
                    .id(SharedString::from(format!(
                        "trigger-drill-{}-{index}",
                        row.source
                    )))
                    .flex_none()
                    .size(px(18.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::XS))
                    .text_color(p.alias_menu_icon)
                    .hover(move |style| {
                        style
                            .bg(p.alias_interactive_bg_hover)
                            .text_color(p.alias_label_primary)
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        drill_pick(drill_source.clone(), index, PickAction::Drill, window, cx);
                    })
                    .child(icon("chevron-right-outline").size(12.0)),
            );
            element = element.child(trailing);
        }
        viewport = viewport.child(element);
    }

    let color = Hsla::from(p.specific_menu);
    let hint_scroll = scroll.handle.clone();
    let overflow_hint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            if let Some(bounds) = overflow_hint_bounds(
                bounds,
                hint_scroll.max_offset().height + hint_scroll.offset().y,
            ) {
                window.paint_quad(fill(
                    bounds,
                    linear_gradient(
                        180.0,
                        linear_color_stop(color.alpha(0.0), 0.0),
                        linear_color_stop(color, 1.0),
                    ),
                ));
            }
        },
    )
    .absolute()
    .inset_0();
    let scrollbar = canvas(
        {
            let handle = scroll.handle.clone();
            move |_, window, _| {
                let max = handle.max_offset().height;
                let (thumb, track_top, travel) =
                    scrollbar_thumb(handle.bounds(), max, handle.offset().y)?;
                let hitbox = window.insert_hitbox(thumb, HitboxBehavior::BlockMouseExceptScroll);
                Some((hitbox, track_top, travel, max))
            }
        },
        move |_, rail, window, _| {
            let Some((hitbox, track_top, travel, max)) = rail else {
                return;
            };
            let hovered = hitbox.is_hovered(window);
            let drag_offset = scroll.drag_offset.clone();
            let active = drag_offset.get().is_some();
            let color = if active || hovered {
                p.alias_scrollbar_hover_l2
            } else {
                p.alias_scrollbar_bg_l2
            };
            let thumb = hitbox.bounds;
            window.paint_quad(
                fill(
                    Bounds {
                        origin: point(thumb.left() + px(2.0), thumb.top() + px(2.0)),
                        size: size(px(2.0), thumb.size.height - px(4.0)),
                    },
                    color,
                )
                .corner_radii(px(1.0)),
            );
            let press_drag = drag_offset.clone();
            let press_hitbox = hitbox.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble()
                    && event.button == MouseButton::Left
                    && press_hitbox.is_hovered(window)
                {
                    press_drag.set(Some(event.position.y - thumb.top()));
                    cx.stop_propagation();
                    window.refresh();
                }
            });
            let move_drag = drag_offset.clone();
            let handle = scroll.handle;
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                if let Some(grab) = move_drag.get() {
                    if event.dragging() && travel > px(0.0) {
                        let progress =
                            ((event.position.y - grab - track_top) / travel).clamp(0.0, 1.0);
                        handle.set_offset(point(px(0.0), -(max * progress)));
                        cx.stop_propagation();
                        window.refresh();
                    } else if !event.dragging() {
                        move_drag.set(None);
                        window.refresh();
                    }
                } else if hovered != hitbox.is_hovered(window) {
                    window.refresh();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble()
                    && event.button == MouseButton::Left
                    && drag_offset.take().is_some()
                {
                    cx.stop_propagation();
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .inset_0();
    Some(
        surface
            .child(viewport)
            .child(overflow_hint)
            .child(scrollbar)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u141b::{
        InputTriggerCandidate, InputTriggerCandidateIcon, MENU_CLOSED, MenuEvent, TokenSpan,
        TriggerChar, TriggerHit, TriggerPosition, menu_reduce, seed_groups,
    };

    #[test]
    fn skeleton_fades_out_then_in_and_holds_at_full_opacity() {
        for (progress, opacity) in [
            (0.0, 1.0),
            (0.2, 0.8),
            (0.4, 0.6),
            (0.6, 0.8),
            (0.8, 1.0),
            (1.0, 1.0),
        ] {
            assert!((skeleton_opacity(progress) - opacity).abs() < 1e-6);
        }
    }

    #[test]
    fn overflow_hint_reserves_the_scrollbar_rail_and_hides_at_the_end() {
        let menu = Bounds {
            origin: point(px(421.0), px(84.0)),
            size: size(px(712.0), px(304.0)),
        };
        let hint = overflow_hint_bounds(menu, px(39.0)).unwrap();
        assert_eq!(hint.origin, point(px(425.0), px(368.0)));
        assert_eq!(hint.size, size(px(694.0), px(16.0)));
        assert_eq!(overflow_hint_bounds(menu, px(1.0)), None);
        assert_eq!(overflow_hint_bounds(menu, px(0.0)), None);
    }

    #[test]
    fn scrollbar_thumb_uses_the_inset_track_and_reaches_both_ends() {
        let viewport = Bounds {
            origin: point(px(425.0), px(88.0)),
            size: size(px(704.0), px(296.0)),
        };
        let (start, track_top, travel) = scrollbar_thumb(viewport, px(39.0), px(0.0)).unwrap();
        let (end, _, _) = scrollbar_thumb(viewport, px(39.0), px(-39.0)).unwrap();
        assert_eq!(track_top, px(100.0));
        assert_eq!(start.origin, point(px(1123.0), px(100.0)));
        assert_eq!(start.size.width, px(6.0));
        assert_eq!(end.top(), start.top() + travel);
        assert_eq!(scrollbar_thumb(viewport, px(0.0), px(0.0)), None);
    }

    fn copy() -> TriggerMenuCopy {
        TriggerMenuCopy {
            loading: "Loading…".into(),
            drill_aria: "Browse folder".into(),
            drill_hint: "Browse folder".into(),
            drill_key: "Tab".into(),
            crumbs_aria: "Folder navigation".into(),
            suggestions_aria: "Trigger suggestions".into(),
        }
    }

    fn hit() -> TriggerHit {
        TriggerHit {
            trigger: TriggerChar::At,
            query: String::new(),
            quoted: false,
            position: TriggerPosition::Leading,
            span: TokenSpan {
                start: 0,
                end: 0,
                draft_rev: 0,
            },
        }
    }

    fn item(name: &str) -> InputTriggerCandidate {
        InputTriggerCandidate::new(name)
    }

    #[test]
    fn projection_sections_alias_active_and_active_descendant_match_menu_view() {
        let mut state = seed_groups(&MENU_CLOSED, &[("reference".into(), true)]);
        state = menu_reduce(&state, MenuEvent::Hit(Some(hit())));
        let first = InputTriggerCandidate {
            label: Some("Design notes".into()),
            description: Some("docs".into()),
            icon: Some(InputTriggerCandidateIcon::File),
            section: Some("Files".into()),
            ..item("design")
        };
        let second = InputTriggerCandidate {
            section: Some("Files".into()),
            drill: true,
            ..item("folder")
        };
        state = menu_reduce(
            &state,
            MenuEvent::SourceSettled {
                generation: 1,
                source: "reference".into(),
                items: vec![first, second],
            },
        );
        let model =
            project_trigger_menu(&state, &BTreeMap::new(), &copy(), |source| match source {
                "reference" => "References".into(),
                unknown => unknown.into(),
            });
        assert!(model.open);
        assert_eq!(
            model.active_descendant.as_deref(),
            Some("dsh-slash-option-reference-0")
        );
        assert_eq!(model.groups.len(), 1);
        assert_eq!(model.active_scroll_item(), Some(1));
        assert_eq!(model.groups[0].title, None);
        assert_eq!(model.groups[0].rows.len(), 2);
        assert_eq!(model.groups[0].rows[0].label, "Design notes");
        assert_eq!(model.groups[0].rows[0].alias.as_deref(), Some("design"));
        assert_eq!(
            model.groups[0].rows[0].section_start.as_deref(),
            Some("Files")
        );
        assert_eq!(model.groups[0].rows[1].section_start, None);
        assert!(model.groups[0].rows[1].drill);
    }

    #[test]
    fn projection_pending_retained_rows_skeletons_and_empty_ready_groups() {
        let mut state = seed_groups(
            &MENU_CLOSED,
            &[
                ("one".into(), true),
                ("two".into(), true),
                ("empty".into(), true),
            ],
        );
        state = menu_reduce(&state, MenuEvent::Hit(Some(hit())));
        state = menu_reduce(
            &state,
            MenuEvent::SourceSettled {
                generation: 1,
                source: "one".into(),
                items: vec![item("kept")],
            },
        );
        state = menu_reduce(
            &state,
            MenuEvent::SourceSettled {
                generation: 1,
                source: "empty".into(),
                items: Vec::new(),
            },
        );
        let settled =
            project_trigger_menu(&state, &BTreeMap::new(), &copy(), |source| source.into());
        assert_eq!(settled.groups.len(), 2);
        assert!(settled.groups.iter().all(|group| group.source != "empty"));

        state = menu_reduce(&state, MenuEvent::Hit(Some(hit())));
        let model = project_trigger_menu(&state, &BTreeMap::new(), &copy(), |source| source.into());
        assert_eq!(model.groups.len(), 3);
        assert_eq!(model.groups[0].source, "one");
        assert!(!model.groups[0].skeleton);
        assert_eq!(model.groups[0].rows[0].label, "kept");
        assert_eq!(model.groups[0].title.as_deref(), Some("one"));
        assert_eq!(model.groups[1].source, "two");
        assert!(model.groups[1].skeleton);
        assert_eq!(model.groups[2].source, "empty");
        assert!(model.groups[2].skeleton);
    }

    #[test]
    fn projection_headers_stay_in_source_order_and_mark_current_crumb() {
        let mut state = seed_groups(&MENU_CLOSED, &[("reference".into(), true)]);
        state = menu_reduce(&state, MenuEvent::Hit(Some(hit())));
        let mut headers = BTreeMap::new();
        headers.insert(
            "reference".to_string(),
            vec![
                InputTriggerCrumb {
                    label: "workspace".into(),
                    value: "workspace".into(),
                    current: false,
                },
                InputTriggerCrumb {
                    label: "src".into(),
                    value: "src".into(),
                    current: true,
                },
            ],
        );
        let model = project_trigger_menu(&state, &headers, &copy(), |source| source.into());
        assert_eq!(model.headers.len(), 1);
        assert_eq!(model.headers[0].crumbs.len(), 2);
        assert!(!model.headers[0].crumbs[0].current);
        assert!(model.headers[0].crumbs[1].current);
    }

    #[test]
    fn anchored_height_clamps_like_the_browser_hook() {
        assert_eq!(
            anchored_max_height(800.0, MENU_MAX_HEIGHT, MENU_TOP_MARGIN),
            400.0
        );
        assert_eq!(
            anchored_max_height(200.0, MENU_MAX_HEIGHT, MENU_TOP_MARGIN),
            116.0
        );
        assert_eq!(
            anchored_max_height(20.0, MENU_MAX_HEIGHT, MENU_TOP_MARGIN),
            0.0
        );
    }
}
