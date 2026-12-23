//! GPUI presentation of `SessionPanel` and `SessionPanelToggle`.

use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::gpui::{
    self, Animation, AnimationExt, AnyElement, App, BoxShadow, SharedString, Window, div, point,
    prelude::*, px,
};
use dsh_ui_prelude::metrics::{motion, radius};
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

use super::behavior::{DropPlacement, MotionPhase};

/// `dsh-session-panel-enter`/`-exit` easing: `cubic-bezier(0.4, 0, 0.2, 1)`.
fn panel_ease(t: f32) -> f32 {
    motion::cubic_bezier((0.4, 0.0, 0.2, 1.0), t)
}
use super::geometry::{self, section as section_metrics};
use super::sections::{ENVIRONMENT_SECTION_ID, SessionPanelSectionEntry};
use super::visibility::SessionPanelPresentation;

/// DOM id of a Session's panel element, which the toggle names in `aria-controls`.
pub fn panel_element_id(session_id: &str) -> String {
    format!("dsh-session-panel-{session_id}")
}

/// DOM id of a Session's toggle, which receives focus when its overlay closes from the keyboard.
pub fn toggle_element_id(session_id: &str) -> String {
    format!("dsh-session-panel-toggle-{session_id}")
}

struct ToggleTooltip(String);
impl Render for ToggleTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .whitespace_normal()
            .child(self.0.clone())
    }
}

fn corner_ring(color: gpui::Rgba) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(1.5),
    }
}

/// Icon-only header entry. The accessible panel name is intentionally not
/// visible; the tooltip carries it, exactly as the oracle's visually hidden span.
pub fn session_panel_toggle(
    session_id: &str,
    available: bool,
    open: bool,
    panel_name: &str,
    tooltip_label: String,
    indicators: Option<AnyElement>,
    toggle: Rc<dyn Fn(&str, &mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let session = session_id.to_owned();
    let _panel_name = panel_name;
    let mut button = div()
        .id(SharedString::from(toggle_element_id(session_id)))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .text_color(if open {
            p.alias_label_primary
        } else {
            p.alias_label_secondary
        })
        .tooltip(move |_, cx| cx.new(|_| ToggleTooltip(tooltip_label.clone())).into())
        .child(icon("flat-list-outline").size(16.0));
    if open {
        button = button.bg(p.alias_interactive_bg_active);
    } else if available {
        button = button.hover(move |style| style.bg(p.alias_interactive_bg_hover));
    }
    if available {
        button = button
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .active(move |style| style.bg(p.alias_interactive_bg_active))
            .on_click(move |_, window, cx| toggle(&session, window, cx));
    } else {
        button = button
            .cursor_default()
            .opacity(0.4)
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .on_click(move |_, window, cx| toggle(&session, window, cx));
    }
    if let Some(indicators) = indicators {
        button = button.child(
            div()
                .absolute()
                .top(px(5.0))
                .right(px(5.0))
                .size(px(6.0))
                .rounded_full()
                .shadow(vec![corner_ring(p.alias_bg_base)])
                .child(indicators),
        );
    }
    button.into_any_element()
}

/// One rendered section: roster title, trailing actions, and body. `body=None`
/// is the native equivalent of the CSS empty-body rule and hides the section.
pub struct SessionPanelSectionView {
    pub entry: SessionPanelSectionEntry,
    pub actions: Option<AnyElement>,
    pub body: Option<AnyElement>,
}

/// Shell facts needed for the exact CSS-derived panel geometry and interaction marks.
pub struct SessionPanelRenderInput {
    pub presentation: SessionPanelPresentation,
    pub sections: Vec<SessionPanelSectionView>,
    pub aside_gutter: f32,
    pub aside_width: f32,
    pub end_reserve_max: f32,
    pub viewport_height: f32,
    pub composer_height: f32,
    /// The docking preference: the probe carries `data-session-panel-reserve` whenever true.
    pub reserve_requested: bool,
    pub motion_phase: Option<MotionPhase>,
    pub dragged_section: Option<String>,
    pub drop_target: Option<(String, DropPlacement)>,
    pub hovered_head: Option<String>,
    /// Number of shown non-Environment sections; fewer than two cannot be reordered.
    pub movable_shown_sections: usize,
    pub reduced_motion: bool,
}

struct SectionInteraction {
    dragged_section: Option<String>,
    drop_target: Option<(String, DropPlacement)>,
    hovered_head: Option<String>,
    movable_shown_sections: usize,
}

fn section_view(
    section: SessionPanelSectionView,
    interaction: &SectionInteraction,
    subsequent_shown: bool,
    cx: &App,
) -> Option<AnyElement> {
    let body = section.body?;
    let p = cx.theme().palette;
    let id = section.entry.id;
    let movable = id != ENVIRONMENT_SECTION_ID && interaction.movable_shown_sections >= 2;
    let dragged = interaction.dragged_section.as_deref() == Some(id.as_str());
    let drop = interaction
        .drop_target
        .as_ref()
        .and_then(|(target, placement)| (target == &id).then_some(*placement));
    let grip_visible =
        movable && (dragged || interaction.hovered_head.as_deref() == Some(id.as_str()));

    let mut head = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(section_metrics::HEAD_GAP))
        .min_h(px(section_metrics::HEAD_MIN_HEIGHT))
        .px(px(section_metrics::HEAD_INLINE_PADDING))
        .child(
            div()
                .flex_none()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(p.alias_label_secondary)
                .text_size(px(12.0))
                .line_height(px(18.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(section.entry.label),
        );
    if let Some(actions) = section.actions {
        head = head.child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_end()
                .gap(px(section_metrics::ACTIONS_GAP))
                .min_w_0()
                .overflow_hidden()
                .when(grip_visible, |element| element.invisible())
                .child(actions),
        );
    } else {
        head = head.child(div().flex_1().min_w_0());
    }
    if id != ENVIRONMENT_SECTION_ID {
        head = head.child(
            div()
                .absolute()
                .top_0()
                .right(px(section_metrics::GRIP_RIGHT))
                .flex()
                .items_center()
                .justify_center()
                .size(px(section_metrics::GRIP_BOX))
                .text_color(p.alias_label_tertiary)
                .opacity(if grip_visible { 1.0 } else { 0.0 })
                .child(icon("drag-handle-outline").size(section_metrics::GRIP_ICON)),
        );
    }

    let mut container = div()
        .relative()
        .pt(px(if subsequent_shown {
            section_metrics::SEPARATOR_PADDING_TOP
        } else {
            section_metrics::PADDING_TOP
        }))
        .pb(px(section_metrics::PADDING_BOTTOM))
        .when(subsequent_shown, |element| {
            element
                .mt(px(section_metrics::SEPARATOR_MARGIN_TOP))
                .border_t(px(section_metrics::SEPARATOR_WIDTH))
                .border_color(p.alias_border_l2)
        })
        .opacity(if dragged { 0.5 } else { 1.0 })
        .child(head)
        .child(body);
    if let Some(placement) = drop {
        let line = div()
            .absolute()
            .left(px(section_metrics::DROP_LINE_INLINE_INSET))
            .right(px(section_metrics::DROP_LINE_INLINE_INSET))
            .h(px(section_metrics::DROP_LINE_HEIGHT))
            .rounded(px(1.0))
            .bg(p.alias_state_business_primary);
        container = container.child(match placement {
            DropPlacement::Before => line.top(px(section_metrics::DROP_BEFORE_TOP)),
            DropPlacement::After => line.bottom(px(section_metrics::DROP_AFTER_BOTTOM)),
        });
    }
    Some(container.into_any_element())
}

/// Render the panel while docked or overlayed, and always its dock probe. The
/// shell supplies the same measurements CSS would produce; no measured width is
/// stored in the panel, so resizing cannot cause unbounded retained growth.
pub fn session_panel(input: SessionPanelRenderInput, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let probe = div()
        .id("session-panel-dock-probe")
        .absolute()
        .top_0()
        .right_0()
        .w(px(geometry::probe_width(
            input.aside_gutter,
            input.end_reserve_max,
        )))
        .h(px(0.0))
        .invisible();
    if input.presentation.is_hidden() {
        return div()
            .relative()
            .w_full()
            .h(px(0.0))
            .child(probe)
            .into_any_element();
    }

    let width = match input.presentation {
        SessionPanelPresentation::Docked => geometry::docked_width(input.aside_gutter),
        SessionPanelPresentation::Overlay => geometry::overlay_width(input.aside_width),
        SessionPanelPresentation::Hidden => 0.0,
    };
    let interaction = SectionInteraction {
        dragged_section: input.dragged_section.clone(),
        drop_target: input.drop_target,
        hovered_head: input.hovered_head.clone(),
        movable_shown_sections: input.movable_shown_sections,
    };
    let mut shown_sections = Vec::new();
    let total = input.sections.len();
    for (index, section) in input.sections.into_iter().enumerate() {
        let subsequent = shown_sections.len() > 0;
        if let Some(element) = section_view(section, &interaction, subsequent, cx) {
            shown_sections.push(element);
        }
        let _ = (index, total);
    }

    let shadow = match input.presentation {
        SessionPanelPresentation::Overlay => cx.theme().elevation_prominent(p.alias_border_l1),
        _ => cx.theme().elevation_panel(p.alias_border_l1),
    };
    let panel = div()
        .id("session-panel")
        .absolute()
        .top(px(geometry::PANEL_TOP))
        .right(px(geometry::PANEL_EDGE))
        .w(px(width))
        .max_h(px(geometry::panel_max_height(
            input.viewport_height,
            input.composer_height,
        )))
        .overflow_y_scroll()
        .py(px(geometry::PANEL_VERTICAL_PADDING))
        .pl(px(geometry::PANEL_START_PADDING))
        .pr(px(geometry::PANEL_END_PADDING))
        .rounded(px(radius::LG))
        .text_color(p.alias_label_primary)
        .bg(p.alias_bg_layer_1)
        .shadow(shadow)
        .flex()
        .flex_col()
        .children(shown_sections);

    let panel: AnyElement = if !input.reduced_motion {
        match input.motion_phase {
            Some(MotionPhase::Enter) => panel
                .with_animation(
                    "session-panel-enter",
                    Animation::new(Duration::from_millis(geometry::PANEL_MOTION_MS))
                        .with_easing(panel_ease),
                    |element, delta| {
                        element
                            .opacity(delta)
                            .right(px(geometry::PANEL_EDGE * delta))
                    },
                )
                .into_any_element(),
            Some(MotionPhase::Exit) => panel
                .with_animation(
                    "session-panel-exit",
                    Animation::new(Duration::from_millis(geometry::PANEL_MOTION_MS))
                        .with_easing(panel_ease),
                    |element, delta| {
                        element
                            .opacity(1.0 - delta)
                            .right(px(geometry::PANEL_EDGE * (1.0 - delta)))
                    },
                )
                .into_any_element(),
            None => panel.into_any_element(),
        }
    } else {
        panel.into_any_element()
    };

    div()
        .relative()
        .w_full()
        .h(px(0.0))
        .child(probe)
        .child(panel)
        .into_any_element()
}
