//! The composed trajectory tab surface, ported from `TrajectoryView.tsx`.
//!
//! The oracle wires three controlled children — toolbar, timeline, ledger —
//! through one React component's state cluster. The native port is one GPUI
//! entity owning the same state, pushing derived snapshots into the three
//! child entities and reducing their events back into the exact oracle
//! transitions. Session projection and history paging stay host-owned through
//! [`TrajectoryViewInput`] and [`TrajectoryViewEvent`], matching the oracle's
//! injected `loadOlder`/`setActualDuration` seam.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{Bounds, Context, Entity, EventEmitter, Pixels, Render, Subscription, Window, canvas, div};

use crate::units::u132a::{
    TrajectorySearchIndex, TrajectoryTurnModel, Translator, trajectory_record_id,
    trajectory_timeline_focus_indexes,
};
use crate::units::u136b::{InspectTarget,
    RecordTarget, TrajectoryRequestNumber, TrajectoryTable, TrajectoryTableEvent,
};
use crate::units::u140b::{
    BoolAction, TextAction, TrajectoryToolbarProps, TrajectoryToolbarView, UiAction,
};

use super::timeline_view::{
    TrajectoryTimelineEvent, TrajectoryTimelineSnapshot, TrajectoryTimelineView,
};
use super::view_state::{TrajectoryViewState, timeline_mode};

/// Host-owned inputs of the composed surface. Mirrors the session-bound
/// derivation feeding `TrajectoryView`'s props: the finalized+streaming turn
/// layout already composed by the host's snapshot builder.
#[derive(Clone, Debug, Default)]
pub struct TrajectoryViewInput {
    /// The complete turn layout (finalized records plus the streaming partial,
    /// composed like `timelineTurns` in the oracle).
    pub turns: Vec<TrajectoryTurnModel>,
    /// The partial turn layout in search form (`partialSearchTurns`).
    pub partial_search_turns: Vec<TrajectoryTurnModel>,
    /// Loaded provider requests; numbers are session-wide only with a complete prefix.
    pub request_numbers: Vec<TrajectoryRequestNumber>,
    /// Default wrapping of expanded strings.
    pub string_wrapping: bool,
    /// Whether the duration preference is actual durations.
    pub actual_duration: bool,
    /// Whether earlier history exists beyond the loaded prefix.
    pub has_older_records: bool,
    /// Whether the initial history page is loading.
    pub history_loading: bool,
    /// Whether an earlier-history page load is in flight.
    pub older_history_loading: bool,
    /// Space the ledger keeps free at its end for a composer floating over it.
    pub bottom_clearance: f32,
    /// First resident record seq for history paging.
    pub history_start_seq: Option<u64>,
}

/// Outbound effects the host must perform, mirroring the injected callbacks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TrajectoryViewEvent {
    /// `setActualDuration`.
    ActualDurationChanged(bool),
    /// The default wrapping of expanded strings changed.
    StringWrappingChanged(bool),
    /// `loadOlder` gesture (timeline truncation control or ledger threshold).
    LoadOlder,
}

/// The composed trajectory tab: toolbar + timeline swimlane + ledger table.
pub struct TrajectoryView {
    input: TrajectoryViewInput,
    state: TrajectoryViewState,
    search_index: TrajectorySearchIndex,
    search_revision: u64,
    selection_generation: u64,
    focus_generation: u64,
    pending_selection: Option<u32>,
    pending_focus: Option<u32>,
    inspect_target: Option<InspectTarget>,
    translator: Translator,
    ledger_place: Rc<Cell<Bounds<Pixels>>>,
    toolbar: Entity<TrajectoryToolbarView>,
    timeline: Entity<TrajectoryTimelineView>,
    table: Entity<TrajectoryTable>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TrajectoryViewEvent> for TrajectoryView {}

impl TrajectoryView {
    /// Compose the surface for one translator. `table` is created by the
    /// caller because its constructor is parameterized by locale; the view
    /// adopts it and drives its snapshot.
    pub fn new(
        translator: Translator,
        toolbar: Entity<TrajectoryToolbarView>,
        timeline: Entity<TrajectoryTimelineView>,
        table: Entity<TrajectoryTable>,
        cx: &mut Context<Self>,
    ) -> Self {
        let timeline_subscription =
            cx.subscribe(&timeline, |this, _, event: &TrajectoryTimelineEvent, cx| {
                match *event {
                    TrajectoryTimelineEvent::RangeChange(range) => {
                        this.state.timeline_selection = range;
                    }
                    TrajectoryTimelineEvent::RecordSelect(index) => {
                        this.state.timeline_record_selected(index);
                        this.request_selection(index);
                    }
                    TrajectoryTimelineEvent::RecordFocus(index) => {
                        this.request_focus(index);
                    }
                    TrajectoryTimelineEvent::LoadEarlier => {
                        cx.emit(TrajectoryViewEvent::LoadOlder);
                    }
                }
                this.refresh_children(cx);
                cx.notify();
            });
        let table_subscription =
            cx.subscribe(&table, |this, _, event: &TrajectoryTableEvent, cx| {
                match event {
                    TrajectoryTableEvent::SelectedIndexChanged(index) => {
                        this.state.selected_index = *index;
                    }
                    TrajectoryTableEvent::RecordSelect(index) => {
                        let focus = this.focus_indexes();
                        this.state.record_selected(*index, focus.as_ref());
                    }
                    TrajectoryTableEvent::LoadOlder => {
                        cx.emit(TrajectoryViewEvent::LoadOlder);
                    }
                    TrajectoryTableEvent::ClearSelection => {
                        this.state.timeline_selection = None;
                    }
                    TrajectoryTableEvent::ToggleTurn(turn) => {
                        this.state.toggle_turn(*turn);
                    }
                    TrajectoryTableEvent::ToggleAssistant(id) => {
                        this.state.toggle_assistant(id);
                    }
                    TrajectoryTableEvent::ToggleTool(id) => {
                        this.state.toggle_tool(id);
                    }
                    TrajectoryTableEvent::InspectApplied => this.inspect_target = None,
                    TrajectoryTableEvent::StringWrappingDefaultChanged(wrapping) => {
                        this.input.string_wrapping = *wrapping;
                        cx.emit(TrajectoryViewEvent::StringWrappingChanged(*wrapping));
                    }
                }
                this.refresh_children(cx);
                cx.notify();
            });
        let mut view = Self {
            input: TrajectoryViewInput::default(),
            state: TrajectoryViewState::default(),
            search_index: TrajectorySearchIndex::default(),
            search_revision: 0,
            selection_generation: 0,
            focus_generation: 0,
            pending_selection: None,
            pending_focus: None,
            inspect_target: None,
            translator,
            ledger_place: Rc::default(),
            toolbar,
            timeline,
            table,
            _subscriptions: vec![timeline_subscription, table_subscription],
        };
        view.refresh_children(cx);
        view
    }

    /// Toolbar properties before the view's first snapshot replaces them.
    pub fn idle_toolbar(translator: Translator) -> TrajectoryToolbarProps {
        let flag: BoolAction = Rc::new(|_, _, _| {});
        let press: UiAction = Rc::new(|_, _| {});
        TrajectoryToolbarProps {
            actual_duration: false,
            on_actual_duration_change: flag.clone(),
            actual_time: false,
            on_actual_time_change: flag,
            all_turns_collapsed: false,
            on_toggle_all_turns: press.clone(),
            all_assistants_collapsed: false,
            on_toggle_all_assistants: press.clone(),
            all_sub_calls_collapsed: false,
            on_toggle_all_sub_calls: press,
            search_query: String::new(),
            on_search_query_change: Rc::new(|_, _, _| {}),
            translator,
        }
    }

    /// Replace the host-owned inputs, re-deriving every child snapshot.
    pub fn update_input(&mut self, input: TrajectoryViewInput, cx: &mut Context<Self>) {
        let layouts_changed = input.turns != self.input.turns
            || input.partial_search_turns != self.input.partial_search_turns;
        if layouts_changed && self.input.history_start_seq != input.history_start_seq
            && let Some(selected) = self.state.selected_index
        {
            let mut old = self.input.turns.iter().flat_map(|turn| &turn.groups).flat_map(|group| &group.cells);
            let mut next = input.turns.iter().flat_map(|turn| &turn.groups).flat_map(|group| &group.cells);
            self.state.selected_index = old.find(|cell| cell.index == selected)
                .map(trajectory_record_id)
                .and_then(|id| next.find(|cell| trajectory_record_id(cell) == id))
                .map(|cell| cell.index);
        }
        self.input = input;
        if layouts_changed && self.search_index.update(&self.search_layouts()) {
            self.search_revision += 1;
        }
        self.refresh_children(cx);
        cx.notify();
    }

    /// Leave out the captions for loading and for missing timing.
    pub fn set_quiet(&mut self, quiet: bool, cx: &mut Context<Self>) {
        self.timeline.update(cx, |timeline, cx| timeline.set_quiet(quiet, cx));
        self.table.update(cx, |table, cx| table.set_quiet(quiet, cx));
    }

    /// See [`TrajectoryTable::set_bottom_clearance`].
    pub fn set_bottom_clearance(&mut self, clearance: f32, cx: &mut Context<Self>) {
        self.input.bottom_clearance = clearance;
        self.table.update(cx, |table, cx| table.set_bottom_clearance(clearance, cx));
    }

    /// Where the ledger was laid out last.
    pub fn ledger_place(&self) -> Rc<Cell<Bounds<Pixels>>> {
        self.ledger_place.clone()
    }

    /// Select the record of one tool call as soon as it is loaded.
    pub fn inspect(&mut self, target: InspectTarget, cx: &mut Context<Self>) {
        self.inspect_target = Some(target);
        self.refresh_children(cx);
        cx.notify();
    }

    /// The current interaction state, for hosts persisting viewing state.
    pub fn state(&self) -> &TrajectoryViewState {
        &self.state
    }

    fn search_layouts(&self) -> Vec<Vec<TrajectoryTurnModel>> {
        vec![
            self.input.turns.clone(),
            self.input.partial_search_turns.clone(),
        ]
    }

    fn request_selection(&mut self, index: u32) {
        self.selection_generation += 1;
        self.pending_selection = Some(index);
    }

    fn request_focus(&mut self, index: u32) {
        self.focus_generation += 1;
        self.pending_focus = Some(index);
    }

    fn search_match_indexes(&self) -> Option<BTreeSet<u32>> {
        let ids = self.search_index.search(&self.state.search_query)?;
        let mut indexes = BTreeSet::new();
        for turns in [&self.input.turns, &self.input.partial_search_turns] {
            for turn in turns {
                for group in &turn.groups {
                    for cell in &group.cells {
                        if ids.contains(&trajectory_record_id(cell)) {
                            indexes.insert(cell.index);
                        }
                    }
                }
            }
        }
        Some(indexes)
    }

    fn mode(&self) -> crate::units::u132a::TrajectoryTimelineMode {
        timeline_mode(self.input.actual_duration, self.state.actual_time)
    }

    fn focus_indexes(&self) -> Option<BTreeSet<u32>> {
        let range = self.state.timeline_selection?;
        Some(
            trajectory_timeline_focus_indexes(&self.input.turns, &range, self.mode())
                .into_iter()
                .collect(),
        )
    }

    /// Push the derived snapshots into the three children. Every derivation
    /// matches the memoized values in `TrajectoryView.tsx`.
    fn refresh_children(&mut self, cx: &mut Context<Self>) {
        let turns = self.input.turns.clone();
        let translator = self.translator.clone();

        // Toolbar: exact pressed-state derivation and toggle transitions.
        let state = self.state.clone();
        let input_turns = turns.clone();
        let toolbar_props = {
            TrajectoryToolbarProps {
                actual_duration: self.input.actual_duration,
                on_actual_duration_change: self.actual_duration_action(cx),
                actual_time: self.state.actual_time,
                on_actual_time_change: self.actual_time_action(cx),
                all_turns_collapsed: state.all_turns_collapsed(&input_turns),
                on_toggle_all_turns: self.toggle_action(ToggleKind::Turns, cx),
                all_assistants_collapsed: state.all_assistants_collapsed(&input_turns),
                on_toggle_all_assistants: self.toggle_action(ToggleKind::Assistants, cx),
                all_sub_calls_collapsed: state.all_sub_calls_collapsed(&input_turns),
                on_toggle_all_sub_calls: self.toggle_action(ToggleKind::SubCalls, cx),
                search_query: state.search_query.clone(),
                on_search_query_change: self.search_action(cx),
                translator: translator.clone(),
            }
        };
        self.toolbar.update(cx, |toolbar, cx| {
            toolbar.update(toolbar_props, cx);
        });

        // Timeline.
        let focus = self.focus_indexes();
        let search_matches = self.search_match_indexes();
        self.timeline.update(cx, |timeline, cx| {
            timeline.update_snapshot(
                TrajectoryTimelineSnapshot {
                    turns: turns.clone(),
                    mode: self.mode(),
                    range: self.state.timeline_selection,
                    has_earlier_records: self.input.has_older_records,
                    selected_index: self.state.selected_index,
                    search_match_indexes: search_matches.clone(),
                    loading_earlier: self.input.older_history_loading,
                },
                cx,
            );
        });

        // Ledger table.
        let streaming_cells = self
            .input
            .partial_search_turns
            .iter()
            .flat_map(|turn| turn.groups.iter())
            .flat_map(|group| group.cells.clone())
            .collect();
        let record_selection = self.pending_selection.take().map(|index| RecordTarget {
            generation: self.selection_generation,
            index,
        });
        let record_focus = self.pending_focus.take().map(|index| RecordTarget {
            generation: self.focus_generation,
            index,
        });
        let mut snapshot = self.table.read(cx).snapshot().clone();
        snapshot.turns = turns;
        snapshot.streaming_cells = streaming_cells;
        snapshot.request_numbers = self.input.request_numbers.clone();
        snapshot.bottom_clearance = self.input.bottom_clearance;
        snapshot.string_wrapping_default = self.input.string_wrapping;
        snapshot.inspect_target = self.inspect_target.clone();
        snapshot.timeline_focus_indexes = focus;
        snapshot.search_match_indexes = search_matches;
        snapshot.history_loading = self.input.history_loading;
        snapshot.older_history_loading = self.input.older_history_loading;
        snapshot.history_start_seq = self.input.history_start_seq;
        snapshot.has_older_records = self.input.has_older_records;
        snapshot.collapsed_turns = self.state.collapsed_turns.clone();
        snapshot.collapsed_assistants = self.state.collapsed_assistants.clone();
        snapshot.collapsed_tools = self.state.collapsed_tools.clone();
        if let Some(selection) = record_selection {
            snapshot.record_selection = Some(selection);
        }
        if let Some(focus_target) = record_focus {
            snapshot.record_focus = Some(focus_target);
        }
        self.table.update(cx, |table, cx| {
            table.update_snapshot(snapshot, cx);
        });
    }

    fn actual_duration_action(&self, cx: &mut Context<Self>) -> BoolAction {
        let entity = cx.entity().downgrade();
        Rc::new(move |next, _, cx| {
            entity
                .update(cx, |view, cx| {
                    view.input.actual_duration = next;
                    view.state.actual_duration_changed();
                    cx.emit(TrajectoryViewEvent::ActualDurationChanged(next));
                    view.refresh_children(cx);
                    cx.notify();
                })
                .ok();
        })
    }

    fn actual_time_action(&self, cx: &mut Context<Self>) -> BoolAction {
        let entity = cx.entity().downgrade();
        Rc::new(move |next, _, cx| {
            entity
                .update(cx, |view, cx| {
                    view.state.actual_time = next;
                    view.state.timeline_selection = None;
                    view.refresh_children(cx);
                    cx.notify();
                })
                .ok();
        })
    }

    fn toggle_action(&self, kind: ToggleKind, cx: &mut Context<Self>) -> UiAction {
        let entity = cx.entity().downgrade();
        Rc::new(move |_, cx| {
            entity
                .update(cx, |view, cx| {
                    match kind {
                        ToggleKind::Turns => {
                            let turns = view.input.turns.clone();
                            view.state.toggle_all_turns(&turns);
                        }
                        ToggleKind::Assistants => {
                            let turns = view.input.turns.clone();
                            view.state.toggle_all_assistants(&turns);
                        }
                        ToggleKind::SubCalls => {
                            let turns = view.input.turns.clone();
                            view.state.toggle_all_sub_calls(&turns);
                        }
                    }
                    view.refresh_children(cx);
                    cx.notify();
                })
                .ok();
        })
    }

    fn search_action(&self, cx: &mut Context<Self>) -> TextAction {
        let entity = cx.entity().downgrade();
        Rc::new(move |query, _, cx| {
            entity
                .update(cx, |view, cx| {
                    view.state.search_query = query;
                    view.refresh_children(cx);
                    cx.notify();
                })
                .ok();
        })
    }
}

#[derive(Clone, Copy)]
enum ToggleKind {
    Turns,
    Assistants,
    SubCalls,
}

impl Render for TrajectoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        let place = self.ledger_place.clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(palette.alias_bg_layer_1)
            .text_color(palette.alias_label_primary)
            // The filters and the chart belong to the ledger.
            .when(!self.table.read(cx).ledger_covered(), |view| {
                view.child(self.toolbar.clone()).child(self.timeline.clone())
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.table.clone())
                    .child(
                        canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .inset_0(),
                    ),
            )
    }
}
