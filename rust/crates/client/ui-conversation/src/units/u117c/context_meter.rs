//! Context-occupancy state, formatting, and native GPUI presentation.

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::gpui::{
    AnyElement, App, Corner, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas, deferred, div, point, px, relative,
};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, FluentBuilder, FocusRing};

use crate::units::u117a::l10n::t as translate;

use super::styles::context_meter as metrics;
use super::styles::popover::{self, PopoverViewport};

/// Least space between the open panel and the window's edges.
const PANEL_MARGIN: f32 = 12.0;

/// Canonical token-meter pressure projection needed by the meter. The UI uses
/// the wire type directly so there is exactly one projection representation.
#[cfg(not(target_arch = "wasm32"))]
pub type ContextPressureProjection = dsh_llm_token_meter::units::u090b::ContextPressureProjection;
#[cfg(target_arch = "wasm32")]
pub use wire::ContextPressureProjection;

/// Canonical heuristic context composition in token counts.
#[cfg(not(target_arch = "wasm32"))]
pub type ContextBreakdown = dsh_llm_token_meter::units::u090b::ContextBreakdownProjection;
#[cfg(target_arch = "wasm32")]
pub use wire::ContextBreakdown;

/// Wire shapes for the browser client, which does not link the Host token meter.
#[cfg(target_arch = "wasm32")]
mod wire {
    use serde::Deserialize;

    #[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase")]
    pub struct ContextPressureProjection {
        pub pressure_tokens: Option<u64>,
        pub projected_tokens: Option<u64>,
        pub context_window: Option<u64>,
    }

    #[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase")]
    pub struct ContextBreakdown {
        pub system_tokens: u64,
        pub tools_tokens: u64,
        pub message_tokens: u64,
    }
}

/// Context usage rendered by conversation and Chat status surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextOccupancy {
    pub percent: u64,
    pub used_tokens: u64,
    pub context_window: u64,
}

/// Resolve bounded display occupancy from independently updated pressure fields.
pub fn context_occupancy(pressure: Option<ContextPressureProjection>) -> Option<ContextOccupancy> {
    let pressure = pressure?;
    let used_tokens = pressure.projected_tokens.or(pressure.pressure_tokens)?;
    let context_window = pressure.context_window?;
    let percent = if context_window == 0 {
        100
    } else {
        ((used_tokens as f64 / context_window as f64) * 100.0).round() as u64
    };
    Some(ContextOccupancy {
        percent: percent.min(100),
        used_tokens,
        context_window,
    })
}

/// Compact localized count using K or M templates when needed.
pub fn format_tokens(value: u64, language: &str) -> String {
    let locale = dsh_ui_prelude::Locale::from_tag(language).unwrap_or_default();
    dsh_client_ui_core::chat::format::format_tokens(value, locale)
}

/// One proportional segment in the panel bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMeterSegment {
    pub key: &'static str,
    pub width_percent: f32,
    pub color: Option<ContextBreakdownColor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextBreakdownColor {
    System,
    Tools,
    Messages,
}

/// Meter data plus its open/closed panel state.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMeterState {
    pub pressure: Option<ContextPressureProjection>,
    pub breakdown: Option<ContextBreakdown>,
    pub open: bool,
}

impl Default for ContextMeterState {
    fn default() -> Self {
        Self {
            pressure: None,
            breakdown: None,
            open: false,
        }
    }
}

impl ContextMeterState {
    pub fn occupancy(&self) -> Option<ContextOccupancy> {
        context_occupancy(self.pressure)
    }

    /// Publish a new projection pair. Losing capacity closes the panel; its
    /// reopening is always a fresh user gesture, matching the oracle.
    pub fn update(
        &mut self,
        pressure: Option<ContextPressureProjection>,
        breakdown: Option<ContextBreakdown>,
    ) {
        self.pressure = pressure;
        self.breakdown = breakdown;
        if self.occupancy().is_none() {
            self.open = false;
        }
    }

    pub fn toggle(&mut self) {
        if self.occupancy().is_some() {
            self.open = !self.open;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Nonzero proportional bar parts. The total width remains the provider-exact
    /// percent; heuristic rows only divide that length.
    pub fn segments(&self) -> Vec<ContextMeterSegment> {
        let Some(occupancy) = self.occupancy() else {
            return Vec::new();
        };
        let percent = occupancy.percent as f32;
        let Some(breakdown) = self.breakdown else {
            return (percent > 0.0)
                .then_some(ContextMeterSegment {
                    key: "total",
                    width_percent: percent,
                    color: None,
                })
                .into_iter()
                .collect();
        };
        let total = breakdown.system_tokens + breakdown.tools_tokens + breakdown.message_tokens;
        if total == 0 {
            return (percent > 0.0)
                .then_some(ContextMeterSegment {
                    key: "total",
                    width_percent: percent,
                    color: None,
                })
                .into_iter()
                .collect();
        }
        [
            (
                "systemTokens",
                ContextBreakdownColor::System,
                breakdown.system_tokens,
            ),
            (
                "toolsTokens",
                ContextBreakdownColor::Tools,
                breakdown.tools_tokens,
            ),
            (
                "messageTokens",
                ContextBreakdownColor::Messages,
                breakdown.message_tokens,
            ),
        ]
        .into_iter()
        .map(|(key, color, tokens)| ContextMeterSegment {
            key,
            width_percent: percent * tokens as f32 / total as f32,
            color: Some(color),
        })
        .filter(|segment| segment.width_percent > 0.0)
        .collect()
    }

    /// Split the localized occupancy sentence around the reading so each locale
    /// owns word order while the percent keeps its stronger tone.
    pub fn headline_parts(&self, language: &str) -> (String, String, String) {
        let Some(occupancy) = self.occupancy() else {
            return (String::new(), String::new(), String::new());
        };
        let reading = format!("{}%", occupancy.percent);
        let sentence = translate(language, "context.aria", &[("percent", "\0")]);
        let mut parts = sentence.split('\0').map(str::trim);
        (
            parts.next().unwrap_or_default().to_owned(),
            reading,
            parts.next().unwrap_or_default().to_owned(),
        )
    }
}

/// What the panel shows when the provider itself counts its context.
pub struct ContextDetail {
    /// Tokens and color of each part of the bar, from the left.
    pub bar: Vec<(u64, Hsla)>,
    pub rows: Vec<ContextRow>,
    /// Shown below the rows.
    pub footer: Option<AnyElement>,
}

pub struct ContextRow {
    pub label: SharedString,
    pub tokens: u64,
    pub color: Hsla,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContextMeterGesture {
    Toggle,
    Close,
}

pub type ContextMeterDispatch = Rc<dyn Fn(ContextMeterGesture, &mut Window, &mut App)>;

fn arc_path(
    center: GpuiPoint,
    radius: f32,
    start_degrees: f32,
    end_degrees: f32,
    stroke: f32,
) -> Option<GpuiPath> {
    let point_at = |degrees: f32| {
        let radians = degrees.to_radians();
        point(
            center.x + px(radius * radians.cos()),
            center.y + px(radius * radians.sin()),
        )
    };
    let mut path = PathBuilder::stroke(px(stroke));
    path.move_to(point_at(start_degrees));
    path.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        end_degrees - start_degrees > 180.0,
        true,
        point_at(end_degrees.min(start_degrees + 359.999)),
    );
    path.build().ok()
}

type GpuiPoint = dsh_ui_prelude::gpui::Point<dsh_ui_prelude::gpui::Pixels>;
type GpuiPath = dsh_ui_prelude::gpui::Path<dsh_ui_prelude::gpui::Pixels>;

/// A filled circle.
fn fill_quad(center: GpuiPoint, radius: f32, color: Hsla) -> dsh_ui_prelude::gpui::PaintQuad {
    let edge = px(2.0 * radius);
    dsh_ui_prelude::gpui::fill(
        dsh_ui_prelude::gpui::Bounds::centered_at(center, dsh_ui_prelude::gpui::size(edge, edge)),
        color,
    )
    .corner_radii(px(radius))
}

/// The occupancy ring of the trigger, filled to `percent`.
pub fn context_ring(percent: f32, track: Hsla, fill: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let edge = metrics::RING_EDGE;
            let radius = metrics::RING_RADIUS;
            let stroke = metrics::RING_STROKE;
            let center = point(
                bounds.origin.x + px(edge / 2.0),
                bounds.origin.y + px(edge / 2.0),
            );
            let outer = radius + stroke / 2.0;
            window.paint_quad(
                fill_quad(center, outer, dsh_ui_prelude::gpui::transparent_black())
                    .border_widths(px(stroke))
                    .border_color(track),
            );
            let degrees = percent * 3.6;
            if degrees > 0.0
                && let Some(path) = arc_path(center, radius, -90.0, -90.0 + degrees, stroke)
            {
                window.paint_path(path, fill);
                // Round line caps.
                for degrees in [-90.0, -90.0 + degrees] {
                    let radians = f32::to_radians(degrees);
                    let end = point(
                        center.x + px(radius * radians.cos()),
                        center.y + px(radius * radians.sin()),
                    );
                    window.paint_quad(fill_quad(end, stroke / 2.0, fill));
                }
            }
        },
    )
    .w(px(metrics::RING_EDGE))
    .h(px(metrics::RING_EDGE))
    .flex_none()
    .into_any_element()
}

fn row_color(color: Option<ContextBreakdownColor>, cx: &App) -> Hsla {
    let palette = &cx.theme().palette;
    match color {
        Some(ContextBreakdownColor::System) => palette.alias_chart_system.into(),
        Some(ContextBreakdownColor::Tools) => palette.alias_chart_tools.into(),
        Some(ContextBreakdownColor::Messages) => palette.alias_chart_messages.into(),
        None => palette.alias_label_tertiary.into(),
    }
}

thread_local! {
    /// Text runs take their color at layout, so the trigger's hover is tracked
    /// here rather than through a hover style.
    static HOVERED: Cell<bool> = const { Cell::new(false) };
}

/// Render the compact occupancy trigger and, while open, its trigger-anchored
/// deferred breakdown panel. Outside-pointer and Escape gestures are routed
/// through the shell-owned close reducer.
pub fn render_context_meter(
    state: &ContextMeterState,
    language: &str,
    dispatch: &ContextMeterDispatch,
    viewport: PopoverViewport,
    cx: &App,
) -> Option<AnyElement> {
    let occupancy = state.occupancy()?;
    let palette = &cx.theme().palette;
    let ring = context_ring(
        occupancy.percent as f32,
        palette.alias_border_l3.into(),
        palette.alias_label_tertiary.into(),
    );
    render_context_meter_with(state, None, ring, language, dispatch, viewport, cx)
}

/// [`render_context_meter`] with `ring` as the trigger's [`context_ring`], and
/// with `detail` in place of the breakdown.
pub fn render_context_meter_with(
    state: &ContextMeterState,
    detail: Option<ContextDetail>,
    ring: AnyElement,
    language: &str,
    dispatch: &ContextMeterDispatch,
    viewport: PopoverViewport,
    cx: &App,
) -> Option<AnyElement> {
    let occupancy = state.occupancy()?;
    let reading = format!("{}%", occupancy.percent);
    let aria = translate(language, "context.aria", &[("percent", &reading)]);
    let palette = &cx.theme().palette;
    let toggle = dispatch.clone();
    let close = dispatch.clone();
    let hover_bg = palette.alias_interactive_bg_hover;
    let trigger = div()
        .id("context-meter-trigger")
        .relative()
        .flex()
        .items_center()
        .gap(px(metrics::TRIGGER_GAP))
        .px(px(metrics::TRIGGER_PADDING_X))
        .py(px(metrics::TRIGGER_PADDING_Y))
        .rounded(px(dsh_ui_prelude::metrics::radius::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_hover(|hovered, window, _| {
            if HOVERED.replace(*hovered) != *hovered {
                window.refresh();
            }
        })
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .text_color(if state.open || HOVERED.get() {
            palette.alias_label_secondary
        } else {
            palette.alias_label_tertiary
        })
        .when(state.open, |style| {
            style.bg(palette.alias_interactive_bg_hover)
        })
        .text_size(px(metrics::TRIGGER_FONT_SIZE))
        .line_height(px(metrics::TRIGGER_LINE_HEIGHT))
        .whitespace_nowrap()
        .on_click(move |_, window, cx| toggle(ContextMeterGesture::Toggle, window, cx))
        .on_key_down(move |event, window, cx| {
            if event.keystroke.key == "escape" {
                close(ContextMeterGesture::Close, window, cx);
            }
        })
        .child(ring)
        .child(dsh_ui_prelude::morph::morph("context-meter-reading", reading));
    let trigger = trigger.when(!state.open, |trigger| {
        trigger.child(hint("context-meter", aria, Side::Top).delay(200))
    });

    let mut root = div().relative().flex().flex_none().child(trigger);
    if state.open {
        let (before, percent, after) = state.headline_parts(language);
        let figures = format!(
            "~{} / {}",
            format_tokens(occupancy.used_tokens, language),
            format_tokens(occupancy.context_window, language)
        );
        let mut header = div()
            .flex()
            .items_center()
            .gap(px(metrics::HEADER_GAP))
            .text_size(px(metrics::PANEL_FONT_SIZE));
        if !before.is_empty() {
            header = header.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(palette.alias_label_tertiary)
                    .child(before),
            );
        }
        header = header.child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                .text_color(palette.alias_label_primary)
                .child(percent),
        );
        if !after.is_empty() {
            header = header.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(palette.alias_label_tertiary)
                    .child(after),
            );
        }
        // A spacer rather than an auto margin, which would drop the gaps.
        header = header.child(div().flex_1()).child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                .text_color(palette.alias_label_primary)
                .child(figures),
        );

        let parts: Vec<(f32, Hsla)> = match &detail {
            Some(detail) => {
                let share = |tokens: u64| tokens as f32 / occupancy.context_window.max(1) as f32;
                let parts = detail.bar.iter().filter(|(tokens, _)| *tokens > 0);
                parts.map(|(tokens, color)| (share(*tokens), *color)).collect()
            }
            None => {
                let parts = state.segments().into_iter();
                parts.map(|part| (part.width_percent / 100.0, row_color(part.color, cx))).collect()
            }
        };
        let bar = div()
            .flex()
            .gap(px(metrics::BAR_GAP))
            .mt(px(metrics::BAR_MARGIN_TOP))
            .mb(px(metrics::BAR_MARGIN_BOTTOM))
            .h(px(metrics::BAR_HEIGHT))
            .rounded_full()
            .overflow_hidden()
            .bg(palette.alias_interactive_bg_hover)
            .children(parts.into_iter().map(|(share, color)| {
                div()
                    .flex_none()
                    .h_full()
                    .min_w(px(metrics::SEGMENT_MIN_WIDTH))
                    .w(relative(share))
                    .rounded(px(1.0))
                    .bg(color)
                    .into_any_element()
            }));

        let mut panel_children = vec![header.into_any_element(), bar.into_any_element()];
        let (rows, footer) = match (detail, state.breakdown) {
            (Some(detail), _) => (detail.rows, detail.footer),
            (None, Some(breakdown)) => {
                let row = |key, color, tokens| ContextRow {
                    label: translate(language, key, &[]).into(),
                    tokens,
                    color: row_color(Some(color), cx),
                };
                let rows = vec![
                    row("context.system", ContextBreakdownColor::System, breakdown.system_tokens),
                    row("context.tools", ContextBreakdownColor::Tools, breakdown.tools_tokens),
                    row("context.messages", ContextBreakdownColor::Messages, breakdown.message_tokens),
                ];
                (rows, None)
            }
            (None, None) => (Vec::new(), None),
        };
        if !rows.is_empty() {
            let rows = rows.into_iter().map(|ContextRow { label, tokens, color }| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(metrics::ROW_GAP))
                    .py(px(metrics::ROW_PADDING_Y))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_color(palette.alias_label_secondary)
                            .child(
                                div()
                                    .w(px(metrics::SWATCH_EDGE))
                                    .h(px(metrics::SWATCH_EDGE))
                                    .rounded(px(metrics::SWATCH_RADIUS))
                                    .bg(color),
                            )
                            .child(label),
                    )
                    .child(
                        div()
                            .text_color(palette.alias_label_primary)
                            .child(format!("~{}", format_tokens(tokens, language))),
                    )
                    .into_any_element()
            });
            panel_children.push(div().mt(px(6.0)).children(rows).into_any_element());
        }
        panel_children.extend(footer);
        let close = dispatch.clone();
        let panel = div()
            .id("context-meter-panel")
            .debug_selector(|| "context-meter-panel".into())
            .occlude()
            .cursor_default()
            .w(px(popover::clamped_width(
                metrics::PANEL_WIDTH,
                viewport.width,
            )))
            .max_w(px(popover::clamped_width(
                metrics::PANEL_WIDTH,
                viewport.width,
            )))
            .max_h(px(popover::max_height(viewport)))
            .overflow_x_hidden()
            .overflow_y_scroll()
            .p(px(metrics::PANEL_PADDING))
            .rounded(px(metrics::PANEL_RADIUS))
            .backdrop_filter(px(40.0), 1.5)
            .bg(palette.menu_surface_fill)
            .shadow(cx.theme().elevation_prominent(palette.alias_border_l1))
            .text_size(px(metrics::PANEL_FONT_SIZE))
            .line_height(px(metrics::PANEL_LINE_HEIGHT))
            .text_color(palette.alias_label_secondary)
            .children(panel_children)
            .on_mouse_down_out(move |_, window, cx| close(ContextMeterGesture::Close, window, cx));
        let panel = dsh_ui_prelude::surface::surface("context-meter", dsh_ui_prelude::surface::From::Pointer, panel);
        root = root.child(
            div().absolute().bottom(relative(1.0)).left_0().mb(px(metrics::PANEL_GAP)).child(deferred(
                anchored().anchor(Corner::BottomLeft).snap_to_window_with_margin(px(PANEL_MARGIN)).child(panel),
            )),
        );
    }
    Some(root.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupancy_requires_numerator_and_capacity() {
        assert_eq!(
            context_occupancy(Some(ContextPressureProjection {
                pressure_tokens: Some(32_000),
                projected_tokens: Some(6_000),
                context_window: Some(128_000),
            })),
            Some(ContextOccupancy {
                percent: 5,
                used_tokens: 6_000,
                context_window: 128_000,
            })
        );
        assert_eq!(
            context_occupancy(Some(ContextPressureProjection {
                pressure_tokens: Some(32_000),
                projected_tokens: None,
                context_window: Some(128_000),
            }))
            .unwrap()
            .percent,
            25
        );
        assert!(context_occupancy(None).is_none());
    }

    #[test]
    fn compact_counts_round_like_the_oracle() {
        assert_eq!(format_tokens(999, "en"), "999");
        assert_eq!(format_tokens(21_500, "en"), "21.5K");
        assert_eq!(format_tokens(477_000, "en"), "477K");
        assert_eq!(format_tokens(2_300_000, "en"), "2.3M");
    }

    #[test]
    fn zero_occupancy_draws_no_segments_and_missing_breakdown_is_plain() {
        let mut state = ContextMeterState {
            pressure: Some(ContextPressureProjection {
                pressure_tokens: Some(0),
                projected_tokens: None,
                context_window: Some(128_000),
            }),
            breakdown: Some(ContextBreakdown {
                system_tokens: 1,
                tools_tokens: 1,
                message_tokens: 1,
            }),
            open: true,
        };
        assert!(state.segments().is_empty());
        state.pressure.as_mut().unwrap().pressure_tokens = Some(32_000);
        state.breakdown = None;
        assert_eq!(state.segments().len(), 1);
        assert_eq!(state.segments()[0].color, None);
    }

    #[test]
    fn losing_capacity_closes_without_sticky_reopen() {
        let mut state = ContextMeterState {
            pressure: Some(ContextPressureProjection {
                pressure_tokens: Some(1),
                projected_tokens: None,
                context_window: Some(4),
            }),
            breakdown: None,
            open: true,
        };
        state.update(
            Some(ContextPressureProjection {
                pressure_tokens: Some(1),
                projected_tokens: None,
                context_window: None,
            }),
            None,
        );
        assert!(!state.open);
    }

    #[test]
    fn panel_viewport_constraints_match_the_oracle_css() {
        assert_eq!(popover::clamped_width(264.0, 800.0), 264.0);
        assert_eq!(popover::clamped_width(264.0, 200.0), 176.0);
        assert_eq!(popover::clamped_width(264.0, 20.0), 0.0);
        assert_eq!(
            popover::max_height(PopoverViewport::new(800.0, 600.0)),
            576.0
        );
        assert_eq!(
            popover::max_height(PopoverViewport {
                width: 800.0,
                height: 600.0,
                frame_overlay_top: 40.0,
            }),
            548.0
        );
    }

    #[test]
    fn toggle_and_close_follow_availability() {
        let mut state = ContextMeterState {
            pressure: Some(ContextPressureProjection {
                pressure_tokens: Some(1),
                projected_tokens: None,
                context_window: Some(4),
            }),
            breakdown: None,
            open: false,
        };
        state.toggle();
        assert!(state.open);
        state.close();
        assert!(!state.open);
        state.update(None, None);
        state.toggle();
        assert!(!state.open);
    }
}
