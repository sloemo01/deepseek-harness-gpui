//! Browser dense trajectory ledger: the row taxonomy, two-column table
//! structure, folding projection, labels, icons, and inline request/result
//! density of `TrajectoryTable.tsx`. The inspector pane and virtualization
//! are separate seams; every row visible here uses the oracle's exact list
//! presentation model rather than the legacy standalone cell.

use std::collections::BTreeSet;

use leptos::prelude::*;

use crate::units::u132a::{
    CollapsedSummaryKind, TrajectoryCellKind, TrajectoryTurnModel, Translator,
    VirtualizableTrajectoryRecord, trajectory_record_id, trajectory_virtual_record_key,
};
use crate::units::u136b::model::{
    RecordPresentationValue, TableRecord, ToolCallTextParts, assistant_tool_calls, flatten_records,
    index_request_boundaries, index_request_boundary_runs, project_records, record_presentation,
    request_key, section_label, state_of,
};

fn kind_label_key(kind: TrajectoryCellKind) -> &'static str {
    match kind {
        TrajectoryCellKind::System => "kind.system",
        TrajectoryCellKind::User => "kind.user",
        TrajectoryCellKind::Context => "kind.context",
        TrajectoryCellKind::Compacted => "kind.compacted",
        TrajectoryCellKind::Message => "kind.assistant",
        TrajectoryCellKind::Tool => "kind.tool",
        TrajectoryCellKind::Subtool => "kind.subtool",
    }
}

fn collapsed_summary_label_key(kind: CollapsedSummaryKind) -> &'static str {
    match kind {
        CollapsedSummaryKind::Turn => "request.collapsedTurn",
        CollapsedSummaryKind::Assistant => "request.collapsedAssistant",
        CollapsedSummaryKind::Tool => "request.collapsedTool",
    }
}

fn kind_tag_class(kind: TrajectoryCellKind) -> &'static str {
    match kind {
        TrajectoryCellKind::System => "tjtabled-systemNeutral",
        TrajectoryCellKind::User => "tjtabled-user",
        TrajectoryCellKind::Context => "tjtabled-contextGreen",
        TrajectoryCellKind::Compacted => "tjtabled-compacted",
        TrajectoryCellKind::Message => "tjtabled-assistantVioletBright",
        TrajectoryCellKind::Tool => "tjtabled-toolAmber",
        TrajectoryCellKind::Subtool => "tjtabled-subtoolAmber",
    }
}

fn kind_icon(kind: TrajectoryCellKind) -> AnyView {
    match kind {
        TrajectoryCellKind::System => view! {
            <svg width="13" height="13" viewBox=".5 .5 15 15" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
                <path vector-effect="non-scaling-stroke" d="M8 9.75012C8.9665 9.75012 9.75 8.96662 9.75 8.00012C9.75 7.03362 8.9665 6.25012 8 6.25012C7.0335 6.25012 6.25 7.03362 6.25 8.00012C6.25 8.96662 7.0335 9.75012 8 9.75012Z"></path>
                <path vector-effect="non-scaling-stroke" d="M13.0107 7.79377C12.9505 7.89401 12.9205 7.94413 12.9205 7.99951C12.9205 8.0549 12.9505 8.10502 13.0106 8.20528L13.9849 9.83006C14.045 9.93029 14.0751 9.9804 14.0751 10.0358C14.0751 10.0911 14.045 10.1413 13.9849 10.2415L13.0037 11.8777C12.9468 11.9726 12.9184 12.0201 12.8725 12.0461C12.8267 12.072 12.7713 12.072 12.6607 12.072H10.6704C10.5598 12.072 10.5045 12.072 10.4586 12.098C10.4128 12.1239 10.3843 12.1714 10.3274 12.2662L9.33825 13.9142C9.28133 14.009 9.25287 14.0564 9.20703 14.0823C9.16118 14.1083 9.10588 14.1083 8.99529 14.1083H7.00486C6.89426 14.1083 6.83896 14.1083 6.79312 14.0823C6.74727 14.0564 6.71881 14.009 6.6619 13.9142L5.67273 12.2662C5.61581 12.1714 5.58735 12.1239 5.54151 12.098C5.49566 12.072 5.44036 12.072 5.32977 12.072H3.33945C3.2288 12.072 3.17347 12.072 3.12761 12.0461C3.08176 12.0201 3.0533 11.9726 2.9964 11.8777L2.0152 10.2415C1.9551 10.1413 1.92505 10.0911 1.92505 10.0358C1.92505 9.9804 1.9551 9.93029 2.0152 9.83006L2.98951 8.20528C3.04963 8.10502 3.07969 8.0549 3.07969 7.99951C3.07968 7.94413 3.04961 7.89401 2.98946 7.79377L2.01529 6.17011C1.95514 6.06987 1.92507 6.01975 1.92507 5.96437C1.92506 5.90899 1.95512 5.85886 2.01524 5.7586L2.9964 4.1224C3.0533 4.0275 3.08176 3.98005 3.12761 3.95408C3.17347 3.92811 3.2288 3.92811 3.33945 3.92811H5.32977C5.44036 3.92811 5.49566 3.92811 5.54151 3.90216C5.58735 3.87621 5.61581 3.82879 5.67273 3.73397L6.6619 2.08599C6.71881 1.99116 6.74727 1.94375 6.79312 1.9178C6.83896 1.89185 6.89426 1.89185 7.00486 1.89185H8.99529C9.10588 1.89185 9.16118 1.89185 9.20703 1.9178C9.25287 1.94375 9.28133 1.99116 9.33825 2.08599L10.3274 3.73397C10.3843 3.82879 10.4128 3.87621 10.4586 3.90216C10.5045 3.92811 10.5598 3.92811 10.6704 3.92811H12.6607C12.7713 3.92811 12.8267 3.92811 12.8725 3.95408C12.9184 3.98005 12.9468 4.0275 13.0037 4.1224L13.9849 5.7586C14.045 5.85886 14.0751 5.90899 14.0751 5.96437C14.0751 6.01975 14.045 6.06987 13.9849 6.17011L13.0107 7.79377Z" stroke-miterlimit="10"></path>
            </svg>
        }.into_any(),
        TrajectoryCellKind::User => view! {
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
                <circle vector-effect="non-scaling-stroke" cx="8" cy="4.5" r="2.75"></circle>
                <path vector-effect="non-scaling-stroke" d="M1.5 14C1.5 10.75 4.75 9.5 8 9.5C11.25 9.5 14.5 10.75 14.5 14"></path>
            </svg>
        }.into_any(),
        TrajectoryCellKind::Context => view! {
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true">
                <circle cx="8" cy="8" r="6.7"></circle>
                <circle cx="8" cy="5.5" r=".85" fill="currentColor" stroke="none"></circle>
                <path d="M8 7.75v3.4" stroke-width="1.8"></path>
            </svg>
        }.into_any(),
        TrajectoryCellKind::Compacted => view! {
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="m2.5 2.5 3.75 3.75M3 6.25h3.25V3"></path>
                <path d="m13.5 2.5-3.75 3.75M13 6.25H9.75V3"></path>
                <path d="m2.5 13.5 3.75-3.75M3 9.75h3.25V13"></path>
                <path d="m13.5 13.5-3.75-3.75M13 9.75H9.75V13"></path>
            </svg>
        }.into_any(),
        TrajectoryCellKind::Message => view! {
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
                <path vector-effect="non-scaling-stroke" d="M5.875 3C5.875 6.33333 7.54167 8 10.875 8C7.54167 8 5.875 9.66667 5.875 13C5.875 9.66667 4.20833 8 0.875 8C4.20833 8 5.875 6.33333 5.875 3Z"></path>
                <path vector-effect="non-scaling-stroke" d="M12.375 1.55823C12.375 3.39156 13.2917 4.30823 15.125 4.30823C13.2917 4.30823 12.375 5.22489 12.375 7.05823C12.375 5.22489 11.4583 4.30823 9.625 4.30823C11.4583 4.30823 12.375 3.39156 12.375 1.55823Z"></path>
                <path vector-effect="non-scaling-stroke" d="M12.375 10.4418C12.375 11.7751 13.0417 12.4418 14.375 12.4418C13.0417 12.4418 12.375 13.1084 12.375 14.4418C12.375 13.1084 11.7083 12.4418 10.375 12.4418C11.7083 12.4418 12.375 11.7751 12.375 10.4418Z"></path>
            </svg>
        }.into_any(),
        TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool => view! {
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M14 3.3a3.8 3.8 0 0 1-4.8 4.8l-5.1 5.1a1.6 1.6 0 1 1-2.3-2.3l5.1-5.1A3.8 3.8 0 0 1 11.7 1l-2.3 2.3 2.3 2.3L14 3.3Z"></path>
            </svg>
        }.into_any(),
    }
}

fn record_key(record: &TableRecord) -> String {
    trajectory_virtual_record_key(&VirtualizableTrajectoryRecord {
        cell: record.cell.clone(),
        collapsed_summary_kind: record.collapsed_summary_kind,
    })
}

fn single_tool_notice(record: &TableRecord) -> bool {
    record.cell.kind == TrajectoryCellKind::Context
        && record.cell.source_blocks.as_ref().is_some_and(|blocks| {
            blocks.len() == 1
                && blocks.iter().all(|block| {
                    block.block_type == "tool-addition" || block.block_type == "tool-removal"
                })
        })
}

#[component]
fn RecordListText(
    t: Translator,
    display_text: String,
    tool_call_only: bool,
    tool_call_text: Option<ToolCallTextParts>,
) -> impl IntoView {
    if tool_call_only {
        return view! {
            <span class="tjtabled-toolCallOnly">{move || t.t("record.toolCallOnly", &[])}</span>
        }
        .into_any();
    }
    let Some(parts) = tool_call_text else {
        let text = if display_text.is_empty() {
            "—".to_string()
        } else {
            display_text
        };
        return view! { {text} }.into_any();
    };
    let args = parts.args.clone();
    view! {
        <span class="tjtabled-toolCallNameTypeface">
            {parts.program.then(|| view! {
                <svg class="tjtabled-programIcon" width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
                    <path d="m5.75 4.5-3.5 3.5 3.5 3.5M10.25 4.5l3.5 3.5-3.5 3.5"></path>
                </svg>
            })}
            {if parts.name.is_empty() { "—".to_string() } else { parts.name }}
        </span>
        {args.map(|args| {
            let class = if parts.program {
                "tjtabled-programSummary"
            } else {
                "tjtabled-toolCallPayload"
            };
            view! { <span class=class>{args}</span> }
        })}
    }
    .into_any()
}

fn row_presentation(record: &TableRecord, t: Translator) -> RecordPresentationValue {
    record_presentation(&record.cell, t)
}

/// Dense two-column ledger table. Search filtering replaces folding exactly as
/// the oracle; otherwise turn, assistant, and nested-tool folds project through
/// the presentation-free `u136b` port.
#[component]
pub fn TrajectoryDenseTable(
    t: Translator,
    #[prop(into)] turns: Signal<Vec<TrajectoryTurnModel>>,
    #[prop(into)] collapsed_turns: Signal<BTreeSet<u32>>,
    #[prop(into)] collapsed_assistants: Signal<BTreeSet<String>>,
    #[prop(into)] collapsed_tools: Signal<BTreeSet<String>>,
    #[prop(into)] selected_index: Signal<Option<u32>>,
    #[prop(into)] focus_indexes: Signal<Option<BTreeSet<u32>>>,
    #[prop(into)] search_match_indexes: Signal<Option<BTreeSet<u32>>>,
    on_select: Callback<u32>,
    on_toggle_turn: Callback<u32>,
    on_toggle_assistant: Callback<String>,
    on_toggle_tool: Callback<String>,
) -> impl IntoView {
    view! {
        <div class="tjtabled-split">
            <div class="tjtabled-tablePane" data-trajectory-scroll="">
                {move || {
                    let layouts = turns.get();
                    let all_records = flatten_records(&layouts);
                    let mut request_groups = BTreeSet::new();
                    let mut request_numbers = std::collections::HashMap::new();
                    for record in &all_records {
                        if matches!(
                            record.cell.kind,
                            TrajectoryCellKind::User
                                | TrajectoryCellKind::Context
                                | TrajectoryCellKind::System
                        ) {
                            continue;
                        }
                        let key = request_key(record.turn, &record.group);
                        if request_groups.insert(key.clone()) {
                            request_numbers.insert(key, request_numbers.len() as u32 + 1);
                        }
                    }
                    let request_boundaries = index_request_boundaries(&all_records, &request_groups);
                    let request_boundary_runs = index_request_boundary_runs(&all_records, &request_groups);
                    let first_cell_index = all_records.first().map(|record| record.cell.index);
                    let rows = project_records(
                        &all_records,
                        search_match_indexes.get().as_ref(),
                        &collapsed_turns.get(),
                        &collapsed_assistants.get(),
                        &collapsed_tools.get(),
                        &request_groups,
                        t,
                    );
                    let selected = selected_index.get();
                    let active = selected.and_then(|index| {
                        rows.iter().find(|record| record.cell.index == index)
                    }).map(|record| (record.turn, record.section));
                    let row_count = rows.len();
                    view! {
                        <table class="tjtabled-table" data-scroll-ready="true" aria-rowcount=row_count.to_string()>
                            <colgroup>
                                <col class="tjtabled-eventColumn" />
                                <col class="tjtabled-contentColumn" />
                            </colgroup>
                            <tbody>
                                {rows.into_iter().enumerate().map(|(position, record)| {
                                    let presentation = row_presentation(&record, t);
                                    let summary_kind = record.collapsed_summary_kind;
                                    let is_summary = summary_kind.is_some();
                                    let is_request_only = record.cell.request_only;
                                    let single_notice = single_tool_notice(&record);
                                    let index = record.cell.index;
                                    let kind = record.cell.kind;
                                    let is_initial_system = kind == TrajectoryCellKind::System
                                        && first_cell_index == Some(index);
                                    let row_key = record_key(&record);
                                    let turn = record.turn;
                                    let section = record.section;
                                    let section_active = active.is_some_and(|(active_turn, active_section)| {
                                        match turn {
                                            None => active_turn.is_none() && active_section == section,
                                            Some(active) => active_turn == Some(active),
                                        }
                                    });
                                    let selected_row = selected == Some(index) && !is_summary;
                                    let label = t.t(kind_label_key(kind), &[]);
                                    let aria_label = if let Some(summary_kind) = summary_kind {
                                        let summary_kind_label = t.t(collapsed_summary_label_key(summary_kind), &[]);
                                        t.t("request.collapsedSummary", &[
                                            ("kind", summary_kind_label.as_str()),
                                            ("summary", record.collapsed_summary.as_deref().unwrap_or("")),
                                        ])
                                    } else if is_request_only {
                                        t.t("request.rowAriaCompaction", &[("request", "")])
                                    } else {
                                        let content = if presentation.list_display_text.is_empty() {
                                            t.t("request.noContent", &[])
                                        } else {
                                            presentation.list_display_text.clone()
                                        };
                                        t.t("request.rowAria", &[
                                            ("request", ""),
                                            ("kind", label.as_str()),
                                            ("content", content.as_str()),
                                        ])
                                    };
                                    let timeline_focus = if is_summary {
                                        None
                                    } else {
                                        focus_indexes.get().map(|focus| {
                                            if focus.contains(&index) { "inside" } else { "outside" }
                                        })
                                    };
                                    let running = state_of(&record).as_str() == "running";
                                    let turn_label = section_label(turn, t);
                                    let request_group_key = request_key(turn, &record.group);
                                    let request_number = (request_boundaries.get(&request_group_key) == Some(&index)
                                        && !is_summary
                                        && (turn.is_none() || !collapsed_turns.get().contains(&turn.unwrap_or_default())))
                                        .then(|| request_numbers.get(&request_group_key).copied().unwrap_or_default())
                                        .filter(|number| *number > 0);
                                    let request_label = request_number.map(|number| {
                                        t.t("request.label", &[("request", &number.to_string())])
                                    });
                                    let request_run_index = request_boundary_runs.get(&index).copied().unwrap_or_default();
                                    let turn_collapsed = turn.is_some_and(|turn| collapsed_turns.get().contains(&turn));
                                    let assistant_has_calls = kind == TrajectoryCellKind::Message
                                        && !assistant_tool_calls(&all_records, index).is_empty();
                                    let collapsible_turn_start = record.turn_start
                                        && turn.is_some()
                                        && all_records.iter().filter(|candidate| {
                                            candidate.turn == turn
                                                && !candidate.cell.request_only
                                                && candidate.cell.kind != TrajectoryCellKind::System
                                        }).count() > 1;
                                    let assistant_record_id = trajectory_record_id(&record.cell);
                                    let record_for_click = record.clone();
                                    let record_for_key = record.clone();
                                    let collapsed_summary = record.collapsed_summary.clone();
                                    let no_output = t.t("record.noOutput", &[]);
                                    view! {
                                        <tr
                                            tabindex=if is_request_only || single_notice { "-1" } else { "0" }
                                            aria-rowindex=(position + 1).to_string()
                                            aria-label=aria_label
                                            aria-selected=selected_row.then_some("true")
                                            data-kind=kind.as_str()
                                            data-trajectory-row-key=row_key
                                            data-record-index=(!is_summary && !is_request_only).then(|| index.to_string())
                                            data-request-only=is_request_only.then_some("true")
                                            data-group-start=record.group_start.then_some("true")
                                            data-turn-start=record.turn_start.then_some("true")
                                            data-error=record.cell.is_error.then_some("true")
                                            data-running=running.then_some("true")
                                            data-turn-end=record.turn_end.then_some("true")
                                            data-collapsed-summary=summary_kind.map(|kind| kind.as_str())
                                            data-selected=selected_row.then_some("true")
                                            data-timeline-focus=timeline_focus
                                            on:click=move |_| {
                                                if is_request_only || single_notice {
                                                    return;
                                                }
                                                if let Some(summary_kind) = record_for_click.collapsed_summary_kind {
                                                    match summary_kind {
                                                        CollapsedSummaryKind::Turn => {
                                                            if let Some(turn) = record_for_click.turn {
                                                                on_toggle_turn.run(turn);
                                                            }
                                                        }
                                                        CollapsedSummaryKind::Assistant => on_toggle_assistant.run(trajectory_record_id(&record_for_click.cell)),
                                                        CollapsedSummaryKind::Tool => on_toggle_tool.run(trajectory_record_id(&record_for_click.cell)),
                                                    }
                                                    return;
                                                }
                                                on_select.run(index);
                                            }
                                            on:dblclick=move |event| {
                                                if is_request_only || single_notice || is_summary {
                                                    return;
                                                }
                                                if let Some(turn) = turn {
                                                    if turn_collapsed {
                                                        event.prevent_default();
                                                        on_toggle_turn.run(turn);
                                                        return;
                                                    }
                                                }
                                                if assistant_has_calls {
                                                    event.prevent_default();
                                                    on_toggle_assistant.run(assistant_record_id.clone());
                                                    return;
                                                }
                                                if collapsible_turn_start {
                                                    event.prevent_default();
                                                    if let Some(turn) = turn {
                                                        on_toggle_turn.run(turn);
                                                    }
                                                }
                                            }
                                            on:keydown=move |event: web_sys::KeyboardEvent| {
                                                if is_request_only || single_notice {
                                                    return;
                                                }
                                                if event.key() != "Enter" && event.key() != " " {
                                                    return;
                                                }
                                                event.prevent_default();
                                                if let Some(summary_kind) = record_for_key.collapsed_summary_kind {
                                                    match summary_kind {
                                                        CollapsedSummaryKind::Turn => {
                                                            if let Some(turn) = record_for_key.turn {
                                                                on_toggle_turn.run(turn);
                                                            }
                                                        }
                                                        CollapsedSummaryKind::Assistant => on_toggle_assistant.run(trajectory_record_id(&record_for_key.cell)),
                                                        CollapsedSummaryKind::Tool => on_toggle_tool.run(trajectory_record_id(&record_for_key.cell)),
                                                    }
                                                    return;
                                                }
                                                on_select.run(index);
                                            }
                                        >
                                            <td class="tjtabled-event">
                                                {request_number.zip(request_label).map(|(_number, label)| {
                                                    let status = if record.cell.is_error { "error" } else { "" };
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="tjtabled-requestBoundaryControl"
                                                            aria-label=label.clone()
                                                            aria-pressed="false"
                                                            data-label=label
                                                            data-request-run-index=request_run_index.to_string()
                                                            data-request-status=status
                                                            on:click=move |event| {
                                                                event.stop_propagation();
                                                                on_select.run(index);
                                                            }
                                                            on:dblclick=move |event| event.stop_propagation()
                                                        ></button>
                                                    }
                                                })}
                                                {(record.turn.is_some() && section_active && !is_initial_system).then(|| view! { <span class="tjtabled-turnRail" aria-hidden="true"></span> })}
                                                {selected_row.then(|| view! { <span class="tjtabled-selectionRail" aria-hidden="true"></span> })}
                                                {(!is_summary && !is_request_only && record.turn_start).then(|| {
                                                    let compact = turn.map(|turn| format!("#{turn}")).unwrap_or_default();
                                                    let class = if section_active {
                                                        "tjtabled-turnLabel tjtabled-turnLabelActive"
                                                    } else {
                                                        "tjtabled-turnLabel"
                                                    };
                                                    view! {
                                                        <span class=class aria-label=turn_label.clone()>
                                                            {if turn.is_some() {
                                                                view! {
                                                                    <span class="tjtabled-turnLabelFull" aria-hidden="true">{turn_label.clone()}</span>
                                                                    <span class="tjtabled-turnLabelCompact" aria-hidden="true">{compact}</span>
                                                                }.into_any()
                                                            } else {
                                                                view! { {turn_label.clone()} }.into_any()
                                                            }}
                                                        </span>
                                                    }
                                                })}
                                                <div class="tjtabled-eventInner">
                                                    {(!is_summary && !is_request_only).then(|| {
                                                        let tag_class = kind_tag_class(kind);
                                                        view! {
                                                            <span class="tjtabled-kindSlot">
                                                                <span class=format!("tjtabled-kindTag {tag_class}") data-role-kind=kind.as_str() title=label.clone()>
                                                                    <span class="tjtabled-kindTagIcon" aria-hidden="true">{kind_icon(kind)}</span>
                                                                    <span class="tjtabled-kindTagLabel">{label.clone()}</span>
                                                                </span>
                                                            </span>
                                                        }
                                                    })}
                                                </div>
                                            </td>
                                            <td class="tjtabled-content">
                                                {if is_request_only {
                                                    view! {}.into_any()
                                                } else if let Some(summary) = collapsed_summary {
                                                    view! {
                                                        <span class="tjtabled-collapsedTurnContent" title=summary.clone()>
                                                            <span class="tjtabled-collapsedTurnEllipsis">{"…"}</span>
                                                            <span class="tjtabled-collapsedTurnText">{summary.clone()}</span>
                                                        </span>
                                                    }.into_any()
                                                } else {
                                                    let title = match &presentation.result_text {
                                                        None => presentation.list_display_text.clone(),
                                                        Some(result) => format!("{} → {result}", presentation.list_display_text),
                                                    };
                                                    let content_class = if presentation.result_text.is_some() {
                                                        "tjtabled-resultPreview"
                                                    } else {
                                                        "tjtabled-contentText"
                                                    };
                                                    view! {
                                                        <span class=content_class title=title>
                                                            <span class=if presentation.result_text.is_some() { Some("tjtabled-resultRequest") } else { None }>
                                                                <RecordListText
                                                                    t=t
                                                                    display_text=presentation.display_text.clone()
                                                                    tool_call_only=presentation.tool_call_only
                                                                    tool_call_text=presentation.tool_call_text.clone()
                                                                />
                                                            </span>
                                                            {presentation.result_text.clone().map(|result| {
                                                                let error_class = if record.cell.is_error {
                                                                    "tjtabled-inlineResult tjtabled-error"
                                                                } else {
                                                                    "tjtabled-inlineResult"
                                                                };
                                                                let text_class = if result == no_output {
                                                                    "tjtabled-inlineResultText tjtabled-noOutputText"
                                                                } else {
                                                                    "tjtabled-inlineResultText"
                                                                };
                                                                view! {
                                                                    <span class=error_class>
                                                                        <span class="tjtabled-arrow">{"→"}</span>
                                                                        <span class=text_class>{result}</span>
                                                                    </span>
                                                                }
                                                            })}
                                                        </span>
                                                    }.into_any()
                                                }}
                                            </td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }
                }}
            </div>
        </div>
    }
}
