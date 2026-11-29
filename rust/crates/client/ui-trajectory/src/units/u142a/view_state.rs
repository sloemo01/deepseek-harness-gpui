//! Presentation-free port of `TrajectoryView.tsx`'s interaction state:
//! collapsible-id derivation, the exact toggle semantics of the toolbar's
//! expand/collapse controls, timeline-mode resolution, and the selection
//! lifecycle shared by the timeline and the ledger.

use std::collections::BTreeSet;

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryTimelineMode, TrajectoryTurnModel, trajectory_record_id,
};

/// Turn ids the Turns control can collapse: turns carrying more than one
/// visible non-system record (`collapsibleTurnIds`).
pub fn collapsible_turn_ids(turns: &[TrajectoryTurnModel]) -> Vec<u32> {
    turns
        .iter()
        .filter(|turn| {
            turn.turn.is_some()
                && turn
                    .groups
                    .iter()
                    .map(|group| {
                        group
                            .cells
                            .iter()
                            .filter(|cell| {
                                !cell.request_only && cell.kind != TrajectoryCellKind::System
                            })
                            .count()
                    })
                    .sum::<usize>()
                    > 1
        })
        .filter_map(|turn| turn.turn)
        .collect()
}

/// Assistant record ids the Calls control can collapse: a `message` record
/// immediately followed by a `tool` or `subtool` record in the flattened
/// per-turn order (`collapsibleAssistantIds`).
pub fn collapsible_assistant_ids(turns: &[TrajectoryTurnModel]) -> Vec<String> {
    let mut ids = Vec::new();
    for turn in turns {
        let cells: Vec<_> = turn
            .groups
            .iter()
            .flat_map(|group| group.cells.iter())
            .collect();
        for (position, cell) in cells.iter().enumerate() {
            if cell.kind != TrajectoryCellKind::Message {
                continue;
            }
            let next = cells.get(position + 1);
            if matches!(
                next.map(|cell| cell.kind),
                Some(TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool)
            ) {
                ids.push(trajectory_record_id(cell));
            }
        }
    }
    ids
}

/// Tool record ids the Sub-calls control can collapse: a `tool` record
/// immediately followed by a `subtool` inside the same group
/// (`collapsibleToolIds`).
pub fn collapsible_tool_ids(turns: &[TrajectoryTurnModel]) -> Vec<String> {
    turns
        .iter()
        .flat_map(|turn| {
            turn.groups.iter().flat_map(|group| {
                group
                    .cells
                    .iter()
                    .enumerate()
                    .filter(|(index, cell)| {
                        cell.kind == TrajectoryCellKind::Tool
                            && group
                                .cells
                                .get(index + 1)
                                .is_some_and(|next| next.kind == TrajectoryCellKind::Subtool)
                    })
                    .map(|(_, cell)| trajectory_record_id(cell))
                    .collect::<Vec<_>>()
            })
        })
        .collect()
}

/// Insert or remove one id (`toggleTurn`/`toggleAssistant`/`toggleTool`).
pub fn toggle_id(set: &mut BTreeSet<String>, id: &str) {
    if !set.remove(id) {
        set.insert(id.to_owned());
    }
}

/// Numeric-id variant of [`toggle_id`] for turn numbers.
pub fn toggle_turn(set: &mut BTreeSet<u32>, turn: u32) {
    if !set.remove(&turn) {
        set.insert(turn);
    }
}

/// Apply one toggle-all transition: when every collapsible id is already
/// collapsed the control expands all of them, otherwise it collapses all of
/// them (`toggleAllTurns`/`toggleAllAssistants`/`toggleAllSubCalls`).
pub fn toggle_set<T: Ord + Clone>(set: &mut BTreeSet<T>, collapsible: &[T], all_collapsed: bool) {
    if all_collapsed {
        for id in collapsible {
            set.remove(id);
        }
    } else {
        for id in collapsible {
            set.insert(id.clone());
        }
    }
}

/// `allTurnsCollapsed`/`allAssistantsCollapsed`/`allSubCallsCollapsed` shared
/// shape: true only when at least one collapsible id exists and every one of
/// them is collapsed.
pub fn all_collapsed<T: Ord>(set: &BTreeSet<T>, collapsible: &[T]) -> bool {
    !collapsible.is_empty() && collapsible.iter().all(|id| set.contains(id))
}

/// Resolve the timeline projection mode from the two stored preferences
/// (`timelineMode` in the oracle).
pub fn timeline_mode(actual_duration: bool, actual_time: bool) -> TrajectoryTimelineMode {
    if actual_duration {
        if actual_time {
            TrajectoryTimelineMode::Actual
        } else {
            TrajectoryTimelineMode::Duration
        }
    } else if actual_time {
        TrajectoryTimelineMode::Time
    } else {
        TrajectoryTimelineMode::Sequence
    }
}

/// The complete interaction state of the composed trajectory view, mirroring
/// the `useState` cluster at the top of `TrajectoryView`.
#[derive(Clone, Debug, Default)]
pub struct TrajectoryViewState {
    /// Collapsed turn numbers.
    pub collapsed_turns: BTreeSet<u32>,
    /// Collapsed assistant record ids.
    pub collapsed_assistants: BTreeSet<String>,
    /// Collapsed tool record ids.
    pub collapsed_tools: BTreeSet<String>,
    /// The committed timeline focus range, in timeline domain units.
    pub timeline_selection: Option<crate::units::u132a::TrajectoryTimeRange>,
    /// The hidden actual-time switch state.
    pub actual_time: bool,
    /// The active search query.
    pub search_query: String,
    /// The ledger record index mirrored into the timeline.
    pub selected_index: Option<u32>,
}

impl TrajectoryViewState {
    /// `toggleTurn` for one sticky turn header.
    pub fn toggle_turn(&mut self, turn: u32) {
        toggle_turn(&mut self.collapsed_turns, turn);
    }

    /// `toggleAssistant` for one message disclosure.
    pub fn toggle_assistant(&mut self, id: &str) {
        toggle_id(&mut self.collapsed_assistants, id);
    }

    /// `toggleTool` for one tool disclosure.
    pub fn toggle_tool(&mut self, id: &str) {
        toggle_id(&mut self.collapsed_tools, id);
    }

    /// `toggleAllTurns` against the live layout.
    pub fn toggle_all_turns(&mut self, turns: &[TrajectoryTurnModel]) {
        let collapsible = collapsible_turn_ids(turns);
        let collapsed = collapsible
            .iter()
            .all(|turn| self.collapsed_turns.contains(turn))
            && !collapsible.is_empty();
        toggle_set(&mut self.collapsed_turns, &collapsible, collapsed);
    }

    /// `toggleAllAssistants` against the live layout.
    pub fn toggle_all_assistants(&mut self, turns: &[TrajectoryTurnModel]) {
        let collapsible = collapsible_assistant_ids(turns);
        let collapsed = all_collapsed(&self.collapsed_assistants, &collapsible);
        toggle_set(&mut self.collapsed_assistants, &collapsible, collapsed);
    }

    /// `toggleAllSubCalls` against the live layout.
    pub fn toggle_all_sub_calls(&mut self, turns: &[TrajectoryTurnModel]) {
        let collapsible = collapsible_tool_ids(turns);
        let collapsed = all_collapsed(&self.collapsed_tools, &collapsible);
        toggle_set(&mut self.collapsed_tools, &collapsible, collapsed);
    }

    /// `allTurnsCollapsed` for the toolbar pressed state.
    pub fn all_turns_collapsed(&self, turns: &[TrajectoryTurnModel]) -> bool {
        let collapsible = collapsible_turn_ids(turns);
        !collapsible.is_empty()
            && collapsible
                .iter()
                .all(|turn| self.collapsed_turns.contains(turn))
    }

    /// `allAssistantsCollapsed` for the toolbar pressed state.
    pub fn all_assistants_collapsed(&self, turns: &[TrajectoryTurnModel]) -> bool {
        all_collapsed(
            &self.collapsed_assistants,
            &collapsible_assistant_ids(turns),
        )
    }

    /// `allSubCallsCollapsed` for the toolbar pressed state.
    pub fn all_sub_calls_collapsed(&self, turns: &[TrajectoryTurnModel]) -> bool {
        all_collapsed(&self.collapsed_tools, &collapsible_tool_ids(turns))
    }

    /// `handleRecordSelect`: a ledger selection outside the committed focus
    /// range clears the timeline selection.
    pub fn record_selected(&mut self, index: u32, focus_indexes: Option<&BTreeSet<u32>>) {
        if let Some(indexes) = focus_indexes {
            if !indexes.contains(&index) {
                self.timeline_selection = None;
            }
        }
    }

    /// `handleTimelineRecordSelect`: clicking a timeline span clears the
    /// brush and selects/focuses the record.
    pub fn timeline_record_selected(&mut self, index: u32) {
        self.timeline_selection = None;
        self.selected_index = Some(index);
    }

    /// The duration-preference change clears the brush
    /// (`onActualDurationChange`).
    pub fn actual_duration_changed(&mut self) {
        self.timeline_selection = None;
    }
}
