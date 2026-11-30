//! Trajectory tab: the oracle toolbar, timeline and ledger over the shared
//! `ui-trajectory` model and views.
//!
//! The tab opens its own `session/follow` subscription while it is active and
//! drops it, with the retained events, when the Chat tab returns, so the chat
//! transcript keeps its bounded memory. Events become a layout input exactly
//! as the native client derives it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use dsh_client_ui_trajectory::units::u132a::event_projection::AssistantBlock;
use dsh_client_ui_trajectory::units::u132a::facade::{
    AssistantMessageNode, AssistantTiming, ConversationLocation, ConversationNode, InputNode,
    InputNodeKind, PartialAssistant, RunningToolCall, RunningToolCallPhase, SystemPromptNode,
    ToolCallRef, ToolError, ToolResultNode, TrajectoryLayoutInput,
};
use dsh_client_ui_trajectory::units::u132a::layout::derive_trajectory_layout;
use dsh_client_ui_trajectory::units::u132a::{TrajectoryLocale, TrajectoryTurnModel, Translator};
use dsh_client_ui_trajectory::units::u136b::model::flatten_records;
use dsh_client_ui_trajectory::units::u136b::{
    RecordTarget, TrajectoryTable, TrajectoryTableEvent, TrajectoryTableSnapshot,
};
use dsh_client_ui_trajectory::units::u140b::{
    TrajectorySearchIndex, TrajectoryTimelineMode, TrajectoryToolbarProps, TrajectoryToolbarView,
    derive_trajectory_timeline, style::srgb_mix, trajectory_record_id,
};
use dsh_ui_prelude::{ActiveTheme, Locale, locale::Catalog};
use gpui::{AnyElement, App, Context, Entity, Subscription, Window, div, prelude::*, px, relative};
use serde_json::{Value, json};

use super::Hero;
use crate::transport::Mux;

const FOLLOW: &str = "session/follow";
/// Messages in the trajectory snapshot; older history is outside the window.
const MAX_MESSAGES: u64 = 400;
/// Lane labels and plot height from `TrajectoryTimeline.module.css`.
const PLOT_HEIGHT: f32 = 50.0;
const LABEL_WIDTH: f32 = 44.0;
const LANE_PITCH: f32 = 14.0;
const SPAN_HEIGHT: f32 = 8.0;

/// One session event as the follow stream delivers it.
struct RawEvent {
    event_type: String,
    seq: u64,
    time: f64,
    data: Value,
    surface_op: Option<String>,
}

impl RawEvent {
    fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            event_type: value.get("type")?.as_str()?.to_owned(),
            seq: value.get("seq")?.as_u64()?,
            time: value
                .get("time")
                .and_then(Value::as_f64)
                .unwrap_or_default(),
            data: value.get("data").cloned().unwrap_or(Value::Null),
            surface_op: value
                .get("surfaceOp")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

/// Open trajectory tab state.
pub(super) struct Trajectory {
    table: Entity<TrajectoryTable>,
    toolbar: Entity<TrajectoryToolbarView>,
    events: Vec<RawEvent>,
    turns: Vec<TrajectoryTurnModel>,
    search: TrajectorySearchIndex,
    query: String,
    actual_duration: bool,
    actual_time: bool,
    collapsed_turns: BTreeSet<u32>,
    collapsed_assistants: BTreeSet<String>,
    collapsed_tools: BTreeSet<String>,
    selection: Option<RecordTarget>,
    generation: u64,
    loading: bool,
    _mux: Option<Mux>,
    _events: Subscription,
}

fn locale_of(cx: &App) -> TrajectoryLocale {
    match cx.global::<Catalog>().locale() {
        Locale::Zh => TrajectoryLocale::Zh,
        Locale::Ja => TrajectoryLocale::Ja,
        Locale::Es => TrajectoryLocale::Es,
        Locale::Fr => TrajectoryLocale::Fr,
        Locale::De => TrajectoryLocale::De,
        Locale::Ru => TrajectoryLocale::Ru,
        Locale::Pt => TrajectoryLocale::Pt,
        _ => TrajectoryLocale::En,
    }
}

fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn input_kind(event: &RawEvent) -> Option<InputNodeKind> {
    match event.event_type.as_str() {
        // Runtime-injected user messages (runtime context, skill catalog,
        // time context) are context inputs; only typed prompts are user.
        "user/message"
            if event
                .data
                .get("source")
                .and_then(|source| source.get("kind"))
                .and_then(Value::as_str)
                .is_some_and(|kind| kind != "user") =>
        {
            Some(InputNodeKind::Context)
        }
        "user/message" => Some(InputNodeKind::User),
        "user/steering" | "steering" => Some(InputNodeKind::Steering),
        "context/inject" | "context/injection" | "system/inject" => Some(InputNodeKind::Context),
        _ => None,
    }
}

fn assistant_block(block: &Value) -> AssistantBlock {
    let text = || text_of(block.get("text"));
    match block.get("type").and_then(Value::as_str) {
        Some("text") => AssistantBlock::Text { text: text() },
        Some("reasoning") => AssistantBlock::Reasoning { text: text() },
        Some("image") => AssistantBlock::Image {
            attachment: block.get("attachment").cloned().unwrap_or(Value::Null),
        },
        Some("tool-call" | "tool_call") => AssistantBlock::ToolCall {
            call_id: text_of(
                block
                    .get("id")
                    .or_else(|| block.get("callId"))
                    .or_else(|| block.get("call_id")),
            ),
            name: text_of(block.get("name")),
            args_raw: text_of(
                block
                    .get("arguments")
                    .or_else(|| block.get("args"))
                    .or_else(|| block.get("argsRaw")),
            ),
        },
        _ => AssistantBlock::Other(block.clone()),
    }
}

/// Session events to the shared layout input, mirroring the native client.
fn layout_input(events: &[RawEvent]) -> TrajectoryLayoutInput {
    let mut system_prompts = Vec::new();
    let mut nodes = Vec::new();
    let mut event_locations = HashMap::new();
    let mut running_calls: Vec<RunningToolCall> = Vec::new();
    let mut partial_blocks: BTreeMap<(u32, u32, usize), AssistantBlock> = BTreeMap::new();
    let mut partial_key: Option<(u32, u32)> = None;
    for event in events {
        let data = &event.data;
        let turn = data
            .get("turn")
            .and_then(Value::as_u64)
            .map(|turn| turn as u32);
        let step = data
            .get("step")
            .and_then(Value::as_u64)
            .map(|step| step as u32);
        if let Some(turn) = turn {
            event_locations.insert(event.seq, ConversationLocation { turn, step });
        }
        match event.event_type.as_str() {
            "system/message" => {
                let text = data
                    .get("message")
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_array)
                    .map(|blocks| {
                        blocks
                            .iter()
                            .filter_map(|block| block.get("text").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("\n\n")
                    })
                    .unwrap_or_default();
                system_prompts.push(SystemPromptNode {
                    seq: event.seq,
                    time: event.time,
                    text,
                    update: !system_prompts.is_empty(),
                });
            }
            _ if input_kind(event).is_some() => {
                let content = data
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if !content.is_empty() {
                    nodes.push(ConversationNode::Input(InputNode {
                        seq: event.seq,
                        time: event.time,
                        kind: input_kind(event).expect("kind checked above"),
                        content,
                        source: data.get("source").cloned(),
                    }));
                }
            }
            "assistant/message" if event.surface_op.as_deref().is_none_or(|op| op == "append") => {
                let blocks = data
                    .get("message")
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_array)
                    .map(|blocks| blocks.iter().map(assistant_block).collect())
                    .unwrap_or_default();
                if let (Some(turn), Some(step)) = (turn, step) {
                    partial_blocks.retain(|(t, s, _), _| (*t, *s) != (turn, step));
                    if partial_key == Some((turn, step)) {
                        partial_key = None;
                    }
                    nodes.push(ConversationNode::Assistant(AssistantMessageNode {
                        seq: event.seq,
                        time: event.time,
                        turn,
                        step,
                        blocks,
                        usage: data.get("usage").cloned(),
                        timing: Some(AssistantTiming {
                            step_start_time: None,
                            first_token_time: data.get("firstTokenTime").and_then(Value::as_f64),
                        }),
                        interrupted: data
                            .get("interrupted")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    }));
                }
            }
            "assistant/live-chunk" => {
                if let (Some(turn), Some(step), Some(chunk)) = (turn, step, data.get("chunk")) {
                    partial_key = Some((turn, step));
                    let index = chunk
                        .get("index")
                        .and_then(Value::as_u64)
                        .unwrap_or_default();
                    let key = (turn, step, index as usize);
                    let delta = chunk
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    match chunk.get("type").and_then(Value::as_str) {
                        Some("text-delta") => {
                            if let AssistantBlock::Text { text } = partial_blocks
                                .entry(key)
                                .or_insert_with(|| AssistantBlock::Text {
                                    text: String::new(),
                                })
                            {
                                text.push_str(delta);
                            }
                        }
                        Some("reasoning-delta") => {
                            if let AssistantBlock::Reasoning { text } = partial_blocks
                                .entry(key)
                                .or_insert_with(|| AssistantBlock::Reasoning {
                                    text: String::new(),
                                })
                            {
                                text.push_str(delta);
                            }
                        }
                        Some("tool-call-delta") => {
                            let call_id = text_of(chunk.get("id"));
                            let name = text_of(chunk.get("name"));
                            let args = chunk
                                .get("argumentsDelta")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            if let AssistantBlock::ToolCall { args_raw, .. } = partial_blocks
                                .entry(key)
                                .or_insert_with(|| AssistantBlock::ToolCall {
                                    call_id,
                                    name,
                                    args_raw: String::new(),
                                })
                            {
                                args_raw.push_str(args);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "tool/call" => {
                if let (Some(turn), Some(step)) = (turn, step) {
                    running_calls.push(RunningToolCall {
                        call_id: text_of(data.get("callId").or_else(|| data.get("id"))),
                        name: text_of(data.get("name")),
                        args_raw: text_of(data.get("arguments").or_else(|| data.get("args"))),
                        time: event.time,
                        turn,
                        step,
                        phase: RunningToolCallPhase::Running,
                        sub_calls: Vec::new(),
                    });
                }
            }
            "tool/result" => {
                let message = data.get("message");
                let call_id = text_of(
                    data.get("callId")
                        .or_else(|| data.get("id"))
                        .or_else(|| message.and_then(|message| message.get("toolCallId"))),
                );
                let started = running_calls
                    .iter()
                    .position(|call| call.call_id == call_id)
                    .map(|index| running_calls.remove(index));
                let error = data.get("error").and_then(|error| {
                    Some(ToolError {
                        name: error.get("name")?.as_str()?.to_owned(),
                        code: error.get("code")?.as_str()?.to_owned(),
                    })
                });
                nodes.push(ConversationNode::ToolResult(ToolResultNode {
                    seq: event.seq,
                    call_id,
                    call: data
                        .get("name")
                        .and_then(Value::as_str)
                        .map(|name| ToolCallRef {
                            name: name.to_owned(),
                            args_raw: text_of(data.get("arguments").or_else(|| data.get("args"))),
                        })
                        .or_else(|| {
                            started.as_ref().map(|call| ToolCallRef {
                                name: call.name.clone(),
                                args_raw: call.args_raw.clone(),
                            })
                        }),
                    content: data
                        .get("content")
                        .or_else(|| message.and_then(|message| message.get("content")))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    call_time: data
                        .get("callTime")
                        .and_then(Value::as_f64)
                        .or_else(|| started.map(|call| call.time)),
                    time: event.time,
                    is_error: data
                        .get("isError")
                        .or_else(|| data.get("is_error"))
                        .or_else(|| message.and_then(|message| message.get("isError")))
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    error,
                    sub_calls: Vec::new(),
                }));
            }
            "compaction/start" | "compaction/end" | "compaction/summary" => {
                nodes.push(ConversationNode::Compaction {
                    seq: event.seq,
                    time: event.time,
                });
            }
            _ => {}
        }
    }
    let partial = partial_key.and_then(|(turn, step)| {
        let blocks: Vec<_> = partial_blocks
            .into_iter()
            .filter(|((t, s, _), _)| (*t, *s) == (turn, step))
            .map(|(_, block)| block)
            .collect();
        (!blocks.is_empty()).then_some(PartialAssistant {
            turn,
            step,
            blocks,
            timing: None,
        })
    });
    TrajectoryLayoutInput {
        system_prompts,
        nodes,
        event_locations,
        partial,
        running_calls,
        requests: Vec::new(),
        call_schemas: HashMap::new(),
    }
}

impl Hero {
    /// Activate the Trajectory tab and follow the open session for it.
    pub(super) fn open_trajectory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.trajectory.is_some() {
            return;
        }
        let locale = locale_of(cx);
        let table = cx.new(|cx| TrajectoryTable::new(locale, cx));
        let events = cx.subscribe_in(&table, window, |hero, _, event, window, cx| {
            hero.trajectory_table_event(event.clone(), window, cx);
        });
        let toolbar_owner = cx.weak_entity();
        let props = toolbar_props(
            toolbar_owner,
            false,
            false,
            false,
            false,
            false,
            String::new(),
            locale,
        );
        let toolbar = cx.new(|cx| TrajectoryToolbarView::new(props, cx));
        let owner = cx.weak_entity();
        let target = window.to_async(cx);
        let mux = Mux::open(
            &[(
                FOLLOW,
                json!({
                    "request": {
                        "address": { "kind": "session", "sessionId": session },
                        "activate": false,
                        "assistantStream": true,
                        "maxMessages": MAX_MESSAGES,
                    }
                }),
            )],
            move |_, value| {
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.receive_trajectory(value, window, cx));
                });
            },
            |error| log::warn!("trajectory follow: {error}"),
        )
        .map_err(|error| log::warn!("trajectory follow: {error}"))
        .ok();
        self.trajectory = Some(Trajectory {
            table,
            toolbar,
            events: Vec::new(),
            turns: Vec::new(),
            search: TrajectorySearchIndex::default(),
            query: String::new(),
            actual_duration: false,
            actual_time: false,
            collapsed_turns: BTreeSet::new(),
            collapsed_assistants: BTreeSet::new(),
            collapsed_tools: BTreeSet::new(),
            selection: None,
            generation: 0,
            loading: true,
            _mux: mux,
            _events: events,
        });
        self.publish_trajectory(cx);
    }

    /// Leaving the tab releases the stream and every retained event.
    pub(super) fn close_trajectory(&mut self) {
        self.trajectory = None;
        crate::diagnostics::set_trajectory_records(0);
    }

    fn receive_trajectory(&mut self, value: Value, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(trajectory) = self.trajectory.as_mut() else {
            return;
        };
        match value.get("type").and_then(Value::as_str) {
            Some("snapshot") => {
                trajectory.events = value
                    .get("records")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|record| RawEvent::parse(record.get("event").unwrap_or(record)))
                    .collect();
                trajectory.loading = false;
            }
            Some("event") => {
                if let Some(event) = value.get("event").and_then(RawEvent::parse) {
                    trajectory.events.push(event);
                }
            }
            Some("assistant-stream") => {
                // Live chunks feed the partial assistant until its message lands.
                if let Some(chunk) = value.get("frame").and_then(RawEvent::parse) {
                    trajectory.events.push(chunk);
                }
            }
            _ => return,
        }
        let input = layout_input(&trajectory.events);
        trajectory.turns = derive_trajectory_layout(&input, &Translator::new(locale_of(cx)));
        trajectory
            .search
            .update(std::slice::from_ref(&trajectory.turns));
        self.publish_trajectory(cx);
    }

    fn trajectory_table_event(
        &mut self,
        event: TrajectoryTableEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(trajectory) = self.trajectory.as_mut() else {
            return;
        };
        fn toggle<T: Ord>(set: &mut BTreeSet<T>, key: T) {
            if !set.remove(&key) {
                set.insert(key);
            }
        }
        match event {
            TrajectoryTableEvent::ToggleTurn(turn) => toggle(&mut trajectory.collapsed_turns, turn),
            TrajectoryTableEvent::ToggleAssistant(key) => {
                toggle(&mut trajectory.collapsed_assistants, key)
            }
            TrajectoryTableEvent::ToggleTool(key) => toggle(&mut trajectory.collapsed_tools, key),
            TrajectoryTableEvent::RecordSelect(index) => {
                trajectory.generation += 1;
                trajectory.selection = Some(RecordTarget {
                    generation: trajectory.generation,
                    index,
                });
            }
            TrajectoryTableEvent::ClearSelection => trajectory.selection = None,
            _ => return,
        }
        self.publish_trajectory(cx);
    }

    fn trajectory_option(&mut self, change: impl FnOnce(&mut Trajectory), cx: &mut Context<Self>) {
        if let Some(trajectory) = self.trajectory.as_mut() {
            change(trajectory);
            self.publish_trajectory(cx);
        }
    }

    /// Push the derived turns and the host-owned view state to the views.
    fn publish_trajectory(&mut self, cx: &mut Context<Self>) {
        let Some(trajectory) = self.trajectory.as_ref() else {
            return;
        };
        let records = flatten_records(&trajectory.turns);
        crate::diagnostics::set_trajectory_records(records.len());
        let search_match_indexes = trajectory.search.search(&trajectory.query).map(|ids| {
            records
                .iter()
                .filter(|record| ids.contains(&trajectory_record_id(&record.cell)))
                .map(|record| record.cell.index)
                .collect::<BTreeSet<u32>>()
        });
        let turns_all: BTreeSet<u32> = trajectory
            .turns
            .iter()
            .filter_map(|turn| turn.turn)
            .collect();
        let snapshot = TrajectoryTableSnapshot {
            turns: trajectory.turns.clone(),
            search_match_indexes,
            record_selection: trajectory.selection.clone(),
            history_loading: trajectory.loading,
            collapsed_turns: trajectory.collapsed_turns.clone(),
            collapsed_assistants: trajectory.collapsed_assistants.clone(),
            collapsed_tools: trajectory.collapsed_tools.clone(),
            string_wrapping_default: false,
            ..TrajectoryTableSnapshot::default()
        };
        trajectory
            .table
            .update(cx, |table, cx| table.update_snapshot(snapshot, cx));
        let props = toolbar_props(
            cx.weak_entity(),
            trajectory.actual_duration,
            trajectory.actual_time,
            !turns_all.is_empty() && turns_all.is_subset(&trajectory.collapsed_turns),
            !trajectory.collapsed_assistants.is_empty(),
            !trajectory.collapsed_tools.is_empty(),
            trajectory.query.clone(),
            locale_of(cx),
        );
        trajectory
            .toolbar
            .update(cx, |toolbar, cx| toolbar.update(props, cx));
        cx.notify();
    }

    /// Toolbar, timeline and ledger below the conversation header.
    pub(super) fn trajectory_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let trajectory = self.trajectory.as_ref()?;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(trajectory.toolbar.clone())
                .child(timeline(trajectory, cx))
                .child(div().flex_1().min_h_0().child(trajectory.table.clone()))
                .into_any_element(),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn toolbar_props(
    owner: gpui::WeakEntity<Hero>,
    actual_duration: bool,
    actual_time: bool,
    turns_collapsed: bool,
    assistants_collapsed: bool,
    tools_collapsed: bool,
    query: String,
    locale: TrajectoryLocale,
) -> TrajectoryToolbarProps {
    let duration = owner.clone();
    let time = owner.clone();
    let turns = owner.clone();
    let assistants = owner.clone();
    let tools = owner.clone();
    TrajectoryToolbarProps {
        actual_duration,
        on_actual_duration_change: Rc::new(move |value, _, cx| {
            let _ = duration.update(cx, |hero, cx| {
                hero.trajectory_option(|t| t.actual_duration = value, cx)
            });
        }),
        actual_time,
        on_actual_time_change: Rc::new(move |value, _, cx| {
            let _ = time.update(cx, |hero, cx| {
                hero.trajectory_option(|t| t.actual_time = value, cx)
            });
        }),
        all_turns_collapsed: turns_collapsed,
        on_toggle_all_turns: Rc::new(move |_, cx| {
            let _ = turns.update(cx, |hero, cx| {
                hero.trajectory_option(
                    |t| {
                        let all: BTreeSet<u32> =
                            t.turns.iter().filter_map(|turn| turn.turn).collect();
                        if !all.is_empty() && all.is_subset(&t.collapsed_turns) {
                            t.collapsed_turns.clear();
                        } else {
                            t.collapsed_turns = all;
                        }
                    },
                    cx,
                )
            });
        }),
        all_assistants_collapsed: assistants_collapsed,
        on_toggle_all_assistants: Rc::new(move |_, cx| {
            let _ = assistants.update(cx, |hero, cx| {
                hero.trajectory_option(
                    |t| {
                        if t.collapsed_assistants.is_empty() {
                            t.collapsed_assistants = flatten_records(&t.turns)
                                .into_iter()
                                .map(|record| record.group)
                                .collect();
                        } else {
                            t.collapsed_assistants.clear();
                        }
                    },
                    cx,
                )
            });
        }),
        all_sub_calls_collapsed: tools_collapsed,
        on_toggle_all_sub_calls: Rc::new(move |_, cx| {
            let _ = tools.update(cx, |hero, cx| {
                hero.trajectory_option(
                    |t| {
                        if t.collapsed_tools.is_empty() {
                            t.collapsed_tools = flatten_records(&t.turns)
                                .into_iter()
                                .map(|record| trajectory_record_id(&record.cell))
                                .collect();
                        } else {
                            t.collapsed_tools.clear();
                        }
                    },
                    cx,
                )
            });
        }),
        search_query: query,
        on_search_query_change: Rc::new(move |text, _, cx| {
            let _ = owner.update(cx, |hero, cx| {
                hero.trajectory_option(|t| t.query = text, cx)
            });
        }),
        translator: Translator::new(locale),
    }
}

/// `TrajectoryTimeline`: Input, Model and Tools lanes over the shared model.
fn timeline(trajectory: &Trajectory, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let t = Translator::new(locale_of(cx));
    let mode = match (trajectory.actual_duration, trajectory.actual_time) {
        (true, true) => TrajectoryTimelineMode::Actual,
        (true, false) => TrajectoryTimelineMode::Duration,
        (false, true) => TrajectoryTimelineMode::Time,
        (false, false) => TrajectoryTimelineMode::Sequence,
    };
    let labels = div()
        .relative()
        .flex_none()
        .w(px(LABEL_WIDTH))
        .h_full()
        .border_r(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l1)
        .text_size(px(10.0))
        .line_height(px(8.0))
        .text_color(p.alias_label_caption)
        .children(
            [
                ("column.input", 7.0),
                ("column.model", 21.0),
                ("column.tools", 35.0),
            ]
            .into_iter()
            .map(|(key, top)| {
                div()
                    .absolute()
                    .top(px(top))
                    .right(px(3.0))
                    .child(t.text(key))
            }),
        );
    let mut track = div().relative().flex_1().h_full().overflow_hidden();
    if let Some(model) = derive_trajectory_timeline(&trajectory.turns, mode) {
        let span_width = (model.end - model.start).max(1.0);
        let decoding = srgb_mix(
            p.alias_brand_primary_new_colorprimary_new_color,
            p.alias_state_error_secondary,
            0.60,
        );
        let context = srgb_mix(p.alias_state_success_primary, p.alias_label_secondary, 0.68);
        for boundary in &model.turn_boundaries {
            let left = ((boundary.time - model.start) / span_width) as f32;
            track = track.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(left))
                    .w(px(0.5))
                    .bg(p.alias_border_l2),
            );
        }
        for span in &model.spans {
            use dsh_client_ui_trajectory::units::u132a::TrajectoryCellKind as Kind;
            let left = ((span.start - model.start) / span_width) as f32;
            let width = ((span.end - span.start) / span_width) as f32;
            let color = if span.is_error {
                p.alias_state_error_primary
            } else {
                match span.kind {
                    Kind::User => p.alias_state_business_primary,
                    Kind::Context => context,
                    Kind::Message => decoding,
                    Kind::Tool | Kind::Subtool => p.alias_state_warn_label,
                    Kind::System | Kind::Compacted => p.alias_label_secondary,
                }
            };
            // Oracle `.span` has opacity 0.78 unless message, tool or error.
            let opacity = if span.is_error
                || matches!(span.kind, Kind::Message | Kind::Tool | Kind::Subtool)
            {
                1.0
            } else {
                0.78
            };
            track = track.child(
                div()
                    .absolute()
                    .opacity(opacity)
                    .top(px(7.0 + span.lane as f32 * LANE_PITCH))
                    .left(relative(left))
                    .w(relative(width))
                    .min_w(px(2.0))
                    .h(px(SPAN_HEIGHT))
                    .rounded(px(1.0))
                    .bg(color),
            );
        }
    }
    div()
        .flex()
        .flex_none()
        .h(px(PLOT_HEIGHT))
        .border_b(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .bg(p.alias_bg_layer_2)
        .child(labels)
        .child(track)
        .into_any_element()
}
