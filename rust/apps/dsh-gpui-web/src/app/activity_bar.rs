//! Conversation-header activity pills: "N subagents" and "N background jobs",
//! each with a popover.
//!
//! The pills render inside the header row (`chat::header`); the popovers render
//! at the window root beside the header menus, anchored 8px under the pill that
//! opened them. Both surfaces read the data their Session-panel sections read:
//! `app::jobs` for the roster and live output, `app::subagents` for the child
//! catalog. Nothing here polls: the roster and observation streams that
//! `jobs.rs` opens drive it, and the one shared 1s tick only runs while a
//! popover is open.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_jobs::units::u158a::views::{paint_state_spinner, state_dot};
use dsh_client_ui_jobs::units::u158a::{
    JobStatus, JobView, JobsCopy, ObservedJob, StateDotState, StreamStop, format_duration, is_live, job_hover_card,
};
use dsh_client_ui_subagent::units::u156a::{
    Activity, SubagentAddress, SubagentCopy, activity_duration, completed_entry, count_copy,
    entry_name, format_tokens, token_total,
};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog, icon, locale::plural_suffix};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, ElementId, FocusHandle, Hsla,
    IntoElement, ParentElement, Pixels, ScrollHandle, SharedString, Styled, Window, div, point,
    prelude::*, px,
};
use serde_json::json;

use super::Hero;
use crate::transport::{Mux, call};

/// The header breadcrumb's crumb pieces live in their own module file; declared
/// here because `app.rs` is outside this batch's ownership.
#[path = "lineage.rs"]
pub(super) mod lineage;

/// The title row without its texts: its padding, the gaps, the icon of the
/// preset and the buttons at the right, the first of them with a count.
const TITLE_ROW_REST: f32 = 220.0;
/// The narrowest chat with room for both the counts and a name on the Session
/// panel's button; below it that button shows the count alone.
pub(super) const COUNTS_AND_NAME_MIN_COLUMN: f32 = 820.0;
/// What the title takes at most, with its padding.
const TITLE_MAX: f32 = 236.0;
const TITLE_PADDING: f32 = 16.0;
/// Gap between the header row's items around the pills.
pub(super) const PILL_GAP: f32 = 20.0;
// `JobListAction.module.css:1-14` / `SubagentHeaderLineage.module.css:9-22`:
// `min-height: 28px`, `padding: 3px 2px`, `gap: 4px`, `radius-sm`, 12px/18px.
const PILL_MIN_HEIGHT: f32 = 28.0;
const PILL_PADDING_X: f32 = 2.0;
const PILL_PADDING_Y: f32 = 3.0;
const PILL_RADIUS: f32 = 8.0;
const PILL_FONT: f32 = 12.0;
const PILL_LINE: f32 = 18.0;
/// The 14px `activitySlot` box; the glyph inside it.
const PILL_ICON: f32 = 14.0;
const PILL_ICON_GAP: f32 = 4.0;

/// Distance from the pill's bottom edge to the popover's top edge.
/// Sizes below are `JobListAction.module.css` and
/// `SubagentHeaderLineage.module.css` of the installed original.
const POPOVER_GAP: f32 = 5.0;
const POPOVER_RADIUS: f32 = 16.0;
const POPOVER_PADDING: f32 = 6.0;
const SUBAGENTS_WIDTH: f32 = 360.0;
/// Share of the window height the subagent list may take before it scrolls.
const SUBAGENTS_MAX_RATIO: f32 = 0.70;
const JOBS_WIDTH: f32 = 500.0;
/// Share of the window height the job list may take before it scrolls.
const JOBS_MAX_RATIO: f32 = 0.75;

const AGENT_ROW_PADDING: f32 = 4.0;
const AGENT_ROW_RADIUS: f32 = 12.0;
const AGENT_ROW_GAP: f32 = 7.0;
const AGENT_TITLE_FONT: f32 = 13.0;
const AGENT_TITLE_LINE: f32 = 17.0;
const AGENT_NAME_FONT: f32 = 12.0;
const AGENT_NAME_LINE: f32 = 17.0;
const AGENT_METRICS_FONT: f32 = 10.0;
const AGENT_METRICS_LINE: f32 = 15.0;
const ROW_CHEVRON: f32 = 16.0;
/// The jobs rows' chevron icon.
const JOB_CHEVRON: f32 = 12.0;
/// `.sidebarButton`: the subagent row's open button.
const AGENT_OPEN_BUTTON: f32 = 28.0;
/// `.metrics` first line (tokens).
const AGENT_TOKEN_LINE: f32 = 17.0;
const DOT_SIZE: f32 = 6.0;

const SECTION_FONT: f32 = 11.0;
const SECTION_LINE: f32 = 16.0;
const SECTION_PADDING_Y: f32 = 4.0;
const SECTION_PADDING_X: f32 = 4.0;
const CARD_RADIUS: f32 = 12.0;
const CARD_PADDING_Y: f32 = 8.0;
const CARD_PADDING_X: f32 = 8.0;
const CARD_GAP: f32 = 2.0;
/// The live card's resting tint and its hover wash, as label-colour alpha.
const CARD_FILL: f32 = 0.04;
const CARD_HOVER: f32 = 0.09;
const CARD_SPINNER: f32 = 14.0;
const CARD_COMMAND_FONT: f32 = 12.0;
const CARD_COMMAND_LINE: f32 = 17.0;
const TAG_FONT: f32 = 10.0;
const TAG_LINE: f32 = 16.0;
const TAG_PADDING_X: f32 = 5.0;
const TAG_PADDING_Y: f32 = 0.0;
const TAG_RADIUS: f32 = 4.0;
const ELAPSED_FONT: f32 = 11.0;
const CONTROL_SIZE: f32 = 20.0;
/// Extra space before the stop: 13px from the chevron minus the 7px row gap.
const STOP_OFFSET: f32 = 6.0;
const CONTROL_RADIUS: f32 = 8.0;
/// The 10px stop icon's filled square.
const STOP_GLYPH: f32 = 7.0;
const CONFIRM_PADDING_X: f32 = 7.0;
const CONFIRM_GAP: f32 = 4.0;
const CONFIRM_FONT: f32 = 11.0;
const CONFIRM_TINT: f32 = 0.12;
const BODY_GAP: f32 = 8.0;
const CODE_RADIUS: f32 = 8.0;
const CODE_PADDING: f32 = 10.0;
const CODE_FONT: f32 = 12.0;
const CODE_LINE: f32 = 18.0;
const CODE_OUTPUT_MAX: f32 = 288.0;
const DIVIDER: f32 = 0.5;
const FINISHED_ROW_PADDING_Y: f32 = 4.0;
const FINISHED_ROW_PADDING_X: f32 = 7.0;
const FINISHED_COMMAND_FONT: f32 = 12.0;
const OUTCOME_FONT: f32 = 10.0;
// The chevron is taller than each single-line cell; there is no gap between rows.
const FINISHED_ROW_PITCH: f32 = CONTROL_SIZE + 2.0 * FINISHED_ROW_PADDING_Y;

/// How long the armed stop waits for its confirming press.
pub(super) const STOP_CONFIRM_MS: f64 = 4_000.0;
/// Which popover is open; at most one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Popover {
    Subagents,
    Jobs,
}

impl Popover {
    fn index(self) -> usize {
        match self {
            Self::Subagents => 0,
            Self::Jobs => 1,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Subagents => "activity-subagents",
            Self::Jobs => "activity-jobs",
        }
    }
}

/// One child of the open session as the subagent popover lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AgentRow {
    pub(super) id: String,
    pub(super) running: bool,
    /// Turn start while running; last activity once settled.
    pub(super) at: i64,
    pub(super) title: String,
    pub(super) name: String,
    pub(super) tokens: Option<u64>,
    pub(super) elapsed: Option<i64>,
    pub(super) state: AgentState,
}

/// The status glyph of a listed child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentState {
    Running,
    Done,
    Failed,
    Idle,
}

/// Two-step stop affordance: the first press arms, the second inside
/// [`STOP_CONFIRM_MS`] sends the kill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum StopState {
    #[default]
    Idle,
    Confirm,
    Killing,
}

/// The armed or in-flight stop of one job row.
#[derive(Clone, Debug, Default)]
pub(super) struct StopPress {
    job: Option<String>,
    state: StopState,
    until: f64,
}

impl StopPress {
    /// Record a press on `job` at `now`; true when the kill should be sent.
    pub(super) fn press(&mut self, job: &str, now: f64) -> bool {
        let confirming = self.state == StopState::Confirm
            && self.job.as_deref() == Some(job)
            && now <= self.until;
        if confirming {
            self.state = StopState::Killing;
            self.until = 0.0;
            return true;
        }
        self.job = Some(job.to_owned());
        self.state = StopState::Confirm;
        self.until = now + STOP_CONFIRM_MS;
        false
    }

    /// Disarm an expired confirmation; true when the state changed.
    pub(super) fn expire(&mut self, now: f64) -> bool {
        if self.state != StopState::Confirm || now <= self.until {
            return false;
        }
        self.reset();
        true
    }

    /// The pointer left `job`'s card: an armed press reverts to the plain button.
    pub(super) fn leave(&mut self, job: &str) -> bool {
        if self.state == StopState::Confirm && self.job.as_deref() == Some(job) {
            self.reset();
            return true;
        }
        false
    }

    /// Whether a confirmation is waiting for its second press.
    pub(super) fn armed(&self) -> bool {
        self.state == StopState::Confirm
    }

    pub(super) fn state_of(&self, job: &str) -> StopState {
        match self.job.as_deref() {
            Some(key) if key == job => self.state,
            _ => StopState::Idle,
        }
    }

    pub(super) fn reset(&mut self) {
        self.job = None;
        self.state = StopState::Idle;
        self.until = 0.0;
    }
}

/// Auto-follow of one expanded output block.
#[derive(Default)]
struct Follow {
    /// Painted (top, floor) of the previous frame.
    seen: Option<(Pixels, Pixels)>,
    following: bool,
}

/// One expanded job's observation stream and scroll state.
struct Output {
    observed: Rc<RefCell<ObservedJob>>,
    scroll: ScrollHandle,
    follow: Rc<RefCell<Follow>>,
    /// Dropping the entry closes the observation stream.
    _stop: Option<StreamStop>,
}

/// Header activity state: which popover is open, the pill geometry the popovers
/// anchor to, and the popovers' own dismissal, expansion and stop state.
pub(super) struct ActivityBar {
    open: Option<Popover>,
    /// Window bounds each pill painted last frame.
    pill: [Rc<Cell<Option<Bounds<Pixels>>>>; 2],
    focus: [FocusHandle; 2],
    /// Session the open popover belongs to.
    session: Option<String>,
    expanded: HashSet<String>,
    outputs: HashMap<String, Output>,
    /// The finished list's fold; `None` follows the running rows.
    finished_open: Option<bool>,
    /// Finished rows the human cleared from the header list only.
    cleared: HashSet<String>,
    stop: StopPress,
    stop_gen: u64,
    /// Kill RPCs still awaiting their verdict.
    killing: HashSet<String>,
    /// Job whose kill was rejected.
    kill_failed: Option<String>,
    scroll: [ScrollHandle; 2],
    /// Generation of the shared 1s tick.
    tick: u64,
}

impl ActivityBar {
    pub(super) fn new(cx: &mut gpui::Context<Hero>) -> Self {
        Self {
            open: None,
            pill: [Rc::default(), Rc::default()],
            focus: [cx.focus_handle(), cx.focus_handle()],
            session: None,
            expanded: HashSet::new(),
            outputs: HashMap::new(),
            finished_open: None,
            cleared: HashSet::new(),
            stop: StopPress::default(),
            stop_gen: 0,
            killing: HashSet::new(),
            kill_failed: None,
            scroll: [ScrollHandle::new(), ScrollHandle::new()],
            tick: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Pure formatting and ordering
// ---------------------------------------------------------------------------

/// Compact token count with its unit ("999 tok", "9.7M tok", "53.3M tok"):
/// the `tokens.total` copy over the dictionary's compact number.
pub(super) fn tokens_text(total: u64, copy: SubagentCopy) -> String {
    copy.t_with("tokens.total", &[("value", &format_tokens(total, copy))])
        .to_string()
}

/// Elapsed time in at most two adjacent units ("29s", "8m 34s", "1h 2m").
pub(super) fn elapsed_text(ms: u64, copy: JobsCopy) -> String {
    format_duration(ms, &copy)
}

/// `base` + the plural suffix the client's callers select.
fn plural_key(base: &str, n: u64) -> String {
    format!("{base}{}", plural_suffix(n))
}

/// "1 subagent" / "N subagents", the header count's own plural pair.
pub(super) fn subagents_pill_text(copy: SubagentCopy, n: u64) -> String {
    count_copy(n, 0, copy).0
}

/// "1 background job" / "N background jobs".
pub(super) fn jobs_pill_text(copy: JobsCopy, n: u64) -> String {
    copy.t_with(&plural_key("activity.pill.", n), &[("n", &n.to_string())])
        .to_string()
}

/// `sectionOrder`: running first, the most recently started first, then the
/// rest, the most recently active first. Ties keep catalog order.
pub(super) fn order_agents(rows: Vec<AgentRow>) -> Vec<AgentRow> {
    let mut rows = rows;
    rows.sort_by(|left, right| {
        right
            .running
            .cmp(&left.running)
            .then_with(|| right.at.cmp(&left.at))
    });
    rows
}

/// A finished job's outcome word: the producer's terminal reason when it left
/// one (`exit code: 0`, `signal: SIGTERM; cancelled by the user`), otherwise the
/// status, with a reported exit code spelled `exit N`.
pub(super) fn outcome_text(job: &JobView, copy: JobsCopy) -> String {
    if let Some(detail) = job.detail.as_deref().filter(|detail| !detail.is_empty()) {
        return detail.to_owned();
    }
    match job.status {
        JobStatus::Completed => match job.exit_code {
            Some(code) => copy
                .t_with("terminal.exitCode", &[("code", &code.to_string())])
                .to_string(),
            None => copy.t("status.completed").to_string(),
        },
        status => copy.t(status.label_key()).to_string(),
    }
}

/// The finished list starts folded while running work exists and open once the
/// list holds only finished rows.
pub(super) fn finished_expanded(user: Option<bool>, running: usize) -> bool {
    user.unwrap_or(running == 0)
}

// ---------------------------------------------------------------------------
// Pill rendering
// ---------------------------------------------------------------------------

/// The ring spinner at `size`, drawn with the Session-panel painter.
fn spinner(id: impl Into<ElementId>, size: f32, color: Hsla) -> AnyElement {
    gpui::live(id, Duration::from_millis(1500), move |turn| {
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_state_spinner(bounds, turn, color, window),
        )
        .size(px(size))
        .flex_none()
    })
    .into_any_element()
}

impl Hero {
    fn subagents_copy(cx: &App) -> SubagentCopy {
        SubagentCopy::new(cx.global::<Catalog>().locale())
    }

    fn jobs_copy(cx: &App) -> JobsCopy {
        JobsCopy::new(cx.global::<Catalog>().locale())
    }

    /// The session's direct children, ordered for the popover.
    fn agent_rows(&self, now: i64) -> Vec<AgentRow> {
        let Some(session) = self.turn.session.as_deref() else {
            return Vec::new();
        };
        let Some(catalog) = self.subagents.catalog(session) else {
            return Vec::new();
        };
        let rows = catalog
            .entries
            .iter()
            .filter(|entry| !entry.mode.is_external())
            .map(|entry| {
                let summary = self.subagents.summary_of(&entry.id);
                let timing = summary.and_then(|summary| summary.projection_values.subagent_timing);
                let running = entry.activity == Activity::Running
                    || summary.is_some_and(|summary| summary.running);
                let at = if running {
                    timing
                        .and_then(|timing| timing.active)
                        .map_or(entry.created_at, |active| active.since)
                } else {
                    summary
                        .map_or(entry.created_at, |summary| summary.updated_at)
                        .max(entry.created_at)
                };
                let tokens =
                    summary.and_then(|summary| token_total(summary.projection_values.token_usage));
                let elapsed = summary
                    .and_then(|summary| activity_duration(Some(summary), entry.activity, now));
                let completed = completed_entry(entry, summary);
                let state = if running {
                    AgentState::Running
                } else if completed {
                    AgentState::Done
                } else if timing.and_then(|timing| timing.last_turn_completed) == Some(false) {
                    AgentState::Failed
                } else {
                    AgentState::Idle
                };
                AgentRow {
                    id: entry.id.clone(),
                    running,
                    at,
                    title: entry
                        .label
                        .clone()
                        .filter(|label| !label.is_empty())
                        .or_else(|| summary.and_then(|summary| summary.title.clone()))
                        .unwrap_or_else(|| entry_name(entry)),
                    name: entry_name(entry),
                    tokens,
                    elapsed,
                    state,
                }
            })
            .collect();
        order_agents(rows)
    }

    /// The open session's roster rows.
    fn job_rows(&self) -> Vec<JobView> {
        self.jobs
            .as_ref()
            .map(|jobs| jobs.snapshot().borrow().rows.get(jobs.session()).cloned())
            .unwrap_or_default()
            .unwrap_or_default()
    }

    /// A pill: focusable, its label and a glyph or the ring spinner.
    fn pill(
        &self,
        which: Popover,
        label: SharedString,
        glyph: Option<&'static str>,
        running: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let bounds = self.pill_bounds(which).clone();
        let focus = self.activity_focus(which).clone();
        // `JobListAction.module.css:8-12,16-27`: tertiary ink that lifts to
        // secondary on hover and on keyboard focus, with no fill of its own.
        let color = p.alias_label_tertiary;
        let id = which.id();
        let open = self.activity.open == Some(which);
        let color = if open { p.alias_label_secondary } else { color };
        // The original's StateDot "ongoing": a 14px tertiary spinner.
        let glyph_element = if running {
            state_dot(
                StateDotState::Ongoing,
                SharedString::from(format!("{id}-spinner")),
                cx,
            )
        } else {
            icon(glyph.unwrap_or("users-outline"))
                .size(PILL_ICON)
                .color(color)
                .into_any_element()
        };
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(px(PILL_ICON_GAP))
            .min_h(px(PILL_MIN_HEIGHT))
            .px(px(PILL_PADDING_X))
            .py(px(PILL_PADDING_Y))
            .rounded(px(PILL_RADIUS))
            .text_size(px(PILL_FONT))
            .line_height(px(PILL_LINE))
            .text_color(color)
            .cursor_pointer()
            .tab_index(0)
            .track_focus(&focus)
            .hover(move |style| style.text_color(p.alias_label_secondary))
            .on_click(move |event: &ClickEvent, window, cx| {
                if super::press::closed_by(which.id(), event) {
                    return;
                }
                let _ = owner.update(cx, |hero, cx| hero.toggle_activity(which, window, cx));
            })
            .child(glyph_element)
            .child(div().whitespace_nowrap().child(morph(format!("{id}-label"), label)))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |painted, (), _, _| bounds.set(Some(painted)),
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    fn pill_bounds(&self, which: Popover) -> &Rc<Cell<Option<Bounds<Pixels>>>> {
        &self.activity.pill[which.index()]
    }

    fn activity_focus(&self, which: Popover) -> &FocusHandle {
        &self.activity.focus[which.index()]
    }

    /// The header pill row; `None` when the session has neither children nor
    /// jobs left to report, and in a small window or a `column` too narrow for
    /// them beside `titles` and the preset, where the button of the Session
    /// panel opens the same lists. Also the per-render session sync: a switch
    /// closes the popover and drops the previous session's view state.
    pub(super) fn activity_pills(
        &mut self,
        column: f32,
        titles: &[SharedString],
        preset: &SharedString,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.sync_activity(cx);
        let now = crate::platform::date_now() as i64;
        let agents = self.agent_rows(now);
        let rows = self.job_rows();
        let running_jobs = rows.iter().filter(|job| is_live(job)).count();
        let finished_jobs = rows
            .iter()
            .filter(|job| !is_live(job) && !self.activity.cleared.contains(&job.id))
            .count();
        let copy = Self::subagents_copy(cx);
        let jobs_copy = Self::jobs_copy(cx);
        let agents_label = (!agents.is_empty())
            .then(|| SharedString::from(subagents_pill_text(copy, agents.len() as u64)));
        let shown_jobs = if running_jobs > 0 { running_jobs } else { finished_jobs };
        let jobs_label = (shown_jobs > 0)
            .then(|| SharedString::from(jobs_pill_text(jobs_copy, shown_jobs as u64)));
        let measured = |text: &SharedString, size| super::changes_view::measure(text, size, window, cx);
        let named: f32 = titles.iter()
            .map(|title| (measured(title, 14.0) + TITLE_PADDING).min(TITLE_MAX))
            .sum();
        let counted: f32 = [&agents_label, &jobs_label].into_iter().flatten()
            .map(|label| measured(label, PILL_FONT) + PILL_ICON + PILL_ICON_GAP + PILL_GAP)
            .sum();
        let needed = TITLE_ROW_REST + named + measured(preset, PILL_FONT) + counted;
        // A popover whose pill is gone (cleared, or the last child left) closes.
        let small = self.drawer() || column < needed;
        let stale = match self.activity.open {
            Some(Popover::Subagents) => small || agents.is_empty(),
            Some(Popover::Jobs) => small || running_jobs + finished_jobs == 0,
            None => false,
        };
        if stale {
            self.close_popover(cx);
        }
        if small || (agents.is_empty() && running_jobs + finished_jobs == 0) {
            return None;
        }
        let mut row = div()
            .ml(px(PILL_GAP - 10.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PILL_GAP));
        if let Some(label) = agents_label {
            let running = agents.iter().any(|row| row.running);
            row = row.child(self.pill(
                Popover::Subagents,
                label,
                Some("users-outline"),
                running,
                cx,
            ));
        }
        if let Some(label) = jobs_label {
            row = row.child(self.pill(
                Popover::Jobs,
                label,
                Some("layers-outline"),
                running_jobs > 0,
                cx,
            ));
        }
        Some(row.into_any_element())
    }

    /// Close the popover when the open session changed.
    fn sync_activity(&mut self, cx: &mut Context<Self>) {
        if self.activity.session == self.turn.session {
            return;
        }
        self.activity.session = self.turn.session.clone();
        if self.activity.open.take().is_some() {
            self.clear_activity_view();
            cx.notify();
        }
    }

    /// Close the open pill popover, for views outside this module.
    pub(super) fn close_activity_popover(&mut self, cx: &mut Context<Self>) {
        self.close_popover(cx);
    }

    fn close_popover(&mut self, cx: &mut Context<Self>) {
        self.activity.open = None;
        self.clear_activity_view();
        cx.notify();
    }

    /// Drop the per-popover view state: streams, expansion, the armed stop.
    fn clear_activity_view(&mut self) {
        self.activity.outputs.clear();
        self.activity.expanded.clear();
        self.activity.stop.reset();
        self.activity.kill_failed = None;
        self.activity.tick += 1;
    }

    /// Toggle one popover; opening closes the header menus and starts the tick.
    pub(super) fn toggle_activity(
        &mut self,
        which: Popover,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.activity.open == Some(which) {
            self.close_popover(cx);
            return;
        }
        if self.header_menu.is_some() {
            self.set_header_menu(None);
        }
        self.clear_activity_view();
        self.activity.open = Some(which);
        self.activity.session = self.turn.session.clone();
        self.start_tick(window, cx);
        cx.notify();
    }

    /// Dismiss from the popover surface or the window's Escape. An armed stop
    /// disarms first, so Escape reverts the button before it closes the list.
    pub(super) fn dismiss_activity(&mut self, cx: &mut Context<Self>) -> bool {
        if self.activity.open.is_none() {
            return false;
        }
        if self.activity.stop.armed() {
            self.activity.stop.reset();
            cx.notify();
            return true;
        }
        self.close_popover(cx);
        true
    }

    pub(super) fn activity_open(&self) -> bool {
        self.activity.open.is_some()
    }

    /// The shared 1s clock; runs only while a popover is open.
    fn start_tick(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.activity.tick += 1;
        let generation = self.activity.tick;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this
                    .update_in(cx, |hero, _window, cx| {
                        if hero.activity.tick != generation || hero.activity.open.is_none() {
                            return false;
                        }
                        hero.activity.stop.expire(crate::platform::date_now());
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// Open or close one job's output panel; opening starts its observation.
    pub(super) fn toggle_activity_job(
        &mut self,
        id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.activity.expanded.contains(id) {
            self.activity.expanded.remove(id);
            self.activity.outputs.remove(id);
            cx.notify();
            return;
        }
        self.activity.expanded.insert(id.to_owned());
        self.watch_output(id, window, cx);
        cx.notify();
    }

    /// Start the same `job/follow` stream the Session panel opens.
    fn watch_output(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) {
        if self.activity.outputs.contains_key(id) {
            return;
        }
        let output = Output {
            observed: Rc::new(RefCell::new(ObservedJob { job_id: id.to_owned(), ..ObservedJob::default() })),
            scroll: ScrollHandle::new(),
            follow: Rc::default(),
            _stop: None,
        };
        self.follow_job_output(id, output, window, cx);
    }

    pub(super) fn reconnect_activity_jobs(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.activity.session != self.turn.session {
            return;
        }
        for (id, mut output) in std::mem::take(&mut self.activity.outputs) {
            drop(output._stop.take());
            self.follow_job_output(&id, output, window, cx);
        }
    }

    fn follow_job_output(&mut self, id: &str, mut output: Output, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self
            .jobs
            .as_ref()
            .map(|jobs| jobs.session().to_owned())
            .or_else(|| self.turn.session.clone())
        else {
            return;
        };
        let args = super::jobs::follow_request(Some(&session), id, output.observed.borrow().cursor);
        let owner = cx.weak_entity();
        let target = window.to_async(cx);
        let publish = {
            let observed = output.observed.clone();
            let owner = owner.clone();
            let target = target.clone();
            move |frame: Result<super::jobs::Follow, String>| {
                {
                    let mut observed = observed.borrow_mut();
                    match frame {
                        Ok(frame) => super::jobs::apply_follow(&mut observed, frame),
                        Err(error) => {
                            observed.streaming = false;
                            observed.error = Some(error);
                        }
                    }
                }
                let _ = target.clone().update(|_, cx| {
                    let _ = owner.update(cx, |_hero, cx| cx.notify());
                });
            }
        };
        let items = Rc::new(publish.clone());
        let failures = Rc::new(publish.clone());
        let settled = Rc::new(publish);
        let mux = Mux::open_finite(
            "job/follow",
            args,
            move |value| items(serde_json::from_value(value).map_err(|error| error.to_string())),
            move |error| failures(Err(error)),
            move || settled(Ok(super::jobs::Follow::Status)),
        );
        if let Err(error) = &mux {
            log::warn!("{error}");
        }
        output._stop = Some(Box::new(move || drop(mux)));
        self.activity.outputs.insert(id.to_owned(), output);
    }

    /// The finished list's fold and the header list's local Clear.
    pub(super) fn toggle_activity_finished(&mut self, cx: &mut Context<Self>) {
        let running = self.job_rows().iter().filter(|job| is_live(job)).count();
        let open = finished_expanded(self.activity.finished_open, running);
        self.activity.finished_open = Some(!open);
        cx.notify();
    }

    pub(super) fn clear_activity_finished(&mut self, cx: &mut Context<Self>) {
        let keys: Vec<String> = self
            .job_rows()
            .iter()
            .filter(|job| !is_live(job))
            .map(|job| job.id.clone())
            .collect();
        self.activity.cleared.extend(keys);
        self.activity.finished_open = None;
        cx.notify();
    }

    /// One press of the stop affordance, then the next.
    pub(super) fn press_activity_stop(
        &mut self,
        id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let now = crate::platform::date_now();
        if !self.activity.stop.press(id, now) {
            self.activity.kill_failed = None;
            let generation = {
                self.activity.stop_gen += 1;
                self.activity.stop_gen
            };
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(STOP_CONFIRM_MS as u64))
                    .await;
                this.update_in(cx, |hero, _window, cx| {
                    if hero.activity.stop_gen != generation {
                        return;
                    }
                    if hero.activity.stop.expire(crate::platform::date_now()) {
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
            cx.notify();
            return;
        }
        // The confirming press: send the kill through the same request the
        // Session panel's row sends and let the roster frame settle the card.
        let Some(session) = self.jobs.as_ref().map(|jobs| jobs.session().to_owned()) else {
            return;
        };
        self.activity.killing.insert(id.to_owned());
        self.activity.kill_failed = None;
        let view = self.jobs.as_ref().map(|jobs| jobs.view().clone());
        let owner = cx.weak_entity();
        let job = id.to_owned();
        let target = window.to_async(cx);
        target
            .spawn(async move |cx| {
                let args = json!({"request": {"sessionId": session, "jobId": job}});
                let ok = call("job/kill", args).await.is_ok();
                if let Some(view) = view {
                    let _ = view.update(cx, |view, cx| view.kill_resolved(&job, ok, cx));
                }
                let _ = owner.update(cx, |hero, cx| {
                    hero.activity.killing.remove(&job);
                    if ok {
                        // Admitted: the button keeps its spinner until the
                        // roster frame settles the row (`stopping` may last).
                    } else {
                        hero.activity.stop.reset();
                        hero.activity.kill_failed = Some(job.clone());
                    }
                    cx.notify();
                });
            })
            .detach();
        cx.notify();
    }

    /// The pointer left a running card: an armed stop reverts.
    pub(super) fn leave_activity_card(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.activity.stop.leave(id) {
            cx.notify();
        }
    }

    /// Open one child's conversation, as the Session panel's row does.
    pub(super) fn open_activity_child(
        &mut self,
        address: SubagentAddress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_popover(cx);
        // The row lives in a popover the opened conversation replaces.
        let owner = cx.weak_entity();
        let session = address.child_session_id;
        window.defer(cx, move |window, cx| {
            let _ = owner.update(cx, |hero, cx| hero.open_session(Some(&session), window, cx));
        });
    }
}

// ---------------------------------------------------------------------------
// Popovers
// ---------------------------------------------------------------------------

impl Hero {
    /// The open popover, anchored under its pill.
    pub(super) fn activity_popover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.activity.open?;
        let bounds = self.activity.pill[open.index()].get()?;
        Some(match open {
            Popover::Subagents => self.subagents_popover(bounds, window, cx),
            Popover::Jobs => self.jobs_popover(bounds, window, cx),
        })
    }

    /// Elevated surface anchored 8px under `bounds`, left-aligned to it.
    fn popover_surface(
        &self,
        bounds: Bounds<Pixels>,
        width: f32,
        max_height: f32,
        id: &'static str,
        press_id: &'static str,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let hero = cx.weak_entity();
        let surface = div()
            .id(id)
            .w(px(width))
            .max_h(px(max_height))
            .flex()
            .flex_col()
            .p(px(POPOVER_PADDING))
            .rounded(px(POPOVER_RADIUS))
            // `MenuSurface`: the translucent menu fill over a 40px backdrop
            // blur, outlined only by the prominent elevation's l1 stroke.
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.menu_surface_fill)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .occlude()
            .on_mouse_down_out(move |event, _, cx| {
                let position = event.position;
                super::press::dismissed(press_id, position);
                let _ = hero.update(cx, |hero, cx| {
                    hero.dismiss_activity(cx);
                });
            })
            .child(body);
        gpui::deferred(
            gpui::anchored()
                .anchor(gpui::Corner::TopLeft)
                .position(point(bounds.left(), bounds.bottom() + px(POPOVER_GAP)))
                .snap_to_window_with_margin(px(8.0))
                .child(super::motion::menu(press_id, surface)),
        )
        .with_priority(2)
        .into_any_element()
    }

    fn subagents_popover(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let max_height = f32::from(window.viewport_size().height) * SUBAGENTS_MAX_RATIO;
        // The original's pill and breadcrumb switcher are one component; the
        // pill shows the same catalog tree, rooted at the open session.
        let list = div()
            .id("activity-subagents-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.activity.scroll[0])
            .when_some(self.subagents.pill.as_ref(), |list, (_, tree)| {
                list.child(tree.clone())
            });
        self.popover_surface(
            bounds,
            SUBAGENTS_WIDTH,
            max_height,
            "activity-subagents-popover",
            Popover::Subagents.id(),
            list.into_any_element(),
            cx,
        )
    }

    fn agent_row(
        &self,
        row: AgentRow,
        address: Option<SubagentAddress>,
        copy: SubagentCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let id = row.id.clone();
        let glyph = match row.state {
            AgentState::Running => spinner(
                SharedString::from(format!("agent-spinner-{id}")),
                PILL_ICON,
                p.alias_label_tertiary.into(),
            ),
            AgentState::Done => state_dot(
                StateDotState::Done,
                SharedString::from(format!("agent-dot-{id}")),
                cx,
            ),
            AgentState::Failed => state_dot(
                StateDotState::Error,
                SharedString::from(format!("agent-dot-{id}")),
                cx,
            ),
            AgentState::Idle => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(10.0))
                .child(
                    div()
                        .size(px(DOT_SIZE))
                        .rounded_full()
                        .border(px(1.5))
                        .border_color(p.alias_state_idle_primary),
                )
                .into_any_element(),
        };
        let tokens = row
            .tokens
            .map(|total| tokens_text(total, copy))
            .unwrap_or_default();
        let elapsed = row
            .elapsed
            .map(|ms| elapsed_text(ms.max(0) as u64, Self::jobs_copy(cx)))
            .unwrap_or_default();
        div()
            .id(SharedString::from(format!("activity-agent-{id}")))
            .flex()
            .items_start()
            .gap(px(AGENT_ROW_GAP))
            .min_h(px(40.0))
            .pt(px(AGENT_ROW_PADDING))
            .pb(px(AGENT_ROW_PADDING))
            .pl(px(9.0))
            .pr(px(6.0))
            .rounded(px(AGENT_ROW_RADIUS))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(move |_, window, cx| {
                let Some(address) = address.clone() else {
                    return;
                };
                let _ = owner.update(cx, |hero, cx| hero.open_activity_child(address, window, cx));
            })
            .child(
                div()
                    // The status glyph aligns with the title's first line.
                    .h(px(AGENT_TITLE_LINE))
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(glyph),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(AGENT_TITLE_FONT))
                            .line_height(px(AGENT_TITLE_LINE))
                            .text_color(p.alias_label_primary)
                            .line_clamp(2)
                            .child(row.title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(AGENT_NAME_FONT))
                            .line_height(px(AGENT_NAME_LINE))
                            .text_color(p.alias_label_tertiary)
                            .child(row.name),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_end()
                    .text_size(px(AGENT_METRICS_FONT))
                    .text_color(p.alias_label_tertiary)
                    .whitespace_nowrap()
                    .child(div().h(px(AGENT_TOKEN_LINE)).line_height(px(AGENT_TOKEN_LINE)).child(tokens))
                    .child(div().line_height(px(AGENT_METRICS_LINE)).child(elapsed)),
            )
            .child(
                div()
                    .my(px(4.0))
                    .size(px(AGENT_OPEN_BUTTON))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .child(
                        icon("chevron-right-outline")
                            .size(ROW_CHEVRON)
                            .color(p.alias_label_tertiary),
                    ),
            )
            .into_any_element()
    }
}

impl Hero {
    fn jobs_popover(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let copy = Self::jobs_copy(cx);
        let running = self.job_rows().into_iter().filter(is_live).count();
        let max_height = f32::from(window.viewport_size().height) * JOBS_MAX_RATIO;
        let body = div()
            .id("activity-jobs-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.activity.scroll[1])
            .child(self.running_section(copy, cx))
            .child(self.finished_section(running, copy, window, cx));
        self.popover_surface(
            bounds,
            JOBS_WIDTH,
            max_height,
            "activity-jobs-popover",
            Popover::Jobs.id(),
            body.into_any_element(),
            cx,
        )
    }

    fn section_label(&self, text: SharedString, p: &dsh_ui_prelude::Palette) -> AnyElement {
        div()
            .px(px(SECTION_PADDING_X))
            .py(px(SECTION_PADDING_Y))
            .text_size(px(SECTION_FONT))
            .line_height(px(SECTION_LINE))
            .text_color(p.alias_label_secondary)
            .child(text)
            .into_any_element()
    }

    /// The running cards, one per live job.
    fn running_section(&self, copy: JobsCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let rows: Vec<JobView> = self.job_rows().into_iter().filter(is_live).collect();
        if rows.is_empty() {
            return div().into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .child(self.section_label(copy.t("activity.running"), &p))
            .children(rows.into_iter().map(|job| {
                let key = job.id.clone();
                let expanded = self.activity.expanded.contains(&key);
                let body = self.job_card(&job, expanded, copy, cx);
                let row = div()
                    .id(SharedString::from(format!("activity-card-{key}")))
                    .flex()
                    .flex_col()
                    .mb(px(CARD_GAP))
                    .on_hover(cx.listener(move |hero, hovered: &bool, _, cx| {
                        if !*hovered {
                            hero.leave_activity_card(&key, cx);
                        }
                    }))
                    .child(body)
                    .into_any_element();
                #[cfg(all(test, not(target_arch = "wasm32")))]
                let row = list_baseline::probe_row(row, &job.id);
                row
            }))
            .into_any_element()
    }

    /// One running card: header row plus the expanded command/output body.
    fn job_card(
        &self,
        job: &JobView,
        expanded: bool,
        copy: JobsCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let id = job.id.clone();
        let may_kill = self.jobs.as_ref().is_some_and(|jobs| jobs.may_kill());
        let stop = self.activity.stop.state_of(&id);
        let pending = self.activity.killing.contains(&id);
        let elapsed = elapsed_text(
            (crate::platform::date_now() as i64)
                .saturating_sub(job.started_at as i64)
                .max(0) as u64,
            copy,
        );
        let toggle_owner = owner.clone();
        let toggle_key = id.clone();
        // `.row` centres the dot and both trailing controls on the two lines.
        let header = div()
            .relative()
            .child(job_hover_card(job, copy, format!("activity-job-card-{id}")))
            .flex()
            .items_center()
            .gap(px(AGENT_ROW_GAP))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(state_dot(
                        StateDotState::Ongoing,
                        SharedString::from(format!("job-spinner-{id}")),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(CARD_COMMAND_FONT))
                            .line_height(px(CARD_COMMAND_LINE))
                            .text_color(p.alias_label_primary)
                            .child(job.name().to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(TAG_PADDING_X))
                                    .py(px(TAG_PADDING_Y))
                                    .rounded(px(TAG_RADIUS))
                                    .bg(p.alias_interactive_bg_hover)
                                    .text_size(px(TAG_FONT))
                                    .line_height(px(TAG_LINE))
                                    .text_color(p.alias_label_secondary)
                                    .child(job.kind.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(ELAPSED_FONT))
                                    .line_height(px(TAG_LINE))
                                    .text_color(p.alias_label_tertiary)
                                    .child(morph(format!("activity-elapsed-{id}"), elapsed)),
                            ),
                    ),
            );
        let header = header
            .child(
                div()
                    .id(SharedString::from(format!("activity-expand-{id}")))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(CONTROL_SIZE))
                    .rounded(px(CONTROL_RADIUS))
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .bg(p.specific_menu)
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let key = toggle_key.clone();
                        let _ = toggle_owner
                            .update(cx, |hero, cx| hero.toggle_activity_job(&key, window, cx));
                    })
                    .child(
                        super::motion::turning_chevron(&format!("job-{id}"), expanded, 180, JOB_CHEVRON, p.alias_label_tertiary),
                    ),
            )
            // The stop sits outside the original's `.row`, so it adds the row's
            // 7px end padding to the 6px `.rowLine` gap: 13px from the chevron.
            .when(may_kill, |header| {
                header.child(
                    div()
                        .flex_none()
                        .ml(px(STOP_OFFSET))
                        .child(self.stop_control(job, stop, pending, copy, cx)),
                )
            });
        let mut card = div()
            .id(SharedString::from(format!("activity-card-body-{id}")))
            .flex()
            .flex_col()
            // `.rowLineLive` padding plus the inner `.row` padding; the card
            // barely lifts off the menu and washes with the label colour on hover.
            .pt(px(CARD_PADDING_Y))
            .pb(px(CARD_PADDING_Y))
            .pl(px(CARD_PADDING_X + 1.0))
            .pr(px(CARD_PADDING_X))
            .rounded(px(CARD_RADIUS))
            .bg(Hsla::from(p.alias_label_primary).opacity(CARD_FILL))
            .hover(move |style| style.bg(Hsla::from(p.alias_label_primary).opacity(CARD_HOVER)))
            .child(header);
        if expanded {
            card = card.child(self.output_body(job, copy, cx));
        }
        if self.activity.kill_failed.as_deref() == Some(id.as_str()) {
            card = card.child(
                div()
                    .mt(px(BODY_GAP))
                    .px(px(2.0))
                    .text_size(px(OUTCOME_FONT))
                    .line_height(px(AGENT_NAME_LINE))
                    .text_color(p.alias_state_error_primary)
                    .child(copy.t("kill.failed")),
            );
        }
        card.into_any_element()
    }

    /// The stop affordance: plain target, the confirming pill, then the spinner.
    fn stop_control(
        &self,
        job: &JobView,
        state: StopState,
        pending: bool,
        copy: JobsCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let id = job.id.clone();
        let danger = p.alias_state_error_primary;
        let button = SharedString::from(format!("activity-stop-{id}"));
        let spinner_id = SharedString::from(format!("stop-spinner-{id}"));
        let confirm_hint = SharedString::from(format!("activity-stop-hint-{id}"));
        let stop_hint = SharedString::from(format!("activity-stop-label-{id}"));
        let press = {
            let owner = owner.clone();
            let key = id.clone();
            move |window: &mut Window, cx: &mut App| {
                let key = key.clone();
                let _ = owner.update(cx, |hero, cx| hero.press_activity_stop(&key, window, cx));
            }
        };
        let base = div()
            .id(button)
            .flex()
            .flex_none()
            .items_center()
            .justify_center();
        if pending || state == StopState::Killing {
            return base
                .size(px(CONTROL_SIZE))
                .rounded(px(CONTROL_RADIUS))
                .border(px(0.5))
                .border_color(p.alias_border_l2)
                .bg(p.specific_menu)
                .opacity(0.5)
                .cursor_default()
                .child(spinner(
                    spinner_id,
                    STOP_GLYPH + 3.0,
                    p.alias_label_secondary.into(),
                ))
                .into_any_element();
        }
        if state == StopState::Confirm {
            let label = copy.t("kill.confirmAction");
            let hint_text = copy.t("activity.stopHint");
            let press = press.clone();
            return base
                .h(px(CONTROL_SIZE))
                .px(px(CONFIRM_PADDING_X))
                .gap(px(CONFIRM_GAP))
                .rounded(px(CONTROL_RADIUS))
                .bg(gpui::Rgba {
                    a: CONFIRM_TINT,
                    ..danger
                })
                .border(px(1.0))
                .border_color(danger)
                .text_color(danger)
                .text_size(px(CONFIRM_FONT))
                .line_height(px(TAG_LINE))
                .whitespace_nowrap()
                .cursor_pointer()
                .child(
                    div()
                        .flex_none()
                        .size(px(STOP_GLYPH))
                        .rounded(px(2.0))
                        .bg(danger),
                )
                .child(label)
                .child(hint(confirm_hint, hint_text, Side::Bottom).delay(200))
                .on_click(move |_, window, cx| press(window, cx))
                .into_any_element();
        }
        let hint_text = copy.t("kill.stop");
        // `.stop`: a bordered square on the menu fill whose glyph and border
        // turn to the error colour on hover.
        let error: Hsla = p.alias_state_error_primary.into();
        base.size(px(CONTROL_SIZE))
            .rounded(px(CONTROL_RADIUS))
            .border(px(0.5))
            .border_color(p.alias_border_l2)
            .bg(p.specific_menu)
            .text_color(p.alias_label_secondary)
            .cursor_pointer()
            .group("activity-stop")
            .hover(move |style| style.border_color(error.opacity(0.45)))
            .on_click(move |_, window, cx| press(window, cx))
            .child(
                div()
                    .flex_none()
                    .size(px(STOP_GLYPH))
                    .rounded(px(1.5))
                    .bg(p.alias_label_secondary)
                    .group_hover("activity-stop", move |style| style.bg(error)),
            )
            .child(hint(stop_hint, hint_text, Side::Bottom).delay(500))
            .into_any_element()
    }

    /// The expanded command and its live output.
    fn output_body(&self, job: &JobView, copy: JobsCopy, cx: &mut Context<Self>) -> AnyElement {
        use super::clip;
        let p = cx.theme().palette;
        let id = job.id.clone();
        let code_family = cx.theme().typography.code_family.clone();
        let copy_key = format!("activity-copy:{:?}:{id}", cx.entity().entity_id());
        let copied = clip::copied(&copy_key);
        let copy_label = clip::label(&copy_key, copy.t("terminal.copy"), copy.t("terminal.copied"));
        let command = job.label.clone();
        let watch = self.activity.outputs.get(&id);
        let (text, gap, error) = match watch {
            Some(output) => {
                let observed = output.observed.borrow();
                (
                    observed.text.clone(),
                    observed.gap_before,
                    observed.error.clone(),
                )
            }
            None => (String::new(), false, None),
        };
        let scroll = watch.map(|output| output.scroll.clone());
        let follow = watch.map(|output| output.follow.clone());
        let body = dsh_client_ui_jobs::units::u158a::terminal::visible_lines(&text);
        let empty = dsh_client_ui_jobs::units::u158a::terminal::lines_empty(&body);
        let output_rows: Vec<AnyElement> = body
            .iter()
            .map(|line| {
                let plain: String = line.iter().map(|span| span.text.as_str()).collect();
                div()
                    .min_h(px(CODE_LINE))
                    .line_height(px(CODE_LINE))
                    .whitespace_normal()
                    .child(plain)
                    .into_any_element()
            })
            .collect();
        let mut output = div()
            .id(SharedString::from(format!("activity-output-{id}")))
            .relative()
            .flex()
            .flex_col()
            .p(px(CODE_PADDING))
            .font_family(code_family.clone())
            .text_size(px(CODE_FONT))
            .line_height(px(CODE_LINE))
            .text_color(p.alias_label_primary);
        if empty {
            output = output.child(
                div()
                    .text_color(p.alias_label_tertiary)
                    .child(copy.t("terminal.noOutput")),
            );
        } else {
            let mut inner = div()
                .id(SharedString::from(format!("activity-output-scroll-{id}")))
                .flex()
                .flex_col()
                .max_h(px(CODE_OUTPUT_MAX))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll.as_ref().unwrap());
            if gap {
                inner = inner.child(
                    div()
                        .text_color(p.alias_label_tertiary)
                        .child(copy.t("output.gap")),
                );
            }
            inner = inner.children(output_rows);
            output = output.child(inner);
            if let (Some(scroll), Some(follow)) = (scroll.clone(), follow.clone()) {
                output = output.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            let mut follow = follow.borrow_mut();
                            let floor = scroll.max_offset().height;
                            let top = -scroll.offset().y;
                            let at_floor = floor - top <= px(0.5);
                            match follow.seen {
                                None => follow.following = true,
                                Some((seen, _)) if (seen - top).abs() > px(0.5) => {
                                    // A position the reader chose: stay only when
                                    // it is the floor that was on screen.
                                    follow.following = at_floor;
                                }
                                Some(_) => {}
                            }
                            follow.seen = Some((top, floor));
                            if follow.following && !at_floor {
                                scroll.set_offset(point(scroll.offset().x, -floor));
                                window.refresh();
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
            }
        }
        if let Some(error) = error {
            output = output.child(
                div()
                    .text_color(p.alias_state_error_primary)
                    .child(copy.t_with("output.error", &[("error", &error)])),
            );
        }
        div()
            .mt(px(BODY_GAP))
            .flex()
            .flex_col()
            .rounded(px(CODE_RADIUS))
            .border(px(1.0))
            .border_color(p.alias_border_l1)
            .bg(p.alias_markdown_code_block)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .p(px(CODE_PADDING))
                    .font_family(code_family)
                    .text_size(px(CODE_FONT))
                    .line_height(px(CODE_LINE))
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.alias_label_tertiary)
                            .child("$"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_color(p.alias_label_primary)
                            .child(job.label.clone()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("activity-copy-{id}")))
                            .flex_none()
                            .text_size(px(13.0))
                            .line_height(px(CODE_LINE))
                            .text_color(if copied {
                                p.alias_label_primary
                            } else {
                                p.alias_label_secondary
                            })
                            .cursor_pointer()
                            .hover(move |style| style.text_color(p.alias_label_primary))
                            .on_click(move |_, window, cx| clip::copy(&copy_key, command.clone(), window, cx))
                            .child(copy_label),
                    ),
            )
            .child(div().h(px(DIVIDER)).bg(p.alias_border_l1))
            .child(output)
            .into_any_element()
    }

    /// The finished disclosure, its Clear control and the settled rows.
    fn finished_section(
        &self,
        running: usize,
        copy: JobsCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let Some(jobs) = &self.jobs else {
            return div().into_any_element();
        };
        let snapshot = jobs.snapshot().borrow();
        let Some(rows) = snapshot.rows.get(jobs.session()) else {
            return div().into_any_element();
        };
        let count = rows.iter().filter(|job| self.shows_finished_job(job)).count();
        if count == 0 {
            return div().into_any_element();
        }
        let open = finished_expanded(self.activity.finished_open, running);
        let owner = cx.weak_entity();
        let toggle_owner = owner.clone();
        let clear_owner = owner.clone();
        let header = div()
            .id("activity-finished-header")
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(SECTION_PADDING_X))
            .py(px(SECTION_PADDING_Y))
            .text_size(px(SECTION_FONT))
            .line_height(px(SECTION_LINE))
            .text_color(p.alias_label_secondary)
            .child(
                div()
                    .id("activity-finished-toggle")
                    .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), dsh_ui_prelude::touch::slop(SECTION_LINE))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .rounded(px(radius::XS))
                    .cursor_pointer()
                    .hover(move |style| style.text_color(p.alias_label_primary))
                    .on_click(move |_, _, cx| {
                        let _ =
                            toggle_owner.update(cx, |hero, cx| hero.toggle_activity_finished(cx));
                    })
                    .child(
                        icon(if open {
                            "chevron-down-outline"
                        } else {
                            "chevron-right-outline"
                        })
                        .size(14.0)
                        .color(p.alias_label_secondary),
                    )
                    .child(copy.t_count("section.settledCount", "count", count)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("activity-finished-clear")
                    .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), dsh_ui_prelude::touch::slop(SECTION_LINE))
                    .flex_none()
                    .rounded(px(radius::XS))
                    .cursor_pointer()
                    .hover(move |style| style.text_color(p.alias_label_primary))
                    .on_click(move |_, _, cx| {
                        let _ = clear_owner.update(cx, |hero, cx| hero.clear_activity_finished(cx));
                    })
                    .child(copy.t("section.clear")),
            );
        let mut section = div().flex().flex_col().child(header);
        if open {
            // Short lists use their ordinary layout. A separate layout root
            // must not round the row positions differently at fractional scale.
            let window_finished = count > 32 && window.scale_factor().fract() == 0.0;
            if !window_finished {
                let finished: Vec<_> = rows.iter().filter(|job| self.shows_finished_job(job)).collect();
                let body: Vec<_> = finished.into_iter().map(|job| self.finished_row(job, copy, cx)).collect();
                return section.children(body).into_any_element();
            }
            let mut start = 0;
            let mut len = 0;
            for (index, job) in rows
                .iter()
                .enumerate()
                .filter(|(_, job)| self.shows_finished_job(job))
            {
                if self.fixed_finished_row(job) {
                    if len == 0 {
                        start = index;
                    }
                    len += 1;
                    continue;
                }
                if len != 0 {
                    section = section.child(self.finished_run(start..index, len, copy, cx));
                    len = 0;
                }
                section = section.child(self.finished_row(job, copy, cx));
            }
            if len != 0 {
                section = section.child(self.finished_run(start..rows.len(), len, copy, cx));
            }
        }
        section.into_any_element()
    }

    fn shows_finished_job(&self, job: &JobView) -> bool {
        !is_live(job) && !self.activity.cleared.contains(&job.id)
    }

    fn fixed_finished_row(&self, job: &JobView) -> bool {
        // Truncation prevents soft wrapping, not explicit line breaks. Keep those
        // producer strings and expanded output in the ordinary flow.
        !self.activity.expanded.contains(&job.id)
            && !job.name().contains('\n')
            && !job.kind.contains('\n')
            && job.detail.as_ref().is_none_or(|detail| !detail.contains('\n'))
    }

    /// Preserve the full height of a run while mounting only rows near the scroll clip.
    fn finished_run(
        &self,
        roster_range: Range<usize>,
        len: usize,
        copy: JobsCopy,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        gpui::canvas(
            move |bounds, window, cx| {
                // This is the current scroll clip and the origin after scroll clamping,
                // including large wheel deltas and height changes above this run.
                let clip = window.content_mask().bounds;
                if clip.size.height <= px(0.0) || !bounds.intersects(&clip) {
                    return None;
                }
                let row_at = |y: Pixels| f32::from(y - bounds.top()) / FINISHED_ROW_PITCH;
                let first = (row_at(clip.top()).floor() as usize).saturating_sub(1);
                let end = (row_at(clip.bottom()).ceil() as usize)
                    .saturating_add(1)
                    .min(len);
                let mut visible = owner
                    .update(cx, |hero, cx| {
                        let jobs = hero.jobs.as_ref()?;
                        let snapshot = jobs.snapshot().borrow();
                        let rows = snapshot.rows.get(jobs.session())?.get(roster_range)?;
                        Some(
                            div()
                                .flex()
                                .flex_col()
                                .w(bounds.size.width)
                                .children(
                                    rows.iter()
                                        .filter(|job| hero.shows_finished_job(job))
                                        .skip(first)
                                        .take(end.saturating_sub(first))
                                        .map(|job| hero.finished_row(job, copy, cx)),
                                )
                                .into_any_element(),
                        )
                    })
                    .ok()
                    .flatten()?;
                let origin =
                    bounds.origin + point(px(0.0), px(first as f32 * FINISHED_ROW_PITCH));
                visible.prepaint_as_root(
                    origin,
                    gpui::size(bounds.size.width.into(), gpui::AvailableSpace::MinContent),
                    window,
                    cx,
                );
                Some(visible)
            },
            |_, visible, window, cx| {
                if let Some(mut visible) = visible {
                    visible.paint(window, cx);
                }
            },
        )
        .flex_none()
        .h(px(len as f32 * FINISHED_ROW_PITCH))
    }

    /// One finished row: status dot, kind tag, command, outcome, duration.
    fn finished_row(&self, job: &JobView, copy: JobsCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let id = job.id.clone();
        let expanded = self.activity.expanded.contains(&id);
        let color: Hsla = match dsh_client_ui_jobs::units::u158a::dot_state(job) {
            StateDotState::Done => p.alias_state_success_primary.into(),
            StateDotState::Warning => p.alias_state_warn_primary.into(),
            StateDotState::Error => p.alias_state_error_primary.into(),
            StateDotState::Ongoing | StateDotState::Idle => p.alias_state_idle_primary.into(),
        };
        let duration = elapsed_text(
            job.finished_at
                .unwrap_or(job.started_at)
                .saturating_sub(job.started_at),
            copy,
        );
        let toggle_key = id.clone();
        let row = div().flex().flex_col().child(
            div()
                .id(SharedString::from(format!("activity-finished-{id}")))
                .relative()
                .child(job_hover_card(job, copy, format!("activity-job-card-{id}")))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(FINISHED_ROW_PADDING_X))
                .py(px(FINISHED_ROW_PADDING_Y))
                .rounded(px(AGENT_ROW_RADIUS))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .on_click(move |_, window, cx| {
                    let key = toggle_key.clone();
                    let _ = owner.update(cx, |hero, cx| hero.toggle_activity_job(&key, window, cx));
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(10.0))
                        .child(div().size(px(DOT_SIZE)).rounded_full().bg(color)),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(TAG_PADDING_X))
                        .py(px(TAG_PADDING_Y))
                        .rounded(px(TAG_RADIUS))
                        .text_size(px(TAG_FONT))
                        .line_height(px(TAG_LINE))
                        .text_color(p.alias_label_secondary)
                        .child(job.kind.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(FINISHED_COMMAND_FONT))
                        .line_height(px(17.0))
                        .text_color(p.alias_label_secondary)
                        .child(job.name().to_owned()),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(px(260.0))
                        .truncate()
                        .text_size(px(OUTCOME_FONT))
                        .line_height(px(TAG_LINE))
                        .text_color(p.alias_label_tertiary)
                        .child(outcome_text(job, copy)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(ELAPSED_FONT))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(duration),
                )
                // The row toggles on click; the chevron shows that it does.
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(CONTROL_SIZE))
                        .rounded(px(CONTROL_RADIUS))
                        .border(px(0.5))
                        .border_color(p.alias_border_l2)
                        .bg(p.specific_menu)
                        .child(
                            super::motion::turning_chevron(&format!("activity-more-{id}"), expanded, 180, JOB_CHEVRON, p.alias_label_tertiary),
                        ),
                ),
        );
        let row = if expanded {
            row.child(self.output_body(job, copy, cx))
        } else {
            row
        }
        .into_any_element();
        #[cfg(all(test, not(target_arch = "wasm32")))]
        let row = list_baseline::probe_row(row, &job.id);
        row
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod list_baseline;

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::Locale;

    fn agent(id: &str, running: bool, at: i64) -> AgentRow {
        AgentRow {
            id: id.to_owned(),
            running,
            at,
            title: id.to_owned(),
            name: id.to_owned(),
            tokens: None,
            elapsed: None,
            state: if running {
                AgentState::Running
            } else {
                AgentState::Done
            },
        }
    }

    fn job(detail: Option<&str>, status: JobStatus, code: Option<i32>) -> JobView {
        JobView {
            id: "bash-1".into(),
            kind: "bash".into(),
            label: "cargo test".into(),
            status,
            detail: detail.map(ToOwned::to_owned),
            exit_code: code,
            started_at: 0,
            finished_at: Some(1_000),
            ..JobView::default()
        }
    }

    #[test]
    fn token_counts_are_compact() {
        let copy = SubagentCopy::new(Locale::En);
        assert_eq!(tokens_text(999, copy), "999 tok");
        assert_eq!(tokens_text(9_700_000, copy), "9.7M tok");
        assert_eq!(tokens_text(53_300_000, copy), "53.3M tok");
        assert_eq!(tokens_text(53_000, copy), "53K tok");
    }

    #[test]
    fn elapsed_uses_two_adjacent_units() {
        let copy = JobsCopy::new(Locale::En);
        assert_eq!(elapsed_text(29_000, copy), "29s");
        assert_eq!(elapsed_text(514_000, copy), "8m 34s");
        assert_eq!(elapsed_text(3_720_000, copy), "1h 2m");
    }

    #[test]
    fn pill_labels_pluralize() {
        let agents = SubagentCopy::new(Locale::En);
        assert_eq!(subagents_pill_text(agents, 1), "1 subagent");
        assert_eq!(subagents_pill_text(agents, 3), "3 subagents");
        let jobs = JobsCopy::new(Locale::En);
        assert_eq!(jobs_pill_text(jobs, 1), "1 background job");
        assert_eq!(jobs_pill_text(jobs, 4), "4 background jobs");
    }

    #[test]
    fn running_agents_sort_first_then_newest() {
        let rows = order_agents(vec![
            agent("old-done", false, 10),
            agent("new-done", false, 30),
            agent("old-run", true, 5),
            agent("new-run", true, 20),
        ]);
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["new-run", "old-run", "new-done", "old-done"]);
    }

    #[test]
    fn outcome_prefers_the_producer_detail() {
        let copy = JobsCopy::new(Locale::En);
        assert_eq!(
            outcome_text(
                &job(
                    Some("signal: SIGTERM; cancelled by the user"),
                    JobStatus::Killed,
                    None
                ),
                copy
            ),
            "signal: SIGTERM; cancelled by the user"
        );
        assert_eq!(
            outcome_text(
                &job(Some("exit code: 1"), JobStatus::Completed, Some(1)),
                copy
            ),
            "exit code: 1"
        );
    }

    #[test]
    fn outcome_falls_back_to_the_exit_code_and_status() {
        let copy = JobsCopy::new(Locale::En);
        assert_eq!(
            outcome_text(&job(None, JobStatus::Completed, Some(0)), copy),
            "exit 0"
        );
        assert_eq!(
            outcome_text(&job(None, JobStatus::Completed, Some(1)), copy),
            "exit 1"
        );
        assert_eq!(
            outcome_text(&job(None, JobStatus::Killed, None), copy),
            "cancelled"
        );
        assert_eq!(
            outcome_text(&job(None, JobStatus::Failed, None), copy),
            "failed"
        );
    }

    #[test]
    fn stop_press_arms_then_confirms() {
        let mut stop = StopPress::default();
        assert_eq!(stop.state_of("job"), StopState::Idle);
        assert!(!stop.press("job", 1_000.0));
        assert_eq!(stop.state_of("job"), StopState::Confirm);
        // Another row's press moves the arm, it does not kill.
        assert!(!stop.press("other", 1_100.0));
        assert_eq!(stop.state_of("job"), StopState::Idle);
        assert_eq!(stop.state_of("other"), StopState::Confirm);
        // The confirming press inside the window asks for the kill.
        assert!(stop.press("other", 2_500.0));
        assert_eq!(stop.state_of("other"), StopState::Killing);
        // After that, a press on another row arms that row instead.
        assert!(!stop.press("job", 3_000.0));
        assert_eq!(stop.state_of("job"), StopState::Confirm);
        assert_eq!(stop.state_of("other"), StopState::Idle);
    }

    #[test]
    fn armed_stop_expires_after_four_seconds() {
        let mut stop = StopPress::default();
        assert!(!stop.press("job", 10_000.0));
        assert!(!stop.expire(10_000.0 + STOP_CONFIRM_MS - 1.0));
        assert_eq!(stop.state_of("job"), StopState::Confirm);
        assert!(stop.expire(10_000.0 + STOP_CONFIRM_MS + 1.0));
        assert_eq!(stop.state_of("job"), StopState::Idle);
        // A press after the window arms again instead of killing.
        assert!(!stop.press("job", 20_000.0));
        assert!(!stop.press("job", 20_000.0 + STOP_CONFIRM_MS + 1.0));
        assert_eq!(stop.state_of("job"), StopState::Confirm);
    }

    #[test]
    fn leaving_the_card_reverts_the_armed_stop() {
        let mut stop = StopPress::default();
        assert!(!stop.press("job", 0.0));
        assert!(!stop.leave("other"));
        assert_eq!(stop.state_of("job"), StopState::Confirm);
        assert!(stop.leave("job"));
        assert_eq!(stop.state_of("job"), StopState::Idle);
    }

    #[test]
    fn finished_list_folds_while_work_runs() {
        assert!(finished_expanded(None, 0));
        assert!(!finished_expanded(None, 2));
        assert!(finished_expanded(Some(true), 3));
        assert!(!finished_expanded(Some(false), 0));
    }
}
