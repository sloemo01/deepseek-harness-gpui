//! Native GPUI overview timeline, ported from `TrajectoryTimeline.tsx` and
//! `TrajectoryTimeline.module.css`.
//!
//! The oracle renders spans, turn boundaries, the selection wash, and the
//! hover line as absolutely positioned DOM nodes driven by CSS custom
//! properties. The native port paints the same geometry through a canvas:
//! percentage-of-track positioning resolves against the live track bounds, so
//! the flattened pixel math is exactly the nested-percentage result of the
//! stylesheet (`left = (position - domainStart) / domainDuration`).
//!
//! Interaction parity: left-drag commits a focus range, a sub-3px click on a
//! span selects the record, a click on whitespace focuses the nearest record,
//! right-drag pans a zoomed viewport, the wheel zooms around the cursor, and
//! Escape or double-click clears the selection.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, App, Bounds, Context, Corners, EventEmitter, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Rgba, Window, canvas, div, fill,
    point, px, size,
};

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryTimeRange, TrajectoryTimelineMode, TrajectoryTimelineModel,
    TrajectoryTurnModel, Translator, derive_trajectory_timeline,
};

use super::timeline_style as style;
use super::tooltip::{assistant_timing_detail, timeline_record_detail, timeline_tooltip_label};

const MINIMUM_DRAG_PX: f32 = 3.0;
const MINIMUM_ZOOM_OPERATIONS: f64 = 4.0;
const EDGE_PAN_ZONE_FRACTION: f32 = 0.08;
const EDGE_PAN_STEP_FRACTION: f64 = 0.025;
const MAXIMUM_EDGE_PAN_PX: f32 = 32.0;

/// Host-owned immutable inputs, mirroring `TrajectoryTimelineProps`. User
/// gestures travel back through [`TrajectoryTimelineEvent`].
#[derive(Clone, Debug, Default)]
pub struct TrajectoryTimelineSnapshot {
    /// Turn layout projected for the timeline.
    pub turns: Vec<TrajectoryTurnModel>,
    /// Horizontal projection mode.
    pub mode: TrajectoryTimelineMode,
    /// Committed focus range in the active domain.
    pub range: Option<TrajectoryTimeRange>,
    /// Whether the loaded timeline omits an earlier history prefix.
    pub has_earlier_records: bool,
    /// Record index selected in the ledger.
    pub selected_index: Option<u32>,
    /// Record indexes matching the active search, or `None` without a query.
    pub search_match_indexes: Option<BTreeSet<u32>>,
    /// Whether an earlier-history load is in flight.
    pub loading_earlier: bool,
}

/// Gesture outcomes published to the host, mirroring the oracle callbacks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TrajectoryTimelineEvent {
    /// `onRangeChange`.
    RangeChange(Option<TrajectoryTimeRange>),
    /// `onRecordSelect` for a directly clicked span.
    RecordSelect(u32),
    /// `onRecordFocus` for the nearest record after whitespace focus.
    RecordFocus(u32),
    /// `onLoadEarlier` gesture on the truncation control.
    LoadEarlier,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct HoverPoint {
    fraction: f64,
    record_index: Option<u32>,
    position_x: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct DragGesture {
    anchor_time: f64,
    anchor_client_x: f32,
    record_index: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct PanGesture {
    anchor_client_x: f32,
    anchor_start: f64,
    moved: bool,
    pannable: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct FractionRange {
    start: f64,
    end: f64,
}

fn ordered_range(left: f64, right: f64) -> FractionRange {
    if left <= right {
        FractionRange {
            start: left,
            end: right,
        }
    } else {
        FractionRange {
            start: right,
            end: left,
        }
    }
}

fn clamp_fraction(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

fn centered_range(center: f64, width: f64, minimum: f64, maximum: f64) -> FractionRange {
    let clamped_width = (maximum - minimum).min(width.max(0.0));
    let start = (center - clamped_width / 2.0)
        .max(minimum)
        .min(maximum - clamped_width);
    FractionRange {
        start,
        end: start + clamped_width,
    }
}

fn range_fraction(
    range: TrajectoryTimeRange,
    start: f64,
    duration: f64,
    minimum: f64,
    maximum: f64,
) -> FractionRange {
    let bounded = ordered_range(
        range.start.clamp(minimum, maximum),
        range.end.clamp(minimum, maximum),
    );
    FractionRange {
        start: (bounded.start - start) / duration,
        end: (bounded.end - start) / duration,
    }
}

/// Native Chrome-Network-style overview timeline.
pub struct TrajectoryTimelineView {
    quiet: bool,
    snapshot: Rc<TrajectoryTimelineSnapshot>,
    model: Option<Rc<TrajectoryTimelineModel>>,
    locale_t: Translator,
    draft: Option<TrajectoryTimeRange>,
    hover: Option<HoverPoint>,
    viewport: Option<TrajectoryTimeRange>,
    drag: Option<DragGesture>,
    pan: Option<PanGesture>,
    panning: bool,
    focus_handle: FocusHandle,
    track_bounds: Rc<RefCell<Bounds<Pixels>>>,
    hover_generation: u64,
    tooltip_visible: bool,
    armed_record: Option<Option<u32>>,
}

impl EventEmitter<TrajectoryTimelineEvent> for TrajectoryTimelineView {}

impl TrajectoryTimelineView {
    /// Create the overview for one translator.
    pub fn new(locale_t: Translator, cx: &mut Context<Self>) -> Self {
        Self {
            quiet: false,
            snapshot: Rc::default(),
            model: None,
            locale_t,
            draft: None,
            hover: None,
            viewport: None,
            drag: None,
            pan: None,
            panning: false,
            focus_handle: cx.focus_handle(),
            track_bounds: Rc::new(RefCell::new(Bounds {
                origin: point(px(0.0), px(0.0)),
                size: size(px(1.0), px(1.0)),
            })),
            hover_generation: 0,
            tooltip_visible: false,
            armed_record: None,
        }
    }

    /// Leave out the caption for missing timing.
    pub fn set_quiet(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.quiet, quiet) != quiet {
            cx.notify();
        }
    }

    /// Replace the injected snapshot after host state changed. Viewport and
    /// selection lifecycle mirror the oracle effects: a viewport outside the
    /// new model is dropped, and the viewport pans to reveal a newly selected
    /// record.
    pub fn update_snapshot(
        &mut self,
        snapshot: TrajectoryTimelineSnapshot,
        cx: &mut Context<Self>,
    ) {
        let previous_selected = self.snapshot.selected_index;
        let model = derive_trajectory_timeline(&snapshot.turns, snapshot.mode).map(Rc::new);
        #[cfg(feature = "test-support")]
        crate::measurement::record(|counts| counts.chart_inputs += model.as_ref().map_or(0, |model| model.spans.len()));
        self.snapshot = Rc::new(snapshot);
        if let Some(model) = model.as_deref() {
            if let Some(viewport) = self.viewport {
                if viewport.end < model.start || viewport.start > model.end {
                    self.viewport = None;
                }
            }
            if let Some(range) = self.snapshot.range {
                if range.end < model.start || range.start > model.end {
                    cx.emit(TrajectoryTimelineEvent::RangeChange(None));
                }
            }
            if self.snapshot.selected_index != previous_selected {
                if let Some(selected) = self.snapshot.selected_index {
                    self.reveal_selected(model, selected);
                }
            }
        } else {
            self.viewport = None;
        }
        self.model = model;
        cx.notify();
    }

    fn reveal_selected(&mut self, model: &TrajectoryTimelineModel, index: u32) {
        let Some(span) = model.spans.iter().find(|span| span.index == index) else {
            return;
        };
        let Some(current) = self.viewport else { return };
        if span.end > current.start && span.start < current.end {
            return;
        }
        let duration = (current.end - current.start).max(1.0);
        let desired_start = if span.end <= current.start {
            span.start
        } else {
            span.end - duration
        };
        let next_start = desired_start
            .max(model.start)
            .min((model.end - duration).max(model.start));
        if next_start != current.start {
            self.viewport = Some(TrajectoryTimeRange {
                start: next_start,
                end: next_start + duration,
            });
        }
    }

    fn track_width(&self) -> f32 {
        let width: f32 = (*self.track_bounds.borrow()).size.width.into();
        width.max(1.0)
    }

    fn domain(&self, model: &TrajectoryTimelineModel) -> (f64, f64, f64, f64) {
        let full_duration = (model.end - model.start).max(1.0);
        let viewport_duration = self
            .viewport
            .map(|viewport| (viewport.end - viewport.start).max(1.0))
            .unwrap_or(full_duration)
            .min(full_duration)
            .max(1.0);
        let viewport_start = match self.viewport {
            None => model.start,
            Some(viewport) => viewport
                .start
                .max(model.start)
                .min(model.end - viewport_duration),
        };
        let (domain_duration, domain_start) = if self.viewport.is_none() {
            (full_duration, model.start)
        } else {
            (viewport_duration, viewport_start)
        };
        (full_duration, domain_start, domain_duration, model.start)
    }

    fn fraction_at(&self, position_x: f32) -> f64 {
        let bounds = *self.track_bounds.borrow();
        let origin_x: f32 = bounds.origin.x.into();
        clamp_fraction(f64::from((position_x - origin_x) / self.track_width()))
    }

    /// Geometric hit test over the painted spans. Lane pitch and span height
    /// match the stylesheet exactly; horizontal coverage uses the same
    /// domain projection as painting, with the 2px minimum span width.
    fn record_index_at(&self, model: &TrajectoryTimelineModel, x: f32, y: f32) -> Option<u32> {
        let bounds = *self.track_bounds.borrow();
        let origin_x: f32 = bounds.origin.x.into();
        let origin_y: f32 = bounds.origin.y.into();
        let width = self.track_width();
        let local_y = y - origin_y;
        if local_y < style::LANES_TOP || local_y > style::PLOT_HEIGHT - style::LANES_BOTTOM {
            return None;
        }
        let lane = ((local_y - style::LANES_TOP) / style::LANE_PITCH).floor();
        if lane < 0.0 || lane > 2.0 {
            return None;
        }
        let lane = lane as u32;
        let lane_offset = (local_y - style::LANES_TOP) - lane as f32 * style::LANE_PITCH;
        if lane_offset > style::SPAN_HEIGHT {
            return None;
        }
        let (_, domain_start, domain_duration, _) = self.domain(model);
        let fraction = f64::from((x - origin_x) / width);
        let time = domain_start + fraction * domain_duration;
        let minimum_width_time = f64::from(style::SPAN_MIN_WIDTH / width) * domain_duration;
        let mut best: Option<(u32, f64)> = None;
        for span in model.spans.iter().filter(|span| span.lane == lane) {
            let end = span.end.max(span.start + minimum_width_time);
            if span.start <= time && time <= end {
                let span_width = end - span.start;
                let replace = best.is_none_or(|(_, width)| span_width < width);
                if replace {
                    best = Some((span.index, span_width));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    fn commit_range(&mut self, range: Option<TrajectoryTimeRange>, cx: &mut Context<Self>) {
        cx.emit(TrajectoryTimelineEvent::RangeChange(range));
    }

    /// Arm the 500ms hover tooltip (`TIMELINE_TOOLTIP_DELAY_MS`) when the
    /// hovered record changes; moving off the record disarms it.
    fn arm_tooltip(&mut self, record_index: Option<u32>, cx: &mut Context<Self>) {
        if self.armed_record == Some(record_index) {
            return;
        }
        self.armed_record = Some(record_index);
        self.tooltip_visible = false;
        self.hover_generation += 1;
        let generation = self.hover_generation;
        if record_index.is_some() {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                this.update(cx, |this, cx| {
                    if this.hover_generation == generation
                        && this.hover.and_then(|hover| hover.record_index).is_some()
                    {
                        this.tooltip_visible = true;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    fn on_left_down(&mut self, event: &MouseDownEvent, model: &TrajectoryTimelineModel) {
        let x: f32 = event.position.x.into();
        let y: f32 = event.position.y.into();
        let (_, domain_start, domain_duration, _) = self.domain(model);
        let anchor = self.fraction_at(x);
        let anchor_time = domain_start + anchor * domain_duration;
        let record_index = self.record_index_at(model, x, y);
        self.hover = Some(HoverPoint {
            fraction: anchor,
            record_index,
            position_x: x,
        });
        self.drag = Some(DragGesture {
            anchor_time,
            anchor_client_x: x,
            record_index,
        });
        self.draft = Some(TrajectoryTimeRange {
            start: anchor_time,
            end: anchor_time,
        });
    }

    fn apply_pan_zoom_wheel(
        &mut self,
        model: &TrajectoryTimelineModel,
        delta_y: f32,
        position_x: f32,
    ) {
        let (full_duration, domain_start, domain_duration, _) = self.domain(model);
        let anchor_fraction = self.fraction_at(position_x);
        let minimum_zoom = if self.snapshot.mode == TrajectoryTimelineMode::Sequence {
            MINIMUM_ZOOM_OPERATIONS
        } else {
            20.0
        };
        let next_duration = full_duration.min(
            (domain_duration * (f64::from(delta_y) * 0.0015).exp())
                .max(minimum_zoom.min(full_duration)),
        );
        if next_duration >= full_duration * 0.999 {
            self.viewport = None;
            return;
        }
        let anchor_time = domain_start + anchor_fraction * domain_duration;
        let next_start = (anchor_time - anchor_fraction * next_duration)
            .max(model.start)
            .min(model.end - next_duration);
        self.viewport = Some(TrajectoryTimeRange {
            start: next_start,
            end: next_start + next_duration,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_spans(
        model: &TrajectoryTimelineModel,
        snapshot: &TrajectoryTimelineSnapshot,
        domain_start: f64,
        domain_duration: f64,
        draft: Option<TrajectoryTimeRange>,
        hover: Option<HoverPoint>,
        turns: &[TrajectoryTurnModel],
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let palette = &cx.theme().palette;
        let width: f32 = bounds.size.width.into();
        if width <= 0.0 {
            return;
        }
        let width = width.max(1.0);
        let origin_x: f32 = bounds.origin.x.into();
        let origin_y: f32 = bounds.origin.y.into();
        let track_fraction = |time: f64| ((time - domain_start) / domain_duration) as f32;

        // Selection wash and edge handles (z-order below spans: painted first).
        let range = draft.or(snapshot.range);
        if let Some(range) = range {
            let fraction =
                range_fraction(range, domain_start, domain_duration, model.start, model.end);
            let left = origin_x + fraction.start as f32 * width;
            let right = origin_x + fraction.end as f32 * width;
            let wash_width = (right - left).max(1.0);
            let wash_color = if draft.is_some() {
                style::selection_wash_dragging(palette)
            } else {
                style::selection_wash(palette)
            };
            let wash = Bounds {
                origin: point(px(left), px(origin_y)),
                size: size(px(wash_width), bounds.size.height),
            };
            window.paint_quad(fill(wash, wash_color));
            // Dimming wash over the out-of-selection region on both sides,
            // composited like the stylesheet's ±100vw box-shadow spread.
            let dim = style::selection_dim(palette);
            if left > origin_x {
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(origin_x), px(origin_y)),
                        size: size(px(left - origin_x), bounds.size.height),
                    },
                    dim,
                ));
            }
            let right_edge = origin_x + width;
            if right < right_edge {
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(right), px(origin_y)),
                        size: size(px(right_edge - right), bounds.size.height),
                    },
                    dim,
                ));
            }
        }

        // Turn boundaries.
        for boundary in model.turn_boundaries.iter().filter(|boundary| {
            boundary.time > model.start
                && boundary.time >= domain_start
                && boundary.time <= domain_start + domain_duration
        }) {
            let x = origin_x + track_fraction(boundary.time) * width;
            window.paint_quad(fill(
                Bounds {
                    origin: point(px(x), px(origin_y)),
                    size: size(px(style::TURN_BOUNDARY_WIDTH), bounds.size.height),
                },
                style::turn_boundary_color(palette),
            ));
        }

        // Record detail lookup for the ttft/decoding split.
        let detail = |index: u32| -> Option<(f64, f64)> {
            turns
                .iter()
                .flat_map(|turn| turn.groups.iter())
                .flat_map(|group| group.cells.iter())
                .find(|cell| cell.index == index)
                .and_then(|cell| cell.assistant_metrics.as_ref())
                .and_then(assistant_timing_detail)
        };

        let active_range = range;
        #[cfg(feature = "test-support")]
        crate::measurement::record(|counts| counts.chart_span_visits += model.spans.len());
        for span in model.spans.iter().filter(|span| {
            Some(span.index) == snapshot.selected_index
                || (span.end >= domain_start && span.start <= domain_start + domain_duration)
        }) {
            #[cfg(feature = "test-support")]
            crate::measurement::record(|counts| counts.chart_spans_painted += 1);
            let left_fraction = track_fraction(span.start);
            let width_fraction = ((span.end - span.start) / domain_duration) as f32;
            let equal_duration = snapshot.mode == TrajectoryTimelineMode::Time;
            // `--trajectory-span-gap: min(widthPercent * 0.08%, 1px)` — the
            // percent resolves against the track width.
            let gap_px = (width_fraction * 0.08 * width).min(style::SPAN_GAP_MAX);
            let left = origin_x + left_fraction * width + gap_px;
            let span_width = if equal_duration {
                style::EQUAL_DURATION_WIDTH
            } else {
                (width_fraction * width - gap_px * 2.0).max(style::SPAN_MIN_WIDTH)
            };
            let top = origin_y + style::LANES_TOP + span.lane as f32 * style::LANE_PITCH;

            let is_current = Some(span.index) == snapshot.selected_index;
            let is_hovered = hover.is_some_and(|point| point.record_index == Some(span.index));
            let search_dimmed = snapshot
                .search_match_indexes
                .as_ref()
                .is_some_and(|matches| !matches.contains(&span.index));
            let selection_dimmed = active_range
                .is_some_and(|range| !(span.start <= range.end && span.end >= range.start));

            let timing = if span.kind == TrajectoryCellKind::Message {
                detail(span.index)
            } else {
                None
            };
            let mut opacity: f32 = match span.kind {
                TrajectoryCellKind::Message
                | TrajectoryCellKind::Tool
                | TrajectoryCellKind::Subtool => 1.0,
                _ => 0.78,
            };
            if search_dimmed {
                opacity = 0.14;
            } else if selection_dimmed {
                opacity = 0.2;
            }
            if is_current || is_hovered {
                opacity = 1.0;
            }

            let span_bounds = Bounds {
                origin: point(px(left), px(top)),
                size: size(px(span_width), px(style::SPAN_HEIGHT)),
            };

            // Hover/current rings, composited like the layered box-shadows.
            if is_current || is_hovered {
                let ring_color = if is_current {
                    style::ring_current(palette)
                } else {
                    style::ring_hover(palette)
                };
                let outer = expand_bounds(span_bounds, 2.0);
                paint_rounded(window, outer, px(2.0), ring_color);
                let inner = expand_bounds(span_bounds, 1.0);
                paint_rounded(window, inner, px(2.0), style::ring_inner(palette));
            }

            if span.is_error {
                paint_rounded(
                    window,
                    span_bounds,
                    px(style::SPAN_RADIUS),
                    with_opacity(style::error_color(palette), opacity),
                );
                continue;
            }
            match (span.kind, timing) {
                (TrajectoryCellKind::Message, Some((ttft_ms, decoding_ms)))
                    if ttft_ms + decoding_ms > 0.0 =>
                {
                    let fraction = ttft_ms / (ttft_ms + decoding_ms);
                    let split = span_width * fraction as f32;
                    let ttft_bounds = Bounds {
                        origin: span_bounds.origin,
                        size: size(px(split), span_bounds.size.height),
                    };
                    let decoding_bounds = Bounds {
                        origin: point(span_bounds.origin.x + px(split), span_bounds.origin.y),
                        size: size(px((span_width - split).max(0.0)), span_bounds.size.height),
                    };
                    paint_rounded(
                        window,
                        ttft_bounds,
                        px(style::SPAN_RADIUS),
                        with_opacity(style::ttft_color(palette), opacity),
                    );
                    paint_rounded(
                        window,
                        decoding_bounds,
                        px(style::SPAN_RADIUS),
                        with_opacity(style::decoding_color(palette), opacity),
                    );
                }
                _ => {
                    paint_rounded(
                        window,
                        span_bounds,
                        px(style::SPAN_RADIUS),
                        with_opacity(style::span_color(span.kind, palette), opacity),
                    );
                }
            }
        }

        // Selection edge handles overlay every painted lane (z-index 4).
        if let Some(range) = range {
            let fraction =
                range_fraction(range, domain_start, domain_duration, model.start, model.end);
            let left = origin_x + fraction.start as f32 * width;
            let right = origin_x + fraction.end as f32 * width;
            let edge_width = if draft.is_some() { 2.0 } else { 3.0 };
            for edge_x in [left, right - edge_width] {
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(edge_x), px(origin_y)),
                        size: size(px(edge_width), bounds.size.height),
                    },
                    style::selection_edge(palette),
                ));
            }
        }

        // Hover line over whitespace.
        if let Some(hover) = hover {
            if hover.record_index.is_none() && draft.is_none() {
                let x = origin_x + hover.fraction as f32 * width;
                let clamped = x.max(origin_x).min(origin_x + width - 2.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(clamped - 1.0), px(origin_y)),
                        size: size(px(2.0), bounds.size.height),
                    },
                    style::hover_line_color(palette),
                ));
            }
        }
    }
}

fn expand_bounds(bounds: Bounds<Pixels>, amount: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(bounds.origin.x - px(amount), bounds.origin.y - px(amount)),
        size: size(
            bounds.size.width + px(amount * 2.0),
            bounds.size.height + px(amount * 2.0),
        ),
    }
}

fn paint_rounded(window: &mut Window, bounds: Bounds<Pixels>, radius: Pixels, color: Rgba) {
    let mut quad = fill(bounds, color);
    quad.corner_radii = Corners::all(radius.into());
    window.paint_quad(quad);
}

fn with_opacity(color: Rgba, opacity: f32) -> Rgba {
    Rgba {
        a: color.a * opacity,
        ..color
    }
}

impl Render for TrajectoryTimelineView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        let t = self.locale_t.clone();
        let model = self.model.clone();
        let focused = self.focus_handle.is_focused(window);

        let labels = div()
            .flex_none()
            .w(px(style::LABELS_WIDTH))
            .h_full()
            .border_r(px(style::LABELS_BORDER))
            .border_color(palette.alias_border_l1)
            .relative()
            .text_color(palette.alias_label_caption)
            .text_size(px(style::LABELS_FONT_SIZE))
            .line_height(px(style::LABELS_FONT_SIZE))
            .children(
                [
                    (t.t("column.input", &[]), style::LABEL_TOPS[0]),
                    (t.t("column.model", &[]), style::LABEL_TOPS[1]),
                    (t.t("column.tools", &[]), style::LABEL_TOPS[2]),
                ]
                .into_iter()
                .map(|(label, top)| {
                    div()
                        .absolute()
                        .top(px(top))
                        .right(px(3.0))
                        .h(px(8.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(label)
                        .into_any_element()
                }),
            );

        let track_bounds_handle = Rc::clone(&self.track_bounds);
        let snapshot = self.snapshot.clone();
        let draft = self.draft;
        let hover = self.hover;
        let (domain_start, domain_duration) = match &model {
            Some(model) => {
                let (_, start, duration, _) = self.domain(model);
                (start, duration)
            }
            None => (0.0, 1.0),
        };
        let painted_model = model.clone();
        let surface = canvas(
            move |bounds, _, _| {
                *track_bounds_handle.borrow_mut() = bounds;
            },
            move |bounds, (), window, cx| {
                if let Some(model) = &painted_model {
                    TrajectoryTimelineView::paint_spans(
                        model,
                        &snapshot,
                        domain_start,
                        domain_duration,
                        draft,
                        hover,
                        &snapshot.turns,
                        bounds,
                        window,
                        cx,
                    );
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut track = div()
            .id("trajectory-timeline-track")
            .debug_selector(|| "trajectory-timeline-track".into())
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .cursor(gpui::CursorStyle::Crosshair)
            .track_focus(&self.focus_handle)
            .when(focused, |element| {
                element.border_color(palette.alias_state_business_primary)
            })
            .child(surface);

        if self.panning {
            track = track.cursor(gpui::CursorStyle::ClosedHand);
        }

        if let Some(model) = model.clone() {
            track =
                track.on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && this.snapshot.range.is_some() {
                        window.prevent_default();
                        this.commit_range(None, cx);
                        cx.notify();
                    }
                }));
            let down_model = model.clone();
            track = track.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.commit_range(None, cx);
                        cx.notify();
                        return;
                    }
                    this.on_left_down(event, &down_model);
                    cx.notify();
                }),
            );
            let pan_model = model.clone();
            track = track.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let (_, domain_start, _, _) = this.domain(&pan_model);
                    this.pan = Some(PanGesture {
                        anchor_client_x: event.position.x.into(),
                        anchor_start: domain_start,
                        moved: false,
                        pannable: this.viewport.is_some(),
                    });
                    this.panning = true;
                    cx.notify();
                }),
            );
            let move_model = model.clone();
            track = track.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered && this.drag.is_none() && this.pan.is_none() {
                    this.hover = None;
                    cx.notify();
                }
            }));
            track = track.on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let x: f32 = event.position.x.into();
                let y: f32 = event.position.y.into();
                let fraction = this.fraction_at(x);
                let record_index = this.record_index_at(&move_model, x, y);
                this.hover = Some(HoverPoint {
                    fraction,
                    record_index,
                    position_x: x,
                });
                this.arm_tooltip(record_index, cx);
                let (_, domain_start, domain_duration, _) = this.domain(&move_model);
                if let Some(mut pan) = this.pan {
                    if (x - pan.anchor_client_x).abs() >= MINIMUM_DRAG_PX {
                        pan.moved = true;
                        this.pan = Some(pan);
                    }
                    if pan.pannable {
                        let width = this.track_width();
                        let delta = (x - pan.anchor_client_x) / width.max(1.0);
                        let next_start = (pan.anchor_start - f64::from(delta) * domain_duration)
                            .max(move_model.start)
                            .min(move_model.end - domain_duration);
                        this.viewport = Some(TrajectoryTimeRange {
                            start: next_start,
                            end: next_start + domain_duration,
                        });
                    }
                    cx.notify();
                    return;
                }
                if let Some(drag) = this.drag {
                    let mut next_domain_start = domain_start;
                    if this.viewport.is_some() {
                        let width = this.track_width();
                        let bounds = *this.track_bounds.borrow();
                        let origin_x: f32 = bounds.origin.x.into();
                        let local_x = x - origin_x;
                        let edge_width = (width * EDGE_PAN_ZONE_FRACTION)
                            .max(1.0)
                            .min(MAXIMUM_EDGE_PAN_PX);
                        let direction = if local_x < edge_width {
                            -1.0
                        } else if local_x > width - edge_width {
                            1.0
                        } else {
                            0.0
                        };
                        if direction != 0.0 {
                            let edge_distance = if direction < 0.0 {
                                edge_width - local_x
                            } else {
                                local_x - (width - edge_width)
                            };
                            let strength = clamp_fraction(f64::from(edge_distance / edge_width));
                            let desired = domain_start
                                + direction
                                    * domain_duration
                                    * EDGE_PAN_STEP_FRACTION
                                    * strength.max(0.2);
                            next_domain_start = desired
                                .max(move_model.start)
                                .min(move_model.end - domain_duration);
                            if next_domain_start != domain_start {
                                this.viewport = Some(TrajectoryTimeRange {
                                    start: next_domain_start,
                                    end: next_domain_start + domain_duration,
                                });
                            }
                        }
                    }
                    let point_time = next_domain_start + fraction * domain_duration;
                    let range = ordered_range(drag.anchor_time, point_time);
                    this.draft = Some(TrajectoryTimeRange {
                        start: range.start,
                        end: range.end,
                    });
                    cx.notify();
                } else {
                    cx.notify();
                }
            }));
            let up_model = model.clone();
            track = track
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseUpEvent, _, cx| {
                        let Some(drag) = this.drag.take() else { return };
                        let x: f32 = event.position.x.into();
                        let point_fraction = this.fraction_at(x);
                        let (_, domain_start, domain_duration, _) = this.domain(&up_model);
                        let point_time = domain_start + point_fraction * domain_duration;
                        let selected = ordered_range(drag.anchor_time, point_time);
                        this.draft = None;
                        let click = (x - drag.anchor_client_x).abs() < MINIMUM_DRAG_PX;
                        let clicked = if click {
                            drag.record_index.and_then(|index| {
                                up_model.spans.iter().find(|span| span.index == index)
                            })
                        } else {
                            None
                        };
                        if let Some(span) = clicked {
                            let index = span.index;
                            this.commit_range(None, cx);
                            cx.emit(TrajectoryTimelineEvent::RecordSelect(index));
                            cx.notify();
                            return;
                        }
                        let full_duration = (up_model.end - up_model.start).max(1.0);
                        let minimum_selection =
                            domain_duration.min(full_duration / up_model.spans.len().max(1) as f64);
                        let committed_range = if selected.end - selected.start < minimum_selection {
                            let center = if click {
                                selected.start
                            } else {
                                (selected.start + selected.end) / 2.0
                            };
                            centered_range(center, minimum_selection, up_model.start, up_model.end)
                        } else {
                            selected
                        };
                        this.commit_range(
                            Some(TrajectoryTimeRange {
                                start: committed_range.start,
                                end: committed_range.end,
                            }),
                            cx,
                        );
                        if click {
                            let timeline_point = selected.start;
                            let nearest = up_model.spans.iter().fold(
                                None::<(&crate::units::u132a::TrajectoryTimelineSpan, f64)>,
                                |candidate, span| {
                                    let distance = if timeline_point < span.start {
                                        span.start - timeline_point
                                    } else if timeline_point > span.end {
                                        timeline_point - span.end
                                    } else {
                                        0.0
                                    };
                                    match candidate {
                                        Some((_, best)) if distance >= best => candidate,
                                        _ => Some((span, distance)),
                                    }
                                },
                            );
                            if let Some((span, _)) = nearest {
                                cx.emit(TrajectoryTimelineEvent::RecordFocus(span.index));
                            }
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseUpEvent, _, cx| {
                        let Some(pan) = this.pan.take() else { return };
                        this.panning = false;
                        let x: f32 = event.position.x.into();
                        let moved = pan.moved || (x - pan.anchor_client_x).abs() >= MINIMUM_DRAG_PX;
                        if !moved {
                            this.commit_range(None, cx);
                        }
                        cx.notify();
                    }),
                );
            let wheel_model = model.clone();
            track = track.on_scroll_wheel(cx.listener(
                move |this, event: &dsh_ui_prelude::gpui::ScrollWheelEvent, _, cx| {
                    let delta = event.delta.pixel_delta(px(20.0));
                    let delta_y: f32 = delta.y.into();
                    let position_x: f32 = event.position.x.into();
                    // GPUI deltas point against the DOM's.
                    this.apply_pan_zoom_wheel(&wheel_model, -delta_y, position_x);
                    cx.notify();
                },
            ));
        } else if !self.quiet {
            // Empty model: the stylesheet centers the no-timing caption.
            track = track.child(
                div()
                    .absolute()
                    .debug_selector(|| "trajectory-no-timing".into())
                    .top(px((style::PLOT_HEIGHT - 13.0) / 2.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .text_color(palette.alias_label_caption)
                    .text_size(px(13.0))
                    .line_height(px(13.0))
                    .child(t.t("timeline.noTimingData", &[])),
            );
        }

        // Earlier-history truncation control pinned to the leading edge.
        let shows_earlier = self.snapshot.has_earlier_records
            && match &model {
                Some(model) => {
                    let (_, domain_start, _, _) = self.domain(model);
                    domain_start == model.start
                }
                None => true,
            };
        if shows_earlier {
            let loading = self.snapshot.loading_earlier;
            let mut button = div()
                .id("trajectory-earlier-history")
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(style::EARLIER_WIDTH))
                .flex()
                .items_center()
                .justify_start()
                .pl(px(3.0))
                .bg(style::earlier_background(&palette))
                .text_color(palette.alias_label_secondary)
                .text_size(px(13.0))
                .line_height(px(13.0))
                .cursor_pointer()
                .child("…");
            if loading {
                button = button.cursor(gpui::CursorStyle::Arrow).opacity(0.72);
            } else {
                button = button.opacity(0.72).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(TrajectoryTimelineEvent::LoadEarlier);
                        let _ = event;
                    }),
                );
            }
            track = track.child(button);
        }

        // Hover tooltip (`Tooltip` side="bottom", 500ms delay): anchored
        // under the hovered span, one row per label line.
        if self.tooltip_visible {
            if let Some(hover) = self.hover {
                if let (Some(index), Some(model)) = (hover.record_index, &model) {
                    if let Some(span) = model.spans.iter().find(|span| span.index == index) {
                        let cell = self
                            .snapshot
                            .turns
                            .iter()
                            .flat_map(|turn| turn.groups.iter())
                            .flat_map(|group| group.cells.iter())
                            .find(|cell| cell.index == index);
                        let detail = cell.map(timeline_record_detail);
                        let label = timeline_tooltip_label(span.kind, detail.as_ref(), &t);
                        let (_, domain_start, domain_duration, _) = self.domain(model);
                        let center_fraction =
                            ((span.start + span.end) / 2.0 - domain_start) / domain_duration;
                        let width = self.track_width();
                        let x = (center_fraction as f32 * width).clamp(0.0, width - 8.0);
                        let top = style::LANES_TOP
                            + span.lane as f32 * style::LANE_PITCH
                            + style::SPAN_HEIGHT
                            + 4.0;
                        let lines: Vec<_> = label
                            .split('\n')
                            .map(|line| {
                                div()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .child(line.to_owned())
                                    .into_any_element()
                            })
                            .collect();
                        track = track.child(
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(top))
                                .flex()
                                .flex_col()
                                .max_w(px(360.0))
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(6.0))
                                .bg(palette.alias_tooltip_bg)
                                .text_color(palette.alias_tooltip_label)
                                .text_size(px(11.0))
                                .line_height(px(16.0))
                                .children(lines),
                        );
                    }
                }
            }
        }

        div()
            .w_full()
            .flex_none()
            .border_b(dsh_ui_prelude::components::hairline())
            .border_color(palette.alias_border_l2)
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(px(style::PLOT_HEIGHT))
                    .overflow_hidden()
                    .bg(palette.alias_bg_layer_2)
                    .child(labels)
                    .child(track),
            )
    }
}
