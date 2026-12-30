//! Timed-report schedule: one reverse wall-clock ruler shared by every hierarchy level.
//!
//! Oracle: `packages/experimental/timeline/src/client/Schedule.tsx` (0.3.0-rc.3) and the
//! `.timeline-schedule` rules of `timeline.css`. Focus changes column width and scale, never
//! report identity. The browser's container queries become widths measured on the prior frame.

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, AnyElement, ClickEvent, Hsla, Pixels, ScrollHandle, ScrollWheelEvent, Window, canvas,
    div, point, px,
};
use dsh_ui_prelude::theme::{ActiveTheme, Theme};

use super::{PanelEvent, TimelinePanelView};
use crate::units::u053b::periods::{format_duration, format_period, report_periods, saved_period};
use crate::units::u053b::policy::{HISTORY_MS, MINUTE_MS, minute_at};
use crate::units::u053b::records::{IntervalReport, ReportSource, TimelineView};
use crate::units::u053b::time_scale::{TimeScale, scale_at, zoom_for};
use crate::units::u057b::store::{DetailTarget, ViewLevel, ViewLevelName};
use crate::units::u057c::copy;
use crate::units::u057c::style;

const HOUR: f64 = 3_600_000.0;
const RULER_WIDTH: f32 = 52.0;
const MIN_COLUMN: f32 = 48.0;
const FONT_SIZE: f64 = 13.0;
/// `.timeline-scroll` and `.timeline-column-headers` border width.
const FRAME_BORDER: f32 = 1.25;

/// Scroll and measurement state the browser keeps in DOM nodes.
#[derive(Default)]
pub(super) struct ScheduleUi {
    scroll: ScrollHandle,
    horizontal: ScrollHandle,
    /// Width of `.timeline-viewport`, measured after the previous paint.
    width: Rc<Cell<f32>>,
    /// The vertical offset this view last applied, to tell a user scroll from its own.
    applied: Cell<Option<f32>>,
}

/// The values `Schedule` derives from props on each render.
struct Frame<'a> {
    anchor: f64,
    live_anchor: f64,
    past_live_window: bool,
    scales: Vec<f64>,
    configured: usize,
    spans: Vec<f64>,
    blocks: Vec<&'a IntervalReport>,
    latest: Option<&'a IntervalReport>,
    new_reports: bool,
    history_report: Option<Option<String>>,
    first_level: usize,
    can_collapse: bool,
    level: Option<usize>,
    viewport: f64,
}

impl<'a> Frame<'a> {
    fn new(panel: &TimelinePanelView, view: &'a TimelineView, viewport: f64) -> Self {
        let state = &panel.state;
        let clock = minute_at(panel.playback.now);
        // Newly saved reports may end after the last minute tick; show them without a faster clock.
        let live_anchor = view
            .reports
            .iter()
            .filter(|report| report.end < clock + MINUTE_MS)
            .fold(clock, |latest, report| latest.max(report.end));
        let anchor = state.anchor.unwrap_or(live_anchor);
        let configured = report_periods(&panel.settings.cadence);
        let depth = view
            .reports
            .iter()
            .map(|report| report.level as usize + 1)
            .fold(configured.len(), usize::max);
        let spans = (0..depth)
            .map(|index| {
                configured.get(index).copied().unwrap_or_else(|| {
                    view.reports
                        .iter()
                        .rev()
                        .find(|report| report.level as usize == index)
                        .and_then(saved_period)
                        .unwrap_or(MINUTE_MS)
                })
            })
            .collect::<Vec<_>>();
        let mut blocks: Vec<&IntervalReport> = view.reports.iter().collect();
        blocks.sort_by(|a, b| b.end.total_cmp(&a.end));
        let latest = blocks
            .iter()
            .copied()
            .find(|report| report.end <= live_anchor);
        let last_received = view.reports.last().map(|report| report.id.clone());
        let new_reports = matches!(&state.history_report, Some(seen) if *seen != last_received)
            && last_received.is_some();
        let history_report = if state.anchor.is_none() {
            Some(last_received)
        } else {
            state.history_report.clone()
        };
        let available =
            |report: &&IntervalReport| report.end > anchor - HISTORY_MS && report.start < anchor;
        let first_level = (0..spans.len())
            .find(|index| {
                blocks
                    .iter()
                    .copied()
                    .filter(available)
                    .any(|report| report.level as usize == *index)
            })
            .unwrap_or(0);
        let can_collapse = spans.len() > 1;
        let level = match state.level {
            ViewLevel::Named(ViewLevelName::All) if can_collapse => None,
            ViewLevel::Level(index) if (index as usize) < spans.len() => Some(index as usize),
            _ => Some(first_level),
        };
        Self {
            anchor,
            live_anchor,
            past_live_window: anchor <= live_anchor - HISTORY_MS,
            scales: vec![2.0, 24.0, 120.0, 360.0, 1200.0, 3600.0, viewport * 60.0],
            configured: configured.len(),
            spans,
            blocks,
            latest,
            new_reports,
            history_report,
            first_level,
            can_collapse,
            level,
            viewport,
        }
    }

    fn available(&self) -> impl Iterator<Item = &IntervalReport> {
        self.blocks
            .iter()
            .copied()
            .filter(|report| report.end > self.anchor - HISTORY_MS && report.start < self.anchor)
    }

    fn min_density(&self) -> f64 {
        self.viewport / (HISTORY_MS / HOUR)
    }

    /// Oracle `windowFor`: the zoom and scroll that fit a column's nearby reports.
    fn window_for(
        &self,
        index: usize,
        target: Option<&IntervalReport>,
        at: f64,
        near: f64,
    ) -> (f64, f64) {
        let candidates = self
            .blocks
            .iter()
            .copied()
            .filter(|report| {
                report.level as usize == index && report.end > at - HISTORY_MS && report.start < at
            })
            .collect::<Vec<_>>();
        let distance =
            |report: &IntervalReport| (report.start - near).max(near - report.end).max(0.0);
        let nearest = target.or_else(|| {
            candidates.iter().copied().fold(
                None,
                |best: Option<&IntervalReport>, report| match best {
                    Some(best) if distance(best) <= distance(report) => Some(best),
                    _ => Some(report),
                },
            )
        });
        let position = nearest
            .and_then(|nearest| candidates.iter().position(|report| report.id == nearest.id))
            .map_or(-1, |index| index as isize);
        let first = (position - 1).min(candidates.len() as isize - 3).max(0) as usize;
        let mut durations = candidates
            .iter()
            .skip(first)
            .take(3)
            .map(|report| report.end - report.start)
            .collect::<Vec<_>>();
        durations.sort_by(f64::total_cmp);
        let span = self.spans[index];
        let typical = MINUTE_MS.max(match target {
            None => durations.get(durations.len() / 2).copied().unwrap_or(span),
            Some(target) => target.end - target.start,
        });
        let fitted = (self.viewport * HOUR) / (typical * 4.0);
        let readable = match target {
            Some(target) if target.end - target.start < MINUTE_MS => {
                (FONT_SIZE * 8.0 * HOUR) / (target.end - target.start).max(1.0)
            }
            _ => 0.0,
        };
        let density = self
            .min_density()
            .max((self.viewport * 60.0).min(fitted.max(readable)));
        let next = TimeScale::new(at, density);
        let offset = 0.0f64
            .max((next.height - self.viewport).min(
                next.position(nearest.map_or(at, |report| report.end)) - self.viewport * 0.08,
            ));
        (zoom_for(density, &self.scales), at - next.time(offset))
    }
}

/// Short month names as `Intl.DateTimeFormat` writes them with `month: 'short'`.
fn short_month(language: &str, month: usize) -> &'static str {
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DE: [&str; 12] = [
        "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.",
        "Dez.",
    ];
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
    ];
    const FR: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    const RU: [&str; 12] = [
        "янв.",
        "февр.",
        "мар.",
        "апр.",
        "мая",
        "июн.",
        "июл.",
        "авг.",
        "сент.",
        "окт.",
        "нояб.",
        "дек.",
    ];
    const PT: [&str; 12] = [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ];
    let names = match language {
        "de" => &DE,
        "es" => &ES,
        "fr" => &FR,
        "ru" => &RU,
        "pt" => &PT,
        _ => &EN,
    };
    names[month.min(11)]
}

/// `toLocaleString(locale, options)` for the options `Schedule.tsx` passes: a short month and
/// day, a two-digit hour and minute (plus seconds when `precise`), or either part alone.
fn locale_label(ms: f64, language: &str, date: bool, clock: bool, precise: bool) -> String {
    use chrono::{Datelike, Timelike};
    let Some(time) =
        chrono::DateTime::from_timestamp_millis(ms as i64).map(|t| t.with_timezone(&chrono::Local))
    else {
        return String::new();
    };
    let language = language.split(['-', '_']).next().unwrap_or(language);
    let (month, day) = (time.month0() as usize, time.day());
    let date = date.then(|| match language {
        "zh" | "ja" => format!("{}月{day}日", month + 1),
        "en" => format!("{} {day}", short_month(language, month)),
        "de" => format!("{day}. {}", short_month(language, month)),
        "pt" => format!("{day} de {}", short_month(language, month)),
        _ => format!("{day} {}", short_month(language, month)),
    });
    let seconds = if precise {
        format!(":{:02}", time.second())
    } else {
        String::new()
    };
    let clock = clock.then(|| {
        if language == "en" {
            let (pm, hour) = time.hour12();
            format!(
                "{hour:02}:{:02}{seconds} {}",
                time.minute(),
                if pm { "PM" } else { "AM" }
            )
        } else {
            format!("{:02}:{:02}{seconds}", time.hour(), time.minute())
        }
    });
    match (date, clock) {
        (Some(date), Some(clock)) if matches!(language, "zh" | "ja") => format!("{date} {clock}"),
        (Some(date), Some(clock)) => format!("{date}, {clock}"),
        (Some(part), None) | (None, Some(part)) => part,
        (None, None) => String::new(),
    }
}

/// Oracle `time()`: a month, day and minute (plus seconds when `precise`).
fn time_label(ms: f64, language: &str, precise: bool) -> String {
    locale_label(ms, language, true, true, precise)
}

/// Oracle `tickLabel()`: the date when it differs from the anchor's or the view spans a day;
/// the time unless the view spans a day.
fn tick_label(ms: f64, anchor: f64, day_span: bool, language: &str) -> String {
    let local = |ms: f64| {
        chrono::DateTime::from_timestamp_millis(ms as i64).map(|t| t.with_timezone(&chrono::Local))
    };
    let other_day = match (local(ms), local(anchor)) {
        (Some(time), Some(anchor)) => time.date_naive() != anchor.date_naive(),
        _ => false,
    };
    locale_label(ms, language, other_day || day_span, !day_span, false)
}

fn mix(base: impl Into<Hsla>, color: impl Into<Hsla>, amount: f32) -> Hsla {
    let color: Hsla = color.into();
    base.into().blend(color.opacity(amount))
}

fn level_color(theme: &Theme, level: usize) -> Hsla {
    style::level_color(theme, level as u32).into()
}

impl TimelinePanelView {
    /// Oracle `zoomAt`: rescale around a pointer offset inside the viewport.
    fn schedule_zoom_at(&mut self, frame: &Frame<'_>, value: f64, pointer: f64, scroll_top: f64) {
        let zoom = value.clamp(0.0, (frame.scales.len() - 1) as f64);
        let current = self.state.zoom.unwrap_or(0.0);
        let scale = TimeScale::new(
            frame.anchor,
            scale_at(current, &frame.scales).max(frame.min_density()),
        );
        let next_scale = scale_at(zoom, &frame.scales).max(frame.min_density());
        let at_pointer = scale.time(scroll_top + pointer);
        let next = TimeScale::new(frame.anchor, next_scale);
        let next_offset = 0.0f64.max(
            (next.height - frame.viewport)
                .max(0.0)
                .min(next.position(at_pointer) - pointer),
        );
        let pinned = self.state.anchor.is_some() || next_offset > 0.0;
        self.state.zoom = Some(zoom);
        self.state.anchor = pinned.then_some(frame.anchor);
        self.state.history_report = if pinned {
            frame.history_report.clone()
        } else {
            None
        };
        self.state.scroll_ms = frame.anchor - next.time(next_offset);
    }

    /// Oracle `focus`: widen one column and fit its reports, or one report.
    fn schedule_focus(
        &mut self,
        frame: &Frame<'_>,
        index: usize,
        target: Option<&IntervalReport>,
        offset: f64,
    ) {
        let scale = self.schedule_scale(frame);
        let next_anchor = if target.is_none() && !frame.past_live_window {
            frame.live_anchor
        } else {
            frame.anchor
        };
        let (zoom, scroll_ms) = frame.window_for(
            index,
            target,
            next_anchor,
            scale.time(offset + frame.viewport * 0.35),
        );
        let pinned = self.state.anchor.is_some() || scroll_ms > 0.0;
        self.state.level = ViewLevel::Level(index as u32);
        self.state.zoom = Some(zoom);
        self.state.scroll_ms = scroll_ms;
        self.state.anchor = pinned.then_some(next_anchor);
        self.state.history_report = if pinned {
            frame.history_report.clone()
        } else {
            None
        };
    }

    fn schedule_zoom(&self, frame: &Frame<'_>) -> (f64, f64) {
        match self.state.zoom {
            Some(zoom) => (zoom, self.state.scroll_ms),
            None => frame.window_for(
                frame.level.unwrap_or(frame.first_level),
                None,
                frame.anchor,
                frame.anchor - self.state.scroll_ms,
            ),
        }
    }

    fn schedule_scale(&self, frame: &Frame<'_>) -> TimeScale {
        let (zoom, _) = self.schedule_zoom(frame);
        TimeScale::new(
            frame.anchor,
            scale_at(zoom, &frame.scales).max(frame.min_density()),
        )
    }

    fn schedule_offset(&self, frame: &Frame<'_>) -> f64 {
        let (_, scroll_ms) = self.schedule_zoom(frame);
        let scale = self.schedule_scale(frame);
        let height = frame.viewport.max(scale.height);
        let follow_latest =
            self.state.anchor.is_none() && self.state.zoom.is_some() && self.state.scroll_ms > 0.0;
        let position = if follow_latest {
            scale.position(
                frame
                    .available()
                    .next()
                    .map_or(frame.anchor, |report| report.end),
            ) - frame.viewport * 0.08
        } else {
            scale.position(frame.anchor - scroll_ms)
        };
        0.0f64.max((height - frame.viewport).min(position))
    }

    /// `+`, `=` and `-` on the focused panel zoom the schedule around its middle.
    pub(super) fn schedule_key_zoom(&mut self, key: &str, window: &Window) -> bool {
        let Some(view) = self.view.clone() else {
            return false;
        };
        let step = match key {
            "+" | "=" => 1.0,
            "-" => -1.0,
            _ => return false,
        };
        let frame = Frame::new(self, &view, schedule_viewport(window));
        let (zoom, _) = self.schedule_zoom(&frame);
        let top = -f64::from(self.schedule.scroll.offset().y);
        self.schedule_zoom_at(&frame, zoom + step, frame.viewport / 2.0, top);
        true
    }

    pub(super) fn render_schedule(
        &mut self,
        view: &TimelineView,
        language: &str,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let surface = self.surface(cx);
        let viewport = schedule_viewport(window);
        #[cfg(feature = "test-support")]
        super::super::measurement::count(|counts| counts.report_inputs += view.reports.len());
        let mut frame = Frame::new(self, view, viewport);
        // A scroll the user made since the last frame becomes the oracle `onScroll` update.
        let scroll_top = -f64::from(self.schedule.scroll.offset().y);
        if let Some(applied) = self.schedule.applied.get()
            && (scroll_top - f64::from(applied)).abs() >= 1.0
        {
            let (zoom, _) = self.schedule_zoom(&frame);
            let scroll_ms = frame.anchor - self.schedule_scale(&frame).time(scroll_top);
            let pinned = scroll_ms > 0.0 || frame.past_live_window;
            self.state.zoom = Some(zoom);
            self.state.scroll_ms = scroll_ms;
            self.state.anchor = pinned.then_some(frame.anchor);
            self.state.history_report = if pinned {
                frame.history_report.clone()
            } else {
                None
            };
            frame = Frame::new(self, view, viewport);
        }
        // Fit once when reports arrive. Only user navigation freezes the live anchor.
        if self.state.zoom.is_none() && frame.available().next().is_some() {
            let (zoom, scroll_ms) = self.schedule_zoom(&frame);
            self.state.zoom = Some(zoom);
            self.state.scroll_ms = scroll_ms;
            frame = Frame::new(self, view, viewport);
        }
        let (zoom, _) = self.schedule_zoom(&frame);
        let scale = self.schedule_scale(&frame);
        let pixels_per_hour = scale_at(zoom, &frame.scales).max(frame.min_density());
        let height = viewport.max(scale.height);
        let offset = self.schedule_offset(&frame);
        if (scroll_top - offset).abs() > 0.5 {
            self.schedule
                .scroll
                .set_offset(point(px(0.0), px(-offset as f32)));
        }
        self.schedule.applied.set(Some(offset as f32));

        let theme = cx.theme().clone();
        let p = theme.palette;
        let frame_border = mix(p.alias_border_l1, p.alias_label_secondary, 0.35);
        let level = frame.level;
        let fr = |index: usize| if level == Some(index) { 12.0f32 } else { 1.0 };
        let total_fr: f32 = (0..frame.spans.len()).map(fr).sum();
        let measured = self.schedule.width.get();
        let inner = (measured - RULER_WIDTH - FRAME_BORDER * 2.0).max(0.0);
        let column_width = |index: usize| (inner * fr(index) / total_fr.max(1.0)).max(MIN_COLUMN);
        let min_width = RULER_WIDTH + frame.spans.len() as f32 * MIN_COLUMN + FRAME_BORDER * 2.0;

        let upper = scale.time((offset - viewport).max(0.0));
        let lower = scale.time(offset + viewport * 2.0);
        let major = scale.ticks(
            (offset - viewport).max(0.0),
            viewport * 3.0,
            FONT_SIZE * 8.0,
        );
        let minor = scale
            .ticks(
                (offset - viewport).max(0.0),
                viewport * 3.0,
                FONT_SIZE * 3.0,
            )
            .into_iter()
            .filter(|tick| {
                !major.contains(tick)
                    && major.iter().all(|value| {
                        (scale.position(*value) - scale.position(*tick)).abs() > FONT_SIZE * 1.6
                    })
            })
            .collect::<Vec<_>>();
        let day_span = (viewport / pixels_per_hour) * HOUR >= 86_400_000.0;
        let anchor = frame.anchor;

        // `.timeline-column-headers`
        let mut headers = div()
            .flex()
            .w_full()
            .overflow_hidden()
            .border_t(px(FRAME_BORDER))
            .border_l(px(FRAME_BORDER))
            .border_r(px(FRAME_BORDER))
            .border_color(frame_border)
            .rounded_t(px(dsh_ui_prelude::metrics::radius::MD))
            .bg(surface)
            .child(
                div()
                    .flex_none()
                    .w(px(RULER_WIDTH))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(p.alias_label_secondary)
                    .child(copy::translate(language, "time", &[])),
            );
        for (index, span) in frame.spans.iter().copied().enumerate() {
            let pressed = level == Some(index);
            let color = level_color(&theme, index);
            let history = index >= frame.configured;
            let can_collapse = frame.can_collapse;
            headers = headers.child(
                div()
                    .id(("timeline-column-header", index))
                    .flex_none()
                    .w(px(column_width(index)))
                    .min_w_0()
                    .min_h(px(38.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .px(px(2.0))
                    .py(px(6.0))
                    .border_l(px(0.5))
                    .border_color(p.alias_border_l1)
                    .text_size(px(11.0))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .map(|this| {
                        if pressed {
                            this.text_color(p.alias_label_primary)
                                .bg(mix(surface, color, 0.05))
                                .border_b_2()
                                .border_color(color)
                        } else {
                            this.text_color(p.alias_label_secondary)
                        }
                    })
                    .child(div().flex_none().size(px(6.0)).rounded_full().map(|this| {
                        if history {
                            this.border_1().border_color(color)
                        } else {
                            this.bg(color)
                        }
                    }))
                    .child(div().overflow_hidden().child(format_period(span)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let Some(view) = this.view.clone() else {
                            return;
                        };
                        let frame = Frame::new(this, &view, schedule_viewport(window));
                        if can_collapse && frame.level == Some(index) {
                            this.state.level = ViewLevel::Named(ViewLevelName::All);
                        } else {
                            let offset = this.schedule_offset(&frame);
                            this.schedule_focus(&frame, index, None, offset);
                        }
                        cx.notify();
                    })),
            );
        }

        // `.timeline-canvas`: ticks, the now marker and the report columns.
        let tick = |value: f64, major: bool| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(scale.position(value) as f32))
                .border_t(px(0.5))
                .border_color(if major {
                    mix(p.alias_border_l1, p.alias_label_secondary, 0.35)
                } else {
                    let border: Hsla = p.alias_border_l1.into();
                    border.opacity(0.55)
                })
                    .child(
                    div()
                        .absolute()
                        .left(px(3.0))
                        .top(px(-7.0))
                        .w(px(45.0))
                        .line_height(px(12.0))
                        .text_size(px(9.0))
                        .bg(surface)
                        .map(|this| {
                            if major {
                                this.font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(p.alias_label_primary)
                            } else {
                                this.text_color(p.alias_label_tertiary)
                            }
                        })
                        .child(tick_label(value, anchor, day_span, language)),
                )
        };
        let mut canvas_el = div()
            .id("timeline-canvas")
            .relative()
            .w_full()
            .h(px(height as f32))
            .children(minor.iter().map(|value| tick(*value, false)))
            .children(major.iter().map(|value| tick(*value, true)))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(51.0))
                    .border_t_1()
                    .border_color(p.alias_link)
                    .px(px(2.0))
                    .py(px(3.0))
                    .bg(surface)
                    .text_size(px(9.0))
                    .line_height(px(12.0))
                    .text_color(p.alias_link)
                    .child(format!(
                        "{} · {}",
                        copy::translate(
                            language,
                            if self.state.anchor.is_none() {
                                "now"
                            } else {
                                "history"
                            },
                            &[]
                        ),
                        time_label(anchor, language, false)
                    )),
            )
            // Own only modifier gestures; ordinary wheel events keep native scrolling.
            .on_scroll_wheel(
                cx.listener(move |this, event: &ScrollWheelEvent, window, cx| {
                    if !(event.modifiers.control || event.modifiers.platform) {
                        return;
                    }
                    let delta = f64::from(event.delta.pixel_delta(px(16.0)).y);
                    if delta == 0.0 {
                        return;
                    }
                    let Some(view) = this.view.clone() else {
                        return;
                    };
                    let frame = Frame::new(this, &view, schedule_viewport(window));
                    let (zoom, _) = this.schedule_zoom(&frame);
                    let top = -f64::from(this.schedule.scroll.offset().y);
                    let bounds = this.schedule.scroll.bounds();
                    let pointer =
                        f64::from(event.position.y - bounds.origin.y).clamp(0.0, frame.viewport);
                    // GPUI reports wheel-up as a positive delta; the browser's deltaY is its negation.
                    this.schedule_zoom_at(
                        &frame,
                        zoom + delta.clamp(-240.0, 240.0) / 300.0,
                        pointer,
                        top,
                    );
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let mut columns = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .child(div().flex_none().w(px(RULER_WIDTH)));
        for index in 0..frame.spans.len() {
            let color = level_color(&theme, index);
            let width = column_width(index);
            let mut column = div()
                .relative()
                .flex_none()
                .w(px(width))
                .h_full()
                .border_l(px(0.5))
                .border_color(p.alias_border_l1)
                .when(level == Some(index), |this| this.bg(color.opacity(0.02)));
            for report in frame.available().filter(|report| {
                report.level as usize == index && report.end >= lower && report.start <= upper
            }) {
                column = column.child(self.schedule_block(
                    report, &frame, &scale, zoom, offset, height, width, language, &theme, cx,
                ));
            }
            columns = columns.child(column);
        }
        canvas_el = canvas_el.child(columns);

        let width_cell = self.schedule.width.clone();
        let show_return = self.state.anchor.is_some() || offset > 0.0;
        let return_key = if frame.new_reports {
            "returnNowNewReports"
        } else {
            "returnNow"
        };
        let mut root = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(14.0))
                    .line_height(px(19.5))
                    .text_color(p.alias_label_secondary)
                    .child(copy::translate(language, "scrollHint", &[])),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                // GPUI measures during prepaint; a changed width redraws the
                                // columns in the next frame.
                                let width = f32::from(bounds.size.width);
                                if (width_cell.get() - width).abs() > 0.5 {
                                    width_cell.set(width);
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .id("timeline-table-scroll")
                            .w_full()
                            .overflow_x_scroll()
                            .track_scroll(&self.schedule.horizontal)
                            .child(
                                div().min_w(px(min_width)).child(headers).child(
                                    div()
                                        .id("timeline-scroll")
                                        .debug_selector(|| "timeline-report-scroll".into())
                                        .h(px(viewport as f32))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.schedule.scroll)
                                        .border(px(FRAME_BORDER))
                                        .border_color(frame_border)
                                        .rounded_b(px(dsh_ui_prelude::metrics::radius::MD))
                                        .child(canvas_el),
                                ),
                            ),
                    )
                    .when(show_return, |this| {
                        this.child(
                            div()
                                .id("timeline-return-now")
                                .absolute()
                                .right(px(18.0))
                                .bottom(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .py(px(7.0))
                                .rounded(px(24.0))
                                .border(px(0.5))
                                .border_color(p.alias_border_l1)
                                .bg(surface)
                                .shadow(vec![gpui::BoxShadow {
                                    color: mix(
                                        gpui::transparent_black(),
                                        p.alias_label_primary,
                                        0.12,
                                    ),
                                    offset: point(px(0.0), px(3.0)),
                                    blur_radius: px(16.0),
                                    spread_radius: px(0.0),
                                }])
                                .text_size(px(11.0))
                                .cursor_pointer()
                                .child("↑")
                                .child(copy::translate(language, return_key, &[]))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    let zoom = this.state.zoom;
                                    this.state.anchor = None;
                                    this.state.history_report = None;
                                    this.state.scroll_ms = 0.0;
                                    this.state.zoom = zoom;
                                    cx.notify();
                                })),
                        )
                    }),
            );
        if frame.available().next().is_none() {
            let latest = frame.latest.cloned();
            let history_report = frame.history_report.clone();
            root = root.child(
                div()
                    .mt(px(12.0))
                    .px(px(16.0))
                    .py(px(24.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .border(px(1.5))
                    .border_dashed()
                    .border_color(frame_border)
                    .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                    .text_color(p.alias_label_secondary)
                    .child(copy::translate(language, "emptyReports", &[]))
                    .when_some(latest, |this, latest| {
                        this.child(
                            div()
                                .id("timeline-jump-latest")
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                                .border(px(0.5))
                                .border_color(p.alias_border_l1)
                                .bg(surface)
                                .text_color(p.alias_label_primary)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                .child(copy::translate(language, "jumpToLastReport", &[]))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.state.level = ViewLevel::Level(latest.level);
                                    this.state.anchor = Some(latest.end.max(latest.start + 1.0));
                                    this.state.history_report = history_report.clone();
                                    this.state.scroll_ms = 0.0;
                                    this.state.zoom = None;
                                    cx.notify();
                                })),
                        )
                    }),
            );
        }
        root.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_block(
        &self,
        report: &IntervalReport,
        frame: &Frame<'_>,
        scale: &TimeScale,
        zoom: f64,
        offset: f64,
        height: f64,
        column_width: f32,
        language: &str,
        theme: &Theme,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        #[cfg(feature = "test-support")]
        super::super::measurement::count(|counts| counts.reports_built += 1);
        let surface = self.surface(cx);
        let p = theme.palette;
        let (start, end) = (report.start, report.end);
        let viewport = frame.viewport;
        let excerpt = report.summary.progress.first().cloned().unwrap_or_default();
        let top = scale.position(frame.anchor.min(end));
        let size = 1.0f64.max(height.min(scale.position(start)) - top);
        let content_top = 0.0f64.max(offset - top);
        let visible = 0.0f64.max((top + size).min(offset + viewport) - top.max(offset));
        // Budget whole text lines and pin long-card labels to the visible viewport.
        let time_height = FONT_SIZE * 0.8 * 1.4;
        let lines = ((visible - 14.0 - time_height - 4.0) / (FONT_SIZE * 1.5)).floor();
        #[derive(PartialEq, Clone, Copy)]
        enum Density {
            Full,
            Compact,
            Bar,
        }
        let density = if lines > 0.0 {
            Density::Full
        } else if visible >= FONT_SIZE * 1.5 + 4.0 {
            Density::Compact
        } else {
            Density::Bar
        };
        let needs_focus = Some(report.level as usize) != frame.level
            || (density == Density::Bar
                && zoom
                    < zoom_for(
                        (FONT_SIZE * 8.0 * HOUR) / (end - start).max(1.0),
                        &frame.scales,
                    ) - 0.001);
        // Container widths stand in for `@container (max-width: 96px | 56px)`; the block is inset 3px.
        let block_width = column_width - 6.0;
        let narrow = block_width <= 96.0;
        let tiny = block_width <= 56.0;
        let no_activity = report.source == ReportSource::NoActivity;
        let color = level_color(theme, report.level as usize);
        let edge = if no_activity {
            p.alias_border_l1.into()
        } else {
            color
        };
        let (rest, hover) = if no_activity {
            (
                Hsla::from(p.alias_bg_layer_1),
                Hsla::from(p.alias_bg_layer_1),
            )
        } else {
            (mix(surface, color, 0.08), mix(surface, color, 0.13))
        };
        let padding = match density {
            Density::Bar => (0.0, 0.0),
            _ if tiny => (2.0, 2.0),
            Density::Full if narrow => (4.0, 5.0),
            Density::Full => (6.0, 8.0),
            Density::Compact => (2.0, 6.0),
        };
        let mut content = div()
            .absolute()
            .left(px(3.0))
            .right_0()
            .top(px(content_top as f32))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .py(px(padding.0))
            .px(px(padding.1))
            .line_height(px((FONT_SIZE * 1.5) as f32))
            .overflow_hidden();
        if density == Density::Bar {
            content = content
                .h(px(visible.max(1.0) as f32))
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .line_height(px(0.0))
                        .text_size(px(14.0))
                        .child("⋯"),
                );
        } else if tiny {
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .child("↗"),
            );
        } else {
            if density == Density::Full && !narrow {
                let clock = locale_label(end, language, false, true, false);
                let duration = if end - start < 1000.0 {
                    copy::translate(language, "underSecond", &[])
                } else {
                    format_duration(end - start)
                };
                content = content.child(
                    div()
                        .flex_none()
                        .text_size(px((FONT_SIZE * 0.8) as f32))
                        .line_height(px((FONT_SIZE * 0.8 * 1.4) as f32))
                        .whitespace_nowrap()
                        .text_color(p.alias_label_secondary)
                        .child(format!("{clock} · {duration}")),
                );
            }
            let copy_lines = if density == Density::Full {
                lines.max(1.0) as usize
            } else {
                1
            };
            content = content.child(
                div()
                    .overflow_hidden()
                    .max_h(px((FONT_SIZE * 1.5) as f32 * copy_lines as f32))
                    .when(density == Density::Compact, |this| {
                        this.whitespace_nowrap().text_ellipsis()
                    })
                    .child(excerpt),
            );
        }
        let id = report.id.clone();
        let level = report.level as usize;
        let target = report.clone();
        div()
            .id(gpui::SharedString::from(format!(
                "timeline-block:{}",
                report.id
            )))
            .absolute()
            .left(px(3.0))
            .right(px(3.0))
            .top(px(top as f32))
            .h(px(size as f32))
            .min_w_0()
            .overflow_hidden()
            .map(|this| {
                if density == Density::Bar {
                    this.border_r(px(0.5)).rounded(px(1.0))
                } else {
                    this.border(px(0.5)).rounded(px(5.0))
                }
            })
            .border_color(mix(p.alias_border_l1, color, 0.35))
            // `border-inline-start: 3px solid var(--timeline-level)`: GPUI draws one border
            // colour per box, so the level edge is its own strip and the content starts after it.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(edge),
            )
            .text_color(if no_activity {
                p.alias_label_secondary
            } else {
                p.alias_label_primary
            })
            .bg(rest)
            .hover(move |s| s.bg(hover))
            .when(needs_focus, |this| {
                this.cursor(gpui::CursorStyle::ResizeUpDown)
            })
            .when(!needs_focus, |this| this.cursor_pointer())
            .child(content)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if needs_focus {
                    let Some(view) = this.view.clone() else {
                        return;
                    };
                    let frame = Frame::new(this, &view, schedule_viewport(window));
                    let offset = this.schedule_offset(&frame);
                    this.schedule_focus(&frame, level, Some(&target), offset);
                } else {
                    this.open_detail(DetailTarget::Report { report: id.clone() }, 0.0);
                    this.events.push(PanelEvent::OpenReport(id.clone()));
                }
                cx.notify();
            }))
            .map(|row| {
                #[cfg(feature = "test-support")]
                if super::super::measurement::active() {
                    return row.child(super::super::measurement::paint_probe(true));
                }
                row
            })
            .into_any_element()
    }
}

/// `.timeline-scroll { height: clamp(280px, 55vh, 560px) }`.
fn schedule_viewport(window: &Window) -> f64 {
    let height: Pixels = window.viewport_size().height;
    (f64::from(height) * 0.55).clamp(280.0, 560.0)
}

#[cfg(test)]
mod tests {
    use super::{locale_label, tick_label, time_label};
    use chrono::TimeZone;

    fn at(day: u32, hour: u32, minute: u32, second: u32) -> f64 {
        chrono::Local
            .with_ymd_and_hms(2026, 12, day, hour, minute, second)
            .unwrap()
            .timestamp_millis() as f64
    }

    #[test]
    fn labels_follow_the_browser_locale_formats() {
        let ms = at(17, 13, 5, 9);
        let cases = [
            ("en", "Dec 17, 01:05 PM"),
            ("zh-CN", "12月17日 13:05"),
            ("ja", "12月17日 13:05"),
            ("de", "17. Dez., 13:05"),
            ("es", "17 dic, 13:05"),
            ("fr", "17 déc., 13:05"),
            ("ru", "17 дек., 13:05"),
            ("pt", "17 de dez., 13:05"),
        ];
        for (language, expected) in cases {
            assert_eq!(time_label(ms, language, false), expected, "{language}");
        }
        assert_eq!(time_label(ms, "en", true), "Dec 17, 01:05:09 PM");
        assert_eq!(locale_label(ms, "en", false, true, false), "01:05 PM");
    }

    #[test]
    fn ticks_show_the_date_only_off_the_anchor_day_or_across_days() {
        let anchor = at(17, 18, 0, 0);
        assert_eq!(tick_label(at(17, 9, 30, 0), anchor, false, "de"), "09:30");
        assert_eq!(
            tick_label(at(16, 9, 30, 0), anchor, false, "de"),
            "16. Dez., 09:30"
        );
        assert_eq!(tick_label(at(16, 9, 30, 0), anchor, true, "de"), "16. Dez.");
    }
}
