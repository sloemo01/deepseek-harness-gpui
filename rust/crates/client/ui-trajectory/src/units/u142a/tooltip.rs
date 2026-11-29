//! Timeline hover-tooltip copy, ported from `timelineTooltipLabel` and
//! `timelineRecordDetail` in `TrajectoryTimeline.tsx`.

use crate::prelude::chrono::{Local, TimeZone};

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryCellProps, Translator, format_timeline_offset,
};

/// Timing facts one record contributes to its hover tooltip.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct TimelineRecordDetail {
    /// Wall duration in milliseconds.
    pub duration_ms: Option<f64>,
    /// Recorded start, unix epoch milliseconds.
    pub started_at: Option<f64>,
    /// Time to first token, milliseconds.
    pub ttft_ms: Option<f64>,
    /// Decoding time after the first token, milliseconds.
    pub decoding_ms: Option<f64>,
}

/// `assistantTimingDetail` from `TrajectoryTimeline.tsx`: recorded TTFT and
/// decoding halves of one assistant step, or `None` when timing is absent or
/// inconsistent.
pub fn assistant_timing_detail(
    metrics: &crate::units::u132a::types::AssistantMetricDetail,
) -> Option<(f64, f64)> {
    let start = metrics.step_start_time?;
    let first = metrics.first_token_time?;
    let completed = metrics.completed_time?;
    if !metrics.timing_recorded
        || !start.is_finite()
        || !first.is_finite()
        || !completed.is_finite()
        || first < start
        || completed < first
    {
        return None;
    }
    Some((first - start, completed - first))
}

/// `timelineRecordDetail`.
pub fn timeline_record_detail(cell: &TrajectoryCellProps) -> TimelineRecordDetail {
    let duration_ms = match cell.time_seconds {
        Some(seconds) if seconds.is_finite() => Some((seconds * 1_000.0).max(0.0)),
        _ => None,
    };
    let started_at = cell.started_at.filter(|value| value.is_finite());
    let (ttft_ms, decoding_ms) = cell
        .assistant_metrics
        .as_ref()
        .and_then(assistant_timing_detail)
        .map(|(ttft, decoding)| (Some(ttft), Some(decoding)))
        .unwrap_or((None, None));
    TimelineRecordDetail {
        duration_ms,
        started_at,
        ttft_ms,
        decoding_ms,
    }
}

/// The timeline lane heading for one kind — note this mapping differs from
/// the ledger tag labels: `message` reads `kind.assistant` and `subtool`
/// reads `kind.subtool` here.
fn timeline_kind_label(kind: TrajectoryCellKind, t: &Translator) -> String {
    let key = match kind {
        TrajectoryCellKind::System => "kind.system",
        TrajectoryCellKind::User => "kind.user",
        TrajectoryCellKind::Context => "kind.context",
        TrajectoryCellKind::Compacted => "kind.compacted",
        TrajectoryCellKind::Message => "kind.assistant",
        TrajectoryCellKind::Tool => "kind.tool",
        TrajectoryCellKind::Subtool => "kind.subtool",
    };
    t.t(key, &[])
}

/// `formatRecordedTime`: local `HH:MM:SS.mmm` with two-digit hour/minute/second
/// and three fractional digits, matching `toLocaleTimeString` with
/// `fractionalSecondDigits: 3` in the en-CA-shaped fallback the oracle
/// produces for the locales the test fixtures exercise.
pub fn format_recorded_time(timestamp_ms: f64) -> String {
    let millis = timestamp_ms as i64;
    let Some(datetime) = Local.timestamp_millis_opt(millis).single() else {
        return String::new();
    };
    let fraction = millis.rem_euclid(1_000);
    format!("{}.{fraction:03}", datetime.format("%H:%M:%S"))
}

/// `timelineTooltipLabel`: heading line, optional recorded range line, and
/// the `total · ttft/decoding` timing line joined by newlines.
pub fn timeline_tooltip_label(
    kind: TrajectoryCellKind,
    detail: Option<&TimelineRecordDetail>,
    t: &Translator,
) -> String {
    let heading = timeline_kind_label(kind, t);
    let Some(detail) = detail else {
        return heading;
    };
    let duration = detail.duration_ms.map(|ms| {
        t.t(
            "timeline.total",
            &[("duration", &format_timeline_offset(ms, t))],
        )
    });
    let range = detail.started_at.map(|started| match detail.duration_ms {
        None => t.t(
            "timeline.started",
            &[("time", &format_recorded_time(started))],
        ),
        Some(duration_ms) => format!(
            "{} → {}",
            format_recorded_time(started),
            format_recorded_time(started + duration_ms)
        ),
    });
    let segments = match (detail.ttft_ms, detail.decoding_ms) {
        (Some(ttft), Some(decoding)) => Some(t.t(
            "timeline.ttftDecoding",
            &[
                ("ttft", &format_timeline_offset(ttft, t)),
                ("decoding", &format_timeline_offset(decoding, t)),
            ],
        )),
        _ => None,
    };
    let timing = [duration, segments]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    [Some(heading), range, (!timing.is_empty()).then_some(timing)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}
