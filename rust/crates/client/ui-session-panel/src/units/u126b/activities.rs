//! Session panel activities: the work plugins report for a Session, shown as
//! activity sections in the panel and as parts of the Session island on the
//! header toggle (oracle rc.3 `activities.ts`, `island.ts`, and the pure parts
//! of `ActivitySection.tsx`).
//!
//! An activity lists items, each with a status. Active items (`attention`,
//! `running`, `waiting`) sort ahead of settled ones, newest first within a
//! tier. While the panel's budgeted items exceed [`ACTIVITY_PANEL_FOLD_THRESHOLD`],
//! [`select_auto_collapsed_sections`] picks the sections to fold. The island
//! counts each activity's `running` and `attention` items.

use std::collections::{HashMap, HashSet};

use super::l10n::t;

/// Active rows an auto-collapsed section keeps showing.
pub const FOLD_LIMIT: usize = 4;
/// Fewest rows a fold may hide; a one-row fold would take as much room as it saves.
pub const MIN_FOLD_HIDDEN: usize = 2;
/// Budgeted activity rows across the panel before sections auto-collapse.
pub const ACTIVITY_PANEL_FOLD_THRESHOLD: usize = 10;
/// Default order of an activity that declares none.
pub const DEFAULT_ACTIVITY_ORDER: i32 = 200;

/// What an activity item is doing now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivityStatus {
    /// At work now.
    Running,
    /// Needs human attention or input.
    Attention,
    /// Waits for a trigger, dependency, or schedule.
    Waiting,
    /// Ended normally or ran to completion.
    Done,
    /// Ended in a failure.
    Failed,
    /// Canceled or stopped on request.
    Canceled,
    /// Idle or not started: it neither runs nor waits.
    Inactive,
}

impl ActivityStatus {
    /// Whether the item belongs in the active group rather than settled history.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Attention | Self::Running | Self::Waiting)
    }

    /// Whether the island counts the item.
    pub fn is_island_ongoing(self) -> bool {
        matches!(self, Self::Running | Self::Attention)
    }

    /// Whether a settled item shows the time since it stopped.
    pub fn has_stopped_time(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Canceled)
    }

    fn tier(self) -> u8 {
        match self {
            Self::Attention => 0,
            Self::Running => 1,
            Self::Waiting => 2,
            Self::Done | Self::Failed | Self::Canceled | Self::Inactive => 3,
        }
    }

    /// Dictionary key of the status label.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Running => "activity.status.running",
            Self::Attention => "activity.status.attention",
            Self::Waiting => "activity.status.waiting",
            Self::Done => "activity.status.done",
            Self::Failed => "activity.status.failed",
            Self::Canceled => "activity.status.canceled",
            Self::Inactive => "activity.status.inactive",
        }
    }
}

/// The trailing time of an item.
#[derive(Clone, Debug, PartialEq)]
pub enum ActivityTime {
    /// Epoch ms of the last status change: live elapsed time while running,
    /// relative time once stopped.
    At(i64),
    /// A literal trailing label with no timer.
    Label(String),
    /// No trailing time.
    Hidden,
}

/// The row's action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityItemAction {
    /// A chevron that shows the item's drawer.
    Expand,
    /// An arrow that opens the item elsewhere.
    Goto,
}

/// One activity item.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityItem {
    pub id: String,
    pub status: ActivityStatus,
    pub text: String,
    /// `None` until [`FallbackStamps`] fills in when the status was first observed.
    pub time: Option<ActivityTime>,
    /// Priority in the panel's fold budget; `None` counts as `1`.
    pub weight: Option<f64>,
    pub action: Option<ActivityItemAction>,
    /// Whether the item offers a stop control.
    pub stoppable: bool,
}

impl ActivityItem {
    fn effective_weight(&self) -> f64 {
        self.weight.unwrap_or(1.0)
    }

    /// Whether the row shows its two-press stop control.
    pub fn is_stoppable(&self) -> bool {
        self.stoppable && self.status.is_active()
    }

    fn at(&self) -> Option<i64> {
        match self.time {
            Some(ActivityTime::At(at)) => Some(at),
            _ => None,
        }
    }
}

/// Newest numeric `time` first; timestamped items sort ahead of the rest.
fn compare_by_latest(left: &ActivityItem, right: &ActivityItem) -> std::cmp::Ordering {
    match (left.at(), right.at()) {
        (Some(left), Some(right)) => right.cmp(&left),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// Split items into the active group (attention, running, waiting, newest
/// first within each tier) and the settled group (newest first).
pub fn group_activity_items(items: &[ActivityItem]) -> (Vec<&ActivityItem>, Vec<&ActivityItem>) {
    let (mut ongoing, mut settled): (Vec<_>, Vec<_>) = items.iter().partition(|item| item.status.is_active());
    ongoing.sort_by(|left, right| {
        left.status.tier().cmp(&right.status.tier()).then_with(|| compare_by_latest(left, right))
    });
    settled.sort_by(|left, right| compare_by_latest(left, right));
    (ongoing, settled)
}

/// The sections to auto-collapse while the budgeted rows, in panel order,
/// exceed `max_visible`. A section is eligible when folding past up to
/// [`FOLD_LIMIT`] active rows hides at least [`MIN_FOLD_HIDDEN`] rows; the
/// eligible ones collapse lightest hidden weight first, lower sections first
/// on a tie, until the rows fit.
pub fn select_auto_collapsed_sections(sections: &[(&str, &[ActivityItem])], max_visible: usize) -> HashSet<String> {
    let mut visible = 0;
    let mut candidates = Vec::new();
    for (index, (id, items)) in sections.iter().enumerate() {
        visible += items.len();
        let (ongoing, settled) = group_activity_items(items);
        let shown = ongoing.len().min(FOLD_LIMIT);
        let hidden = items.len() - shown;
        if hidden < MIN_FOLD_HIDDEN {
            continue;
        }
        let weight: f64 = ongoing[shown..].iter().chain(settled.iter()).map(|item| item.effective_weight()).sum();
        candidates.push((*id, index, weight, hidden));
    }
    let mut collapsed = HashSet::new();
    if visible <= max_visible {
        return collapsed;
    }
    candidates.sort_by(|left, right| left.2.total_cmp(&right.2).then_with(|| right.1.cmp(&left.1)));
    for (id, _, _, hidden) in candidates {
        if visible <= max_visible {
            break;
        }
        collapsed.insert(id.to_owned());
        visible -= hidden;
    }
    collapsed
}

/// Whether a section offers its fold control: the panel's budget chose it
/// (`fold`) and folding would hide at least [`MIN_FOLD_HIDDEN`] rows.
pub fn activity_section_foldable(items: &[ActivityItem], fold: bool) -> bool {
    let ongoing = items.iter().filter(|item| item.status.is_active()).count();
    fold && items.len() - ongoing.min(FOLD_LIMIT) >= MIN_FOLD_HIDDEN
}

/// The rows a section shows, in order: every row, or while it folds and the
/// reader has not expanded it, its first [`FOLD_LIMIT`] active rows.
pub fn shown_activity_items(items: &[ActivityItem], fold: bool, expanded: bool) -> Vec<&ActivityItem> {
    let (ongoing, settled) = group_activity_items(items);
    if activity_section_foldable(items, fold) && !expanded {
        return ongoing.into_iter().take(FOLD_LIMIT).collect();
    }
    ongoing.into_iter().chain(settled).collect()
}

/// When each item's status was first observed, for items that report no
/// time (oracle `Observation.withFallbackTimestamps`). A status change
/// restamps the item; an item that leaves the list is forgotten.
#[derive(Default)]
pub struct FallbackStamps {
    tracked: HashMap<String, (ActivityStatus, i64)>,
}

impl FallbackStamps {
    /// `items` with every untimed item given the time its current status was
    /// first seen; `now` stamps a new one.
    pub fn stamp(&mut self, items: Vec<ActivityItem>, now: i64) -> Vec<ActivityItem> {
        self.tracked.retain(|id, _| items.iter().any(|item| &item.id == id));
        items
            .into_iter()
            .map(|mut item| {
                match item.time {
                    Some(ActivityTime::At(at)) => {
                        self.tracked.insert(item.id.clone(), (item.status, at));
                    }
                    Some(_) => {
                        self.tracked.remove(&item.id);
                    }
                    None => {
                        let at = match self.tracked.get(&item.id) {
                            Some((status, at)) if *status == item.status => *at,
                            _ => now,
                        };
                        self.tracked.insert(item.id.clone(), (item.status, at));
                        item.time = Some(ActivityTime::At(at));
                    }
                }
                item
            })
            .collect()
    }
}

/// A duration in at most two adjacent units, such as `3m 5s`.
pub fn format_activity_duration(language: &str, ms: i64) -> String {
    let total_seconds = ms.max(0) / 1_000;
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let total_hours = total_minutes / 60;
    let hours = total_hours % 24;
    let days = total_hours / 24;
    let n = |value: i64| value.to_string();
    if days > 0 {
        t(language, "activity.duration.days", &[("days", &n(days)), ("hours", &n(hours))])
    } else if total_hours > 0 {
        t(language, "activity.duration.hours", &[("hours", &n(total_hours)), ("minutes", &n(minutes))])
    } else if total_minutes > 0 {
        t(language, "activity.duration.minutes", &[("minutes", &n(total_minutes)), ("seconds", &n(seconds))])
    } else {
        t(language, "activity.duration.seconds", &[("seconds", &n(seconds))])
    }
}

/// The compact time since `at`, such as `now` or `5m ago`.
pub fn format_activity_relative_time(language: &str, at: i64, now: i64) -> String {
    const MIN: i64 = 60_000;
    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 86_400_000;
    let diff = (now - at).max(0);
    let (key, n) = if diff < MIN {
        return t(language, "activity.relative.now", &[]);
    } else if diff < HOUR {
        ("activity.relative.minutes", diff / MIN)
    } else if diff < DAY {
        ("activity.relative.hours", diff / HOUR)
    } else if diff < 30 * DAY {
        ("activity.relative.days", diff / DAY)
    } else if diff < 365 * DAY {
        ("activity.relative.months", diff / (30 * DAY))
    } else {
        ("activity.relative.years", diff / (365 * DAY))
    };
    t(language, key, &[("n", &n.to_string())])
}

/// A token count for a hover card, such as `517 tok` or `12.2K tok`.
pub fn format_activity_tokens(language: &str, tokens: f64) -> String {
    let value = tokens.round().max(0.0);
    let scaled = |next: f64| {
        if next >= 100.0 {
            format!("{}", next.round())
        } else {
            let tenths = (next * 10.0).round() / 10.0;
            if tenths.fract() == 0.0 { format!("{tenths:.0}") } else { format!("{tenths}") }
        }
    };
    let compact = if value < 1_000.0 {
        format!("{value:.0}")
    } else if value < 1_000_000.0 {
        t(language, "activity.tokens.thousand", &[("value", &scaled(value / 1_000.0))])
    } else {
        t(language, "activity.tokens.million", &[("value", &scaled(value / 1_000_000.0))])
    };
    t(language, "activity.tokens.total", &[("value", &compact)])
}

/// The trailing time of a row: elapsed while running, relative once
/// stopped, a literal label, or nothing. `fallback` is when the status was
/// first observed, for an item that gives no time.
pub fn activity_row_time(language: &str, item: &ActivityItem, fallback: i64, now: i64) -> Option<String> {
    let at = match &item.time {
        Some(ActivityTime::Label(label)) => return Some(label.clone()),
        Some(ActivityTime::Hidden) => return None,
        Some(ActivityTime::At(at)) => *at,
        None => fallback,
    };
    if item.status == ActivityStatus::Running {
        Some(format_activity_duration(language, now - at))
    } else if item.status.has_stopped_time() {
        Some(format_activity_relative_time(language, at, now))
    } else {
        None
    }
}

/// An activity as the island and the panel's roster see it.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityInfo {
    pub id: String,
    pub title: String,
    pub order: i32,
    /// Reports work without a number, such as a single process.
    pub uncounted: bool,
    pub show_on_island: bool,
}

/// One activity's part of the Session island.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IslandPart {
    pub id: String,
    pub title: String,
    /// Ongoing items; `None` for an uncounted activity with ongoing work.
    pub count: Option<usize>,
}

impl IslandPart {
    /// Whether the part has ongoing work and so shows.
    pub fn ongoing(&self) -> bool {
        self.count != Some(0)
    }
}

/// The island's parts, one per island-visible activity, in the reader's
/// section order (`section_order`); activities without a section follow in
/// the order given. Parts with nothing ongoing stay, collapsed.
pub fn island_parts(activities: &[(ActivityInfo, &[ActivityItem])], section_order: &[String]) -> Vec<IslandPart> {
    let place = |id: &str| section_order.iter().position(|section| section == id).unwrap_or(section_order.len());
    let mut visible: Vec<_> = activities.iter().filter(|(info, _)| info.show_on_island).collect();
    visible.sort_by_key(|(info, _)| place(&info.id));
    visible
        .into_iter()
        .map(|(info, items)| {
            let ongoing = items.iter().filter(|item| item.status.is_island_ongoing()).count();
            IslandPart {
                id: info.id.clone(),
                title: info.title.clone(),
                count: if info.uncounted && ongoing > 0 { None } else { Some(ongoing) },
            }
        })
        .collect()
}

/// The toggle's accessible name: the panel name and every ongoing part,
/// such as "Session panel Subagents 3, Background jobs 2".
pub fn island_accessible_name(language: &str, panel_name: &str, parts: &[IslandPart]) -> String {
    let separator = t(language, "island.separator", &[]);
    let spoken: Vec<String> = parts
        .iter()
        .filter(|part| part.ongoing())
        .map(|part| match part.count {
            Some(count) => t(language, "island.part", &[("title", &part.title), ("count", &count.to_string())]),
            None => part.title.clone(),
        })
        .collect();
    if spoken.is_empty() { panel_name.to_owned() } else { format!("{panel_name} {}", spoken.join(&separator)) }
}

/// What the island shows of its parts: an ongoing part alone shows its title
/// between icon and count, except in a window narrower than 768px.
pub fn island_shows_title(parts: &[IslandPart], window_width: f32) -> bool {
    window_width >= 768.0 && parts.iter().filter(|part| part.ongoing()).count() == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, status: ActivityStatus, at: Option<i64>) -> ActivityItem {
        ActivityItem {
            id: id.into(),
            status,
            text: id.into(),
            time: at.map(ActivityTime::At),
            weight: None,
            action: None,
            stoppable: false,
        }
    }

    #[test]
    fn active_items_sort_by_tier_then_newest_and_settled_newest_first() {
        use ActivityStatus::*;
        let items = [
            item("w", Waiting, Some(9)),
            item("r-old", Running, Some(1)),
            item("done-new", Done, Some(8)),
            item("a", Attention, Some(0)),
            item("r-new", Running, Some(5)),
            ActivityItem { time: Some(ActivityTime::Hidden), ..item("done-untimed", Done, None) },
            item("failed-old", Failed, Some(2)),
        ];
        let (ongoing, settled) = group_activity_items(&items);
        let ids = |list: Vec<&ActivityItem>| list.into_iter().map(|item| item.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(ongoing), ["a", "r-new", "r-old", "w"]);
        assert_eq!(ids(settled), ["done-new", "failed-old", "done-untimed"]);
    }

    #[test]
    fn sections_collapse_lightest_first_until_the_rows_fit() {
        use ActivityStatus::*;
        let settled = |n: usize, weight: Option<f64>| {
            (0..n).map(|i| ActivityItem { weight, ..item(&format!("s{i}"), Done, Some(i as i64)) }).collect::<Vec<_>>()
        };
        let jobs = settled(6, Some(0.0));
        let subagents = settled(6, None);
        let one = settled(1, None);
        // 13 rows: the weightless jobs fold first and bring the panel to 7.
        let collapsed =
            select_auto_collapsed_sections(&[("subagents", &subagents), ("jobs", &jobs), ("one", &one)], 10);
        assert_eq!(collapsed, HashSet::from(["jobs".to_owned()]));
        // Within the budget nothing folds.
        assert!(select_auto_collapsed_sections(&[("subagents", &subagents)], 10).is_empty());
        // A fold that would hide a single row is not offered.
        let five_running = (0..5).map(|i| item(&format!("r{i}"), Running, Some(i))).collect::<Vec<_>>();
        assert!(
            select_auto_collapsed_sections(&[("a", &five_running), ("b", &one), ("c", &subagents)], 3)
                .iter()
                .all(|id| id != "a")
        );
        // Equal weights fold the lower section first.
        let other = settled(6, None);
        let collapsed = select_auto_collapsed_sections(&[("top", &subagents), ("bottom", &other)], 10);
        assert_eq!(collapsed, HashSet::from(["bottom".to_owned()]));
    }

    #[test]
    fn a_folded_section_shows_up_to_four_active_rows() {
        use ActivityStatus::*;
        let items: Vec<_> =
            (0..6).map(|i| item(&format!("r{i}"), Running, Some(i))).chain([item("d", Done, Some(1))]).collect();
        assert_eq!(shown_activity_items(&items, true, false).len(), 4);
        assert_eq!(shown_activity_items(&items, true, true).len(), 7);
        assert_eq!(shown_activity_items(&items, false, false).len(), 7);
        // Folding would hide one row only, so the section shows them all.
        let five: Vec<_> = (0..5).map(|i| item(&format!("r{i}"), Running, Some(i))).collect();
        assert!(!activity_section_foldable(&five, true));
        assert_eq!(shown_activity_items(&five, true, false).len(), 5);
    }

    #[test]
    fn times_and_tokens_format_like_the_original() {
        assert_eq!(format_activity_duration("en", 5_400), "5s");
        assert_eq!(format_activity_duration("en", 185_000), "3m 5s");
        assert_eq!(format_activity_duration("en", 3_720_000), "1h 2m");
        assert_eq!(format_activity_duration("en", 90_000_000), "1d 1h");
        assert_eq!(format_activity_relative_time("en", 0, 30_000), "now");
        assert_eq!(format_activity_relative_time("en", 0, 5 * 60_000), "5m ago");
        assert_eq!(format_activity_relative_time("en", 0, 40 * 86_400_000), "1mo ago");
        assert_eq!(format_activity_tokens("en", 517.0), "517 tok");
        assert_eq!(format_activity_tokens("en", 12_240.0), "12.2K tok");
        assert_eq!(format_activity_tokens("en", 517_000.0), "517K tok");
        assert_eq!(format_activity_tokens("en", 1_000.0), "1K tok");
        assert_eq!(format_activity_tokens("en", 1_230_000.0), "1.2M tok");
        assert_eq!(format_activity_duration("zh", 185_000), "3分5秒");
    }

    #[test]
    fn a_row_time_runs_while_running_and_turns_relative_once_stopped() {
        use ActivityStatus::*;
        let running = item("r", Running, Some(0));
        assert_eq!(activity_row_time("en", &running, 0, 65_000).as_deref(), Some("1m 5s"));
        let done = item("d", Done, Some(0));
        assert_eq!(activity_row_time("en", &done, 0, 2 * 3_600_000).as_deref(), Some("2h ago"));
        let waiting = item("w", Waiting, Some(0));
        assert_eq!(activity_row_time("en", &waiting, 0, 1), None);
        let labeled = ActivityItem { time: Some(ActivityTime::Label("queued".into())), ..waiting.clone() };
        assert_eq!(activity_row_time("en", &labeled, 0, 1).as_deref(), Some("queued"));
        let untimed = ActivityItem { time: None, ..running };
        assert_eq!(activity_row_time("en", &untimed, 10_000, 15_000).as_deref(), Some("5s"));
    }

    #[test]
    fn untimed_items_keep_the_time_their_status_was_first_seen() {
        use ActivityStatus::*;
        let mut stamps = FallbackStamps::default();
        let first = stamps.stamp(vec![item("a", Running, None), item("b", Done, Some(5))], 100);
        assert_eq!(first[0].time, Some(ActivityTime::At(100)));
        assert_eq!(first[1].time, Some(ActivityTime::At(5)));
        let same = stamps.stamp(vec![item("a", Running, None)], 200);
        assert_eq!(same[0].time, Some(ActivityTime::At(100)));
        let changed = stamps.stamp(vec![item("a", Done, None)], 300);
        assert_eq!(changed[0].time, Some(ActivityTime::At(300)));
        stamps.stamp(vec![], 400);
        let back = stamps.stamp(vec![item("a", Done, None)], 500);
        assert_eq!(back[0].time, Some(ActivityTime::At(500)));
    }

    #[test]
    fn the_island_counts_running_and_attention_in_section_order() {
        use ActivityStatus::*;
        let info = |id: &str, title: &str, uncounted: bool| ActivityInfo {
            id: id.into(),
            title: title.into(),
            order: 0,
            uncounted,
            show_on_island: true,
        };
        let jobs = [item("1", Running, None), item("2", Done, None)];
        let subagents = [item("1", Attention, None), item("2", Running, None), item("3", Waiting, None)];
        let cua = [item("1", Running, None)];
        let hidden = ActivityInfo { show_on_island: false, ..info("team", "Shared tasks", false) };
        let parts = island_parts(
            &[
                (info("background-jobs", "Background jobs", false), &jobs),
                (info("subagents", "Subagents", false), &subagents),
                (info("cua", "Computer use", true), &cua),
                (hidden, &cua),
            ],
            &["environment".into(), "subagents".into(), "background-jobs".into()],
        );
        let counts: Vec<_> = parts.iter().map(|part| (part.id.as_str(), part.count)).collect();
        assert_eq!(counts, [("subagents", Some(2)), ("background-jobs", Some(1)), ("cua", None)]);
        assert_eq!(
            island_accessible_name("en", "Session panel", &parts),
            "Session panel Subagents 2, Background jobs 1, Computer use"
        );
        assert!(!island_shows_title(&parts, 1200.0));
        assert!(island_shows_title(&parts[..1], 1200.0));
        assert!(!island_shows_title(&parts[..1], 700.0));
        let idle = [item("1", Done, None)];
        let quiet = island_parts(&[(info("background-jobs", "Background jobs", false), &idle)], &[]);
        assert_eq!(island_accessible_name("en", "Session panel", &quiet), "Session panel");
    }
}
