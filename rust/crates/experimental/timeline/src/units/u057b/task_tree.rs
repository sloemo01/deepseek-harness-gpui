//! Expandable task hierarchy, tree navigation, overview statistics, and transfer chrome.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, App, ClickEvent, FocusHandle, KeyDownEvent, MouseDownEvent, Pixels, Point, Render,
    Window, anchored, deferred, div, px,
};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::icons::icon;
use dsh_ui_prelude::menu_style::{self, MenuStyle};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::surface::{From, surface};
use dsh_ui_prelude::theme::ActiveTheme;

use crate::units::u053b::periods::format_duration;
use crate::units::u053b::policy::MINUTE_MS;
use crate::units::u053b::records::{ControlAction, Priority, TaskStatus, TimelineView, Tree};
#[cfg(not(feature = "test-support"))]
use crate::units::u053b::tasks::measure_all;
use crate::units::u053b::tasks::{Measure, ProgressParts, priorities_of};
use crate::units::u057b::actions::{TaskAction, TaskReference, TaskRequest, TaskTreeReference};
#[cfg(feature = "test-support")]
use crate::units::u057b::measurement::measure_task_progress as measure_all;
use crate::units::u057b::progress::{
    Fill, Moves, format_progress, progress_bar, progress_breakdown,
};
use crate::units::u057b::store::{TimelineTab, ViewState};
use crate::units::u057b::task_actions::{PlaybackState, task_control_presentation};
use crate::units::u057c::copy;
use crate::units::u057c::style;
use crate::units::u074b::status::{StatusTone, status_tone};

/// Whole minutes in the units of formatDuration; less than one minute reads `<1m`.
pub fn format_minutes(minutes: u64, language: &str) -> String {
    if minutes < 1 {
        "<1m".into()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else {
        let _ = language;
        format_duration(minutes as f64 * MINUTE_MS)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskTreeDerived {
    pub selected: Option<usize>,
    pub missing: bool,
    pub single: bool,
    pub previous: Option<usize>,
    pub next: Option<usize>,
    pub parents: HashSet<String>,
    pub leaves: Vec<String>,
    pub done_leaves: usize,
    pub elapsed_ms: f64,
    pub remaining_ms: Option<f64>,
    pub working: bool,
}

pub fn selected_tree<'a>(view: &'a TimelineView, state: &ViewState) -> Option<&'a Tree> {
    view.trees
        .iter()
        .find(|item| Some(&item.id) == state.tree.as_ref().or(view.active_tree_id.as_ref()))
}

type Measures = HashMap<Option<String>, Measure>;

pub fn derive_task_tree(
    view: &TimelineView,
    state: &ViewState,
    now: f64,
    running: bool,
    segmented: bool,
) -> TaskTreeDerived {
    let tree = selected_tree(view, state);
    let measures = tree.map(|tree| measure_all(&tree.tasks, segmented));
    let overall = measures.as_ref().and_then(|measures| measures.get(&None));
    derive_with_progress(view, state, tree, now, running, overall)
}

fn derive_with_progress(
    view: &TimelineView,
    state: &ViewState,
    tree: Option<&Tree>,
    now: f64,
    running: bool,
    overall: Option<&Measure>,
) -> TaskTreeDerived {
    let missing = state.tree.is_some() && tree.is_none();
    let tree_index = tree.and_then(|tree| view.trees.iter().position(|item| item.id == tree.id));
    let single = view.trees.len() == 1 && tree.is_some();
    let mut parents = HashSet::new();
    if let Some(tree) = tree {
        for task in tree
            .tasks
            .iter()
            .filter(|task| task.status != TaskStatus::Retired)
        {
            if let Some(parent) = &task.parent {
                parents.insert(parent.clone());
            }
        }
    }
    let leaves = tree
        .map(|tree| {
            tree.tasks
                .iter()
                .filter(|task| task.status != TaskStatus::Retired && !parents.contains(&task.id))
                .map(|task| task.id.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let working = overall.is_some_and(|measure| measure.status == TaskStatus::Active) && running;
    let observed_at = if !working {
        tree.map(|tree| {
            tree.tasks
                .iter()
                .map(|task| task.updated_at)
                .fold(tree.created_at, f64::max)
        })
        .unwrap_or(now)
    } else {
        now
    };
    let elapsed = tree
        .map(|tree| (observed_at - tree.created_at).max(0.0))
        .unwrap_or(0.0);
    let remaining = overall.and_then(|overall| {
        (overall.progress > 0.0).then_some(elapsed * (1.0 - overall.progress) / overall.progress)
    });
    TaskTreeDerived {
        selected: tree_index,
        missing,
        single,
        previous: tree_index.and_then(|index| index.checked_sub(1)),
        next: tree_index.and_then(|index| (index + 1 < view.trees.len()).then_some(index + 1)),
        parents,
        done_leaves: tree
            .map(|tree| {
                tree.tasks
                    .iter()
                    .filter(|task| {
                        task.status == TaskStatus::Done
                            && leaves.iter().any(|leaf| leaf == &task.id)
                    })
                    .count()
            })
            .unwrap_or(0),
        leaves,
        elapsed_ms: elapsed,
        remaining_ms: remaining,
        working,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskRowModel {
    pub task_id: String,
    pub parent: Option<String>,
    pub depth: usize,
    pub title: String,
    pub note: String,
    pub status: TaskStatus,
    pub priority: Option<Priority>,
    pub progress: f64,
    pub measure: Measure,
    pub nested: bool,
    pub expanded: bool,
}

/// Flatten visible hierarchy in source order while preserving collapsed branches.
pub fn task_rows(tree: &Tree, state: &ViewState, segmented: bool) -> Vec<TaskRowModel> {
    let measures = measure_all(&tree.tasks, segmented);
    rows_with_progress(tree, state, &measures)
}

fn rows_with_progress(tree: &Tree, state: &ViewState, measures: &Measures) -> Vec<TaskRowModel> {
    let priorities = priorities_of(&tree.tasks);
    let parents: HashSet<String> = tree
        .tasks
        .iter()
        .filter(|task| task.status != TaskStatus::Retired)
        .filter_map(|task| task.parent.clone())
        .collect();
    let collapsed = state.collapsed.get(&tree.id);
    let mut rows = Vec::new();
    fn visit(
        tree: &Tree,
        parent: Option<&str>,
        depth: usize,
        parents: &HashSet<String>,
        collapsed: Option<&Vec<String>>,
        measures: &Measures,
        priorities: &HashMap<String, Option<Priority>>,
        rows: &mut Vec<TaskRowModel>,
    ) {
        for item in tree
            .tasks
            .iter()
            .filter(|item| item.parent.as_deref() == parent && item.status != TaskStatus::Retired)
        {
            let Some(measure) = measures.get(&Some(item.id.clone())) else {
                continue;
            };
            let nested = parents.contains(&item.id);
            let expanded = !collapsed.is_some_and(|ids| ids.contains(&item.id));
            rows.push(TaskRowModel {
                task_id: item.id.clone(),
                parent: item.parent.clone(),
                depth,
                title: item.title.clone(),
                note: item.note.clone(),
                status: measure.status,
                priority: priorities.get(&item.id).copied().flatten(),
                progress: measure.progress,
                measure: measure.clone(),
                nested,
                expanded,
            });
            if nested && expanded {
                visit(
                    tree,
                    Some(&item.id),
                    depth + 1,
                    parents,
                    collapsed,
                    measures,
                    priorities,
                    rows,
                );
            }
        }
    }
    visit(
        tree,
        None,
        0,
        &parents,
        collapsed,
        measures,
        &priorities,
        &mut rows,
    );
    rows
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskTreeEvent {
    SelectTree(String),
    Toggle { tree: String, task: String },
    OpenTask { tree: String, task: String },
    Request(TaskRequest),
    ExpandAll(String),
    CollapseAll(String),
    Import,
    Export(String),
    Remove(String),
    OpenActiveTree,
}

/// Native task tree page. Menu/modal host integration consumes the public event queue.
pub struct TaskTreeView {
    pub session_id: String,
    pub view: Rc<TimelineView>,
    pub state: ViewState,
    pub now: f64,
    pub decimals: u32,
    pub segmented: bool,
    pub playback: PlaybackState,
    pub running: bool,
    pub language: String,
    pub focus: FocusHandle,
    pub popup: Option<TreePopup>,
    /// The popup row the keyboard is on.
    walked: Option<usize>,
    /// The popup a press outside it closed, and where that press was.
    dismissed: Option<(TreePopup, Point<Pixels>)>,
    /// A pause or resume request is on its way.
    pub busy: bool,
    pub request_failed: bool,
    moves: Moves,
    /// The plan was last drawn narrower than [`style::TREE_COMPACT_WIDTH`].
    compact: bool,
    pub message: Option<String>,
    pub events: Vec<TaskTreeEvent>,
}

impl TaskTreeView {
    pub fn new(
        session_id: impl Into<String>,
        view: TimelineView,
        playback: PlaybackState,
        language: impl Into<String>,
        focus: FocusHandle,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            view: Rc::new(view),
            state: ViewState::default(),
            now: 0.0,
            decimals: 2,
            segmented: true,
            playback,
            running: false,
            language: language.into(),
            focus,
            popup: None,
            walked: None,
            dismissed: None,
            busy: false,
            request_failed: false,
            moves: Moves::default(),
            compact: false,
            message: None,
            events: vec![],
        }
    }

    pub fn tree(&self) -> Option<&Tree> {
        selected_tree(&self.view, &self.state)
    }

    pub fn derived(&self) -> TaskTreeDerived {
        derive_task_tree(
            &self.view,
            &self.state,
            self.now,
            self.running,
            self.segmented,
        )
    }

    pub fn rows(&self) -> Vec<TaskRowModel> {
        self.tree()
            .map(|tree| task_rows(tree, &self.state, self.segmented))
            .unwrap_or_default()
    }

    pub fn remaining_text(&self) -> String {
        self.format_remaining(self.derived().remaining_ms)
    }

    fn format_remaining(&self, remaining_ms: Option<f64>) -> String {
        match remaining_ms {
            None => copy::translate(&self.language, "unknown", &[]),
            Some(ms) => format!(
                "≈{}",
                format_minutes((ms / MINUTE_MS).round().max(1.0) as u64, &self.language)
            ),
        }
    }

    /// Apply the local viewing part of an event. Export/import/remove effects are still
    /// consumed by the host action seam; hierarchy disclosure and selection are owned here.
    pub fn apply_event(&mut self, event: &TaskTreeEvent) {
        match event {
            TaskTreeEvent::SelectTree(tree) => {
                self.state.tree = Some(tree.clone());
            }
            TaskTreeEvent::Toggle { tree, task } => self.state.toggle(tree, task),
            TaskTreeEvent::OpenTask { .. } => {}
            TaskTreeEvent::ExpandAll(tree_id) => {
                if let Some(tree) = self.view.trees.iter().find(|tree| tree.id == *tree_id) {
                    self.state.expand_all(tree);
                }
            }
            TaskTreeEvent::CollapseAll(tree_id) => {
                if let Some(tree) = self.view.trees.iter().find(|tree| tree.id == *tree_id) {
                    let parents: HashSet<String> = tree
                        .tasks
                        .iter()
                        .filter(|task| task.status != TaskStatus::Retired)
                        .filter_map(|task| task.parent.clone())
                        .collect();
                    self.state.collapse_all(
                        tree,
                        tree.tasks
                            .iter()
                            .filter(|task| parents.contains(&task.id))
                            .map(|task| task.id.clone()),
                    );
                }
            }
            TaskTreeEvent::OpenActiveTree => {
                self.state.tree = None;
            }
            TaskTreeEvent::Request(_)
            | TaskTreeEvent::Import
            | TaskTreeEvent::Export(_)
            | TaskTreeEvent::Remove(_) => {}
        }
    }

    fn emit(&mut self, event: TaskTreeEvent) {
        self.apply_event(&event);
        self.events.push(event);
    }

    pub fn imported(&mut self, tree: String, warning: bool) {
        self.state.tree = Some(tree);
        self.state.tab = TimelineTab::Tasks;
        self.state.details.tasks.clear();
        self.message = warning.then(|| copy::translate(&self.language, "treeNotifyUnknown", &[]));
    }

    pub fn removed(&mut self, warning: bool) {
        self.message = warning.then(|| copy::translate(&self.language, "treeNotifyUnknown", &[]));
    }

    pub fn take_events(&mut self) -> Vec<TaskTreeEvent> {
        std::mem::take(&mut self.events)
    }
}

/// A popup of the plan's header row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreePopup {
    /// The list of the Session's plans.
    Picker,
    /// The `…` menu.
    Actions,
}

/// One row of a [`TreePopup`].
#[derive(Debug, Clone, PartialEq)]
pub struct TreePopupRow {
    pub id: String,
    pub label: String,
    pub glyph: Option<&'static str>,
    pub danger: bool,
    pub enabled: bool,
    pub current: bool,
}

/// One line of text: a browser draws a line break in `nowrap` text as a space.
fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn ellipsized(text: &str) -> gpui::Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(single_line(text))
}

/// The shared `Tag` pill with the Timeline's narrower padding.
fn status_tag(status: TaskStatus, language: &str, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    let (ink, fill) = match status_tone(status) {
        StatusTone::Neutral => (p.alias_label_secondary, Some(p.alias_bg_module_platform)),
        StatusTone::Info => {
            let ink = p.alias_state_business_primary;
            (ink, Some(style::faded(ink, 0.1)))
        }
        StatusTone::Success => {
            let ink = p.alias_state_success_primary;
            (ink, Some(style::faded(ink, 0.1)))
        }
        StatusTone::Warning => {
            let ink = p.alias_state_warn_primary;
            (ink, Some(style::faded(ink, 0.12)))
        }
        StatusTone::Quiet => (p.alias_label_tertiary, None),
    };
    div()
        .flex_none()
        .px(px(6.0))
        .rounded_full()
        .text_size(px(style::TAG_FONT))
        .line_height(px(16.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(ink)
        .when_some(fill, |tag, fill| tag.bg(fill))
        .child(copy::translate(language, status.as_str(), &[]))
}

/// The mark before a task without subtasks: a check, or a dot that is filled
/// while the task is active.
fn leaf_mark(status: TaskStatus, cx: &App) -> gpui::AnyElement {
    let color = style::status_color(cx.theme(), status.as_str());
    if status == TaskStatus::Done {
        return icon("check-outline")
            .size(14.0)
            .color(color)
            .into_any_element();
    }
    div()
        .size(px(style::STATUS_DOT))
        .rounded_full()
        .border_1()
        .border_color(color)
        .when(status == TaskStatus::Active, |dot| dot.bg(color))
        .into_any_element()
}

/// What every row of a plan is drawn with.
#[derive(Clone, Copy)]
struct Rows<'a> {
    tree_id: &'a str,
    decimals: u32,
    language: &'a str,
    moves: &'a Moves,
    rows: &'a Rc<Vec<TaskRowModel>>,
    /// The agent works on this plan, so light runs over its current tasks.
    working: bool,
    /// The panel is too narrow for a bar beside each title.
    compact: bool,
}

/// The key of a task in [`Moves`].
fn move_key(tree_id: &str, task: &str) -> String {
    format!("{tree_id}/{task}")
}

/// A bar that tells how much work is done, active, open and blocked while the pointer is on
/// it.
#[allow(clippy::too_many_arguments)]
fn progress_control(
    id: String,
    fill: Fill,
    status: TaskStatus,
    parts: Option<&ProgressParts>,
    height: f32,
    working: bool,
    decimals: u32,
    language: &str,
    cx: &App,
) -> gpui::Div {
    let flow = (working && status == TaskStatus::Active).then(|| format!("{id}-flow").into());
    div()
        .relative()
        .w_full()
        .child(progress_bar(fill, status, height, flow, cx))
        .when_some(parts, |control, parts| {
            let label = progress_breakdown(parts, decimals, language);
            control.child(hint(id, label, Side::Top).max_width(360.0))
        })
}

fn task_row(
    row: &TaskRowModel,
    draw: Rows<'_>,
    cx: &mut gpui::Context<TaskTreeView>,
) -> gpui::AnyElement {
    let Rows {
        tree_id,
        decimals,
        language,
        moves,
        working,
        compact,
        ..
    } = draw;
    let key = move_key(tree_id, &row.task_id);
    let fill = moves.fill(&key, Fill::new(row.progress, row.measure.parts.as_ref()));
    let theme = cx.theme();
    let p = theme.palette;
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(20.0))
        .h(px(28.0))
        // Beside a title of two lines, the mark stays where the tree's line ends.
        .when(compact, |mark| mark.mt(px(9.75)));
    let mark = if row.nested {
        let (tree, task) = (tree_id.to_owned(), row.task_id.clone());
        mark.id(gpui::SharedString::from(format!(
            "timeline-task-disclosure-{}",
            row.task_id
        )))
        .cursor_pointer()
        .child(
            icon("chevron-right-outline")
                .size(14.0)
                .rotate(90.0 * moves.open(&key, row.expanded))
                .color(p.alias_label_secondary),
        )
        .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
            this.emit(TaskTreeEvent::Toggle {
                tree: tree.clone(),
                task: task.clone(),
            });
            cx.notify();
        }))
        .into_any_element()
    } else {
        mark.child(leaf_mark(row.status, cx)).into_any_element()
    };
    let (title_tree, title_task) = (tree_id.to_owned(), row.task_id.clone());
    let title = div()
        .id(gpui::SharedString::from(format!(
            "timeline-task-title-{}",
            row.task_id
        )))
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(if compact { 0.0 } else { style::TASK_TITLE_MIN }))
        .py(px(4.0))
        .cursor_pointer()
        .child(if compact {
            div()
                .min_w_0()
                .line_clamp(2)
                .text_ellipsis()
                .child(single_line(&row.title))
        } else {
            ellipsized(&row.title)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .mt(px(4.0))
                .text_size(px(style::SMALL_FONT))
                .text_color(p.alias_label_secondary)
                .child(status_tag(row.status, language, cx))
                .when_some(row.priority, |line, priority| {
                    let ink = style::priority_color(theme, Some(priority.as_str()));
                    line.child(
                        div()
                            .flex_none()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .text_size(px(style::TAG_FONT))
                            .line_height(px(14.3))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(ink)
                            .bg(style::color_mix_8(ink))
                            .child(priority.as_str()),
                    )
                })
                .when(!row.note.trim().is_empty(), |line| {
                    let selector = format!("timeline-note-{}", row.task_id);
                    line.child(
                        ellipsized(&row.note)
                            .flex_1()
                            .debug_selector(move || selector),
                    )
                }),
        )
        .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
            this.emit(TaskTreeEvent::OpenTask {
                tree: title_tree.clone(),
                task: title_task.clone(),
            });
            cx.notify();
        }));
    let hover = p.alias_bg_layer_1;
    let selector = format!("timeline-row-{}", row.task_id);
    #[cfg(feature = "test-support")]
    super::measurement::count(|counts| counts.tasks_built += 1);
    div()
        .flex()
        .map(|line| {
            if compact {
                line.items_start()
            } else {
                line.items_center()
            }
        })
        .gap(px(6.0))
        .w_full()
        .min_h(px(style::TASK_ROW_MIN_HEIGHT))
        .p(px(4.0))
        .rounded(px(radius::MD))
        .hover(move |row| row.bg(hover))
        .debug_selector(move || selector)
        .child(mark)
        .child(title)
        .when(!compact, |line| {
            line.child(
                div()
                    .min_w_0()
                    .w(px(style::TASK_PROGRESS_WIDTH))
                    .child(progress_control(
                        format!("timeline-progress-{}", row.task_id),
                        fill,
                        row.status,
                        row.measure.parts.as_ref(),
                        style::TASK_PROGRESS_HEIGHT,
                        working,
                        decimals,
                        language,
                        cx,
                    )),
            )
        })
        .child(
            style::tabular(div())
                .flex()
                .flex_none()
                .justify_end()
                .map(|percent| {
                    if compact {
                        // On the first line of the title.
                        percent.pt(px(6.0))
                    } else {
                        percent.min_w(px(style::PERCENT_WIDTH))
                    }
                })
                .text_size(px(style::SMALL_FONT))
                .text_color(p.alias_label_secondary)
                .child(format!(
                    "{}%",
                    format_progress(shown_progress(fill, row.progress), decimals)
                )),
        )
        .map(|row| {
            #[cfg(feature = "test-support")]
            if super::measurement::active() {
                return row.relative().child(super::measurement::paint_probe(false));
            }
            row
        })
        .into_any_element()
}

/// The number beside a bar counts along with it, and ends on the exact value.
fn shown_progress(fill: Fill, progress: f64) -> f64 {
    let shown = f64::from(fill.value);
    if (shown - progress).abs() < 1e-4 {
        progress
    } else {
        shown
    }
}

/// From the line of a group to the row it leads to.
const TREE_BRANCH: f32 = style::TREE_NEST_BORDER + style::TREE_CONNECTOR_WIDTH;

/// Rows this far outside the visible part of the list are built.
const ROW_MARGIN: f32 = 160.0;

/// The row at `index`. Away from the visible part of the panel only its height is
/// kept, so a long plan scrolls as lightly as a short one.
fn seen_row(index: usize, draw: Rows<'_>, cx: &gpui::Context<TaskTreeView>) -> gpui::LazyBlock {
    let row = &draw.rows[index];
    let mut look = std::hash::DefaultHasher::new();
    (draw.tree_id, &row.task_id, &row.title, &row.note).hash(&mut look);
    (row.priority.is_some(), draw.compact, draw.language).hash(&mut look);
    let (rows, view, working) = (draw.rows.clone(), cx.entity().downgrade(), draw.working);
    let id = gpui::SharedString::from(format!("timeline-seat-{}", row.task_id));
    gpui::lazy_block(id, look.finish(), px(0.0), move |_, cx| {
        view.update(cx, |this, cx| {
            let language = this.language.clone();
            let tree_id = this.tree().map(|tree| tree.id.clone()).unwrap_or_default();
            let draw = Rows {
                tree_id: &tree_id,
                decimals: this.decimals,
                language: &language,
                moves: &this.moves,
                rows: &rows,
                working,
                compact: this.compact,
            };
            task_row(&rows[index], draw, cx)
        })
        .unwrap_or_else(|_| div().into_any_element())
    })
    .within(px(ROW_MARGIN))
}

/// The rows at `depth` from the front of `rows`, each with its subtasks in an
/// indented group that a line connects to it.
fn task_group(
    rows: &mut std::iter::Peekable<std::iter::Enumerate<std::slice::Iter<'_, TaskRowModel>>>,
    depth: usize,
    draw: Rows<'_>,
    cx: &mut gpui::Context<TaskTreeView>,
) -> gpui::Div {
    let line = style::tree_line_color(cx.theme());
    let mut group = div().flex().flex_col().w_full();
    while let Some((index, _)) = rows.next_if(|(_, row)| row.depth == depth) {
        let mut item = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .child(seen_row(index, draw, cx));
        if rows.peek().is_some_and(|(_, next)| next.depth > depth) {
            let nested = task_group(rows, depth + 1, draw, cx);
            let indent = style::TREE_NEST_MARGIN + TREE_BRANCH;
            item = item.child(div().pl(px(indent)).child(nested));
        }
        if depth > 0 {
            // A line runs past each subtask to the next one, and bends into the last.
            let more = rows.peek().is_some_and(|(_, next)| next.depth == depth);
            let branch = div().absolute().left(px(-TREE_BRANCH));
            let connector = branch
                .w(px(TREE_BRANCH))
                .border_color(line)
                .border_b(px(style::TREE_NEST_BORDER))
                .top_0()
                .h(px(style::TREE_CONNECTOR_TOP + style::TREE_NEST_BORDER));
            item = if more {
                item.child(connector).child(
                    div()
                        .absolute()
                        .left(px(-TREE_BRANCH))
                        .top_0()
                        .bottom_0()
                        .w(px(style::TREE_NEST_BORDER))
                        .bg(line),
                )
            } else {
                item.child(
                    connector
                        .border_l(px(style::TREE_NEST_BORDER))
                        .rounded_bl(px(style::TREE_CONNECTOR_BEND)),
                )
            };
        }
        group = group.child(item);
    }
    group
}

impl TaskTreeView {
    /// Covers the plan unseen and draws it again when it becomes narrow or wide.
    fn width_watch(&self, cx: &gpui::Context<Self>) -> impl gpui::IntoElement + use<> {
        let view = cx.entity().downgrade();
        let drawn = self.compact;
        gpui::canvas(
            move |bounds, _, cx| {
                let compact = bounds.size.width < px(style::TREE_COMPACT_WIDTH);
                if compact != drawn {
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.compact = compact;
                            cx.notify();
                        });
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Settle the plan's pause or resume request.
    pub fn request_settled(&mut self, ok: bool) {
        if std::mem::take(&mut self.busy) && !ok {
            self.request_failed = true;
        }
    }

    pub fn popup_rows(&self, popup: TreePopup) -> Vec<TreePopupRow> {
        let tree = self.tree();
        if popup == TreePopup::Picker {
            return self
                .view
                .trees
                .iter()
                .map(|item| TreePopupRow {
                    id: item.id.clone(),
                    label: single_line(&item.title),
                    glyph: None,
                    danger: false,
                    enabled: true,
                    current: tree.is_some_and(|tree| tree.id == item.id),
                })
                .collect();
        }
        let nested = tree.is_some_and(|tree| {
            tree.tasks
                .iter()
                .any(|task| task.status != TaskStatus::Retired && task.parent.is_some())
        });
        [
            ("expand", "expandAll", "chevron-down-outline", nested, true),
            (
                "collapse",
                "collapseAll",
                "chevron-right-outline",
                nested,
                true,
            ),
            ("import", "importTree", "plus-outline", true, !self.running),
            (
                "export",
                "exportTree",
                "download-outline",
                tree.is_some(),
                true,
            ),
            (
                "remove",
                "deleteTree",
                "trash-outline",
                tree.is_some(),
                !self.running,
            ),
        ]
        .into_iter()
        .filter(|(_, _, _, shown, _)| *shown)
        .map(|(id, key, glyph, _, enabled)| TreePopupRow {
            id: id.into(),
            label: copy::translate(&self.language, key, &[]),
            glyph: Some(glyph),
            danger: id == "remove",
            enabled,
            current: false,
        })
        .collect()
    }

    /// Act on row `id` of `popup` and close it.
    pub fn choose(&mut self, popup: TreePopup, id: &str) {
        self.popup = None;
        if popup == TreePopup::Picker {
            self.emit(TaskTreeEvent::SelectTree(id.to_owned()));
            return;
        }
        self.message = None;
        if id == "import" {
            self.emit(TaskTreeEvent::Import);
            return;
        }
        let Some(tree) = self.tree().map(|tree| tree.id.clone()) else {
            return;
        };
        self.emit(match id {
            "expand" => TaskTreeEvent::ExpandAll(tree),
            "collapse" => TaskTreeEvent::CollapseAll(tree),
            "export" => TaskTreeEvent::Export(tree),
            _ => TaskTreeEvent::Remove(tree),
        });
    }

    fn toggle_popup(
        &mut self,
        popup: TreePopup,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        // The press that ends in this click may have just closed the popup.
        let closed = match (self.dismissed.take(), event) {
            (Some((closed, at)), ClickEvent::Mouse(click)) => {
                closed == popup && at == click.down.position
            }
            _ => false,
        };
        if closed || self.popup == Some(popup) {
            self.popup = None;
        } else {
            self.popup = Some(popup);
            self.walked = None;
            window.focus(&self.focus);
        }
        cx.notify();
    }

    fn popup_key(
        &mut self,
        popup: TreePopup,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let rows = self.popup_rows(popup);
        let enabled: Vec<usize> = (0..rows.len()).filter(|row| rows[*row].enabled).collect();
        let at = enabled.iter().position(|row| Some(*row) == self.walked);
        let count = enabled.len();
        let step = match event.keystroke.key.as_str() {
            "escape" => {
                self.popup = None;
                None
            }
            "enter" | "space" => {
                if let Some(row) = self.walked.and_then(|row| rows.get(row)) {
                    self.choose(popup, &row.id);
                }
                None
            }
            "down" if count > 0 => Some(at.map_or(0, |at| (at + 1) % count)),
            "up" if count > 0 => Some(at.map_or(count - 1, |at| (at + count - 1) % count)),
            "home" if count > 0 => Some(0),
            "end" if count > 0 => Some(count - 1),
            _ => return,
        };
        if let Some(step) = step {
            self.walked = Some(enabled[step]);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn popup_card(&self, popup: TreePopup, cx: &mut gpui::Context<Self>) -> gpui::AnyElement {
        let theme = cx.theme();
        let p = theme.palette;
        let mut card = div()
            .id("timeline-popup")
            .debug_selector(|| "timeline-popup".into())
            .track_focus(&self.focus)
            .menu_card()
            .min_w(px(144.0))
            .max_w(px(360.0))
            .max_h(px(360.0))
            .overflow_y_scroll()
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.menu_surface_fill)
            .shadow(theme.elevation_prominent(p.alias_border_l1))
            .text_color(p.alias_label_primary)
            .occlude()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.popup_key(popup, event, window, cx);
            }))
            .on_mouse_down_out(
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    this.dismissed = Some((popup, event.position));
                    this.popup = None;
                    cx.notify();
                }),
            );
        for (index, row) in self.popup_rows(popup).into_iter().enumerate() {
            let (ink, mark, hover) = if row.danger {
                let danger = p.alias_state_error_primary;
                (danger, danger, p.alias_interactive_bg_hover_danger)
            } else {
                (
                    p.alias_label_primary,
                    p.alias_menu_icon,
                    p.alias_interactive_bg_hover,
                )
            };
            let id = row.id.clone();
            let selector = format!("timeline-popup-{}", row.id);
            card = card.child(
                div()
                    .id(gpui::SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .menu_row()
                    .text_color(ink)
                    .when_some(row.glyph, |line, glyph| {
                        line.child(icon(glyph).size(14.0).color(mark))
                    })
                    .child(ellipsized(&row.label).flex_1())
                    .when(row.current, |line| {
                        line.child(
                            icon("check-outline")
                                .size(14.0)
                                .color(p.alias_label_primary),
                        )
                    })
                    .when(!row.enabled, |line| line.opacity(0.5))
                    .when(row.enabled, |line| {
                        line.cursor_pointer()
                            .when(self.walked == Some(index), |line| line.bg(hover))
                            .hover(move |line| line.bg(hover))
                            .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                                this.choose(popup, &id);
                                cx.notify();
                            }))
                    }),
            );
        }
        let (key, corner) = match popup {
            TreePopup::Picker => ("timeline-tree-picker", gpui::Corner::TopLeft),
            TreePopup::Actions => ("timeline-tree-actions", gpui::Corner::TopRight),
        };
        let seat = div().absolute().top_full().mt(px(menu_style::ANCHOR));
        let seat = match popup {
            TreePopup::Picker => seat.left_0(),
            TreePopup::Actions => seat.right_0(),
        };
        seat.child(
            deferred(
                anchored()
                    .anchor(corner)
                    .snap_to_window_with_margin(px(12.0))
                    .child(surface(key, From::Pointer, card)),
            )
            .with_priority(2),
        )
        .into_any_element()
    }

    /// The row with the plan's name, the buttons to its neighbors and the menu.
    fn navigation(&self, derived: &TaskTreeDerived, cx: &mut gpui::Context<Self>) -> gpui::Div {
        let p = cx.theme().palette;
        let mut nav = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_h(px(44.0))
            .px(px(34.0))
            .mb(px(16.0));
        let square = |id: &'static str, glyph: &'static str, enabled: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(style::ICON_BUTTON))
                .rounded(px(radius::MD))
                .child(icon(glyph).size(18.0).color(p.alias_label_secondary))
                .when(!enabled, |button| button.opacity(0.5))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(move |button| button.bg(p.alias_bg_layer_1))
                })
        };
        if !self.view.trees.is_empty() && !derived.missing {
            let neighbor = |index: Option<usize>| {
                index
                    .and_then(|index| self.view.trees.get(index))
                    .map(|tree| tree.id.clone())
            };
            let step = |id: &'static str,
                        key: &'static str,
                        glyph: &'static str,
                        target: Option<String>,
                        cx: &mut gpui::Context<Self>| {
                square(id, glyph, target.is_some())
                    .child(
                        hint(id, copy::translate(&self.language, key, &[]), Side::Top).delay(500),
                    )
                    .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                        if let Some(target) = &target {
                            this.emit(TaskTreeEvent::SelectTree(target.clone()));
                        }
                        cx.notify();
                    }))
            };
            if !derived.single {
                let target = neighbor(derived.previous);
                nav = nav.child(step(
                    "timeline-previous-tree",
                    "previousTree",
                    "chevron-left-outline",
                    target,
                    cx,
                ));
            }
            let title = self
                .tree()
                .map(|tree| tree.title.clone())
                .unwrap_or_default();
            let mut label = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(
                    div()
                        .relative()
                        .max_w_full()
                        .child(
                            div()
                                .id("timeline-tree-picker")
                                .debug_selector(|| "timeline-tree-title".into())
                                .max_w_full()
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(radius::MD))
                                .cursor_pointer()
                                .hover(move |title| title.bg(p.alias_interactive_bg_hover))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(ellipsized(&title))
                                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                                    this.toggle_popup(TreePopup::Picker, event, window, cx);
                                })),
                        )
                        .when(self.popup == Some(TreePopup::Picker), |seat| {
                            seat.child(self.popup_card(TreePopup::Picker, cx))
                        }),
                );
            if !derived.single {
                label = label.child(
                    style::tabular(div())
                        .text_size(px(style::COUNTER_FONT))
                        .text_color(p.alias_label_secondary)
                        .child(format!(
                            "{} / {}",
                            derived.selected.map_or(0, |index| index + 1),
                            self.view.trees.len()
                        )),
                );
            }
            nav = nav.child(label);
            if !derived.single {
                let target = neighbor(derived.next);
                nav = nav.child(step(
                    "timeline-next-tree",
                    "nextTree",
                    "chevron-right-outline",
                    target,
                    cx,
                ));
            }
        }
        let open = self.popup == Some(TreePopup::Actions);
        nav.child(
            div()
                .absolute()
                .right_0()
                .top(px(7.0))
                .child(
                    square("timeline-tree-actions", "ellipsis-outline", true)
                        .when(open, |button| button.bg(p.alias_bg_layer_1))
                        .when(!open, |button| {
                            let label = copy::translate(&self.language, "treeActions", &[]);
                            button.child(hint("timeline-tree-actions", label, Side::Top).delay(500))
                        })
                        .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                            this.toggle_popup(TreePopup::Actions, event, window, cx);
                        })),
                )
                .when(open, |seat| {
                    seat.child(self.popup_card(TreePopup::Actions, cx))
                }),
        )
    }

    /// The square button that asks for a pause or for work to go on.
    fn playback_button(
        &self,
        tree: &Tree,
        status: TaskStatus,
        cx: &mut gpui::Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let shown = task_control_presentation(tree, None, status, &self.playback);
        if !shown.available {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let pause = shown.action == ControlAction::Pause;
        let ink = if pause {
            p.alias_state_warn_primary
        } else {
            p.alias_state_success_primary
        };
        let enabled = !self.busy && !shown.waiting;
        let label = shown.tooltip(&self.language, self.busy);
        let request = TaskRequest {
            action: if pause {
                TaskAction::Pause
            } else {
                TaskAction::Resume
            },
            tree: TaskTreeReference {
                id: tree.id.clone(),
                title: tree.title.clone(),
            },
            task: None::<TaskReference>,
        };
        Some(
            div()
                .id("timeline-plan-playback")
                .debug_selector(|| "timeline-plan-playback".into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(style::PLAYBACK_HEIGHT))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(style::color_mix_25(ink))
                .bg(style::color_mix_8(ink))
                .map(|button| {
                    if shown.waiting {
                        button.child(
                            div()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .line_height(px(13.0))
                                .text_color(p.alias_label_secondary)
                                .child("…"),
                        )
                    } else {
                        let glyph = if pause {
                            "pause-outline"
                        } else {
                            "play-outline"
                        };
                        button.child(icon(glyph).size(18.0).color(ink))
                    }
                })
                .when(shown.retry && !shown.waiting, |button| {
                    button.child(
                        div()
                            .absolute()
                            .top(px(3.0))
                            .right(px(3.0))
                            .size(px(5.0))
                            .rounded_full()
                            .bg(p.alias_state_warn_primary),
                    )
                })
                .when(!enabled, |button| button.opacity(0.5))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(move |button| button.bg(style::color_mix_15(ink)))
                        .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                            if !std::mem::replace(&mut this.busy, true) {
                                this.request_failed = false;
                                this.emit(TaskTreeEvent::Request(request.clone()));
                            }
                            cx.notify();
                        }))
                })
                .child(hint("timeline-plan-playback", label, Side::Top).max_width(360.0))
                .into_any_element(),
        )
    }

    /// The card with the plan's progress.
    fn overview(
        &self,
        tree: &Tree,
        derived: &TaskTreeDerived,
        overall: Option<&Measure>,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::Div {
        let language = &self.language;
        let status = overall.map_or(TaskStatus::Pending, |measure| measure.status);
        let progress = overall.map_or(0.0, |measure| measure.progress);
        let parts = overall.and_then(|measure| measure.parts.as_ref());
        let fill = self
            .moves
            .fill(&move_key(&tree.id, ""), Fill::new(progress, parts));
        let playback = self.playback_button(tree, status, cx);
        let theme = cx.theme();
        let p = theme.palette;
        let elapsed = format_minutes((derived.elapsed_ms / MINUTE_MS).floor() as u64, language);
        let times = div()
            .flex()
            .flex_wrap()
            .items_center()
            .child(format!(
                "{}: {elapsed}",
                copy::translate(language, "elapsed", &[])
            ))
            .when(derived.working, |line| {
                let remaining = self.format_remaining(derived.remaining_ms);
                let tip = format!(
                    "{}: {remaining}\n\n{}",
                    copy::translate(language, "estimateCalculated", &[]),
                    copy::translate(language, "estimateHint", &[]),
                );
                line.child(div().whitespace_nowrap().child(format!(
                    "\u{a0}·\u{a0}{}: {remaining}",
                    copy::translate(language, "remaining", &[])
                )))
                .child(
                    div()
                        .id("timeline-estimate-help")
                        .debug_selector(|| "timeline-estimate-help".into())
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .ml(px(4.0))
                        .size(px(style::ESTIMATE_HELP_BUTTON))
                        .rounded(px(radius::MD))
                        .hover(move |button| button.bg(p.alias_bg_layer_1))
                        .child(
                            icon("question-outline")
                                .size(14.0)
                                .color(p.alias_label_secondary),
                        )
                        .child(
                            hint("timeline-estimate-help", tip, Side::Top)
                                .max_width(320.0)
                                .live(),
                        ),
                )
            });
        div()
            .px(px(style::OVERVIEW_PADDING_X))
            .py(px(style::OVERVIEW_PADDING_Y))
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(p.alias_border_l1)
            .bg(style::mixed(
                style::status_color(theme, status.as_str()),
                p.alias_bg_base,
                0.03,
            ))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_start()
                    .gap(px(12.0))
                    .mb(px(16.0))
                    .child(
                        div()
                            .text_size(px(12.35))
                            .line_height(px(17.3))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(copy::translate(language, "progress", &[])),
                    )
                    .child(status_tag(status, language, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .children(playback)
                    .child(div().flex_1().min_w_0().child(progress_control(
                        "timeline-progress-plan".into(),
                        fill,
                        status,
                        parts,
                        style::OVERVIEW_PROGRESS_HEIGHT,
                        derived.working,
                        self.decimals,
                        language,
                        cx,
                    )))
                    .child(
                        style::tabular(div())
                            .flex()
                            .flex_none()
                            .items_baseline()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(div().text_size(px(28.0)).line_height(px(33.6)).child(
                                format_progress(shown_progress(fill, progress), self.decimals),
                            ))
                            .child(
                                div()
                                    .ml(px(1.0))
                                    .text_size(px(16.0))
                                    .text_color(p.alias_label_secondary)
                                    .child("%"),
                            ),
                    ),
            )
            .when(self.request_failed, |card| {
                card.child(
                    div()
                        .mt(px(8.0))
                        .text_size(px(11.0))
                        .text_color(p.alias_state_error_primary)
                        .child(copy::translate(language, "taskRequestFailed", &[])),
                )
            })
            .child(
                style::tabular(div())
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x(px(12.0))
                    .gap_y(px(4.0))
                    .mt(px(12.0))
                    .text_size(px(style::SMALL_FONT))
                    .text_color(p.alias_label_secondary)
                    .child(format!(
                        "{}/{} {}",
                        derived.done_leaves,
                        derived.leaves.len(),
                        copy::translate(language, "leafTasks", &[])
                    ))
                    .child(times),
            )
    }

    /// What shows instead of a plan.
    fn empty(&self, missing: bool, cx: &mut gpui::Context<Self>) -> gpui::Div {
        let language = &self.language;
        let p = cx.theme().palette;
        let action = |id: &'static str, key: &'static str, enabled: bool| {
            div()
                .id(id)
                .px(px(14.0))
                .py(px(6.0))
                .rounded(px(radius::MD))
                .border(px(0.5))
                .border_color(p.alias_border_l1)
                .text_color(p.alias_label_primary)
                .when(!enabled, |button| button.opacity(0.5))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(move |button| button.bg(p.alias_interactive_bg_hover))
                })
                .child(copy::translate(language, key, &[]))
        };
        let card = div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(px(8.0))
            .px(px(style::EMPTY_PADDING_X))
            .py(px(style::EMPTY_PADDING_Y))
            .border(px(1.5))
            .border_dashed()
            .border_color(style::mixed(
                p.alias_label_secondary,
                p.alias_border_l1,
                0.35,
            ))
            .rounded(px(radius::MD))
            .text_color(p.alias_label_secondary);
        if missing {
            return card
                .child(copy::translate(language, "treeUnavailable", &[]))
                .when(self.view.active_tree_id.is_some(), |card| {
                    card.child(
                        action("timeline-open-active", "openActiveTree", true).on_click(
                            cx.listener(|this, _event: &ClickEvent, _window, cx| {
                                this.emit(TaskTreeEvent::OpenActiveTree);
                                cx.notify();
                            }),
                        ),
                    )
                });
        }
        card.child(copy::translate(language, "emptyTasks", &[]))
            .child(
                div()
                    .text_size(px(11.0))
                    .child(copy::translate(language, "planHint", &[])),
            )
            .child(
                action("timeline-empty-import", "importTree", !self.running).on_click(cx.listener(
                    |this, _event: &ClickEvent, _window, cx| {
                        if !this.running {
                            this.emit(TaskTreeEvent::Import);
                        }
                        cx.notify();
                    },
                )),
            )
    }
}

impl Render for TaskTreeView {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let view = self.view.clone();
        let tree = selected_tree(&view, &self.state);
        let measures = tree.map(|tree| measure_all(&tree.tasks, self.segmented));
        let overall = measures.as_ref().and_then(|measures| measures.get(&None));
        let derived =
            derive_with_progress(&view, &self.state, tree, self.now, self.running, overall);
        let p = cx.theme().palette;
        let root = div()
            .flex()
            .flex_col()
            .w_full()
            .text_size(px(style::CONTENT_FONT_SIZE))
            .text_color(p.alias_label_primary)
            .child(self.navigation(&derived, cx))
            .when_some(self.message.clone(), |root, message| {
                let ink = p.alias_state_error_primary;
                root.child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .mb(px(8.0))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(style::color_mix_25(ink))
                        .bg(style::faded(ink, 0.05))
                        .text_color(ink)
                        .child(message),
                )
            });
        let (Some(tree), Some(measures)) = (tree, measures.as_ref()) else {
            return root.child(self.empty(derived.missing, cx));
        };
        #[cfg(feature = "test-support")]
        super::measurement::count(|counts| counts.task_inputs += tree.tasks.len());
        let rows = Rc::new(rows_with_progress(tree, &self.state, measures));
        let whole = overall.map_or(Fill::default(), |measure| {
            Fill::new(measure.progress, measure.parts.as_ref())
        });
        let targets = rows.iter().map(|row| {
            let fill = Fill::new(row.progress, row.measure.parts.as_ref());
            (move_key(&tree.id, &row.task_id), fill, row.expanded)
        });
        let plan = (move_key(&tree.id, ""), whole, false);
        if self.moves.follow(targets.chain([plan])) {
            window.request_frame_here();
        }
        let overview = self.overview(tree, &derived, overall, cx);
        let draw = Rows {
            tree_id: &tree.id,
            decimals: self.decimals,
            language: &self.language.clone(),
            moves: &self.moves,
            rows: &rows,
            working: derived.working,
            compact: self.compact,
        };
        let list = task_group(&mut rows.iter().enumerate().peekable(), 0, draw, cx);
        root.child(self.width_watch(cx))
            .child(overview)
            .child(list.mt(px(8.0)).pb(px(4.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u053b::records::{Task, TaskMode};

    fn task(id: &str, parent: Option<&str>, status: TaskStatus) -> Task {
        Task {
            id: id.into(),
            parent: parent.map(str::to_owned),
            title: id.into(),
            description: String::new(),
            status,
            done: [0.0, 1.0],
            time_share: 1.0,
            remaining: None,
            mode: TaskMode::Serial,
            note: String::new(),
            details: String::new(),
            priority: None,
            created_at: 0.0,
            updated_at: 0.0,
            history: vec![],
        }
    }

    #[test]
    fn collapsed_parent_hides_descendants() {
        let tree = Tree {
            id: "tree".into(),
            title: "tree".into(),
            description: String::new(),
            tasks: vec![
                task("a", None, TaskStatus::Active),
                task("b", Some("a"), TaskStatus::Pending),
            ],
            created_at: 0.0,
            last_task_update: None,
        };
        let mut state = ViewState::default();
        assert_eq!(task_rows(&tree, &state, false).len(), 2);
        state.toggle("tree", "a");
        let rows = task_rows(&tree, &state, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].task_id, "a");
        assert!(!rows[0].expanded);
    }

    #[test]
    fn minutes_match_oracle_thresholds() {
        assert_eq!(format_minutes(0, "en"), "<1m");
        assert_eq!(format_minutes(59, "en"), "59m");
        assert_eq!(format_minutes(61, "en"), "1h 1m");
    }
}
