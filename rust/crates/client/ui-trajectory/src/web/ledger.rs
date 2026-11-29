//! Browser ledger rows: typed-badge trajectory cells inside sticky turn
//! sections, ported from `TrajectoryCell.tsx`, `TrajectoryTurn.tsx`,
//! `TrajectoryTurnHeader.tsx`, and `TrajectoryGroupHeader.tsx`. The oracle's
//! virtualized 3,600-line `TrajectoryTable` is out of this lane's scope; the
//! row geometry, badge colors, and sticky geometry are exact.

use std::collections::BTreeSet;

use leptos::prelude::*;

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryCellProps, Translator, format_elapsed_seconds,
};

fn kind_label_key(kind: TrajectoryCellKind) -> &'static str {
    match kind {
        TrajectoryCellKind::System => "kind.system",
        TrajectoryCellKind::User => "kind.user",
        TrajectoryCellKind::Context => "kind.context",
        TrajectoryCellKind::Compacted => "kind.compacted",
        TrajectoryCellKind::Message => "kind.message",
        TrajectoryCellKind::Tool => "kind.tool",
        TrajectoryCellKind::Subtool => "kind.sub",
    }
}

fn tag_class(kind: TrajectoryCellKind) -> &'static str {
    match kind {
        TrajectoryCellKind::System => "tjcl-tagSystem",
        TrajectoryCellKind::User => "tjcl-tagUser",
        TrajectoryCellKind::Context => "tjcl-tagContext",
        TrajectoryCellKind::Compacted => "tjcl-tagSystem",
        TrajectoryCellKind::Message => "tjcl-tagMessage",
        TrajectoryCellKind::Tool => "tjcl-tagTool",
        TrajectoryCellKind::Subtool => "tjcl-tagSubtool",
    }
}

fn format_token_metric(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() && value > 0.0 => format!("{}", value.round() as i64),
        _ => String::new(),
    }
}

/// One ledger row, exact `TrajectoryCell` geometry: index, typed badge, text,
/// message metrics, elapsed time.
#[component]
pub fn TrajectoryCellRow(
    t: Translator,
    cell: TrajectoryCellProps,
    #[prop(into)] selected: Signal<bool>,
    #[prop(into)] dimmed: Signal<bool>,
    on_select: Callback<u32>,
) -> impl IntoView {
    let index = cell.index;
    let kind = cell.kind;
    let text = cell.text.clone();
    let show_metrics = kind == TrajectoryCellKind::Message;
    let input = format_token_metric(cell.input);
    let output = format_token_metric(cell.output);
    let think = format_token_metric(cell.think);
    let time = format_elapsed_seconds(cell.time_seconds, &t);
    let tag_key = kind_label_key(kind);
    let tag_kind_class = tag_class(kind);
    view! {
        <div
            class=move || if selected.get() { "tjcl-root tjcl-selected" } else { "tjcl-root" }
            data-kind=kind.as_str()
            data-selected=move || selected.get().then_some("true")
            data-focus-dimmed=move || dimmed.get().then_some("true")
            data-trajectory-record-index=index.to_string()
            on:click=move |_| on_select.run(index)
        >
            <span class="tjcl-index">{format!("#{index}")}</span>
            <span class="tjcl-tagSlot">
                <span class=format!("tjcl-tag {tag_kind_class}")>{move || t.t(tag_key, &[])}</span>
            </span>
            <span class="tjcl-text">{text}</span>
            <span class="tjcl-trailing">
                {show_metrics.then(|| view! {
                    <span class="tjcl-metric">{input}</span>
                    <span class="tjcl-metric">{output}</span>
                    <span class="tjcl-metric">{think}</span>
                })}
                <span class="tjcl-time">{time}</span>
            </span>
        </div>
    }
}

/// Sticky per-turn bar with the Input/Output/Think/Time column captions.
#[component]
pub fn TrajectoryTurnHeaderRow(turn: u32, t: Translator) -> impl IntoView {
    view! {
        <div class="tjth-root">
            <div class="tjth-inner">
                <span class="tjth-title">{move || t.t("turn.label", &[("turn", &turn.to_string())])}</span>
                <div class="tjth-columns" aria-hidden="true">
                    <span class="tjth-column">{move || t.t("column.input", &[])}</span>
                    <span class="tjth-column">{move || t.t("column.output", &[])}</span>
                    <span class="tjth-column">{move || t.t("column.think", &[])}</span>
                    <span class="tjth-column">{move || t.t("column.time", &[])}</span>
                </div>
            </div>
        </div>
    }
}

/// Message/Step group title row inside a turn body.
#[component]
pub fn TrajectoryGroupHeaderRow(title: String, description: Option<String>) -> impl IntoView {
    view! {
        <div class="tjgh-root">
            <span class="tjgh-title">{title}</span>
            {description.filter(|description| !description.is_empty()).map(|description| view! {
                <span class="tjgh-description">{description}</span>
            })}
        </div>
    }
}

/// One turn section: sticky header plus the padded Message/Step body. Groups
/// render their oracle group header followed by the group's cells.
#[component]
pub fn TrajectoryTurnSection(
    turn: u32,
    t: Translator,
    groups: Vec<(String, Option<String>, Vec<TrajectoryCellProps>)>,
    #[prop(into)] collapsed: Signal<bool>,
    #[prop(into)] selected_index: Signal<Option<u32>>,
    #[prop(into)] focus_indexes: Signal<Option<BTreeSet<u32>>>,
    #[prop(into)] search_match_indexes: Signal<Option<BTreeSet<u32>>>,
    on_select: Callback<u32>,
) -> impl IntoView {
    view! {
        <section class="tjt-root" data-turn=turn.to_string()>
            <TrajectoryTurnHeaderRow turn=turn t=t/>
            {move || (!collapsed.get()).then(|| {
                let groups = groups.clone();
                view! {
                    <div class="tjt-body">
                        {groups.into_iter().map(|(title, description, cells)| {
                            view! {
                                <TrajectoryGroupHeaderRow title=title description=description/>
                                {cells.into_iter().map(|cell| {
                                    let index = cell.index;
                                    view! {
                                        <TrajectoryCellRow
                                            t=t
                                            cell=cell
                                            selected=Signal::derive(move || selected_index.get() == Some(index))
                                            dimmed=Signal::derive(move || {
                                                if let Some(focus) = focus_indexes.get() {
                                                    return !focus.contains(&index);
                                                }
                                                if let Some(matches) = search_match_indexes.get() {
                                                    return !matches.contains(&index);
                                                }
                                                false
                                            })
                                            on_select=on_select
                                        />
                                    }
                                }).collect_view()}
                            }
                        }).collect_view()}
                    </div>
                }
            })}
        </section>
    }
}
