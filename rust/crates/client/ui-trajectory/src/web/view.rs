//! Composed browser trajectory tab: toolbar + overview swimlane + typed-badge
//! ledger, the Leptos port of `TrajectoryView.tsx`'s composition. Interaction
//! state and derivations reuse the exact presentation-free ports in
//! `units::u142a::view_state` and `units::u132a`.

use std::collections::BTreeSet;

use leptos::prelude::*;

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryCellProps, TrajectoryGroupModel, TrajectorySearchIndex,
    TrajectoryTimeRange, TrajectoryTurnModel, Translator, trajectory_record_id,
    trajectory_timeline_focus_indexes,
};
use crate::units::u142a::view_state::{
    all_collapsed, collapsible_assistant_ids, collapsible_tool_ids, collapsible_turn_ids,
    timeline_mode, toggle_set,
};

use super::ledger::TrajectoryTurnSection;
use super::timeline::TrajectoryTimeline;
use super::toolbar::TrajectoryToolbar;

/// One neutral transcript row the mount layer projects into the swimlane
/// model. This is the minimal-glue input contract: the browser shell owns
/// session transport and mapping, this crate owns everything visual.
#[derive(Clone, PartialEq, Debug)]
pub struct SwimlaneInputRow {
    /// Row classification.
    pub kind: SwimlaneRowKind,
    /// The 1-based model turn the row belongs to.
    pub turn: u64,
    /// Row start, unix epoch milliseconds.
    pub time_ms: i64,
    /// Row end when known, unix epoch milliseconds.
    pub end_time_ms: Option<i64>,
    /// Single-line summary text.
    pub text: String,
    /// Recorded tool name for tool rows.
    pub tool_name: Option<String>,
    /// Failed operation flag.
    pub is_error: bool,
    /// Source session event seq for stable identity.
    pub source_seq: Option<u64>,
}

/// Neutral row classification for [`SwimlaneInputRow`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwimlaneRowKind {
    /// A user message (input lane).
    User,
    /// An assistant message (model lane).
    Assistant,
    /// A tool call paired with its result (tools lane).
    Tool,
}

/// Project neutral rows into the turn/group/cell layout the oracle derives
/// from session events. Records are numbered 1-based in input order; turn
/// boundaries follow the row's owning turn; one `group.message` group per
/// turn. Row duration comes from the recorded end when present, otherwise
/// from the distance to the next row start.
pub fn build_turn_models(rows: &[SwimlaneInputRow], t: &Translator) -> Vec<TrajectoryTurnModel> {
    let mut turns: Vec<TrajectoryTurnModel> = Vec::new();
    let mut index_by_row = Vec::with_capacity(rows.len());
    for (position, _) in rows.iter().enumerate() {
        index_by_row.push((position + 1) as u32);
    }
    let mut by_turn: Vec<(u64, Vec<(usize, &SwimlaneInputRow)>)> = Vec::new();
    for (position, row) in rows.iter().enumerate() {
        if let Some((_, rows)) = by_turn.iter_mut().find(|(turn, _)| *turn == row.turn) {
            rows.push((position, row));
        } else {
            by_turn.push((row.turn, vec![(position, row)]));
        }
    }
    for (turn_number, turn_rows) in by_turn {
        let mut cells = Vec::new();
        for (position, row) in &turn_rows {
            let kind = match row.kind {
                SwimlaneRowKind::User => TrajectoryCellKind::User,
                SwimlaneRowKind::Assistant => TrajectoryCellKind::Message,
                SwimlaneRowKind::Tool => TrajectoryCellKind::Tool,
            };
            let mut cell =
                TrajectoryCellProps::new(index_by_row[*position], kind, row.text.clone());
            cell.started_at = Some(row.time_ms as f64);
            cell.is_error = row.is_error;
            cell.source_seq = row.source_seq;
            cell.tool_name = row.tool_name.clone();
            let duration_ms = match row.end_time_ms {
                Some(end) => Some((end - row.time_ms).max(0) as f64),
                None => rows
                    .get(position + 1)
                    .map(|next| (next.time_ms - row.time_ms).max(0) as f64),
            };
            if let Some(duration_ms) = duration_ms {
                cell.time_seconds = Some(duration_ms / 1_000.0);
            }
            cells.push(cell);
        }
        let turn = u32::try_from(turn_number).unwrap_or(u32::MAX);
        turns.push(TrajectoryTurnModel {
            turn: Some(turn),
            groups: vec![TrajectoryGroupModel {
                title: t.t("group.message", &[]),
                description: None,
                cells,
            }],
        });
    }
    turns
}

/// The composed, mountable trajectory surface: exact oracle toolbar, overview
/// swimlane, and typed-badge ledger in one browser component.
#[component]
pub fn TrajectorySwimlaneView(
    t: Translator,
    #[prop(into)] turns: Signal<Vec<TrajectoryTurnModel>>,
) -> impl IntoView {
    let collapsed_turns = RwSignal::new(BTreeSet::<u32>::new());
    let collapsed_assistants = RwSignal::new(BTreeSet::<String>::new());
    let collapsed_tools = RwSignal::new(BTreeSet::<String>::new());
    let actual_duration = RwSignal::new(false);
    let actual_time = RwSignal::new(false);
    let search_query = RwSignal::new(String::new());
    let timeline_selection = RwSignal::new(None::<TrajectoryTimeRange>);
    let selected_index = RwSignal::new(None::<u32>);

    let mode = Memo::new(move |_| timeline_mode(actual_duration.get(), actual_time.get()));

    let search_match_indexes = Memo::new(move |_| {
        let query = search_query.get();
        if query.trim().is_empty() {
            return None;
        }
        let layouts = turns.get();
        let mut index = TrajectorySearchIndex::default();
        index.update(std::slice::from_ref(&layouts));
        let ids = index.search(&query)?;
        let mut indexes = BTreeSet::new();
        for turn in layouts.iter() {
            for group in turn.groups.iter() {
                for cell in group.cells.iter() {
                    if ids.contains(&trajectory_record_id(cell)) {
                        indexes.insert(cell.index);
                    }
                }
            }
        }
        Some(indexes)
    });

    let focus_indexes = Memo::new(move |_| {
        timeline_selection.get().map(|range| {
            trajectory_timeline_focus_indexes(&turns.get(), &range, mode.get())
                .into_iter()
                .collect::<BTreeSet<u32>>()
        })
    });

    let all_turns_collapsed = Memo::new(move |_| {
        let collapsible = collapsible_turn_ids(&turns.get());
        let collapsed = collapsed_turns.get();
        !collapsible.is_empty() && collapsible.iter().all(|turn| collapsed.contains(turn))
    });
    let all_assistants_collapsed = Memo::new(move |_| {
        all_collapsed(
            &collapsed_assistants.get(),
            &collapsible_assistant_ids(&turns.get()),
        )
    });
    let all_sub_calls_collapsed = Memo::new(move |_| {
        all_collapsed(&collapsed_tools.get(), &collapsible_tool_ids(&turns.get()))
    });

    let on_range_change = Callback::new(move |range: Option<TrajectoryTimeRange>| {
        timeline_selection.set(range);
    });
    let on_record_select = Callback::new(move |index: u32| {
        timeline_selection.set(None);
        selected_index.set(Some(index));
    });

    view! {
        <div class="tjv-root" data-conversation-composer-overlay="">
            <TrajectoryToolbar
                t=t
                actual_duration=Signal::derive(move || actual_duration.get())
                on_actual_duration_change=Callback::new(move |next: bool| {
                    actual_duration.set(next);
                    timeline_selection.set(None);
                })
                actual_time=Signal::derive(move || actual_time.get())
                on_actual_time_change=Callback::new(move |next: bool| {
                    actual_time.set(next);
                    timeline_selection.set(None);
                })
                all_turns_collapsed=Signal::derive(move || all_turns_collapsed.get())
                on_toggle_all_turns=Callback::new(move |_| {
                    let collapsible = collapsible_turn_ids(&turns.get_untracked());
                    let all = all_turns_collapsed.get_untracked();
                    collapsed_turns.update(|set| toggle_set(set, &collapsible, all));
                })
                all_assistants_collapsed=Signal::derive(move || all_assistants_collapsed.get())
                on_toggle_all_assistants=Callback::new(move |_| {
                    let collapsible = collapsible_assistant_ids(&turns.get_untracked());
                    let all = all_assistants_collapsed.get_untracked();
                    collapsed_assistants.update(|set| toggle_set(set, &collapsible, all));
                })
                all_sub_calls_collapsed=Signal::derive(move || all_sub_calls_collapsed.get())
                on_toggle_all_sub_calls=Callback::new(move |_| {
                    let collapsible = collapsible_tool_ids(&turns.get_untracked());
                    let all = all_sub_calls_collapsed.get_untracked();
                    collapsed_tools.update(|set| toggle_set(set, &collapsible, all));
                })
                search_query=Signal::derive(move || search_query.get())
                on_search_query_change=Callback::new(move |query: String| search_query.set(query))
            />
            <TrajectoryTimeline
                t=t
                turns=turns
                mode=Signal::derive(move || mode.get())
                range=Signal::derive(move || timeline_selection.get())
                selected_index=Signal::derive(move || selected_index.get())
                search_match_indexes=Signal::derive(move || search_match_indexes.get())
                on_range_change=on_range_change
                on_record_select=on_record_select
                on_record_focus=on_record_select
            />
            <div class="tjv-ledger">
                <div class="tjv-ledgerScroll">
                    {move || {
                        let layouts = turns.get();
                        if layouts.is_empty() {
                            return view! { <div class="tjv-empty">{t.t("history.loadingTrajectory", &[])}</div> }.into_any();
                        }
                        layouts.into_iter().filter_map(|turn| {
                            let turn_number = turn.turn?;
                            let groups = turn.groups.iter().map(|group| {
                                (
                                    group.title.clone(),
                                    group.description.clone(),
                                    group.cells.iter().filter(|cell| !cell.request_only).cloned().collect::<Vec<_>>(),
                                )
                            }).collect::<Vec<_>>();
                            Some(view! {
                                <TrajectoryTurnSection
                                    turn=turn_number
                                    t=t
                                    groups=groups
                                    collapsed=Signal::derive(move || collapsed_turns.get().contains(&turn_number))
                                    selected_index=Signal::derive(move || selected_index.get())
                                    focus_indexes=Signal::derive(move || focus_indexes.get())
                                    search_match_indexes=Signal::derive(move || search_match_indexes.get())
                                    on_select=on_record_select
                                />
                            })
                        }).collect_view().into_any()
                    }}
                </div>
            </div>
        </div>
    }
}
