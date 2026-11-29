use std::collections::BTreeSet;

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryCellProps, TrajectoryGroupModel, TrajectoryTurnModel,
};

use super::tooltip::{TimelineRecordDetail, timeline_tooltip_label};
use super::view_state::{
    TrajectoryViewState, collapsible_assistant_ids, collapsible_tool_ids, collapsible_turn_ids,
    timeline_mode,
};
use crate::units::u132a::TrajectoryTimelineMode;

fn cell(index: u32, kind: TrajectoryCellKind) -> TrajectoryCellProps {
    let mut cell = TrajectoryCellProps::new(index, kind, format!("cell {index}"));
    cell.record_id = Some(format!("record-{index}"));
    cell
}

fn turn(turn: Option<u32>, cells: Vec<TrajectoryCellProps>) -> TrajectoryTurnModel {
    TrajectoryTurnModel {
        turn,
        groups: vec![TrajectoryGroupModel {
            title: "group".to_owned(),
            description: None,
            cells,
        }],
    }
}

#[test]
fn collapsible_turns_need_more_than_one_visible_non_system_record() {
    let turns = vec![
        turn(None, vec![cell(1, TrajectoryCellKind::User)]),
        turn(
            Some(1),
            vec![
                cell(1, TrajectoryCellKind::User),
                cell(2, TrajectoryCellKind::Message),
            ],
        ),
        turn(Some(2), vec![cell(3, TrajectoryCellKind::Message)]),
        turn(
            Some(3),
            vec![
                cell(4, TrajectoryCellKind::System),
                cell(5, TrajectoryCellKind::Message),
            ],
        ),
    ];
    assert_eq!(collapsible_turn_ids(&turns), vec![1]);
}

#[test]
fn assistant_collapse_requires_a_tool_follower() {
    let turns = vec![turn(
        Some(1),
        vec![
            cell(1, TrajectoryCellKind::Message),
            cell(2, TrajectoryCellKind::Tool),
            cell(3, TrajectoryCellKind::Message),
        ],
    )];
    let ids = collapsible_assistant_ids(&turns);
    assert_eq!(ids.len(), 1);
}

#[test]
fn tool_collapse_requires_a_subtool_follower_in_the_same_group() {
    let turns = vec![turn(
        Some(1),
        vec![
            cell(1, TrajectoryCellKind::Tool),
            cell(2, TrajectoryCellKind::Subtool),
            cell(3, TrajectoryCellKind::Tool),
        ],
    )];
    let ids = collapsible_tool_ids(&turns);
    assert_eq!(ids.len(), 1);
}

#[test]
fn toggle_all_collapses_then_expands() {
    let turns = vec![turn(
        Some(1),
        vec![
            cell(1, TrajectoryCellKind::User),
            cell(2, TrajectoryCellKind::Message),
        ],
    )];
    let mut state = TrajectoryViewState::default();
    assert!(!state.all_turns_collapsed(&turns));
    state.toggle_all_turns(&turns);
    assert!(state.collapsed_turns.contains(&1));
    assert!(state.all_turns_collapsed(&turns));
    state.toggle_all_turns(&turns);
    assert!(state.collapsed_turns.is_empty());
}

#[test]
fn record_selection_outside_focus_clears_the_brush() {
    let mut state = TrajectoryViewState {
        timeline_selection: Some(crate::units::u132a::TrajectoryTimeRange {
            start: 0.0,
            end: 2.0,
        }),
        ..Default::default()
    };
    let focus: BTreeSet<u32> = [1, 2].into_iter().collect();
    state.record_selected(2, Some(&focus));
    assert!(state.timeline_selection.is_some());
    state.record_selected(9, Some(&focus));
    assert!(state.timeline_selection.is_none());
}

#[test]
fn timeline_record_select_clears_brush_and_selects() {
    let mut state = TrajectoryViewState {
        timeline_selection: Some(crate::units::u132a::TrajectoryTimeRange {
            start: 0.0,
            end: 2.0,
        }),
        ..Default::default()
    };
    state.timeline_record_selected(4);
    assert_eq!(state.selected_index, Some(4));
    assert!(state.timeline_selection.is_none());
}

#[test]
fn timeline_mode_resolution_matches_the_oracle_matrix() {
    assert_eq!(
        timeline_mode(false, false),
        TrajectoryTimelineMode::Sequence
    );
    assert_eq!(timeline_mode(false, true), TrajectoryTimelineMode::Time);
    assert_eq!(timeline_mode(true, false), TrajectoryTimelineMode::Duration);
    assert_eq!(timeline_mode(true, true), TrajectoryTimelineMode::Actual);
}

#[test]
fn tooltip_label_composes_heading_range_and_timing() {
    let translator =
        crate::units::u132a::Translator::new(crate::units::u132a::TrajectoryLocale::En);
    let detail = TimelineRecordDetail {
        duration_ms: Some(1_500.0),
        started_at: Some(1_700_000_000_000.0),
        ttft_ms: Some(500.0),
        decoding_ms: Some(1_000.0),
    };
    let label = timeline_tooltip_label(
        crate::units::u132a::TrajectoryCellKind::Message,
        Some(&detail),
        &translator,
    );
    let lines: Vec<&str> = label.split('\n').collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[1].contains('→'));
    assert!(lines[2].contains('·'));
}

#[test]
fn tooltip_label_without_detail_is_only_the_heading() {
    let translator =
        crate::units::u132a::Translator::new(crate::units::u132a::TrajectoryLocale::En);
    let label = timeline_tooltip_label(
        crate::units::u132a::TrajectoryCellKind::Tool,
        None,
        &translator,
    );
    assert!(!label.contains('\n'));
}
