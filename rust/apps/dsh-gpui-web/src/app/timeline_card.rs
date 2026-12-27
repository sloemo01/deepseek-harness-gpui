//! The Timeline tool card (`tool.call.toolview`, key `timeline_tasks`).
//!
//! Oracle: `packages/experimental/timeline/src/client/TaskCard.tsx`. The card is
//! a flat change list under a heading, not the indented task tree: a tree title
//! and `before → after` progress, the branch/time/update-gap meta line, up to six
//! changed tasks, and the "more changes" row. Receipts, copy, percentages and the
//! style constants are the ones already ported in `dsh-experimental-timeline`.
//!
//! Rows, the "more changes" row and the open button open the Timeline tab at the
//! task or tree (oracle `openTask`).

use dsh_experimental_timeline::units::u053b::records::{
    TaskReceipt, TaskReceiptItem, TaskStatus,
};
use dsh_experimental_timeline::units::u057b::task_card::{
    progress_change, update_gap_duration,
};
use dsh_experimental_timeline::units::u057c::copy::{lookup, translate};
use dsh_experimental_timeline::units::u057c::style::{
    CARD_MARGIN_BOTTOM, CARD_MARGIN_START, CARD_MARGIN_TOP, CARD_META_FONT, CARD_PROGRESS_FONT,
    CARD_PROGRESS_LINE, CARD_RADIUS, CARD_TASK_MIN_HEIGHT,
};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog};
use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
    Window, div, prelude::*, px,
};

use super::Hero;

/// Oracle `openTask(tree, task?)`: show the tree, or one task's page, in the Timeline tab.
fn open_task(
    hero: &WeakEntity<Hero>,
    tree: String,
    task: Option<String>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let hero = hero.clone();
    move |_, window, cx| {
        let (tree, task) = (tree.clone(), task.clone());
        let _ = hero.update(cx, |hero, cx| {
            hero.open_timeline_task(tree, task, window, cx)
        });
    }
}

/// The wire name this card owns.
pub(super) const TOOL: &str = "timeline_tasks";
/// Rows the oracle lists before folding into the "more changes" row.
pub(super) const TASK_LIMIT: usize = 6;

/// Percentages use the panel's default precision.
const DECIMALS: u32 = 0;

/// Number of changes the "more" row would reveal.
pub(super) fn hidden_changes(receipt: &TaskReceipt) -> usize {
    receipt.total as usize - receipt.tasks.len()
}

/// Copy key of one task status.
pub(super) fn status_key(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "pending",
        TaskStatus::Active => "active",
        TaskStatus::Paused => "paused",
        TaskStatus::Blocked => "blocked",
        TaskStatus::Done => "done",
        TaskStatus::Retired => "retired",
    }
}

/// Whether a status carries the badge the oracle prints next to the title.
pub(super) fn shows_badge(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Blocked | TaskStatus::Paused | TaskStatus::Retired
    )
}

/// The card's meta line: branch, local time of the receipt, and the gap wording.
pub(super) fn meta_line(receipt: &TaskReceipt, language: &str) -> String {
    let mut parts = Vec::new();
    if let Some(branch) = receipt.branch.as_deref().filter(|branch| !branch.is_empty()) {
        parts.push(branch.to_owned());
    }
    if let Some(clock) = clock(receipt.at) {
        parts.push(clock);
    }
    if let Some(previous) = receipt.previous_at {
        let gap = (receipt.at - previous).max(0.0);
        parts.push(translate(
            language,
            "taskUpdateGap",
            &[("duration", &update_gap_duration(gap, language))],
        ));
    }
    parts.join(" · ")
}

/// Local `HH:MM:SS` of one millisecond timestamp, as the oracle formats it.
fn clock(at: f64) -> Option<String> {
    if !at.is_finite() || at < 0.0 {
        return None;
    }
    let timestamp = jiff::Timestamp::from_millisecond(at as i64).ok()?;
    let zoned = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(zoned.strftime("%H:%M:%S").to_string())
}

/// The expanded Timeline tool card.
pub(super) fn card(
    key: &str,
    receipt: &TaskReceipt,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let language = cx.global::<Catalog>().locale().code().to_owned();
    let copy = |key: &str| SharedString::from(translate(&language, key, &[]));
    let dot = |color: gpui::Rgba| {
        div()
            .flex_none()
            .size(px(6.0))
            .rounded_full()
            .bg(color)
            .into_any_element()
    };
    let heading = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(14.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(SharedString::from(receipt.title.clone())),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(CARD_PROGRESS_FONT))
                .line_height(px(CARD_PROGRESS_LINE))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(if receipt.after > receipt.before {
                    p.alias_state_success_primary
                } else {
                    p.alias_label_primary
                })
                .child(SharedString::from(progress_change(
                    receipt.before,
                    receipt.after,
                    DECIMALS,
                ))),
        )
        .child(
            // Oracle `.timeline-card-open`: the tool row's header accessory.
            div()
                .id(SharedString::from(format!("{key}:timeline-card-open")))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .hit_slop(dsh_ui_prelude::touch::slop(24.0), dsh_ui_prelude::touch::slop(24.0))
                .p(px(4.0))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(
                    dsh_ui_prelude::icon("right-up-outline")
                        .size(14.0)
                        .color(p.alias_label_tertiary),
                )
                .on_click(open_task(hero, receipt.tree.clone(), None)),
        );
    let meta = meta_line(receipt, &language);
    let rows = receipt
        .tasks
        .iter()
        .take(TASK_LIMIT)
        .map(|task| task_row(key, task, &receipt.tree, &language, hero, cx))
        .collect::<Vec<_>>();
    let hidden = hidden_changes(receipt);
    let more = hidden.gt(&0).then(|| {
        // Oracle `.timeline-card-more`.
        div()
            .id(SharedString::from(format!("{key}:timeline-card-more")))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(CARD_TASK_MIN_HEIGHT))
            .border_t(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l1)
            .text_size(px(11.0))
            .text_color(p.alias_label_secondary)
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(copy_with(
                &language,
                "taskUpdateMore",
                &[("count", &hidden.to_string())],
            ))
            .child(
                dsh_ui_prelude::icon("right-up-outline")
                    .size(14.0)
                    .color(p.alias_label_secondary),
            )
            .on_click(open_task(hero, receipt.tree.clone(), None))
            .into_any_element()
    });
    div()
        .id(SharedString::from(format!("{key}:timeline-card")))
        .flex()
        .flex_col()
        .mt(px(CARD_MARGIN_TOP))
        .mb(px(CARD_MARGIN_BOTTOM))
        .ml(px(CARD_MARGIN_START))
        .rounded(px(CARD_RADIUS))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .bg(p.specific_sidebar_fill)
        .pt(px(12.0))
        .child(heading)
        .when(!meta.is_empty(), |card| {
            card.child(
                div()
                    .px(px(14.0))
                    .pt(px(2.0))
                    .pb(px(10.0))
                    .text_size(px(CARD_META_FONT))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(SharedString::from(meta)),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .border_t(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l1)
                .px(px(8.0))
                .pt(px(4.0))
                .pb(px(6.0))
                .children(rows)
                .children(more),
        )
        .when(receipt.tasks.is_empty(), |card| {
            card.child(
                div()
                    .px(px(14.0))
                    .pb(px(10.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy("taskCount")),
            )
        })
        .into_any_element()
}

/// One changed task row: status glyph, title and note, badge, progress.
fn task_row(
    key: &str,
    task: &TaskReceiptItem,
    tree: &str,
    language: &str,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let tone = match task.status {
        TaskStatus::Done => p.alias_state_success_primary,
        TaskStatus::Active => p.alias_state_business_primary,
        TaskStatus::Blocked => p.alias_state_warn_primary,
        _ => p.alias_label_secondary,
    };
    let glyph = match task.status {
        TaskStatus::Done => div()
            .flex_none()
            .w(px(14.0))
            .child(
                dsh_ui_prelude::icon("check-outline")
                    .size(14.0)
                    .color(tone),
            )
            .into_any_element(),
        TaskStatus::Active => div()
            .flex_none()
            .w(px(14.0))
            .child(
                dsh_ui_prelude::icon("clock-outline")
                    .size(14.0)
                    .color(tone),
            )
            .into_any_element(),
        _ => div()
            .flex_none()
            .w(px(14.0))
            .child(
                div()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(tone),
            )
            .into_any_element(),
    };
    let badge = shows_badge(task.status).then(|| {
        div()
            .flex_none()
            .px(px(4.0))
            .rounded(px(4.0))
            .bg(p.alias_state_warn_tertiary)
            .text_size(px(10.0))
            .line_height(px(16.0))
            .text_color(p.alias_state_warn_primary)
            .child(SharedString::from(translate(
                language,
                status_key(task.status),
                &[],
            )))
            .into_any_element()
    });
    div()
        .id(SharedString::from(format!(
            "{key}:timeline-task:{}",
            task.id.as_str()
        )))
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(CARD_TASK_MIN_HEIGHT))
        .px(px(6.0))
        .py(px(5.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(open_task(hero, tree.to_owned(), Some(task.id.clone())))
        .child(glyph)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .max_w(px(220.0))
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_primary)
                        .child(SharedString::from(task.title.clone())),
                )
                .when(!task.note.is_empty(), |row| {
                    row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_secondary)
                            .child(SharedString::from(task.note.clone())),
                    )
                }),
        )
        .children(badge)
        .child(
            div()
                .flex_none()
                .text_size(px(11.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_primary)
                .child(SharedString::from(progress_change(
                    task.before,
                    task.after,
                    DECIMALS,
                ))),
        )
        .into_any_element()
}

/// One interpolated dictionary string.
fn copy_with(language: &str, key: &str, args: &[(&str, &str)]) -> SharedString {
    SharedString::from(translate(language, key, args))
}

/// The task title copy a status badge uses, or `None`.
pub(super) fn status_label(status: TaskStatus, language: &str) -> Option<&'static str> {
    lookup(language, status_key(status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_timeline::units::u053b::records::TaskId;

    fn task(id: &str, status: TaskStatus, before: f64, after: f64) -> TaskReceiptItem {
        TaskReceiptItem {
            id: TaskId::from(id),
            title: id.to_owned(),
            note: String::new(),
            status,
            before,
            after,
        }
    }

    fn receipt(tasks: Vec<TaskReceiptItem>, total: u32) -> TaskReceipt {
        TaskReceipt {
            version: 1,
            tree: "tree".into(),
            title: "Plan".to_owned(),
            branch: None,
            at: 0.0,
            previous_at: None,
            before: 0.0,
            after: 0.25,
            total,
            tasks,
        }
    }

    /// Only the oracle's statuses carry a badge next to the title.
    #[test]
    fn only_unusual_statuses_carry_a_badge() {
        assert!(shows_badge(TaskStatus::Blocked));
        assert!(shows_badge(TaskStatus::Paused));
        assert!(shows_badge(TaskStatus::Retired));
        assert!(!shows_badge(TaskStatus::Pending));
        assert!(!shows_badge(TaskStatus::Active));
        assert!(!shows_badge(TaskStatus::Done));
    }

    /// Status copy keys are the oracle dictionary's own.
    #[test]
    fn status_keys_are_the_dictionary_keys() {
        assert_eq!(status_key(TaskStatus::Retired), "retired");
        assert_eq!(status_key(TaskStatus::Active), "active");
        assert_eq!(status_label(TaskStatus::Done, "en"), Some("Done"));
        assert_eq!(status_label(TaskStatus::Retired, "zh"), Some("已移出计划"));
    }

    /// Six rows show, the rest becomes the "more changes" row.
    #[test]
    fn the_more_row_counts_the_hidden_changes() {
        let tasks = (0..6)
            .map(|at| task(&format!("t{at}"), TaskStatus::Pending, 0.0, 0.1))
            .collect();
        assert_eq!(hidden_changes(&receipt(tasks, 9)), 3);
        let tasks = (0..3)
            .map(|at| task(&format!("t{at}"), TaskStatus::Pending, 0.0, 0.1))
            .collect();
        assert_eq!(hidden_changes(&receipt(tasks, 3)), 0);
    }

    /// The meta line carries the branch and the update gap copy.
    #[test]
    fn the_meta_line_names_the_branch_and_the_gap() {
        let mut receipt = receipt(vec![task("a", TaskStatus::Active, 0.0, 1.0)], 1);
        receipt.branch = Some("main".to_owned());
        receipt.at = 30_000.0;
        receipt.previous_at = Some(0.0);
        let meta = meta_line(&receipt, "en");
        // The clock is the machine's local time, so only its shape is asserted.
        let clock = meta.split(" · ").nth(1).expect("clock");
        assert_eq!(clock.len(), 8, "{meta}");
        assert!(
            clock.chars().all(|unit| unit.is_ascii_digit() || unit == ':'),
            "{meta}"
        );
        assert!(meta.starts_with("main · "), "{meta}");
        assert!(
            meta.ends_with("< 1 min since the last task tree update"),
            "{meta}"
        );
    }

    /// Percentages follow the receipt, including an unchanged value.
    #[test]
    fn progress_reads_as_a_change_or_a_single_value() {
        assert_eq!(progress_change(0.25, 0.5, 0), "25% → 50%");
        assert_eq!(progress_change(0.5, 0.5, 0), "50%");
    }
}
