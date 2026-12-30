//! Native GPUI adapter for the trajectory ledger and record inspector.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::Hasher;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use dsh_client_ui_primitives::units::u133a::{
    JsonTreeLabels, JsonTreeOptions, JsonTreeView, StringWrapping,
};
use dsh_client_ui_primitives::units::u133c::{
    MarkdownCodeLabels, MarkdownDelegate, MarkdownLabels, MarkdownRenderContext, parse_markdown,
    render_document,
};
use dsh_ui_prelude::gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, CursorStyle, Div, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, Global, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Render, Rgba, ScrollHandle, SharedString, Styled, Subscription,
    Window, canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px,
};
use dsh_ui_prelude::serde_json::{self, Value as JsonValue};
use dsh_ui_prelude::{
    ActiveTheme, FocusRing,
    components::{self, hairline},
    icon,
};

use crate::units::u132a::{
    CollapsedSummaryKind, TrajectoryCellKind, TrajectoryCellProps, TrajectoryLocale,
    TrajectorySourceBlock, TrajectoryTurnModel, Translator, VirtualizableTrajectoryRecord,
    code_program, format_elapsed_seconds, group_trajectory_virtual_rows, trajectory_record_id,
    trajectory_virtual_record_key,
};

use super::vector::{VectorShape, paint_vector_shapes};

use super::model::{
    self, BOTTOM_FOLLOW_THRESHOLD_PX, DETAILS_RESIZE_STEP, DetailTab, DetailTabItem,
    HISTORY_LOAD_ROW_HEIGHT_PX, OLDER_LOAD_THRESHOLD_PX, ParentRecords, REQUEST_TABS, RecordState,
    TableRecord, TrajectoryRequestNumber, TrajectoryUsage, VIRTUAL_INITIAL_VIEWPORT_HEIGHT_PX,
    VIRTUAL_OVERSCAN_ROWS, VIRTUALIZATION_THRESHOLD, assistant_tool_calls, clamp_details_width,
    default_tool_request_width, detail_tabs, flatten_records, format_duration_ms, generation_time,
    index_request_boundaries, index_request_boundary_runs, index_request_numbers, input_total,
    is_markdown_record, is_tool_call_only, markdown_source, message_source_label, parent_records,
    parse_json_container, parse_tool_schema, project_records, prompt_diff_lines,
    record_attachments, record_presentation, request_error_message, request_identity, request_key,
    section_label, state_of, status_label, throughput, total_time, ttft, usage_from_assistant,
};

/// Markdown renderer the host supplies in place of the shared document
/// renderer, for text at the inspector's 13px size.
pub struct TrajectoryMarkdown(pub std::rc::Rc<dyn Fn(&str, TrajectoryText, &App) -> AnyElement>);

/// Where the inspector shows a Markdown text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrajectoryText {
    /// In its own tab.
    Full,
    /// In a section of the Summary tab, with tighter paragraphs.
    Preview,
    /// The thinking quoted above an assistant's reply.
    Thinking,
}

impl Global for TrajectoryMarkdown {}

/// External one-shot selection/focus request. A new generation repeats the
/// request for the same record, replacing the oracle's object-identity check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordTarget {
    pub generation: u64,
    pub index: u32,
}

/// What a host asks the inspector to open.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InspectTarget {
    /// The record of one tool call, by its call id.
    Call(String),
    /// One model request of the conversation.
    Request { turn: u64, step: u64 },
}

impl From<&str> for InspectTarget {
    fn from(call_id: &str) -> Self {
        Self::Call(call_id.to_owned())
    }
}

/// Host-owned immutable inputs of the ledger. This is the native equivalent
/// of `TrajectoryTableProps`; user gestures travel back through
/// [`TrajectoryTableEvent`] instead of captured React callbacks.
#[derive(Clone, Debug, Default)]
pub struct TrajectoryTableSnapshot {
    pub turns: Vec<TrajectoryTurnModel>,
    pub request_numbers: Vec<TrajectoryRequestNumber>,
    pub streaming_cells: Vec<TrajectoryCellProps>,
    pub timeline_focus_indexes: Option<BTreeSet<u32>>,
    pub search_match_indexes: Option<BTreeSet<u32>>,
    pub record_selection: Option<RecordTarget>,
    pub record_focus: Option<RecordTarget>,
    pub history_loading: bool,
    pub older_history_loading: bool,
    pub history_start_seq: Option<u64>,
    pub has_older_records: bool,
    pub collapsed_turns: BTreeSet<u32>,
    pub collapsed_assistants: BTreeSet<String>,
    pub collapsed_tools: BTreeSet<String>,
    pub inspect_target: Option<InspectTarget>,
    /// Facade for `watchToolResult`: the host publishes the currently watched
    /// raw values by result seq. Unlike a callback, this keeps the native view
    /// declarative and lets a session projection own subscription lifetime.
    pub live_results: BTreeMap<u64, JsonValue>,
    /// Space kept free at the end of both scrollers for a floating composer.
    pub bottom_clearance: f32,
    /// Default wrapping preference owned by the host's string-wrapping store.
    pub string_wrapping_default: bool,
}

/// User-visible actions emitted by the native table. The host performs the
/// state mutation or async history load and returns a new snapshot.
#[derive(Clone, Debug, PartialEq)]
pub enum TrajectoryTableEvent {
    SelectedIndexChanged(Option<u32>),
    RecordSelect(u32),
    LoadOlder,
    ClearSelection,
    ToggleTurn(u32),
    ToggleAssistant(String),
    ToggleTool(String),
    InspectApplied,
    StringWrappingDefaultChanged(bool),
}

#[derive(Clone, Copy, Debug)]
struct DetailsResizeDrag {
    start_x: f32,
    start_width: f32,
    split_width: f32,
    start_tool_request_offset: f32,
}

/// Native turn-aware trajectory ledger. Platform-neutral derivation lives in
/// `model.rs`; this entity owns interaction state, scrolling, and GPUI paint.
pub struct TrajectoryTable {
    quiet: bool,
    focus_handle: FocusHandle,
    translator: Translator,
    snapshot: TrajectoryTableSnapshot,
    selected_record_id: Option<String>,
    selected_request: Option<String>,
    active_tab: DetailTab,
    hovered_tab: Option<DetailTab>,
    tab_history: Vec<DetailTab>,
    code_wrapping_on_open: bool,
    thinking_disclosure: Option<(String, bool)>,
    details_width: Option<f32>,
    tool_request_offset: Option<f32>,
    details_drag: Option<DetailsResizeDrag>,
    table_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    /// Scroll positions of the Summary tab's sections, by label.
    section_scrolls: BTreeMap<&'static str, ScrollHandle>,
    /// Content and visible heights of those sections, as last laid out.
    section_heights: BTreeMap<&'static str, (f32, f32)>,
    /// Width of the ledger and the inspector together, as last laid out.
    split_width: f32,
    follows_tail: bool,
    scroll_initialized: bool,
    pending_scroll_record_id: Option<String>,
    applied_record_selection: Option<u64>,
    applied_record_focus: Option<u64>,
    applied_inspect: Option<InspectTarget>,
    older_requested: bool,
    copy_notice: Option<(&'static str, String)>,
    copy_generation: u64,
    program_input_state: Option<(String, bool, bool)>,
    expanded_catalog_tools: BTreeSet<String>,
    json_trees: BTreeMap<String, JsonTreeCacheEntry>,
    json_tree_lru: VecDeque<String>,
    string_wrapping_default: Arc<AtomicBool>,
    string_wrapping_snapshot: bool,
}

/// Where an inspector shows a JSON tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JsonSlot {
    /// The whole body of a tab.
    Tab,
    /// The end of a section of the summary.
    Preview,
    /// One of several parts.
    Block,
}

impl JsonSlot {
    fn of(preview: bool) -> Self {
        if preview { Self::Preview } else { Self::Tab }
    }
}

struct JsonTreeCacheEntry {
    fingerprint: u64,
    entity: Entity<JsonTreeView>,
    _subscription: Subscription,
}

const JSON_TREE_CACHE_LIMIT: usize = 24;

impl EventEmitter<TrajectoryTableEvent> for TrajectoryTable {}
impl Focusable for TrajectoryTable {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TrajectoryTable {
    pub fn new(locale: TrajectoryLocale, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            translator: Translator::new(locale),
            snapshot: TrajectoryTableSnapshot::default(),
            selected_record_id: None,
            selected_request: None,
            active_tab: DetailTab::Overview,
            hovered_tab: None,
            tab_history: vec![DetailTab::Overview],
            code_wrapping_on_open: false,
            thinking_disclosure: None,
            details_width: None,
            tool_request_offset: None,
            details_drag: None,
            table_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            section_scrolls: BTreeMap::new(),
            section_heights: BTreeMap::new(),
            split_width: 0.0,
            follows_tail: true,
            scroll_initialized: false,
            pending_scroll_record_id: None,
            applied_record_selection: None,
            applied_record_focus: None,
            applied_inspect: None,
            older_requested: false,
            quiet: false,
            copy_notice: None,
            copy_generation: 0,
            program_input_state: None,
            expanded_catalog_tools: BTreeSet::new(),
            json_trees: BTreeMap::new(),
            json_tree_lru: VecDeque::new(),
            string_wrapping_default: Arc::new(AtomicBool::new(false)),
            string_wrapping_snapshot: false,
        }
    }

    pub fn translator(&self) -> Translator {
        self.translator
    }

    pub fn snapshot(&self) -> &TrajectoryTableSnapshot {
        &self.snapshot
    }

    pub fn selected_index(&self) -> Option<u32> {
        let id = self.selected_record_id.as_deref()?;
        flatten_records(&self.snapshot.turns)
            .into_iter()
            .find(|record| trajectory_record_id(&record.cell) == id)
            .map(|record| record.cell.index)
    }

    /// Leave out the loading row.
    pub fn set_quiet(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.quiet, quiet) != quiet {
            cx.notify();
        }
    }

    /// Leave room at the ledger's end for what floats over it.
    pub fn set_bottom_clearance(&mut self, clearance: f32, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.snapshot.bottom_clearance, clearance) != clearance {
            cx.notify();
        }
    }

    /// Replace host-owned inputs. External selection/focus/inspect requests
    /// are consumed exactly once per generation or call id.
    pub fn update_snapshot(&mut self, snapshot: TrajectoryTableSnapshot, cx: &mut Context<Self>) {
        if snapshot.string_wrapping_default != self.string_wrapping_snapshot {
            self.string_wrapping_snapshot = snapshot.string_wrapping_default;
            self.string_wrapping_default
                .store(snapshot.string_wrapping_default, Ordering::Relaxed);
        }
        if snapshot.history_start_seq != self.snapshot.history_start_seq {
            self.older_requested = false;
        }
        if !snapshot.older_history_loading
            && snapshot.history_start_seq == self.snapshot.history_start_seq
        {
            // A failed or rejected load re-arms the gesture threshold.
            self.older_requested = false;
        }
        let previous_first_record = flatten_records(&self.snapshot.turns)
            .first()
            .map(|record| trajectory_record_id(&record.cell));
        self.snapshot = snapshot;
        if let Some(previous_first) = previous_first_record {
            let records = flatten_records(&self.snapshot.turns);
            if records
                .first()
                .is_some_and(|record| trajectory_record_id(&record.cell) != previous_first)
            {
                if let Some(anchor_position) = records
                    .iter()
                    .position(|record| trajectory_record_id(&record.cell) == previous_first)
                {
                    let prepended = records[..anchor_position]
                        .iter()
                        .map(TableRecord::virtualizable)
                        .collect::<Vec<_>>();
                    let added_height: f32 = group_trajectory_virtual_rows(prepended)
                        .iter()
                        .map(|row| row.height as f32)
                        .sum();
                    if added_height > 0.0 {
                        let top = -f32::from(self.table_scroll.offset().y) + added_height;
                        self.table_scroll
                            .set_offset(point(self.table_scroll.offset().x, px(-top)));
                        self.follows_tail = false;
                    }
                }
            }
        }
        if let Some(selection) = self.snapshot.record_selection {
            if self.applied_record_selection != Some(selection.generation) {
                self.applied_record_selection = Some(selection.generation);
                self.select_record(selection.index, true, cx);
                self.pending_scroll_record_id = self
                    .find_record(selection.index)
                    .map(|record| trajectory_record_id(&record.cell));
            }
        }
        if let Some(focus) = self.snapshot.record_focus {
            if self.applied_record_focus != Some(focus.generation) {
                self.applied_record_focus = Some(focus.generation);
                self.pending_scroll_record_id = self
                    .find_record(focus.index)
                    .map(|record| trajectory_record_id(&record.cell));
            }
        }
        if let Some(target) = self.snapshot.inspect_target.clone() {
            if self.applied_inspect.as_ref() != Some(&target) && self.open_target(&target, cx) {
                self.applied_inspect = Some(target);
                cx.emit(TrajectoryTableEvent::InspectApplied);
            }
        } else {
            self.applied_inspect = None;
        }
        self.apply_pending_scroll();
        cx.notify();
    }

    fn t(&self, key: &str) -> String {
        self.translator.text(key)
    }

    fn tp(&self, key: &str, params: &[(&str, &str)]) -> String {
        self.translator.t(key, params)
    }

    fn request_label(&self, key: &str, number: u32) -> String {
        request_label(self.translator, key, number, self.snapshot.has_older_records)
    }

    fn all_records(&self) -> Vec<TableRecord> {
        flatten_records(&self.snapshot.turns)
    }

    fn find_record(&self, index: u32) -> Option<TableRecord> {
        self.all_records()
            .into_iter()
            .find(|record| record.cell.index == index)
    }

    fn streaming_map(&self) -> BTreeMap<u32, TrajectoryCellProps> {
        self.snapshot
            .streaming_cells
            .iter()
            .cloned()
            .map(|cell| (cell.index, cell))
            .collect()
    }

    fn current_record(
        &self,
        record: &TableRecord,
        streaming: &BTreeMap<u32, TrajectoryCellProps>,
    ) -> TableRecord {
        let mut record = record.clone();
        if let Some(cell) = streaming.get(&record.cell.index) {
            record.cell = cell.clone();
        }
        record
    }

    fn request_groups(&self) -> BTreeSet<String> {
        self.snapshot
            .request_numbers
            .iter()
            .map(|request| request_key(request.turn, &request.group))
            .collect()
    }

    fn projected_records(&self) -> Vec<TableRecord> {
        project_records(
            &self.all_records(),
            self.snapshot.search_match_indexes.as_ref(),
            &self.snapshot.collapsed_turns,
            &self.snapshot.collapsed_assistants,
            &self.snapshot.collapsed_tools,
            &self.request_groups(),
            self.translator,
        )
    }

    fn selected_template(&self) -> Option<TableRecord> {
        let id = self.selected_record_id.as_deref()?;
        self.all_records()
            .into_iter()
            .find(|record| trajectory_record_id(&record.cell) == id)
    }

    fn selected_record(&self) -> Option<TableRecord> {
        let streaming = self.streaming_map();
        self.selected_template()
            .map(|record| self.current_record(&record, &streaming))
    }

    fn selected_request_info(&self) -> Option<TrajectoryRequestNumber> {
        let identity = self.selected_request.as_deref()?;
        self.snapshot
            .request_numbers
            .iter()
            .find(|request| request_identity(request) == identity)
            .cloned()
    }

    fn emit_selected_index(&self, cx: &mut Context<Self>) {
        cx.emit(TrajectoryTableEvent::SelectedIndexChanged(
            self.selected_index(),
        ));
    }

    fn activate_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        self.code_wrapping_on_open = self.string_wrapping_default.load(Ordering::Relaxed);
        self.program_input_state = None;
        self.tab_history.retain(|candidate| *candidate != tab);
        self.tab_history.push(tab);
        self.active_tab = tab;
        cx.notify();
    }

    fn clear_inspector_selection(&mut self, cx: &mut Context<Self>) {
        let had = self.selected_record_id.is_some() || self.selected_request.is_some();
        self.selected_record_id = None;
        self.selected_request = None;
        if had {
            cx.emit(TrajectoryTableEvent::SelectedIndexChanged(None));
        }
        cx.notify();
    }

    fn clear_all_selections(&mut self, cx: &mut Context<Self>) {
        self.clear_inspector_selection(cx);
        cx.emit(TrajectoryTableEvent::ClearSelection);
    }

    fn select_record(&mut self, index: u32, report_user_selection: bool, cx: &mut Context<Self>) {
        self.code_wrapping_on_open = self.string_wrapping_default.load(Ordering::Relaxed);
        self.program_input_state = None;
        let record = self.find_record(index);
        if report_user_selection {
            cx.emit(TrajectoryTableEvent::RecordSelect(index));
        }
        self.selected_request = None;
        self.selected_record_id = record
            .as_ref()
            .map(|record| trajectory_record_id(&record.cell));
        if let Some(record) = record {
            let tabs = detail_tabs(&record);
            let available: BTreeSet<DetailTab> = tabs.iter().map(|tab| tab.id).collect();
            let recent = self
                .tab_history
                .iter()
                .rev()
                .copied()
                .find(|tab| available.contains(tab));
            self.active_tab = recent
                .or_else(|| tabs.first().map(|tab| tab.id))
                .unwrap_or(DetailTab::Overview);
        }
        self.emit_selected_index(cx);
        cx.notify();
    }

    /// Select what an inspect request names; false while it is not loaded yet.
    fn open_target(&mut self, target: &InspectTarget, cx: &mut Context<Self>) -> bool {
        let records = flatten_records(&self.snapshot.turns);
        match target {
            InspectTarget::Call(call_id) => {
                let Some(target) = records
                    .into_iter()
                    .find(|record| record.cell.call_id.as_deref() == Some(call_id.as_str()))
                else {
                    return false;
                };
                self.open_record_summary(&target, cx);
                self.pending_scroll_record_id = Some(trajectory_record_id(&target.cell));
            }
            InspectTarget::Request { turn, step } => {
                let Some(request) = self.snapshot.request_numbers.iter().find(|request| {
                    request.purpose == super::model::RequestPurpose::Assistant
                        && request.turn.map(u64::from) == Some(*turn)
                        && u64::from(request.step) == *step
                }) else {
                    return false;
                };
                let (identity, turn, seq) = (request_identity(request), request.turn, request.seq);
                if let Some(turn) = turn
                    && self.snapshot.collapsed_turns.contains(&turn)
                {
                    cx.emit(TrajectoryTableEvent::ToggleTurn(turn));
                }
                self.select_request(identity, DetailTab::Overview, cx);
                self.pending_scroll_record_id = records
                    .iter()
                    .filter(|record| record.turn == turn)
                    .find(|record| seq.is_none() || record.cell.source_seq >= seq)
                    .map(|record| trajectory_record_id(&record.cell));
            }
        }
        true
    }

    fn select_request(&mut self, identity: String, tab: DetailTab, cx: &mut Context<Self>) {
        self.selected_record_id = None;
        self.selected_request = Some(identity);
        self.activate_tab(tab, cx);
        cx.emit(TrajectoryTableEvent::SelectedIndexChanged(None));
    }

    fn open_record_summary(&mut self, target: &TableRecord, cx: &mut Context<Self>) {
        if let Some(turn) = target.turn {
            if self.snapshot.collapsed_turns.contains(&turn) {
                cx.emit(TrajectoryTableEvent::ToggleTurn(turn));
            }
        }
        let all = self.all_records();
        let target_at = all
            .iter()
            .position(|record| record.cell.index == target.cell.index)
            .unwrap_or(0);
        if target.cell.kind == TrajectoryCellKind::Subtool {
            for candidate in all[..target_at].iter().rev() {
                if candidate.cell.kind == TrajectoryCellKind::Subtool {
                    continue;
                }
                if candidate.cell.kind == TrajectoryCellKind::Tool {
                    let id = trajectory_record_id(&candidate.cell);
                    if self.snapshot.collapsed_tools.contains(&id) {
                        cx.emit(TrajectoryTableEvent::ToggleTool(id));
                    }
                }
                break;
            }
        }
        if matches!(
            target.cell.kind,
            TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool
        ) {
            for candidate in all[..target_at].iter().rev() {
                if candidate.turn != target.turn {
                    break;
                }
                if candidate.cell.kind != TrajectoryCellKind::Message {
                    continue;
                }
                let id = trajectory_record_id(&candidate.cell);
                if self.snapshot.collapsed_assistants.contains(&id) {
                    cx.emit(TrajectoryTableEvent::ToggleAssistant(id));
                }
                break;
            }
        }
        self.selected_request = None;
        self.selected_record_id = Some(trajectory_record_id(&target.cell));
        self.activate_tab(DetailTab::Overview, cx);
        self.emit_selected_index(cx);
    }

    fn open_call_summary(&mut self, call_id: &str, cx: &mut Context<Self>) {
        if let Some(target) = self
            .all_records()
            .into_iter()
            .find(|record| record.cell.call_id.as_deref() == Some(call_id))
        {
            self.open_record_summary(&target, cx);
        }
    }

    fn expand_summary(
        &mut self,
        record: &TableRecord,
        kind: CollapsedSummaryKind,
        cx: &mut Context<Self>,
    ) {
        match kind {
            CollapsedSummaryKind::Turn => {
                if let Some(turn) = record.turn {
                    cx.emit(TrajectoryTableEvent::ToggleTurn(turn));
                }
            }
            CollapsedSummaryKind::Tool => cx.emit(TrajectoryTableEvent::ToggleTool(
                trajectory_record_id(&record.cell),
            )),
            CollapsedSummaryKind::Assistant => cx.emit(TrajectoryTableEvent::ToggleAssistant(
                trajectory_record_id(&record.cell),
            )),
        }
    }

    fn apply_pending_scroll(&mut self) {
        let Some(id) = self.pending_scroll_record_id.clone() else {
            return;
        };
        let records = self.projected_records();
        let Some(_position) = records.iter().position(|record| {
            trajectory_record_id(&record.cell) == id && record.collapsed_summary.is_none()
        }) else {
            return;
        };
        let virtualizable: Vec<_> = records.iter().map(TableRecord::virtualizable).collect();
        let rows = group_trajectory_virtual_rows(virtualizable);
        let mut y = if self.snapshot.has_older_records {
            HISTORY_LOAD_ROW_HEIGHT_PX
        } else {
            0.0
        };
        let mut found = false;
        'rows: for row in &rows {
            for entry in &row.entries {
                if trajectory_record_id(&entry.record.cell) == id
                    && entry.record.collapsed_summary_kind.is_none()
                {
                    found = true;
                    break 'rows;
                }
            }
            y += row.height as f32;
        }
        if !found {
            return;
        }
        let viewport = self.table_scroll.bounds().size.height;
        let viewport = if viewport > px(1.0) {
            f32::from(viewport)
        } else {
            VIRTUAL_INITIAL_VIEWPORT_HEIGHT_PX
        };
        let target = (y + 15.0 - viewport * 0.5).max(0.0);
        self.table_scroll.set_offset(point(px(0.0), px(-target)));
        self.follows_tail = false;
        self.pending_scroll_record_id = None;
    }

    fn toggle_from_double_click(&mut self, record: &TableRecord, cx: &mut Context<Self>) -> bool {
        if record.collapsed_summary.is_some() || record.cell.request_only {
            return false;
        }
        if let Some(turn) = record.turn {
            if self.snapshot.collapsed_turns.contains(&turn) {
                cx.emit(TrajectoryTableEvent::ToggleTurn(turn));
                return true;
            }
        }
        let all = self.all_records();
        if record.cell.kind == TrajectoryCellKind::Message
            && !assistant_tool_calls(&all, record.cell.index).is_empty()
        {
            cx.emit(TrajectoryTableEvent::ToggleAssistant(trajectory_record_id(
                &record.cell,
            )));
            return true;
        }
        if !record.turn_start {
            return false;
        }
        let Some(turn) = record.turn else {
            return false;
        };
        let content_count = all
            .iter()
            .filter(|candidate| {
                candidate.turn == Some(turn)
                    && !candidate.cell.request_only
                    && candidate.cell.kind != TrajectoryCellKind::System
            })
            .count();
        if content_count <= 1 {
            return false;
        }
        cx.emit(TrajectoryTableEvent::ToggleTurn(turn));
        true
    }

    fn copy_text(&mut self, key: &'static str, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copy_notice = Some((key, String::new()));
        self.copy_generation = self.copy_generation.wrapping_add(1);
        let generation = self.copy_generation;
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1_500))
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.copy_generation == generation {
                    this.copy_notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn copy_button(
        &mut self,
        key: &'static str,
        text: String,
        label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let _ = label;
        let copied = self
            .copy_notice
            .as_ref()
            .is_some_and(|(owner, _)| *owner == key);
        div()
            .id(SharedString::from(format!("trajectory-copy-{key}")))
            .flex_none()
            .size(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
            .text_color(if copied {
                cx.theme().palette.alias_state_success_primary
            } else {
                cx.theme().palette.alias_label_tertiary
            })
            .cursor_pointer()
            .hover(|button| button.bg(cx.theme().palette.alias_interactive_bg_hover))
            .child(
                icon(if copied {
                    "check-outline"
                } else {
                    "copy-outline"
                })
                .size(12.0),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.copy_text(key, text.clone(), cx);
                cx.stop_propagation();
            }))
            .into_any_element()
    }

    fn touch_json_tree(&mut self, key: &str) {
        self.json_tree_lru.retain(|candidate| candidate != key);
        self.json_tree_lru.push_back(key.to_string());
        while self.json_tree_lru.len() > JSON_TREE_CACHE_LIMIT {
            if let Some(oldest) = self.json_tree_lru.pop_front() {
                self.json_trees.remove(&oldest);
            }
        }
    }

    /// Render the exact interactive JSON inspector used by the oracle. Tree
    /// entities are retained by stable inspector slot (not by payload bytes)
    /// so expansion state survives unrelated ledger repaints, while the LRU
    /// bound prevents long streaming sessions from accumulating inspectors.
    fn json_tree_element(
        &mut self,
        key: impl Into<String>,
        value: &JsonValue,
        label: String,
        collapsed_string_lines: usize,
        slot: JsonSlot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = key.into();
        let fingerprint = json_fingerprint(value);
        if let Some(entry) = self.json_trees.get(&key) {
            let entity = entry.entity.clone();
            if entry.fingerprint != fingerprint {
                let value = value.clone();
                entity.update(cx, |tree, _| tree.set_data(value));
                if let Some(entry) = self.json_trees.get_mut(&key) {
                    entry.fingerprint = fingerprint;
                }
            }
            self.touch_json_tree(&key);
            let tree = entity.into_any_element();
            return div()
                .min_w_0()
                .when(slot == JsonSlot::Tab, |element| element.min_h_full())
                .child(tree)
                .into_any_element();
        }

        let translator = self.translator;
        let labels = JsonTreeLabels {
            copy_value: translator.text("copy.value"),
            copy_json: translator.text("copy.json"),
            copy_path: translator.text("copy.path"),
            copy_pretty_json: translator.text("copy.prettyJson"),
            copy_compact_json: translator.text("copy.compactJson"),
            copied: translator.text("copied"),
            copy_failed: translator.text("copy.failed"),
            collapse_node: translator.text("collapse"),
            expand_node: translator.text("expand"),
            copy_button_title: Arc::new(move |action| {
                translator.t("copy.optionsHint", &[("action", action)])
            }),
        };
        let wrapping_default = self.string_wrapping_default.clone();
        let wrapping_setter = self.string_wrapping_default.clone();
        let mut options = JsonTreeOptions::new(value.clone(), label, labels);
        options.collapsed_string_lines = collapsed_string_lines;
        options.preview = slot == JsonSlot::Preview;
        options.string_wrapping = Some(StringWrapping {
            label: translator.text("record.wrapLines"),
            get_default: Arc::new(move || wrapping_default.load(Ordering::Relaxed)),
            set_default: Arc::new(move |value| {
                wrapping_setter.store(value, Ordering::Relaxed);
            }),
        });
        let entity = cx.new(|cx| JsonTreeView::new(options, cx));
        let subscription = cx.observe(&entity, |this, _, cx| {
            let value = this.string_wrapping_default.load(Ordering::Relaxed);
            if value != this.string_wrapping_snapshot {
                this.string_wrapping_snapshot = value;
                cx.emit(TrajectoryTableEvent::StringWrappingDefaultChanged(value));
                cx.notify();
            }
        });
        self.json_trees.insert(
            key.clone(),
            JsonTreeCacheEntry {
                fingerprint,
                entity: entity.clone(),
                _subscription: subscription,
            },
        );
        self.touch_json_tree(&key);
        let tree = entity.into_any_element();
        div()
            .min_w_0()
            .when(slot == JsonSlot::Tab, |element| element.min_h_full())
            .child(tree)
            .into_any_element()
    }

    fn apply_scroll_tail_state(&mut self, cx: &mut Context<Self>) {
        let position_top = -f32::from(self.table_scroll.offset().y);
        let bottom = f32::from(self.table_scroll.max_offset().height);
        self.follows_tail = bottom - position_top <= BOTTOM_FOLLOW_THRESHOLD_PX;
        if self.snapshot.has_older_records
            && position_top <= OLDER_LOAD_THRESHOLD_PX
            && !self.snapshot.older_history_loading
            && !self.older_requested
        {
            self.older_requested = true;
            cx.emit(TrajectoryTableEvent::LoadOlder);
        }
    }
}

fn request_label(t: Translator, key: &str, number: u32, earlier: bool) -> String {
    let ordinal = if earlier { "…".to_owned() } else { number.to_string() };
    t.t(key, &[("request", &ordinal)])
}

#[cfg(test)]
#[test]
fn request_labels_dont_invent_numbers_for_clipped_history() {
    let t = Translator::new(TrajectoryLocale::En);
    assert_eq!(request_label(t, "request.label", 3, true), "Request #…");
    assert_eq!(request_label(t, "request.label", 3, false), "Request #3");
}

fn key_color(kind: TrajectoryCellKind, cx: &App) -> Hsla {
    let p = cx.theme().palette;
    match kind {
        TrajectoryCellKind::System => p.alias_label_tertiary.into(),
        TrajectoryCellKind::User => p.alias_state_business_primary.into(),
        TrajectoryCellKind::Context => p.alias_state_success_primary.into(),
        TrajectoryCellKind::Compacted => p.alias_label_caption.into(),
        TrajectoryCellKind::Message => p.alias_chart_messages.into(),
        TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool => p.alias_state_warn_primary.into(),
    }
}

/// `@container trajectory-table (max-width: 620px)`: tags collapse to icons.
const NARROW_TABLE_WIDTH: f32 = 620.0;

/// `.kindTag` foreground and background per kind (`TrajectoryTable.module.css`).
fn kind_tag_colors(kind: TrajectoryCellKind, cx: &App) -> (Hsla, Hsla) {
    use crate::units::u140b::style::srgb_mix;
    let p = cx.theme().palette;
    let (fg, bg) = match kind {
        TrajectoryCellKind::System | TrajectoryCellKind::Compacted => {
            (p.alias_label_secondary, p.alias_bg_module_platform)
        }
        TrajectoryCellKind::User => (
            p.alias_state_business_primary,
            p.alias_state_business_tertiary,
        ),
        TrajectoryCellKind::Context => (
            srgb_mix(p.alias_state_success_primary, p.alias_label_secondary, 0.68),
            p.alias_state_success_tertiary,
        ),
        TrajectoryCellKind::Message => {
            let brand = p.alias_brand_primary_new_colorprimary_new_color;
            let mixed = srgb_mix(brand, p.alias_state_error_secondary, 0.55);
            (
                srgb_mix(brand, p.alias_state_error_secondary, 0.60),
                srgb_mix(mixed, p.alias_bg_layer_1, 0.15),
            )
        }
        TrajectoryCellKind::Tool => (p.alias_state_warn_label, p.alias_state_warn_tertiary),
        TrajectoryCellKind::Subtool => (
            srgb_mix(p.alias_state_warn_label, p.alias_label_tertiary, 0.62),
            srgb_mix(p.alias_state_warn_tertiary, p.alias_bg_layer_1, 0.58),
        ),
    };
    (fg.into(), bg.into())
}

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

fn vector_icon(
    width: f32,
    height: f32,
    view_box: (f32, f32),
    shapes: Vec<VectorShape>,
) -> AnyElement {
    dsh_ui_prelude::gpui::canvas(
        move |_, _, _| shapes.clone(),
        move |bounds, shapes, window, _| {
            paint_vector_shapes(bounds, view_box, &shapes, window);
        },
    )
    .w(px(width))
    .h(px(height))
    .flex_none()
    .into_any_element()
}

fn vector_stroke(data: &'static str, width: f32, color: Hsla) -> VectorShape {
    VectorShape {
        data,
        fill: None,
        stroke: Some((width, color)),
    }
}

fn vector_fill(data: &'static str, color: Hsla) -> VectorShape {
    VectorShape {
        data,
        fill: Some(color),
        stroke: None,
    }
}

/// The bespoke wrench inline SVG used for tool and subtool rows in the oracle.
fn tool_wrench_icon(color: Hsla) -> AnyElement {
    vector_icon(
        13.0,
        13.0,
        (16.0, 16.0),
        vec![vector_stroke(
            "M14 3.3a3.8 3.8 0 0 1-4.8 4.8l-5.1 5.1a1.6 1.6 0 1 1-2.3-2.3l5.1-5.1A3.8 3.8 0 0 1 11.7 1l-2.3 2.3 2.3 2.3L14 3.3Z",
            1.5,
            color,
        )],
    )
}

/// The bespoke information mark used for context rows in the oracle.
fn information_icon(color: Hsla) -> AnyElement {
    vector_icon(
        14.0,
        14.0,
        (16.0, 16.0),
        vec![
            vector_stroke(
                "M14.7 8A6.7 6.7 0 1 1 1.3 8A6.7 6.7 0 1 1 14.7 8",
                1.4,
                color,
            ),
            vector_fill(
                "M8.85 5.5A0.85 0.85 0 1 1 7.15 5.5A0.85 0.85 0 1 1 8.85 5.5",
                color,
            ),
            vector_stroke("M8 7.75v3.4", 1.8, color),
        ],
    )
}

/// The four inward arrows used for compaction rows in the oracle.
fn compacted_icon(color: Hsla) -> AnyElement {
    vector_icon(
        13.0,
        13.0,
        (16.0, 16.0),
        vec![vector_stroke(
            "m2.5 2.5 3.75 3.75M3 6.25h3.25V3m7.5-0.5-3.75 3.75M13 6.25H9.75V3m-7.25 10.5 3.75-3.75M3 9.75h3.25V13m7.5 0.5-3.75-3.75M13 9.75H9.75V13",
            1.5,
            color,
        )],
    )
}

/// The larger wrench used inside the system-prompt tool catalog.
fn tool_catalog_glyph(color: Hsla) -> AnyElement {
    vector_icon(
        12.0,
        12.0,
        (24.0, 24.0),
        vec![vector_stroke(
            "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94z",
            1.8,
            color,
        )],
    )
}

/// The braces toggle used to reveal a program's original JSON payload.
fn json_braces_icon(color: Hsla) -> AnyElement {
    vector_icon(
        12.0,
        12.0,
        (16.0, 16.0),
        vec![
            vector_stroke(
                "M6 2H5a2 2 0 0 0-2 2v2a2 2 0 0 1-2 2 2 2 0 0 1 2 2v2a2 2 0 0 0 2 2h1",
                1.5,
                color,
            ),
            vector_stroke(
                "M10 2h1a2 2 0 0 1 2 2v2a2 2 0 0 0 2 2 2 2 0 0 0-2 2v2a2 2 0 0 1-2 2h-1",
                1.5,
                color,
            ),
        ],
    )
}

fn kind_icon(kind: TrajectoryCellKind, color: Hsla) -> AnyElement {
    match kind {
        TrajectoryCellKind::System => icon("settings-outline")
            .size(13.)
            .color(color)
            .into_any_element(),
        TrajectoryCellKind::User => icon("user-outline")
            .size(13.)
            .color(color)
            .into_any_element(),
        TrajectoryCellKind::Context => information_icon(color),
        TrajectoryCellKind::Compacted => compacted_icon(color),
        TrajectoryCellKind::Message => icon("sparkle").size(13.).color(color).into_any_element(),
        TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool => tool_wrench_icon(color),
    }
}

fn state_dot(state: RecordState, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let color: Hsla = match state {
        RecordState::Complete => p.alias_state_success_primary.into(),
        RecordState::Running => p.alias_label_tertiary.into(),
        RecordState::Error => p.alias_state_error_primary.into(),
    };
    div()
        .flex_none()
        .size(px(10.0))
        .child(div().absolute().inset(px(2.5)).rounded_full().bg(color))
        .into_any_element()
}

fn markdown_element(text: &str, preview: bool, t: Translator, cx: &App) -> AnyElement {
    div()
        .map(|frame| {
            if preview {
                frame.pt(px(2.0)).px(px(14.0)).pb(px(8.0))
            } else {
                frame.p(px(14.0))
            }
        })
        .child(markdown_body(text, preview, t, cx))
        .into_any_element()
}

/// Rendered Markdown without the panel's own padding.
fn markdown_body(text: &str, preview: bool, t: Translator, cx: &App) -> AnyElement {
    let rendered = if let Some(host) = cx.try_global::<TrajectoryMarkdown>() {
        let size = if preview {
            TrajectoryText::Preview
        } else {
            TrajectoryText::Full
        };
        (host.0)(text, size, cx)
    } else {
        let labels = MarkdownLabels {
            code: MarkdownCodeLabels {
                copy_label: t.text("copy"),
                copied_label: t.text("copied"),
            },
            footnotes: t.text("markdown.footnotes"),
        };
        let mut context =
            MarkdownRenderContext::new(false, labels, MarkdownDelegate::default());
        render_document(&parse_markdown(text), &mut context, cx)
    };
    div()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_primary)
        .child(rendered)
        .into_any_element()
}

fn json_text(value: &JsonValue) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn json_fingerprint(value: &JsonValue) -> u64 {
    fn write(value: &JsonValue, hasher: &mut std::collections::hash_map::DefaultHasher) {
        match value {
            JsonValue::Null => hasher.write_u8(0),
            JsonValue::Bool(value) => {
                hasher.write_u8(1);
                hasher.write_u8(u8::from(*value));
            }
            JsonValue::Number(value) => {
                hasher.write_u8(2);
                hasher.write(value.to_string().as_bytes());
            }
            JsonValue::String(value) => {
                hasher.write_u8(3);
                hasher.write_usize(value.len());
                hasher.write(value.as_bytes());
            }
            JsonValue::Array(values) => {
                hasher.write_u8(4);
                hasher.write_usize(values.len());
                for value in values {
                    write(value, hasher);
                }
            }
            JsonValue::Object(values) => {
                hasher.write_u8(5);
                hasher.write_usize(values.len());
                for (key, value) in values {
                    hasher.write_usize(key.len());
                    hasher.write(key.as_bytes());
                    write(value, hasher);
                }
            }
        }
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    write(value, &mut hasher);
    hasher.finish()
}

fn payload_pre(text: &str, error: bool, preview: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    div()
        .map(|payload| {
            if preview {
                payload.pt(px(2.0)).px(px(14.0))
            } else {
                payload.p(px(14.0))
            }
        })
        .bg(p.alias_markdown_code_block)
        .font_family(theme.typography.code_family.clone())
        .text_size(px(12.0))
        .line_height(px(19.0))
        .text_color(if error {
            p.alias_state_error_primary
        } else {
            p.alias_label_primary
        })
        .whitespace_normal()
        .child(text.to_string())
        .into_any_element()
}

/// One text block of a tool's result.
fn result_text(text: &str, error: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .font_family(theme.typography.code_family.clone())
        .text_size(px(12.0))
        .line_height(px(19.0))
        .text_color(if error {
            theme.palette.alias_state_error_primary
        } else {
            theme.palette.alias_label_primary
        })
        .whitespace_normal()
        .child(text.to_string())
}

/// [`no_payload`] in a section of the summary.
fn preview_note(text: String, cx: &App) -> AnyElement {
    div()
        .pt(px(2.0))
        .px(px(14.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
        .into_any_element()
}

/// [`no_payload`] in a section of the result tab.
fn section_note(text: String, cx: &App) -> AnyElement {
    div()
        .pt(px(2.0))
        .px(px(14.0))
        .pb(px(8.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
        .into_any_element()
}

/// Facts in a section of the summary.
fn preview_facts(rows: AnyElement) -> AnyElement {
    div().pt(px(2.0)).child(rows).into_any_element()
}

fn no_payload(text: String, cx: &App) -> AnyElement {
    div()
        .px(px(14.0))
        .py(px(18.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
        .into_any_element()
}

/// One label and value of an inspector list. Labels that break a total down
/// are indented.
fn fact_row(label: String, detail: bool, value: impl IntoElement, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .min_h(px(22.0))
        .px(px(14.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .child(
            div()
                .flex_none()
                .w(px(94.0))
                .when(detail, |label| label.pl(px(12.0)))
                .text_color(p.alias_label_tertiary)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(value))
}

/// A value of [`fact_row`] that ends in an ellipsis.
fn fact_text(value: String, error: bool, cx: &App) -> Div {
    div()
        .w_full()
        .truncate()
        .when(error, |value| {
            value.text_color(cx.theme().palette.alias_state_error_primary)
        })
        .child(value)
}

fn fact_rows(rows: Vec<(String, String, bool)>, t: Translator, cx: &App) -> AnyElement {
    let details = [
        "usage.cached",
        "usage.cacheCreated",
        "usage.other",
        "usage.reasoning",
        "usage.content",
    ]
    .map(|key| t.text(key));
    div()
        .flex()
        .flex_col()
        .children(rows.into_iter().map(|(label, value, error)| {
            let detail = details.contains(&label);
            fact_row(label, detail, fact_text(value, error, cx), cx)
        }))
        .into_any_element()
}

/// A list that fills its own tab.
fn fact_panel(rows: AnyElement) -> AnyElement {
    div().py(px(8.0)).child(rows).into_any_element()
}

fn section_header(label: String, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_end()
        .h(px(24.0))
        .pl(px(14.0))
        .pb(px(3.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(label)
        .into_any_element()
}

fn block_label(index: usize, block_type: &str, t: Translator) -> String {
    t.t(
        "block.label",
        &[("index", &(index + 1).to_string()), ("type", block_type)],
    )
}

/// The raw blocks of a record. A block that belongs to a tool call carries a
/// heading that opens the call's summary.
fn source_blocks(
    blocks: &[TrajectorySourceBlock],
    t: Translator,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let p = cx.theme().palette;
    let code_family = cx.theme().typography.code_family.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .px(px(14.0))
        .py(px(12.0))
        .font_family(code_family)
        .children(blocks.iter().enumerate().map(|(index, block)| {
            let heading = div()
                .id(("source-block", index))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(3.0))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(p.alias_label_tertiary)
                .child(block_label(index, &block.block_type, t));
            let heading = match block.call_id.clone() {
                Some(call_id) => {
                    let group = SharedString::from(format!("source-block-{index}"));
                    heading
                        .group(group.clone())
                        .cursor_pointer()
                        .child(hover_chevron(group, 11.0, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_call_summary(&call_id, cx);
                            cx.stop_propagation();
                        }))
                }
                None => heading,
            };
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(div().flex().child(heading))
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(19.0))
                        .whitespace_normal()
                        .text_color(p.alias_label_primary)
                        .child(block.content.clone()),
                )
        }))
        .into_any_element()
}

/// One part of the Usage tab.
fn usage_group(heading: String, usage: Option<&TrajectoryUsage>, t: Translator, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .pt(px(4.0))
                .px(px(14.0))
                .pb(px(1.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(heading),
        )
        .child(match usage {
            Some(usage) => usage_rows(usage, t, cx),
            None => no_payload(t.text("usage.notReported"), cx),
        })
}

fn usage_rows(usage: &TrajectoryUsage, t: Translator, cx: &App) -> AnyElement {
    let mut rows = Vec::new();
    let total_input = input_total(usage);
    if let Some(total) = total_input {
        rows.push((
            t.text("usage.input"),
            t.t("unit.tokens", &[("value", &format_number(total))]),
            false,
        ));
    }
    if let Some(value) = usage.cache_read {
        rows.push((
            t.text("usage.cached"),
            t.t("unit.tokens", &[("value", &format_number(value))]),
            false,
        ));
    }
    if let Some(value) = usage.cache_write {
        rows.push((
            t.text("usage.cacheCreated"),
            t.t("unit.tokens", &[("value", &format_number(value))]),
            false,
        ));
    }
    if let Some(value) = usage.input {
        rows.push((
            t.text("usage.other"),
            t.t("unit.tokens", &[("value", &format_number(value))]),
            false,
        ));
    }
    if let Some(value) = usage.output {
        rows.push((
            t.text("usage.output"),
            t.t("unit.tokens", &[("value", &format_number(value))]),
            false,
        ));
    }
    if let Some(value) = usage.reasoning {
        rows.push((
            t.text("usage.reasoning"),
            t.t("unit.tokens", &[("value", &format_number(value))]),
            false,
        ));
    }
    if let (Some(output), Some(reasoning)) = (usage.output, usage.reasoning) {
        rows.push((
            t.text("usage.content"),
            t.t(
                "unit.tokens",
                &[("value", &format_number(output - reasoning))],
            ),
            false,
        ));
    }
    fact_rows(rows, t, cx)
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

fn token_rows(cell: &TrajectoryCellProps, t: Translator) -> Vec<(String, String, bool)> {
    let mut rows = vec![(
        t.text("usage.tokens"),
        cell.output.map_or_else(
            || "—".to_string(),
            |value| t.t("unit.tokens", &[("value", &format_number(value))]),
        ),
        false,
    )];
    if let Some(think) = cell.think {
        rows.push((
            t.text("usage.reasoning"),
            t.t("unit.tokens", &[("value", &format_number(think))]),
            false,
        ));
    }
    if let (Some(output), Some(think)) = (cell.output, cell.think) {
        rows.push((
            t.text("usage.content"),
            t.t(
                "unit.tokens",
                &[("value", &format_number((output - think).max(0.0)))],
            ),
            false,
        ));
    }
    rows
}

fn timing_rows(record: &TableRecord, preview: bool, t: Translator) -> Vec<(String, String, bool)> {
    if record.cell.kind == TrajectoryCellKind::Message {
        if let Some(metrics) = &record.cell.assistant_metrics {
            return vec![
                (
                    t.text("timing.started"),
                    model::format_started_at(metrics.step_start_time, t),
                    false,
                ),
                (
                    t.text("timing.totalDuration"),
                    total_time(metrics, t),
                    false,
                ),
                (t.text("timing.ttft"), ttft(metrics, t), false),
                (
                    t.text("timing.generation"),
                    generation_time(metrics, t),
                    false,
                ),
                (t.text("timing.throughput"), throughput(metrics, t), false),
            ];
        }
    }
    let mut rows = vec![
        (
            t.text("timing.started"),
            model::format_started_at(record.cell.started_at, t),
            false,
        ),
        (
            t.text("timing.duration"),
            format_elapsed_seconds(record.cell.time_seconds, &t),
            false,
        ),
    ];
    if !preview {
        rows.push((
            t.text("timing.source"),
            if record.cell.time_seconds.is_none() {
                t.text("timing.notAvailable")
            } else {
                t.text("timing.sessionTimestamps")
            },
            false,
        ));
    }
    rows
}

fn request_timing_rows(
    assistant: Option<&TableRecord>,
    anchor: Option<&TableRecord>,
    request: Option<&TrajectoryRequestNumber>,
    preview: bool,
    t: Translator,
) -> Vec<(String, String, bool)> {
    if let Some(assistant) = assistant {
        return timing_rows(assistant, preview, t);
    }
    if let Some(started) = request.and_then(|request| request.started_at) {
        let duration = request
            .and_then(|request| request.completed_at)
            .map(|completed| ((completed - started) / 1000.0).max(0.0));
        let mut rows = vec![
            (
                t.text("timing.started"),
                model::format_started_at(Some(started), t),
                false,
            ),
            (
                t.text("timing.duration"),
                format_elapsed_seconds(duration, &t),
                false,
            ),
        ];
        if !preview {
            rows.push((
                t.text("timing.source"),
                if duration.is_none() {
                    t.text("timing.sessionTimestampsRunning")
                } else {
                    t.text("timing.sessionTimestamps")
                },
                false,
            ));
        }
        return rows;
    }
    vec![
        (
            t.text("timing.started"),
            model::format_started_at(anchor.and_then(|record| record.cell.started_at), t),
            false,
        ),
        (
            t.text("timing.duration"),
            format_elapsed_seconds(None, &t),
            false,
        ),
    ]
}

/// Where a payload is shown, which sets its padding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PayloadSlot {
    /// Its own tab.
    Tab,
    /// A section of the result tab.
    Section,
    /// A section of the summary.
    Preview,
}

fn record_payload(
    table: &mut TrajectoryTable,
    record: &TableRecord,
    direction: &'static str,
    preview: bool,
    t: Translator,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let slot = if preview {
        PayloadSlot::Preview
    } else {
        PayloadSlot::Tab
    };
    record_payload_in(table, record, direction, slot, t, cx)
}

fn record_payload_in(
    table: &mut TrajectoryTable,
    record: &TableRecord,
    direction: &'static str,
    slot: PayloadSlot,
    t: Translator,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let preview = slot == PayloadSlot::Preview;
    let value = if direction == "input" {
        record.cell.input_detail.as_deref()
    } else {
        record.cell.output_detail.as_deref()
    };
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        let text = if direction == "input" {
            t.text("record.noPayload")
        } else {
            t.text("record.noResult")
        };
        return match slot {
            PayloadSlot::Tab => no_payload(text, cx),
            PayloadSlot::Section => section_note(text, cx),
            PayloadSlot::Preview => preview_note(text, cx),
        };
    };
    let error = direction == "output" && record.cell.is_error;
    let json = (!error).then(|| parse_json_container(value)).flatten();
    let single_text_result = direction == "output"
        && record
            .cell
            .output_blocks
            .as_ref()
            .is_some_and(|blocks| blocks.len() == 1 && blocks[0].block_type == "text");
    if single_text_result {
        if let Some(json) = &json {
            let key = format!(
                "json:result:{}:{preview}",
                trajectory_record_id(&record.cell)
            );
            return table.json_tree_element(
                key,
                json,
                t.text("record.resultJson"),
                if preview { 3 } else { 12 },
                match slot {
                    PayloadSlot::Tab => JsonSlot::Tab,
                    PayloadSlot::Section => JsonSlot::Block,
                    PayloadSlot::Preview => JsonSlot::Preview,
                },
                cx,
            );
        }
    }
    if direction == "output"
        && record.cell.output_blocks.as_ref().is_some_and(|blocks| {
            blocks
                .iter()
                .any(|block| block.attachment.is_some() || !block.content.is_empty())
        })
    {
        let mut out = div().flex().flex_col().map(|blocks| match slot {
            PayloadSlot::Tab => blocks.gap(px(10.0)).p(px(14.0)),
            PayloadSlot::Section => blocks.gap(px(10.0)).pt(px(2.0)).px(px(14.0)).pb(px(8.0)),
            PayloadSlot::Preview => blocks.gap(px(6.0)).pt(px(2.0)).px(px(14.0)),
        });
        if error
            && !value.is_empty()
            && !record.cell.output_blocks.as_ref().is_some_and(|blocks| {
                blocks
                    .iter()
                    .any(|block| block.block_type == "text" && !block.content.is_empty())
            })
        {
            out = out.child(result_text(value, true, cx));
        }
        if let Some(blocks) = &record.cell.output_blocks {
            for block in blocks {
                if !block.content.is_empty() {
                    out = out.child(result_text(&block.content, error, cx));
                }
            }
        }
        return out.into_any_element();
    }
    let markdown = (direction == "input"
        && matches!(
            record.cell.kind,
            TrajectoryCellKind::User | TrajectoryCellKind::Context
        ))
        || (direction == "output" && record.cell.kind == TrajectoryCellKind::Message);
    if markdown && !error {
        return markdown_element(value, preview, t, cx);
    }
    if let Some(json) = &json {
        let key = format!(
            "json:{direction}:{}:{preview}",
            trajectory_record_id(&record.cell)
        );
        return table.json_tree_element(
            key,
            json,
            t.text(if direction == "input" {
                "record.payloadJson"
            } else {
                "record.outputJson"
            }),
            if preview { 3 } else { 12 },
            match slot {
                PayloadSlot::Tab => JsonSlot::Tab,
                PayloadSlot::Section => JsonSlot::Block,
                PayloadSlot::Preview => JsonSlot::Preview,
            },
            cx,
        );
    }
    payload_pre(value, error, preview, cx)
}

fn record_schema(
    table: &mut TrajectoryTable,
    record: &TableRecord,
    preview: bool,
    t: Translator,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let Some(raw) = record
        .cell
        .schema_detail
        .as_deref()
        .filter(|value| !value.is_empty())
    else {
        return no_payload(t.text("record.schemaUnavailable"), cx);
    };
    if let Some(schema) = parse_tool_schema(raw) {
        let p = cx.theme().palette;
        let mut out = div().flex().flex_col();
        out = out.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .pt(px(if preview { 2.0 } else { 12.0 }))
                .px(px(14.0))
                .pb(px(6.0))
                .child(
                    div()
                        .font_family(cx.theme().typography.code_family.clone())
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary)
                        .child(schema.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_secondary)
                        .child(schema.description.clone()),
                ),
        );
        out = out.child(
            div()
                .pt(px(4.0))
                .px(px(14.0))
                .pb(px(2.0))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.alias_label_tertiary)
                .child(t.text("record.parameters")),
        );
        let parameters = JsonValue::Object(schema.parameters);
        let key = format!(
            "json:schema:{}:{preview}",
            trajectory_record_id(&record.cell)
        );
        out = out.child(table.json_tree_element(
            key,
            &parameters,
            t.t(
                "record.namedParametersJson",
                &[("name", schema.name.as_str())],
            ),
            if preview { 3 } else { 12 },
            JsonSlot::of(preview),
            cx,
        ));
        return out.into_any_element();
    }
    payload_pre(raw, false, preview, cx)
}

fn program_output(
    table: &mut TrajectoryTable,
    record: &TableRecord,
    preview: bool,
    t: Translator,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let output = record.cell.output_detail.as_deref().unwrap_or("");
    if output.is_empty() {
        return no_payload(
            if state_of(record) == RecordState::Running {
                t.text("code.running")
            } else {
                t.text("record.noOutput")
            },
            cx,
        );
    }
    if !record.cell.is_error {
        if let Some(json) = parse_json_container(output) {
            let key = format!(
                "json:program-output:{}:{preview}",
                trajectory_record_id(&record.cell)
            );
            return table.json_tree_element(
                key,
                &json,
                t.text("record.outputJson"),
                if preview { 3 } else { 12 },
                JsonSlot::Block,
                cx,
            );
        }
    }
    payload_pre(output, record.cell.is_error, false, cx)
}

/// Line diff of two texts.
fn prompt_diff_element(before: &str, after: &str, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .font_family(cx.theme().typography.code_family.clone())
        .text_size(px(11.0))
        .line_height(px(17.0))
        .bg(p.alias_bg_layer_1)
        .children(prompt_diff_lines(before, after).into_iter().map(|line| {
            let (color, bg) = match line.kind {
                model::PromptDiffLineKind::Added => {
                    (p.alias_code_diff_added, Some(p.alias_file_diff_added_bg))
                }
                model::PromptDiffLineKind::Removed => (
                    p.alias_code_diff_deleted,
                    Some(p.alias_file_diff_deleted_bg),
                ),
                model::PromptDiffLineKind::Meta => {
                    (p.alias_label_caption, Some(p.alias_bg_module_platform))
                }
                model::PromptDiffLineKind::Context => (p.alias_label_secondary, None),
            };
            div()
                .px(px(6.0))
                .text_color(color)
                .when_some(bg, |row, bg| row.bg(bg))
                .child(if line.text.is_empty() {
                    " ".to_owned()
                } else {
                    line.text
                })
        }))
        .into_any_element()
}

/// Wrapper shared by the Update and per-source prompt views.
fn prompt_view() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .pt(px(10.0))
        .pb(px(16.0))
        .gap(px(18.0))
}

fn prompt_group_body() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .px(px(14.0))
        .gap(px(14.0))
}

/// One titled group of the Update view.
fn prompt_update_group(title: String, body: AnyElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(8.0))
        .child(
            div()
                .px(px(14.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(title),
        )
        .child(body)
}

fn prompt_caption(text: String, cx: &App) -> Div {
    div()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
}

/// One source of a per-source prompt view: its name above the text the model read.
fn prompt_source(
    name: &str,
    label: Option<String>,
    notices: &[String],
    text: &str,
    t: Translator,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .min_w_0()
                .gap_x(px(8.0))
                .gap_y(px(2.0))
                .child(
                    div()
                        .min_w_0()
                        .font_family(cx.theme().typography.code_family.clone())
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_caption)
                        .child(name.to_owned()),
                )
                .children(label.map(|label| prompt_caption(label, cx))),
        )
        .children(
            notices
                .iter()
                .map(|notice| prompt_caption(notice.clone(), cx)),
        )
        .when(!text.is_empty(), |source| {
            source.child(markdown_body(text, false, t, cx))
        })
}

fn json_str<'a>(value: &'a JsonValue, key: &str) -> &'a str {
    value.get(key).and_then(JsonValue::as_str).unwrap_or_default()
}

fn json_texts(value: &JsonValue, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(JsonValue::as_array)
        .into_iter()
        .flatten()
        .filter_map(|text| text.as_str().map(str::to_owned))
        .collect()
}

fn json_items<'a>(value: &'a JsonValue, key: &str) -> &'a [JsonValue] {
    value
        .get(key)
        .and_then(JsonValue::as_array)
        .map_or(&[], Vec::as_slice)
}

/// One system message by source.
fn prompt_message_body(message: &JsonValue, t: Translator, cx: &App) -> Div {
    let reset = message.get("reset").and_then(JsonValue::as_bool) == Some(true);
    prompt_group_body()
        .when(reset, |body| {
            body.child(prompt_caption(t.text("record.systemUpdateReset"), cx))
        })
        .children(
            json_texts(message, "notices")
                .into_iter()
                .map(|notice| prompt_caption(notice, cx)),
        )
        .children(json_items(message, "changes").iter().map(|change| {
            let key = format!("record.systemSection.{}", json_str(change, "change"));
            prompt_source(
                json_str(change, "name"),
                Some(t.text(&key)),
                &json_texts(change, "notices"),
                json_str(change, "text"),
                t,
                cx,
            )
        }))
}

/// Instructions in force per source, as if the prompt were rebuilt here.
fn effective_prompt_element(
    sections: &[JsonValue],
    updated: bool,
    t: Translator,
    cx: &App,
) -> AnyElement {
    prompt_view()
        .child(
            prompt_group_body()
                .when(updated, |body| {
                    body.child(prompt_caption(t.text("record.effectivePromptNote"), cx))
                })
                .children(
                    sections
                        .iter()
                        .filter(|section| !json_str(section, "text").is_empty())
                        .map(|section| {
                            prompt_source(
                                json_str(section, "name"),
                                None,
                                &[],
                                json_str(section, "text"),
                                t,
                                cx,
                            )
                        }),
                ),
        )
        .into_any_element()
}

impl TrajectoryTable {
    fn tool_catalog(
        &mut self,
        prompt: Option<&JsonValue>,
        record: &TableRecord,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tools = prompt.map_or(&[][..], model::prompt_tools);
        if tools.is_empty() {
            return no_payload(t.text("record.toolsMissing"), cx);
        }
        let items = self.tool_catalog_items(tools, &trajectory_record_id(&record.cell), t, cx);
        div()
            .pt(px(8.0))
            .pb(px(16.0))
            .child(items)
            .into_any_element()
    }

    /// What one SYSTEM record changed: the system message by source, or a text
    /// diff when it lacks section metadata, then added and removed tools.
    fn system_prompt_update(
        &mut self,
        record: &TableRecord,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(update) = model::prompt_update(&record.cell) else {
            return div().into_any_element();
        };
        let mut out = prompt_view();
        if let Some(message) = update.message {
            let body = prompt_message_body(message, t, cx).into_any_element();
            out = out.child(prompt_update_group(
                t.text("record.systemUpdates"),
                body,
                cx,
            ));
        }
        if let Some((before, after)) = update.system_text {
            let body = prompt_group_body()
                .child(prompt_diff_element(before, after, cx))
                .into_any_element();
            out = out.child(prompt_update_group(
                t.text("record.systemUpdates"),
                body,
                cx,
            ));
        }
        for (title, scope, tools) in [
            ("record.toolsAdded", "added", &update.added),
            ("record.toolsRemoved", "removed", &update.removed),
        ] {
            if tools.is_empty() {
                continue;
            }
            let owner = format!("{}:{scope}", trajectory_record_id(&record.cell));
            let items = self.tool_catalog_items(tools, &owner, t, cx);
            out = out.child(prompt_update_group(t.text(title), items, cx));
        }
        if update.tool_order_only {
            out = out.child(
                prompt_group_body()
                    .child(prompt_caption(t.text("record.toolOrderChanged"), cx)),
            );
        }
        out.into_any_element()
    }

    /// Expandable tool definitions; `record_id` keeps each list's open rows apart.
    fn tool_catalog_items(
        &mut self,
        tools: &[JsonValue],
        record_id: &str,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let mut out = div().flex().flex_col();
        for (index, tool) in tools.iter().enumerate() {
            let name = tool
                .get("name")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_string();
            let description = tool
                .get("description")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_string();
            let key = format!("{record_id}:{index}:{name}");
            let expanded = self.expanded_catalog_tools.contains(&key);
            let toggle_key = key.clone();
            let mut item = div()
                .flex()
                .flex_col()
                .border_b(hairline())
                .border_color(p.alias_border_l1);
            item = item.child(
                div()
                    .id(SharedString::from(format!(
                        "trajectory-tool-catalog-{record_id}-{index}"
                    )))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .min_h(px(30.0))
                    .px(px(12.0))
                    .py(px(4.0))
                    .cursor_pointer()
                    .hover(|row| row.bg(cx.theme().palette.alias_interactive_bg_hover))
                    .child(
                        icon(if expanded {
                            "chevron-down-outline"
                        } else {
                            "chevron-right-outline"
                        })
                        .size(12.0)
                        .color(p.alias_label_caption),
                    )
                    .child(tool_catalog_glyph(p.alias_label_caption.into()))
                    .child(
                        div()
                            .flex_none()
                            .font_family(cx.theme().typography.code_family.clone())
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .child(description.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.expanded_catalog_tools.remove(&toggle_key) {
                            this.expanded_catalog_tools.insert(toggle_key.clone());
                        }
                        cx.notify();
                        cx.stop_propagation();
                    })),
            );
            if expanded {
                let mut definition = div()
                    .flex()
                    .flex_col()
                    .pl(px(29.0))
                    .pb(px(8.0))
                    .bg(p.alias_bg_base);
                if !description.is_empty() {
                    definition = definition.child(
                        div()
                            .pt(px(7.0))
                            .pr(px(14.0))
                            .pb(px(4.0))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_secondary)
                            .child(description.clone()),
                    );
                }
                if let Some(parameters) = tool.get("parameters") {
                    let tree_key = format!("json:catalog:{record_id}:{index}");
                    let tree = self.json_tree_element(
                        tree_key,
                        parameters,
                        t.t("record.namedParametersJson", &[("name", name.as_str())]),
                        3,
                        JsonSlot::Block,
                        cx,
                    );
                    definition = definition.child(div().ml(px(-14.0)).mr(px(6.0)).child(tree));
                }
                item = item.child(definition);
            }
            out = out.child(item);
        }
        out.into_any_element()
    }

    fn program_input(
        &mut self,
        record: &TableRecord,
        preview: bool,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(program) = code_program(&record.cell) else {
            return record_payload(self, record, "input", preview, t, cx);
        };
        let p = cx.theme().palette;
        let code_family = cx.theme().typography.code_family.clone();
        let record_id = format!(
            "{}:{}",
            trajectory_record_id(&record.cell),
            if preview { "preview" } else { "full" },
        );
        let (wrapped, show_json) = self
            .program_input_state
            .as_ref()
            .filter(|(owner, _, _)| owner == &record_id)
            .map(|(_, wrapped, show_json)| (*wrapped, *show_json && !preview))
            .unwrap_or((self.code_wrapping_on_open, false));

        let wrap_record = record_id.clone();
        let wrap_button = div()
            .id("trajectory-program-wrap")
            .flex_none()
            .size(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
            .text_color(if wrapped {
                p.alias_state_business_primary
            } else {
                p.alias_label_tertiary
            })
            .cursor_pointer()
            .hover(|button| button.bg(cx.theme().palette.alias_interactive_bg_hover))
            .child(icon("wrap-lines-outline").size(12.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                let current = this
                    .program_input_state
                    .as_ref()
                    .filter(|(owner, _, _)| owner == &wrap_record)
                    .map(|(_, wrapped, show_json)| (*wrapped, *show_json))
                    .unwrap_or((this.code_wrapping_on_open, false));
                let next = !current.0;
                this.program_input_state = Some((wrap_record.clone(), next, current.1));
                this.string_wrapping_default.store(next, Ordering::Relaxed);
                this.string_wrapping_snapshot = next;
                cx.emit(TrajectoryTableEvent::StringWrappingDefaultChanged(next));
                cx.notify();
                cx.stop_propagation();
            }));

        let json_record = record_id.clone();
        let json_button = div()
            .id("trajectory-program-json")
            .flex_none()
            .size(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
            .text_color(if show_json {
                p.alias_state_business_primary
            } else {
                p.alias_label_tertiary
            })
            .cursor_pointer()
            .hover(|button| button.bg(cx.theme().palette.alias_interactive_bg_hover))
            .child(json_braces_icon(if show_json {
                p.alias_state_business_primary.into()
            } else {
                p.alias_label_tertiary.into()
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                let current = this
                    .program_input_state
                    .as_ref()
                    .filter(|(owner, _, _)| owner == &json_record)
                    .map(|(_, wrapped, show_json)| (*wrapped, *show_json))
                    .unwrap_or((this.code_wrapping_on_open, false));
                this.program_input_state = Some((json_record.clone(), current.0, !current.1));
                cx.notify();
                cx.stop_propagation();
            }));

        let copy_text = if show_json {
            program.raw_input.clone()
        } else {
            program.source.clone()
        };
        let copy_label = if show_json {
            t.text("copy.json")
        } else {
            t.text("code.copySource")
        };
        let copy_button = self.copy_button("program-input", copy_text, copy_label, cx);
        let language = program.language.map_or(String::new(), |language| {
            format!("{language:?}").to_lowercase()
        });
        let mut actions = div().flex().items_center().gap(px(3.0));
        if !show_json && !language.is_empty() {
            actions = actions.child(
                div()
                    .px(px(3.0))
                    .text_size(px(10.0))
                    .text_color(p.alias_label_tertiary)
                    .child(language),
            );
        }
        if !show_json {
            actions = actions.child(wrap_button);
        }
        if !preview {
            actions = actions.child(json_button);
        }
        actions = actions.child(copy_button);

        let body = if show_json {
            let arguments = JsonValue::Object(program.arguments.clone());
            self.json_tree_element(
                format!("json:program-input:{record_id}"),
                &arguments,
                t.text("record.parametersJson"),
                3,
                JsonSlot::Block,
                cx,
            )
        } else {
            let mut lines = div().flex().flex_col();
            for (index, line) in program.source.lines().enumerate() {
                lines = lines.child(
                    div()
                        .flex()
                        .child(
                            div()
                                .flex_none()
                                .w(px(34.0))
                                .text_right()
                                .pr(px(8.0))
                                .text_color(p.alias_label_caption)
                                .child((index + 1).to_string()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .when(wrapped, |line| line.whitespace_normal())
                                .when(!wrapped, |line| line.whitespace_nowrap())
                                .child(line.to_string()),
                        ),
                );
            }
            div()
                .id(SharedString::from(format!(
                    "program-input-body-{}",
                    record.cell.index
                )))
                .p(px(8.0))
                .when(!wrapped, |body| body.overflow_x_scroll())
                .font_family(code_family)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(p.alias_label_primary)
                .child(lines)
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.0))
                    .px(px(12.0))
                    .border_b(hairline())
                    .border_color(p.alias_border_l1)
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_secondary)
                            .child(t.text("code.source")),
                    )
                    .child(actions),
            )
            .child(body)
            .into_any_element()
    }

    /// A tool call listed under an assistant message. Pressing it opens the
    /// call's summary.
    fn assistant_call(
        &self,
        index: usize,
        call: &TrajectorySourceBlock,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let call_id = call.call_id.clone();
        let name = call
            .tool_name
            .clone()
            .unwrap_or_else(|| t.text("details.toolCall"));
        div()
            .id(("assistant-tool-call", index))
            .flex()
            .flex_none()
            .min_w_0()
            .items_center()
            .h(px(19.0))
            .ml(px(-4.0))
            .px(px(4.0))
            .rounded(px(4.0))
            .font_family(cx.theme().typography.code_family.clone())
            .text_size(px(11.0))
            .line_height(px(17.0))
            .hover(|row| row.bg(p.alias_interactive_bg_hover))
            .cursor_pointer()
            .child(tool_catalog_glyph(p.alias_label_caption.into()))
            .child(
                div()
                    .flex_none()
                    .mx(px(5.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_secondary)
                    .child(name),
            )
            .when(!call.content.is_empty(), |row| {
                row.child(
                    components::truncated(call.content.replace(['\n', '\r'], " "))
                        .flex_1()
                        .text_color(p.alias_label_tertiary),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(call_id) = &call_id {
                    this.open_call_summary(call_id, cx);
                }
                cx.stop_propagation();
            }))
            .into_any_element()
    }

    fn assistant_block_accessories(
        &mut self,
        record: &TableRecord,
        preview: bool,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(blocks) = &record.cell.source_blocks else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if record.cell.kind == TrajectoryCellKind::Message {
            let calls: Vec<_> = blocks
                .iter()
                .filter(|block| block.block_type == "tool-call")
                .enumerate()
                .map(|(index, call)| self.assistant_call(index, call, t, cx))
                .collect();
            if !calls.is_empty() {
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .min_w_0()
                        .mx(px(14.0))
                        .mt(px(2.0))
                        .mb(px(if preview { 8.0 } else { 12.0 }))
                        .children(calls)
                        .into_any_element(),
                );
            }
        }
        let attachments = record_attachments(Some(blocks), t);
        for attachment in attachments {
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .when(preview, |row| row.max_h(px(44.0)).overflow_hidden())
                    .child(icon("file-outline").size(18.))
                    .child(
                        div().flex().flex_col().child(attachment.name).child(
                            div()
                                .text_size(px(10.0))
                                .text_color(cx.theme().palette.alias_label_tertiary)
                                .child(attachment.metadata),
                        ),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    fn markdown_record_content(
        &mut self,
        record: &TableRecord,
        rendered: bool,
        preview: bool,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(blocks) = &record.cell.source_blocks {
            if !blocks.is_empty()
                && blocks.iter().all(|block| {
                    block.block_type == "tool-addition" || block.block_type == "tool-removal"
                })
            {
                return payload_pre(
                    record.cell.input_detail.as_deref().unwrap_or(""),
                    false,
                    preview,
                    cx,
                );
            }
            if !rendered {
                return source_blocks(blocks, t, cx);
            }
        }
        if let Some(thinking) = &record.cell.thinking_detail {
            if !rendered {
                let source = [Some(thinking.clone()), record.cell.output_detail.clone()]
                    .into_iter()
                    .flatten()
                    .filter(|value| !value.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                return payload_pre(&source, false, preview, cx);
            }
            let record_id = trajectory_record_id(&record.cell);
            let thinking_expanded = self
                .thinking_disclosure
                .as_ref()
                .filter(|(owner, _)| owner == &record_id)
                .map(|(_, expanded)| *expanded)
                .unwrap_or_else(|| {
                    record.cell.kind == TrajectoryCellKind::Message && !thinking.trim().is_empty()
                });
            let disclosure_record = record_id.clone();
            let p = cx.theme().palette;
            let only_preview = preview && record.cell.output_detail.is_none();
            let mut column = div().flex().flex_col();
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(if preview { 6.0 } else { 14.0 }))
                    .mr(px(14.0))
                    .ml(px(12.0))
                    .when(only_preview, |quote| quote.mb(px(8.0)))
                    .pl(px(6.0))
                    .border_l(px(2.0))
                    .border_color(p.alias_markdown_citation)
                    .child(
                        div()
                            .id(("thinking-toggle", record.cell.index))
                            .flex()
                            .items_center()
                            .h(px(18.0))
                            .gap(px(2.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.alias_label_tertiary)
                            .cursor(CursorStyle::PointingHand)
                            .hover(|toggle| toggle.text_color(p.alias_label_secondary))
                            .child(t.text("record.thinking"))
                            .child(
                                icon(if thinking_expanded {
                                    "chevron-down-outline"
                                } else {
                                    "chevron-right-outline"
                                })
                                .size(12.0)
                                .color(p.alias_label_tertiary),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.thinking_disclosure =
                                    Some((disclosure_record.clone(), !thinking_expanded));
                                cx.notify();
                                cx.stop_propagation();
                            })),
                    )
                    .when(thinking_expanded, |column| {
                        column.child(match cx.try_global::<TrajectoryMarkdown>() {
                            Some(host) => div()
                                .py(px(2.0))
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_tertiary)
                                .child((host.0)(thinking, TrajectoryText::Thinking, cx))
                                .into_any_element(),
                            None => markdown_element(thinking, true, t, cx),
                        })
                    }),
            );
            if let Some(output) = &record.cell.output_detail {
                column = column.child(markdown_element(output, preview, t, cx));
            }
            for accessory in self.assistant_block_accessories(record, preview, t, cx) {
                column = column.child(accessory);
            }
            return column.into_any_element();
        }
        let source = markdown_source(record);
        let has_attachments = record.cell.source_blocks.as_ref().is_some_and(|blocks| {
            blocks
                .iter()
                .any(|block| block.attachment.is_some() || block.file.is_some())
        });
        let has_tool_calls =
            record.cell.kind == TrajectoryCellKind::Message
                && record.cell.source_blocks.as_ref().is_some_and(|blocks| {
                    blocks.iter().any(|block| block.block_type == "tool-call")
                });
        if source.is_none() && !has_attachments && !has_tool_calls {
            let empty = if is_tool_call_only(&record.cell, t) {
                t.text("record.toolCallOnly")
            } else if !record.cell.text.is_empty() {
                record.cell.text.clone()
            } else {
                t.text("record.noContent")
            };
            return no_payload(empty, cx);
        }
        if !rendered || (!has_attachments && !has_tool_calls) {
            let source = source.unwrap_or_default();
            return if rendered {
                markdown_element(&source, preview, t, cx)
            } else {
                payload_pre(&source, false, preview, cx)
            };
        }
        let mut column = div().flex().flex_col().w_full().min_w_0();
        if let Some(source) = source {
            column = column.child(if rendered {
                markdown_element(&source, preview, t, cx)
            } else {
                payload_pre(&source, false, preview, cx)
            });
        }
        for accessory in self.assistant_block_accessories(record, preview, t, cx) {
            column = column.child(accessory);
        }
        column.into_any_element()
    }

    fn row(
        &mut self,
        record: TableRecord,
        position: usize,
        terminal_boundary: bool,
        selected_index: Option<u32>,
        active_turn: Option<u32>,
        active_section: Option<usize>,
        request_boundaries: &BTreeMap<String, u32>,
        request_numbers: &std::collections::HashMap<String, u32>,
        request_runs: &std::collections::HashMap<u32, usize>,
        timeline_focus: Option<&BTreeSet<u32>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let t = self.translator;
        let presentation = record_presentation(&record.cell, t);
        let is_summary = record.collapsed_summary_kind.is_some();
        let is_request_only = record.cell.request_only;
        let selected = !is_summary && selected_index == Some(record.cell.index);
        let key = request_key(record.turn, &record.group);
        let request = (!is_summary
            && request_boundaries.get(&key) == Some(&record.cell.index)
            && (record.turn.is_none()
                || !record
                    .turn
                    .is_some_and(|turn| self.snapshot.collapsed_turns.contains(&turn))))
        .then(|| request_numbers.get(&key).copied())
        .flatten();
        let request_info = request.and_then(|number| {
            self.snapshot
                .request_numbers
                .iter()
                .find(|candidate| candidate.number == number)
        });
        let request_selected = request_info.is_some_and(|request_info| {
            self.selected_request.as_deref() == Some(request_identity(request_info).as_str())
        });
        let request_status = request_info
            .and_then(|request_info| request_info.status)
            .or(record.cell.is_error.then_some(RecordState::Error));
        let row_height = if is_request_only {
            if terminal_boundary { 9.0 } else { 0.0 }
        } else if is_summary {
            20.0
        } else {
            30.0
        };
        use crate::units::u140b::style::srgb_mix;
        let turn_accent = srgb_mix(p.alias_trajectory_accent, p.alias_bg_layer_1, 0.22);
        let outside_focus =
            !is_summary && timeline_focus.is_some_and(|focus| !focus.contains(&record.cell.index));
        let narrow = self.narrow();
        let code_family = cx.theme().typography.code_family.clone();
        let mut event = div()
            .relative()
            .flex_none()
            .w(px(if narrow {
                50.0
            } else if self.translator.locale() == TrajectoryLocale::Zh {
                84.0
            } else {
                122.0
            }))
            .h_full()
            .pl(px(if narrow { 28.0 } else { 36.0 }))
            .pr(px(if narrow { 3.0 } else { 4.0 }))
            .flex()
            .items_center();
        if let Some(number) = request {
            let label = if request_info
                .is_some_and(|info| info.purpose == super::model::RequestPurpose::Compaction)
            {
                self.request_label("request.labelCompaction", number)
            } else {
                self.request_label("request.label", number)
            };
            let identity = request_info.map(request_identity);
            let run_offset =
                request_runs.get(&record.cell.index).copied().unwrap_or(0) as f32 * 8.0;
            event = event.child(
                div()
                    .id(SharedString::from(format!(
                        "request-boundary-{}",
                        record.cell.index
                    )))
                    .absolute()
                    .top(px(-8.0))
                    .left(px(if narrow { 6.0 } else { 12.0 } + run_offset))
                    .size(px(16.0))
                    .group("request-boundary")
                    .occlude()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(identity) = identity.clone() {
                            this.select_request(identity, DetailTab::Overview, cx);
                        }
                    }))
                    .child({
                        // A 5px dot inside a 2px ring of the ledger's colour.
                        let brand = p.alias_brand_primary_new_colorprimary_new_color;
                        let dot = div()
                            .absolute()
                            .left(px(3.5))
                            .top(px(3.5))
                            .size(px(9.0))
                            .rounded_full()
                            .border(px(2.0))
                            // The ring would show through a dimmed row.
                            .border_color(p.alias_bg_layer_1)
                            .when(outside_focus, |dot| {
                                dot.left(px(5.5)).top(px(5.5)).size(px(5.0)).border(px(0.0))
                            });
                        if request_status == Some(RecordState::Error) {
                            dot.bg(p.alias_state_error_primary)
                        } else if request_selected {
                            dot.left(px(4.0))
                                .top(px(4.0))
                                .size(px(8.0))
                                .border(px(1.5))
                                .border_color(p.alias_state_business_primary)
                                .bg(crate::units::u140b::style::srgb_mix(
                                    brand,
                                    p.alias_bg_layer_1,
                                    0.18,
                                ))
                        } else {
                            dot.bg(p.alias_label_caption)
                                .group_hover("request-boundary", move |dot| dot.bg(brand))
                        }
                    })
                    .child(
                        div()
                            .absolute()
                            .left(px(17.0))
                            .top(px(2.0))
                            .w(px(160.0))
                            .flex()
                            .opacity(0.0)
                            .group_hover("request-boundary", |label| label.opacity(1.0))
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(4.0))
                                    .rounded(px(2.0))
                                    .border(hairline())
                                    .border_color(p.alias_border_l1)
                                    .bg(p.alias_bg_layer_1)
                                    .font_family(code_family.clone())
                                    .text_size(px(9.0))
                                    .line_height(px(12.0))
                                    .whitespace_nowrap()
                                    .text_color(p.alias_label_secondary)
                                    .child(label),
                            ),
                    ),
            );
        }
        if record.turn_start && !is_summary && !is_request_only {
            let active = match record.turn {
                Some(turn) => active_turn == Some(turn),
                None => active_section == Some(record.section),
            };
            event = event.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded_br(px(2.0))
                    .bg(if active {
                        turn_accent
                    } else {
                        p.alias_bg_module_platform
                    })
                    .font_family(code_family)
                    .text_size(px(8.0))
                    .line_height(px(10.0))
                    .whitespace_nowrap()
                    .text_color(if active {
                        srgb_mix(p.alias_trajectory_accent, p.alias_label_tertiary, 0.55)
                    } else {
                        p.alias_label_tertiary
                    })
                    .child(match record.turn {
                        Some(turn) if narrow => format!("#{turn}"),
                        _ => section_label(record.turn, t),
                    }),
            );
        }
        if !is_summary && !is_request_only {
            // `.kindSlot` right-aligns the `.kindTag` pill; its icon is only
            // revealed in the narrow container layout.
            let slot_width = if narrow {
                19.0
            } else if self.translator.locale() == TrajectoryLocale::Zh {
                44.0
            } else {
                76.0
            };
            event = event.child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(slot_width))
                    .child(kind_tag(record.cell.kind, narrow, t, cx)),
            );
        }

        let mut content = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h_full()
            .pl(px(if record.cell.kind == TrajectoryCellKind::Subtool {
                26.0
            } else {
                4.0
            }))
            .pr(px(8.0))
            .when(
                !is_summary
                    && matches!(
                        record.cell.kind,
                        TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool
                    ),
                |content| content.font_family(cx.theme().typography.code_family.clone()),
            )
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(p.alias_label_primary);
        if !is_request_only {
            if let Some(summary) = &record.collapsed_summary {
                content = content.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .text_color(p.alias_label_secondary)
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .child(
                            div()
                                .flex_none()
                                .font_weight(dsh_ui_prelude::gpui::FontWeight::SEMIBOLD)
                                .text_color(p.alias_label_tertiary)
                                .child("…"),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(summary.clone()),
                        ),
                );
            } else {
                let display = if presentation.list_display_text.is_empty() {
                    "—".to_string()
                } else {
                    presentation.list_display_text.clone()
                };
                let mut request = div().flex().items_center().min_w_0().overflow_hidden();
                match &presentation.tool_call_text {
                    Some(parts) if !presentation.tool_call_only => {
                        if parts.program {
                            request = request
                                .child(icon("code-outline").size(12.).color(p.alias_label_primary))
                                .child(div().flex_none().w(px(4.0)));
                        }
                        let name = if parts.name.is_empty() {
                            "—"
                        } else {
                            &parts.name
                        };
                        request = request.child(div().flex_none().child(name.to_owned()));
                        if let Some(args) = &parts.args {
                            request = request.child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .map(|text| {
                                        if parts.program {
                                            text.ml(px(5.0)).font_family(
                                                cx.theme().typography.text_family.clone(),
                                            )
                                        } else {
                                            text.ml(px(7.0)).text_color(p.alias_label_secondary)
                                        }
                                    })
                                    .child(args.clone()),
                            );
                        }
                    }
                    _ => {
                        request = request.child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .when(presentation.tool_call_only, |el| {
                                    el.text_color(p.alias_label_tertiary)
                                })
                                .child(display),
                        );
                    }
                }
                let line = if let Some(result) = &presentation.result_text {
                    let pane = if self.selected_index().is_some() || self.selected_request.is_some()
                    {
                        self.split_width - self.inspector_width()
                    } else {
                        self.split_width
                    };
                    let width = match self.tool_request_offset {
                        Some(offset) => pane * super::model::TOOL_REQUEST_SHARE - offset,
                        None => default_tool_request_width(pane),
                    };
                    let no_output = *result == t.t("record.noOutput", &[]);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(request.flex_none().w(px(width.min(480.0).max(180.0))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .text_color(if record.cell.is_error {
                                    p.alias_state_error_primary
                                } else if no_output {
                                    p.alias_label_caption
                                } else {
                                    p.alias_label_secondary
                                })
                                .child(
                                    div()
                                        .flex_none()
                                        .mr(px(8.0))
                                        .text_color(p.alias_label_caption)
                                        .child("→"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(result.clone()),
                                ),
                        )
                } else {
                    request
                };
                content = content.child(line);
            }
        }

        let row_id = trajectory_virtual_record_key(&VirtualizableTrajectoryRecord {
            cell: record.cell.clone(),
            collapsed_summary_kind: record.collapsed_summary_kind,
        });
        let mut row = div()
            .id(SharedString::from(format!("trajectory-row-{row_id}")))
            .relative()
            .flex()
            .h(px(row_height))
            .border_b(if is_request_only { px(0.0) } else { hairline() })
            .border_color(p.alias_border_l1)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .when(selected, |row| row.bg(p.alias_interactive_bg_active))
            .when(outside_focus, |row| row.opacity(0.24))
            .when(record.turn_start && position > 0, |row| {
                row.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(1.0))
                        .bg(p.alias_border_l1),
                )
            })
            .child(event)
            .child(content);
        if record.turn.is_some() && active_turn == record.turn {
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(-1.0))
                    .bottom(px(if record.turn_end { 0.0 } else { -1.0 }))
                    .w(px(2.0))
                    .bg(if record.cell.is_error {
                        srgb_mix(p.alias_state_error_primary, p.alias_bg_layer_1, 0.22)
                    } else {
                        turn_accent
                    }),
            );
        }
        if selected {
            row = row.child(div().absolute().left_0().top_0().bottom_0().w(px(3.0)).bg(
                if record.cell.is_error {
                    p.alias_state_error_primary
                } else {
                    p.alias_state_business_primary
                },
            ));
        }
        if !is_request_only {
            let is_summary = record.collapsed_summary_kind.is_some();
            let summary_kind = record.collapsed_summary_kind;
            let record_click = record.clone();
            let record_key = record.clone();
            row = row
                .focusable()
                .tab_index(0)
                .focus_ring(cx)
                .when(!selected && !is_summary, |row| {
                    row.hover(|row| row.bg(cx.theme().palette.alias_interactive_bg_hover))
                })
                .when(!selected && is_summary, |row| {
                    // `tr[data-collapsed-summary]` fades `background-color` over 120 ms.
                    dsh_ui_prelude::hover_fade::fade_bg(
                        row,
                        format!("trajectory-summary-fade-{row_id}"),
                        dsh_ui_prelude::gpui::transparent_black(),
                        cx.theme().palette.alias_interactive_bg_hover.into(),
                        120,
                        window,
                    )
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if event.click_count() > 1 && this.toggle_from_double_click(&record_click, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if event.click_count() > 1 {
                        cx.stop_propagation();
                        return;
                    }
                    if let Some(kind) = summary_kind {
                        this.expand_summary(&record_click, kind, cx);
                    } else if is_summary {
                        return;
                    } else {
                        this.select_record(record_click.cell.index, true, cx);
                    }
                    cx.stop_propagation();
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if !matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        return;
                    }
                    window.prevent_default();
                    if let Some(kind) = summary_kind {
                        this.expand_summary(&record_key, kind, cx);
                    } else {
                        this.select_record(record_key.cell.index, true, cx);
                    }
                    cx.stop_propagation();
                }));
        }
        row.into_any_element()
    }

    /// Width of the inspector: 38% of the split between 320 and 440px, or what
    /// the reader dragged it to, leaving 280px to the ledger.
    fn inspector_width(&self) -> f32 {
        if self.inspector_covers() {
            return self.split_width;
        }
        self.details_width
            .unwrap_or_else(|| (self.split_width * 0.38).clamp(320.0, 440.0))
            .clamp(320.0, 720.0)
            .min((self.split_width - 280.0).max(0.0))
    }

    /// Whether a phone shows the inspector in place of the ledger: side by
    /// side neither would be wide enough to read.
    fn inspector_covers(&self) -> bool {
        dsh_ui_prelude::touch::is() && self.split_width < 320.0 + 280.0
    }

    /// Whether an open record takes the place of the ledger.
    pub fn ledger_covered(&self) -> bool {
        self.inspector_covers()
            && (self.selected_request.is_some() || self.selected_index().is_some())
    }

    /// Whether the ledger is too narrow for its badges' names.
    fn narrow(&self) -> bool {
        let inspector = if self.selected_request.is_some() || self.selected_record_id.is_some() {
            self.inspector_width()
        } else {
            0.0
        };
        self.split_width > 0.0 && self.split_width - inspector <= NARROW_TABLE_WIDTH
    }

    fn detail_header(
        &mut self,
        selected: Option<&TableRecord>,
        request: Option<&TrajectoryRequestNumber>,
        prompt_selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let t = self.translator;
        let mut title = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(8.0))
            .font_family(cx.theme().typography.code_family.clone())
            .text_size(px(12.0))
            .line_height(px(16.0));
        if let Some(request) = request {
            let location = if request.purpose == super::model::RequestPurpose::Compaction {
                self.tp(
                    "request.compaction",
                    &[("section", &section_label(request.turn, t))],
                )
            } else {
                section_label(request.turn, t)
            };
            title =
                title
                    .child(
                        div()
                            .size(px(5.0))
                            .rounded_full()
                            .bg(p.alias_label_secondary),
                    )
                    .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(
                        self.request_label("request.label", request.number),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(p.alias_label_tertiary)
                            .child(location),
                    );
        } else if let Some(selected) = selected {
            title = title
                .child(
                    kind_tag(selected.cell.kind, false, t, cx)
                        .font_family(cx.theme().typography.text_family.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(11.0))
                        .text_color(p.alias_label_tertiary)
                        .child(if prompt_selected {
                            selected.cell.text.clone()
                        } else if selected.cell.kind == TrajectoryCellKind::Compacted {
                            section_label(selected.turn, t)
                        } else {
                            format!("{} · {}", section_label(selected.turn, t), selected.group)
                        }),
                );
        }
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(42.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .border_b(hairline())
            .border_color(p.alias_border_l2)
            .child(title)
            .child(
                div()
                    .id("trajectory-details-close")
                    .size(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .hover(|el| {
                        el.bg(p.alias_interactive_bg_hover)
                            .text_color(p.alias_label_primary)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.clear_inspector_selection(cx)))
                    .child("×"),
            )
            .into_any_element()
    }

    fn detail_tabs_row(&mut self, tabs: &[DetailTabItem], cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let t = self.translator;
        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(34.0))
            .px(px(8.0))
            .gap(px(1.0))
            .border_b(hairline())
            .border_color(p.alias_border_l2)
            .overflow_hidden()
            .whitespace_nowrap();
        for tab in tabs {
            let id = tab.id;
            let active = self.active_tab == id;
            row = row.child(
                div()
                    .id(SharedString::from(format!(
                        "trajectory-detail-{}",
                        id.as_str()
                    )))
                    .relative()
                    .h_full()
                    .px(px(9.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(if self.hovered_tab == Some(id) {
                        p.alias_label_primary
                    } else if active {
                        p.alias_state_business_primary
                    } else {
                        p.alias_label_tertiary
                    })
                    .hover(|el| el.bg(p.alias_interactive_bg_hover))
                    .on_hover(cx.listener(move |this, hovering: &bool, _, cx| {
                        if *hovering {
                            this.hovered_tab = Some(id);
                        } else if this.hovered_tab == Some(id) {
                            this.hovered_tab = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.activate_tab(id, cx)))
                    .child(t.text(tab.label_key))
                    .when(active, |el| {
                        el.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left(px(9.0))
                                .right(px(9.0))
                                .h(px(2.0))
                                .rounded_t(px(1.0))
                                .bg(p.alias_state_business_primary),
                        )
                    }),
            );
        }
        row.into_any_element()
    }

    fn request_records(&self, request: &TrajectoryRequestNumber) -> Vec<TableRecord> {
        let streaming = self.streaming_map();
        self.all_records()
            .iter()
            .filter(|record| record.turn == request.turn && record.group == request.group)
            .map(|record| self.current_record(record, &streaming))
            .collect()
    }

    /// Number and identity of the request that produced an assistant record.
    fn assistant_request(&self, record: &TableRecord) -> Option<(u32, String)> {
        if record.cell.kind != TrajectoryCellKind::Message {
            return None;
        }
        let number = *index_request_numbers(Some(&self.snapshot.request_numbers))
            .get(&request_key(record.turn, &record.group))?;
        self.snapshot
            .request_numbers
            .iter()
            .find(|request| request.number == number)
            .map(|request| (request.number, request_identity(request)))
    }

    /// Links from a record to the request, message or call it belongs to.
    fn hierarchy_row(
        &self,
        parents: &ParentRecords,
        request: Option<&(u32, String)>,
        t: Translator,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if request.is_none() && parents.message.is_none() && parents.tool.is_none() {
            return None;
        }
        let mut links = div().flex().gap(px(14.0));
        if let Some((number, identity)) = request.cloned() {
            links = links.child(jump_link(
                "trajectory-hierarchy-request",
                self.request_label("request.label", number),
                move |this, cx| {
                    this.select_request(identity.clone(), DetailTab::Overview, cx);
                },
                cx,
            ));
        }
        if let Some(parent) = parents.message.clone() {
            links = links.child(jump_link(
                "trajectory-hierarchy-message",
                t.text("details.assistantMessage"),
                move |this, cx| this.open_record_summary(&parent, cx),
                cx,
            ));
        }
        if let Some(parent) = parents.tool.clone() {
            links = links.child(jump_link(
                "trajectory-hierarchy-tool",
                t.text("details.toolCall"),
                move |this, cx| this.open_record_summary(&parent, cx),
                cx,
            ));
        }
        Some(
            fact_row(
                t.text(if request.is_some() {
                    "details.source"
                } else {
                    "details.hierarchy"
                }),
                false,
                links,
                cx,
            )
            .into_any_element(),
        )
    }

    /// A Summary section: a heading that opens the matching tab, over a preview
    /// that scrolls by itself and fades while more follows.
    fn overview_section(
        &mut self,
        label: &'static str,
        actions: Option<AnyElement>,
        open: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let scroll = self.section_scrolls.entry(label).or_default().clone();
        let measured = self.section_heights.get(label).copied();
        let more = measured.is_some_and(|(content, visible)| {
            content - visible + f32::from(scroll.offset().y) > 1.0
        });
        let table = cx.weak_entity();
        let viewport = scroll.clone();
        let group = SharedString::from(format!("trajectory-section-{label}"));
        div()
            .flex()
            .flex_col()
            .flex_1()
            // Equal shares of the height, less what a short section leaves.
            .min_h(px(24.0))
            .when_some(measured, |section, (content, _)| {
                section.max_h(px(24.0 + content.ceil()))
            })
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_end()
                    .justify_between()
                    .h(px(24.0))
                    .pl(px(14.0))
                    .pr(px(14.0))
                    .pb(px(3.0))
                    .child(
                        div()
                            .id(group.clone())
                            .group(group.clone())
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(3.0))
                            .text_size(px(13.0))
                            .line_height(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_secondary)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                open(this, cx);
                                cx.stop_propagation();
                            }))
                            .child(self.t(label))
                            .child(hover_chevron(group, 12.0, cx)),
                    )
                    .children(actions),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_initial()
                    .min_h_0()
                    .child(
                        div()
                            .id(SharedString::from(format!("trajectory-preview-{label}")))
                            .flex_initial()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
                            .child(
                                div().relative().flex_none().child(body).child(
                                    canvas(
                                        move |bounds, window, cx| {
                                            let heights = (
                                                f32::from(bounds.size.height),
                                                f32::from(viewport.bounds().size.height),
                                            );
                                            window.defer(cx, move |_, cx| {
                                                let _ = table.update(cx, |table, cx| {
                                                    if table.section_heights.get(label)
                                                        != Some(&heights)
                                                    {
                                                        table
                                                            .section_heights
                                                            .insert(label, heights);
                                                        cx.notify();
                                                    }
                                                });
                                            });
                                        },
                                        |_, (), _, _| {},
                                    )
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full(),
                                ),
                            ),
                    )
                    .when(more, |section| {
                        section.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .h(px(12.0))
                                .bg(linear_gradient(
                                    180.0,
                                    linear_color_stop(
                                        Rgba {
                                            a: 0.0,
                                            ..p.alias_bg_layer_1
                                        },
                                        0.0,
                                    ),
                                    linear_color_stop(p.alias_bg_layer_1, 1.0),
                                )),
                        )
                    }),
            )
            .into_any_element()
    }

    fn detail_content(
        &mut self,
        selected: Option<TableRecord>,
        request: Option<TrajectoryRequestNumber>,
        prompt_selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.translator;
        if let Some(request) = request {
            let records = self.request_records(&request);
            let assistant = records
                .iter()
                .find(|record| {
                    record.cell.kind == TrajectoryCellKind::Message && !record.cell.request_only
                })
                .cloned();
            let anchor = assistant.clone().or_else(|| records.first().cloned());
            let state = request.status.unwrap_or_else(|| {
                if assistant
                    .as_ref()
                    .and_then(|record| record.cell.assistant_metrics.as_ref())
                    .is_some_and(|metrics| metrics.completed_time.is_none())
                    || (assistant.is_none()
                        && records
                            .iter()
                            .any(|record| state_of(record) == RecordState::Running))
                {
                    RecordState::Running
                } else {
                    RecordState::Complete
                }
            });
            match self.active_tab {
                DetailTab::Options => {
                    return if let Some(options) = request.request_config.as_ref() {
                        self.json_tree_element(
                            format!("json:request-options:{}", request_identity(&request)),
                            options,
                            t.text("options.json"),
                            12,
                            JsonSlot::Tab,
                            cx,
                        )
                    } else {
                        no_payload(t.text("options.notRecorded"), cx)
                    };
                }
                DetailTab::Usage => {
                    let usage = request.usage.clone().or_else(|| {
                        assistant
                            .as_ref()
                            .and_then(|record| usage_from_assistant(&record.cell))
                    });
                    let cumulative = request.cumulative_usage.clone().or(usage.clone());
                    let mut out = div().flex().flex_col().pt(px(4.0)).pb(px(10.0));
                    out = out
                        .gap(px(8.0))
                        .child(usage_group(
                            t.text("usage.thisRequest"),
                            usage.as_ref(),
                            t,
                            cx,
                        ))
                        .when(!self.snapshot.has_older_records, |out| {
                            out.child(usage_group(t.text("usage.sessionCumulative"), cumulative.as_ref(), t, cx))
                        });
                    return out.into_any_element();
                }
                DetailTab::Timing => {
                    return fact_panel(fact_rows(
                        request_timing_rows(
                            assistant.as_ref(),
                            anchor.as_ref(),
                            Some(&request),
                            false,
                            t,
                        ),
                        t,
                        cx,
                    ));
                }
                _ => {
                    let tool_calls = records
                        .iter()
                        .filter(|record| record.cell.kind == TrajectoryCellKind::Tool)
                        .count();
                    let subtool_calls = records
                        .iter()
                        .filter(|record| record.cell.kind == TrajectoryCellKind::Subtool)
                        .count();
                    let mut rows = vec![(
                        t.text("details.status"),
                        status_label(state, t),
                        state == RecordState::Error,
                    )];
                    if request.purpose == super::model::RequestPurpose::Compaction {
                        rows.push((
                            t.text("details.purpose"),
                            t.text("request.compactionPurpose"),
                            false,
                        ));
                    }
                    if let Some(provider) = request.provider.clone().or_else(|| {
                        request
                            .request_config
                            .as_ref()
                            .and_then(|config| config.get("provider"))
                            .and_then(JsonValue::as_str)
                            .map(str::to_string)
                    }) {
                        rows.push((t.text("details.provider"), provider, false));
                    }
                    if let Some(model_name) = request.model.clone().or_else(|| {
                        request
                            .request_config
                            .as_ref()
                            .and_then(|config| config.get("model"))
                            .and_then(JsonValue::as_str)
                            .map(str::to_string)
                    }) {
                        rows.push((t.text("details.model"), model_name, false));
                    }
                    rows.push((t.text("details.toolCalls"), tool_calls.to_string(), false));
                    if subtool_calls > 0 {
                        rows.push((
                            t.text("details.subtoolCalls"),
                            subtool_calls.to_string(),
                            false,
                        ));
                    }
                    if let Some(error) = request_error_message(&request, t) {
                        rows.push((
                            t.text(if state != RecordState::Error && request.retry.is_some() {
                                "details.lastAttemptError"
                            } else {
                                "details.error"
                            }),
                            error,
                            state == RecordState::Error,
                        ));
                    }
                    if let Some(retry) = request.retry {
                        rows.push((
                            t.text("details.retry"),
                            request.max_retries.map_or_else(
                                || retry.to_string(),
                                |maximum| {
                                    self.tp(
                                        "request.retryProgress",
                                        &[
                                            ("retry", &retry.to_string()),
                                            ("maximum", &maximum.to_string()),
                                        ],
                                    )
                                },
                            ),
                            false,
                        ));
                    }
                    if let Some(delay) = request.retry_delay_ms {
                        rows.push((
                            t.text("details.retryDelay"),
                            format_duration_ms(delay, t),
                            false,
                        ));
                    }
                    let mut facts = div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .pt(px(8.0))
                        .child(fact_rows(rows, t, cx));
                    let compaction = request.purpose == super::model::RequestPurpose::Compaction;
                    let result = if compaction {
                        self.all_records()
                            .into_iter()
                            .filter(|record| record.cell.kind == TrajectoryCellKind::Compacted)
                            .find(|record| {
                                request_key(record.turn, &record.group)
                                    == request_key(request.turn, &request.group)
                            })
                    } else {
                        assistant.clone()
                    };
                    if let Some(result) = result {
                        facts = facts.child(fact_row(
                            t.text("details.result"),
                            false,
                            jump_link(
                                "trajectory-request-result",
                                t.text(if compaction {
                                    "details.compacted"
                                } else {
                                    "details.assistantMessage"
                                }),
                                move |this, cx| this.open_record_summary(&result, cx),
                                cx,
                            ),
                            cx,
                        ));
                    }
                    let mut out = summary_body().child(facts.mb(px(-2.0)));
                    if let Some(options) = request.request_config.as_ref() {
                        let tree = self.json_tree_element(
                            format!(
                                "json:request-options-preview:{}",
                                request_identity(&request)
                            ),
                            options,
                            t.text("options.json"),
                            3,
                            JsonSlot::Preview,
                            cx,
                        );
                        out = out.child(self.overview_section(
                            "tab.options",
                            None,
                            |this, cx| this.activate_tab(DetailTab::Options, cx),
                            tree,
                            cx,
                        ));
                    }
                    let usage = request.usage.clone().or_else(|| {
                        assistant
                            .as_ref()
                            .and_then(|record| usage_from_assistant(&record.cell))
                    });
                    let usage = match &usage {
                        Some(usage) => preview_facts(usage_rows(usage, t, cx)),
                        None => preview_note(t.text("usage.notReported"), cx),
                    };
                    out = out.child(self.overview_section(
                        "tab.usage",
                        None,
                        |this, cx| this.activate_tab(DetailTab::Usage, cx),
                        usage,
                        cx,
                    ));
                    let timing = preview_facts(fact_rows(
                        request_timing_rows(
                            assistant.as_ref(),
                            anchor.as_ref(),
                            Some(&request),
                            true,
                            t,
                        ),
                        t,
                        cx,
                    ));
                    out = out.child(self.overview_section(
                        "tab.timing",
                        None,
                        |this, cx| this.activate_tab(DetailTab::Timing, cx),
                        timing,
                        cx,
                    ));
                    return out.into_any_element();
                }
            }
        }
        let Some(record) = selected else {
            return div().into_any_element();
        };
        if prompt_selected {
            let system = record
                .cell
                .prompt_detail
                .as_ref()
                .map(|prompt| json_str(prompt, "system").to_owned());
            let system = system.or(record.cell.system_prompt_detail.clone());
            match self.active_tab {
                DetailTab::Update => return self.system_prompt_update(&record, t, cx),
                DetailTab::SystemPrompt => {
                    let sections = record
                        .cell
                        .prompt_detail
                        .as_ref()
                        .and_then(|prompt| prompt.get("sections"))
                        .or(record.cell.system_sections_detail.as_ref())
                        .and_then(JsonValue::as_array);
                    // An update without text can leave other sources in force.
                    let empty = match sections {
                        Some(sections) => sections
                            .iter()
                            .all(|section| json_str(section, "text").is_empty()),
                        None => system.as_deref().is_none_or(str::is_empty),
                    };
                    return if empty {
                        no_payload(t.text("record.systemPromptMissing"), cx)
                    } else if let Some(sections) = sections {
                        let updated = model::delivered_incrementally(&record.cell);
                        effective_prompt_element(sections, updated, t, cx)
                    } else {
                        markdown_element(system.as_deref().unwrap_or_default(), false, t, cx)
                    };
                }
                DetailTab::Tools => {
                    return if record.cell.prompt_detail.is_some() {
                        self.tool_catalog(record.cell.prompt_detail.as_ref(), &record, t, cx)
                    } else {
                        no_payload(t.text("record.toolsUnavailable"), cx)
                    };
                }
                _ => {}
            }
        }
        match self.active_tab {
            DetailTab::Rendered => self.markdown_record_content(&record, true, false, t, cx),
            DetailTab::Raw => self.markdown_record_content(&record, false, false, t, cx),
            DetailTab::Source => {
                if let Some(source) = record.cell.message_source.as_ref() {
                    let data = if matches!(source, JsonValue::Object(_) | JsonValue::Array(_)) {
                        source.clone()
                    } else {
                        JsonValue::Object(dsh_ui_prelude::serde_json::Map::from_iter([(
                            "value".to_string(),
                            source.clone(),
                        )]))
                    };
                    self.json_tree_element(
                        format!("json:message-source:{}", trajectory_record_id(&record.cell)),
                        &data,
                        t.text("source.messageJson"),
                        12,
                        JsonSlot::Tab,
                        cx,
                    )
                } else {
                    no_payload(t.text("source.notRecorded"), cx)
                }
            }
            DetailTab::Input => {
                if code_program(&record.cell).is_some() {
                    self.program_input(&record, false, t, cx)
                } else {
                    record_payload(self, &record, "input", false, t, cx)
                }
            }
            DetailTab::Output => {
                if matches!(
                    record.cell.kind,
                    TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool
                ) {
                    let mut out = div().flex().flex_col().pt(px(8.0)).pb(px(12.0));
                    out = out.child(section_header(t.text("record.rawResult"), cx));
                    if let Some(seq) = record.cell.result_seq {
                        if let Some(value) = self.snapshot.live_results.get(&seq).cloned() {
                            out = out.child(self.json_tree_element(
                                format!("json:raw-result:{seq}"),
                                &value,
                                t.text("record.resultJson"),
                                12,
                                JsonSlot::Block,
                                cx,
                            ));
                        } else {
                            out = out.child(section_note(
                                if state_of(&record) == RecordState::Running {
                                    t.text("code.running")
                                } else {
                                    t.text("record.rawResultUnavailable")
                                },
                                cx,
                            ));
                        }
                    } else {
                        out = out.child(section_note(t.text("record.rawResultUnavailable"), cx));
                    }
                    out = out.child(div().flex_none().h(px(2.0)));
                    out = out.child(section_header(t.text("record.renderedResult"), cx));
                    out = out.child(if code_program(&record.cell).is_some() {
                        program_output(self, &record, false, t, cx)
                    } else {
                        record_payload_in(self, &record, "output", PayloadSlot::Section, t, cx)
                    });
                    out.into_any_element()
                } else {
                    record_payload(self, &record, "output", false, t, cx)
                }
            }
            DetailTab::Schema => record_schema(self, &record, false, t, cx),
            DetailTab::Timing => fact_panel(fact_rows(timing_rows(&record, false, t), t, cx)),
            _ => {
                let state = state_of(&record);
                if record.cell.kind == TrajectoryCellKind::Compacted {
                    let mut rows = vec![
                        (
                            t.text("details.status"),
                            status_label(state, t),
                            state == RecordState::Error,
                        ),
                        (
                            t.text("timing.duration"),
                            format_elapsed_seconds(record.cell.time_seconds, &t),
                            false,
                        ),
                        (t.text("usage.tokens"), "—".to_string(), false),
                    ];
                    let mut out =
                        summary_body().child(div().flex_none().pt(px(8.0)).child(fact_rows(
                            std::mem::take(&mut rows),
                            t,
                            cx,
                        )));
                    if record.cell.output_detail.is_some() {
                        let summary = self.markdown_record_content(&record, true, false, t, cx);
                        out = out.child(
                            div()
                                .id("trajectory-compacted-summary")
                                .mt(px(12.0))
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(summary),
                        );
                    }
                    return out.into_any_element();
                }
                let parents: ParentRecords = parent_records(&self.all_records(), &record);
                let mut facts = div().flex().flex_col().flex_none().pt(px(8.0));
                if let Some(source) = &record.cell.message_source {
                    facts = facts.child(fact_row(
                        t.text("details.source"),
                        false,
                        jump_link(
                            "trajectory-source",
                            message_source_label(source, t),
                            |this, cx| this.activate_tab(DetailTab::Source, cx),
                            cx,
                        ),
                        cx,
                    ));
                }
                let request = self.assistant_request(&record);
                facts = facts.children(self.hierarchy_row(&parents, request.as_ref(), t, cx));
                let mut rows = vec![(
                    t.text("details.status"),
                    status_label(state, t),
                    state == RecordState::Error,
                )];
                if record.cell.kind == TrajectoryCellKind::Message {
                    rows.extend(token_rows(&record.cell, t));
                }
                if matches!(
                    record.cell.kind,
                    TrajectoryCellKind::User | TrajectoryCellKind::Context
                ) {
                    rows.push((
                        t.text("timing.duration"),
                        format_elapsed_seconds(record.cell.time_seconds, &t),
                        false,
                    ));
                }
                facts = facts.child(fact_rows(rows, t, cx));
                let program = code_program(&record.cell);
                let mut out = summary_body();
                if let Some(program) = &program
                    && !program.description.is_empty()
                {
                    out = out.child(
                        div()
                            .flex_none()
                            .mb(px(-2.0))
                            .px(px(14.0))
                            .pt(px(8.0))
                            .pb(px(2.0))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .child(program.description.clone()),
                    );
                }
                out = out.child(facts.mb(px(-2.0)));
                if program.is_some() {
                    let input = self.program_input(&record, true, t, cx);
                    out = out.child(
                        div()
                            .id("trajectory-program-input")
                            .flex_initial()
                            .min_h(px(24.0))
                            .overflow_y_scroll()
                            .child(input),
                    );
                    let copy = record.cell.output_detail.clone().map(|output| {
                        self.copy_button("program-output", output, t.text("code.copyOutput"), cx)
                    });
                    let output = program_output(self, &record, true, t, cx);
                    out = out.child(self.overview_section(
                        "code.output",
                        copy,
                        |this, cx| this.activate_tab(DetailTab::Output, cx),
                        output,
                        cx,
                    ));
                } else if is_markdown_record(&record) {
                    let preview = self.markdown_record_content(&record, true, true, t, cx);
                    out = out.child(self.overview_section(
                        "tab.preview",
                        None,
                        |this, cx| this.activate_tab(DetailTab::Rendered, cx),
                        preview,
                        cx,
                    ));
                } else {
                    if record
                        .cell
                        .input_detail
                        .as_ref()
                        .is_some_and(|text| !text.is_empty())
                    {
                        let payload = record_payload(self, &record, "input", true, t, cx);
                        out = out.child(self.overview_section(
                            "tab.payload",
                            None,
                            |this, cx| this.activate_tab(DetailTab::Input, cx),
                            payload,
                            cx,
                        ));
                    }
                    if record
                        .cell
                        .output_detail
                        .as_ref()
                        .is_some_and(|text| !text.is_empty())
                    {
                        let result = record_payload(self, &record, "output", true, t, cx);
                        out = out.child(self.overview_section(
                            "tab.result",
                            None,
                            |this, cx| this.activate_tab(DetailTab::Output, cx),
                            result,
                            cx,
                        ));
                    }
                    let schema = record_schema(self, &record, true, t, cx);
                    out = out.child(self.overview_section(
                        "tab.schema",
                        None,
                        |this, cx| this.activate_tab(DetailTab::Schema, cx),
                        schema,
                        cx,
                    ));
                }
                if let Some((_, identity)) = request {
                    let timing = preview_facts(fact_rows(timing_rows(&record, true, t), t, cx));
                    out = out.child(self.overview_section(
                        "timing.request",
                        None,
                        move |this, cx| {
                            this.select_request(identity.clone(), DetailTab::Timing, cx);
                        },
                        timing,
                        cx,
                    ));
                }
                if matches!(
                    record.cell.kind,
                    TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool
                ) {
                    let timing = preview_facts(fact_rows(timing_rows(&record, true, t), t, cx));
                    out = out.child(self.overview_section(
                        "tab.timing",
                        None,
                        |this, cx| this.activate_tab(DetailTab::Timing, cx),
                        timing,
                        cx,
                    ));
                }
                out.into_any_element()
            }
        }
    }
}

/// Column of the Summary tab, whose sections share the height left by the facts.
fn summary_body() -> Div {
    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        // Between sections. The facts above them take it back.
        .gap(px(2.0))
}

/// A 12px or 11px chevron that darkens with its group.
fn hover_chevron(group: SharedString, size: f32, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .child(
            div()
                .absolute()
                .group_hover(group.clone(), |layer| layer.opacity(0.0))
                .child(
                    icon("chevron-right-outline")
                        .size(size)
                        .color(p.alias_label_caption),
                ),
        )
        .child(
            div()
                .absolute()
                .opacity(0.0)
                .group_hover(group, |layer| layer.opacity(1.0))
                .child(
                    icon("chevron-right-outline")
                        .size(size)
                        .color(p.alias_label_primary),
                ),
        )
}

/// A value of the facts list that leads to another record or tab.
fn jump_link(
    id: &'static str,
    label: String,
    open: impl Fn(&mut TrajectoryTable, &mut Context<TrajectoryTable>) + 'static,
    cx: &mut Context<TrajectoryTable>,
) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .child(
            div()
                .id(id)
                .group(id)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(1.0))
                .text_color(p.alias_label_secondary)
                .hover(|link| link.text_color(p.alias_label_primary))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    open(this, cx);
                    cx.stop_propagation();
                }))
                .child(label)
                .child(hover_chevron(SharedString::from(id), 11.0, cx)),
        )
        .into_any_element()
}

/// `.kindTag`: 10px capitals with 0.035em between them.
fn kind_tag(kind: TrajectoryCellKind, narrow: bool, t: Translator, cx: &App) -> Div {
    let (color, background) = kind_tag_colors(kind, cx);
    let tag = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(19.0))
        .rounded(px(4.0))
        .bg(background)
        .text_size(px(10.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color);
    if narrow {
        return tag
            .w(px(19.0))
            .justify_center()
            .child(kind_icon(kind, color));
    }
    let label = t.text(kind_label_key(kind));
    let tag = tag.px(px(6.0));
    if label.is_ascii() {
        tag.children(
            label
                .chars()
                .map(|letter| div().flex_none().mr(px(0.35)).child(letter.to_string())),
        )
    } else {
        tag.child(label)
    }
}

impl Render for TrajectoryTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        if !self.scroll_initialized && !self.snapshot.history_loading {
            self.scroll_initialized = true;
            self.follows_tail = true;
            self.table_scroll.scroll_to_bottom();
        } else if self.follows_tail {
            self.table_scroll.scroll_to_bottom();
        }
        self.apply_pending_scroll();
        let all_records = self.all_records();
        #[cfg(feature = "test-support")]
        crate::measurement::record(|counts| counts.ledger_inputs += all_records.len());
        let streaming = self.streaming_map();
        let request_groups = self.request_groups();
        let records: std::borrow::Cow<'_, [TableRecord]> = if self.snapshot.search_match_indexes.is_none()
            && self.snapshot.collapsed_turns.is_empty()
            && self.snapshot.collapsed_assistants.is_empty()
            && self.snapshot.collapsed_tools.is_empty()
        {
            std::borrow::Cow::Borrowed(&all_records)
        } else {
            std::borrow::Cow::Owned(project_records(
                &all_records, self.snapshot.search_match_indexes.as_ref(), &self.snapshot.collapsed_turns,
                &self.snapshot.collapsed_assistants, &self.snapshot.collapsed_tools, &request_groups, self.translator,
            ))
        };
        let request_boundaries = index_request_boundaries(&all_records, &request_groups);
        let request_numbers = index_request_numbers(Some(&self.snapshot.request_numbers));
        let request_runs = index_request_boundary_runs(&records, &request_groups);
        let selected_template = self.selected_record_id.as_deref().and_then(|id| {
            all_records.iter().find(|record| trajectory_record_id(&record.cell) == id)
        });
        let selected_index = selected_template.map(|record| record.cell.index);
        let selected = selected_template.map(|record| self.current_record(record, &streaming));
        let selected_request_info = self.selected_request_info();
        let active_turn = selected_request_info
            .as_ref()
            .and_then(|request| request.turn)
            .or_else(|| selected.as_ref().and_then(|record| record.turn));
        let active_section = if let Some(request) = &selected_request_info {
            all_records.iter().find(|record| record.turn == request.turn && record.group == request.group).map(|record| record.section)
        } else {
            selected.as_ref().map(|record| record.section)
        };

        let virtualization_enabled =
            self.snapshot.has_older_records || records.len() > VIRTUALIZATION_THRESHOLD;
        let viewport = f32::from(self.table_scroll.bounds().size.height).max(1.0);
        let scroll_top = -f32::from(self.table_scroll.offset().y);
        let mut row_entries: Vec<(TableRecord, usize, bool)> = Vec::new();
        if virtualization_enabled {
            let virtual_rows = dsh_client_ui_core::trajectory::trajectory_virtual_spans(records.iter()
                .map(|record| (record.cell.request_only, record.collapsed_summary_kind.is_some())));
            let mut offsets = Vec::with_capacity(virtual_rows.len() + 1);
            let mut acc = 0.0f32;
            offsets.push(0.0);
            for (_, height) in &virtual_rows {
                acc += height;
                offsets.push(acc);
            }
            let overscan_px = VIRTUAL_OVERSCAN_ROWS as f32 * 30.0;
            let scroll_margin = if self.snapshot.has_older_records {
                HISTORY_LOAD_ROW_HEIGHT_PX
            } else {
                0.0
            };
            let virtual_scroll_top = (scroll_top - scroll_margin).max(0.0);
            let start_y = (virtual_scroll_top - overscan_px).max(0.0);
            let end_y = virtual_scroll_top + viewport + overscan_px;
            let start = offsets
                .partition_point(|offset| *offset < start_y)
                .saturating_sub(1);
            let end = offsets
                .partition_point(|offset| *offset <= end_y)
                .min(virtual_rows.len());
            if start > 0 {
                row_entries.push((
                    TableRecord {
                        turn: None,
                        section: usize::MAX,
                        group: String::new(),
                        group_start: false,
                        turn_start: false,
                        cell: TrajectoryCellProps::new(
                            0,
                            TrajectoryCellKind::System,
                            String::new(),
                        ),
                        turn_end: false,
                        collapsed_summary: Some(format!("__spacer_top_{}", offsets[start])),
                        collapsed_summary_kind: None,
                    },
                    0,
                    false,
                ));
            }
            for (span, _) in &virtual_rows[start..end] {
                for index in span.clone() {
                    let original = &records[index];
                    let terminal = original.cell.request_only && index + 1 == span.end;
                    row_entries.push((
                        self.current_record(original, &streaming),
                        index,
                        terminal,
                    ));
                }
            }
            let total = offsets.last().copied().unwrap_or(0.0);
            let bottom = (total - offsets[end]).max(0.0);
            if bottom > 0.0 {
                row_entries.push((
                    TableRecord {
                        turn: None,
                        section: usize::MAX - 1,
                        group: String::new(),
                        group_start: false,
                        turn_start: false,
                        cell: TrajectoryCellProps::new(
                            0,
                            TrajectoryCellKind::System,
                            String::new(),
                        ),
                        turn_end: false,
                        collapsed_summary: Some(format!("__spacer_bottom_{bottom}")),
                        collapsed_summary_kind: None,
                    },
                    0,
                    false,
                ));
            }
        } else {
            let len = records.len();
            row_entries = records
                .iter()
                .enumerate()
                .map(|(position, record)| {
                    (
                        self.current_record(record, &streaming),
                        position,
                        record.cell.request_only && position + 1 == len,
                    )
                })
                .collect();
        }

        let mut ledger = div().flex().flex_col().w_full();
        if (self.snapshot.history_loading || !self.scroll_initialized) && !self.quiet {
            ledger = ledger.child(
                div()
                    .debug_selector(|| "trajectory-loading".into())
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .h(px(30.0))
                    .border_b(hairline())
                    .border_color(p.alias_border_l2)
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(state_dot(RecordState::Running, cx))
                    .child(self.t("history.loadingTrajectory")),
            );
        }
        if self.snapshot.has_older_records {
            let busy = self.snapshot.older_history_loading || self.older_requested;
            ledger = ledger.child(
                div()
                    .id("trajectory-load-older")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .h(px(29.0))
                    .cursor_pointer()
                    .border_b(hairline())
                    .border_color(p.alias_border_l1)
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .hover(|el| {
                        el.bg(p.alias_interactive_bg_hover)
                            .text_color(p.alias_label_primary)
                    })
                    .when(busy, |el| el.opacity(0.65).cursor_default())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.older_requested {
                            this.older_requested = true;
                            cx.emit(TrajectoryTableEvent::LoadOlder);
                        }
                    }))
                    .when(busy, |el| el.child(state_dot(RecordState::Running, cx)))
                    .child(if busy {
                        self.t("history.loadingEarlier")
                    } else {
                        self.t("history.loadEarlier")
                    }),
            );
        }
        let timeline_focus_indexes = self.snapshot.timeline_focus_indexes.clone();
        for (record, position, terminal) in row_entries {
            if record.section == usize::MAX || record.section == usize::MAX - 1 {
                if let Some(height_text) = &record.collapsed_summary {
                    let prefix = if record.section == usize::MAX {
                        "__spacer_top_"
                    } else {
                        "__spacer_bottom_"
                    };
                    let height = height_text
                        .strip_prefix(prefix)
                        .and_then(|value| value.parse::<f32>().ok())
                        .unwrap_or(0.0);
                    ledger = ledger.child(div().h(px(height)).flex_none());
                }
                continue;
            }
            let row = self.row(
                record,
                position,
                terminal,
                selected_index,
                active_turn,
                active_section,
                &request_boundaries,
                &request_numbers,
                &request_runs,
                timeline_focus_indexes.as_ref(),
                window,
                cx,
            );
            #[cfg(feature = "test-support")]
            if crate::measurement::active() {
                crate::measurement::record(|counts| counts.ledger_built += 1);
                ledger = ledger.child(div().relative().flex_none().child(row).child(canvas(
                    |_, _, _| (),
                    |bounds, (), window, _| {
                        let clip = window.content_mask().bounds;
                        let visible = bounds.bottom() > clip.top() && bounds.top() < clip.bottom();
                        crate::measurement::record(|counts| {
                            counts.ledger_painted += 1;
                            counts.ledger_in_clip += usize::from(visible);
                        });
                    },
                ).absolute().top_0().left_0().size_full()));
                continue;
            }
            ledger = ledger.child(row);
        }

        let scroller = div()
            .id("trajectory-table-scroll")
            .debug_selector(|| "trajectory-table-scroll".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.table_scroll)
            .on_scroll_wheel(cx.listener(|this, _, _, cx| {
                this.apply_scroll_tail_state(cx);
                cx.notify();
            }))
            .on_click(cx.listener(|this, _, _, cx| this.clear_all_selections(cx)))
            .child(ledger)
            .child(div().flex_none().h(px(self.snapshot.bottom_clearance)));

        let prompt_selected = selected.as_ref().is_some_and(|record| {
            record.cell.kind == TrajectoryCellKind::System
                && (record.cell.prompt_detail.is_some()
                    || record.cell.system_prompt_detail.is_some())
        });
        let inspecting = selected_request_info.is_some() || prompt_selected || selected.is_some();
        let mut root = div()
            .id("trajectory-table")
            .relative()
            .flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(p.alias_bg_layer_1)
            .text_color(p.alias_label_primary)
            .track_focus(&self.focus_handle)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.details_drag = None;
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if !event.dragging() {
                    this.details_drag = None;
                    return;
                }
                if let Some(drag) = this.details_drag {
                    let next = clamp_details_width(
                        drag.start_width + drag.start_x - f32::from(event.position.x),
                        drag.split_width,
                    );
                    this.details_width = Some(next);
                    this.tool_request_offset = Some(
                        drag.start_tool_request_offset
                            + (next - drag.start_width) * super::model::TOOL_REQUEST_SHARE,
                    );
                    cx.notify();
                }
            }))
            .when(!(self.inspector_covers() && inspecting), |root| root.child(scroller))
            .child({
                let table = cx.weak_entity();
                canvas(
                    move |bounds, window, cx| {
                        let width = f32::from(bounds.size.width);
                        window.defer(cx, move |_, cx| {
                            let _ = table.update(cx, |table, cx| {
                                if (table.split_width - width).abs() > 0.5 {
                                    table.split_width = width;
                                    cx.notify();
                                }
                            });
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            });

        if inspecting {
            let viewport_width = self.split_width;
            let width = self.inspector_width();
            let tabs: Vec<DetailTabItem> = if let Some(request) = &selected_request_info {
                REQUEST_TABS
                    .iter()
                    .copied()
                    .filter(|tab| tab.id != DetailTab::Options || request.request_config.is_some())
                    .collect()
            } else {
                selected.as_ref().map(detail_tabs).unwrap_or_default()
            };
            let content = self.detail_content(
                selected.clone(),
                selected_request_info.clone(),
                prompt_selected,
                cx,
            );
            let split_width = viewport_width;
            let current_offset = self.tool_request_offset.unwrap_or_else(|| {
                split_width * super::model::TOOL_REQUEST_SHARE
                    - default_tool_request_width(split_width)
            });
            let details = div()
                .debug_selector(|| "trajectory-details".into())
                .relative()
                .flex()
                .flex_none()
                .flex_col()
                .w(px(width))
                .min_h_0()
                .when(!self.inspector_covers(), |details| details.border_l(hairline()))
                .border_color(p.alias_border_l2)
                .bg(p.alias_bg_layer_1)
                .children((!self.inspector_covers()).then(|| {
                    div()
                        .id("trajectory-details-resize")
                        .absolute()
                        .left(px(-4.0))
                        .top_0()
                        .bottom_0()
                        .w(px(8.0))
                        .cursor(CursorStyle::ResizeLeftRight)
                        .tab_index(0)
                        .focus_ring(cx)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.details_drag = Some(DetailsResizeDrag {
                                    start_x: f32::from(event.position.x),
                                    start_width: width,
                                    split_width,
                                    start_tool_request_offset: current_offset,
                                });
                                cx.stop_propagation();
                            }),
                        )
                        .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                            if event.click_count() == 2 {
                                this.details_width = None;
                                this.tool_request_offset = None;
                                cx.notify();
                            }
                        }))
                        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                            let direction = match event.keystroke.key.as_str() {
                                "left" => 1.0,
                                "right" => -1.0,
                                _ => return,
                            };
                            let current = this.details_width.unwrap_or(width);
                            let next = clamp_details_width(
                                current + direction * DETAILS_RESIZE_STEP,
                                split_width,
                            );
                            this.details_width = Some(next);
                            this.tool_request_offset = Some(
                                current_offset
                                    + (next - current) * super::model::TOOL_REQUEST_SHARE,
                            );
                            window.prevent_default();
                            cx.notify();
                        }))
                }))
                .child(self.detail_header(
                    selected.as_ref(),
                    selected_request_info.as_ref(),
                    prompt_selected,
                    cx,
                ))
                .child(self.detail_tabs_row(&tabs, cx))
                .child(
                    div()
                        .id("trajectory-detail-panel")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .map(|panel| {
                            // Summary sections scroll by themselves.
                            if self.active_tab == DetailTab::Overview {
                                panel
                                    .overflow_hidden()
                                    .pb(px(self.snapshot.bottom_clearance + 12.0))
                                    .child(content)
                            } else {
                                panel
                                    .overflow_y_scroll()
                                    .track_scroll(&self.detail_scroll)
                                    .child(div().flex_none().child(content))
                                    .child(div().flex_none().h(px(self.snapshot.bottom_clearance)))
                            }
                        }),
                );
            root = root.child(details);
        }
        root
    }
}
