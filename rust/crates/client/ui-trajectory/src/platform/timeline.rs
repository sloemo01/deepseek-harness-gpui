//! Browser (Leptos) port of `TrajectoryTimeline.tsx` — the Chrome-Network-style
//! overview swimlane above the trajectory ledger. Geometry, interaction, and
//! copy derive from the same presentation-free projection
//! (`derive_trajectory_timeline`) the GPUI port uses, so the two native
//! surfaces share the exact oracle model math.

use std::collections::BTreeSet;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::units::u132a::{
    TrajectoryTimeRange, TrajectoryTimelineMode, TrajectoryTimelineModel, TrajectoryTurnModel,
    Translator, derive_trajectory_timeline,
};
use crate::units::u142a::tooltip::{
    TimelineRecordDetail, timeline_record_detail, timeline_tooltip_label,
};

const MINIMUM_DRAG_PX: f64 = 3.0;
const MINIMUM_ZOOM_OPERATIONS: f64 = 4.0;
const EDGE_PAN_ZONE_FRACTION: f64 = 0.08;
const EDGE_PAN_STEP_FRACTION: f64 = 0.025;
const MAXIMUM_EDGE_PAN_PX: f64 = 32.0;
const TIMELINE_TOOLTIP_DELAY_MS: i32 = 500;

#[derive(Clone, Copy, PartialEq, Debug)]
struct FractionRange {
    start: f64,
    end: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct HoverPoint {
    fraction: f64,
    record_index: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct DragGesture {
    pointer_id: i32,
    anchor_time: f64,
    anchor_client_x: f64,
    record_index: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct PanGesture {
    anchor_client_x: f64,
    anchor_start: f64,
    moved: bool,
    pannable: bool,
    pointer_id: i32,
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
    let start = ((center - clamped_width / 2.0).max(minimum)).min(maximum - clamped_width);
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

fn set_var(element: &web_sys::HtmlElement, name: &str, value: &str) {
    let _ = element.style().set_property(name, value);
}

/// One span in the lanes layer. Dynamic geometry arrives through CSS custom
/// properties written via CSSOM so the strict CSP never parses inline style.
#[component]
fn TimelineSpan(
    span: crate::units::u132a::TrajectoryTimelineSpan,
    detail: TimelineRecordDetail,
    mode: TrajectoryTimelineMode,
    #[prop(into)] current: Signal<bool>,
    #[prop(into)] hovered: Signal<bool>,
    #[prop(into)] search_match: Signal<Option<bool>>,
    #[prop(into)] selected: Signal<Option<bool>>,
    t: Translator,
    on_hover: Callback<Option<u32>>,
) -> impl IntoView {
    let span_ref = NodeRef::<leptos::html::Span>::new();
    let left = span.start;
    let width = span.end - span.start;
    // The caller passes domain-relative values already normalized by the
    // parent effect; the raw domain positions are re-projected in the parent.
    let kind = span.kind;
    let is_error = span.is_error;
    let index = span.index;
    let lane = span.lane;

    let ttft_fraction = match (detail.ttft_ms, detail.decoding_ms) {
        (Some(ttft), Some(decoding)) if ttft + decoding > 0.0 => Some(ttft / (ttft + decoding)),
        _ => None,
    };
    let tooltip_text = timeline_tooltip_label(kind, Some(&detail), &t);

    Effect::new(move |_| {
        let Some(element) = span_ref.get() else {
            return;
        };
        let element: &web_sys::HtmlElement = element.unchecked_ref();
        set_var(
            element,
            "--trajectory-span-left",
            &format!("{}%", left * 100.0),
        );
        set_var(
            element,
            "--trajectory-span-width",
            &format!("{}%", width * 100.0),
        );
        set_var(
            element,
            "--trajectory-span-gap",
            &format!("min({}%, 1px)", width * 100.0 * 0.08),
        );
        set_var(element, "--trajectory-span-lane", &format!("{lane}"));
        match ttft_fraction {
            Some(fraction) => set_var(
                element,
                "--trajectory-assistant-ttft",
                &format!("{}%", fraction * 100.0),
            ),
            None => {
                let _ = element
                    .style()
                    .remove_property("--trajectory-assistant-ttft");
            }
        }
    });

    let tooltip = use_context::<RwSignal<Option<(u32, String, f64, f64)>>>();

    view! {
        <span
            node_ref=span_ref
            aria-hidden="true"
            class="tjtl-span"
            data-timeline-span=kind.as_str()
            data-timeline-record-index=index.to_string()
            data-assistant-timing=ttft_fraction.is_some().then_some("true")
            data-error=is_error.then_some("true")
            data-equal-duration=(mode == TrajectoryTimelineMode::Time).then_some("true")
            data-current=move || current.get().then_some("true")
            data-hovered=move || hovered.get().then_some("true")
            data-search-match=move || search_match.get().map(|matched| if matched { "true" } else { "false" })
            data-selected=move || selected.get().map(|in_range| if in_range { "true" } else { "false" })
            on:pointerenter=move |_| {
                on_hover.run(Some(index));
                if let Some(tooltip) = tooltip {
                    schedule_tooltip(tooltip, index, tooltip_text.clone());
                }
            }
            on:pointerleave=move |_| {
                on_hover.run(None);
                if let Some(tooltip) = tooltip {
                    cancel_tooltip(tooltip);
                }
            }
        ></span>
    }
}

fn schedule_tooltip(tooltip: RwSignal<Option<(u32, String, f64, f64)>>, index: u32, text: String) {
    // Tooltip positioning needs the span geometry, resolved when the delay
    // fires; the text and record identity are captured here.
    let text = std::rc::Rc::new(text);
    let window = web_sys::window();
    let Some(window) = window else {
        return;
    };
    let closure = wasm_bindgen::closure::Closure::once(move || {
        if let Some(span) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector(&format!("[data-timeline-record-index='{index}']"))
                    .ok()
                    .flatten()
            })
        {
            let rect = span.get_bounding_client_rect();
            tooltip.set(Some((
                index,
                (*text).clone(),
                rect.left() + rect.width() / 2.0,
                rect.bottom() + 6.0,
            )));
        }
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
        closure.as_ref().unchecked_ref(),
        TIMELINE_TOOLTIP_DELAY_MS,
    );
    closure.forget();
}

fn cancel_tooltip(tooltip: RwSignal<Option<(u32, String, f64, f64)>>) {
    tooltip.set(None);
}

/// The three fixed lane captions (input / model / tools).
#[component]
fn LaneLabels(t: Translator) -> impl IntoView {
    view! {
        <div class="tjtl-labels" aria-hidden="true">
            <span>{move || t.t("column.input", &[])}</span>
            <span>{move || t.t("column.model", &[])}</span>
            <span>{move || t.t("column.tools", &[])}</span>
        </div>
    }
}

/// Props mirroring `TrajectoryTimelineProps`; gestures travel back through
/// callbacks exactly as in the oracle.
#[component]
pub fn TrajectoryTimeline(
    t: Translator,
    #[prop(into)] turns: Signal<Vec<TrajectoryTurnModel>>,
    #[prop(into)] mode: Signal<TrajectoryTimelineMode>,
    #[prop(into)] range: Signal<Option<TrajectoryTimeRange>>,
    #[prop(into)] selected_index: Signal<Option<u32>>,
    #[prop(into)] search_match_indexes: Signal<Option<BTreeSet<u32>>>,
    on_range_change: Callback<Option<TrajectoryTimeRange>>,
    #[prop(optional)] on_record_select: Option<Callback<u32>>,
    #[prop(optional)] on_record_focus: Option<Callback<u32>>,
) -> impl IntoView {
    let model = Memo::new(move |_| derive_trajectory_timeline(&turns.get(), mode.get()));
    let detail_by_index = Memo::new(move |_| {
        let mut details = std::collections::HashMap::new();
        for turn in turns.get().iter() {
            for group in turn.groups.iter() {
                for cell in group.cells.iter() {
                    details.insert(cell.index, timeline_record_detail(cell));
                }
            }
        }
        details
    });

    let draft = RwSignal::new(None::<TrajectoryTimeRange>);
    let hover = RwSignal::new(None::<HoverPoint>);
    let panning = RwSignal::new(false);
    let viewport = RwSignal::new(None::<TrajectoryTimeRange>);
    let animate_viewport = RwSignal::new(false);
    let drag = RwSignal::new(None::<DragGesture>);
    let pan = RwSignal::new(None::<PanGesture>);
    let track_ref = NodeRef::<leptos::html::Div>::new();
    let tooltip = RwSignal::new(None::<(u32, String, f64, f64)>);
    provide_context(tooltip);

    // Selection outside the live domain clears itself, mirroring the oracle
    // effect pair.
    Effect::new(move |_| {
        if let (Some(model), Some(range)) = (model.get(), range.get()) {
            if range.end < model.start || range.start > model.end {
                on_range_change.run(None);
            }
        }
    });
    Effect::new(move |_| {
        if let Some(model) = model.get() {
            animate_viewport.set(false);
            viewport.update(|current| {
                if let Some(viewport) = current {
                    if viewport.end < model.start || viewport.start > model.end {
                        *current = None;
                    }
                }
            });
        }
    });
    // Keep the selected record inside a zoomed viewport.
    Effect::new(move |_| {
        let (Some(model), Some(selected)) = (model.get(), selected_index.get()) else {
            return;
        };
        let Some(span) = model.spans.iter().find(|span| span.index == selected) else {
            return;
        };
        animate_viewport.set(true);
        viewport.update(|current| {
            let Some(viewport) = current else {
                return;
            };
            if span.end > viewport.start && span.start < viewport.end {
                return;
            }
            let duration = (viewport.end - viewport.start).max(1.0);
            let desired = if span.end <= viewport.start {
                span.start
            } else {
                span.end - duration
            };
            let next_start = desired
                .max(model.start)
                .min((model.end - duration).max(model.start));
            if next_start != viewport.start {
                *current = Some(TrajectoryTimeRange {
                    start: next_start,
                    end: next_start + duration,
                });
            }
        });
    });

    // Wheel zoom around the cursor must be non-passive, so it is attached
    // outside the declarative event system.
    Effect::new(move |_| {
        let Some(track) = track_ref.get() else {
            return;
        };
        let track_element: web_sys::HtmlElement =
            track.unchecked_ref::<web_sys::HtmlElement>().clone();
        let track_for_wheel = track_element.clone();
        let closure =
            wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::WheelEvent| {
                event.prevent_default();
                let Some(model) = model.get_untracked() else {
                    return;
                };
                animate_viewport.set(false);
                let rect = track_for_wheel.get_bounding_client_rect();
                let anchor_fraction =
                    clamp_fraction((event.client_x() as f64 - rect.left()) / rect.width().max(1.0));
                let full_duration = (model.end - model.start).max(1.0);
                let (domain_start, domain_duration) = match viewport.get_untracked() {
                    None => (model.start, full_duration),
                    Some(viewport) => {
                        let duration = (viewport.end - viewport.start).max(1.0).min(full_duration);
                        let start = viewport.start.max(model.start).min(model.end - duration);
                        (start, duration)
                    }
                };
                let minimum = if mode.get_untracked() == TrajectoryTimelineMode::Sequence {
                    MINIMUM_ZOOM_OPERATIONS
                } else {
                    20.0
                };
                let next_duration = full_duration.min(
                    minimum
                        .min(full_duration)
                        .max(domain_duration * (event.delta_y() * 0.0015).exp()),
                );
                if next_duration >= full_duration * 0.999 {
                    viewport.set(None);
                    return;
                }
                let anchor_time = domain_start + anchor_fraction * domain_duration;
                let next_start = (anchor_time - anchor_fraction * next_duration)
                    .max(model.start)
                    .min(model.end - next_duration);
                viewport.set(Some(TrajectoryTimeRange {
                    start: next_start,
                    end: next_start + next_duration,
                }));
            }) as Box<dyn FnMut(_)>);
        let options = web_sys::AddEventListenerOptions::new();
        options.set_passive(false);
        let _ = track_element.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            closure.as_ref().unchecked_ref(),
            &options,
        );
        closure.forget();
    });

    let fraction_at = |event: &leptos::ev::PointerEvent, element: &web_sys::HtmlElement| -> f64 {
        let rect = element.get_bounding_client_rect();
        clamp_fraction((event.client_x() as f64 - rect.left()) / rect.width().max(1.0))
    };

    let record_index_at = |event: &leptos::ev::PointerEvent| -> Option<u32> {
        let target = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())?;
        let host = target
            .closest("[data-timeline-record-index]")
            .ok()
            .flatten()?;
        host.get_attribute("data-timeline-record-index")
            .and_then(|value| value.parse::<u32>().ok())
    };

    let domain = move || -> Option<(TrajectoryTimelineModel, f64, f64, f64)> {
        let model = model.get()?;
        let full_duration = (model.end - model.start).max(1.0);
        let viewport_duration = viewport
            .get()
            .map(|viewport| (viewport.end - viewport.start).max(1.0))
            .unwrap_or(full_duration)
            .min(full_duration);
        let (domain_start, domain_duration) = match viewport.get() {
            None => (model.start, full_duration),
            Some(viewport) => (
                viewport
                    .start
                    .max(model.start)
                    .min(model.end - viewport_duration),
                viewport_duration,
            ),
        };
        Some((model, domain_start, domain_duration, full_duration))
    };

    let on_pointer_down = move |event: leptos::ev::PointerEvent| {
        let Some(element) = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        if event.button() == 2 {
            pan.set(Some(PanGesture {
                anchor_client_x: event.client_x() as f64,
                anchor_start: domain().map(|(_, start, _, _)| start).unwrap_or(0.0),
                moved: false,
                pannable: viewport.get_untracked().is_some(),
                pointer_id: event.pointer_id(),
            }));
            if viewport.get_untracked().is_some() {
                animate_viewport.set(false);
            }
            panning.set(true);
            let _ = element.set_pointer_capture(event.pointer_id());
            return;
        }
        if event.button() != 0 {
            return;
        }
        let Some((model, domain_start, domain_duration, _)) = domain() else {
            return;
        };
        let _ = model;
        let anchor = fraction_at(&event, &element);
        let anchor_time = domain_start + anchor * domain_duration;
        let record_index = record_index_at(&event);
        hover.set(Some(HoverPoint {
            fraction: anchor,
            record_index,
        }));
        drag.set(Some(DragGesture {
            pointer_id: event.pointer_id(),
            anchor_time,
            anchor_client_x: event.client_x() as f64,
            record_index,
        }));
        let _ = element.set_pointer_capture(event.pointer_id());
        draft.set(Some(TrajectoryTimeRange {
            start: anchor_time,
            end: anchor_time,
        }));
    };

    let on_pointer_move = move |event: leptos::ev::PointerEvent| {
        let Some(element) = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let Some((model, domain_start, domain_duration, _)) = domain() else {
            return;
        };
        let rect = element.get_bounding_client_rect();
        let fraction = fraction_at(&event, &element);
        hover.set(Some(HoverPoint {
            fraction,
            record_index: record_index_at(&event),
        }));
        if let Some(pan_state) = pan.get() {
            if pan_state.pointer_id == event.pointer_id() {
                if (event.client_x() as f64 - pan_state.anchor_client_x).abs() >= MINIMUM_DRAG_PX {
                    pan.update(|state| {
                        if let Some(state) = state.as_mut() {
                            state.moved = true;
                        }
                    });
                }
                if pan_state.pannable {
                    let delta = (event.client_x() as f64 - pan_state.anchor_client_x)
                        / rect.width().max(1.0);
                    let next_start = (pan_state.anchor_start - delta * domain_duration)
                        .max(model.start)
                        .min(model.end - domain_duration);
                    viewport.set(Some(TrajectoryTimeRange {
                        start: next_start,
                        end: next_start + domain_duration,
                    }));
                }
                return;
            }
        }
        let Some(drag_state) = drag.get() else {
            return;
        };
        if drag_state.pointer_id != event.pointer_id() {
            return;
        }
        let mut next_domain_start = domain_start;
        if viewport.get_untracked().is_some() {
            let local_x = event.client_x() as f64 - rect.left();
            let edge_width = (rect.width() * EDGE_PAN_ZONE_FRACTION)
                .max(1.0)
                .min(MAXIMUM_EDGE_PAN_PX);
            let direction = if local_x < edge_width {
                -1.0
            } else if local_x > rect.width() - edge_width {
                1.0
            } else {
                0.0
            };
            if direction != 0.0 {
                let edge_distance = if direction < 0.0 {
                    edge_width - local_x
                } else {
                    local_x - (rect.width() - edge_width)
                };
                let strength = clamp_fraction(edge_distance / edge_width);
                let desired = domain_start
                    + direction * domain_duration * EDGE_PAN_STEP_FRACTION * strength.max(0.2);
                next_domain_start = desired.max(model.start).min(model.end - domain_duration);
                if next_domain_start != domain_start {
                    animate_viewport.set(false);
                    viewport.set(Some(TrajectoryTimeRange {
                        start: next_domain_start,
                        end: next_domain_start + domain_duration,
                    }));
                }
            }
        }
        let point_time = next_domain_start + fraction * domain_duration;
        let ordered = ordered_range(drag_state.anchor_time, point_time);
        draft.set(Some(TrajectoryTimeRange {
            start: ordered.start,
            end: ordered.end,
        }));
    };

    let on_pointer_end = move |event: leptos::ev::PointerEvent| {
        if let Some(pan_state) = pan.get() {
            if pan_state.pointer_id == event.pointer_id() {
                let moved = pan_state.moved
                    || (event.client_x() as f64 - pan_state.anchor_client_x).abs()
                        >= MINIMUM_DRAG_PX;
                pan.set(None);
                panning.set(false);
                if !moved {
                    on_range_change.run(None);
                }
                return;
            }
        }
        let Some(drag_state) = drag.get() else {
            return;
        };
        if drag_state.pointer_id != event.pointer_id() {
            return;
        }
        let Some((model, domain_start, domain_duration, full_duration)) = domain() else {
            return;
        };
        let Some(element) = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let point_fraction = fraction_at(&event, &element);
        let point_time = domain_start + point_fraction * domain_duration;
        let selected = ordered_range(drag_state.anchor_time, point_time);
        hover.set(Some(HoverPoint {
            fraction: point_fraction,
            record_index: record_index_at(&event),
        }));
        drag.set(None);
        draft.set(None);
        let click = (event.client_x() as f64 - drag_state.anchor_client_x).abs() < MINIMUM_DRAG_PX;
        let clicked = if click {
            drag_state
                .record_index
                .and_then(|index| model.spans.iter().find(|span| span.index == index))
        } else {
            None
        };
        if let Some(span) = clicked {
            on_range_change.run(None);
            if let Some(select) = on_record_select {
                select.run(span.index);
            }
            return;
        }
        let minimum_selection_duration =
            domain_duration.min(full_duration / model.spans.len().max(1) as f64);
        let committed = if selected.end - selected.start < minimum_selection_duration {
            let center = if click {
                selected.start
            } else {
                (selected.start + selected.end) / 2.0
            };
            centered_range(center, minimum_selection_duration, model.start, model.end)
        } else {
            selected
        };
        on_range_change.run(Some(TrajectoryTimeRange {
            start: committed.start,
            end: committed.end,
        }));
        if click {
            let timeline_point = selected.start;
            let nearest = model
                .spans
                .iter()
                .fold(model.spans[0].clone(), |candidate, span| {
                    let distance = |span: &crate::units::u132a::TrajectoryTimelineSpan| {
                        if timeline_point < span.start {
                            span.start - timeline_point
                        } else if timeline_point > span.end {
                            timeline_point - span.end
                        } else {
                            0.0
                        }
                    };
                    if distance(span) < distance(&candidate) {
                        span.clone()
                    } else {
                        candidate
                    }
                });
            if let Some(focus) = on_record_focus {
                focus.run(nearest.index);
            }
        }
    };

    let on_pointer_cancel = move |_| {
        drag.set(None);
        pan.set(None);
        draft.set(None);
        hover.set(None);
        panning.set(false);
    };

    view! {
        <section class="tjtl-root" aria-label=move || t.t("timeline.aria", &[])>
            <div class="tjtl-plot">
                <LaneLabels t=t/>
                {move || {
                    let Some((model, domain_start, domain_duration, full_duration)) = domain() else {
                        return view! {
                            <div class="tjtl-track">
                                <span class="tjtl-empty">{t.t("timeline.noTimingData", &[])}</span>
                            </div>
                        }.into_any();
                    };
                    let domain_left = -(domain_start - model.start) / domain_duration * 100.0;
                    let domain_width = full_duration / domain_duration * 100.0;
                    let committed = range.get().map(|range| {
                        range_fraction(range, domain_start, domain_duration, model.start, model.end)
                    });
                    let draft_fraction = draft.get().map(|draft| {
                        range_fraction(draft, domain_start, domain_duration, model.start, model.end)
                    });
                    let visible_range = draft_fraction.or(committed);
                    let active_range = draft.get().or_else(|| range.get());
                    let lanes_ref = NodeRef::<leptos::html::Div>::new();
                    let boundaries_ref = NodeRef::<leptos::html::Div>::new();
                    let selection_ref = NodeRef::<leptos::html::Div>::new();
                    let edges_ref = NodeRef::<leptos::html::Div>::new();
                    Effect::new(move |_| {
                        for node in [lanes_ref.get(), boundaries_ref.get()].into_iter().flatten() {
                            let element: &web_sys::HtmlElement = node.unchecked_ref();
                            set_var(element, "--trajectory-domain-left", &format!("{domain_left}%"));
                            set_var(element, "--trajectory-domain-width", &format!("{domain_width}%"));
                        }
                    });
                    if let Some(range) = visible_range {
                        let left = format!("{}%", range.start * 100.0);
                        let width = format!("{}%", (range.end - range.start) * 100.0);
                        for node in [selection_ref.get(), edges_ref.get()].into_iter().flatten() {
                            let element: &web_sys::HtmlElement = node.unchecked_ref();
                            set_var(element, "--trajectory-selection-left", &left);
                            set_var(element, "--trajectory-selection-width", &width);
                        }
                    }
                    let spans = model.spans.clone();
                    let boundaries = model.turn_boundaries.clone();
                    let selected_now = selected_index.get();
                    let search_now = search_match_indexes.get();
                    let details = detail_by_index.get();
                    let is_time = mode.get() == TrajectoryTimelineMode::Time;
                    let is_dragging = draft.get().is_some();
                    view! {
                        <div
                            node_ref=track_ref
                            class="tjtl-track"
                            data-panning=move || panning.get().then_some("true")
                            aria-label=move || t.t("timeline.overviewAria", &[])
                            tabindex="0"
                            on:keydown=move |event| {
                                if event.key() == "Escape" && range.get_untracked().is_some() {
                                    event.prevent_default();
                                    on_range_change.run(None);
                                }
                            }
                            on:pointerdown=on_pointer_down
                            on:pointermove=on_pointer_move
                            on:pointerup=on_pointer_end
                            on:pointercancel=on_pointer_cancel
                            on:pointerleave=move |_| {
                                if drag.get_untracked().is_none() && pan.get_untracked().is_none() {
                                    hover.set(None);
                                }
                            }
                            on:dblclick=move |event| {
                                event.prevent_default();
                                on_range_change.run(None);
                            }
                            on:contextmenu=move |event| event.prevent_default()
                        >
                            {move || {
                                let hover_state = hover.get();
                                (hover_state.is_some() && hover_state.and_then(|point| point.record_index).is_none() && draft.get().is_none()).then(|| {
                                    let fraction = hover_state.map(|point| point.fraction).unwrap_or(0.0);
                                    let line_ref = NodeRef::<leptos::html::Div>::new();
                                    Effect::new(move |_| {
                                        if let Some(node) = line_ref.get() {
                                            set_var(node.unchecked_ref(), "--trajectory-hover-left", &format!("{}%", fraction * 100.0));
                                        }
                                    });
                                    view! { <div node_ref=line_ref class="tjtl-hoverLine" data-timeline-hover-line="" aria-hidden="true"></div> }
                                })
                            }}
                            {visible_range.map(|_| view! {
                                <div node_ref=selection_ref class="tjtl-selection" data-dragging=is_dragging.then_some("true") aria-hidden="true"></div>
                                <div node_ref=edges_ref class="tjtl-selectionEdges" data-dragging=is_dragging.then_some("true") aria-hidden="true"></div>
                            })}
                            <div
                                node_ref=boundaries_ref
                                class="tjtl-turnBoundaries"
                                data-animate-viewport=move || animate_viewport.get().then_some("true")
                                aria-hidden="true"
                            >
                                {boundaries.iter().filter(|boundary| {
                                    boundary.time > model.start
                                        && boundary.time >= domain_start
                                        && boundary.time <= domain_start + domain_duration
                                }).map(|boundary| {
                                    let left = format!("{}%", (boundary.time - model.start) / full_duration * 100.0);
                                    let boundary_ref = NodeRef::<leptos::html::Span>::new();
                                    Effect::new(move |_| {
                                        if let Some(node) = boundary_ref.get() {
                                            set_var(node.unchecked_ref(), "--trajectory-turn-left", &left);
                                        }
                                    });
                                    view! {
                                        <span node_ref=boundary_ref class="tjtl-turnBoundary" data-turn=boundary.turn.to_string()></span>
                                    }
                                }).collect_view()}
                            </div>
                            <div
                                node_ref=lanes_ref
                                class="tjtl-lanes"
                                data-animate-viewport=move || animate_viewport.get().then_some("true")
                                data-timeline-domain=""
                            >
                                {spans.iter().filter(|span| {
                                    Some(span.index) == selected_now
                                        || (span.end >= domain_start && span.start <= domain_start + domain_duration)
                                }).map(|span| {
                                    let detail = details.get(&span.index).copied().unwrap_or_default();
                                    let left = (span.start - model.start) / full_duration;
                                    let width = (span.end - span.start) / full_duration;
                                    let index = span.index;
                                    let in_active_range = active_range.map(|range| {
                                        span.start <= range.end && span.end >= range.start
                                    });
                                    let is_current = selected_now == Some(index);
                                    let search_state = search_now.as_ref().map(|set| set.contains(&index));
                                    let mut projected = span.clone();
                                    // Spans position inside the lanes layer, whose own left/width
                                    // encode the viewport: percentages are fractions of the full
                                    // domain, matching the oracle's nested percentage math.
                                    projected.start = left + model.start;
                                    projected.end = left + width + model.start;
                                    let lane_span = crate::units::u132a::TrajectoryTimelineSpan {
                                        start: left,
                                        end: left + width,
                                        ..span.clone()
                                    };
                                    let _ = projected;
                                    let _ = is_time;
                                    view! {
                                        <TimelineSpan
                                            span=lane_span
                                            detail=detail
                                            mode=mode.get()
                                            current=Signal::derive(move || is_current)
                                            hovered=Signal::derive(move || hover.get().and_then(|point| point.record_index) == Some(index))
                                            search_match=Signal::derive(move || search_state)
                                            selected=Signal::derive(move || in_active_range)
                                            t=t
                                            on_hover=Callback::new(move |_: Option<u32>| {})
                                        />
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    }.into_any()
                }}
            </div>
            {move || tooltip.get().map(|(_, text, x, y)| {
                let tip_ref = NodeRef::<leptos::html::Div>::new();
                Effect::new(move |_| {
                    if let Some(node) = tip_ref.get() {
                        let element: &web_sys::HtmlElement = node.unchecked_ref();
                        set_var(element, "left", &format!("{}px", (x - 40.0).max(4.0)));
                        set_var(element, "top", &format!("{y}px"));
                    }
                });
                view! { <div node_ref=tip_ref class="tjtl-tooltip" role="tooltip">{text}</div> }
            })}
        </section>
    }
}
