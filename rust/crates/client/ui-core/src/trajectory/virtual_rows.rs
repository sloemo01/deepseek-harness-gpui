//! Pure projection from trajectory records to measurable virtual ledger rows,
//! ported from `trajectory-virtual-rows.ts`.

use super::types::{TrajectoryCellProps, trajectory_record_id};

const CONTENT_ROW_HEIGHT: f64 = 30.0;
const COLLAPSED_SUMMARY_HEIGHT: f64 = 20.0;
const TERMINAL_BOUNDARY_HEIGHT: f64 = 9.0;

/// Which synthetic fold summary a record carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CollapsedSummaryKind {
    /// A collapsed turn summary.
    Turn,
    /// A collapsed assistant summary.
    Assistant,
    /// A collapsed tool summary.
    Tool,
}

impl CollapsedSummaryKind {
    /// The TypeScript discriminant string.
    pub fn as_str(&self) -> &'static str {
        match self {
            CollapsedSummaryKind::Turn => "turn",
            CollapsedSummaryKind::Assistant => "assistant",
            CollapsedSummaryKind::Tool => "tool",
        }
    }
}

/// Minimal record shape required by the trajectory virtual-row projection.
pub struct VirtualizableTrajectoryRecord {
    /// The cell.
    pub cell: TrajectoryCellProps,
    /// Synthetic fold summary discriminant, when this is one.
    pub collapsed_summary_kind: Option<CollapsedSummaryKind>,
}

/// One logical record retained inside a measurable virtual row.
pub struct TrajectoryVirtualRowEntry {
    /// Position in the ledger before grouping.
    pub logical_index: usize,
    /// The record.
    pub record: VirtualizableTrajectoryRecord,
}

/// One virtualizer item, which may carry zero-height request boundaries.
pub struct TrajectoryVirtualRow {
    /// The logical records inside this row.
    pub entries: Vec<TrajectoryVirtualRowEntry>,
    /// Measured height in pixels.
    pub height: f64,
    /// DOM-safe stable key.
    pub key: String,
}

/// Percent-encode the record identity as the TypeScript
/// `encodeURIComponent` does, so keys stay byte-identical across the port.
fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Geometry-only ledger rows from `(request_only, is_summary)` flags. The
/// ranges index the original records, so measuring offscreen rows doesn't
/// copy their payloads or allocate record identity strings.
pub fn trajectory_virtual_spans(
    records: impl IntoIterator<Item = (bool, bool)>,
) -> Vec<(std::ops::Range<usize>, f32)> {
    let mut spans = Vec::new();
    let (mut start, mut end) = (0, 0);
    for (request_only, summary) in records {
        end += 1;
        if !request_only {
            let height = if summary { COLLAPSED_SUMMARY_HEIGHT } else { CONTENT_ROW_HEIGHT };
            spans.push((start..end, height as f32));
            start = end;
        }
    }
    if start < end {
        spans.push((start..end, TERMINAL_BOUNDARY_HEIGHT as f32));
    }
    spans
}

/// Derive the DOM-safe row identity shared by the view, the virtualizer, and
/// scroll contracts: stable record identity with a suffix for synthetic fold
/// summaries.
pub fn trajectory_virtual_record_key(record: &VirtualizableTrajectoryRecord) -> String {
    let identity = encode_uri_component(&trajectory_record_id(&record.cell));
    match record.collapsed_summary_kind {
        None => identity,
        Some(kind) => format!("{identity}\u{0}summary\u{0}{}", kind.as_str()),
    }
}

/// Attach separator-only records to the next content row so the virtualizer
/// never owns a zero-height item. A terminal separator retains its CSS-owned
/// lower-marker clearance as a standalone item.
pub fn group_trajectory_virtual_rows(
    records: Vec<VirtualizableTrajectoryRecord>,
) -> Vec<TrajectoryVirtualRow> {
    let mut rows: Vec<TrajectoryVirtualRow> = Vec::new();
    let mut pending: Vec<TrajectoryVirtualRowEntry> = Vec::new();

    for (logical_index, record) in records.into_iter().enumerate() {
        let is_summary = record.collapsed_summary_kind.is_some();
        let key = trajectory_virtual_record_key(&record);
        let entry = TrajectoryVirtualRowEntry {
            logical_index,
            record,
        };
        if entry.record.cell.request_only {
            pending.push(entry);
            continue;
        }
        let mut entries = std::mem::take(&mut pending);
        entries.push(entry);
        rows.push(TrajectoryVirtualRow {
            entries,
            height: if is_summary {
                COLLAPSED_SUMMARY_HEIGHT
            } else {
                CONTENT_ROW_HEIGHT
            },
            key,
        });
    }

    if !pending.is_empty() {
        let key = pending
            .iter()
            .map(|candidate| trajectory_virtual_record_key(&candidate.record))
            .collect::<Vec<_>>()
            .join("|");
        rows.push(TrajectoryVirtualRow {
            entries: pending,
            height: TERMINAL_BOUNDARY_HEIGHT,
            key,
        });
    }

    rows
}

#[cfg(test)]
#[test]
fn geometry_only_spans_match_payload_rows_and_terminal_boundaries() {
    use super::types::TrajectoryCellKind;

    let flags = [(true, false), (true, false), (false, false), (false, true), (true, false)];
    let records = flags.iter().enumerate().map(|(ix, &(request_only, summary))| {
        let mut cell = TrajectoryCellProps::new(ix as u32, TrajectoryCellKind::System, "fixture".into());
        cell.request_only = request_only;
        VirtualizableTrajectoryRecord { cell, collapsed_summary_kind: summary.then_some(CollapsedSummaryKind::Tool) }
    }).collect();
    let payload = group_trajectory_virtual_rows(records);
    let layout = trajectory_virtual_spans(flags);
    assert_eq!(layout.len(), payload.len());
    for ((indices, height), row) in layout.into_iter().zip(payload) {
        assert_eq!(height, row.height as f32);
        assert!(indices.eq(row.entries.into_iter().map(|entry| entry.logical_index)));
    }
}
