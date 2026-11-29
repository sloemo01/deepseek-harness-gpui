//! Exact collapsed workspace rail from `rows/WorkspaceBrowser.tsx` and
//! `rows/WorkspaceBrowser.module.css`.
//!
//! The rail is intentionally not a compressed tree: Workspace and Session rows
//! are wide-only. The collapsed region carries the Add Workspace control in
//! the section header, then the standalone Search control, each a 36×36px
//! 12px-radius button with an 18px oracle glyph and the oracle tooltip bubble.
//! The always-mounted empty list seat keeps the region's flex geometry.

use std::rc::Rc;

use dsh_ui_prelude::gpui::{self, AnyElement, App, SharedString, Window, div, prelude::*, px};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

/// Rail control box edge, in pixels.
pub const RAIL_CONTROL_SIZE: f32 = 36.0;
/// Vertical rhythm between rail entries, in pixels.
pub const RAIL_ENTRY_GAP: f32 = 12.0;
/// Oracle rail glyph size, in pixels.
pub const RAIL_ICON_SIZE: f32 = 18.0;

/// One rail control in top-down oracle order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollapsedRailControl {
    AddWorkspace,
    Search,
}

/// Top-down rail controls. Add Workspace is absent when the composition has
/// no directory-flow picking affordance; Search is always present.
pub fn collapsed_rail_controls(directory_flow_available: bool) -> Vec<CollapsedRailControl> {
    let mut controls = Vec::with_capacity(2);
    if directory_flow_available {
        controls.push(CollapsedRailControl::AddWorkspace);
    }
    controls.push(CollapsedRailControl::Search);
    controls
}

/// Whether Workspace or Session title rows appear in the collapsed rail.
/// The oracle never compresses them into the 56px column.
pub const fn collapsed_rail_shows_workspace_rows() -> bool {
    false
}

/// Locale/owner supplied rail copy and platform-formatted shortcut keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollapsedRailCopy {
    /// Tooltip and accessible label of Add Workspace.
    pub add_workspace: SharedString,
    /// Tooltip text of Search.
    pub search: SharedString,
    /// Accessible label of Search (`search.sessions.aria` in the oracle).
    pub search_aria: SharedString,
    pub add_workspace_shortcut: Rc<Vec<SharedString>>,
    pub search_shortcut: Rc<Vec<SharedString>>,
}

/// Intent raised by a rail control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollapsedRailAction {
    AddWorkspace,
    Search,
}

pub type CollapsedRailHandler = Rc<dyn Fn(CollapsedRailAction, &mut Window, &mut App)>;

#[derive(Clone)]
struct RailTooltip {
    label: SharedString,
    shortcut_keys: Rc<Vec<SharedString>>,
}

fn shortcut_keycaps(keys: &[SharedString], cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let joined = keys.iter().any(|key| key.as_ref() == "+");
    let mut row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .text_size(px(11.0))
        .line_height(px(14.0))
        .whitespace_nowrap()
        .text_color(p.alias_tooltip_label);
    if joined {
        row = row
            .h(px(16.0))
            .px(px(4.0))
            .rounded(px(4.0))
            .bg(p.alias_tooltip_key_bg);
    }
    for key in keys {
        let mut cap = div().flex().flex_none().items_center().justify_center();
        if !joined && key.as_ref() != "+" {
            cap = cap
                .min_w(px(16.0))
                .h(px(16.0))
                .px(px(2.0))
                .rounded(px(4.0))
                .bg(p.alias_tooltip_key_bg);
        }
        row = row.child(cap.child(key.clone()));
    }
    row.into_any_element()
}

impl Render for RailTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let has_label = !self.label.is_empty();
        let has_keys = !self.shortcut_keys.is_empty();
        let mut bubble = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(if has_keys && !has_label { 3.0 } else { 7.0 }))
            .py(px(3.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(13.0))
            .line_height(px(20.0))
            .whitespace_normal();
        if has_keys && has_label {
            bubble = bubble.pr(px(5.0));
        }
        if has_label {
            bubble = bubble.child(div().min_w_0().child(self.label.clone()));
        }
        if has_keys {
            bubble = bubble.child(shortcut_keycaps(&self.shortcut_keys, cx));
        }
        bubble
    }
}

fn rail_control(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    shortcut_keys: Rc<Vec<SharedString>>,
    action: CollapsedRailAction,
    handler: CollapsedRailHandler,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let hover = p.alias_interactive_bg_hover;
    let tooltip = RailTooltip {
        label,
        shortcut_keys,
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(RAIL_CONTROL_SIZE))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .text_color(p.alias_label_primary)
        .hover(move |style| style.bg(hover))
        .focusable()
        .tab_index(0)
        .focus_ring_inset(cx)
        .tooltip(move |_, cx| cx.new(|_| tooltip.clone()).into())
        .on_click(move |_, window, cx| handler(action, window, cx))
        .child(icon(glyph).size(RAIL_ICON_SIZE))
}

/// Render the collapsed workspace region exactly as the oracle does. This is
/// the complete rail body; callers must not append Workspace or Session rows
/// below it. Expansion behavior belongs to the Search/Add handlers, matching
/// the oracle's owner callbacks.
pub fn collapsed_workspace_rail(
    copy: &CollapsedRailCopy,
    directory_flow_available: bool,
    handler: CollapsedRailHandler,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let mut root = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .text_color(p.alias_label_primary);

    let mut header = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_start()
        .gap(px(0.0))
        .h(px(RAIL_CONTROL_SIZE))
        .pl(px(0.0))
        .mb(px(RAIL_ENTRY_GAP))
        .rounded(px(radius::MD))
        .overflow_hidden()
        .text_color(p.alias_label_tertiary);
    for control in collapsed_rail_controls(directory_flow_available) {
        if control == CollapsedRailControl::AddWorkspace {
            header = header.child(rail_control(
                "workspace-rail-add",
                "project-add-outline",
                copy.add_workspace.clone(),
                Rc::clone(&copy.add_workspace_shortcut),
                CollapsedRailAction::AddWorkspace,
                Rc::clone(&handler),
                cx,
            ));
        }
    }
    root = root.child(header);

    root = root.child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .size(px(RAIL_CONTROL_SIZE))
            .mb(px(RAIL_ENTRY_GAP))
            .rounded(px(radius::MD))
            .child(rail_control(
                "workspace-rail-search",
                "search-outline",
                copy.search.clone(),
                Rc::clone(&copy.search_shortcut),
                CollapsedRailAction::Search,
                handler,
                cx,
            )),
    );

    // The oracle's list seat stays mounted in the rail but has no wide-only
    // body; it is a flex spacer, never a compressed workspace tree.
    root.child(div().flex().flex_col().flex_1().min_h_0())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_control_order_and_wide_only_rows_match_the_oracle() {
        assert_eq!(
            collapsed_rail_controls(true),
            [
                CollapsedRailControl::AddWorkspace,
                CollapsedRailControl::Search
            ]
        );
        assert_eq!(
            collapsed_rail_controls(false),
            [CollapsedRailControl::Search]
        );
        assert!(!collapsed_rail_shows_workspace_rows());
    }

    #[test]
    fn rail_geometry_matches_the_oracle_css() {
        assert_eq!(RAIL_CONTROL_SIZE, 36.0);
        assert_eq!(RAIL_ENTRY_GAP, 12.0);
        assert_eq!(RAIL_ICON_SIZE, 18.0);
    }
}
