//! `PanelDetails`: row details shown in the row's HoverCard.

use dsh_client_ui_primitives::units::u131b::{StateDotAppearance, StateDotState, state_dot};
use dsh_ui_prelude::gpui::{AnyElement, App, ElementId, div, prelude::*, px};
use dsh_ui_prelude::{ActiveTheme, icon};

/// Measures offered by panel rows. The oracle union is closed: tokens use the
/// database glyph and duration the clock glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelDetailsFactKind {
    Tokens,
    Duration,
}

impl PanelDetailsFactKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tokens => "tokens",
            Self::Duration => "duration",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelDetailsFact {
    pub kind: PanelDetailsFactKind,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelDetailsStatusState {
    Done,
    Warning,
    Ongoing,
    Error,
    Idle,
}

impl PanelDetailsStatusState {
    const fn primitive(self) -> StateDotState {
        match self {
            Self::Done => StateDotState::Done,
            Self::Warning => StateDotState::Warning,
            Self::Ongoing => StateDotState::Ongoing,
            Self::Error => StateDotState::Error,
            Self::Idle => StateDotState::Idle,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelDetailsStatus {
    pub state: PanelDetailsStatusState,
    pub label: String,
}

fn fact_icon(kind: PanelDetailsFactKind) -> &'static str {
    match kind {
        PanelDetailsFactKind::Tokens => "database-outline",
        PanelDetailsFactKind::Duration => "clock-outline",
    }
}

/// Render a row's details on the HoverCard's dark surface in both themes. The
/// card surface itself owns padding; this body is exactly the oracle's stack:
/// 8px gaps, 14/20 primary title, 12/16 secondary lines clamped to six lines,
/// then 12/20 tertiary state and measures.
pub fn panel_details(
    element_id: impl Into<ElementId>,
    title: Option<String>,
    lines: Vec<String>,
    status: Option<PanelDetailsStatus>,
    facts: Vec<PanelDetailsFact>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let mut root = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .min_w_0()
        .text_color(p.alias_hovercard_label_primary);
    if let Some(title) = title {
        root = root.child(
            div()
                .text_color(p.alias_hovercard_label_primary)
                .text_size(px(14.0))
                .line_height(px(20.0))
                .whitespace_normal()
                .child(title),
        );
    }
    for line in lines {
        root = root.child(
            div()
                .max_h(px(6.0 * 16.0))
                .overflow_hidden()
                .text_color(p.alias_hovercard_label_secondary)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .whitespace_normal()
                .child(line),
        );
    }
    if let Some(status) = status {
        root = root.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(p.alias_hovercard_label_tertiary)
                .text_size(px(12.0))
                .line_height(px(20.0))
                .child(state_dot(
                    status.state.primitive(),
                    None,
                    StateDotAppearance::Dot,
                    false,
                    element_id.into(),
                    cx,
                ))
                .child(status.label),
        );
    }
    if !facts.is_empty() {
        root = root.child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_x(px(12.0))
                .gap_y(px(0.0))
                .text_color(p.alias_hovercard_label_tertiary)
                .text_size(px(12.0))
                .line_height(px(20.0))
                .children(facts.into_iter().map(|fact| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .whitespace_nowrap()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .size(px(14.0))
                                .items_center()
                                .justify_center()
                                .child(
                                    icon(fact_icon(fact.kind))
                                        .size(14.0)
                                        .color(p.alias_hovercard_label_tertiary),
                                ),
                        )
                        .child(fact.label)
                        .into_any_element()
                })),
        );
    }
    root.into_any_element()
}
